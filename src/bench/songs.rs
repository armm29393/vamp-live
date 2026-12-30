//! Songs to test with: more tracks than real ones, all of them stereo, each going over into the next while both sound.
use crate::model::*;
use crate::sound::pcm::write_wav;
use rayon::prelude::*;
use std::path::Path;

/// Not the rate most devices run at, so that preparing them is the usual amount of work.
const RATE: u32 = 44_100;
const BPM: f64 = 120.0;
const BARS: usize = 16;
/// Seconds one song lasts.
pub const LONG: f64 = BARS as f64 * 4.0 * 60.0 / BPM;
/// Different ones. The last is in another key and tempo.
pub const SONGS: usize = 3;
/// Recordings that are really there; all tracks are more names for them, so that little has to be written.
const FILES: usize = 8;

/// Writes the recordings and returns the songs.
pub fn make(dir: &Path, tracks: usize) -> std::io::Result<Vec<Song>> {
    std::fs::create_dir_all(dir)?;
    let base = |i: usize| dir.join(format!("recording {i}.wav"));
    (0..FILES).into_par_iter().try_for_each(|i| write_wav(&base(i), &recording(i), 2, RATE))?;
    (0..SONGS)
        .map(|s| {
            let list = (0..tracks).map(|t| {
                let (from, path) = (base((s + t) % FILES), dir.join(format!("{s}-{t}.wav")));
                // a disk that can't give a file two names gets a copy
                std::fs::hard_link(&from, &path).or_else(|_| std::fs::copy(&from, &path).map(|_| ()))?;
                // every bus but the click, the guide, the pads and the reference
                let bus = B_DRUMS + t % (B_PAD - B_DRUMS);
                Ok(Track { id: new_id(), name: format!("{} {}", BUSES[bus].0, t + 1), path, bus, vol: 0.5, ..Default::default() })
            });
            let list: std::io::Result<Vec<Track>> = list.collect();
            let part = |k, i: usize| Section::new(k, 1, LONG / 4.0 * i as f64, LONG / 4.0 * (i + 1) as f64);
            let sections = vec![part(Kind::Intro, 0), part(Kind::Verse, 1), part(Kind::Chorus, 2), part(Kind::Outro, 3)];
            let moved = s + 1 == SONGS;
            Ok(Song {
                title: format!("Test {}", s + 1),
                color: s,
                duration: LONG,
                key: if moved { 2 } else { 0 },
                bpm: if moved { BPM * 1.03 } else { BPM },
                tempos: vec![Tempo { time: 0.0, bpm: BPM, num: 4, den: 4 }],
                tracks: list?,
                default_sections: sections.clone(),
                sections,
                transition: Transition::Crossfade,
                click: true,
                voice_guide: true,
                pad_on: true,
                ..Default::default()
            })
        })
        .collect()
}
/// So many songs in a row, over and over the same ones.
pub fn row(of: &[Song], n: usize) -> Vec<Song> {
    (0..n).map(|i| Song { id: new_id(), ..of[i % of.len()].clone() }).collect()
}
/// Never the same left and right, or it would be kept as one channel and be half the work.
fn recording(i: usize) -> Vec<f32> {
    let n = (LONG * RATE as f64) as usize;
    let mut seed = 0x9e37 + i as u32 * 7919;
    let f = 55.0 * 1.5f32.powi(i as i32);
    let mut v = Vec::with_capacity(n * 2);
    for k in 0..n {
        let t = k as f32 / RATE as f32;
        let hit = 1.0 - (t * 4.0).fract();
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 16) as f32 / 32768.0 - 1.0;
        let tone = |f: f32| ((f * t).fract() * std::f32::consts::TAU).sin();
        v.push(0.3 * tone(f) + 0.1 * noise * hit * hit);
        v.push(0.3 * tone(f * 1.004) - 0.1 * noise * hit);
    }
    v
}
