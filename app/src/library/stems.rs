//! Bringing the person's own stems in: reading files, guessing what they are, and the song library.
use crate::library::ableton::{self, Plan};
use crate::library::detect::{self, Traits};
use crate::library::{kit, playback};
use crate::model::*;
use eframe::egui::{Color32, ColorImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

pub const EXTS: [&str; 10] = ["wav", "mp3", "m4a", "aac", "flac", "aif", "aiff", "ogg", "caf", "mp4"];
/// Points in the small waveform of a stem.
pub const DOTS: usize = 400;
/// The player's limit.
pub const MAX_STEMS: usize = 64;

/// How far a long job is.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub all: AtomicUsize,
    pub stop: AtomicBool,
}

/// One file on its way into a song.
#[derive(Clone)]
pub struct Stem {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
    pub kind: String,
    pub bus: usize,
    pub on: bool,
    pub secs: f64,
    pub rate: u32,
    pub ch: usize,
    pub bytes: u64,
    pub wave: Vec<u8>,
    pub peak: f32,
    /// seconds before anything is heard
    pub quiet: f64,
    /// why it can't be used
    pub bad: Option<Msg>,
    /// the stem it is an exact copy of
    pub same: Option<String>,
    /// tells files apart by their sound
    pub print: u64,
    pub click: Option<(f64, f64)>,
    pub traits: Traits,
    /// how it stood in the project it came from
    pub vol: Option<f32>,
    pub pan: f32,
    pub mute: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// an Ableton project says so
    Project,
    Click,
    Name,
    Ear,
}
/// A song being put together.
#[derive(Clone)]
pub struct Draft {
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<ColorImage>>,
    pub bpm: f64,
    pub num: u8,
    pub den: u8,
    pub first: f64,
    pub key: u8,
    pub minor: bool,
    /// what was found, kept to show it and to go back to it
    pub tempo_from: Option<(How, f64, f64)>,
    pub key_from: Option<(How, u8, bool)>,
    pub skip: bool,
    pub click: bool,
    pub guide: bool,
    pub stems: Vec<Stem>,
    /// sections and more, when it comes from a project
    pub plan: Option<Plan>,
}

fn is_hidden(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}
pub fn is_audio(p: &Path) -> bool {
    !is_hidden(p) && p.extension().is_some_and(|e| EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}
/// Folder names that only hold stems and say nothing about the song.
fn is_plain_folder(n: &str) -> bool {
    ["stems", "stem", "audio", "wav", "wavs", "mp3", "tracks", "multitrack", "multitracks", "audio files", "bounces", "export"].contains(&n.trim().to_lowercase().as_str())
}
fn collect(dir: &Path, out: &mut Vec<(String, Vec<PathBuf>)>, projects: &mut Vec<PathBuf>, depth: usize) {
    if let Some(als) = ableton::in_folder(dir) {
        // the audio in a project's folder belongs to the project
        return projects.push(als);
    }
    let mut l: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !is_hidden(p)).collect();
    l.sort_by_key(|p| natural(&p.to_string_lossy()));
    let files: Vec<_> = l.iter().filter(|p| is_audio(p)).cloned().collect();
    if !files.is_empty() {
        out.push((folder_name(dir), files));
    }
    if depth < 4 {
        l.iter().filter(|p| p.is_dir()).for_each(|p| collect(p, out, projects, depth + 1));
    }
}
fn folder_name(dir: &Path) -> String {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let n = name(dir);
    match dir.parent().map(name) {
        Some(up) if is_plain_folder(&n) && !up.is_empty() => up,
        _ => n,
    }
}
/// "2 Bass" comes before "10 Keys".
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out = vec![];
    let (mut num, mut txt) = (String::new(), String::new());
    for c in s.to_lowercase().chars() {
        if c.is_ascii_digit() && num.len() < 18 {
            if !txt.is_empty() {
                out.push((0, std::mem::take(&mut txt)));
            }
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push((num.parse().unwrap_or(0), String::new()));
                num.clear();
            }
            txt.push(c);
        }
    }
    out.push((num.parse().unwrap_or(0), txt));
    out
}
/// Loose files make one song; every folder makes its own. The second part counts files that can't be
/// used, the third has the Ableton projects.
#[allow(clippy::type_complexity)]
pub fn group(paths: &[PathBuf]) -> (Vec<(String, Vec<PathBuf>)>, Vec<String>, Vec<PathBuf>) {
    let (mut groups, mut loose, mut other, mut projects) = (vec![], vec![], vec![], vec![]);
    for p in paths {
        if ableton::is_project(p) {
            projects.push(p.clone());
        } else if p.is_dir() {
            collect(p, &mut groups, &mut projects, 0);
        } else if is_audio(p) {
            loose.push(p.clone());
        } else if !is_hidden(p) {
            other.push(p.file_name().unwrap_or_default().to_string_lossy().to_string());
        }
    }
    if !loose.is_empty() {
        loose.sort_by_key(|p| natural(&p.to_string_lossy()));
        let one = loose.len() == 1;
        let name = if one { loose[0].file_stem().unwrap_or_default().to_string_lossy().into() } else { shared_name(&loose).or_else(|| loose[0].parent().map(folder_name)).unwrap_or_default() };
        groups.push((name, loose));
    }
    (groups, other, projects)
}

/// How many letters all the names start with, in whole words.
fn shared(names: &[String]) -> usize {
    let first: Vec<char> = names.first().map(|n| n.chars().collect()).unwrap_or_default();
    let mut n = if names.len() > 1 { first.len() } else { 0 };
    for x in names {
        n = n.min(first.iter().zip(x.chars()).take_while(|(a, b)| **a == *b).count());
    }
    // only whole words; Thai marks belong to the letter before them
    let inside = |c: char| c.is_alphanumeric() || ('\u{e31}'..='\u{e4e}').contains(&c);
    while n > 0 && inside(first[n - 1]) {
        n -= 1;
    }
    n
}
/// "My Song" from "My Song - Drums" and "My Song - Bass".
fn shared_name(files: &[PathBuf]) -> Option<String> {
    let names: Vec<String> = files.iter().map(|f| f.file_stem().unwrap_or_default().to_string_lossy().into()).collect();
    let n = shared(&names);
    let s: String = names.first()?.chars().take(n).collect();
    let s = s.trim_matches(|c: char| c == ' ' || c == '-' || c == '_' || c == '.').to_string();
    (s.chars().filter(|c| c.is_alphabetic()).count() >= 2).then_some(s)
}
/// Takes the part the names share off the front ("My Song - Drums" becomes "Drums"), and track numbers.
pub fn short_names(names: &[String]) -> Vec<String> {
    let n = shared(names);
    let edge = |c: char| c == ' ' || c == '-' || c == '_' || c == '.';
    names
        .iter()
        .map(|x| {
            let s: String = x.chars().skip(n).collect();
            let s = s.trim_matches(edge);
            let t = s.trim_start_matches(|c: char| c.is_ascii_digit());
            // "01 Kick" and "3. Bass", but not "808" or "12 string"
            let lead = s.len() - t.len();
            let numbered = names.len() > 1 && lead > 0 && lead <= 2 && t.starts_with(edge) && (s.starts_with('0') || t.trim_matches(edge).to_lowercase() != "string");
            let s = if numbered { t.trim_matches(edge) } else { s };
            if s.is_empty() { x.clone() } else { s.replace('_', " ") }
        })
        .collect()
}
fn reason(e: &str) -> Msg {
    // the decoder's own words help only when the file itself is out of reach
    match e.rsplit(": ").next().unwrap_or(e) {
        e if e.contains("os error") => msg!("เปิดไฟล์นี้ไม่ได้ · {why}", "Can't open this file · {why}", why = e),
        _ => msg!("เปิดไฟล์นี้ไม่ได้ · ไฟล์เสียหรือเป็นชนิดที่ไม่รองรับ", "Can't open this file · damaged, or a kind that isn't supported"),
    }
}
/// A stem nobody has listened to yet.
pub fn unread(path: &Path, name: String) -> Stem {
    let kind = kit::guess(&name);
    Stem {
        id: new_id(),
        name,
        path: path.into(),
        kind: kind.into(),
        bus: kit::part(kind).bus,
        on: true,
        secs: 0.0,
        rate: 0,
        ch: 0,
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        wave: vec![],
        peak: 0.0,
        quiet: 0.0,
        bad: None,
        same: None,
        print: 0,
        click: None,
        traits: Traits::default(),
        vol: None,
        pan: 0.0,
        mute: false,
    }
}
pub fn read_stem(path: &Path, name: String) -> Stem {
    let mut s = unread(path, name);
    let (x, ch, rate) = match crate::sound::pcm::decode(path) {
        Ok(d) => d,
        Err(e) => {
            s.bad = Some(reason(&e));
            s.on = false;
            return s;
        }
    };
    s.print = x.iter().fold(x.len() as u64, |a, v| (a.rotate_left(5) ^ v.to_bits() as u64).wrapping_mul(0x517c_c1b7_2722_0a95));
    let frames = x.len() / ch;
    (s.secs, s.rate) = (frames as f64 / rate as f64, rate);
    s.ch = if ch == 2 && x.chunks_exact(2).any(|f| (f[0] - f[1]).abs() > 1e-4) { 2 } else { 1 };
    let per = frames.div_ceil(DOTS).max(1) * ch;
    let tops: Vec<f32> = x.chunks(per).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
    s.peak = tops.iter().cloned().fold(0.0, f32::max);
    s.wave = tops.iter().map(|v| (v / s.peak.max(1e-6) * 255.0) as u8).collect();
    if s.peak < 0.0005 {
        // nothing on it: offered, but not ticked
        s.on = false;
        return s;
    }
    let gate = (s.peak * 0.03).max(0.001);
    s.quiet = x.iter().position(|v| v.abs() > gate).unwrap_or(0) as f64 / ch as f64 / rate as f64;
    // both, since the person may say it is a click after all
    s.click = crate::sound::pcm::detect_click(&x, ch, rate);
    s.traits = detect::traits(&x, ch, rate);
    s
}
pub fn read_stems(files: &[PathBuf], pr: &Progress) -> Vec<Stem> {
    let names: Vec<String> = files.iter().map(|f| f.file_stem().unwrap_or_default().to_string_lossy().into()).collect();
    let l: Vec<(PathBuf, String)> = files.iter().cloned().zip(short_names(&names)).collect();
    read_named(&l, pr)
}
/// The same for files whose names are known.
pub fn read_named(files: &[(PathBuf, String)], pr: &Progress) -> Vec<Stem> {
    // long files take a lot of memory while they are open, so only a few at a time
    let pool = rayon::ThreadPoolBuilder::new().num_threads(std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4)).build();
    let job = || {
        files
            .par_iter()
            .filter(|_| !pr.stop.load(Relaxed))
            .map(|(f, n)| {
                let s = read_stem(f, n.clone());
                pr.done.fetch_add(1, Relaxed);
                s
            })
            .collect()
    };
    match pool {
        Ok(p) => p.install(job),
        Err(_) => vec![],
    }
}
/// Marks exact copies, so the same part isn't played twice as loud.
pub fn mark_copies(l: &mut [Stem]) {
    for i in 0..l.len() {
        let (before, rest) = l.split_at_mut(i);
        let s = &mut rest[0];
        let was = s.same.take();
        if s.bad.is_some() || s.peak < 0.0005 {
            continue;
        }
        s.same = before.iter().find(|o| o.path == s.path || (o.print == s.print && o.secs == s.secs)).map(|o| o.name.clone());
        if s.same.is_some() && was.is_none() {
            s.on = false;
        }
    }
}
/// Tempo with its beat, and key, from what the stems sound like.
pub fn listen(l: &[(usize, &Traits)], known: Option<f64>) -> (Option<(f64, f64)>, Option<(u8, bool)>) {
    let len = l.iter().map(|t| t.1.flux.len()).max().unwrap_or(0);
    let fps = l.iter().map(|t| t.1.fps).fold(0.0, f64::max);
    let beaty = |b: usize| matches!(b, B_DRUMS | B_PERC | B_LOOPS);
    let drums = l.iter().any(|t| beaty(t.0));
    let mut flux = vec![0.0f32; len];
    let mut chroma = [0.0f32; 12];
    let tuneless = |b: usize| is_unpitched(b) || b == 13;
    let tuned = l.iter().any(|t| !tuneless(t.0));
    let mut close = [0.0f32; 12];
    let end = l.iter().filter(|t| !tuneless(t.0)).map(|t| t.1.end).fold(0.0, f64::max);
    for (b, t) in l {
        // voices breathe between beats; with drums there, the drums decide
        let k = if *b == B_GUIDE || *b == B_CLICK { 0.0 } else if beaty(*b) || !drums { 1.0 } else if *b == 12 { 0.0 } else { 0.25 };
        // files of another sample rate have hops of nearly, not exactly, the same length
        let step = t.fps / fps.max(1e-9);
        if k > 0.0 {
            for (i, f) in flux.iter_mut().enumerate() {
                *f += k * t.flux.get((i as f64 * step).round() as usize).copied().unwrap_or(0.0);
            }
        }
        if !(tuned && tuneless(*b)) {
            let sum = t.chroma.iter().sum::<f32>().max(1e-6);
            (0..12).for_each(|i| chroma[i] += t.chroma[i] / sum.sqrt());
            if t.end > end - 3.0 {
                (0..12).for_each(|i| close[i] += t.close[i]);
            }
        }
    }
    let k = if tuned && chroma.iter().any(|c| *c > 0.0) { detect::key(&chroma, &close) } else { None };
    (detect::pulse(&flux, fps, known), k)
}
/// Title, artist and picture kept inside the files themselves.
fn tags(p: &Path) -> (Option<String>, Option<String>, Option<Vec<u8>>) {
    use symphonia::core::{io::MediaSourceStream, meta::StandardTagKey, probe::Hint};
    let mut out = (None, None, None);
    let Ok(f) = std::fs::File::open(p) else { return out };
    let mut hint = Hint::new();
    if let Some(e) = p.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let Ok(mut pr) = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(f), Default::default()), &Default::default(), &Default::default()) else { return out };
    let mut take = |r: &symphonia::core::meta::MetadataRevision| {
        for t in r.tags() {
            let v = t.value.to_string().trim().to_string();
            match t.std_key {
                Some(StandardTagKey::TrackTitle) if !v.is_empty() => out.0 = Some(v),
                Some(StandardTagKey::Artist) if !v.is_empty() => out.1 = Some(v),
                _ => {}
            }
        }
        if let Some(v) = r.visuals().first() {
            out.2 = Some(v.data.to_vec());
        }
    };
    if let Some(m) = pr.metadata.get().as_ref().and_then(|m| m.current()) {
        take(m);
    }
    if let Some(m) = pr.format.metadata().current() {
        take(m);
    }
    out
}
/// A picture small enough to keep, from the bytes of a PNG or JPEG file.
pub fn picture(bytes: &[u8]) -> Option<ColorImage> {
    let i = image::load_from_memory(bytes).ok()?.thumbnail(640, 640).to_rgba8();
    let size = [i.width() as usize, i.height() as usize];
    Some(ColorImage::new(size, i.pixels().map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])).collect()))
}

pub fn save_picture(p: &Path, c: &ColorImage) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let px: Vec<u8> = c.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    image::save_buffer(p, &px, c.size[0] as u32, c.size[1] as u32, image::ExtendedColorType::Rgba8).map_err(std::io::Error::other)
}

impl Draft {
    pub fn new(folder: &str, stems: Vec<Stem>) -> Draft {
        let mut d = Draft {
            title: detect::clean_title(folder),
            artist: String::new(),
            cover: None,
            bpm: 120.0,
            num: 4,
            den: 4,
            first: 0.0,
            key: 0,
            minor: false,
            tempo_from: None,
            key_from: None,
            skip: false,
            click: false,
            guide: false,
            stems,
            plan: None,
        };
        if let Some((a, b)) = d.title.clone().split_once(" - ") {
            (d.title, d.artist) = (a.trim().into(), b.trim().into());
        }
        let files: Vec<PathBuf> = d.stems.iter().filter(|s| s.bad.is_none()).map(|s| s.path.clone()).collect();
        if let Some(f) = files.first() {
            let (t, a, pic) = tags(f);
            if files.len() == 1 {
                // a finished song knows its own name better than its file does
                d.title = t.unwrap_or(d.title);
            }
            d.artist = a.unwrap_or(d.artist);
            d.cover = pic.and_then(|p| picture(&p)).map(Arc::new);
        }
        // a picture lying next to the stems
        if d.cover.is_none() {
            let dir = files.first().and_then(|f| f.parent());
            let pic = dir.into_iter().flat_map(|p| ["cover.jpg", "cover.png", "folder.jpg", "artwork.jpg", "artwork.png"].map(|n| p.join(n))).find(|p| p.exists());
            d.cover = pic.and_then(|p| std::fs::read(p).ok()).and_then(|b| picture(&b)).map(Arc::new);
        }
        if d.title.is_empty() {
            d.title = "Untitled".into();
        }
        mark_copies(&mut d.stems);
        if let ([s], true) = (&mut d.stems[..], files.len() == 1) {
            // one file by itself is the whole song, not a silent reference for others
            if s.kind == "mix" || s.kind == "other" {
                (s.kind, s.bus) = ("inst".into(), kit::part("inst").bus);
            }
        }
        d.sort();
        let said = d.written(folder);
        d.detect(said);
        // a band needs a click and to hear what comes next, unless the files bring their own
        (d.click, d.guide) = (!d.brings(B_CLICK), !d.brings(B_GUIDE));
        d
    }
    /// Is one of the ticked stems on this bus?
    pub fn brings(&self, bus: usize) -> bool {
        self.used().any(|s| s.bus == bus)
    }
    /// A song from an Ableton project.
    pub fn planned(name: &str, stems: Vec<Stem>, plan: Plan) -> Draft {
        let mut d = Draft::new(name, stems);
        d.plan = Some(plan);
        d.detect((None, None));
        d
    }
    fn written(&self, folder: &str) -> (Option<f64>, Option<(u8, bool)>) {
        let mut w = detect::written(folder);
        for s in &self.stems {
            let x = detect::written(&s.path.file_stem().unwrap_or_default().to_string_lossy());
            w = (w.0.or(x.0), w.1.or(x.1));
        }
        w
    }
    pub fn sort(&mut self) {
        // usable first, then in the mixer's usual order
        self.stems.sort_by_key(|s| (s.bad.is_some(), s.bus));
    }
    /// Works out tempo, first beat and key again from the ticked stems.
    pub fn detect(&mut self, said: (Option<f64>, Option<(u8, bool)>)) {
        let l: Vec<&Stem> = self.stems.iter().filter(|s| s.on && s.bad.is_none()).collect();
        let click = l.iter().filter(|s| s.bus == B_CLICK).find_map(|s| s.click);
        let t: Vec<(usize, &Traits)> = l.iter().map(|s| (s.bus, &s.traits)).collect();
        let (beat, key) = listen(&t, said.0);
        let start = self.sound();
        // stems from a studio program begin on bar one, sound or not; otherwise the first beat
        // at or after the first sound
        let from = |bpm: f64, at: f64| {
            let b = 60.0 / bpm;
            if at < 0.025 || b - at < 0.025 {
                return 0.0;
            }
            at + ((start - 0.05 - at) / b).ceil().max(0.0) * b
        };
        let project = self.plan.as_ref().and_then(|p| p.tempos.first()).copied();
        if let Some(t) = project {
            (self.num, self.den) = (t.num, t.den);
        }
        self.tempo_from = match (click, said.0, beat) {
            _ if project.is_some() => project.map(|t| (How::Project, t.bpm, t.time)),
            (Some((b, f)), _, _) => Some((How::Click, b, f)),
            (_, Some(b), Some((_, at))) => Some((How::Name, b, from(b, at))),
            (_, Some(b), None) => Some((How::Name, b, start)),
            (_, _, Some((b, at))) => Some((How::Ear, b, from(b, at))),
            _ => None,
        };
        let told = self.plan.as_ref().and_then(|p| p.key).map(|k| (How::Project, k.0, k.1));
        self.key_from = told.or(said.1.map(|k| (How::Name, k.0, k.1))).or(key.map(|k| (How::Ear, k.0, k.1)));
        if let Some((_, b, f)) = self.tempo_from {
            (self.bpm, self.first) = (b.clamp(30.0, 300.0), f);
        }
        if let Some((_, k, m)) = self.key_from {
            (self.key, self.minor) = (k, m);
        }
    }
    pub fn redetect(&mut self) {
        self.detect(self.written(""));
    }
    pub fn used(&self) -> impl Iterator<Item = &Stem> {
        self.stems.iter().filter(|s| s.on && s.bad.is_none())
    }
    pub fn secs(&self) -> f64 {
        self.used().map(|s| s.secs).fold(self.plan.as_ref().map_or(0.0, |p| p.secs), f64::max)
    }
    /// When the first ticked stem starts to sound.
    pub fn sound(&self) -> f64 {
        let l = |f: &dyn Fn(&Stem) -> bool| self.used().filter(|s| f(s) && s.peak >= 0.0005).map(|s| s.quiet).fold(f64::INFINITY, f64::min);
        let music = l(&|s| s.bus != B_CLICK && s.bus != B_GUIDE);
        let any = l(&|_| true);
        if music.is_finite() { music } else if any.is_finite() { any } else { 0.0 }
    }
    pub fn tempo(&self) -> Tempo {
        Tempo { time: self.first.max(0.0), bpm: self.bpm, num: self.num, den: self.den }
    }
    pub fn tracks(&self, vol: f32) -> Vec<Track> {
        self.used().take(MAX_STEMS).map(|s| Track { id: new_id(), name: s.name.trim().into(), path: s.path.clone(), bus: s.bus, vol: s.vol.unwrap_or(vol), pan: s.pan, mute: s.mute, kind: s.kind.clone(), ..Default::default() }).collect()
    }
    pub fn song(&self, vol: f32) -> Song {
        let mut s = Song {
            title: self.title.trim().into(),
            artist: self.artist.trim().into(),
            duration: self.secs(),
            key: self.key,
            key_orig: self.key,
            minor: self.minor,
            bpm: self.bpm,
            tempos: vec![self.tempo()],
            click: self.click,
            voice_guide: self.guide,
            tracks: self.tracks(vol),
            start_point: self.skip.then(|| self.sound()).filter(|v| *v > 0.05 && *v < self.secs() - 1.0),
            ..Default::default()
        };
        if s.title.is_empty() {
            s.title = "Untitled".into();
        }
        if let Some(p) = &self.plan {
            (s.sections, s.autos, s.end_fade) = (p.sections.clone(), p.autos.clone(), p.end_fade);
            s.master = p.master.unwrap_or(s.master);
            if p.tempos.first() == Some(&self.tempo()) {
                s.tempos = p.tempos.clone();
            }
        }
        s.make_whole_map();
        s
    }
}
/// Reads everything; `None` when it was called off.
pub fn read(paths: &[PathBuf], pr: &Progress) -> Option<(Vec<Draft>, Vec<String>)> {
    let (groups, mut other, projects) = group(paths);
    pr.all.store(groups.iter().map(|g| g.1.len()).sum(), Relaxed);
    let mut out = vec![];
    for (name, files) in groups {
        let stems = read_stems(&files, pr);
        if pr.stop.load(Relaxed) {
            return None;
        }
        out.push(Draft::new(&name, stems));
    }
    for p in projects {
        match ableton::open(&p, pr) {
            Some((stems, plan)) => out.push(Draft::planned(&p.file_stem().unwrap_or_default().to_string_lossy(), stems, plan)),
            None if pr.stop.load(Relaxed) => {
                out.iter().filter_map(|d| d.plan.as_ref()).for_each(ableton::clear);
                return None;
            }
            None => other.push(p.file_name().unwrap_or_default().to_string_lossy().to_string()),
        }
    }
    Some((out, other))
}

/// A stretch of some files mixed to one ear, with clicks on the beat when a tempo is given.
pub fn audition(files: &[PathBuf], from: f64, secs: f64, rate: u32, beat: Option<(Tempo, usize)>) -> Result<Vec<f32>, Msg> {
    let l: Vec<Result<Vec<f32>, String>> = files
        .par_iter()
        .map(|p| {
            let (x, ch, r) = crate::sound::pcm::decode(p)?;
            let a = ((from * r as f64) as usize * ch).min(x.len());
            let b = (a + (secs * r as f64) as usize * ch).min(x.len());
            let mono: Vec<f32> = x[a..b].chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
            Ok(if r == rate { mono } else { crate::sound::pcm::resample(&mono, 1, r, rate) })
        })
        .collect();
    let mut out: Vec<f32> = vec![];
    for x in l {
        let x = x.map_err(|e| reason(&e))?;
        out.resize(out.len().max(x.len()), 0.0);
        out.iter_mut().zip(&x).for_each(|(o, v)| *o += v);
    }
    let top = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if top > 0.7 {
        out.iter_mut().for_each(|v| *v *= 0.7 / top);
    }
    if let Some((t, sound)) = beat {
        let c: [Vec<f32>; 3] = std::array::from_fn(|l| crate::sound::synth::click(sound, l, rate));
        let b = t.beat_secs();
        let mut k = ((from - t.time) / b).ceil() as i64;
        loop {
            let at = ((t.time + k as f64 * b - from) * rate as f64).round() as usize;
            if at >= out.len() {
                break;
            }
            let l = t.click_level(k.rem_euclid(t.num.max(1) as i64) as u8) as usize % 4;
            let g = [0.8, 0.8, 0.5][l];
            out[at..].iter_mut().zip(&c[l]).for_each(|(o, s)| *o += s * g);
            k += 1;
        }
    }
    Ok(out)
}

// ---------- the library ----------
pub fn library_dir() -> PathBuf {
    data_dir().join("library")
}
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub song: Song,
    /// bytes of audio kept in the app's own folder
    pub bytes: u64,
    pub missing: bool,
}
#[derive(Serialize, Deserialize)]
struct Saved {
    song: Song,
}
/// A name every system takes for a file.
pub fn clean(s: &str) -> String {
    let c: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(60).collect();
    let c = c.trim_matches(|c| c == '.' || c == ' ').to_string();
    if c.is_empty() { "track".into() } else { c }
}
/// Puts copies of files that live elsewhere into the song's own folder and points the tracks there.
/// Files the app made from a project always move there, and those in Playback's folder are always copied, as they go
/// when Playback lets go of them. Others only when `all` says so.
fn bring(dir: &Path, tracks: &mut [Track], all: bool, pr: &Progress) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let made = ableton::made_dir();
    for t in tracks.iter_mut().filter(|t| !t.path.starts_with(dir) && (all || t.path.starts_with(&made) || playback::is_theirs(&t.path))) {
        let ext = t.path.extension().unwrap_or_default().to_string_lossy().to_string();
        // a new name every time: other setlists may still play the file it replaces
        let to = dir.join(format!("{} {:x}.{ext}", clean(&t.name), new_id() % 0xfff_ffff));
        let half = to.with_extension("part");
        if t.path.starts_with(&made) {
            // straight across, without needing the room twice
            std::fs::rename(&t.path, &to)?;
        } else {
            std::fs::copy(&t.path, &half)?;
            std::fs::rename(&half, &to)?;
        }
        t.path = to;
        pr.done.fetch_add(1, Relaxed);
    }
    Ok(())
}
/// Keeps a song in the library, with copies of its files when asked. Sets its place there.
pub fn keep(s: &mut Song, copies: bool, cover: Option<&ColorImage>, pr: &Progress) -> std::io::Result<()> {
    let new = s.lib == 0;
    if new {
        s.lib = new_id();
    }
    let dir = library_dir().join(s.lib.to_string());
    let r = keep_in(&dir, s, copies, cover, pr);
    if new && r.is_err() {
        // half a song is no use; this folder was made just now
        let _ = std::fs::remove_dir_all(dir);
    }
    r
}
fn keep_in(dir: &Path, s: &mut Song, copies: bool, cover: Option<&ColorImage>, pr: &Progress) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    bring(dir, &mut s.tracks, copies, pr)?;
    if let Some(c) = cover {
        let p = dir.join(format!("cover {:x}.png", new_id()));
        save_picture(&p, c)?;
        s.cover = Some(p);
    }
    write_entry(s)
}
fn write_entry(s: &Song) -> std::io::Result<()> {
    let dir = library_dir().join(s.lib.to_string());
    let mut k = s.clone();
    // the folder can move with the rest of the app's data
    let short = |p: &mut PathBuf| {
        if let Ok(r) = p.strip_prefix(&dir) {
            *p = r.to_path_buf();
        }
    };
    k.tracks.iter_mut().for_each(|t| short(&mut t.path));
    k.cover.iter_mut().for_each(short);
    save_json(&dir.join("song.json"), &Saved { song: k })
}
fn read_entry(dir: &Path) -> Option<Song> {
    let mut s: Song = load_json::<Saved>(&dir.join("song.json"))?.song;
    let long = |p: &mut PathBuf| {
        if p.is_relative() {
            *p = dir.join(&*p);
        }
    };
    s.tracks.iter_mut().for_each(|t| long(&mut t.path));
    s.cover.iter_mut().for_each(long);
    s.lib = dir.file_name()?.to_str()?.parse().ok()?;
    s.mend_bare();
    Some(s)
}
pub fn library() -> Vec<Entry> {
    let mut l: Vec<Entry> = std::fs::read_dir(library_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let song = read_entry(&dir)?;
            let bytes = std::fs::read_dir(&dir).ok()?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
            Some(Entry { missing: song.tracks.iter().any(|t| !t.path.exists()), song, bytes })
        })
        .collect();
    l.sort_by_key(|e| (e.song.title.to_lowercase(), e.song.artist.to_lowercase()));
    l
}
/// Adds tracks to a kept song, or gives one of them another file. Returns the tracks with their final paths.
pub fn change(lib: u64, mut tracks: Vec<Track>, secs: f64, pr: &Progress) -> std::io::Result<Vec<Track>> {
    let dir = library_dir().join(lib.to_string());
    let Some(mut s) = read_entry(&dir) else { return Ok(tracks) };
    if s.tracks.iter().all(|t| t.path.starts_with(&dir)) {
        bring(&dir, &mut tracks, true, pr)?;
    }
    for t in &tracks {
        match s.tracks.iter_mut().find(|o| o.id == t.id) {
            Some(o) => o.path = t.path.clone(),
            None => s.tracks.push(t.clone()),
        }
    }
    grow(&mut s, secs);
    write_entry(&s)?;
    Ok(tracks)
}
/// Makes room for a longer file.
pub fn grow(s: &mut Song, secs: f64) {
    if secs <= s.duration + 0.05 {
        return;
    }
    let whole = s.map_is_default() || s.sections.is_empty();
    s.duration = secs;
    if whole {
        if let Some(l) = s.sections.last_mut() {
            l.end = secs;
        }
        s.make_whole_map();
        s.default_sections = s.sections.clone();
    }
}
/// Titles of saved setlists that play files from a kept song.
pub fn users(lib: u64, open: &Setlist) -> Vec<String> {
    let dir = library_dir().join(lib.to_string());
    let uses = |s: &Setlist| s.songs.iter().any(|x| x.tracks.iter().any(|t| t.path.starts_with(&dir)));
    let mut l: Vec<String> = std::fs::read_dir(data_dir().join("setlists"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| load_json::<Setlist>(&e.path()))
        .filter(|s| s.id != open.id && uses(s))
        .map(|s| s.title)
        .collect();
    if uses(open) {
        l.insert(0, open.title.clone());
    }
    l
}
/// Removes a kept song and the copies in its folder. The files it came from are never touched.
pub fn forget(lib: u64) -> std::io::Result<()> {
    let dir = library_dir().join(lib.to_string());
    if lib == 0 || !dir.join("song.json").exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stem(name: &str, bus: usize, secs: f64) -> Stem {
        Stem { id: new_id(), name: name.into(), path: name.into(), kind: kit::guess(name).into(), bus, on: true, secs, rate: 44100, ch: 1, bytes: 9, wave: vec![9; 9], peak: 0.5, quiet: 1.5, bad: None, same: None, print: name.len() as u64, click: None, traits: Traits::default(), vol: None, pan: 0.0, mute: false }
    }
    #[test]
    fn names_lose_the_shared_part() {
        let f = |v: &[&str]| short_names(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(f(&["My Song - Drums", "My Song - Drum Loop", "My Song - Bass"]), ["Drums", "Drum Loop", "Bass"]);
        assert_eq!(f(&["Solo take"]), ["Solo take"]);
        assert_eq!(f(&["01 Kick", "02_Snare_Top", "10. Bass"]), ["Kick", "Snare Top", "Bass"]);
        assert_eq!(f(&["808 Bass", "12 string"]), ["808 Bass", "12 string"]);
        assert_eq!(f(&["05 EG 1", "06 Strings"]), ["EG 1", "Strings"]);
        assert_eq!(f(&["เพลง กลอง", "เพลง กีตาร์"]), ["กลอง", "กีตาร์"]);
    }
    #[test]
    fn loose_files_name_their_song() {
        let f = |v: &[&str]| shared_name(&v.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(f(&["x/My Song - Drums.wav", "x/My Song - Bass.wav"]).as_deref(), Some("My Song"));
        assert_eq!(f(&["x/01 Drums.wav", "x/02 Bass.wav"]), None);
    }
    #[test]
    fn order_is_natural() {
        let mut l = ["10 Keys", "2 Bass", "1 Drums"];
        l.sort_by_key(|s| natural(s));
        assert_eq!(l, ["1 Drums", "2 Bass", "10 Keys"]);
    }
    #[test]
    fn drafts_become_songs() {
        let mut d = Draft::new("My Song - Some Band - 134bpm - F", vec![stem("Bass", 5, 60.0), stem("Drums", 2, 61.0), stem("Broken", 18, 0.0)]);
        assert_eq!((d.title.as_str(), d.artist.as_str(), d.bpm, d.key, d.minor), ("My Song", "Some Band", 134.0, 5, false));
        assert_eq!(d.tempo_from.map(|t| t.0), Some(How::Name));
        d.stems[2].bad = Some(Msg::raw("x"));
        d.skip = true;
        let s = d.song(0.8);
        assert_eq!(s.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Drums", "Bass"]);
        assert_eq!((s.duration, s.start_point, s.bpm, s.key_orig), (61.0, Some(1.5), 134.0, 5));
        assert!(s.map_is_default() && s.tracks[0].vol == 0.8);
        d.stems.iter_mut().for_each(|s| s.on = false);
        assert_eq!((d.secs(), d.sound().is_finite()), (0.0, true));
    }
    #[test]
    fn copies_are_unticked_once() {
        let mut l = vec![stem("Bass", 5, 60.0), stem("Copy", 5, 60.0)];
        mark_copies(&mut l);
        assert_eq!((l[1].same.as_deref(), l[1].on, l[0].on), (Some("Bass"), false, true));
        l[1].on = true;
        mark_copies(&mut l);
        assert!(l[1].on, "the person's own choice stays");
    }
}
