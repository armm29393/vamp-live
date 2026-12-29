//! What happens at a moment of a song, and how one section or song leads to the next.
use super::Words;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Target {
    Track(u64),
    TrackMute(u64),
    Bus(usize),
    BusMute(usize),
    Master,
    PadOn,
    MidiMute,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct AutoCue {
    pub id: u64,
    pub section: u64,
    /// seconds from the section's start, in the original recording
    pub offset: f64,
    pub name: String,
    /// beats the faders take to arrive at the point
    pub beats: u32,
    pub items: Vec<(Target, f32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MidiKind {
    Note,
    NoteOff,
    Cc,
    Program,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct MidiCue {
    pub id: u64,
    pub section: u64,
    pub offset: f64,
    pub bus: usize,
    pub kind: MidiKind,
    pub a: u8,
    pub b: u8,
    pub text: String,
    /// skip this cue on repeats of a looped section
    #[serde(default)]
    pub not_in_loop: bool,
}
/// A spoken word at a point in the song ("Build", "Last Time").
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct VoiceCue {
    pub id: u64,
    pub section: u64,
    pub offset: f64,
    /// one of `CUE_WORDS`
    pub say: String,
    /// skip this cue on repeats of a looped section
    #[serde(default)]
    pub not_in_loop: bool,
}
/// What is said, in English, and what it means.
pub const CUE_WORDS: [Words; 18] = [
    Words("เข้าพร้อมกันทุกคน", "All In"),
    Words("ค่อย ๆ เร่งขึ้น", "Build"),
    Words("ค่อย ๆ เร่งช้า ๆ", "Slowly Build"),
    Words("หยุดเว้นจังหวะ", "Break"),
    Words("เล่นเบา ๆ", "Softly"),
    Words("ไล่เสียงให้ดังขึ้น", "Swell"),
    Words("ตีเน้นพร้อมกัน", "Hits"),
    Words("ลากเสียงค้างไว้", "Hold"),
    Words("กลองเข้า", "Drums In"),
    Words("กลอง", "Drums"),
    Words("เบส", "Bass"),
    Words("คีย์บอร์ด", "Keys"),
    Words("เปลี่ยนคีย์ขึ้น", "Key Change Up"),
    Words("เปลี่ยนคีย์ลง", "Key Change Down"),
    Words("รอบสุดท้าย", "Last Time"),
    Words("จบแบบยิ่งใหญ่", "Big Ending"),
    Words("ร้องหรือเล่นด้นสด", "Ad Lib"),
    Words("นมัสการอย่างอิสระ", "Worship Freely"),
];
pub const MIDI_BUSES: [&str; 8] =
    ["Lyrics", "Lights 1", "Lights 2", "Patches 1", "Patches 2", "Video", "Aux 1", "Aux 2"];

// ---------- fades ----------
/// The way a fade goes between silence and the whole of the music. The same for coming in and going out, seen from the silence.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Curve {
    #[default]
    Straight,
    Smooth,
    Quiet,
    Loud,
}
pub const CURVES: [Curve; 4] = [Curve::Straight, Curve::Smooth, Curve::Quiet, Curve::Loud];
impl Curve {
    /// How much of the music is let through at `x`, from 0 where it is silent to 1 where it is whole.
    pub fn at(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Curve::Straight => x,
            Curve::Smooth => x * x * (3.0 - 2.0 * x),
            Curve::Quiet => x * x,
            Curve::Loud => x * (2.0 - x),
        }
    }
    pub fn words(self) -> Words {
        match self {
            Curve::Straight => Words("เส้นตรง", "Straight"),
            Curve::Smooth => Words("โค้งตัว S", "S-curve"),
            Curve::Quiet => Words("เบานาน", "Quiet for longer"),
            Curve::Loud => Words("ดังนาน", "Loud for longer"),
        }
    }
}
// ---------- transitions ----------
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Transition {
    #[default]
    CueNextSong,
    AutoLink,
    Overlap,
    Crossfade,
    StayInSong,
    CueFirstSong,
}
pub const TRANSITIONS: [Transition; 6] = [
    Transition::CueNextSong,
    Transition::AutoLink,
    Transition::Overlap,
    Transition::Crossfade,
    Transition::StayInSong,
    Transition::CueFirstSong,
];
impl Transition {
    pub fn words(self) -> Words {
        match self {
            Transition::CueNextSong => Words("หยุด แล้วเตรียมเพลงถัดไป", "Cue Next Song"),
            Transition::AutoLink => Words("เล่นเพลงถัดไปต่อทันที", "AutoLink"),
            Transition::Overlap => Words("เพลงถัดไปนับเข้าซ้อนท้ายเพลงนี้", "Overlap"),
            Transition::Crossfade => Words("ค่อย ๆ เฟดสลับเพลง", "Crossfade"),
            Transition::StayInSong => Words("หยุด แล้วอยู่เพลงเดิม", "Stay In Song"),
            Transition::CueFirstSong => Words("หยุด แล้วกลับไปเพลงแรก", "Cue First Song"),
        }
    }
    pub fn name(self) -> &'static str {
        self.words().1
    }
    /// Starts the next song without anyone pressing play.
    pub fn runs_on(self) -> bool {
        matches!(self, Transition::AutoLink | Transition::Overlap | Transition::Crossfade)
    }
}
