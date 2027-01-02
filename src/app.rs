//! Keeps songs, player, MIDI, remote and screen in step.
pub mod check;
mod device;
mod drawn;
mod files;
mod jobs;
pub mod keeper;
mod metro;
mod phone;
mod player;
mod room;
pub mod plugged;
pub mod ready;
mod saving;
pub mod stage;
mod tone;

use crate::sound::audio::{Audio, Devices};
use crate::sound::engine::*;
use crate::sound::guide::Voices;
use crate::screen::intake::{Hear, Intake, What};
use crate::system::midi::Midi;
use crate::model::*;
use crate::sound::pcm::{Pcm, Want};
use crate::system::remote::Remote;
use crate::library::stems::{self, Draft, Entry, Progress};
use crate::sound::synth::PadLoop;
use crossbeam_channel::{unbounded, Receiver, Sender};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use eframe::egui;
use player::blank_globals;
use saving::{last_list, saved_settings, tidy};

/// The pads of this many songs are made ahead.
const PADS_AHEAD: usize = 40;
/// Two presses closer together than this are one that bounced, as on the phone.
const TWICE: Duration = Duration::from_millis(350);

/// Results coming back from worker threads.
pub enum Done {
    Pcm(Want, Result<Arc<Pcm>, Msg>),
    Voices(u64, Voices),
    /// nothing when it couldn't be made
    Pad(usize, u8, u32, Option<Arc<PadLoop>>),
    /// for the setlist that was open when they were asked for
    Demo(u64, std::io::Result<Setlist>),
    /// files read, waiting for the person's yes
    Read(u64, Option<(Vec<Draft>, Vec<String>)>),
    /// songs ready, whether they go into the setlist, and what went wrong
    Songs(Vec<Song>, bool, Option<String>),
    Tracks(u64, Vec<Track>, f64),
    /// another file for one track: song, track, path, length
    Swap(u64, u64, Result<(PathBuf, f64), String>),
    Heard(u64, Result<Vec<f32>, Msg>),
    Cover(Option<u64>, Option<egui::ColorImage>),
    Library(Vec<Entry>),
    /// what is in the Playback app, or why nobody can tell
    Theirs(u64, Result<Vec<crate::library::playback::Found>, Msg>),
    Click(u64, Option<(f64, f64)>),
    Files(Pick, Vec<PathBuf>),
    Note(String),
    Opened(Result<Setlist, Msg>),
    /// songs from other computers, or why not in Thai and English
    Received(Vec<Result<(Song, Vec<MyType>), Msg>>),
    /// how much is kept ready, and how much room clearing gave back
    Cache(crate::sound::cache::Kept, Option<u64>),
    /// on the battery or not, and how full it is
    Power(Option<(bool, u8)>),
    /// a job that broke down, and which one of its kind it was
    Broke(&'static str, u64),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Songs,
    Folder,
    /// an Ableton project
    Live,
    TracksFor(u64),
    /// more files for the song being imported
    More,
    Swap(u64, u64),
    /// for a song, or for the one being imported
    Cover(Option<u64>),
    Open,
    ExportTo,
    /// where one song goes as a file
    SongTo,
    /// song files from another computer
    SongFrom,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edit {
    Off,
    Setlist,
    Sections,
    Midi,
    Auto,
    Voice,
}
/// The song on its way to where a hand let it go.
#[derive(Clone, Copy)]
pub struct Landing {
    /// where the picture was let go, and where it comes to rest: right there, or on the bar it snaps to
    pub from: f64,
    pub to: f64,
    /// when the picture sets off for the bar, on its own clock
    pub at: f64,
    /// when the player was asked to go there
    pub since: Instant,
}
/// Another song looked at while one plays, with the place it is to begin at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Peek {
    pub id: u64,
    /// what stands under its line, and where it would begin: right there, or on the bar it snaps to
    pub view: f64,
    pub to: f64,
    /// the person chose that place. Before that the song begins the way it always does
    pub chosen: bool,
    /// as `App::pushed`, for this song
    pub pushed: Option<f64>,
    /// when it first showed and when a hand was last on it, on the picture's clock; None until the next picture
    pub since: Option<f64>,
    pub looked: Option<f64>,
}
impl Peek {
    pub fn new(s: &Song) -> Self {
        let t = s.start_point.unwrap_or(0.0);
        Peek { id: s.id, view: t, to: t, chosen: false, pushed: None, since: None, looked: None }
    }
}
/// One end of a section, dragged to another beat. The song changes when it is let go.
#[derive(Clone, Copy, Debug)]
pub struct Trim {
    pub sec: u64,
    pub front: bool,
    /// where in the recording it would be cut
    pub to: f64,
    /// how far from the end itself the hand took it; no number when no hand does, only a picture is taken
    pub grab: f32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MixView {
    Tracks,
    Buses,
    Pad,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    General,
    Look,
    Outputs,
    Midi,
    Mapping,
    Remote,
    Storage,
}
#[derive(Clone)]
struct Slot {
    song: Song,
    have: Vec<bool>,
    pad: bool,
    voices: u64,
    rate: u32,
    trans_next: bool,
    /// asked for by hand, and the place it is to begin at when one was chosen
    to: Option<Option<f64>>,
}
/// The picked song once it was told to come: at the end of the section, or of the bar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Going {
    pub id: u64,
    /// the place that was chosen in it
    pub at: Option<f64>,
    pub rush: bool,
    /// what the player was told of it
    sent: Option<bool>,
    since: Instant,
}
/// Learning a key or MIDI message for an action.
#[derive(Clone, Copy, PartialEq)]
pub enum Learn {
    Off,
    Key(Action),
    Midi(Action),
}

pub struct App {
    pub set: Setlist,
    pub st: Settings,
    pub cur: usize,
    /// song picked during playback, waiting for Select
    pub pending: Option<usize>,
    /// that song shown on the waveform; ask `peeked`, as this may be left from an earlier pick
    pub peek: Option<Peek>,
    /// it was told to come; ask `going_to`, as this may be left from an earlier pick
    going: Option<Going>,
    pub audio: Audio,
    pub midi: Midi,
    pub devices: Arc<Mutex<Devices>>,
    /// what was plugged in when last looked: sound devices with their outputs, and MIDI devices
    known: (Option<Vec<(String, u16)>>, Option<Vec<String>>),
    pub plugged: Option<plugged::Plugged>,
    /// the device the show is on, kept while it is away
    pub home: Option<String>,
    /// the person said to play on another one meanwhile
    pub stray: bool,
    /// the choice in the settings the device was opened for, and when
    opened: (Option<String>, Instant),
    /// how often the device has asked for sound, and when that last went up
    pulse: (u32, Instant),
    /// the song that comes up next and the place in it to begin at: one that was chosen, or where it was on another device
    start_at: Option<(u64, f64)>,
    pub remote: Option<Remote>,
    pub voices: Voices,
    voices_ver: u64,
    voices_asked: (String, Vec<(Kind, u8)>, u32),
    pub pcms: HashMap<Want, Arc<Pcm>>,
    pub failed: HashMap<Want, Msg>,
    loading: HashSet<Want>,
    /// what the songs were played from when the person cleared all of the cache. While this is here nothing is made again
    pub cleared: Option<Arc<HashSet<Want>>>,
    pads: HashMap<(usize, u8, u32), Arc<PadLoop>>,
    pads_asked: HashSet<(usize, u8, u32)>,
    /// the ones that couldn't be made, which nobody waits for
    pads_lost: HashSet<(usize, u8, u32)>,
    pub waves: HashMap<u64, (usize, Arc<Vec<u8>>)>,
    tops: drawn::Tops,
    pool: Arc<rayon::ThreadPool>,
    pub tx: Sender<Done>,
    rx: Receiver<Done>,
    touch: Sender<Vec<(Arc<Pcm>, i64, usize)>>,
    touched: Instant,
    /// what the player has: the song that is up, and the one after it
    slot: Option<Arc<Slot>>,
    next: Option<Arc<Slot>>,
    /// what the player had as the next song before that: it may have begun just as it was taken back
    gone: Option<Arc<Slot>>,
    sent_mix: Option<(u64, Song, Settings, Vec<Target>)>,
    sent_globals: Option<Arc<Settings>>,
    pub taken: Vec<Target>,
    /// the metronome's window is open; it is meant for everyone, not only for the band's ears (never saved)
    pub metro_win: bool,
    pub metro_all: bool,
    /// that window is there by now; where it opened, and where it was last seen; it is wanted in front of the others
    pub metro_open: bool,
    pub metro_spot: Option<egui::Pos2>,
    pub metro_seen: Option<egui::Pos2>,
    pub metro_front: bool,
    pub metro_taps: Vec<Instant>,
    /// the name for a new preset, while it is being typed
    pub metro_name: String,
    /// the preset that is getting another name, with what is typed so far; true until the text box has the keyboard
    pub metro_rename: Option<(usize, String, bool)>,
    /// what the metronome was last told, and its sounds: which ones, for which rate
    told: Option<metro::Told>,
    metro_clicks: Option<((usize, u32), [crate::sound::guide::Voice; 4])>,
    pub busy: Vec<&'static str>,
    pub toast: Option<(String, Instant)>,
    saved: Setlist,
    saved_st: Settings,
    /// when saving last failed; None once everything is on the disk
    save_failed: Option<Instant>,
    changed: Instant,
    undo: Vec<Setlist>,
    redo: Vec<Setlist>,
    last_seen: Arc<Setlist>,
    pub taps: Vec<Instant>,
    /// taps in the click and pad page, which must not start the song on stage
    pub page_taps: Vec<Instant>,
    /// a click and pad song being made
    pub bare: Option<Song>,
    /// a song just added, to be brought into sight in the setlist
    pub look_at: Option<usize>,
    /// the song waiting for a place to be saved
    pub parcel: Option<Song>,
    pub tap_bpm: Option<f64>,
    awake: Option<crate::system::awake::Awake>,
    pub quiet: bool,
    pub falls: crate::screen::falls::Falls,
    // screen state
    pub edit: Edit,
    pub mix: MixView,
    /// the newer skins: the rows of the tracks move their balance instead of their volume
    pub pans: bool,
    pub sel_sec: Option<u64>,
    pub sel_midi: Option<u64>,
    pub sel_voice: Option<u64>,
    pub sel_auto: Option<u64>,
    pub clip: Vec<MidiCue>,
    pub clip_auto: Option<AutoCue>,
    pub song_win: Option<u64>,
    /// open the click choices at the next picture
    pub show_clicks: bool,
    /// the menu under the tempo is open
    pub tempo_open: bool,
    /// the faders for each kind of click stand open beside the click's own
    pub click_open: bool,
    /// the buses whose tracks stand open beside them, and the one to bring in sight with them at the next picture
    pub open_buses: [bool; NBUS],
    pub bus_shown: Option<usize>,
    /// the keys that trim a section take a beat instead of a bar
    pub trim_beats: bool,
    /// an end of the chosen section in the hand
    pub trim: Option<Trim>,
    /// the chosen section in the newer skins once two fingers have moved it or drawn it larger: which one, and what of the
    /// recording is in sight
    pub cut_view: Option<(u64, f64, f64)>,
    pub fade_drag: Option<crate::screen::ui::fades::FadeDrag>,
    /// where a drag of the waveform ended, until the player is there
    pub landing: Option<Landing>,
    /// the song was moved by hand and has not come to rest: how far two fingers or the wheel took it, 0 for a drag
    pub pushed: Option<f64>,
    pub set_win: bool,
    /// a setlist being put together
    pub new_list: Option<crate::screen::panels::NewList>,
    pub settings_win: bool,
    pub check_win: bool,
    pub bench: crate::bench::Bench,
    /// what there is to look at before a show, and when that was last gone through
    pub found: (Vec<check::Found>, Option<Instant>),
    /// the page about the app, while it is open
    pub about: Option<crate::screen::panels::About>,
    /// the songs are locked for the show
    pub stage: bool,
    /// what the computer was when that last counted: see `follow`
    pub dark: bool,
    /// the window of the first start is open
    pub hello: bool,
    /// a person is being shown around
    pub tour: Option<crate::screen::tour::Tour>,
    /// the press that stops a song on stage, waiting for the second one
    sure: Option<(Action, Instant)>,
    /// since when the unlock key is held, on the picture's clock
    pub held: Option<f64>,
    /// on the battery or not, how full it is, and when that was last asked
    pub power: (Option<(bool, u8)>, Option<Instant>),
    pub tab: Tab,
    pub learn: Learn,
    pub fader_grab: HashMap<Action, u8>,
    pub confirm: Option<(String, Confirm)>,
    pub lists: Vec<(PathBuf, String, String, usize)>,
    /// saved setlists that can't be read
    pub bad_lists: usize,
    pub levels: HashMap<u32, f32>,
    pub meters: phone::Meters,
    /// how much is kept ready to play, and when that was last measured
    pub kept: (Option<crate::sound::cache::Kept>, Option<Instant>),
    /// old copies were looked for since the start
    swept: bool,
    pub scroll: Option<f64>,
    /// when the song was last moved by hand, on the picture's clock
    pub looked: f64,
    /// how close the waveform is; the settings take it over when nothing plays, as every change there goes to the player
    pub zoom: f32,
    pub quit_ok: bool,
    /// a reset was asked for: nothing is saved any more
    pub resetting: bool,
    /// setlist, waveform and mixer rows on screen
    pub show: [bool; 3],
    // bringing stems in
    pub intake: Option<Intake>,
    pub reading: Option<(u64, Arc<Progress>, What)>,
    pub saving: Option<Arc<Progress>>,
    pub hear: Option<Hear>,
    /// every language to choose from
    pub langs: Vec<Lang>,
    pub lib_win: bool,
    /// the songs of the Playback app, to choose from
    pub theirs: Option<crate::screen::playback::Theirs>,
    pub lib: Vec<Entry>,
    pub lib_find: String,
    /// a track type being made, and the stem or track it is for
    pub form: Option<(MyType, u64)>,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Confirm {
    DeleteList(PathBuf),
    RemoveSong(u64),
    ClearCache,
    /// everything the app keeps, and then it closes
    ResetApp,
    ResetMap(u64),
    Quit,
    /// another setlist, though the open one couldn't be saved
    OpenList(Box<Setlist>),
    Forget(u64),
    DropIntake,
    /// play though the show's sound device is away
    PlayHere,
    /// the same for the metronome
    MetroHere,
}

impl App {
    pub fn new(quiet: bool, settings: Option<Settings>) -> App {
        let (st, aside) = match settings {
            Some(s) => (tidy(s), None),
            None => saved_settings(&data_dir().join("settings.json"), quiet),
        };
        let midi = Midi::start();
        let (tx, rx) = unbounded();
        let audio = Audio::open(&st.device, Arc::new(blank_globals(&st)), midi.tx.clone());
        let (touch, tr) = unbounded::<Vec<(Arc<Pcm>, i64, usize)>>();
        std::thread::spawn(move || {
            for l in tr {
                l.iter().for_each(|(p, a, n)| p.touch(*a, *n));
            }
        });
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        // leaves room for the sound thread, and keeps memory in hand with long files
        let pool = rayon::ThreadPoolBuilder::new().num_threads((cores / 2).clamp(1, 4)).build().expect("threads");
        let last = last_list();
        let lost = last.is_err();
        let set = last.ok().flatten().unwrap_or_default();
        let first = set.id == 0;
        let mut a = App::of(quiet, st, set, audio, midi, crate::sound::audio::watch(), touch, Arc::new(pool), (tx, rx));
        a.hello = !quiet && !a.st.greeted;
        if a.st.remote_at_start {
            a.remote_on(true);
        }
        if first {
            a.set = a.blank_list();
            // there is nothing before it to go back to
            a.last_seen = Arc::new(a.set.clone());
            // songs to practise on come with the tour, for whoever wants to be shown around. Tests and pictures have them at
            // once, and so has a run that goes wrong on purpose
            if quiet || (cfg!(debug_assertions) && std::env::var_os("LIVESTEMS_FAIL").is_some()) {
                a.make_demo();
            }
        }
        let mut m = vec![];
        if let Some(name) = aside {
            m.push(a.tell(msg!("อ่านการตั้งค่าเดิมไม่ได้ จึงใช้ค่าเริ่มต้น ไฟล์เดิมเก็บไว้ในชื่อ {name}", "Your settings couldn't be read, so the usual ones are used. The old file is kept as {name}", name)));
        }
        if lost {
            m.push(a.t("เปิดเซ็ตลิสต์ล่าสุดไม่ได้ เลือกเซ็ตอื่นได้จากรายการเซ็ตลิสต์", "The last setlist couldn't be opened. Pick another from the list of setlists").into());
        }
        if !m.is_empty() {
            a.say(m.join("\n"));
        }
        a
    }
    /// An app around these parts, with nothing open yet.
    #[allow(clippy::too_many_arguments)]
    fn of(quiet: bool, st: Settings, set: Setlist, audio: Audio, midi: Midi, devices: Arc<Mutex<Devices>>, touch: Sender<Vec<(Arc<Pcm>, i64, usize)>>, pool: Arc<rayon::ThreadPool>, (tx, rx): (Sender<Done>, Receiver<Done>)) -> App {
        let opened = (st.device.clone(), Instant::now());
        let mix = if st.skin == 0 { MixView::Tracks } else { MixView::Buses };
        App {
            saved: set.clone(),
            last_seen: Arc::new(set.clone()),
            set,
            saved_st: st.clone(),
            save_failed: None,
            zoom: st.wave_zoom,
            st,
            cur: 0,
            pending: None,
            going: None,
            peek: None,
            audio,
            midi,
            devices,
            known: (None, None),
            plugged: None,
            home: None,
            stray: false,
            opened,
            pulse: (0, Instant::now()),
            start_at: None,
            remote: None,
            voices: Voices::default(),
            voices_ver: 0,
            voices_asked: Default::default(),
            pcms: HashMap::new(),
            failed: HashMap::new(),
            loading: HashSet::new(),
            cleared: None,
            pads: HashMap::new(),
            pads_asked: HashSet::new(),
            pads_lost: HashSet::new(),
            waves: HashMap::new(),
            tops: Default::default(),
            pool,
            tx,
            rx,
            touch,
            touched: Instant::now(),
            slot: None,
            next: None,
            gone: None,
            sent_mix: None,
            sent_globals: None,
            taken: vec![],
            metro_win: false,
            metro_all: false,
            metro_open: false,
            metro_spot: None,
            metro_seen: None,
            metro_front: false,
            metro_taps: vec![],
            metro_name: String::new(),
            metro_rename: None,
            told: None,
            metro_clicks: None,
            busy: vec![],
            toast: None,
            changed: Instant::now(),
            undo: vec![],
            redo: vec![],
            taps: vec![],
            page_taps: vec![],
            bare: None,
            look_at: None,
            parcel: None,
            tap_bpm: None,
            awake: None,
            quiet,
            falls: Default::default(),
            edit: Edit::Off,
            mix,
            pans: false,
            sel_sec: None,
            sel_midi: None,
            sel_voice: None,
            sel_auto: None,
            clip: vec![],
            clip_auto: None,
            song_win: None,
            show_clicks: false,
            tempo_open: false,
            trim_beats: false,
            trim: None,
            cut_view: None,
            fade_drag: None,
            landing: None,
            pushed: None,
            click_open: false,
            open_buses: [false; NBUS],
            bus_shown: None,
            set_win: false,
            new_list: None,
            settings_win: false,
            check_win: false,
            bench: Default::default(),
            found: (vec![], None),
            about: None,
            stage: false,
            dark: true,
            hello: false,
            tour: None,
            sure: None,
            held: None,
            power: (None, None),
            tab: Tab::General,
            learn: Learn::Off,
            fader_grab: HashMap::new(),
            confirm: None,
            lists: vec![],
            bad_lists: 0,
            levels: HashMap::new(),
            meters: phone::Meters::new(),
            kept: (None, None),
            swept: false,
            scroll: None,
            looked: 0.0,
            quit_ok: false,
            resetting: false,
            show: [true; 3],
            intake: None,
            reading: None,
            saving: None,
            hear: None,
            langs: Lang::all(),
            lib_win: false,
            theirs: None,
            lib: vec![],
            lib_find: String::new(),
            form: None,
        }
    }
    pub fn t(&self, th: &'static str, en: &'static str) -> &'static str {
        self.st.lang.t(th, en)
    }
    /// The same for a sentence with something in it.
    pub fn tell(&self, m: Msg) -> String {
        self.st.lang.tell(&m)
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }
    /// Opens one part of the screen for a picture.
    pub fn preview(&mut self, w: &str) {
        // the picture is taken before the check would come round again
        self.found.1 = None;
        match w {
            "en" => self.st.lang = Lang::En,
            "th" => self.st.lang = Lang::Th,
            // every text a third longer: shows what doesn't fit, and what nobody can translate yet
            "long" => self.st.lang = Lang::More(Pack::long()),
            // a language by its code: LIVESTEMS_VIEW=lang:es
            w if w.starts_with("lang:") => self.st.lang = Lang::of(&w[5..]),
            "sections" => self.edit = Edit::Sections,
            // the strip of the newer skins, drawn out to the end of a section
            "closer" => {
                self.edit = Edit::Sections;
                if let Some((id, t)) = self.song().and_then(|s| s.sections.get(2)).map(|x| (x.id, x.end)) {
                    (self.sel_sec, self.cut_view) = (Some(id), Some((id, t - 6.0, t + 2.0)));
                }
            }
            // the end of a section on its way to another beat, held for the picture
            "trim" => {
                self.edit = Edit::Sections;
                if let Some(s) = self.song() {
                    let x = &s.sections[2];
                    let t = Trim { sec: x.id, front: false, to: s.beats_from(x.end, -6), grab: f32::NAN };
                    (self.sel_sec, self.trim) = (Some(t.sec), Some(t));
                }
            }
            // two bars in, four out, with the song at its start
            "fades" => {
                self.edit = Edit::Sections;
                if let Some(s) = self.song_mut() {
                    let bar = s.tempos[0].bar_secs();
                    s.set_fade(false, bar * 2.0);
                    s.set_fade(true, bar * 4.0);
                    s.fade_curves = [Curve::Smooth, Curve::Quiet];
                    self.sel_sec = s.fade_room(false).map(|r| s.sections[r.0].id);
                }
            }
            // the same, seen from the end of the song
            "fadeout" => {
                self.preview("fades");
                if let Some((id, t)) = self.song().and_then(|s| s.fade_room(true).map(|r| (s.sections[r.0].id, s.section_start(r.0)))) {
                    self.sel_sec = Some(id);
                    self.seek(t);
                }
            }
            "midi" => self.edit = Edit::Midi,
            "voice" => self.edit = Edit::Voice,
            "auto" => self.edit = Edit::Auto,
            "order" => self.edit = Edit::Setlist,
            "buses" => self.mix = MixView::Buses,
            "tracks" => self.mix = MixView::Tracks,
            "pans" => (self.mix, self.pans) = (MixView::Tracks, true),
            "first" => self.hello = true,
            // no view can follow this one, as they wait for songs
            "empty" => self.open_list(self.blank_list()),
            "tour" => self.start_tour(),
            w if w.starts_with("tour:") => {
                self.start_tour();
                self.tour_to(w[5..].parse::<usize>().unwrap_or(1).max(1) - 1);
            }
            // the skins
            "desk" => (self.st.skin, self.mix) = (0, MixView::Tracks),
            "whole" => (self.st.skin, self.mix) = (1, MixView::Buses),
            "lights" => (self.st.skin, self.mix) = (2, MixView::Buses),
            "pad" => self.mix = MixView::Pad,
            // with what only shows once two fingers may move faders
            "settings" => (self.settings_win, self.st.swipe) = (true, true),
            "storage" => (self.settings_win, self.tab) = (true, Tab::Storage),
            // two songs that are still being prepared, and a press on play
            "getting" => {
                for s in self.set.songs.iter().skip(1).take(2) {
                    let w = self.wants(s).swap_remove(0);
                    self.pcms.remove(&w);
                    self.loading.insert(w);
                }
                self.act(Action::PlayPause);
            }
            // all of the cache was cleared
            "cleared" => self.clear_cache(),
            "check" => self.check_win = true,
            "bench" => self.bench.win = true,
            "benched" | "benched-look" | "benched-bad" => {
                self.bench.win = true;
                self.bench.last = Some(crate::bench::Report::sample(w));
            }
            // a solo that was forgotten, which nobody wants on stage
            "solo" => {
                if let Some(t) = self.song_mut().and_then(|s| s.tracks.first_mut()) {
                    t.solo = true;
                }
            }
            // nothing left to look at before the show, on a device that isn't there and must not be looked for
            "ready" => {
                self.st.device = Some(crate::sound::audio::NONE.into());
                self.st.auto_pan = true;
                self.audio.pose("Stage Box 18i8 USB");
            }
            // the click on the same outputs as the music, which the audience would hear
            "shared" => self.st.auto_pan = false,
            "about" => self.open_about(),
            // an interface and a pedal, plugged in just now
            "plugged" => self.plugged_in(vec![plugged::New { name: "Foot Controller".into(), outs: 0 }, plugged::New { name: "Stage Box 18i8 USB".into(), outs: 8 }]),
            // the same interface, already in use
            "pluggedin" => {
                self.audio.name = "Stage Box 18i8 USB".into();
                self.plugged_in(vec![plugged::New { name: self.audio.name.clone(), outs: 8 }]);
            }
            "metro" => self.metro_win = true,
            "metroon" => self.act(Action::Metronome),
            "metroall" => self.metro_all = true,
            "plain" => self.lost_window(),
            "stage" => {
                self.go_on_stage();
                self.toast = None;
            }
            "outputs" => (self.settings_win, self.tab) = (true, Tab::Outputs),
            "remote" => {
                (self.settings_win, self.tab) = (true, Tab::Remote);
                self.st.remote_pin = "123456".into();
                self.remote = Remote::start(self.st.remote_pin.clone(), 0).ok();
            }
            "mapping" => (self.settings_win, self.tab) = (true, Tab::Mapping),
            "look" => (self.settings_win, self.tab) = (true, Tab::Look),
            "dark" => self.st.tone = Tone::Dark,
            "light" => self.st.tone = Tone::Light,
            // as the computer is, with one that is light
            "daylight" => (self.st.tone, self.dark) = (Tone::Auto, false),
            // any theme by its English name, with the tone it is for
            w if crate::screen::theme::THEMES.iter().any(|t| t.name.1.eq_ignore_ascii_case(w)) => {
                let k = crate::screen::theme::THEMES.iter().position(|t| t.name.1.eq_ignore_ascii_case(w)).unwrap_or(0);
                self.pick_theme(k);
                self.st.tone = if crate::screen::theme::THEMES[k].light() { Tone::Light } else { Tone::Dark };
            }
            "lists" => {
                self.refresh_lists();
                self.set_win = true;
            }
            // a new setlist with two songs chosen, and more to choose from
            "newlist" => {
                self.lib = self.set.songs.iter().enumerate().map(|(k, s)| Entry { song: Song { lib: k as u64 + 1, ..s.clone() }, bytes: 0, missing: false }).collect();
                let songs = self.lib.iter().rev().take(2).map(|e| e.song.clone()).collect();
                self.new_list = Some(crate::screen::panels::NewList::of(Some(Setlist { songs, ..Default::default() })));
            }
            "import" => {
                // the practice songs, read as if they were the person's own files
                let l: Vec<PathBuf> = self.set.songs.iter().take(1).flat_map(|s| s.tracks.iter().map(|t| t.path.clone())).collect();
                self.import(l);
            }
            "folder" => self.import(vec![data_dir().join("in")]),
            "addto" => {
                if let (Some(i), Some(s)) = (&mut self.intake, self.set.songs.last()) {
                    i.to = Some(s.id);
                }
            }
            "lasttab" => {
                if let Some(i) = &mut self.intake {
                    i.at = i.drafts.len() - 1;
                }
            }
            "library" => {
                self.lib_win = true;
                self.load_library();
            }
            "theirs" => self.open_theirs(),
            "theirsall" => {
                if let Some(crate::screen::playback::Theirs { list: Some(Ok(l)), on, .. }) = &mut self.theirs {
                    *on = l.iter().filter(|f| f.why.is_none()).map(|f| f.id).collect();
                }
            }
            "theirslast" => {
                if let Some(t) = &mut self.theirs {
                    t.on = t.on.pop().into_iter().collect();
                }
            }
            "theirsgo" => self.take_theirs(),
            "newtype" => self.form = Some((MyType { id: 0, name: String::new(), art: 17, color: crate::library::kit::SWATCHES[1], bus: B_OTHER }, 0)),
            "song" => self.song_win = self.song().map(|s| s.id),
            "clickpad" => self.bare = Some(Song::click_pad()),
            "clickadd" => {
                self.bare = Some(Song::click_pad());
                self.add_bare();
                self.song_win = self.set.songs.last().map(|s| s.id);
            }
            "six" => (self.cur, self.pending) = (self.set.songs.iter().position(|s| s.tempos[0].den == 8).unwrap_or(0), None),
            "clicks" => self.show_clicks = true,
            "clickfaders" => self.click_open = true,
            "clickoff" => {
                self.click_open = true;
                if let Some(s) = self.song_mut() {
                    (s.click_off[1], s.click_off_8[1]) = (true, true);
                }
            }
            // a second and a third guitar, so that a bus has something to open
            "bustracks" => {
                if let Some(s) = self.song_mut() {
                    if let Some(i) = s.tracks.iter().position(|t| t.bus == 8) {
                        for name in ["EG 3 Ambient", "EG 2"] {
                            s.tracks.insert(i + 1, Track { id: new_id(), name: name.into(), vol: 0.6, ..s.tracks[i].clone() });
                        }
                    }
                    s.tracks.iter_mut().filter(|t| t.bus == B_LOOPS).for_each(|t| t.bus = B_DRUMS);
                }
                (self.mix, self.open_buses[8], self.bus_shown) = (MixView::Buses, true, Some(8));
            }
            // a click and a guide among the song's stems, the click switched off
            "brought" => {
                if let Some(s) = self.song_mut() {
                    for (name, bus, mute) in [("Click Track", B_CLICK, true), ("Cues", B_GUIDE, false)] {
                        s.tracks.insert(0, Track { id: new_id(), name: name.into(), bus, mute, ..s.tracks[0].clone() });
                    }
                    (s.click, s.voice_guide) = (false, false);
                }
            }
            "clickgain" => self.st.click_gain = 12.0,
            "lowwave" => self.st.wave_size = 0,
            "tallwave" => self.st.wave_size = 2,
            "noaccent" => {
                if let Some(s) = self.song_mut() {
                    (s.click_vols[0], s.click_vols_8[0]) = (0.0, 0.0);
                }
            }
            // a song as it was before songs came in with a click
            "bare" => {
                if let Some(s) = self.song_mut() {
                    (s.click, s.voice_guide) = (false, false);
                }
            }
            // a click and pad that goes on until it is stopped, as the song that is up
            "clicksong" => {
                let mut s = Song::click_pad();
                s.name_bare();
                self.set.songs.push(s);
                self.go_song(self.set.songs.len() - 1);
            }
            // a song without a Count Off of its own
            "nocount" => {
                if let Some(x) = self.song_mut().and_then(|s| s.sections.first_mut()) {
                    x.kind = Kind::Intro;
                }
            }
            "take" => self.take_in(),
            "last" => self.go_song(self.set.songs.len().saturating_sub(1)),
            "pick" => {
                let s = &self.set.songs[0];
                self.sel_sec = Some(s.sections[2].id);
                self.sel_auto = Some(s.autos[0].id);
                self.sel_midi = Some(s.midi[0].id);
                self.sel_voice = s.voice.first().map(|c| c.id);
                let t = s.section_start(3) - 3.0;
                self.seek(t);
            }
            // runs on the real sound device, but far too low to hear. Click, guide and pad go past the master
            "play" => {
                self.st.master = 0.01;
                for b in [B_CLICK, B_GUIDE, B_PAD] {
                    if let Some(m) = self.bus_mix_mut(b) {
                        m.vol = 0.01;
                    }
                }
                self.sync();
                // the buses glide there within a block, and the first click must not be in it
                std::thread::sleep(std::time::Duration::from_millis(100));
                self.audio.send(Cmd::Play);
                self.audio.send(Cmd::Loop(1));
                self.audio.send(Cmd::Enqueue(Some(4)));
                self.pending = Some(2);
            }
            // for the pictures on the website and in the README: a chorus with the faders where a band has them, or with show:6 the
            // section of that number, counted from 0. Only without a device, as it would be heard
            w if (w == "show" || w.starts_with("show:")) && self.audio.silent() => {
                self.preview("ready");
                self.sync();
                let i = w.strip_prefix("show:").and_then(|n| n.parse().ok()).unwrap_or(3);
                if let Some(t) = self.song().map(|s| s.section_start(i) + s.tempos[0].bar_secs()) {
                    self.seek(t);
                }
                self.audio.send(Cmd::Play);
            }
            // another song looked at while this one plays: just picked, or with a place chosen in it
            "peek" | "peekat" => {
                self.preview("play");
                self.pending = Some(1);
                self.peek = self.set.songs.get(1).map(|s| {
                    let t = s.sections.iter().position(|x| x.kind == Kind::Chorus).map_or(0.0, |i| s.section_start(i));
                    // open already: the picture may be taken before it has come up
                    let k = Peek { since: Some(-1.0), ..Peek::new(s) };
                    if w == "peek" { k } else { Peek { view: t, to: t, chosen: true, ..k } }
                });
            }
            // and told to come: at the end of the section, or of the bar
            "going" | "goingnow" => {
                self.preview("peekat");
                let since = Instant::now();
                while !self.playing() && since.elapsed().as_secs() < 2 {
                    std::thread::sleep(Duration::from_millis(5));
                }
                // from a section that is long enough to be looked at
                if let Some(t) = self.song().filter(|s| s.sections.len() > 3).map(|s| s.section_start(3)) {
                    self.seek(t);
                }
                self.go_over(Some(w == "goingnow"));
            }
            // as if the sound device had been unplugged in the middle of a song
            "adrift" => {
                self.home = Some("Stage Box".into());
                self.seek(self.song().map_or(0.0, |s| s.section_start(3)));
            }
            _ => {}
        }
    }
    pub fn make_demo(&mut self) {
        let id = self.set.id;
        self.busy.push("demo");
        self.work("demo", 0, move || Done::Demo(id, crate::sound::synth::demo_setlist(&data_dir().join("practice songs"))));
    }

    // ---------- reading the player ----------
    pub fn playing(&self) -> bool {
        self.audio.sh.playing.load(Relaxed)
    }
    pub fn song(&self) -> Option<&Song> {
        self.set.songs.get(self.cur)
    }
    pub fn song_mut(&mut self) -> Option<&mut Song> {
        self.set.songs.get_mut(self.cur)
    }
    /// Seconds in the recording per frame the player counts.
    fn unit(&self) -> f64 {
        self.song().map(|s| s.ratio()).unwrap_or(1.0) * self.audio.rate as f64
    }
    fn frame(&self, t: f64) -> i64 {
        self.song().map_or(0, |s| s.frame(t, self.unit()))
    }
    /// Playhead on the arranged timeline, in the recording's own seconds.
    pub fn now(&self) -> f64 {
        let ours = self.song().is_some_and(|s| s.id == self.audio.sh.song.load(Relaxed));
        if ours {
            self.audio.sh.t.load(Relaxed) as f64 / self.unit()
        } else {
            0.0
        }
    }
    pub fn elem(&self) -> usize {
        let n = self.song().map(|s| s.sections.len()).unwrap_or(0);
        (self.audio.sh.elem.load(Relaxed) as usize).min(n.saturating_sub(1))
    }
    pub fn level(&mut self, key: u32, v: f32) -> f32 {
        let e = self.levels.entry(key).or_insert(0.0);
        *e = if v > *e { v } else { (*e * 0.86).max(v) };
        *e
    }
    pub fn load_state(&self, s: &Song) -> (usize, usize, Option<Msg>) {
        let w = self.wants(s);
        let bad = w.iter().find_map(|w| self.failed.get(w).cloned());
        (w.iter().filter(|w| self.pcms.contains_key(w) || self.failed.contains_key(w)).count(), w.len(), bad)
    }
    pub fn wants(&self, s: &Song) -> Vec<Want> {
        Want::of(s, self.audio.rate)
    }
    /// The live value of a control, automation included.
    pub fn live(&self, target: Target, base: f32) -> (f32, bool) {
        let Some(s) = self.song() else { return (base, false) };
        if !s.autos.iter().any(|c| c.items.iter().any(|i| i.0 == target)) || self.taken.contains(&target) {
            return (base, false);
        }
        // the same rule as the player, on the same points
        let k = self.unit();
        let mut p: Vec<(i64, f32, i64)> = vec![];
        for c in &s.autos {
            let Some(i) = s.sections.iter().position(|x| x.id == c.section) else { continue };
            for (tg, v) in &c.items {
                if *tg == target {
                    let fader = matches!(target, Target::Track(_) | Target::Bus(_) | Target::Master);
                    let b = s.tempo_at(s.sections[i].start + c.offset).beat_secs() * c.beats as f64;
                    p.push((((s.section_start(i) + c.offset) * k) as i64, *v, if fader { (b * k) as i64 } else { 0 }));
                }
            }
        }
        p.sort_by_key(|x| x.0);
        match auto_at(&p, (self.now() * k) as i64, base) {
            Some(v) => (v, true),
            None => (base, false),
        }
    }

    // ---------- transport ----------
    pub fn act(&mut self, a: Action) {
        use Action::*;
        if !self.meant(a) {
            return;
        }
        match a {
            PlayPause => {
                if self.playing() {
                    self.audio.send(Cmd::Stop);
                } else if self.song().is_some() && !self.hold() {
                    if let Some(m) = self.elsewhere() {
                        self.confirm = Some((m, Confirm::PlayHere));
                    } else {
                        // the player may not have what has just become ready
                        self.sync();
                        self.audio.send(Cmd::Play);
                    }
                }
            }
            Rtz => self.audio.send(Cmd::Rtz),
            Fade => self.fade(),
            Pad => {
                let on = self.audio.sh.pad_on.load(Relaxed);
                let p = if on { None } else { self.song_pad() };
                if on || p.is_some() {
                    self.audio.send(Cmd::Pad(p));
                }
            }
            PrevSong | NextSong => {
                let n = self.set.songs.len();
                if n == 0 {
                    return;
                }
                let at = self.pending.unwrap_or(self.cur);
                let to = if a == NextSong { (at + 1).min(n - 1) } else { at.saturating_sub(1) };
                self.pick_song(to);
            }
            Select => self.go_over(None),
            // the song in sight is the one they are for, and the one that plays goes on as it is
            PrevSection | NextSection if self.peeked().is_some() => self.peek_section(a == NextSection),
            // with one section these would only repeat it, or let its repeat go
            PrevSection | NextSection if self.playing() && self.song().is_some_and(|s| s.is_bare()) => {}
            PrevSection | NextSection => {
                let Some(n) = self.song().map(|s| s.sections.len()).filter(|n| *n > 0) else { return };
                let e = self.audio.sh.enq.load(Relaxed);
                let at = if e >= 0 && self.playing() { e as usize } else { self.elem() };
                let to = if a == NextSection { (at + 1).min(n - 1) } else { at.saturating_sub(1) };
                self.pick_section(to);
            }
            Loop | Infinite if self.song().is_some_and(|s| s.endless()) => {}
            Loop | Infinite => {
                let m = if a == Loop { 1 } else { 2 };
                let now = self.audio.sh.looping.load(Relaxed);
                self.repeat(if now == m { 0 } else { m });
            }
            // for the metronome while that is open. Otherwise it changes the tempo of a click-only song, and starts it
            TapTempo if self.metro_win => self.metro_tap(),
            TapTempo if self.stage => {}
            Metronome => self.metronome(),
            TapTempo => self.tap(),
            MuteMidi => self.st.midi_mute = !self.st.midi_mute,
            MixerMode => {
                self.mix = match self.mix {
                    MixView::Tracks => MixView::Buses,
                    // the newer skins always show the pad
                    MixView::Buses if self.st.skin == 0 => MixView::Pad,
                    MixView::Buses => MixView::Tracks,
                    MixView::Pad => MixView::Tracks,
                }
            }
            MuteClick => self.toggle_bus(B_CLICK),
            MuteGuide => self.toggle_bus(B_GUIDE),
            Song(n) => {
                if (n as usize) < self.set.songs.len() {
                    self.pick_song(n as usize);
                }
            }
            BusMute(b) => self.toggle_bus(b as usize),
            PadKey(k) => self.pad_key(k),
            BusFader(_) | Master => {}
        }
    }
    fn toggle_bus(&mut self, b: usize) {
        if let Some(m) = self.bus_mix_mut(b) {
            m.mute = !m.mute;
        }
    }
    pub fn bus_mix_mut(&mut self, b: usize) -> Option<&mut BusMix> {
        if self.st.song_buses {
            self.song_mut().and_then(|s| s.buses.get_mut(b))
        } else {
            self.st.buses.get_mut(b)
        }
    }
    pub fn bus_mix(&self, b: usize) -> BusMix {
        let l = if self.st.song_buses { self.song().map(|s| &s.buses) } else { Some(&self.st.buses) };
        l.and_then(|l| l.get(b)).copied().unwrap_or_default()
    }
    pub fn master(&self) -> f32 {
        if self.st.song_master {
            self.song().map(|s| s.master).unwrap_or(1.0)
        } else {
            self.st.master
        }
    }
    /// A fader was moved by hand (or by a pedal, or from the phone).
    pub fn set_value(&mut self, target: Target, v: f32) {
        let v = v.clamp(0.0, 1.0);
        // while a cue is open for editing, what you touch is stored in it
        if self.edit == Edit::Auto {
            if let Some(id) = self.sel_auto {
                if let Some(c) = self.song_mut().and_then(|s| s.autos.iter_mut().find(|c| c.id == id)) {
                    match c.items.iter_mut().find(|i| i.0 == target) {
                        Some(i) => i.1 = v,
                        None => c.items.push((target, v)),
                    }
                    return;
                }
            }
        }
        let auto = self.song().is_some_and(|s| s.autos.iter().any(|c| c.items.iter().any(|i| i.0 == target)));
        if auto && !self.taken.contains(&target) {
            self.taken.push(target);
        }
        match target {
            Target::Track(id) => {
                if let Some(t) = self.song_mut().and_then(|s| s.tracks.iter_mut().find(|t| t.id == id)) {
                    t.vol = v;
                }
            }
            Target::TrackMute(id) => {
                if let Some(t) = self.song_mut().and_then(|s| s.tracks.iter_mut().find(|t| t.id == id)) {
                    t.mute = v > 0.5;
                }
            }
            Target::Bus(b) => {
                if let Some(m) = self.bus_mix_mut(b) {
                    m.vol = v;
                }
            }
            Target::BusMute(b) => {
                if let Some(m) = self.bus_mix_mut(b) {
                    m.mute = v > 0.5;
                }
            }
            Target::Master => {
                if self.st.song_master {
                    if let Some(s) = self.song_mut() {
                        s.master = v;
                    }
                } else {
                    self.st.master = v;
                }
            }
            Target::PadOn => {
                let p = if v > 0.5 { self.song_pad() } else { None };
                self.audio.send(Cmd::Pad(p));
            }
            Target::MidiMute => self.st.midi_mute = v > 0.5,
        }
    }
    pub fn pick_song(&mut self, i: usize) {
        if self.playing() {
            // picked once more, a place that was chosen in it stays
            let was = self.peeked();
            let going = self.going_to();
            self.pending = if i == self.cur { None } else { Some(i) };
            self.peek = self.pending.and_then(|i| self.set.songs.get(i)).map(|s| match was.filter(|k| k.id == s.id) {
                Some(k) => Peek { looked: None, ..k },
                // in the place of another it is there at once, and only the first one comes up
                None => Peek { since: was.and_then(|k| k.since), ..Peek::new(s) },
            });
            if let (Some(k), Some(t)) = (self.peek.as_mut().filter(|k| !k.chosen), going.filter(|g| Some(g.0) == self.pending).and_then(|g| g.1.at)) {
                (k.view, k.to, k.chosen) = (t, t, true);
            }
        } else {
            self.go_song(i);
        }
    }
    /// The picked song as it is looked at, for as long as it is.
    pub fn peeked(&self) -> Option<Peek> {
        let s = self.set.songs.get(self.pending?)?;
        self.peek.filter(|k| k.id == s.id)
    }
    /// The picked song and where it is to begin, once the person has said where.
    fn chosen(&self) -> Option<(u64, f64)> {
        let up = self.set.songs.get(self.pending?)?.id;
        self.peeked().filter(|k| k.chosen).map(|k| (k.id, k.to)).or(self.going.filter(|g| g.id == up).and_then(|g| Some((g.id, g.at?))))
    }
    /// The picked song when it was told to come, and how.
    pub fn going_to(&self) -> Option<(usize, Going)> {
        let g = self.going?;
        self.pending.filter(|p| self.playing() && self.set.songs.get(*p).is_some_and(|s| s.id == g.id)).map(|p| (p, g))
    }
    /// The picked song is to come, once this section has ended. Asked for again, it doesn't wait longer than for the end of the bar;
    /// with `rush` it is said which of the two. While nothing plays it is there at once.
    pub fn go_over(&mut self, rush: Option<bool>) {
        let Some(p) = self.pending else { return };
        let at = self.chosen();
        if !self.playing() {
            self.go_song(p);
            if self.cur == p {
                self.start_at = at;
            }
            return;
        }
        // that would start it. It goes on waiting to be told
        if self.hold() {
            return;
        }
        let (id, at) = (self.set.songs[p].id, at.map(|a| a.1));
        match self.going_to().map(|g| g.1) {
            // two quick presses are one, and while a place is looked at in it, a press is for that place
            Some(g) if g.at == at && self.peeked().is_none() => {
                let again = rush.unwrap_or(g.since.elapsed() > TWICE);
                self.going = Some(Going { rush: g.rush || again, ..g });
            }
            Some(g) => self.going = Some(Going { at, rush: g.rush || rush == Some(true), since: Instant::now(), ..g }),
            None => self.going = Some(Going { id, at, rush: rush.unwrap_or(false), sent: None, since: Instant::now() }),
        }
        self.peek = None;
        self.warm_at(p, at.or(self.set.songs[p].start_point).unwrap_or(0.0));
    }
    /// It isn't to come any more, but it stays picked, with the place that was chosen in it.
    pub(super) fn not_yet(&mut self) {
        let Some(g) = self.going.take() else { return };
        let Some(s) = self.pending.and_then(|p| self.set.songs.get(p)).filter(|s| s.id == g.id && self.peek.is_none()) else { return };
        let mut k = Peek::new(s);
        if let Some(t) = g.at {
            (k.view, k.to, k.chosen) = (t, t, true);
        }
        self.peek = Some(k);
    }
    /// The section is to come round again, or not any more. What was said last counts: another song waits to be told again.
    pub(super) fn repeat(&mut self, how: u8) {
        if how > 0 {
            self.not_yet();
        }
        self.audio.send(Cmd::Loop(how));
    }
    /// The music fades away and stops, or comes back.
    pub(super) fn fade(&mut self) {
        if !self.audio.sh.fading.load(Relaxed) {
            self.not_yet();
        }
        self.audio.send(Cmd::Fade);
    }
    /// Makes a song current, at once. While one plays `go_over` is the way: this would cut it off in the middle of a bar.
    pub fn go_song(&mut self, i: usize) {
        if i >= self.set.songs.len() || i == self.cur {
            self.pending = None;
            return;
        }
        // that would start it. The song that was picked goes on waiting
        if self.playing() && self.hold() {
            return;
        }
        self.pending = None;
        self.cur = i;
        self.slot = None;
        self.taken.clear();
        self.sel_auto = None;
        self.sel_midi = None;
        self.sel_voice = None;
        self.sel_sec = None;
        (self.scroll, self.landing, self.pushed) = (None, None, None);
    }
    /// Where the playhead's line stands in the song: under a hand that drags the song, that is ahead of the player.
    pub fn at(&self) -> f64 {
        match (self.scroll.filter(|_| !self.playing()), self.landing) {
            (Some(t), Some(l)) if l.from == t => l.to,
            (Some(t), _) => t,
            _ => self.now(),
        }
    }
    /// Brings another place of the song under the playhead's line, and the player follows.
    pub fn bring(&mut self, t: f64) {
        (self.scroll, self.pushed) = (Some(t), None);
    }
    /// Asks for a section. While playing it waits for the current one to end, and asking again
    /// takes it back; asking for the one that is playing repeats it, or lets a repeat go.
    pub fn pick_section(&mut self, i: usize) {
        let rush = self.audio.sh.hurry.load(Relaxed);
        self.ask_section(i, rush && self.audio.sh.enq.load(Relaxed) == i as i32);
    }
    /// The same from the phone, where it is said when: as soon as the bar is over (`rush`), or once the section has ended.
    /// Asking the other way for a section that is waiting already only changes when it comes.
    pub fn ask_section(&mut self, i: usize, rush: bool) {
        let Some(s) = self.song() else { return };
        let Some(sec) = s.sections.get(i) else { return };
        let (t, forever) = (s.section_start(i), sec.infinite);
        if !self.playing() {
            return self.seek(t);
        }
        if s.end_point.is_some_and(|e| t >= e) || s.endless() {
            return; // it would never be heard, or it is what plays until it is stopped
        }
        let sh = &self.audio.sh;
        let (looping, asked, soon) = (sh.looping.load(Relaxed), sh.enq.load(Relaxed) == i as i32, sh.hurry.load(Relaxed));
        // what was said last counts
        self.not_yet();
        if i != self.elem() && !(asked && rush == soon) {
            // it may come within the second: the disk is asked for it right now
            self.warm_section(i);
        }
        self.audio.send(if asked && rush == soon {
            Cmd::Enqueue(None)
        } else if i != self.elem() {
            if rush { Cmd::Hurry(i) } else { Cmd::Enqueue(Some(i)) }
        } else if looping > 0 {
            Cmd::Loop(0)
        } else {
            Cmd::Loop(if forever { 2 } else { 1 })
        });
    }
    pub fn seek(&mut self, t: f64) {
        (self.scroll, self.landing, self.pushed) = (None, None, None);
        self.audio.send(Cmd::Seek(self.frame(t)));
    }
    pub fn tap(&mut self) {
        let Some(avg) = tapped(&mut self.taps) else {
            self.tap_bpm = None;
            return;
        };
        let Some((num, den)) = self.song().and_then(|s| s.tempos.first()).map(|t| (t.num, t.den)) else { return };
        // in eighth-note time every tap is an eighth
        let quarter = if den == 8 { avg * 2.0 } else { avg };
        let bpm = tap_bpm(quarter);
        self.tap_bpm = Some(bpm);
        // a click-only song follows at once, and a full bar of taps starts it
        if self.song().is_some_and(|s| s.tracks.is_empty() && s.click) && !self.playing() {
            if let Some(s) = self.song_mut() {
                s.bpm = bpm;
            }
            if self.taps.len() == num.max(2) as usize && (self.stray || self.away().is_none()) && !self.hold() {
                self.sync();
                let wait = Duration::from_secs_f64(avg * 0.8);
                let tx = self.audio.tx.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(wait);
                    let _ = tx.try_send(Cmd::Play);
                });
            }
        }
    }

    // ---------- pads ----------
    fn pad_id(&self, s: &Song) -> (usize, u8, u32) {
        let k = s.pad_key.unwrap_or(if s.minor { (s.key + 3) % 12 } else { s.key });
        (s.pad_sound.unwrap_or(self.st.pad_sound) % PAD_SOUNDS.len(), k % 12, self.audio.rate)
    }
    fn ask_pad(&mut self, id: (usize, u8, u32)) {
        if self.pads.contains_key(&id) || !self.pads_asked.insert(id) {
            return;
        }
        let tx = self.tx.clone();
        self.pool.spawn(move || {
            // a panic that gets out of this pool ends the whole app
            let p = std::panic::catch_unwind(|| crate::sound::synth::pad(id.0, id.1, id.2)).ok();
            let _ = tx.send(Done::Pad(id.0, id.1, id.2, p));
        });
    }
    pub fn song_pad(&self) -> Option<Arc<PadLoop>> {
        self.song().and_then(|s| self.pads.get(&self.pad_id(s)).cloned())
    }
    pub fn pad_key(&mut self, k: u8) {
        let sound = self.song().and_then(|s| s.pad_sound).unwrap_or(self.st.pad_sound);
        if self.st.pad_linked {
            if let Some(s) = self.song_mut() {
                s.pad_key = Some(k);
            }
        }
        match self.pads.get(&(sound, k, self.audio.rate)) {
            Some(p) => self.audio.send(Cmd::Pad(Some(p.clone()))),
            None => {
                self.ask_pad((sound, k, self.audio.rate));
                let m = self.t("กำลังเตรียมเสียงแพด กดอีกครั้ง", "Preparing the pad, press again");
                self.say(m);
            }
        }
    }

    /// Many times a second, whether anything is drawn or not (`keeper.rs`): take in everything that happened, then bring
    /// the player up to date.
    pub fn tick(&mut self) {
        while let Ok(d) = self.rx.try_recv() {
            self.done(d);
        }
        while let Ok(e) = self.audio.ev.try_recv() {
            match e {
                Event::SongChanged(id) => {
                    if let Some(i) = self.set.songs.iter().position(|s| s.id == id) {
                        if i != self.cur {
                            self.cur = i;
                            // taken back at the very moment it began, the player has it all the same
                            self.slot = [self.next.take(), self.gone.take()].into_iter().flatten().find(|s| s.song.id == id);
                            self.sent_mix = None;
                            self.taken.clear();
                            self.pending = None;
                            self.going = None;
                            self.sel_auto = None;
                            self.sel_midi = None;
                            self.sel_voice = None;
                            self.warm(true);
                        }
                    }
                }
                Event::Ended(id) => {
                    let Some(i) = self.set.songs.iter().position(|s| s.id == id) else { continue };
                    self.taken.clear();
                    if i != self.cur {
                        continue;
                    }
                    if let Some(p) = self.pending {
                        // it waits at the place that was chosen in it
                        self.start_at = self.chosen();
                        self.pending = None;
                        self.cur = p;
                        self.slot = None;
                        continue;
                    }
                    let to = match self.set.songs[i].transition {
                        Transition::CueFirstSong => 0,
                        Transition::StayInSong => i,
                        _ => (i + 1).min(self.set.songs.len() - 1),
                    };
                    if to != i {
                        if self.set.songs[i].transition.runs_on() && !self.prepared(&self.set.songs[to]) {
                            let m = self.t("เพลงถัดไปยังเตรียมเสียงไม่เสร็จ จึงยังไม่เล่นต่อ", "The next song is still getting ready, so it hasn't started");
                            self.say(m);
                        }
                        self.cur = to;
                        self.slot = None;
                    }
                }
            }
        }
        while let Ok((trig, v)) = self.midi.input.try_recv() {
            self.midi_in(trig, v);
        }
        self.read_meters();
        self.plug_check();
        self.device_check();
        self.ask_files();
        self.ask_voices();
        let ids: Vec<_> = self.set.songs.iter().map(|s| self.pad_id(s)).collect();
        ids.into_iter().take(PADS_AHEAD).for_each(|i| self.ask_pad(i));
        // the music has stopped, or another song was picked
        if self.going_to().is_none() {
            self.not_yet();
        }
        self.sync();
        if self.touched.elapsed() > Duration::from_secs(4) && self.playing() {
            self.warm(false);
        }
        self.remote_step();
        self.ask_power();
        self.look_over();
        self.sweep_once();
        self.stay_awake();
        self.history();
        self.autosave(false);
    }
    pub fn confirmed(&mut self, c: Confirm) {
        self.confirm_now(c);
        self.settle();
    }
    fn confirm_now(&mut self, c: Confirm) {
        match c {
            Confirm::DeleteList(p) => {
                let _ = std::fs::remove_file(&p);
                if p == Self::list_path(self.set.id) {
                    // it is meant to go, so its last changes aren't written back
                    self.saved = self.set.clone();
                    self.open_list(self.blank_list());
                }
                self.refresh_lists();
            }
            Confirm::RemoveSong(id) => {
                if let Some(i) = self.set.songs.iter().position(|s| s.id == id) {
                    self.set.songs.remove(i);
                    if i < self.cur {
                        self.cur -= 1;
                    }
                    if self.song_win == Some(id) {
                        self.song_win = None;
                    }
                    self.pending = None;
                }
            }
            Confirm::ClearCache => self.clear_cache(),
            Confirm::ResetApp => self.reset_app(),
            Confirm::ResetMap(id) => {
                if let Some(s) = self.set.songs.iter_mut().find(|s| s.id == id) {
                    s.reset_map();
                }
            }
            Confirm::Quit => self.quit_ok = true,
            Confirm::OpenList(s) => {
                self.switch_list(*s);
                self.refresh_lists();
            }
            Confirm::Forget(id) => self.forget(id),
            Confirm::DropIntake => self.close_intake(),
            Confirm::PlayHere => {
                self.stray = true;
                self.act(Action::PlayPause);
            }
            Confirm::MetroHere => {
                self.stray = true;
                self.act(Action::Metronome);
            }
        }
    }

    // ---------- MIDI in, sleep ----------
    fn midi_in(&mut self, t: MidiTrig, v: u8) {
        if let Learn::Midi(a) = self.learn {
            self.st.midi_map.retain(|m| m.0 != t && m.1 != a);
            self.st.midi_map.push((t, a));
            self.learn = Learn::Off;
            return;
        }
        let Some(a) = self.st.midi_map.iter().find(|m| m.0 == t).map(|m| m.1) else { return };
        if a.is_fader() {
            let target = match a {
                Action::BusFader(b) => Target::Bus(b as usize),
                _ => Target::Master,
            };
            self.set_value(target, v as f32 / 127.0);
        } else {
            // pedals send a value on the way down and another on the way up
            let was = self.fader_grab.insert(a, v).unwrap_or(0);
            if v > 0 && (t.0 != 0xB || was < 64) && (t.0 != 0xB || v >= 64) {
                self.act(a);
            }
        }
    }
    pub fn used_buses(&self) -> Vec<usize> {
        let mut u = [false; NBUS];
        if let Some(s) = self.song() {
            s.tracks.iter().for_each(|t| u[t.bus.min(NBUS - 1)] = true);
            u[B_CLICK] |= s.click;
            u[B_GUIDE] |= s.voice_guide || !s.voice.is_empty() || self.st.preroll;
        }
        u[B_PAD] = true;
        (0..NBUS).filter(|i| u[*i]).collect()
    }
    /// Keeps the computer awake while something plays.
    fn stay_awake(&mut self) {
        if self.quiet {
            return;
        }
        if !self.live_now() {
            self.awake = None;
        } else if self.awake.is_none() {
            self.awake = crate::system::awake::Awake::hold();
        }
    }
    /// The peaks of a song for its picture, and how many frames each of them stands for.
    pub fn wave(&mut self, i: usize) -> (Arc<Vec<u8>>, usize) {
        const PEAK: usize = crate::sound::pcm::PEAK;
        let Some(s) = self.set.songs.get(i) else { return (Default::default(), PEAK) };
        if s.tracks.is_empty() {
            return (self.drawn(i), drawn::FINE);
        }
        let w = self.wants(s);
        let have: Vec<_> = w.iter().filter_map(|w| self.pcms.get(w)).cloned().collect();
        let sig = have.iter().map(|p| Arc::as_ptr(p) as usize).fold(have.len(), |a, b| a.rotate_left(7) ^ b);
        if let Some((n, v)) = self.waves.get(&s.id) {
            if *n == sig || self.cleared.is_some() {
                return (v.clone(), PEAK);
            }
        }
        let mut out = vec![0u16; have.iter().map(|p| p.peaks.len()).max().unwrap_or(0)];
        for (t, w) in s.tracks.iter().zip(&w) {
            let Some(p) = self.pcms.get(w) else { continue };
            if t.bus == B_CLICK || t.bus == B_GUIDE {
                continue;
            }
            out.iter_mut().zip(&p.peaks).for_each(|(o, v)| *o += *v as u16);
        }
        let top = out.iter().copied().max().unwrap_or(1).max(1) as u32;
        let v = Arc::new(out.into_iter().map(|v| (v as u32 * 255 / top) as u8).collect::<Vec<_>>());
        self.waves.insert(s.id, (sig, v.clone()));
        (v, PEAK)
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.autosave(true);
    }
}

/// Average tap length to a tempo between 50 and 200.
/// One more tap: the average gap in seconds, from the second tap on. Three quiet seconds start again.
pub fn tapped(taps: &mut Vec<Instant>) -> Option<f64> {
    let now = Instant::now();
    if taps.last().is_some_and(|t| now - *t > Duration::from_secs(3)) {
        taps.clear();
    }
    taps.push(now);
    (taps.len() > 1).then(|| (now - taps[0]).as_secs_f64() / (taps.len() - 1) as f64)
}
pub fn tap_bpm(secs: f64) -> f64 {
    ((60.0 / secs) as i64).clamp(50, 200) as f64
}
pub fn clock(t: f64) -> String {
    let t = t.max(0.0);
    format!("{}:{:02}", t as u64 / 60, t as u64 % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tapping() {
        assert_eq!(tap_bpm(0.5), 120.0);
        assert_eq!(tap_bpm(0.1), 200.0);
        assert_eq!(tap_bpm(3.0), 50.0);
    }
}
