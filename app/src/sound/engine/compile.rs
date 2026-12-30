//! What the player plays: a song turned from seconds into frames, ready for the sound thread.
use super::*;
use crate::sound::guide::VOICE_TOP;
use crate::sound::pcm::PEAK;

pub struct RtTrack {
    pub pcm: Option<Arc<Pcm>>,
    pub bus: usize,
}
/// One moment of a count-in.
pub struct Lead {
    /// in the recording's frames; before its start when the count comes first
    pub at: i64,
    pub level: u8,
    pub count: Option<u8>,
    /// beats since the section's name, in the bar that begins with it: at 0 the name takes the place of the count
    pub named: Option<u8>,
}
pub struct RtElem {
    pub id: u64,
    pub kind: Kind,
    pub start: i64,
    pub end: i64,
    /// where it starts on the arranged timeline
    pub tl0: i64,
    pub infinite: bool,
    pub guide: bool,
    pub count_in: bool,
    pub voice: Option<Voice>,
    /// how long that is heard before a number may follow, in frames
    pub said: i64,
    /// how long the bar before it is in the recording, when a guide that came with the song says something as it begins:
    /// that is where the recording names this section
    pub told: Option<i64>,
    /// (frame, level) of every click
    pub clicks: Vec<(i64, u8)>,
    /// every beat: (frame, beat in bar)
    pub beats: Vec<(i64, u8)>,
    /// beats of the last bar
    pub last_bar: Vec<i64>,
    /// earlier beats of a count off: (frame, beat in bar)
    pub counts: Vec<(i64, u8)>,
    pub bar: i64,
    /// one bar counted before this section, for the setting that asks for it
    pub lead: Vec<Lead>,
    pub num: u8,
    /// the eighths that belong together: 3 in 6/8 and the like, 1 in 7/8, none in quarter-note meters
    pub group: u8,
    pub quarter: f64,
}
impl RtElem {
    /// Whether beat `k` of one of its bars is counted when the name of `to` was said on the first. In eighth-note meters a name lasts
    /// longer than a beat, so the numbers wait until it is over. Where three belong together they go on with all three, and with the
    /// second three at the soonest, so that a short name is followed by the same as a long one: "Bridge - 4 5 6", "Chorus - 4 5 6".
    pub fn counts(&self, k: usize, to: &RtElem) -> bool {
        let three = self.group.max(1) as usize;
        self.group == 0 || k >= three && to.said <= (k - k % three) as i64 * self.bar / self.num.max(1) as i64
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MidiMsg {
    pub bus: usize,
    pub kind: MidiKind,
    pub a: u8,
    pub b: u8,
}
/// Points of one automated control: (time, value, frames it takes to get there).
pub type AutoLane = (Target, Vec<(i64, f32, i64)>);
/// A fade: its section, from where to where in the file it goes, and its shape.
#[derive(Clone, Copy)]
pub struct RtFade {
    pub elem: usize,
    pub from: i64,
    pub to: i64,
    pub curve: Curve,
}
pub struct RtSong {
    pub id: u64,
    pub tracks: Vec<RtTrack>,
    pub track_ids: Vec<u64>,
    pub elems: Vec<RtElem>,
    pub autos: Vec<AutoLane>,
    pub midi: Vec<(i64, MidiMsg, bool)>,
    /// words placed by hand: (timeline, recording, not on repeats)
    pub words: Vec<(i64, Voice, bool)>,
    pub trans: Transition,
    pub continue_pad: bool,
    /// where the music comes in and goes out
    pub fade_in: Option<RtFade>,
    pub fade_out: Option<RtFade>,
    pub start_t: i64,
    pub end_t: i64,
    /// the count before the whole song
    pub lead: Vec<Lead>,
    /// how early this song may start under the one before it
    pub lead_in: i64,
    pub pad: Option<Arc<PadLoop>>,
    pub pad_on: bool,
    pub pad_intro_outro: bool,
    pub click: bool,
    /// this song's own click sounds, in place of the ones for every song
    pub clicks: Option<[Voice; 4]>,
    pub voice_guide: bool,
    /// how loud the guide that came with the song gets, beside the app's own
    pub guide_top: f32,
    pub smpte: Option<f64>,
}
#[derive(Clone)]
pub struct Mix {
    /// (volume, mute, solo, pan), in the song's track order
    pub tracks: Vec<(f32, bool, bool, f32)>,
    pub bus: Vec<BusMix>,
    pub master: f32,
    /// for quarter-note and for eighth-note meters
    pub click_vols: [[f32; 4]; 2],
    /// how many times louder the click is made, before its volume
    pub click_boost: f32,
    /// controls the person has taken over from automation
    pub taken: Vec<Target>,
}
pub struct Globals {
    pub routes: Vec<Route>,
    pub auto_pan: bool,
    pub count_each: bool,
    pub preroll: bool,
    pub clicks: [Voice; 4],
    pub counts: Vec<Voice>,
    /// tells the band to stop when another song takes over
    pub stop: Option<Voice>,
    pub smpte: Option<(usize, u16)>,
    pub sine: Option<u16>,
    pub midi_mute: bool,
    pub clock: bool,
    pub pad_fade: f32,
    pub pad_linked: bool,
    pub reference: bool,
}

/// The clicks inside a beat: (seconds after it, level).
fn between(tp: &Tempo, sub: f64) -> impl Iterator<Item = (f64, u8)> {
    let l: &[(f64, u8)] = if tp.den == 8 { &[(0.5, 7)] } else { &[(0.25, 3), (0.5, 2), (0.75, 3)] };
    l.iter().map(move |x| (x.0 * sub, x.1))
}
/// The number said on beat `k` of a count of so many bars, from 0. Two bars are said the way a band is counted in, 1 - 2 - 1 2 3 4:
/// half as fast at first, in meters that can be halved.
pub(super) fn call(k: i64, num: i64, bars: i64) -> Option<u8> {
    let h = k % num;
    if k + num < bars * num && num > 2 && num % 2 == 0 {
        return (h % (num / 2) == 0).then_some((h / (num / 2)) as u8);
    }
    Some(h as u8)
}
/// Bars counted up to the first downbeat at or after `at`, wherever in the file that falls:
/// a recording rarely starts exactly on its first beat.
/// Before a whole song (`song`) two bars are said the way a band is counted in: 1 - 2 - 1 2 3 4.
/// Before a section its name takes the place of "one".
fn count_to(s: &Song, beats: &[(f64, u8, u32)], at: f64, bars: u8, song: bool, fr: impl Fn(f64) -> i64) -> Vec<Lead> {
    let tp = s.tempo_at(at + 1e-4);
    let (beat, bar, num) = (tp.beat_secs(), tp.bar_secs(), tp.num.max(1) as i64);
    let down = beats.iter().find(|b| b.1 == 0 && b.0 > at - bar * 0.1).map(|b| b.0).filter(|d| *d < at + bar * 1.01).unwrap_or(at);
    let mut out = vec![];
    for k in 0..bars as i64 * num {
        let t = down - (bars as i64 * num - k) as f64 * beat;
        let b = (k % num) as u8;
        let last = k + num >= bars as i64 * num;
        out.push(Lead { at: fr(t), level: tp.click_level(b), count: call(k, num, bars as i64), named: (!song && last).then_some(b) });
        out.extend(between(&tp, beat).map(|(o, level)| Lead { at: fr(t + o), level, count: None, named: None }));
    }
    out
}

/// A bar shorter than this is over before anybody is ready for what comes after it: seconds, estimated. In 4/4 that is from 100 on.
const QUICK_BAR: f64 = 2.4;
/// What is counted before a song that takes over from another one, a bar or two quick ones. It begins at `t`, a place on its
/// arranged timeline. A Count Off does that itself, and so does a song from its very start when it isn't counted in otherwise either.
pub fn entry(s: &Song, t: f64, rate: u32) -> Vec<Lead> {
    let (i, off) = s.locate(t + 1e-6);
    let Some(x) = s.sections.get(i).filter(|x| x.kind != Kind::CountOff && !s.tracks.is_empty()) else { return vec![] };
    if t < s.start_point.unwrap_or(0.0) + 1e-3 && !s.counts_in() {
        return vec![];
    }
    let (k, at) = (s.ratio() * rate as f64, x.start + off);
    let bars = 1 + (s.tempo_at(at + 1e-4).bar_secs() * s.ratio() < QUICK_BAR - 1e-3) as u8;
    count_to(s, &s.beats(), at, bars, false, |t| (t * k).round() as i64)
}

/// A number may begin this long before a name is over: seconds, estimated.
const OVER: f64 = 0.06;
/// How long a name is heard before a number may follow. A recording goes on for a while after the word is over, so that ends where
/// it is a twentieth as loud as at its loudest.
fn heard(v: &Voice, rate: u32) -> i64 {
    let top = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    v.iter().rposition(|x| x.abs() > top / 20.0).map_or(0, |i| i as i64 - (OVER * rate as f64) as i64)
}

/// Whether a recorded guide says something between two places: at least two points of its waveform in a tenth as loud as it
/// ever gets (estimated).
fn speaks(p: &Pcm, from: i64, to: i64) -> bool {
    let at = |f: i64| (f.max(0) as usize / PEAK).min(p.peaks.len());
    let top = p.peaks.iter().copied().max().unwrap_or(0);
    p.peaks[at(from)..at(to)].iter().filter(|v| **v > 2 && **v > top / 10).count() > 1
}

pub fn compile(s: &Song, pcms: &[Option<Arc<Pcm>>], rate: u32, voices: &Voices, pad: Option<Arc<PadLoop>>) -> RtSong {
    let k = s.ratio() * rate as f64;
    let fr = |t: f64| (t * k).round() as i64;
    let beats = s.beats();
    let guides: Vec<_> = s.tracks.iter().zip(pcms).filter(|(t, _)| t.bus == B_GUIDE).filter_map(|(_, p)| p.as_deref()).collect();
    let mut tl = 0;
    let elems: Vec<RtElem> = s
        .sections
        .iter()
        .map(|x| {
            let tempo = s.tempo_at(x.start + 1e-4);
            let mut clicks = vec![];
            let mut in_sec = vec![];
            for (i, (t, b, _)) in beats.iter().enumerate() {
                if *t < x.start - 1e-4 || *t >= x.end - 1e-3 {
                    continue;
                }
                let tp = s.tempo_at(*t + 1e-4);
                let next = beats.get(i + 1).map(|n| n.0).unwrap_or(t + tp.beat_secs());
                in_sec.push((fr(*t), *b));
                clicks.push((fr(*t), tp.click_level(*b)));
                clicks.extend(between(&tp, next - t).map(|(o, l)| (fr(t + o), l)));
            }
            let (start, end) = (fr(x.start), fr(x.end));
            let bar = fr(tempo.bar_secs());
            let last_bar: Vec<i64> = in_sec.iter().map(|b| b.0).filter(|f| *f >= end - bar - 8).collect();
            let counts = if x.kind == Kind::CountOff {
                in_sec.iter().copied().filter(|b| b.0 < end - bar - 8).collect()
            } else {
                vec![]
            };
            let before = beats.iter().map(|b| b.0).find(|t| *t >= x.start - s.tempo_at(x.start - 1e-3).bar_secs() - 1e-3 && *t < x.start - 1e-3);
            // a count off may say nothing but its numbers there
            let counted = |t: f64| s.sections.iter().chain(&s.default_sections).any(|c| c.kind == Kind::CountOff && t > c.start - 1e-3 && t < c.end - 1e-3);
            let told = before.filter(|t| !counted(*t)).map(|t| (fr(t), start - fr(t))).filter(|(at, len)| guides.iter().any(|p| speaks(p, *at, at + len * 9 / 20))).map(|x| x.1);
            let tl0 = tl;
            tl += end - start;
            let voice = voices.sections.get(&(x.kind, x.num)).or_else(|| voices.sections.get(&(x.kind, 0))).cloned();
            RtElem {
                id: x.id,
                kind: x.kind,
                start,
                end,
                tl0,
                infinite: x.infinite,
                guide: x.guide,
                count_in: x.count_in,
                said: voice.as_ref().map_or(0, |v| heard(v, rate)),
                voice,
                told,
                clicks,
                beats: in_sec,
                last_bar,
                counts,
                bar,
                lead: if x.kind == Kind::CountOff { vec![] } else { count_to(s, &beats, x.start, 1, false, fr) },
                num: tempo.num,
                group: if tempo.den != 8 { 0 } else if tempo.threes() { 3 } else { 1 },
                quarter: 60.0 / tempo.bpm * k,
            }
        })
        .collect();
    let place = |sec: u64, off: f64| -> Option<i64> {
        let e = elems.iter().find(|e| e.id == sec)?;
        Some(e.tl0 + fr(off).min(e.end - e.start - 1))
    };
    let mut autos: Vec<AutoLane> = vec![];
    for c in &s.autos {
        let Some(t) = place(c.section, c.offset) else { continue };
        let q = elems.iter().find(|e| e.id == c.section).map(|e| e.bar as f64 / e.num.max(1) as f64).unwrap_or(0.0);
        for (target, v) in &c.items {
            // switches are instant; faders arrive exactly at the point
            let fader = matches!(target, Target::Track(_) | Target::Bus(_) | Target::Master);
            let p = (t, *v, if fader { (q * c.beats as f64) as i64 } else { 0 });
            match autos.iter_mut().find(|l| l.0 == *target) {
                Some(l) => l.1.push(p),
                None => autos.push((*target, vec![p])),
            }
        }
    }
    autos.iter_mut().for_each(|l| l.1.sort_by_key(|p| p.0));
    let mut midi: Vec<_> = s
        .midi
        .iter()
        .filter_map(|c| Some((place(c.section, c.offset)?, MidiMsg { bus: c.bus, kind: c.kind, a: c.a, b: c.b }, c.not_in_loop)))
        .collect();
    midi.sort_by_key(|m| m.0);
    let mut words: Vec<_> = s
        .voice
        .iter()
        .filter_map(|c| Some((place(c.section, c.offset)?, voices.cues.get(c.say.as_str())?.clone(), c.not_in_loop)))
        .collect();
    words.sort_by_key(|w| w.0);
    let start_t = s.start_point.map(fr).unwrap_or(0).clamp(0, (tl - 1).max(0));
    let end_t = s.end_point.map(fr).unwrap_or(tl).clamp(start_t + 1, tl.max(start_t + 1));
    let lead = if s.counts_in() {
        let (i, off) = s.locate(s.start_point.unwrap_or(0.0));
        count_to(s, &beats, s.sections[i].start + off, s.lead_bars, true, fr)
    } else {
        vec![]
    };
    let bar = elems.first().map(|e| e.bar).unwrap_or(rate as i64 * 2);
    let silent = s.tracks.is_empty() && !s.click;
    let lead_in = match elems.first() {
        _ if silent => (FADE_SECS * rate as f64) as i64,
        Some(e) if e.kind == Kind::CountOff && start_t == 0 => bar + (e.end - e.start),
        _ => bar * 2,
    };
    RtSong {
        id: s.id,
        tracks: s
            .tracks
            .iter()
            .take(MAX_TRACKS)
            .enumerate()
            .map(|(i, t)| RtTrack { pcm: pcms.get(i).cloned().flatten(), bus: t.bus.min(NBUS - 1) })
            .collect(),
        track_ids: s.tracks.iter().map(|t| t.id).collect(),
        elems,
        autos,
        midi,
        words,
        trans: s.transition,
        continue_pad: s.continue_pad,
        fade_in: s.fade_room(false).map(|(elem, a, _)| RtFade { elem, from: fr(a), to: fr(a + s.fade(false)), curve: s.fade_curves[0] }).filter(|f| f.to > f.from),
        fade_out: s.fade_room(true).map(|(elem, _, b)| RtFade { elem, from: fr(b - s.fade(true)), to: fr(b), curve: s.fade_curves[1] }).filter(|f| f.to > f.from),
        start_t,
        end_t,
        lead,
        lead_in,
        pad,
        pad_on: s.pad_on,
        pad_intro_outro: s.pad_intro_outro,
        click: s.click,
        clicks: None,
        voice_guide: s.voice_guide,
        guide_top: (guides.iter().flat_map(|p| p.peaks.iter()).copied().max().unwrap_or(0) as f32 / 255.0 / VOICE_TOP).min(1.0),
        smpte: s.smpte.then_some(s.smpte_start),
    }
}

/// Value of an automated control at a time, or None before its first move begins.
pub fn auto_at(points: &[(i64, f32, i64)], t: i64, base: f32) -> Option<f32> {
    let i = points.partition_point(|p| p.0 <= t);
    let before = if i > 0 { Some(points[i - 1].1) } else { None };
    if let Some(n) = points.get(i) {
        let from = (n.0 - n.2).max(if i > 0 { points[i - 1].0 } else { i64::MIN });
        if n.2 > 0 && t > from {
            let a = before.unwrap_or(base);
            return Some(a + (n.1 - a) * ((t - from) as f32 / (n.0 - from).max(1) as f32));
        }
    }
    before
}
pub fn lane(song: &RtSong, taken: &[Target], target: Target, t: i64, base: f32) -> Option<f32> {
    if song.autos.is_empty() || taken.contains(&target) {
        return None;
    }
    song.autos.iter().find(|l| l.0 == target).and_then(|l| auto_at(&l.1, t, base))
}
