//! The parts of a song: verse, chorus and the rest.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Kind {
    Intro,
    CountOff,
    Verse,
    PreChorus,
    Chorus,
    PostChorus,
    Bridge,
    Interlude,
    Instrumental,
    Solo,
    Breakdown,
    Turnaround,
    Tag,
    Vamp,
    Refrain,
    Rap,
    Acapella,
    Exhortation,
    Ending,
    Outro,
    Blank,
}
pub const KINDS: [Kind; 21] = [
    Kind::CountOff,
    Kind::Intro,
    Kind::Verse,
    Kind::PreChorus,
    Kind::Chorus,
    Kind::PostChorus,
    Kind::Bridge,
    Kind::Interlude,
    Kind::Instrumental,
    Kind::Solo,
    Kind::Breakdown,
    Kind::Turnaround,
    Kind::Tag,
    Kind::Vamp,
    Kind::Refrain,
    Kind::Rap,
    Kind::Acapella,
    Kind::Exhortation,
    Kind::Ending,
    Kind::Outro,
    Kind::Blank,
];
impl Kind {
    pub fn words(self) -> Words {
        match self {
            Kind::Intro => Words("อินโทร", "Intro"),
            Kind::CountOff => Words("นับเข้า", "Count Off"),
            Kind::Verse => Words("ท่อนร้อง", "Verse"),
            Kind::PreChorus => Words("พรีฮุก", "Pre Chorus"),
            Kind::Chorus => Words("ฮุก", "Chorus"),
            Kind::PostChorus => Words("โพสต์ฮุก", "Post Chorus"),
            Kind::Bridge => Words("บริดจ์", "Bridge"),
            Kind::Interlude => Words("อินเตอร์ลูด", "Interlude"),
            Kind::Instrumental => Words("ดนตรี", "Instrumental"),
            Kind::Solo => Words("โซโล่", "Solo"),
            Kind::Breakdown => Words("เบรกดาวน์", "Breakdown"),
            Kind::Turnaround => Words("เทิร์นอะราวด์", "Turnaround"),
            Kind::Tag => Words("แท็ก", "Tag"),
            Kind::Vamp => Words("แวมป์", "Vamp"),
            Kind::Refrain => Words("รีเฟรน", "Refrain"),
            Kind::Rap => Words("แร็ป", "Rap"),
            Kind::Acapella => Words("อะแคปเปลลา", "Acapella"),
            Kind::Exhortation => Words("พูดนำ", "Exhortation"),
            Kind::Ending => Words("จบเพลง", "Ending"),
            Kind::Outro => Words("เอาท์โทร", "Outro"),
            Kind::Blank => Words("ว่าง", "Blank"),
        }
    }
    /// In English whatever the language of the screen, as it stands in charts everywhere.
    pub fn title(self) -> &'static str {
        self.words().1
    }
    pub fn thai(self) -> &'static str {
        self.words().0
    }
    pub fn abbr(self) -> &'static str {
        match self {
            Kind::Intro => "I",
            Kind::CountOff => "CO",
            Kind::Verse => "V",
            Kind::PreChorus => "Pr",
            Kind::Chorus => "C",
            Kind::PostChorus => "Po",
            Kind::Bridge => "B",
            Kind::Interlude => "It",
            Kind::Instrumental => "Is",
            Kind::Solo => "S",
            Kind::Breakdown => "Bd",
            Kind::Turnaround => "Ta",
            Kind::Tag => "T",
            Kind::Vamp => "Vp",
            Kind::Refrain => "R",
            Kind::Rap => "Rp",
            Kind::Acapella => "Ac",
            Kind::Exhortation => "Ex",
            Kind::Ending => "E",
            Kind::Outro => "O",
            Kind::Blank => "–",
        }
    }
    /// Between the two: a word that can still be read, for the kinds that have one.
    pub fn brief(self) -> Option<&'static str> {
        Some(match self {
            Kind::CountOff => "Count",
            Kind::PreChorus => "Pre",
            Kind::PostChorus => "Post",
            Kind::Interlude => "Inter",
            Kind::Instrumental => "Inst",
            Kind::Breakdown => "Break",
            Kind::Turnaround => "Turn",
            Kind::Refrain => "Ref",
            Kind::Acapella => "Acap",
            Kind::Exhortation => "Exh",
            Kind::Ending => "End",
            _ => return None,
        })
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            Kind::Intro => [92, 178, 196],
            Kind::Verse => [176, 82, 190],
            Kind::PreChorus => [214, 194, 84],
            Kind::Chorus | Kind::PostChorus => [245, 154, 46],
            Kind::Bridge => [235, 88, 116],
            Kind::Interlude | Kind::Instrumental | Kind::Solo => [92, 142, 235],
            Kind::Breakdown | Kind::Turnaround => [196, 138, 100],
            Kind::Refrain | Kind::Rap => [72, 180, 128],
            Kind::Tag | Kind::Vamp => [140, 200, 96],
            _ => [150, 160, 175],
        }
    }
}

/// One block of the song map. Times are seconds in the original recording.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Section {
    pub id: u64,
    pub kind: Kind,
    /// 0 = no number
    pub num: u8,
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub infinite: bool,
    #[serde(default = "yes")]
    pub guide: bool,
    #[serde(default = "yes")]
    pub count_in: bool,
}
fn yes() -> bool {
    true
}
impl Section {
    pub fn new(kind: Kind, num: u8, start: f64, end: f64) -> Self {
        Section { id: new_id(), kind, num, start, end, infinite: false, guide: true, count_in: true }
    }
    pub fn title(&self) -> String {
        if self.num > 0 {
            format!("{} {}", self.kind.title(), self.num)
        } else {
            self.kind.title().into()
        }
    }
    pub fn abbr(&self) -> String {
        if self.num > 0 {
            format!("{}{}", self.kind.abbr(), self.num)
        } else {
            self.kind.abbr().into()
        }
    }
    pub fn brief(&self) -> Option<String> {
        self.kind.brief().map(|b| if self.num > 0 { format!("{b} {}", self.num) } else { b.into() })
    }
    pub fn len(&self) -> f64 {
        self.end - self.start
    }
}
