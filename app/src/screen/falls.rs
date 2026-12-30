//! A mistake in the drawing costs one picture and never the music. Should the pictures go on breaking, what is open is
//! closed, and after that a plain screen takes over that still runs the show.
use crate::app::*;
use crate::model::*;
use crate::screen::ui::*;
use eframe::egui::*;
use std::time::{Duration, Instant};

/// This many broken pictures within this time, and the plain screen comes up.
const MANY: usize = 3;
const WITHIN: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Falls {
    when: Vec<Instant>,
    /// the plain screen has taken over
    plain: bool,
    /// the song that was up then: with another one the usual screen is tried again. None to wait until the person asks
    song: Option<u64>,
}

/// Did it get to its end? Egui itself survives a picture that ends halfway, as long as this is caught within the window
/// it was drawn in: so once for the app, and once more in each other window.
pub fn whole(f: impl FnOnce()) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_ok()
}

impl App {
    /// Draws everything. This is what the window calls, never `screen` itself.
    pub fn draw(&mut self, ctx: &Context) {
        let song = self.song().map_or(0, |s| s.id);
        // it may have been something in that song
        if self.falls.song.is_some_and(|id| id != song) {
            self.falls = Falls::default();
        }
        if self.falls.plain {
            whole(|| self.plain(ctx));
        } else if !whole(|| self.screen(ctx)) {
            whole(|| self.fell());
        }
        self.meters.shown = true;
    }
    /// A picture broke down. What it was is in the notes (`system/notes.rs`).
    pub fn fell(&mut self) {
        self.falls.when.retain(|t| t.elapsed() < WITHIN);
        self.falls.when.push(Instant::now());
        match self.falls.when.len() {
            1 => {
                let m = self.t("หน้าจอมีปัญหาชั่วขณะ เสียงยังเล่นต่อตามปกติ", "The screen had a problem for a moment. The sound goes on as usual");
                self.say(m);
            }
            n if n < MANY => {
                self.keep_locked();
                (self.confirm, self.plugged, self.toast, self.tour) = (None, None, None, None);
                self.metro_win &= self.metro_on();
            }
            _ => (self.falls.plain, self.falls.song) = (true, self.song().map(|s| s.id)),
        }
    }
    /// The whole window was lost, by something under the drawing that nothing here can catch. The new one begins with as
    /// little as possible: on a Mac a second time may end the app, and the music with it.
    pub fn lost_window(&mut self) {
        self.keep_locked();
        self.tour = None;
        self.falls = Falls { plain: true, ..Default::default() };
    }
    /// As few parts as possible, and only what a show is run with.
    fn plain(&mut self, ctx: &Context) {
        CentralPanel::default().frame(Frame::new().fill(Color32::BLACK).inner_margin(Margin::same(28))).show(ctx, |ui| {
            let text = |ui: &mut Ui, s: &str, size: f32, c: Color32| {
                ui.label(RichText::new(crate::screen::thai::shape(s)).font(bold(size)).color(c));
            };
            let note = self.t("หน้าจอปกติมีปัญหา จึงใช้หน้าจอแบบเรียบแทน เสียง แป้นเหยียบ และรีโมทยังใช้ได้ตามปกติ", "The usual screen has a problem, so this plain one stands in. Sound, pedals and the phone remote work as usual");
            text(ui, note, 15.0, ORANGE);
            ui.add_space(18.0);
            let h = self.ahead();
            let title = self.song().map(|s| s.title.clone()).unwrap_or_default();
            text(ui, &title, 26.0, Color32::GRAY);
            text(ui, &h.now, 64.0, Color32::WHITE);
            let next = if h.next.is_empty() { String::new() } else { format!("{}: {}", self.t("ต่อไป", "Next"), h.next) };
            text(ui, &next, 26.0, Color32::GRAY);
            if let Some(i) = self.pending {
                let t = self.set.songs.get(i).map(|s| s.title.clone()).unwrap_or_default();
                let m = self.going_text().map_or_else(|| self.tell(msg!("กด ✓ เพื่อไปเพลง {song}", "Press ✓ for {song}", song = t)), String::from);
                text(ui, &m, 20.0, ORANGE);
            }
            ui.add_space(18.0);
            let on = self.playing();
            let mut rows = vec![
                vec![(if on { self.t("หยุด", "Pause") } else { self.t("เล่น", "Play") }, Action::PlayPause), (self.t("กลับต้นเพลง", "To the start"), Action::Rtz)],
                vec![(self.t("ท่อนก่อนหน้า", "Previous section"), Action::PrevSection), (self.t("ท่อนถัดไป", "Next section"), Action::NextSection)],
                vec![(self.t("เพลงก่อนหน้า", "Previous song"), Action::PrevSong), (self.t("เพลงถัดไป", "Next song"), Action::NextSong), ("✓", Action::Select)],
            ];
            if self.metro_on() {
                rows.push(vec![(self.t("หยุดเมโทรนอม", "Stop the metronome"), Action::Metronome)]);
            }
            for r in rows {
                ui.horizontal(|ui| {
                    for (name, a) in r {
                        let b = Button::new(RichText::new(crate::screen::thai::shape(name)).font(bold(20.0)).color(Color32::WHITE)).fill(Color32::from_gray(0x2a));
                        if ui.add_sized([210.0, 58.0], b).clicked() {
                            self.act(a);
                        }
                    }
                });
            }
            ui.add_space(10.0);
            let said = self.again_text().map(String::from).or(self.toast.as_ref().filter(|t| t.1.elapsed() < Duration::from_secs(5)).map(|t| t.0.clone())).unwrap_or_default();
            text(ui, &said, 18.0, ORANGE);
            let back = self.t("ลองหน้าจอปกติอีกครั้ง", "Try the usual screen again");
            if ui.button(crate::screen::thai::shape(back)).clicked() {
                self.falls = Falls::default();
            }
        });
        whole(|| self.keys(ctx));
    }
    #[cfg(test)]
    pub fn is_plain(&self) -> bool {
        self.falls.plain
    }
}
#[cfg(test)]
impl Falls {
    pub fn any(&self) -> bool {
        !self.when.is_empty()
    }
}

/// Mistakes on purpose, to see what the show does. `LIVESTEMS_FAIL` makes one in a real window (`main.rs`).
#[cfg(any(test, debug_assertions))]
pub mod trip {
    use std::cell::Cell;
    thread_local! {
        /// the metronome's window is to break down instead
        pub static METRO: Cell<bool> = const { Cell::new(false) };
        /// texts until one breaks down; none does at 0
        static LEFT: Cell<u32> = const { Cell::new(0) };
    }
    pub fn after(texts: u32) {
        LEFT.set(texts);
    }
    pub fn step() {
        let n = LEFT.get();
        LEFT.set(n.saturating_sub(1));
        if n == 1 {
            panic!("a mistake on purpose, in the middle of a picture");
        }
    }
}
