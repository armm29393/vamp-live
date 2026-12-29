//! Songs and setlists, and everything that can be done to a song.
use super::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Track {
    pub id: u64,
    pub name: String,
    #[serde(deserialize_with = "place")]
    pub path: PathBuf,
    pub bus: usize,
    pub vol: f32,
    pub mute: bool,
    pub solo: bool,
    /// -1 left, 0 middle, 1 right
    pub pan: f32,
    /// what plays on it: a key from `kit::PARTS`, or "my:…" for the person's own types
    pub kind: String,
}
impl Default for Track {
    fn default() -> Self {
        Track { id: 0, name: String::new(), path: PathBuf::new(), bus: B_OTHER, vol: 1.0, mute: false, solo: false, pan: 0.0, kind: String::new() }
    }
}
impl Track {
    /// A click or a guide that came with the song. It has no fader of its own: the app's Click and Guide are for it as well.
    pub fn for_band(&self) -> bool {
        matches!(self.bus, B_CLICK | B_GUIDE)
    }
    /// Volume, mute, solo and balance as they are heard. What a stem for the band had as an ordinary one can't be seen any
    /// more, so its volume and solo don't count; one that was silent stays silent, until `Song::let_in`.
    pub fn mix(&self) -> (f32, bool, bool, f32) {
        if self.for_band() { (1.0, self.mute || self.vol < 0.01, false, self.pan) } else { (self.vol, self.mute, self.solo, self.pan) }
    }
}
/// A track type the person made.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct MyType {
    pub id: u64,
    pub name: String,
    pub art: u8,
    pub color: [u8; 3],
    pub bus: usize,
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Tempo {
    pub time: f64,
    pub bpm: f64,
    pub num: u8,
    pub den: u8,
}
impl Tempo {
    pub fn beat_secs(&self) -> f64 {
        60.0 / self.bpm / (self.den as f64 / 4.0)
    }
    pub fn bar_secs(&self) -> f64 {
        self.beat_secs() * self.num as f64
    }
    /// 6/8, 9/8 and 12/8 are felt in groups of three
    pub fn threes(&self) -> bool {
        self.den == 8 && self.num % 3 == 0
    }
    /// Which click a beat gets: 0-3 are accent, quarter, eighth and sixteenth of quarter-note
    /// meters. 4-7 are the same sounds in eighth-note meters: one, a new group of three, the
    /// other counts, and what falls between the counts. 8 is the one of a meter such as 7/8, which has no groups.
    pub fn click_level(&self, beat: u8) -> u8 {
        match (self.den == 8, beat) {
            (false, b) => (b != 0) as u8,
            (true, 0) => if self.threes() { 4 } else { 8 },
            (true, b) => 6 - (self.threes() && b % 3 == 0) as u8,
        }
    }
}
/// The length of the way out that is switched on in the song window, in seconds as they are heard.
pub const END_FADE: f64 = 5.0;
/// How loud each kind of click is heard: one that is muted keeps its volume for later.
pub fn heard(vols: &[f32; 4], off: &[bool; 4]) -> [f32; 4] {
    std::array::from_fn(|k| if off[k] { 0.0 } else { vols[k] })
}
/// The accent is turned all the way down, or muted: the one then sounds like the other beats.
/// A fader let go just above the bottom counts as well; that little can't be heard anyway.
pub fn no_accent(vols: &[f32; 4]) -> bool {
    vols[0] < 0.02
}
/// The meter's volumes and the sound a click from `Tempo::click_level` gets from them: (meter, sound).
pub fn click_for(level: u8, vols: &[[f32; 4]; 2]) -> (usize, usize) {
    // where the one goes without an accent: the quarters, or the plain counts where nothing else is stressed
    let (meter, l, plain) = if level == 8 { (1, 0, 2) } else { (level as usize / 4, level as usize % 4, 1) };
    (meter, if l == 0 && no_accent(&vols[meter]) { plain } else { l })
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct BusMix {
    pub vol: f32,
    pub mute: bool,
    pub solo: bool,
}
impl Default for BusMix {
    fn default() -> Self {
        BusMix { vol: 1.0, mute: false, solo: false }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Song {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub color: usize,
    pub duration: f64,
    pub key: u8,
    pub key_orig: u8,
    pub minor: bool,
    /// playing speed; the recording's own speed is `tempos[0].bpm`
    pub bpm: f64,
    pub tempos: Vec<Tempo>,
    pub tracks: Vec<Track>,
    pub sections: Vec<Section>,
    pub default_sections: Vec<Section>,
    pub autos: Vec<AutoCue>,
    pub midi: Vec<MidiCue>,
    pub voice: Vec<VoiceCue>,
    pub transition: Transition,
    pub continue_pad: bool,
    pub start_point: Option<f64>,
    pub end_point: Option<f64>,
    pub end_fade: bool,
    /// how long the music takes to come in and to go out, in seconds of the recording. `end_fade` is a way out of its own,
    /// so ask `fade` how long each really is
    pub fade_in: f64,
    pub fade_out: f64,
    /// the shape of the way in and of the way out
    pub fade_curves: [Curve; 2],
    /// play the built-in click instead of (or without) a click file
    pub click: bool,
    /// its own place in `CLICK_SOUNDS`; none: the one chosen in the settings
    pub click_sound: Option<usize>,
    /// volume of accents, quarters, eighths, sixteenths
    pub click_vols: [f32; 4],
    /// the same in 6/8 and other eighth-note meters: one, each group of three, the other
    /// counts, between the counts
    pub click_vols_8: [f32; 4],
    /// which of them are muted
    pub click_off: [bool; 4],
    pub click_off_8: [bool; 4],
    pub voice_guide: bool,
    /// bars counted before the music when the song starts with the app's click and has no Count Off
    pub lead_bars: u8,
    pub master: f32,
    pub buses: Vec<BusMix>,
    pub pad_on: bool,
    pub pad_intro_outro: bool,
    pub pad_sound: Option<usize>,
    pub pad_key: Option<u8>,
    pub smpte: bool,
    pub smpte_start: f64,
    /// a click-only song: this many bars, or repeats forever
    pub click_bars: u32,
    /// saved versions of this song's mix and map
    pub arrangements: Vec<Arrangement>,
    /// its place in the person's song library, 0 when it isn't there
    pub lib: u64,
    /// a picture the person chose
    #[serde(deserialize_with = "maybe_place")]
    pub cover: Option<PathBuf>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Arrangement {
    pub name: String,
    pub key: u8,
    pub bpm: f64,
    pub sections: Vec<Section>,
    pub autos: Vec<AutoCue>,
    pub midi: Vec<MidiCue>,
    #[serde(default)]
    pub voice: Vec<VoiceCue>,
    pub mix: Vec<(u64, f32, bool)>,
    /// `fade_in`, `fade_out` and `end_fade`; none in a version from before, which leaves them as they are
    #[serde(default)]
    pub fades: Option<(f64, f64, bool)>,
    #[serde(default)]
    pub fade_curves: Option<[Curve; 2]>,
}
impl Default for Song {
    fn default() -> Self {
        Song {
            id: new_id(),
            title: "Untitled".into(),
            artist: String::new(),
            color: 0,
            duration: 0.0,
            key: 0,
            key_orig: 0,
            minor: false,
            bpm: 120.0,
            tempos: vec![Tempo { time: 0.0, bpm: 120.0, num: 4, den: 4 }],
            tracks: vec![],
            sections: vec![],
            default_sections: vec![],
            autos: vec![],
            midi: vec![],
            voice: vec![],
            transition: Transition::CueNextSong,
            continue_pad: false,
            start_point: None,
            end_point: None,
            end_fade: false,
            fade_in: 0.0,
            fade_out: 0.0,
            fade_curves: Default::default(),
            click: false,
            click_sound: None,
            click_vols: [1.0, 0.8, 0.0, 0.0],
            click_vols_8: [1.0, 0.8, 0.6, 0.0],
            click_off: [false; 4],
            click_off_8: [false; 4],
            voice_guide: false,
            lead_bars: 2,
            master: 1.0,
            buses: vec![BusMix::default(); NBUS],
            pad_on: false,
            pad_intro_outro: false,
            pad_sound: None,
            pad_key: None,
            smpte: true,
            smpte_start: 0.0,
            click_bars: 0,
            arrangements: vec![],
            lib: 0,
            cover: None,
        }
    }
}

/// Bars offered for a click that should end by itself.
pub const CLICK_BARS: u32 = 300;
impl Song {
    /// A song without files: a click and a pad that go on until they are stopped.
    pub fn click_pad() -> Song {
        let mut s = Song { title: String::new(), click: true, voice_guide: true, lead_bars: 0, pad_on: true, ..Default::default() };
        s.fit_bare();
        s
    }
    /// No files and at most one section, so the click and pad page says all there is to say.
    pub fn is_bare(&self) -> bool {
        self.tracks.is_empty() && self.sections.len() <= 1
    }
    /// A click or a pad that goes on until it is stopped. Nothing else may end its repeat: there is no other section to go to.
    pub fn endless(&self) -> bool {
        self.is_bare() && self.sections.iter().any(|x| x.infinite)
    }
    /// Its single section: whole bars, repeated unless a number of bars was chosen.
    pub fn fit_bare(&mut self) {
        if !self.is_bare() {
            return;
        }
        let forever = !self.click || self.click_bars == 0;
        self.duration = self.tempos[0].bar_secs() * if forever { 4.0 } else { self.click_bars as f64 };
        if self.sections.is_empty() {
            // it is no part of a song, so it has no name and nothing is announced
            self.sections = vec![Section { guide: false, count_in: false, ..Section::new(Kind::Blank, 0, 0.0, 1.0) }];
        }
        let x = &mut self.sections[0];
        (x.start, x.end, x.infinite) = (0.0, self.duration, forever);
        self.default_sections = self.sections.clone();
    }
    /// The app's click or a recorded one.
    pub fn has_click(&self) -> bool {
        self.click || self.tracks.iter().any(|t| t.bus == B_CLICK)
    }
    /// Whether the click (or guide) that came with the song is on; none: it brought none.
    pub fn brought(&self, bus: usize) -> Option<bool> {
        let mut l = self.tracks.iter().filter(|t| t.for_band() && t.bus == bus).peekable();
        l.peek()?;
        Some(l.any(|t| !t.mix().1))
    }
    pub fn let_in(&mut self, bus: usize, on: bool) {
        for t in self.tracks.iter_mut().filter(|t| t.for_band() && t.bus == bus) {
            t.mute = !on;
            if on && t.vol < 0.01 {
                t.vol = 1.0;
            }
        }
    }
    /// Only a click or a pad, and nobody gave its section a name: none is shown.
    pub fn unnamed(&self) -> bool {
        self.is_bare() && self.sections.iter().all(|x| x.kind == Kind::Blank)
    }
    /// Songs with only a click used to be made with a section called Vamp.
    pub fn mend_bare(&mut self) {
        let made = |l: &[Section]| matches!(l, [x] if x.kind == Kind::Vamp && x.num == 0);
        if self.is_bare() && made(&self.sections) && made(&self.default_sections) {
            for x in self.sections.iter_mut().chain(&mut self.default_sections) {
                (x.kind, x.guide, x.count_in) = (Kind::Blank, false, false);
            }
        }
    }
    pub fn bare_name(&self) -> &'static str {
        match (self.click, self.pad_on) {
            (true, true) => "Click + Pad",
            (false, true) => "Pad",
            _ => "Click",
        }
    }
    /// This song as it is now, to come back to.
    pub fn version(&self, name: String) -> Arrangement {
        Arrangement {
            name,
            key: self.key,
            bpm: self.bpm,
            sections: self.sections.clone(),
            autos: self.autos.clone(),
            midi: self.midi.clone(),
            voice: self.voice.clone(),
            mix: self.tracks.iter().map(|t| (t.id, t.vol, t.mute)).collect(),
            fades: Some((self.fade_in, self.fade_out, self.end_fade)),
            fade_curves: Some(self.fade_curves),
        }
    }
    pub fn use_version(&mut self, k: usize) {
        let Some(a) = self.arrangements.get(k).cloned() else { return };
        (self.key, self.bpm, self.sections, self.autos, self.midi, self.voice) = (a.key, a.bpm, a.sections, a.autos, a.midi, a.voice);
        for (id, v, m) in a.mix {
            if let Some(t) = self.tracks.iter_mut().find(|t| t.id == id) {
                (t.vol, t.mute) = (v, m);
            }
        }
        if let Some(f) = a.fades {
            (self.fade_in, self.fade_out, self.end_fade) = f;
        }
        self.fade_curves = a.fade_curves.unwrap_or(self.fade_curves);
    }
    /// Where the music comes in, or goes out with `out`: the section, and from where to where in the recording a fade may
    /// reach there. The first section that isn't a count, or the last one, between the song's start and end points.
    /// A song without files has no music to fade.
    pub fn fade_room(&self, out: bool) -> Option<(usize, f64, f64)> {
        if self.tracks.is_empty() {
            return None;
        }
        let (from, to) = (self.start_point.unwrap_or(0.0), self.end_point.unwrap_or(f64::MAX));
        let mut at = 0.0;
        let mut l = vec![];
        for (i, x) in self.sections.iter().enumerate() {
            let (a, b) = (x.start + (from - at).max(0.0), x.start + (to - at).min(x.len()));
            if b > a + 1e-3 && (out || x.kind != Kind::CountOff) {
                l.push((i, a, b));
            }
            at += x.len();
        }
        if out { l.last().copied() } else { l.first().copied() }
    }
    /// How long the music takes to come in, or to go out, in seconds of the recording. Neither leaves its section, and in a song
    /// of a single one they share it.
    pub fn fade(&self, out: bool) -> f64 {
        let Some((i, a, b)) = self.fade_room(out) else { return 0.0 };
        if !out {
            return self.fade_in.clamp(0.0, b - a);
        }
        let taken = if self.fade_room(false).is_some_and(|r| r.0 == i) { self.fade(false) } else { 0.0 };
        let want = if self.end_fade { END_FADE / self.ratio() } else { self.fade_out };
        want.clamp(0.0, b - a - taken)
    }
    /// The longest it can be: up to the other one, where both are in the same section.
    pub fn fade_most(&self, out: bool) -> f64 {
        let Some((i, a, b)) = self.fade_room(out) else { return 0.0 };
        b - a - if self.fade_room(!out).is_some_and(|r| r.0 == i) { self.fade(!out) } else { 0.0 }
    }
    /// Makes a fade longer or shorter by beats.
    pub fn step_fade(&mut self, out: bool, by: i32) {
        let Some((_, a, b)) = self.fade_room(out) else { return };
        let (now, most) = (self.fade(out), self.fade_most(out));
        let secs = if out { b - self.beats_from(b - now, -by) } else { self.beats_from(a + now, by) - a };
        self.set_fade(out, secs.clamp(0.0, most));
    }
    pub fn set_fade(&mut self, out: bool, secs: f64) {
        let secs = if secs < 1e-3 { 0.0 } else { secs };
        if out {
            (self.end_fade, self.fade_out) = (false, secs);
        } else {
            self.fade_in = secs;
        }
    }
    /// How loud each kind of click is heard, for quarter-note and for eighth-note meters.
    pub fn click_levels(&self) -> [[f32; 4]; 2] {
        [heard(&self.click_vols, &self.click_off), heard(&self.click_vols_8, &self.click_off_8)]
    }
    /// Every kind of click is muted or down in one of the song's meters.
    pub fn click_silent(&self) -> bool {
        let l = self.click_levels();
        // nothing has the quarter sound in a meter such as 7/8
        self.tempos.iter().any(|t| (0..4).all(|k| l[(t.den == 8) as usize][k] < 0.02 || (k == 1 && t.den == 8 && !t.threes())))
    }
    /// Mutes a kind of click, or lets it be heard again. One that was all the way down comes back at its usual volume.
    pub fn click_switch(&mut self, eighths: bool, k: usize) {
        let (v, off) = if eighths { (&mut self.click_vols_8, &mut self.click_off_8) } else { (&mut self.click_vols, &mut self.click_off) };
        if v[k] < 0.02 {
            (v[k], off[k]) = ([1.0, 0.8, 0.6, 0.4][k], false);
        } else {
            off[k] = !off[k];
        }
    }
    /// A name left empty is filled in.
    pub fn name_bare(&mut self) {
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            self.title = self.bare_name().into();
        }
    }
    /// For a song from someone else: levels are brought into range and cues without a section go.
    /// False when the song itself can't be played as it is.
    pub fn tame(&mut self) -> bool {
        let level = |v: &mut f32| *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        self.click_vols.iter_mut().chain(&mut self.click_vols_8).chain([&mut self.master]).for_each(level);
        self.buses.resize(NBUS, BusMix::default());
        self.buses.iter_mut().for_each(|b| level(&mut b.vol));
        for t in &mut self.tracks {
            level(&mut t.vol);
            t.pan = if t.pan.is_finite() { t.pan.clamp(-1.0, 1.0) } else { 0.0 };
            t.bus = t.bus.min(NBUS - 1);
        }
        for v in [&mut self.fade_in, &mut self.fade_out] {
            *v = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        self.color %= 1000;
        (self.key, self.key_orig) = (self.key % 12, self.key_orig % 12);
        self.pad_key = self.pad_key.filter(|k| *k < 12);
        self.pad_sound = self.pad_sound.filter(|k| *k < PAD_SOUNDS.len());
        self.click_sound = self.click_sound.filter(|k| *k < CLICK_SOUNDS.len());
        (self.click_bars, self.lead_bars) = (self.click_bars.min(CLICK_BARS), self.lead_bars.min(16));
        self.smpte_start = if self.smpte_start.is_finite() { self.smpte_start.clamp(0.0, 86399.0) } else { 0.0 };
        for p in [&mut self.start_point, &mut self.end_point] {
            *p = p.filter(|t| t.is_finite() && *t >= 0.0);
        }
        // a map has its sections in range, each with an id of its own, and every cue in one of them
        let len = self.duration;
        let map = |sections: &[Section], autos: &mut Vec<AutoCue>, midi: &mut Vec<MidiCue>, voice: &mut Vec<VoiceCue>| {
            let at = |id: u64, off: f64| off.is_finite() && off >= -1e-3 && sections.iter().any(|x| x.id == id);
            autos.retain(|c| at(c.section, c.offset));
            midi.retain(|c| at(c.section, c.offset) && c.bus < MIDI_BUSES.len() && c.a < 128 && c.b < 128);
            voice.retain(|c| at(c.section, c.offset));
            for c in autos {
                c.items.retain(|i| i.1.is_finite() && !matches!(i.0, Target::Bus(b) | Target::BusMute(b) if b >= NBUS));
                c.items.iter_mut().for_each(|i| i.1 = i.1.clamp(0.0, 1.0));
            }
            let ids: std::collections::HashSet<u64> = sections.iter().map(|x| x.id).collect();
            ids.len() == sections.len() && sections.len() <= 1000 && sections.iter().all(|x| x.start >= -1e-3 && x.end > x.start && x.end <= len + 0.05)
        };
        let speed = |b: f64| (5.0..=1000.0).contains(&b);
        let whole = map(&self.sections, &mut self.autos, &mut self.midi, &mut self.voice) && !self.sections.is_empty();
        self.arrangements.iter_mut().for_each(|a| a.fades = a.fades.filter(|f| f.0 >= 0.0 && f.1 >= 0.0 && (f.0 + f.1).is_finite()));
        self.arrangements.retain_mut(|a| map(&a.sections, &mut a.autos, &mut a.midi, &mut a.voice) && !a.sections.is_empty() && speed(a.bpm) && a.key < 12);
        if !map(&self.default_sections, &mut vec![], &mut vec![], &mut vec![]) {
            self.default_sections = self.sections.clone();
        }
        let time = |t: &Tempo| t.time.is_finite() && speed(t.bpm) && (1..=64).contains(&t.num) && [1, 2, 4, 8, 16, 32].contains(&t.den);
        whole && len > 0.0 && len <= 86400.0 && speed(self.bpm) && !self.tempos.is_empty() && self.tempos.iter().all(time)
    }
    /// How much longer everything lasts after a tempo change.
    pub fn ratio(&self) -> f64 {
        let o = self.tempos.first().map(|t| t.bpm).unwrap_or(120.0);
        (o / self.bpm.max(1.0)).clamp(0.25, 4.0)
    }
    pub fn shift(&self) -> i32 {
        semitones(self.key_orig, self.key)
    }
    pub fn tempo_at(&self, t: f64) -> Tempo {
        let mut r = self.tempos.first().copied().unwrap_or(Tempo { time: 0.0, bpm: 120.0, num: 4, den: 4 });
        for x in &self.tempos {
            if x.time <= t + 1e-6 {
                r = *x;
            }
        }
        r
    }
    /// Start of every beat as (time, beat in bar, bar number), over the recording.
    pub fn beats(&self) -> Vec<(f64, u8, u32)> {
        let mut out = vec![];
        let mut bar = 0u32;
        for (i, t) in self.tempos.iter().enumerate() {
            let end = self.tempos.get(i + 1).map(|n| n.time).unwrap_or(self.duration);
            let b = t.beat_secs();
            if !(b > 0.01) {
                continue;
            }
            // bars before the first downbeat count as pickup beats
            let mut n: i64 = if i == 0 { -((t.time / b + 1e-6).floor() as i64) } else { 0 };
            loop {
                let x = t.time + n as f64 * b;
                if x >= end - b * 0.25 {
                    break;
                }
                let inbar = n.rem_euclid(t.num.max(1) as i64) as u8;
                if inbar == 0 {
                    bar += 1;
                }
                out.push((x, inbar, bar));
                n += 1;
                if out.len() > 40_000 {
                    return out;
                }
            }
        }
        out
    }
    /// Does pressing play at the very start count in first?
    pub fn counts_in(&self) -> bool {
        let first = self.sections.get(self.locate(self.start_point.unwrap_or(0.0)).0);
        self.click && self.lead_bars > 0 && !self.tracks.is_empty() && first.is_some_and(|x| x.kind != Kind::CountOff)
    }
    /// Nearest bar line.
    pub fn snap_bar(&self, t: f64) -> f64 {
        self.beats()
            .into_iter()
            .filter(|b| b.1 == 0)
            .map(|b| b.0)
            .chain([0.0, self.duration])
            .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
            .unwrap_or(t)
    }
    /// Start of the bar around a point on the arranged timeline, but never before the section it is in.
    pub fn bar_before(&self, t: f64) -> f64 {
        let (i, off) = self.locate(t);
        let Some(x) = self.sections.get(i) else { return 0.0 };
        let bar = self.beats().into_iter().filter(|b| b.1 == 0 && b.0 <= x.start + off + 1e-3).last().map_or(x.start, |b| b.0);
        self.section_start(i) + (bar - x.start).max(0.0)
    }
    /// The start of a bar nearest to a point on the arranged timeline. A section starts one wherever it was cut, and the
    /// end of the song is none. With `from`, the place the song was moved away from, it is one further on that way.
    pub fn bar_near(&self, t: f64, from: Option<f64>) -> f64 {
        let beats = self.beats();
        let ahead = |b: f64| from.is_none_or(|f| if t > f { b > f + 1e-3 } else { b < f - 1e-3 });
        let mut best: Option<f64> = None;
        let mut t0 = 0.0;
        for x in &self.sections {
            let i = beats.partition_point(|b| b.0 <= x.start + 1e-3);
            let bars = beats[i..].iter().take_while(|b| b.0 < x.end - 1e-3).filter(|b| b.1 == 0).map(|b| b.0 - x.start);
            for b in std::iter::once(0.0).chain(bars).map(|b| t0 + b).filter(|b| ahead(*b)) {
                if best.is_none_or(|o| (b - t).abs() < (o - t).abs()) {
                    best = Some(b);
                }
            }
            t0 += x.len();
        }
        match (best, from) {
            (Some(b), _) => b,
            (None, Some(_)) => self.bar_near(t, None),
            _ => 0.0,
        }
    }
    /// The player's frame at a point of the arranged timeline, `k` frames to a second of the recording. Every section is
    /// rounded by itself, as in `compile`: rounded as one number it can come a frame too late for a bar's click, which
    /// then isn't heard, or a frame too early for its section.
    pub fn frame(&self, t: f64, k: f64) -> i64 {
        let fr = |t: f64| (t * k).round() as i64;
        let (i, off) = self.locate(t + 1e-7);
        let Some(x) = self.sections.get(i) else { return fr(t) };
        let before: i64 = self.sections[..i].iter().map(|x| fr(x.end) - fr(x.start)).sum();
        before + (fr(x.start + (off - 2e-7).max(0.0)) - fr(x.start)).max(0)
    }
    pub fn map_len(&self) -> f64 {
        self.sections.iter().map(|s| s.len()).sum()
    }
    /// Where a point on the arranged timeline sits: (section index, seconds into it).
    pub fn locate(&self, mut t: f64) -> (usize, f64) {
        for (i, s) in self.sections.iter().enumerate() {
            if t < s.len() || i + 1 == self.sections.len() {
                return (i, t.clamp(0.0, s.len()));
            }
            t -= s.len();
        }
        (0, 0.0)
    }
    pub fn section_start(&self, i: usize) -> f64 {
        self.sections[..i.min(self.sections.len())].iter().map(|s| s.len()).sum()
    }
    pub fn make_whole_map(&mut self) {
        if self.sections.is_empty() && self.duration > 0.0 {
            self.sections = vec![Section::new(Kind::Intro, 0, 0.0, self.duration)];
        }
        if self.default_sections.is_empty() {
            self.default_sections = self.sections.clone();
        }
    }
    /// Splits the section under a timeline point; the new part gets `kind`.
    pub fn add_section_at(&mut self, t: f64, kind: Kind, num: u8) -> Result<(), Msg> {
        let (i, off) = self.locate(t);
        let Some(s) = self.sections.get(i).cloned() else { return Err(Msg::raw("no song")) };
        let at = self.snap_bar(s.start + off);
        let bar = self.tempo_at(at).bar_secs();
        // a section has to be at least one bar long
        if at - s.start < 0.01 {
            self.sections[i].kind = kind;
            self.sections[i].num = num;
            return Ok(());
        }
        if at - s.start < bar * 0.95 || s.end - at < bar * 0.95 {
            return Err(msg!("ท่อนต้องยาวอย่างน้อย 1 ห้อง", "A section must be at least one bar long"));
        }
        let was_default = self.map_is_default();
        let mut n = Section::new(kind, num, at, s.end);
        n.count_in = s.count_in;
        self.sections[i].end = at;
        let cut = at - s.start;
        for (sec, off) in self
            .autos
            .iter_mut()
            .map(|c| (&mut c.section, &mut c.offset))
            .chain(self.midi.iter_mut().map(|c| (&mut c.section, &mut c.offset)))
            .chain(self.voice.iter_mut().map(|c| (&mut c.section, &mut c.offset)))
        {
            if *sec == s.id && *off >= cut - 1e-9 {
                *sec = n.id;
                *off -= cut;
            }
        }
        self.sections.insert(i + 1, n);
        if was_default {
            self.default_sections = self.sections.clone();
        }
        Ok(())
    }
    /// Is the map still in the order of the recording, covering all of it?
    pub fn map_is_default(&self) -> bool {
        let mut t = 0.0;
        for s in &self.sections {
            if (s.start - t).abs() > 1e-3 {
                return false;
            }
            t = s.end;
        }
        (t - self.duration).abs() < 0.05
    }
    /// Copies a section, with its cues, right after itself.
    pub fn duplicate_section(&mut self, i: usize) {
        let mut s = self.sections[i].clone();
        let old = s.id;
        s.id = new_id();
        let a: Vec<_> = self.autos.iter().filter(|c| c.section == old).cloned().collect();
        let m: Vec<_> = self.midi.iter().filter(|c| c.section == old).cloned().collect();
        self.autos.extend(a.into_iter().map(|mut c| {
            c.id = new_id();
            c.section = s.id;
            c
        }));
        self.midi.extend(m.into_iter().map(|mut c| {
            c.id = new_id();
            c.section = s.id;
            c
        }));
        let v: Vec<_> = self.voice.iter().filter(|c| c.section == old).cloned().collect();
        self.voice.extend(v.into_iter().map(|c| VoiceCue { id: new_id(), section: s.id, ..c }));
        self.sections.insert(i + 1, s);
    }
    /// Puts a section at another place in the order; the others close up around it.
    pub fn move_section(&mut self, from: usize, to: usize) {
        if from < self.sections.len() && to < self.sections.len() {
            let s = self.sections.remove(from);
            self.sections.insert(to, s);
        }
    }
    pub fn remove_section(&mut self, i: usize) {
        if self.sections.len() < 2 {
            return;
        }
        let s = self.sections.remove(i);
        self.autos.retain(|c| c.section != s.id);
        self.midi.retain(|c| c.section != s.id);
        self.voice.retain(|c| c.section != s.id);
    }
    /// Joins a section with the one after it, when they are neighbours in the recording.
    pub fn combine_with_next(&mut self, i: usize) -> bool {
        if i + 1 >= self.sections.len() || (self.sections[i + 1].start - self.sections[i].end).abs() > 1e-3 {
            return false;
        }
        let n = self.sections.remove(i + 1);
        let s = &mut self.sections[i];
        let shift = s.len();
        s.end = n.end;
        let id = s.id;
        for c in self.autos.iter_mut().filter(|c| c.section == n.id) {
            c.section = id;
            c.offset += shift;
        }
        for c in self.midi.iter_mut().filter(|c| c.section == n.id) {
            c.section = id;
            c.offset += shift;
        }
        for c in self.voice.iter_mut().filter(|c| c.section == n.id) {
            c.section = id;
            c.offset += shift;
        }
        true
    }
    /// Where a section may be cut: every beat, and both ends of the recording.
    pub fn cuts(&self) -> Vec<f64> {
        let mut l: Vec<f64> = self.beats().into_iter().map(|b| b.0).filter(|t| *t > 1e-3 && *t < self.duration - 1e-3).collect();
        l.insert(0, 0.0);
        l.push(self.duration);
        l
    }
    /// The cut a number of beats after a point of the recording, or before it; the last one there is when it runs out.
    pub fn beats_from(&self, t: f64, by: i32) -> f64 {
        let l = self.cuts();
        let i = if by > 0 { l.partition_point(|x| *x <= t + 1e-3) as i64 - 1 } else { l.partition_point(|x| *x < t - 1e-3) as i64 };
        if by == 0 { t } else { l[(i + by as i64).clamp(0, l.len() as i64 - 1) as usize] }
    }
    /// How many beats begin between two points of the recording, as whole bars and what is left over.
    pub fn bars_in(&self, a: f64, b: f64) -> (u32, u32) {
        let (a, b) = (a.min(b), a.max(b));
        let n = self.beats().iter().filter(|t| t.0 > a - 1e-3 && t.0 < b - 1e-3).count() as u32;
        let bar = self.tempo_at(a + 1e-3).num.max(1) as u32;
        (n / bar, n % bar)
    }
    /// Gives a section new ends in the recording; at least a beat of it stays. What a cue was placed on stays under it, and
    /// the ones outside go: the answer is how many. None when nothing can be changed.
    pub fn trim_to(&mut self, i: usize, start: f64, end: f64) -> Option<usize> {
        let s = self.sections.get(i)?.clone();
        let (start, end) = (start.max(0.0), end.min(self.duration));
        if end - start < self.tempo_at(start + 1e-4).beat_secs() * 0.95 || ((start - s.start).abs() < 1e-6 && (end - s.end).abs() < 1e-6) {
            return None;
        }
        let (moved, l) = (start - s.start, end - start);
        let stays = |sec: u64, off: &mut f64| {
            if sec != s.id {
                return true;
            }
            *off -= moved;
            *off > -1e-6 && *off < l
        };
        let count = |x: &Song| x.autos.len() + x.midi.len() + x.voice.len();
        let was = count(self);
        self.autos.retain_mut(|c| stays(c.section, &mut c.offset));
        self.midi.retain_mut(|c| stays(c.section, &mut c.offset));
        self.voice.retain_mut(|c| stays(c.section, &mut c.offset));
        (self.sections[i].start, self.sections[i].end) = (start, end);
        Some(was - count(self))
    }
    /// Takes beats off the front and back, or gives them back.
    pub fn trim_section(&mut self, i: usize, front: i32, back: i32) -> Option<usize> {
        let (a, b) = self.sections.get(i).map(|x| (x.start, x.end))?;
        self.trim_to(i, self.beats_from(a, front), self.beats_from(b, -back))
    }
    pub fn reset_map(&mut self) {
        self.sections = self.default_sections.clone();
        let ids: Vec<u64> = self.sections.iter().map(|s| s.id).collect();
        self.autos.retain(|c| ids.contains(&c.section));
        self.midi.retain(|c| ids.contains(&c.section));
        self.voice.retain(|c| ids.contains(&c.section));
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Setlist {
    pub id: u64,
    pub title: String,
    pub date: String,
    pub notes: String,
    pub songs: Vec<Song>,
}
