//! The player. `render` runs on the sound card's thread: it never locks, waits or frees memory there.
mod compile;
mod metro;
mod over;

pub use compile::*;
pub use metro::RtMetro;
use crate::sound::guide::{Voice, Voices};
use crate::sound::ltc::Ltc;
use crate::model::*;
use crate::sound::pcm::Pcm;
use crate::sound::synth::PadLoop;
use crossbeam_channel::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BLOCK: usize = 256;
/// End-of-song fade and the Fade button.
pub const FADE_SECS: f64 = 5.0;
/// The time a fade gets to reach where it should be when that has suddenly changed.
const FADE_CATCH: f64 = 0.03;
/// "Intro/outro only" pads leave 5 s after the start and return 10 s before the end.
pub const PAD_INTRO_SECS: f64 = 5.0;
pub const PAD_OUTRO_SECS: f64 = 10.0;
/// A song begun at a place that was chosen for it comes in over one beat, but no quicker and no slower than this.
const SHORT: (f64, f64) = (0.25, 0.75);
/// It doesn't come from silence, or its first beat would be lost: half way of an equal power fade is 3 dB down.
const SHORT_FROM: f32 = 0.5;
/// How long everything takes to come in when play is pressed, and to stop.
const OPEN: f64 = 0.004;
const SHUT: f64 = 0.02;
const SEAM: i32 = 480;
/// A recorded guide may begin a word a little before the beat: seconds, estimated.
const EARLY: f64 = 0.03;
/// A place where no file has any sound.
const NOWHERE: i64 = i64::MAX / 2;
const MAX_TRACKS: usize = 64;

/// How loud it is on the way of a gate.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    Line,
    /// two songs that cross like this are together as loud as one of them
    Power,
    /// most of it is gone soon, and the rest dies away
    Square,
}
impl Shape {
    fn at(self, v: f32) -> f32 {
        match self {
            Shape::Line => v,
            Shape::Power => (v * std::f32::consts::FRAC_PI_2).sin(),
            Shape::Square => v * v,
        }
    }
    /// Where on the way it is so loud.
    fn back(self, l: f32) -> f32 {
        match self {
            Shape::Line => l,
            Shape::Power => l.clamp(0.0, 1.0).asin() / std::f32::consts::FRAC_PI_2,
            Shape::Square => l.max(0.0).sqrt(),
        }
    }
}
// ---------- decks ----------
#[derive(Clone, Copy)]
struct Gate {
    v: f32,
    to: f32,
    step: f32,
    shape: Shape,
    /// a way in that doesn't begin at nothing: up to where it is there almost at once, and by how much each frame
    leap: (f32, f32),
}
impl Gate {
    /// From nothing to whole.
    fn open(frames: f64, shape: Shape) -> Gate {
        Gate { v: 0.0, to: 1.0, step: (1.0 / frames.max(1.0)) as f32, shape, leap: (0.0, 1.0) }
    }
    fn go(&mut self, to: f32, frames: f64, shape: Shape) {
        self.to = to;
        // turned round on its way, it goes on from as loud as it is
        self.v = shape.back(self.shape.at(self.v));
        self.shape = shape;
        self.step = (1.0 / frames.max(1.0)) as f32;
        self.leap.0 = 0.0;
    }
    fn peek(&self, n: usize) -> f32 {
        let mut d = self.step * n as f32;
        if self.v < self.leap.0 {
            let k = ((self.leap.0 - self.v) / self.leap.1).min(n as f32);
            d = k * self.leap.1 + (n as f32 - k) * self.step;
        }
        if self.v < self.to {
            (self.v + d).min(self.to)
        } else {
            (self.v - d).max(self.to)
        }
    }
    /// For what begins right now, a click or a word: the few milliseconds in which it is let in don't count, or the first
    /// click of a song would be as quiet as the sound card's blocks happen to fall.
    fn now(&self) -> f32 {
        if self.to >= 1.0 { 1.0 } else { self.v }
    }
    fn shut(&self) -> bool {
        self.v <= 0.0 && self.to <= 0.0
    }
    /// How many frames it still takes to where it is going.
    fn left(&self) -> f64 {
        ((self.to - self.v).abs() / self.step) as f64
    }
}
pub struct Deck {
    pub song: Arc<RtSong>,
    pub mix: Arc<Mix>,
    e: usize,
    pos: i64,
    old: i64,
    seam: i32,
    /// lets the music through: it comes and goes slowly when songs go over into each other and with the Fade button
    gate: Gate,
    /// lets click and guide through. The band has to hear them, so they are there or not, and never on their way
    beat: Gate,
    /// it begins at a place chosen for it, where no way in is to be waited for
    short: bool,
    looping: u8,
    enq: Option<usize>,
    /// where the queued section comes in when it doesn't wait for the end of this one
    cut: Option<i64>,
    /// its name still has to be said
    tell: bool,
    /// the section the band was told of, once the bar has come in which it is told what follows
    named: Option<Option<usize>>,
    /// what the guide that came with the song does until this section is left
    says: Says,
    /// where in the file that guide is read, none before it is asked, and where it was read before it went elsewhere
    line: Option<i64>,
    line_old: i64,
    line_seam: i32,
    /// it is on its way out, for the song that was asked for
    part: Option<over::Parting>,
    /// it was asked for by hand and waits for the one that plays, and the bar that is counted before it then
    asked: bool,
    entry: Vec<Lead>,
    /// frames still to count before the file starts, and for how many of them the music is there already, on its way up
    preroll: i64,
    early: i64,
    count: Counting,
    gains: Vec<f32>,
    pans: Vec<f32>,
    repeat: bool,
    /// it came here from further on in the song, or once more: the music has begun long ago and doesn't fade in again
    back: bool,
    /// how far the fades at the song's ends let the music through now, not a number until it is asked, and what the file's old
    /// place had when this one took over
    faded: f32,
    old_faded: f32,
    pad_auto: f32,
    pad_stage: u8,
}
impl Deck {
    pub fn new(song: Arc<RtSong>, mix: Arc<Mix>) -> Box<Deck> {
        let pans = mix.tracks.iter().map(|t| t.3).chain(std::iter::repeat(0.0)).take(song.tracks.len()).collect();
        let n = song.tracks.len();
        let mut d = Deck {
            song,
            mix,
            e: 0,
            pos: 0,
            old: 0,
            seam: 0,
            gate: Gate::open(100.0, Shape::Line),
            beat: Gate::open(100.0, Shape::Line),
            short: false,
            looping: 0,
            enq: None,
            cut: None,
            tell: false,
            named: None,
            says: Says::On,
            line: None,
            line_old: NOWHERE,
            line_seam: 0,
            part: None,
            asked: false,
            entry: vec![],
            preroll: 0,
            early: 0,
            count: Counting::No,
            gains: vec![0.0; n],
            pans,
            repeat: false,
            back: false,
            faded: f32::NAN,
            old_faded: 1.0,
            pad_auto: -1.0,
            pad_stage: 0,
        };
        let s = d.song.start_t;
        d.seek(s);
        Box::new(d)
    }
    fn t(&self) -> i64 {
        self.song.elems.get(self.e).map(|e| e.tl0 + self.pos - e.start).unwrap_or(0)
    }
    pub fn seek(&mut self, t: i64) {
        let el = &self.song.elems;
        if el.is_empty() {
            return;
        }
        let t = t.clamp(0, (self.song.end_t - 1).max(0));
        self.e = el.iter().rposition(|e| e.tl0 <= t).unwrap_or(0);
        self.pos = el[self.e].start + t - el[self.e].tl0;
        (self.repeat, self.back, self.faded) = (false, false, f32::NAN);
        (self.named, self.says, self.line, self.line_seam) = (None, Says::On, None, 0);
        self.count = Counting::No;
        self.pad_stage = 0;
        self.looping = if el[self.e].infinite { 2 } else { 0 };
    }
    /// Lets all of it in or out at once, music, click and guide.
    fn all(&mut self, to: f32, frames: f64) {
        self.gate.go(to, frames, Shape::Line);
        self.beat.go(to, frames, Shape::Line);
    }
    /// The song after it takes over: the music goes slowly, and its click and guide make room for the new ones.
    fn leave(&mut self, frames: f64, quick: f64, shape: Shape) {
        self.gate.go(0.0, frames, shape);
        self.beat.go(0.0, quick, Shape::Line);
    }
    /// Begins at a place that was chosen for it, its hook perhaps.
    pub fn begin_at(&mut self, t: i64) {
        self.seek(t);
        self.short = true;
    }
    /// How much of the music the fades let through at a place in the file. The way out is for a section nothing follows.
    fn fade(&self, pos: i64, last: bool) -> f32 {
        let far = |f: &RtFade| (pos - f.from) as f32 / (f.to - f.from) as f32;
        let come = self.song.fade_in.filter(|f| f.elem == self.e && !self.back).map_or(1.0, |f| f.curve.at(far(&f)));
        come * self.song.fade_out.filter(|f| f.elem == self.e && last).map_or(1.0, |f| f.curve.at(1.0 - far(&f)))
    }
    fn leads(&self) -> &[Lead] {
        match self.count {
            Counting::No => &[],
            Counting::Song => &self.song.lead,
            Counting::Entry => &self.entry,
            Counting::Section => self.song.elems.get(self.e).map_or(&[], |e| &e.lead),
        }
    }
    /// How long the count lasts before the file has to start.
    fn count_len(&self) -> i64 {
        self.leads().first().map_or(0, |l| (self.pos - l.at).max(0))
    }
    /// The section after this one: queued, repeated or simply the next.
    fn target(&self) -> Option<usize> {
        if self.part.is_some() {
            None
        } else if self.enq.is_some() {
            self.enq
        } else if self.looping > 0 {
            Some(self.e)
        } else {
            let e = self.song.elems.get(self.e + 1)?;
            (e.tl0 < self.song.end_t).then_some(self.e + 1)
        }
    }
    /// The place in the file where this section is left.
    fn exit(&self, end: i64) -> i64 {
        if let Some(p) = &self.part {
            return p.cut.min(end);
        }
        self.enq.and(self.cut).map_or(end, |c| c.min(end))
    }
    /// The guide that came with a song names what follows in the recording. This sees to it that the band hears what really
    /// follows. In the last bar that guide is read from the bar before the section that comes, where the recording says that
    /// one's name. Where it has none, and when the person changes their mind in that bar, it is silent and the app's own guide
    /// speaks. Returns the place in the file up to which that holds.
    fn mind(&mut self, target: Option<usize>, early: i64) -> i64 {
        let song = &self.song;
        let el = &song.elems[self.e];
        let end = self.exit(el.end);
        if let Some(p) = self.part {
            let from = p.from - early;
            let told = self.pos >= from;
            (self.named, self.says, self.tell) = if told { (Some(None), Says::Nothing, false) } else { (None, Says::On, false) };
            return if told { end } else { from.min(end) };
        }
        let rush = self.enq.is_some() && self.cut.is_some();
        let bar = el.last_bar.first().map_or(el.end, |f| (f - early).max(el.start));
        if !rush && self.pos < bar {
            (self.named, self.says, self.tell) = (None, Says::On, false);
            return bar.min(end);
        }
        if self.named == Some(target) {
            return end;
        }
        if self.named.is_none() && !rush {
            let to = target.map(|x| &song.elems[x]);
            let long = el.end - el.last_bar.first().unwrap_or(&el.end);
            self.says = match to {
                Some(x) if (x.start - el.end).abs() > SEAM as i64 => match x.told {
                    // the beats have to fall together. A count off would lose its numbers
                    Some(l) if (l - long).abs() * 50 < l && el.kind != Kind::CountOff => Says::Other(x.start - el.end),
                    _ => Says::Nothing,
                },
                _ => Says::On,
            };
            self.named = Some(target);
            return end;
        }
        // asked for late: from the next beat on, or at once when none is left
        match el.beats.iter().map(|b| b.0).find(|f| *f >= self.pos && *f < end) {
            Some(f) if f - early > self.pos => f - early,
            _ => {
                (self.named, self.says, self.tell) = (Some(target), Says::Nothing, true);
                end
            }
        }
    }
    fn jump(&mut self, to: usize) {
        (self.cut, self.tell) = (None, false);
        (self.named, self.says) = (None, Says::On);
        let same = to == self.e;
        let start = self.song.elems[to].start;
        if start != self.pos {
            self.old = self.pos;
            self.seam = SEAM;
        }
        self.pos = start;
        self.repeat = same;
        self.back = to <= self.e;
        self.old_faded = if self.faded.is_nan() { 1.0 } else { self.faded };
        if !same {
            self.faded = f32::NAN;
        }
        self.count = Counting::No;
        if !same {
            self.looping = if self.song.elems[to].infinite { 2 } else { 0 };
        }
        self.e = to;
    }
}
/// Which count-in is running. It may reach into the file, up to the first downbeat.
#[derive(Clone, Copy, PartialEq)]
enum Counting {
    No,
    Song,
    Section,
    /// for a song that takes over from another one
    Entry,
}
/// What a guide that came with the song does.
#[derive(Clone, Copy, PartialEq)]
enum Says {
    /// it goes on with the music
    On,
    /// it is read elsewhere, by this many frames
    Other(i64),
    Nothing,
}
enum After {
    Nothing,
    Next { cross: bool },
    /// the song that was asked for is next
    Over,
    End,
}

// ---------- messages ----------
pub enum Cmd {
    /// Becomes the current song; during playback the songs crossfade.
    Load(Box<Deck>),
    Next(Option<Box<Deck>>),
    /// The next song, asked for by hand, is to come at the end of the section, or at the end of the bar when nobody wants to wait.
    /// Another next song, or none, takes it back.
    Go(bool),
    /// New version of a song that is already here; it keeps its place.
    Update(Box<Deck>),
    Mix(u64, Arc<Mix>),
    Globals(Arc<Globals>),
    Play,
    Stop,
    Rtz,
    Fade,
    Seek(i64),
    /// The section that follows once the current one has ended.
    Enqueue(Option<usize>),
    /// The same, as soon as the bar is over.
    Hurry(usize),
    Loop(u8),
    Pad(Option<Arc<PadLoop>>),
    /// speaks once, to try a word out
    Say(Voice),
    /// one file by itself, to check it before it joins a song
    Hear(Option<Voice>),
    /// starts the metronome on its one; a song that starts ends it
    Metro(Arc<RtMetro>),
    /// other settings for it, if it still runs
    MetroTo(Arc<RtMetro>),
    MetroOff,
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Event {
    SongChanged(u64),
    Ended(u64),
}
pub enum MidiOut {
    Cue(MidiMsg, Instant),
    Tick(Instant),
    Start(Instant),
    Stop(Instant),
}
#[allow(dead_code)] // only carried to another thread to be freed there
pub enum Trash {
    Deck(Box<Deck>),
    Pad(Arc<PadLoop>),
    Voice(Voice),
    Mix(Arc<Mix>),
    Globals(Arc<Globals>),
    Metro(Arc<RtMetro>),
}

/// What the screen may read at any time.
pub struct Shared {
    pub playing: AtomicBool,
    pub fading: AtomicBool,
    pub song: AtomicU64,
    pub t: AtomicI64,
    pub elem: AtomicU32,
    pub looping: AtomicU8,
    pub enq: AtomicI32,
    /// the queued section comes at the end of the bar
    pub hurry: AtomicBool,
    /// where on the arranged timeline the song is left for the one that was asked for, -1 when it isn't
    pub part: AtomicI64,
    pub pad_on: AtomicBool,
    pub counting_in: AtomicBool,
    pub beat: AtomicU32,
    pub accent: AtomicBool,
    pub tracks: [AtomicU32; MAX_TRACKS],
    /// how far the file being tried out is, -1 when none is
    pub heard: AtomicI64,
    pub buses: [AtomicU32; NBUS],
    pub master: [AtomicU32; 2],
    pub load: AtomicU32,
    /// goes up every time the device asks for sound
    pub pulse: AtomicU32,
    /// the metronome runs, the beat of the bar it is on, and a number that goes up on every beat
    pub metro: AtomicBool,
    pub metro_beat: AtomicU32,
    pub metro_tick: AtomicU32,
}
impl Shared {
    pub fn new() -> Self {
        Shared {
            playing: false.into(),
            fading: false.into(),
            song: 0.into(),
            t: 0.into(),
            elem: 0.into(),
            looping: 0.into(),
            enq: (-1).into(),
            hurry: false.into(),
            part: (-1).into(),
            pad_on: false.into(),
            counting_in: false.into(),
            beat: 0.into(),
            accent: false.into(),
            tracks: std::array::from_fn(|_| 0.into()),
            heard: (-1).into(),
            buses: std::array::from_fn(|_| 0.into()),
            master: std::array::from_fn(|_| 0.into()),
            load: 0.into(),
            pulse: 0.into(),
            metro: false.into(),
            metro_beat: 0.into(),
            metro_tick: 0.into(),
        }
    }
}
fn raise(a: &AtomicU32, v: f32) {
    if v > f32::from_bits(a.load(Relaxed)) {
        a.store(v.to_bits(), Relaxed);
    }
}

struct Shot {
    v: Voice,
    pos: usize,
    delay: usize,
    bus: usize,
    gain: f32,
    talk: Talk,
}
#[derive(Clone, Copy, PartialEq)]
enum Talk {
    /// clicks and counts
    No,
    Name,
    Word,
}
struct PadVoice {
    p: Arc<PadLoop>,
    pos: usize,
    gate: Gate,
}

pub struct Engine {
    pub rate: u32,
    rx: Receiver<Cmd>,
    ev: Sender<Event>,
    midi: Sender<MidiOut>,
    trash: Sender<Trash>,
    pub sh: Arc<Shared>,
    cur: Option<Box<Deck>>,
    next: Option<Box<Deck>>,
    out: Vec<Box<Deck>>,
    playing: bool,
    stopping: bool,
    fading: bool,
    g: Arc<Globals>,
    shots: [Option<Shot>; 24],
    /// a file being tried out: (sound, position, frames since it was told to stop)
    hear: Option<(Voice, usize, Option<usize>)>,
    pads: [Option<PadVoice>; 6],
    buf: Vec<[[f32; BLOCK]; 2]>,
    bus_gain: [f32; NBUS],
    boost: f32,
    metro: Option<metro::Ticking>,
    ltc: Ltc,
    sine: f64,
    now: Instant,
}

impl Engine {
    pub fn new(rate: u32, g: Arc<Globals>, rx: Receiver<Cmd>, ev: Sender<Event>, midi: Sender<MidiOut>, trash: Sender<Trash>) -> Engine {
        Engine {
            rate,
            rx,
            ev,
            midi,
            trash,
            sh: Arc::new(Shared::new()),
            cur: None,
            next: None,
            out: Vec::with_capacity(8),
            playing: false,
            stopping: false,
            fading: false,
            g,
            shots: std::array::from_fn(|_| None),
            hear: None,
            pads: std::array::from_fn(|_| None),
            buf: vec![[[0.0; BLOCK]; 2]; NBUS],
            bus_gain: [1.0; NBUS],
            boost: 1.0,
            metro: None,
            ltc: Ltc::new(rate),
            sine: 0.0,
            now: Instant::now(),
        }
    }
    fn secs(&self, s: f64) -> f64 {
        s * self.rate as f64
    }
    fn bin(&self, t: Trash) {
        let _ = self.trash.try_send(t);
    }
    fn bin_deck(&self, d: Option<Box<Deck>>) {
        if let Some(d) = d {
            self.bin(Trash::Deck(d));
        }
    }

    /// How long the music takes to go over into a song.
    fn way_in(&self, d: &Deck) -> f64 {
        match d.song.elems.get(d.e) {
            Some(e) if d.short => e.quarter.clamp(self.secs(SHORT.0), self.secs(SHORT.1)),
            _ => d.song.lead_in as f64,
        }
    }
    /// One song goes over into the other.
    fn cross(&self, from: &mut Deck, to: &mut Deck) {
        let (len, quick) = (self.way_in(to), self.secs(OPEN));
        from.leave(len, self.secs(SHUT), Shape::Power);
        to.beat = Gate::open(quick, Shape::Line);
        to.gate = Gate::open(len, Shape::Power);
        if std::mem::take(&mut to.short) {
            to.gate.step *= 1.0 - SHORT_FROM;
            to.gate.leap = (SHORT_FROM, SHORT_FROM / quick as f32);
        }
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Load(mut d) => {
                if self.playing && self.stopping && self.cur.is_some() {
                    // the one that was told to stop goes on dying away, and this one waits to be started
                    let o = self.cur.replace(d).unwrap();
                    self.push_out(o);
                    self.at_rest();
                } else if self.playing && self.cur.is_some() {
                    // live crossfade
                    let mut o = self.cur.take().unwrap();
                    self.cross(&mut o, &mut d);
                    self.push_out(o);
                    self.fading = false;
                    let id = d.song.id;
                    self.song_started(&d);
                    self.cur = Some(d);
                    let _ = self.ev.try_send(Event::SongChanged(id));
                } else {
                    let o = self.cur.replace(d);
                    self.bin_deck(o);
                }
            }
            Cmd::Next(d) => {
                if let Some(c) = self.cur.as_mut().filter(|_| !d.as_ref().is_some_and(|d| d.asked)) {
                    c.part = None;
                }
                let o = std::mem::replace(&mut self.next, d);
                self.bin_deck(o);
            }
            Cmd::Go(rush) => self.part(rush),
            Cmd::Update(mut d) => {
                let id = d.song.id;
                let mut moved = false;
                for slot in [&mut self.cur, &mut self.next] {
                    let Some(o) = slot.as_mut().filter(|o| o.song.id == id) else { continue };
                    let was = &o.song.elems;
                    let here = was.get(o.e).map(|e| (e.id, o.pos - e.start, e.end - e.start));
                    let started = o.t() != o.song.start_t;
                    let was_here = was.get(o.e).map(|e| (e.start, e.end, e.bar, o.song.end_t - e.tl0));
                    if let Some((eid, off, len)) = here.filter(|_| started) {
                        if let Some(n) = d.song.elems.iter().position(|e| e.id == eid) {
                            let e = &d.song.elems[n];
                            // a new tempo changes the length; stay at the same musical spot. A new start is only a cut:
                            // the recording goes on where it is
                            let l = e.end - e.start;
                            let off = if (e.bar as f64 / was[o.e].bar.max(1) as f64 - 1.0).abs() > 1e-4 { off * l / len.max(1) } else { o.pos - e.start };
                            d.e = n;
                            d.pos = e.start + off.clamp(0, (l - 1).max(0));
                            // sections may have moved: what was said is known by the section, not by its place
                            let again = |x: usize| d.song.elems.iter().position(|e| e.id == was[x].id);
                            d.named = o.named.map(|x| x.and_then(again));
                            d.says = match (o.says, d.named) {
                                (Says::Other(_), Some(Some(x))) => Says::Other(d.song.elems[x].start - d.song.elems[n].end),
                                (Says::Other(_), _) => Says::Nothing,
                                (x, _) => x,
                            };
                        } else {
                            let t = o.t();
                            d.seek(t);
                        }
                    }
                    if d.gains.len() == o.gains.len() {
                        d.gains.copy_from_slice(&o.gains);
                    }
                    (d.gate, d.beat) = (o.gate, o.beat);
                    // a click or a pad has one section: whether it goes on or ends counts from the moment it is changed
                    d.looping = match (&was[..], &d.song.elems[..]) {
                        ([a], [b]) if a.infinite != b.infinite => if b.infinite { 2 } else { 0 },
                        _ => o.looping,
                    };
                    if o.count == Counting::Entry {
                        let k = d.song.elems.get(d.e).zip(o.song.elems.get(o.e)).map_or(1.0, |(a, b)| a.bar as f64 / b.bar.max(1) as f64);
                        d.go_on_counting(o, k);
                    }
                    d.count = o.count;
                    d.preroll = o.preroll.min(d.count_len());
                    (d.back, d.faded, d.old_faded) = (o.back, o.faded, o.old_faded);
                    d.pad_auto = o.pad_auto;
                    d.pad_stage = o.pad_stage;
                    d.part = o.part;
                    moved = was_here != d.song.elems.get(d.e).map(|e| (e.start, e.end, e.bar, d.song.end_t - e.tl0));
                    std::mem::swap(o, &mut d);
                    break;
                }
                self.bin(Trash::Deck(d));
                if moved {
                    self.part_again();
                }
            }
            Cmd::Mix(id, m) => {
                let mut old = None;
                for d in self.cur.iter_mut().chain(self.next.iter_mut()).chain(self.out.iter_mut()) {
                    if d.song.id == id && d.gains.len() == m.tracks.len() {
                        if let Some(o) = old.replace(std::mem::replace(&mut d.mix, m.clone())) {
                            let _ = self.trash.try_send(Trash::Mix(o));
                        }
                    }
                }
                self.bin(Trash::Mix(old.unwrap_or(m)));
            }
            Cmd::Globals(g) => {
                let o = std::mem::replace(&mut self.g, g);
                self.bin(Trash::Globals(o));
            }
            Cmd::Play => {
                if self.playing && !self.stopping {
                    return;
                }
                let Some(mut d) = self.cur.take() else { return };
                if d.song.elems.is_empty() {
                    self.cur = Some(d);
                    return;
                }
                if self.stopping && d.song.tracks.is_empty() {
                    // played again before the stop was through
                    let first = d.song.start_t;
                    d.seek(first);
                    d.enq = None;
                }
                if !self.stopping {
                    (d.gate.v, d.beat.v) = (0.0, 0.0);
                }
                d.all(1.0, self.secs(OPEN));
                let e = &d.song.elems[d.e];
                // a count-in, when starting right at a section that has none of its own
                d.count = if d.t() == d.song.start_t && !d.song.lead.is_empty() {
                    Counting::Song
                } else if self.g.preroll && d.pos == e.start {
                    Counting::Section
                } else {
                    Counting::No
                };
                (d.preroll, d.early) = (d.count_len(), 0);
                self.playing = true;
                self.metro_off();
                self.stopping = false;
                self.fading = false;
                self.song_started(&d);
                self.cur = Some(d);
                let _ = self.midi.try_send(MidiOut::Start(self.now));
            }
            Cmd::Stop => {
                let quick = self.secs(SHUT);
                if let (true, Some(d)) = (self.playing, self.cur.as_mut()) {
                    d.all(0.0, quick);
                    d.part = None;
                    self.stopping = true;
                    self.fading = false;
                }
                for d in &mut self.out {
                    d.all(0.0, quick);
                }
                self.hush();
            }
            Cmd::Rtz => {
                if let Some(d) = self.cur.as_mut() {
                    let first = d.song.start_t;
                    self.go_to(first);
                }
            }
            Cmd::Fade => {
                let (len, quick) = (self.secs(FADE_SECS), self.secs(OPEN));
                if let (true, Some(d)) = (self.playing && !self.stopping, self.cur.as_mut()) {
                    self.fading = !self.fading;
                    if self.fading {
                        // told to stop after all
                        d.part = None;
                    }
                    d.gate.go(if self.fading { 0.0 } else { 1.0 }, len, Shape::Line);
                    // they stay until the music is gone, and are let in again when it had just been
                    d.beat.go(1.0, quick, Shape::Line);
                    // what is on its way out and gone sooner than that is left alone
                    for o in self.out.iter_mut().filter(|o| o.gate.to > 0.0 || o.gate.left() > len) {
                        o.gate.go(0.0, len, Shape::Line);
                    }
                }
            }
            Cmd::Seek(t) => self.go_to(t),
            Cmd::Enqueue(e) => {
                if let Some(d) = self.cur.as_mut() {
                    (d.cut, d.tell) = (None, false);
                    d.enq = e.filter(|e| *e < d.song.elems.len());
                    // going somewhere else lets a repeat go
                    if d.enq.is_some_and(|e| e != d.e) {
                        d.looping = 0;
                    }
                }
            }
            Cmd::Hurry(e) => {
                if let Some(d) = self.cur.as_mut().filter(|d| e < d.song.elems.len()) {
                    let x = &d.song.elems[d.e];
                    // the last bar ends with the section
                    d.cut = Some(x.beats.iter().find(|b| b.1 == 0 && b.0 > d.pos).map_or(x.end, |b| b.0));
                    d.named = None;
                    d.enq = Some(e);
                    if e != d.e {
                        d.looping = 0;
                    }
                }
            }
            Cmd::Loop(m) => {
                if let Some(d) = self.cur.as_mut() {
                    d.looping = m;
                    d.enq = None;
                }
            }
            Cmd::Pad(p) => self.set_pad(p),
            Cmd::Hear(v) => {
                if v.is_some() && self.playing {
                    // never into a running show
                    v.into_iter().for_each(|v| self.bin(Trash::Voice(v)));
                } else if let Some(v) = v {
                    if let Some(o) = self.hear.replace((v, 0, None)) {
                        self.bin(Trash::Voice(o.0));
                    }
                } else if let Some(h) = self.hear.as_mut() {
                    h.2.get_or_insert(0);
                }
            }
            Cmd::Metro(m) => self.metro_on(m),
            Cmd::MetroTo(m) => self.metro_to(m),
            Cmd::MetroOff => self.metro_off(),
            Cmd::Say(v) => {
                self.hush();
                self.shot(v, 0, B_GUIDE, 1.0, Talk::Word);
            }
        }
    }
    fn go_to(&mut self, t: i64) {
        let open = self.secs(OPEN);
        if let Some(d) = self.cur.as_mut() {
            let (from, line) = (d.pos - d.preroll, d.line);
            if d.preroll > 0 && d.gate.to > 0.0 {
                // it was still on its way up under the count
                d.gate.go(1.0, open, Shape::Line);
            }
            d.seek(t);
            d.enq = None;
            d.preroll = 0;
            if self.playing {
                d.old = from;
                d.seam = SEAM;
                d.line = line;
            }
        }
        self.part_again();
        self.hush();
    }
    /// Drops spoken cues that no longer fit.
    fn hush(&mut self) {
        for s in &mut self.shots {
            if s.as_ref().is_some_and(|x| x.bus == B_GUIDE) {
                if let Some(x) = s.take() {
                    let _ = self.trash.try_send(Trash::Voice(x.v));
                }
            }
        }
    }
    fn push_out(&mut self, mut d: Box<Deck>) {
        d.part = None;
        d.uncount();
        if self.out.len() == self.out.capacity() {
            let o = self.out.remove(0);
            self.bin(Trash::Deck(o));
        }
        self.out.push(d);
    }
    fn pad_active(&self) -> bool {
        self.pads.iter().flatten().any(|p| p.gate.to > 0.0)
    }
    fn set_pad(&mut self, p: Option<Arc<PadLoop>>) {
        let len = self.secs(self.g.pad_fade.max(0.05) as f64);
        let mut found = false;
        for v in self.pads.iter_mut().flatten() {
            let same = p.as_ref().is_some_and(|p| Arc::ptr_eq(p, &v.p));
            found |= same;
            v.gate.go(if same { 1.0 } else { 0.0 }, len, Shape::Power);
        }
        let Some(p) = p else { return };
        if found {
            return self.bin(Trash::Pad(p));
        }
        let gate = Gate::open(len, Shape::Power);
        let i = self.pads.iter().position(|v| v.is_none()).unwrap_or_else(|| {
            (0..self.pads.len())
                .min_by(|a, b| {
                    let v = |i: &usize| self.pads[*i].as_ref().map(|p| p.gate.v).unwrap_or(0.0);
                    v(a).total_cmp(&v(b))
                })
                .unwrap_or(0)
        });
        if let Some(o) = self.pads[i].replace(PadVoice { p, pos: 0, gate }) {
            self.bin(Trash::Pad(o.p));
        }
    }
    fn song_started(&mut self, d: &Deck) {
        if self.g.pad_linked && (d.song.pad_on || self.pad_active()) {
            if let Some(p) = d.song.pad.clone() {
                self.set_pad(Some(p));
            }
        }
    }
    /// When the spoken shots that pass `f` will have finished, counted from the start of this block.
    fn talked(&self, f: impl Fn(Talk) -> bool) -> usize {
        self.shots.iter().flatten().filter(|s| f(s.talk)).map(|s| s.delay + s.v.len() - s.pos).max().unwrap_or(0)
    }
    /// When a name that is heard for `said` frames will be over, from the start of this block.
    fn naming(&self, said: i64) -> i64 {
        self.shots.iter().flatten().filter(|s| s.talk == Talk::Name).map(|s| s.delay as i64 - s.pos as i64 + said).max().unwrap_or(0)
    }
    fn shot(&mut self, v: Voice, delay: usize, bus: usize, gain: f32, talk: Talk) {
        if gain <= 0.0 {
            return self.bin(Trash::Voice(v));
        }
        let i = self
            .shots
            .iter()
            .position(|s| s.is_none())
            .unwrap_or_else(|| (0..self.shots.len()).max_by_key(|i| self.shots[*i].as_ref().map(|s| s.pos)).unwrap_or(0));
        if let Some(o) = self.shots[i].replace(Shot { v, pos: 0, delay, bus, gain, talk }) {
            self.bin(Trash::Voice(o.v));
        }
    }
    fn beat(&mut self, level: u8, at: usize, d: &Deck, gain: f32) {
        let l = level % 4;
        if l < 2 {
            self.sh.beat.fetch_add(1, Relaxed);
            self.sh.accent.store(l == 0, Relaxed);
        }
        // a song with a click of its own has none before it begins
        if d.song.click || (d.count == Counting::Entry && d.preroll > 0) {
            let (meter, l) = click_for(level, &d.mix.click_vols);
            let v = d.song.clicks.as_ref().unwrap_or(&self.g.clicks)[l].clone();
            self.shot(v, at, B_CLICK, d.mix.click_vols[meter][l] * gain, Talk::No);
        }
    }
    fn count(&mut self, k: usize, at: usize, gain: f32) {
        // a number never talks over a word placed by hand
        if self.talked(|t| t == Talk::Word) > at {
            return;
        }
        if let Some(v) = self.g.counts.get(k).cloned() {
            self.shot(v, at, B_GUIDE, gain, Talk::No);
        }
    }

    /// What the guide says on a beat of the count-in: a number, or the name of the section that follows.
    fn lead_says(&mut self, l: &Lead, d: &Deck, at: usize, gain: f32) {
        let over = d.count == Counting::Entry;
        let Some(k) = l.count.filter(|_| d.song.voice_guide || over || d.count == Counting::Section) else { return };
        let to = d.called().filter(|_| d.song.voice_guide || over);
        let gain = if over { gain * d.song.loud() } else { gain };
        match (l.named, to) {
            (Some(0), Some(e)) => self.shot(e.voice.clone().unwrap(), at, B_GUIDE, gain, Talk::Name),
            // the name isn't over yet
            (Some(b), Some(e)) if !e.counts(b as usize, e) => {}
            _ => self.count(k as usize, at, gain),
        }
    }

    /// Plays one deck from `i` towards `n`; stops early when another song has to start.
    fn run(&mut self, d: &mut Deck, mut i: usize, n: usize, leaving: bool) -> (usize, After) {
        while i < n {
            let song = d.song.clone();
            let Some(el) = song.elems.get(d.e) else { return (n, After::End) };
            if d.part.is_some_and(|p| d.preroll > 0 || d.pos >= p.cut || (p.under == 0 && d.gate.shut())) {
                return (i, After::Over);
            }
            let master = lane(&song, &d.mix.taken, Target::Master, d.t(), d.mix.master).unwrap_or(d.mix.master);
            if d.preroll > 0 {
                let still = d.preroll - d.early;
                let run = (n - i).min(if still > 0 { still } else { d.preroll } as usize);
                let p = d.pos - d.preroll;
                if still <= 0 {
                    self.music_early(d, &song, i, run, p, master);
                }
                for l in d.leads().iter().filter(|l| l.at >= p && l.at < p + run as i64) {
                    let o = i + (l.at - p) as usize;
                    self.beat(l.level, o, d, 1.0);
                    self.lead_says(l, d, o, 1.0);
                }
                d.preroll -= run as i64;
                i += run;
                continue;
            }
            let t = d.t();
            let end = d.exit(el.end);
            let mut run = (n - i) as i64;
            run = run.min(end - d.pos).min(song.end_t - t).max(0);
            // is it time for the next song to come in underneath?
            let target = d.target();
            if !leaving && d.part.is_none() && target.is_none() && matches!(song.trans, Transition::Overlap | Transition::Crossfade) {
                if let Some(nx) = &self.next {
                    let trig = (song.end_t - nx.song.lead_in).max(el.tl0);
                    if t >= trig {
                        return (i, After::Next { cross: song.trans == Transition::Crossfade });
                    }
                    run = run.min(trig - t);
                }
            }
            run = run.min(d.mind(target, self.secs(EARLY) as i64) - d.pos).max(0);
            let r = run as usize;
            if r > 0 {
                self.tracks(d, &song, i, r, t, target.is_none(), master);
                if !leaving {
                    self.cues(d, &song, i, run, t, target);
                }
                d.pos += run;
                i += r;
            }
            if d.pos >= end || d.t() >= song.end_t {
                match target {
                    _ if d.part.is_some() => return (i, After::Over),
                    Some(to) => {
                        if d.enq.take().is_none() && d.looping == 1 {
                            d.looping = 0;
                        }
                        d.jump(to);
                    }
                    None if leaving => return (i, After::End),
                    None if song.trans.runs_on() && self.next.is_some() => return (i, After::Next { cross: false }),
                    None => return (i, After::End),
                }
            }
        }
        (n, After::Nothing)
    }

    #[allow(clippy::too_many_arguments)]
    fn tracks(&mut self, d: &mut Deck, song: &RtSong, i: usize, r: usize, t: i64, last: bool, master: f32) {
        let mix = d.mix.clone();
        let ends = |g: &Gate, m: f32| (g.shape.at(g.v) * m, g.shape.at(g.peek(r)) * m);
        // the band's click and guide go past the master: whatever the audience hears, the band hears these whole
        let (music, band) = (ends(&d.gate, master), ends(&d.beat, 1.0));
        // a repeat that is let go in the middle of the way out, or a fade that was just drawn, takes a moment to get there
        let f0 = if d.faded.is_nan() { d.fade(d.pos, last) } else { d.faded };
        let step = r as f32 / self.secs(FADE_CATCH) as f32;
        let f1 = f0 + (d.fade(d.pos + r as i64, last) - f0).clamp(-step, step);
        d.faded = f1;
        let seam0 = d.seam.max(0) as f32 / SEAM as f32;
        let seam1 = (d.seam - r as i32).max(0) as f32 / SEAM as f32;
        let solo = mix.tracks.iter().any(|t| t.2);
        // the song's own guide has a place of its own in the file, see `Deck::mind`
        let line = match d.says {
            Says::On => d.pos,
            Says::Other(by) => d.pos + by,
            Says::Nothing => NOWHERE,
        };
        if let Some(was) = d.line.filter(|l| *l != line) {
            (d.line_old, d.line_seam) = (was, SEAM);
        }
        d.line = Some(line);
        for (k, tr) in song.tracks.iter().enumerate() {
            let Some((vol, mute, so, pan)) = mix.tracks.get(k).copied() else { continue };
            let id = song.track_ids[k];
            let vol = lane(song, &mix.taken, Target::Track(id), t, vol).unwrap_or(vol);
            let mute = lane(song, &mix.taken, Target::TrackMute(id), t, 0.0).map(|v| v > 0.5).unwrap_or(mute);
            // the band keeps its click and its guide
            let ours = matches!(tr.bus, B_CLICK | B_GUIDE);
            let goal = if mute || (solo && !so && !ours) { 0.0 } else { vol };
            let was = d.gains[k];
            let now = was + (goal - was) * (r as f32 / BLOCK as f32).min(1.0);
            let now = if (now - goal).abs() < 1e-4 { goal } else { now };
            d.gains[k] = now;
            // the balance glides too, a small step per block
            let pan = d.pans[k] + (pan - d.pans[k]).clamp(-0.04, 0.04);
            d.pans[k] = pan;
            let side = ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0));
            let Some(p) = &tr.pcm else { continue };
            let ((e0, e1), f0, f1, old) = if ours { (band, 1.0, 1.0, 1.0) } else { (music, f0, f1, d.old_faded) };
            let (pos, was_at, seam, seam0, seam1) = if tr.bus == B_GUIDE {
                let left = |n: i32| (d.line_seam - n).max(0) as f32 / SEAM as f32;
                (line, d.line_old, d.line_seam, left(0), left(r as i32))
            } else {
                (d.pos, d.old, d.seam, seam0, seam1)
            };
            let b = &mut self.buf[tr.bus];
            let (l, rr) = b.split_at_mut(1);
            let (l, rr) = (&mut l[0][i..i + r], &mut rr[0][i..i + r]);
            if seam > 0 {
                p.mix(was_at, l, rr, was * e0 * old * seam0, now * e1 * old * seam1, side);
            }
            let pk = p.mix(pos, l, rr, was * e0 * f0 * (1.0 - seam0), now * e1 * f1 * (1.0 - seam1), side);
            raise(&self.sh.tracks[k], pk);
        }
        d.old += r as i64;
        d.seam -= r as i32;
        let on = |x: i64| if x >= NOWHERE { NOWHERE } else { x + r as i64 };
        (d.line, d.line_old) = (Some(on(line)), on(d.line_old));
        d.line_seam = (d.line_seam - r as i32).max(0);
        (d.gate.v, d.beat.v) = (d.gate.peek(r), d.beat.peek(r));
    }

    fn cues(&mut self, d: &mut Deck, song: &RtSong, i: usize, run: i64, t: i64, target: Option<usize>) {
        let el = &song.elems[d.e];
        let (a, b) = (d.pos, d.pos + run);
        let gain = d.beat.now();
        let at = |f: i64| i + (f - a) as usize;
        let from = el.clicks.partition_point(|c| c.0 < a);
        for (f, lv) in el.clicks[from..].iter().take_while(|c| c.0 < b) {
            self.beat(*lv, at(*f), d, gain);
        }
        // the end of a count-in, when the recording starts before its first downbeat
        for l in d.leads().iter().filter(|l| l.at >= a && l.at < b) {
            self.lead_says(l, d, at(l.at), gain);
        }
        // the app's own guide also speaks where the one that came with the song would say the wrong thing, if that can be heard
        let speaks = song.voice_guide || (d.says == Says::Nothing && song.tracks.iter().zip(&d.gains).any(|(t, g)| t.bus == B_GUIDE && t.pcm.is_some() && *g > 0.0));
        // a section asked for in a hurry, or in the last bar, is named on the next beat, or at once when the bar has none left
        let rush = d.enq.is_some() && d.cut.is_some();
        // in place of the song's guide it is as loud as that one
        let loud = if song.voice_guide { gain } else { gain * song.guide_top };
        let mut named_at = None;
        if d.tell && speaks {
            let next = el.beats.iter().map(|x| x.0).find(|f| *f >= a && *f < d.exit(el.end));
            if next.is_none_or(|f| f < b) {
                d.tell = false;
                let to = target.map(|x| &song.elems[x]).filter(|x| x.guide && x.kind != Kind::CountOff);
                if let Some(v) = to.and_then(|x| x.voice.clone()) {
                    // after a name that is still being said: the person has changed their mind
                    let o = next.map_or(i, at).max(self.talked(|t| t == Talk::Name));
                    self.shot(v, o, B_GUIDE, loud, Talk::Name);
                    named_at = next;
                }
            }
        }
        // words come before counts here, so a count on the same beat gives way
        let w = song.words.partition_point(|w| w.0 < t);
        // once the band is told of another song, this one's guide has nothing more to say
        let quiet = d.part.map_or(i64::MAX, |p| p.from);
        for (f, v, once) in song.words[w..].iter().take_while(|w| w.0 < t + run) {
            if (*once && d.repeat) || a + f - t >= quiet {
                continue;
            }
            let mut o = i + (f - t) as usize;
            let named = speaks && !rush && el.last_bar.first().is_some_and(|x| *x >= a && *x < b && at(*x) == o);
            if named {
                // the section's name starts on this very beat: the word follows it
                if let Some(x) = target.map(|x| &song.elems[x]).filter(|x| x.guide && x.kind != Kind::CountOff) {
                    o += x.voice.as_ref().map_or(0, |v| v.len());
                }
            }
            let o = o.max(self.talked(|t| t != Talk::No));
            self.shot(v.clone(), o, B_GUIDE, gain, Talk::Word);
        }
        if speaks {
            for (f, k) in el.counts.iter().filter(|c| c.0 >= a && c.0 < b.min(quiet)) {
                self.count(*k as usize, at(*f), loud);
            }
            if let Some(to) = target.map(|x| &song.elems[x]).filter(|x| rush && self.g.count_each && x.count_in && x.kind != Kind::CountOff) {
                for (f, k) in el.beats.iter().filter(|x| x.0 >= a && x.0 < b && Some(x.0) != named_at && x.1 > 0) {
                    // whatever is left of the bar once the name is over
                    if el.group == 0 || self.naming(to.said) <= at(*f) as i64 {
                        self.count(*k as usize, at(*f), loud);
                    }
                }
            }
            for (k, f) in el.last_bar.iter().enumerate().filter(|c| !rush && *c.1 >= a && *c.1 < b.min(quiet) && Some(*c.1) != named_at) {
                let off = el.kind == Kind::CountOff;
                let to = target.map(|x| &song.elems[x]).filter(|x| x.kind != Kind::CountOff);
                let name = to.filter(|x| x.guide).and_then(|x| x.voice.clone());
                match (k, name) {
                    // the name takes the place of "one"
                    (0, Some(v)) => self.shot(v, at(*f), B_GUIDE, loud, Talk::Name),
                    (_, Some(_)) if to.is_some_and(|x| !el.counts(k, x)) => {}
                    _ if off || (self.g.count_each && to.is_some_and(|x| x.count_in)) => self.count(k, at(*f), loud),
                    _ => {}
                }
            }
        }
        if let Some(p) = d.part {
            self.farewell(d, p, i, run, gain);
        }
        // MIDI
        let muted = lane(song, &d.mix.taken, Target::MidiMute, t, 0.0).map(|v| v > 0.5).unwrap_or(self.g.midi_mute);
        let when = |f: i64| self.now + Duration::from_secs_f64((i as i64 + f) as f64 / self.rate as f64);
        if !muted {
            let m = song.midi.partition_point(|m| m.0 < t);
            for (f, msg, once) in song.midi[m..].iter().take_while(|m| m.0 < t + run) {
                if !(*once && d.repeat) {
                    let _ = self.midi.try_send(MidiOut::Cue(*msg, when(f - t)));
                }
            }
        }
        if self.g.clock && el.quarter > 0.0 {
            let tick = el.quarter / 24.0;
            let (x, y) = (((a - el.start) as f64 / tick).ceil() as i64, ((b - el.start) as f64 / tick).ceil() as i64);
            for k in x..y {
                let _ = self.midi.try_send(MidiOut::Tick(when((k as f64 * tick) as i64 + el.start - a)));
            }
        }
        // pads that only cover the start and end
        if self.g.pad_linked && song.pad_on && song.pad_intro_outro && target.is_none_or(|x| x > d.e) {
            let intro = t - song.start_t > self.secs(PAD_INTRO_SECS) as i64;
            let outro = t > song.end_t - self.secs(PAD_OUTRO_SECS) as i64;
            let stage = if outro { 2 } else { intro as u8 };
            if stage != d.pad_stage {
                d.pad_stage = stage;
                self.set_pad(if stage == 1 { None } else { song.pad.clone() });
            }
        }
        if let Some(v) = lane(song, &d.mix.taken, Target::PadOn, t, 0.0) {
            if v != d.pad_auto {
                d.pad_auto = v;
                self.set_pad(if v > 0.5 { song.pad.clone() } else { None });
            }
        }
    }

    pub fn render(&mut self, out: &mut [f32], ch: usize) {
        self.now = Instant::now();
        while let Ok(c) = self.rx.try_recv() {
            self.command(c);
        }
        out.fill(0.0);
        let mut at = 0;
        for c in out.chunks_mut(BLOCK * ch) {
            let n = c.len() / ch;
            self.block(c, ch, n);
            at += n;
            self.now += Duration::from_secs_f64(n as f64 / self.rate as f64);
        }
        let took = Instant::now().checked_duration_since(self.now - Duration::from_secs_f64(at as f64 / self.rate as f64));
        let load = took.unwrap_or_default().as_secs_f64() * self.rate as f64 / at.max(1) as f64;
        let was = f32::from_bits(self.sh.load.load(Relaxed));
        self.sh.load.store((was * 0.98 + load as f32 * 0.02).to_bits(), Relaxed);
        self.publish();
    }
    fn publish(&self) {
        let s = &self.sh;
        s.pulse.fetch_add(1, Relaxed);
        s.playing.store(self.playing && !self.stopping, Relaxed);
        s.fading.store(self.fading, Relaxed);
        s.metro.store(self.metro.as_ref().is_some_and(|m| m.on), Relaxed);
        s.pad_on.store(self.pad_active(), Relaxed);
        if let Some(d) = &self.cur {
            s.song.store(d.song.id, Relaxed);
            s.t.store(d.t(), Relaxed);
            s.elem.store(d.e as u32, Relaxed);
            s.looping.store(d.looping, Relaxed);
            s.enq.store(d.enq.map(|e| e as i32).unwrap_or(-1), Relaxed);
            s.hurry.store(d.enq.is_some() && d.cut.is_some(), Relaxed);
            s.part.store(d.part.map_or(-1, |p| d.t() + p.cut - d.pos), Relaxed);
            s.counting_in.store(d.preroll > 0, Relaxed);
        }
    }
    fn at_rest(&mut self) {
        self.playing = false;
        self.stopping = false;
        self.fading = false;
        let _ = self.midi.try_send(MidiOut::Stop(self.now));
    }
    fn halt(&mut self, d: &mut Deck, rewind: bool) {
        d.preroll = 0;
        d.count = Counting::No;
        d.part = None;
        (d.seam, d.line_seam) = (0, 0);
        (d.gate.v, d.beat.v) = (0.0, 0.0);
        if rewind {
            let s = d.song.start_t;
            d.enq = None;
            d.seek(s);
        }
        self.at_rest();
    }

    fn block(&mut self, out: &mut [f32], ch: usize, n: usize) {
        for b in &mut self.buf {
            b[0][..n].fill(0.0);
            b[1][..n].fill(0.0);
        }
        // songs on their way out
        let mut k = 0;
        while k < self.out.len() {
            let mut d = self.out.swap_remove(k);
            let (_, after) = self.run(&mut d, 0, n, true);
            if matches!(after, After::End) || (d.gate.shut() && d.beat.shut()) {
                self.bin(Trash::Deck(d));
            } else {
                self.out.push(d);
                let l = self.out.len() - 1;
                self.out.swap(k, l);
                k += 1;
            }
        }
        let t0 = self.cur.as_ref().map(|d| d.t()).unwrap_or(0);
        let was_playing = self.playing;
        let mut i = 0;
        while self.playing && i < n {
            let Some(mut d) = self.cur.take() else { break };
            let (at, after) = self.run(&mut d, i, n, false);
            i = at;
            match after {
                After::Nothing => {
                    if d.gate.shut() && d.beat.to > 0.0 {
                        // the music has faded away, and now click and guide may go too
                        d.beat.go(0.0, self.secs(SHUT), Shape::Line);
                    }
                    if d.gate.shut() && d.beat.shut() {
                        // Stop keeps its place in a recording; a finished fade goes back to the start, and so does a
                        // song with only a click or pad, which would otherwise go on in the middle of a bar
                        let rewind = self.fading || d.song.tracks.is_empty();
                        self.halt(&mut d, rewind);
                    }
                    self.cur = Some(d);
                }
                After::Next { cross } => {
                    let mut nx = self.next.take().unwrap();
                    let id = nx.song.id;
                    if cross {
                        self.cross(&mut d, &mut nx);
                    } else {
                        (nx.gate.v, nx.beat.v) = (1.0, 1.0);
                    }
                    self.after_song(&d, Some(&nx));
                    if d.t() < d.song.end_t {
                        // the part after the hand-over inside this block
                        self.run(&mut d, i, n, true);
                        self.push_out(d);
                    } else {
                        self.bin(Trash::Deck(d));
                    }
                    self.song_started(&nx);
                    self.fading = false;
                    self.cur = Some(nx);
                    let _ = self.ev.try_send(Event::SongChanged(id));
                }
                After::Over => self.go_over(d, i, n),
                After::End => {
                    self.after_song(&d, None);
                    let id = d.song.id;
                    self.halt(&mut d, true);
                    self.cur = Some(d);
                    let _ = self.ev.try_send(Event::Ended(id));
                }
            }
        }
        self.pads_and_shots(n);
        self.output(out, ch, n, t0);
        if was_playing {
            if let (Some((rate, c)), Some(d)) = (self.g.smpte, &self.cur) {
                // the timecode starts with the music, not with the count
                if let (Some(s), true) = (d.song.smpte.filter(|_| d.preroll == 0), (c as usize) < ch) {
                    let mut tmp = [0.0f32; BLOCK];
                    self.ltc.render(&mut tmp[..n], s + t0 as f64 / self.rate as f64, rate);
                    // timecode owns its output: nothing else may be mixed in
                    out.chunks_exact_mut(ch).zip(&tmp).for_each(|(f, v)| f[c as usize] = *v);
                }
            }
        }
        if let Some(c) = self.g.sine.filter(|c| (*c as usize) < ch) {
            let w = 440.0 / self.rate as f64;
            for f in out.chunks_exact_mut(ch) {
                f[c as usize] = (self.sine * std::f64::consts::TAU).sin() as f32 * 0.5;
                self.sine = (self.sine + w).fract();
            }
        }
    }
    fn after_song(&mut self, d: &Deck, next: Option<&Deck>) {
        let follows = next.is_some_and(|n| n.song.pad_on);
        if self.g.pad_linked && !d.song.continue_pad && !follows && self.pad_active() {
            self.set_pad(None);
        }
    }
    fn pads_and_shots(&mut self, n: usize) {
        // the pads go past the master too: they hold the room together while the music goes down
        for k in 0..self.pads.len() {
            let Some(v) = self.pads[k].as_mut() else { continue };
            let (g0, g1) = (v.gate.shape.at(v.gate.v), v.gate.shape.at(v.gate.peek(n)));
            let len = v.p.l.len();
            let b = &mut self.buf[B_PAD];
            for i in 0..n {
                let g = g0 + (g1 - g0) * i as f32 / n as f32;
                b[0][i] += v.p.l[v.pos] * g;
                b[1][i] += v.p.r[v.pos] * g;
                v.pos = (v.pos + 1) % len;
            }
            v.gate.v = v.gate.peek(n);
            if v.gate.v <= 0.0 && v.gate.to <= 0.0 {
                let o = self.pads[k].take().unwrap();
                self.bin(Trash::Pad(o.p));
            }
        }
        // the click's gain comes before every volume, so a boosted click keeps its balance and its faders; it is rounded
        // off by itself, or it would push the music on the same output down with it
        let g0 = self.boost;
        let g1 = self.cur.as_ref().map_or(g0, |d| d.mix.click_boost);
        self.boost = g1;
        let loud = g0 > 1.0 || g1 > 1.0;
        let drive = |x: f32, i: usize| ceiling(x * (g0 + (g1 - g0) * i as f32 / n as f32));
        if loud {
            // a recorded click; the app's own follows below
            for c in &mut self.buf[B_CLICK] {
                c[..n].iter_mut().enumerate().for_each(|(i, x)| *x = drive(*x, i));
            }
        }
        for k in 0..self.shots.len() {
            let Some(s) = self.shots[k].as_mut() else { continue };
            let b = &mut self.buf[s.bus];
            let click = loud && s.bus == B_CLICK;
            let skip = s.delay.min(n);
            s.delay -= skip;
            let m = (n - skip).min(s.v.len() - s.pos);
            for i in 0..m {
                let x = s.v[s.pos + i];
                let x = if click { drive(x, skip + i) } else { x } * s.gain;
                b[0][skip + i] += x;
                b[1][skip + i] += x;
            }
            s.pos += m;
            if s.pos >= s.v.len() {
                let o = self.shots[k].take().unwrap();
                self.bin(Trash::Voice(o.v));
            }
        }
    }
    /// The file being tried out goes straight to the main output, past mutes and solos.
    fn tried(&mut self, out: &mut [f32], ch: usize, n: usize) {
        const EDGE: usize = 480;
        if self.playing {
            if let Some(h) = self.hear.as_mut() {
                h.2.get_or_insert(0);
            }
        }
        let Some((v, pos, stop)) = self.hear.as_mut() else { return };
        let c0 = self.g.routes.get(B_OTHER).map_or(0, |r| r.ch as usize);
        let c0 = if c0 < ch { c0 } else { 0 };
        let m = n.min(v.len() - *pos);
        for i in 0..m {
            let up = ((*pos + i) as f32 / EDGE as f32).min(1.0);
            let down = stop.map_or(1.0, |s| 1.0 - ((s + i) as f32 / EDGE as f32).min(1.0));
            let x = v[*pos + i] * up * down;
            out[i * ch + c0] += x;
            if c0 + 1 < ch {
                out[i * ch + c0 + 1] += x;
            }
        }
        *pos += m;
        if let Some(s) = stop {
            *s += n;
        }
        let over = *pos >= v.len() || stop.is_some_and(|s| s >= EDGE);
        self.sh.heard.store(if over { -1 } else { *pos as i64 }, Relaxed);
        if over {
            if let Some(o) = self.hear.take() {
                self.bin(Trash::Voice(o.0));
            }
        }
    }
    fn output(&mut self, out: &mut [f32], ch: usize, n: usize, t: i64) {
        let g = self.g.clone();
        let mut goal = [1.0f32; NBUS];
        if let Some(d) = &self.cur {
            let solo = d.mix.bus.iter().any(|b| b.solo);
            for (k, b) in d.mix.bus.iter().enumerate().take(NBUS) {
                let vol = lane(&d.song, &d.mix.taken, Target::Bus(k), t, b.vol).unwrap_or(b.vol);
                let mute = lane(&d.song, &d.mix.taken, Target::BusMute(k), t, 0.0).map(|v| v > 0.5).unwrap_or(b.mute);
                let off = mute || (solo && !b.solo) || (g.reference != (k == B_REF) && (k == B_REF || k != B_CLICK));
                goal[k] = if off { 0.0 } else { vol };
            }
        }
        for k in 0..NBUS {
            let g0 = self.bus_gain[k];
            let g1 = goal[k];
            self.bus_gain[k] = g1;
            if g0 == 0.0 && g1 == 0.0 {
                continue;
            }
            let step = (g1 - g0) / n as f32;
            let r = g.routes.get(k).copied().unwrap_or(Route { ch: 0, stereo: true });
            let guide = k == B_CLICK || k == B_GUIDE;
            let (c0, stereo) = if g.auto_pan && ch == 2 { (!guide as usize, false) } else { (r.ch as usize, r.stereo) };
            // an output that isn't there any more falls back to the first pair
            let c0 = if c0 < ch { c0 } else { 0 };
            let stereo = stereo && c0 + 1 < ch;
            let [bl, br] = &self.buf[k];
            let mut pk = 0.0f32;
            for i in 0..n {
                let gg = g0 + step * i as f32;
                let (a, b) = (bl[i] * gg, br[i] * gg);
                pk = pk.max(a.abs()).max(b.abs());
                let f = &mut out[i * ch..(i + 1) * ch];
                if stereo {
                    f[c0] += a;
                    f[c0 + 1] += b;
                } else {
                    f[c0] += (a + b) * 0.5;
                }
            }
            raise(&self.sh.buses[k], pk);
        }
        self.tried(out, ch, n);
        self.metronome(out, ch, n);
        let mut pk = [0.0f32; 2];
        for f in out.chunks_exact_mut(ch) {
            for (c, s) in f.iter_mut().enumerate() {
                pk[c % 2] = pk[c % 2].max(s.abs());
                *s = ceiling(*s);
            }
        }
        raise(&self.sh.master[0], pk[0]);
        raise(&self.sh.master[1], if ch > 1 { pk[1] } else { pk[0] });
    }
}

/// Clean up to -1 dB, then rounds off instead of cracking.
fn ceiling(x: f32) -> f32 {
    let a = x.abs();
    if a > 0.89 { x.signum() * (0.89 + 0.11 * ((a - 0.89) / 0.11).tanh()) } else { x }
}

#[cfg(test)]
mod tests;
