//! Sounds the app makes itself: click, ambient pads and the three practice songs.
use crate::model::*;
use rayon::prelude::*;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

fn noise(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// One click. `level`: 0 accent, 1 quarter, 2 eighth, 3 sixteenth.
pub fn click(sound: usize, level: usize, rate: u32) -> Vec<f32> {
    if sound == CLASSIC {
        return crate::sound::samples::CLICK.map_or_else(|| tock(level, rate), |c| crate::sound::guide::recording(c[level], 1.6, rate));
    }
    if sound == METRONOME {
        return beep(level == 0, rate);
    }
    let up = [1.5, 1.0, 0.84, 0.75][level];
    let amp = [0.9, 0.75, 0.55, 0.45][level];
    // (pitch, length in seconds, shape)
    let (f, len, shape) = match sound {
        0 => (1320.0, 0.045, 0),  // blip
        2 => (560.0, 0.090, 2),   // cowbell
        3 => (2000.0, 0.018, 3),  // digital
        4 => (700.0, 0.070, 0),   // gentle
        5 => (3000.0, 0.030, 4),  // noise
        6 => (240.0, 0.060, 5),   // percussive
        7 => (800.0, 0.035, 6),   // saw
        8 => (1000.0, 0.050, 0),  // sine
        9 => (800.0, 0.030, 3),   // square
        _ => (1150.0, 0.040, 7),  // woodblock
    };
    let f = f * up;
    let n = (len * rate as f32) as usize;
    let mut seed = 0x9E37_79B9u32;
    let mut lp = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let env = (1.0 - i as f32 / n as f32).powf(2.5) * (t / 0.0008).min(1.0);
            let p = t * f;
            let sq = |p: f32| if p.fract() < 0.5 { 0.6 } else { -0.6 };
            let s = match shape {
                0 => (TAU * p).sin(),
                2 => sq(p) * 0.6 + sq(p * 1.48) * 0.6,
                3 => sq(p),
                4 => {
                    let w = noise(&mut seed);
                    lp += (w - lp) * (0.25 * up);
                    lp * 1.6
                }
                5 => (TAU * (f * t + 90.0 * (1.0 - (-t * 60.0).exp()) / 60.0)).sin() + noise(&mut seed) * 0.4 * env * env,
                6 => (p.fract() * 2.0 - 1.0) * 0.6,
                _ => (TAU * p).sin() * 0.7 + (TAU * p * 1.52).sin() * 0.4 + noise(&mut seed) * 0.25 * env * env,
            };
            (s * env * amp).clamp(-1.0, 1.0)
        })
        .collect()
}

/// The classic click where there is no recording of one: a dry stick on wood, gone before the next note of the band.
fn tock(level: usize, rate: u32) -> Vec<f32> {
    let (f, amp) = [(2100.0, 0.95), (1560.0, 0.8), (1320.0, 0.55), (1180.0, 0.42)][level];
    let n = (0.042 * rate as f32) as usize;
    let mut seed = 0x51F1_5EEDu32;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            // the stick itself is only there for the first moment
            let s = (TAU * f * t).sin() * (-t * 120.0).exp() + (TAU * f * 2.71 * t).sin() * 0.45 * (-t * 260.0).exp() + noise(&mut seed) * 0.5 * (-t * 1400.0).exp();
            (s * amp * (t / 0.0002).min(1.0) * (1.0 - i as f32 / n as f32)).clamp(-1.0, 1.0)
        })
        .collect()
}

/// The metronome's two notes: a sine that dies away in 48 ms, its loudness given every 4 ms.
fn beep(accent: bool, rate: u32) -> Vec<f32> {
    let (f, fade) = if accent {
        (1336.0, [1.0, 0.925, 0.828, 0.681, 0.526, 0.418, 0.31, 0.204, 0.165, 0.149, 0.084, 0.027, 0.0])
    } else {
        (1000.0, [0.982, 0.922, 0.826, 0.718, 0.599, 0.474, 0.349, 0.235, 0.14, 0.07, 0.018, 0.002, 0.0])
    };
    (0..(0.048 * rate as f32) as usize)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let at = t / 0.004;
            let k = (at as usize).min(11);
            let loud: f32 = fade[k] + (fade[k + 1] - fade[k]) * (at - k as f32);
            (TAU * f * t).sin() * loud * (t / 0.0002).min(1.0) * 0.9
        })
        .collect()
}

pub struct PadLoop {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}
/// A pad that loops without a seam: every partial fits the loop a whole number of times.
pub fn pad(sound: usize, key: u8, rate: u32) -> Arc<PadLoop> {
    const SECS: f32 = 12.0;
    let n = (SECS * rate as f32) as usize;
    let root = 65.406 * 2f32.powf(key as f32 / 12.0) * if key > 7 { 0.5 } else { 1.0 };
    // (times the root, loudness)
    let parts: &[(f32, f32)] = match sound {
        1 => &[(1.0, 0.5), (2.0, 0.6), (3.0, 0.4), (4.0, 0.5), (6.0, 0.35), (8.0, 0.3), (12.0, 0.18), (16.0, 0.12)],
        2 => &[(0.5, 0.5), (1.0, 1.0), (1.5, 0.45), (2.0, 0.4), (3.0, 0.15)],
        3 => &[(1.0, 0.8), (2.0, 0.6), (3.0, 0.5), (4.0, 0.35), (6.0, 0.2), (8.0, 0.18)],
        _ => &[(1.0, 0.9), (1.5, 0.35), (2.0, 0.7), (3.0, 0.4), (4.0, 0.3), (5.99, 0.12), (8.0, 0.08)],
    };
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    let fit = |f: f32| (f * SECS).round() / SECS;
    for (pi, (m, a)) in parts.iter().enumerate() {
        for d in 0..3i32 {
            let f = fit(root * m * (1.0 + d as f32 * 0.0022 - 0.0022));
            let lfo = ((pi as i32 * 2 + d) % 3 + 1) as f32 / SECS;
            let ph = pi as f32 * 1.7 + d as f32 * 2.3;
            let (gl, gr) = [(1.0, 0.35), (0.7, 0.7), (0.35, 1.0)][d as usize];
            for i in 0..n {
                let t = i as f32 / rate as f32;
                let s = (TAU * ((f * t).fract()) + ph).sin() * a * (0.72 + 0.28 * (TAU * lfo * t + ph).sin());
                l[i] += s * gl;
                r[i] += s * gr;
            }
        }
    }
    let top = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    for s in l.iter_mut().chain(r.iter_mut()) {
        *s *= 0.42 / top;
    }
    Arc::new(PadLoop { l, r })
}

// ---------- practice songs ----------
struct Demo {
    title: &'static str,
    artist: &'static str,
    bpm: f64,
    num: u8,
    den: u8,
    key: u8,
    chords: [[i32; 4]; 2],
    form: &'static [(Kind, u8, u32)],
}
const FORM_A: &[(Kind, u8, u32)] = &[
    (Kind::CountOff, 0, 1),
    (Kind::Intro, 0, 4),
    (Kind::Verse, 1, 8),
    (Kind::Chorus, 1, 8),
    (Kind::Verse, 2, 8),
    (Kind::Chorus, 2, 8),
    (Kind::Bridge, 0, 4),
    (Kind::Chorus, 3, 4),
    (Kind::Ending, 0, 2),
];
const FORM_B: &[(Kind, u8, u32)] = &[
    (Kind::CountOff, 0, 1),
    (Kind::Intro, 0, 2),
    (Kind::Verse, 1, 4),
    (Kind::PreChorus, 0, 4),
    (Kind::Chorus, 1, 8),
    (Kind::Bridge, 0, 4),
    (Kind::Chorus, 2, 4),
    (Kind::Outro, 0, 2),
];
const RATE: u32 = 32000;

/// Writes the practice songs' files and returns them ready to play.
pub fn demo_setlist(dir: &Path) -> std::io::Result<Setlist> {
    std::fs::create_dir_all(dir)?;
    let demos = [
        Demo { title: "First Light", artist: "Practice band", bpm: 124.0, num: 4, den: 4, key: 2, chords: [[0, 7, 9, 5], [5, 0, 7, 9]], form: FORM_A },
        Demo { title: "Slow River", artist: "Practice band", bpm: 72.0, num: 4, den: 4, key: 7, chords: [[0, 9, 5, 7], [5, 7, 0, 9]], form: FORM_B },
        Demo { title: "Open Road", artist: "Practice band", bpm: 96.0, num: 6, den: 8, key: 9, chords: [[0, 5, 9, 7], [9, 5, 0, 7]], form: FORM_A },
    ];
    let songs: std::io::Result<Vec<Song>> = demos.iter().enumerate().map(|(i, d)| demo_song(dir, i, d)).collect();
    let mut songs = songs?;
    songs[0].transition = Transition::Overlap;
    songs[1].transition = Transition::Crossfade;
    songs[1].pad_on = true;
    // an example of each kind of cue, so there is something to look at
    let (c1, v2) = (songs[0].sections[3].id, songs[0].sections[4].id);
    let drums = songs[0].tracks[0].id;
    songs[0].autos = vec![
        AutoCue { id: new_id(), section: v2, offset: 0.0, name: "Drums down".into(), beats: 4, items: vec![(Target::Track(drums), 0.45)] },
        AutoCue { id: new_id(), section: songs[0].sections[5].id, offset: 0.0, name: "Drums up".into(), beats: 4, items: vec![(Target::Track(drums), 1.0)] },
    ];
    // spoken two bars before the chorus; its name follows one bar later
    let verse = &songs[0].sections[2];
    let lead = songs[0].tempos[0].bar_secs() * 2.0;
    songs[0].voice = vec![VoiceCue { id: new_id(), section: verse.id, offset: verse.len() - lead, say: "Build".into(), not_in_loop: false }];
    songs[0].midi = vec![
        MidiCue { id: new_id(), section: c1, offset: 0.0, bus: 1, kind: MidiKind::Note, a: 60, b: 127, text: "Chorus lights".into(), not_in_loop: false },
        MidiCue { id: new_id(), section: v2, offset: 0.0, bus: 1, kind: MidiKind::Note, a: 61, b: 127, text: "Verse lights".into(), not_in_loop: false },
    ];
    Ok(Setlist { id: new_id(), title: "Practice set".into(), date: String::new(), notes: String::new(), songs })
}

fn demo_song(dir: &Path, idx: usize, d: &Demo) -> std::io::Result<Song> {
    let tempo = Tempo { time: 0.0, bpm: d.bpm, num: d.num, den: d.den };
    let bar = tempo.bar_secs();
    let bars: u32 = d.form.iter().map(|f| f.2).sum();
    let dur = bars as f64 * bar;
    let mut sections = vec![];
    let mut at = 0;
    for (k, n, b) in d.form {
        sections.push(Section::new(*k, *n, at as f64 * bar, (at + b) as f64 * bar));
        at += b;
    }
    // what each bar is: (energy 0..3, chord)
    let mut plan = vec![];
    for (k, _, b) in d.form {
        for i in 0..*b {
            let (e, c) = match k {
                Kind::CountOff => (0, 0),
                Kind::Intro | Kind::Bridge => (1, 0),
                Kind::Verse | Kind::PreChorus => (2, 0),
                Kind::Chorus => (3, 1),
                _ => (1, 0),
            };
            let last = matches!(k, Kind::Ending | Kind::Outro) && i + 1 == *b;
            plan.push((if last { 1 } else { e }, if last { 0 } else { d.chords[c][i as usize % 4] }, last));
        }
    }
    let names = [("Drums", 2), ("Loop", 4), ("Bass", 5), ("Piano", 6), ("EG", 8), ("Strings", 10)];
    let steps = if d.den == 8 { 12usize } else { 16 };
    let tracks: std::io::Result<Vec<Track>> = names
        .par_iter()
        .enumerate()
        .map(|(ti, (name, bus))| {
            let n = (dur * RATE as f64).ceil() as usize;
            let path = dir.join(format!("{} - {}.wav", d.title, name));
            let track = Track { id: 0, name: name.to_string(), path: path.clone(), bus: *bus, vol: 0.8, kind: crate::library::kit::guess(name).into(), ..Default::default() };
            // made before, and complete
            if std::fs::metadata(&path).is_ok_and(|m| m.len() >= n as u64 * 2) {
                return Ok(track);
            }
            let mut out = vec![0.0f32; n];
            for (b, (energy, chord, last)) in plan.iter().enumerate() {
                if *energy == 0 {
                    continue;
                }
                let t0 = b as f64 * bar;
                play_bar(ti, &mut out, t0, bar, steps, *energy, d.key as i32 + chord, *chord, *last, d.den == 8);
            }
            let top = out.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
            let g = 0.6 / top;
            out.iter_mut().for_each(|s| *s *= g);
            crate::sound::pcm::write_wav(&path, &out, 1, RATE)?;
            Ok(track)
        })
        .collect();
    let mut tracks = tracks?;
    tracks.iter_mut().for_each(|t| t.id = new_id());
    Ok(Song {
        title: d.title.into(),
        artist: d.artist.into(),
        color: idx,
        duration: dur,
        key: d.key,
        key_orig: d.key,
        bpm: d.bpm,
        tempos: vec![tempo],
        tracks,
        default_sections: sections.clone(),
        sections,
        click: true,
        voice_guide: true,
        ..Default::default()
    })
}

fn note(out: &mut [f32], t: f64, len: f32, midi: i32, amp: f32, kind: u8) {
    let f = 440.0 * 2f32.powf((midi - 69) as f32 / 12.0);
    let a = (t * RATE as f64) as usize;
    let n = ((len + 0.25) * RATE as f32) as usize;
    let r = RATE as f32;
    for i in 0..n.min(out.len().saturating_sub(a)) {
        let x = i as f32 / r;
        let rel = if x > len { 1.0 - (x - len) / 0.25 } else { 1.0 };
        let p = TAU * (f * x).fract();
        let s = match kind {
            // bass
            0 => (p.sin() + 0.4 * (2.0 * p).sin() + 0.15 * (3.0 * p).sin()) * (-x * 1.6).exp() * (x / 0.005).min(1.0),
            // piano
            1 => (p.sin() + 0.45 * (2.0 * p).sin() * (-x * 3.0).exp() + 0.2 * (4.0 * p).sin() * (-x * 6.0).exp()) * (-x * 1.9).exp() * (x / 0.003).min(1.0),
            // guitar
            2 => ((p + 1.8 * (2.0 * p).sin() * (-x * 9.0).exp()).sin()) * (-x * 3.4).exp() * (x / 0.002).min(1.0),
            // strings
            _ => {
                let v = 1.0 + 0.004 * (TAU * 5.1 * x).sin();
                let q = TAU * (f * v * x);
                let q2 = TAU * (f * 1.004 * x);
                (q.sin() + 0.5 * (2.0 * q).sin() + 0.25 * (3.0 * q2).sin() + q2.sin()) * 0.5 * (x / 0.35).min(1.0)
            }
        };
        out[a + i] += s * amp * rel;
    }
}

fn hit(out: &mut [f32], t: f64, kind: u8, amp: f32) {
    let a = (t * RATE as f64) as usize;
    let len = [0.28, 0.2, 0.05, 1.3, 0.09][kind as usize];
    let n = (len * RATE as f32) as usize;
    let mut seed = 0xACE1u32 + a as u32;
    let (mut lp, mut prev) = (0.0, 0.0);
    for i in 0..n.min(out.len().saturating_sub(a)) {
        let x = i as f32 / RATE as f32;
        let w = noise(&mut seed);
        let hp = w - prev;
        prev = w;
        lp += (w - lp) * 0.35;
        let s = match kind {
            0 => (TAU * (48.0 * x + 3.2 * (1.0 - (-x * 32.0).exp()))).sin() * (-x * 11.0).exp() * 1.2,
            1 => ((TAU * 190.0 * x).sin() * 0.5 * (-x * 22.0).exp() + lp * 1.1 * (-x * 17.0).exp()) * 0.9,
            2 => hp * 0.35 * (-x * 90.0).exp(),
            3 => hp * 0.35 * (-x * 3.2).exp(),
            _ => lp * 0.8 * (-x * 50.0).exp(),
        };
        out[a + i] += s * amp;
    }
}

#[allow(clippy::too_many_arguments)]
fn play_bar(ti: usize, out: &mut [f32], t0: f64, bar: f64, steps: usize, e: i32, root: i32, chord: i32, last: bool, six: bool) {
    let st = bar / steps as f64;
    let at = |s: usize| t0 + s as f64 * st;
    let minor = matches!(chord.rem_euclid(12), 2 | 4 | 9);
    let third = if minor { 3 } else { 4 };
    let r = root.rem_euclid(12);
    let half = steps / 2;
    match ti {
        0 => {
            if last {
                hit(out, t0, 0, 1.0);
                hit(out, t0, 3, 0.7);
                return;
            }
            let kicks: &[usize] = match (e, six) {
                (3, false) => &[0, 6, 8, 14],
                (2, false) => &[0, 8, 10],
                (_, false) => &[0],
                (3, true) => &[0, 5, 6],
                (_, true) => &[0],
            };
            kicks.iter().for_each(|s| hit(out, at(*s), 0, 1.0));
            let snares: &[usize] = match (e, six) {
                (1, _) => &[],
                (_, false) => &[4, 12],
                (_, true) => &[6],
            };
            snares.iter().for_each(|s| hit(out, at(*s), 1, 0.9));
            for s in (0..steps).step_by(if e == 1 { 4 } else { 2 }) {
                hit(out, at(s), 2, if s % 4 == 0 { 0.9 } else { 0.55 });
            }
        }
        1 => {
            if !last && e > 1 {
                for s in 0..steps {
                    let a = [0.9, 0.25, 0.5, 0.35][s % 4];
                    hit(out, at(s), 4, a * if e == 3 { 1.0 } else { 0.6 });
                }
            }
        }
        2 => {
            let b = 36 + r - if r > 6 { 12 } else { 0 };
            if last || e == 1 {
                note(out, t0, bar as f32 * 0.9, b, 0.9, 0);
            } else {
                for s in (0..steps).step_by(if e == 3 { 2 } else { half / 2 }) {
                    note(out, at(s), st as f32 * 1.7, if s + 2 >= steps { b + 7 } else { b }, 0.9, 0);
                }
            }
        }
        3 => {
            let c = 60 + r - if r > 7 { 12 } else { 0 };
            for s in if last || e == 1 { vec![0] } else { vec![0, half / 2 + 2, half + half / 2] } {
                for iv in [0, third, 7, 12] {
                    note(out, at(s), if last { bar as f32 } else { st as f32 * 4.0 }, c + iv, 0.35, 1);
                }
            }
        }
        4 => {
            if e >= 2 && !last {
                let c = 64 + (r + 8) % 12 - 8;
                let seq = [0, 7, 12, 7, 12 + third, 12, 7, 12];
                for (k, s) in (0..steps).step_by(2).enumerate() {
                    let iv = seq[k % 8];
                    note(out, at(s), st as f32 * 1.8, c + iv, if e == 3 { 0.5 } else { 0.3 }, 2);
                }
            }
        }
        _ => {
            if e != 2 || last {
                let c = 60 + r - if r > 7 { 12 } else { 0 };
                for iv in [0, 7, 12 + third] {
                    note(out, t0, bar as f32 * 0.95, c + iv, 0.4, 3);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pads_loop_without_a_step() {
        let p = pad(0, 3, 44100);
        let n = p.l.len();
        let usual = p.l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!((p.l[0] - p.l[n - 1]).abs() <= usual * 1.5);
    }
    /// The accent is the higher note, and every other click is one and the same low note.
    #[test]
    fn metronome_has_two_notes() {
        let pitch = |x: &[f32]| x[..960].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() * 50;
        for rate in [44100, 48000, 96000] {
            let c: Vec<_> = (0..4).map(|l| click(METRONOME, l, rate)).collect();
            assert!(c[1] == c[2] && c[2] == c[3] && c[0] != c[1]);
            assert!(c.iter().all(|x| (x.len() as f32 / rate as f32 - 0.048).abs() < 0.001));
        }
        // counted over 20 ms at 48 kHz
        assert_eq!((pitch(&click(METRONOME, 0, 48000)) / 100, pitch(&click(METRONOME, 1, 48000)) / 100), (13, 10));
    }
    #[test]
    fn every_click_sounds() {
        for s in 0..CLICK_SOUNDS.len() {
            for l in 0..4 {
                let c = click(s, l, 48000);
                assert!(c.iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.1);
                assert!(c.last().unwrap().abs() < 0.01);
            }
        }
    }
}
