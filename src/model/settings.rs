//! Settings, and the actions that keys and MIDI can be tied to.
use super::*;
use serde::{Deserialize, Serialize};

/// The guide's voice that comes with the app; the others are the computer's own.
pub const RECORDED: &str = "en_recorded";
/// English in the computer's voice, which also stands in for the recordings in a copy of the app without them.
pub const ENGLISH: &str = "en_US";
pub const GUIDE_LANGS: [(&str, &str); 8] = [
    (RECORDED, "English – female"),
    ("th_TH", "ไทย (computer)"),
    (ENGLISH, "English (computer)"),
    ("es_ES", "Español"),
    ("fr_FR", "Français"),
    ("pt_BR", "Português"),
    ("id_ID", "Bahasa Indonesia"),
    ("ko_KR", "한국어"),
];
/// Saved by place in this list: add new ones at the end.
pub const CLICK_SOUNDS: [&str; 12] = [
    "Blip", "Classic", "Cowbell", "Digital", "Gentle", "Noise", "Percussive", "Saw", "Sine", "Square", "Woodblock", "Metronome",
];
/// The recorded one.
pub const CLASSIC: usize = 1;
/// Most extra loudness for the click, in dB.
pub const CLICK_GAIN: f32 = 24.0;
/// Two plain beeps: high for the accent, low for every other click. A new computer begins with them, for the songs and for the
/// metronome: the app makes them itself, so they are the same in every copy of it.
pub const METRONOME: usize = 11;
pub const PAD_SOUNDS: [&str; 4] = ["Warm", "Shimmer", "Deep", "Organ"];

/// (name, exact frames per second, frames counted per second, drop-frame)
pub const SMPTE_RATES: [(&str, f64, u32, bool); 12] = [
    ("23.98", 24000.0 / 1001.0, 24, false),
    ("24", 24.0, 24, false),
    ("25", 25.0, 25, false),
    ("29.97", 30000.0 / 1001.0, 30, false),
    ("29.97 drop-frame", 30000.0 / 1001.0, 30, true),
    ("30", 30.0, 30, false),
    ("30 drop-frame", 30.0, 30, true),
    ("50", 50.0, 50, false),
    ("59.94", 60000.0 / 1001.0, 60, false),
    ("59.94 drop-frame", 60000.0 / 1001.0, 60, true),
    ("60", 60.0, 60, false),
    ("60 drop-frame", 60.0, 60, true),
];

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Route {
    /// first output, counted from 0
    pub ch: u16,
    pub stereo: bool,
}

/// Dark or light, for the whole app.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Tone {
    /// as the computer is, now and after it changes
    Auto,
    Dark,
    Light,
}
/// What a new computer begins with changes now and then; a person who has used the app already keeps the screen they know. Settings
/// saved before one of these came get it from here.
mod before {
    use super::*;
    pub fn lang() -> Lang {
        Lang::Th
    }
    pub fn tone() -> Tone {
        Tone::Dark
    }
    pub fn greeted() -> bool {
        true
    }
    pub fn swipe() -> bool {
        false
    }
    pub fn click_sound() -> usize {
        CLASSIC
    }
}

/// The metronome as it was last set. Its numbers mean the same as a song's: the tempo counts quarters in every meter.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Metro {
    pub bpm: f64,
    pub num: u8,
    pub den: u8,
    /// clicks to a beat
    pub split: u8,
    /// how heavy each beat of the bar is: 0 silent, 1 soft, 2 normal, 3 accent
    pub beats: [u8; 12],
    pub vol: f32,
}
impl Default for Metro {
    fn default() -> Self {
        Metro { bpm: 120.0, num: 4, den: 4, split: 1, beats: Metro::usual(4, 4), vol: 1.0 }
    }
}
pub const METERS: [(u8, u8); 7] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 8), (7, 8), (12, 8)];
/// The tempo the metronome can go.
pub const METRO_BPM: (f64, f64) = (20.0, 300.0);
impl Metro {
    /// The one stands out, and in 6/8 and 12/8 so does every new group of three.
    fn usual(num: u8, den: u8) -> [u8; 12] {
        let t = Tempo { time: 0.0, bpm: 120.0, num, den };
        std::array::from_fn(|b| match b {
            0 => 3,
            _ if den != 8 || t.threes() && b % 3 == 0 => 2,
            _ => 1,
        })
    }
    pub fn meter(&mut self, num: u8, den: u8) {
        (self.num, self.den, self.beats) = (num, den, Metro::usual(num, den));
        self.tidy();
    }
    /// Whatever a file or a hand says, it stays something the player can play.
    pub fn tidy(&mut self) {
        self.bpm = if self.bpm.is_finite() { self.bpm.clamp(METRO_BPM.0, METRO_BPM.1) } else { 120.0 };
        if !METERS.contains(&(self.num, self.den)) {
            (self.num, self.den, self.beats) = (4, 4, Metro::usual(4, 4));
        }
        self.beats = self.beats.map(|b| b.min(3));
        self.split = self.split.clamp(1, if self.den == 8 { 2 } else { 4 });
        self.vol = if self.vol.is_finite() { self.vol.clamp(0.0, 1.0) } else { 1.0 };
    }
}

/// Something a key, pedal or pad can trigger.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Action {
    PlayPause,
    Rtz,
    Fade,
    Pad,
    PrevSong,
    NextSong,
    Select,
    PrevSection,
    NextSection,
    Loop,
    Infinite,
    TapTempo,
    MuteMidi,
    MixerMode,
    MuteClick,
    MuteGuide,
    Song(u8),
    BusFader(u8),
    BusMute(u8),
    Master,
    PadKey(u8),
    Metronome,
}
impl Action {
    pub fn all() -> Vec<Action> {
        use Action::*;
        let mut v = vec![
            PlayPause, Rtz, Fade, Pad, PrevSong, Select, NextSong, PrevSection, NextSection, Loop, Infinite, TapTempo,
            MuteMidi, MixerMode, MuteClick, MuteGuide, Metronome, Master,
        ];
        v.extend((0..10).map(Song));
        v.extend((0..NBUS as u8).map(BusFader));
        v.extend((0..NBUS as u8).map(BusMute));
        v.extend((0..12).map(PadKey));
        v
    }
    pub fn is_fader(self) -> bool {
        matches!(self, Action::BusFader(_) | Action::Master)
    }
    /// The same in Thai, for want of better words.
    pub fn name(self, lang: Lang) -> String {
        use Action::*;
        let w = match self {
            PlayPause => Words::same("Play / Pause"),
            Rtz => Words::same("Return to start"),
            Fade => Words::same("Fade"),
            Pad => Words::same("Pad on/off"),
            PrevSong => Words::same("Previous song"),
            NextSong => Words::same("Next song"),
            Select => Words::same("Select song"),
            PrevSection => Words::same("Previous section"),
            NextSection => Words::same("Next section"),
            Loop => Words::same("Loop"),
            Infinite => Words::same("Infinite loop"),
            TapTempo => Words::same("Tap tempo"),
            MuteMidi => Words::same("Mute MIDI"),
            MixerMode => Words::same("Mixer view"),
            MuteClick => Words::same("Mute click"),
            MuteGuide => Words::same("Mute guide"),
            Song(n) => return lang.tell(&msg!("Song {n}", "Song {n}", n = n + 1)),
            BusFader(b) => return lang.tell(&msg!("{bus} fader", "{bus} fader", bus = BUSES[b as usize % NBUS].0)),
            BusMute(b) => return lang.tell(&msg!("{bus} mute", "{bus} mute", bus = BUSES[b as usize % NBUS].0)),
            Master => Words::same("Master fader"),
            Metronome => Words::same("Metronome on/off"),
            PadKey(k) => return lang.tell(&msg!("Pad key {key}", "Pad key {key}", key = KEYS[k as usize % 12])),
        };
        lang.words(w).into()
    }
}
/// (type nibble 0x9/0xB/0xC, channel, number)
pub type MidiTrig = (u8, u8, u8);

/// How far a fader goes for what two fingers do, slowest first. The last one goes as far as a page would scroll. Saved by its
/// place, so keep the order.
pub const SWIPES: [(Words, f32); 4] = [(Words("ช้ามาก", "Very slow"), 0.2), (Words("ช้า", "Slow"), 0.35), (Words("ปานกลาง", "Medium"), 0.6), (Words("เร็ว", "Fast"), 1.0)];

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Thai in settings saved without one, as that is what the app began with
    #[serde(default = "before::lang")]
    pub lang: Lang,
    /// how the main screen is laid out: its place in `screen::ui::SKINS`. The first one in settings saved before there were others
    #[serde(default)]
    pub skin: usize,
    /// dark or light. Dark in settings saved before there was a choice
    #[serde(default = "before::tone")]
    pub tone: Tone,
    /// what it looks like dark, and what it looks like light: their places in `screen::theme::THEMES`. Ask `App::worn` which of
    /// them is in use
    pub theme: usize,
    pub theme_light: usize,
    /// the window of the first start was there. Whoever has settings from before it knows the app
    #[serde(default = "before::greeted")]
    pub greeted: bool,
    /// its place in `system::icon::ICONS`
    pub icon: usize,
    pub device: Option<String>,
    /// its place in `CLICK_SOUNDS`, for songs that have none of their own
    #[serde(default = "before::click_sound")]
    pub click_sound: usize,
    /// extra loudness of the click in dB, for when its volume is all the way up
    pub click_gain: f32,
    pub guide_lang: String,
    /// 0 in settings saved before the recorded sounds came
    #[serde(default)]
    pub sounds: u8,
    pub count_each: bool,
    pub preroll: bool,
    pub auto_pan: bool,
    pub grid: bool,
    /// moved by hand, a song that stands still comes to rest on the start of a bar
    pub snap: bool,
    /// how tall the waveform's row is: low, medium, tall
    pub wave_size: u8,
    /// 0 in settings saved when the size was still a zoom
    #[serde(default)]
    pub wave_zoom: f32,
    pub vu_metronome: bool,
    pub fader80: bool,
    /// two fingers on the trackpad move the fader under the pointer; the other way round, where macOS can't tell. Off in settings saved
    /// before there was a choice
    #[serde(default = "before::swipe")]
    pub swipe: bool,
    pub swipe_flip: bool,
    /// its place in `SWIPES`
    pub swipe_speed: usize,
    pub song_buses: bool,
    pub song_master: bool,
    pub pad_with_songs: bool,
    pub pad_sound: usize,
    pub pad_fade: f32,
    pub pad_linked: bool,
    pub reference: bool,
    pub power_saver: bool,
    pub master: f32,
    pub buses: Vec<BusMix>,
    pub bus_names: Vec<String>,
    pub routes: Vec<Route>,
    pub smpte_rate: Option<usize>,
    pub smpte_ch: u16,
    pub sine_ch: Option<u16>,
    pub midi_out: bool,
    pub midi_mute: bool,
    /// per MIDI bus: (port name, channel 0-15, on)
    pub midi_buses: Vec<(String, u8, bool)>,
    pub midi_clock: Option<String>,
    pub midi_map: Vec<(MidiTrig, Action)>,
    pub key_map: Vec<(String, Action)>,
    /// 0 in settings saved before there was a key for the metronome
    #[serde(default)]
    pub keys: u8,
    pub metro: Metro,
    /// the metronome's own place in `CLICK_SOUNDS`; none in settings saved when it had the sound of the songs
    #[serde(default)]
    pub metro_sound: Option<usize>,
    /// its window stays in front of every other one
    pub metro_top: bool,
    /// tempos kept by name
    pub metros: Vec<(String, Metro)>,
    /// the name of the preset that was chosen last; ask `metro_here` which one is in use
    pub metro_pick: String,
    pub remote_pin: String,
    /// turn the phone remote on whenever the app opens
    pub remote_at_start: bool,
    /// the person's own track types
    pub types: Vec<MyType>,
    /// copy imported files into the app's own folder
    pub keep_copies: bool,
    /// a faint colour behind every track, by instrument
    pub tint: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: Lang::En,
            skin: 2,
            tone: Tone::Auto,
            theme: 0,
            theme_light: 5,
            greeted: false,
            icon: 0,
            device: None,
            click_sound: METRONOME,
            click_gain: 0.0,
            guide_lang: RECORDED.into(),
            sounds: 1,
            count_each: true,
            preroll: false,
            auto_pan: false,
            grid: true,
            snap: false,
            wave_size: 1,
            wave_zoom: 1.0,
            vu_metronome: true,
            fader80: false,
            swipe: true,
            swipe_flip: false,
            swipe_speed: 2,
            song_buses: false,
            song_master: false,
            pad_with_songs: false,
            pad_sound: 0,
            pad_fade: 4.0,
            pad_linked: true,
            reference: false,
            power_saver: false,
            master: 1.0,
            buses: vec![BusMix::default(); NBUS],
            bus_names: BUSES.iter().map(|b| b.0.to_string()).collect(),
            routes: vec![Route { ch: 0, stereo: true }; NBUS],
            smpte_rate: None,
            smpte_ch: 2,
            sine_ch: None,
            midi_out: true,
            midi_mute: false,
            midi_buses: (0..8).map(|i| (String::new(), i as u8, true)).collect(),
            midi_clock: None,
            midi_map: vec![],
            key_map: default_keys(),
            keys: 1,
            metro: Metro::default(),
            metro_sound: Some(METRONOME),
            metro_top: false,
            metros: vec![],
            metro_pick: String::new(),
            remote_pin: String::new(),
            remote_at_start: false,
            types: vec![],
            keep_copies: true,
            tint: true,
        }
    }
}
pub fn default_keys() -> Vec<(String, Action)> {
    let mut v: Vec<(String, Action)> = [
        ("Space", Action::PlayPause),
        ("Enter", Action::Select),
        ("Home", Action::Rtz),
        ("F", Action::Fade),
        ("P", Action::Pad),
        ("L", Action::Loop),
        ("I", Action::Infinite),
        ("T", Action::TapTempo),
        ("M", Action::Metronome),
        ("Left", Action::PrevSection),
        ("Right", Action::NextSection),
        ("Up", Action::PrevSong),
        ("Down", Action::NextSong),
    ]
    .into_iter()
    .map(|(k, a)| (k.to_string(), a))
    .collect();
    for i in 0..10u8 {
        v.push((format!("{}", (i + 1) % 10), Action::Song(i)));
    }
    v
}
