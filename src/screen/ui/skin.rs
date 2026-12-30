//! The two newer skins. They lay the same song out in other ways than the first one, whose rows of cards, waveform and faders are in
//! the files beside this folder: `whole.rs` shows the whole song as one line and this section large above it, `lights.rs` is there to be
//! read from afar, in the colours of the sections. What both have in common is in the other files.
mod edit;
mod lights;
mod paint;
mod peek;
mod phone;
mod rows;
mod sides;
mod tape;
mod whole;

use super::*;
use paint::*;
use sides::part_label;
use setlist::trans_icon;

/// Saved by their place here, so add new ones at the end; the first is the screen the app always had.
pub const SKINS: [Words; 3] = [Words("บอร์ดมิกซ์", "Mixing desk"), Words("ทั้งเพลง", "Whole song"), Words("ไฟเวที", "Stage lights")];
/// Narrower than this, everything is a size smaller.
const NARROW: f32 = 1200.0;

/// Where the show is, for one picture.
struct Here {
    s: Song,
    /// the playhead, in the song as it is played, and the section it is in
    t: f64,
    e: usize,
    /// something plays
    on: bool,
    count: bool,
    a: crate::app::stage::Ahead,
}
impl Here {
    /// How far the section has come, from 0 to 1.
    fn part(&self) -> f32 {
        self.a.part.clamp(0.0, 1.0)
    }
}

impl App {
    /// Takes the picked song in, or hurries it on. Once that was said too it only shows that it comes.
    fn go_key(&mut self, ui: &mut Ui, r: Rect) {
        let k = self.go_stage();
        let l = self.go_words()[k];
        if cap(ui, r, Id::new("select"), l, On::Say(l, 13.5), say(), Some(if k == 2 { (c(0x26), less()) } else { picked() }), k < 2).clicked() {
            self.act(Action::Select);
        }
    }
}
/// A skin in small, in the colours that are in use.
pub fn skin_sample(p: &Painter, r: Rect, k: usize) {
    // drawn as if the window were 200 by 124
    let z = r.width() / 200.0;
    let b = |x: f32, y: f32, w: f32, h: f32, col: Color32| {
        p.rect_filled(Rect::from_min_size(r.min + vec2(x, y) * z, vec2(w, h) * z), 0.0, col);
    };
    let wave = |x: f32, y: f32, w: f32, h: f32, col: Color32| {
        for i in 0..(w / 1.6) as usize {
            let v = 0.35 + 0.6 * ((i * 7 % 11) as f32 / 11.0 * (0.6 + 0.4 * (i as f32 * 0.31).sin())).abs();
            b(x + i as f32 * 1.6, y - h * v / 2.0, 1.0, h * v, col);
        }
    };
    match k {
        0 => {
            b(0.0, 0.0, 200.0, 124.0, bg());
            for (i, w) in [12.0, 12.0, 12.0, 26.0, 30.0, 44.0, 12.0, 12.0].into_iter().enumerate() {
                let x: f32 = [6.0, 20.0, 34.0, 50.0, 80.0, 114.0, 164.0, 180.0][i];
                b(x, 7.0, w, 11.0, if i == 5 { mix(face(), GREEN, 0.5) } else { face() });
            }
            for i in 0..4 {
                b(6.0 + i as f32 * 48.0, 24.0, 42.0, 20.0, tone(Color32::from_rgb(0x33, 0x36, 0x39)));
            }
            b(0.0, 52.0, 200.0, 28.0, band());
            for (x, w, k) in [(4.0, 30.0, Kind::Intro), (36.0, 56.0, Kind::Verse), (94.0, 56.0, Kind::Chorus), (152.0, 44.0, Kind::Bridge)] {
                b(x, 54.0, w, 24.0, mix(band(), kind_color(k), 0.24));
                wave(x + 2.0, 66.0, w - 4.0, 16.0, mix(band(), kind_color(k), 0.7));
            }
            for i in 0..9 {
                let x = 8.0 + i as f32 * 21.0;
                b(x + 5.0, 86.0, 1.5, 32.0, shade(150));
                b(x, 90.0 + (i * 5 % 4) as f32 * 4.0, 11.0, 5.0, tone(Color32::from_rgb(0x50, 0x54, 0x58)));
            }
        }
        1 => {
            b(0.0, 0.0, 200.0, 124.0, c(0x1a));
            b(36.0, 6.0, 0.8, 118.0, c(0x2b));
            for i in 0..5 {
                b(5.0, 11.0 + i as f32 * 9.0, [22.0, 26.0, 18.0, 24.0, 20.0][i], 2.4, if i == 1 { c(0xd6) } else { c(0x68) });
            }
            for i in 0..7 {
                b(4.0 + i as f32 * 4.2, 106.0, 3.8, 13.0, c(if i == 2 { 0x45 } else { 0x2b }));
            }
            for (x, w, col) in [(40.0, 6.0, c(0x26)), (47.5, 13.0, lit(PLAY, 0.3).0), (62.0, 6.0, c(0x26)), (69.5, 6.0, c(0x26))] {
                b(x, 9.0, w, 11.0, col);
            }
            b(80.0, 9.0, 30.0, 5.0, c(0xd6));
            b(80.0, 17.0, 88.0, 26.0, c(0x12));
            wave(80.0, 30.0, 88.0, 21.0, c(0x94));
            b(170.0, 17.0, 26.0, 26.0, c(0x15));
            wave(170.0, 30.0, 26.0, 19.0, c(0x4e));
            let q = |x: f32, y: f32| r.min + vec2(x, y) * z;
            p.add(Shape::convex_polygon(vec![q(80.0, 43.0), q(168.0, 43.0), q(112.0, 49.0), q(84.0, 49.0)], veil(14), Stroke::NONE));
            b(40.0, 53.0, 156.0, 11.0, c(0x12));
            wave(40.0, 58.5, 156.0, 9.0, c(0x68));
            b(84.0, 49.0, 28.0, 15.0, veil(16));
            for i in 0..10 {
                let (x, y) = (40.0 + (i / 5) as f32 * 80.0, 69.0 + (i % 5) as f32 * 9.4);
                b(x, y, 62.0, 7.6, c(0x11));
                b(x, y, [62.0, 62.0, 43.0, 62.0, 43.0, 42.0, 62.0, 31.0, 62.0, 62.0][i], 7.6, c(0x26));
                b(x + 63.5, y, 5.5, 7.6, c(0x20));
                b(x + 70.5, y, 5.5, 7.6, c(0x20));
            }
        }
        _ => {
            b(0.0, 0.0, 200.0, 124.0, lights::lamp(Kind::Chorus, 0.0));
            for (i, w) in [16.0, 24.0, 20.0, 18.0].into_iter().enumerate() {
                b([5.0, 27.0, 57.0, 83.0][i], 8.0, w, 2.6, c(if i == 1 { 0xd6 } else { 0x5c }));
            }
            fit(p, r.min + vec2(4.0, 29.0) * z, Align2::LEFT_CENTER, "Chorus", bold(30.0 * z), lights::lamp(Kind::Chorus, 0.76), 130.0 * z);
            p.text(r.min + vec2(195.0, 29.0) * z, Align2::RIGHT_CENTER, "4", bold(30.0 * z), c(0xb4));
            for i in 0..32 {
                let x = 5.0 + i as f32 * 4.6 + (i / 4) as f32 * 0.8;
                b(x, 48.0, 4.0, 11.0, if i < 13 { mix(lights::lamp(Kind::Chorus, 0.0), strong(), 0.06) } else { lights::lamp(Kind::Chorus, if i == 13 { 0.92 } else { 0.36 }) });
            }
            b(160.0, 48.0, 35.0, 11.0, lights::lamp(Kind::Verse, 0.3));
            for (x, w, k) in [(5.0, 14.0, Kind::Intro), (20.0, 40.0, Kind::Verse), (61.0, 38.0, Kind::Chorus), (100.0, 34.0, Kind::Bridge), (135.0, 60.0, Kind::Chorus)] {
                b(x, 65.0, w, 1.8, lights::lamp(k, if x == 61.0 { 0.95 } else { 0.5 }));
            }
            b(5.0, 73.0, 34.0, 17.0, lit(PLAY, 0.3).0);
            for i in 0..3 {
                b(5.0 + i as f32 * 11.6, 92.0, 10.8, 8.0, c(0x26));
            }
            for i in 0..10 {
                let x = 44.0 + i as f32 * 15.2;
                let h = [40.0, 40.0, 29.0, 40.0, 29.0, 28.0, 40.0, 21.0, 40.0, 40.0][i];
                b(x, 73.0, 13.6, 40.0, c(0x11));
                b(x, 113.0 - h, 13.6, h, c(0x20));
                b(x, 113.0 - h, 13.6, 1.0, c(0xa5));
                b(x, 115.0, 6.2, 5.0, c(0x20));
                b(x + 7.2, 115.0, 6.4, 5.0, c(0x20));
            }
        }
    }
}

impl App {
    /// The answer is where the keys end that a song is played with.
    pub(super) fn skin(&mut self, ui: &mut Ui, all: Rect) -> f32 {
        // what only the first skin has a view for
        if self.mix == MixView::Pad {
            self.mix = MixView::Buses;
        }
        if self.edit == Edit::Setlist {
            self.edit = Edit::Sections;
        }
        self.trim = self.trim.filter(|_| self.edit == Edit::Sections);
        self.cut_view = self.cut_view.filter(|_| self.edit != Edit::Off);
        // while editing, the keys for the sections are for the song that is edited
        self.peek = self.peek.filter(|_| self.edit == Edit::Off);
        if self.st.skin == 1 { self.whole(ui, all) } else { self.lights(ui, all) }
    }
    fn here(&mut self) -> Option<Here> {
        let s = self.song().cloned().filter(|s| !s.sections.is_empty())?;
        let on = self.playing();
        if on {
            (self.scroll, self.landing, self.pushed) = (None, None, None);
        } else if let Some(t) = self.scroll {
            // brought somewhere: the player goes there, and the picture waits for it
            match self.landing.filter(|l| l.from == t) {
                Some(l) if (self.now() - l.to).abs() < 0.02 || l.since.elapsed().as_millis() > 300 => (self.scroll, self.landing, self.pushed) = (None, None, None),
                Some(_) => {}
                None if self.pushed.is_some() => {} // a hand still holds it
                None => {
                    self.seek(t);
                    (self.scroll, self.landing) = (Some(t), Some(Landing { from: t, to: t, at: 0.0, since: Instant::now() }));
                }
            }
        }
        let t = self.at();
        let e = if self.scroll.is_some() { s.locate(t + 1e-6).0 } else { self.elem() };
        Some(self.here_at(s, t, e))
    }
    fn here_at(&self, s: Song, t: f64, e: usize) -> Here {
        let mut a = self.ahead_at(e, t);
        // a song of clicks alone is called what it is; its title is in the setlist
        if s.is_bare() {
            a.now = self.part_name(&s, 0);
            if a.again {
                a.next = a.now.clone();
            }
        }
        Here { t, e, on: self.playing(), count: self.audio.sh.counting_in.load(Relaxed), a, s }
    }
    /// What a section is called. A song that nobody has split goes by its own name.
    fn part_name(&self, s: &Song, i: usize) -> String {
        match s.sections.get(i) {
            Some(x) if s.sections.len() > 1 || x.kind != Kind::Blank => x.title(),
            _ if s.is_bare() => s.bare_name().into(),
            _ => s.title.clone(),
        }
    }
    /// Beside the name of this section: how long it still goes on, or why nothing plays yet.
    fn left_text(&self, h: &Here) -> (String, Color32) {
        if h.count {
            return (self.t("กำลังนับเข้า", "Counting in").into(), deep(LOOP));
        }
        if !h.on && self.due().is_some() {
            return (if self.cleared.is_some() { self.wait_text() } else { self.t("กำลังเตรียมเสียง", "Getting ready") }.into(), deep(LOOP));
        }
        match h.a.bars {
            None => (self.t("วนไม่จบ", "Until stopped").into(), deep(LOOP)),
            Some(1) => (self.t("ห้องสุดท้าย", "Last bar").into(), say()),
            Some(n) => (self.tell(msg!("อีก {n} ห้อง", "{n} bar left" | "{n} bars left"; n = n as usize)), if n < 3 { say() } else { less() }),
        }
    }
    /// The song that comes and the section it begins with, for two lines: side by side they are too long for the room there is.
    fn two_lines(&self, h: &Here) -> Option<(String, String)> {
        let o = h.a.over?;
        let s = self.set.songs.get(o.song)?;
        Some((s.title.clone(), s.sections.get(o.part?)?.title()))
    }
    /// What follows, and its colour.
    fn next_text(&self, h: &Here) -> (String, Color32) {
        if h.a.over.is_some() {
            return (h.a.next.clone(), c(0xe6));
        }
        if h.s.endless() || h.a.next.is_empty() {
            return (if h.s.endless() { String::new() } else { self.t("จบเพลง", "End of song").into() }, less());
        }
        if h.a.again {
            return (self.tell(msg!("วน {section}", "{section} again", section = &h.a.next)), deep(LOOP));
        }
        (h.a.next.clone(), if self.audio.sh.enq.load(Relaxed) >= 0 { c(0xe6) } else { less() })
    }
}
