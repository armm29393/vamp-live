//! The window to go through before a show.
use super::*;
use crate::app::check::{Mend, Weight};

impl App {
    /// How things stand, in a few words.
    fn check_head(&self) -> (String, Color32) {
        let n = |w: Weight| self.found.0.iter().filter(|f| f.weight == w).count();
        match (n(Weight::Bad), n(Weight::Look)) {
            (0, 0) => (self.t("พร้อมขึ้นเวที", "Ready for the stage").to_string(), deep(GREEN)),
            (0, n) => (self.tell(msg!("เล่นได้ แต่ดู {n} เรื่องนี้ก่อน", "Playable, with {n} to look at" | "Playable, with {n} to look at"; n)), deep(ORANGE)),
            (n, _) => (self.tell(msg!("ต้องแก้ {n} เรื่องก่อน", "{n} to put right first" | "{n} to put right first"; n)), deep(RED)),
        }
    }
    /// The same beside the pointer, with what is left to do.
    pub fn check_tip(&self, ui: &mut Ui) {
        let (head, c) = self.check_head();
        ui.label(RichText::new(crate::screen::thai::shape(&head)).font(bold(15.0)).color(c));
        for f in self.found.0.iter().filter(|f| f.weight < Weight::Note) {
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                mark(ui.painter(), f.weight, r.center(), 7.0);
                ui.label(RichText::new(crate::screen::thai::shape(&f.text)).size(13.0));
            });
        }
    }
    pub(super) fn check_window(&mut self, ctx: &Context) {
        if !self.check_win {
            return;
        }
        let mut open = true;
        let l = self.found.0.clone();
        let (head, c) = self.check_head();
        let title = self.t("เช็กก่อนขึ้นเวที", "Before the show");
        let (mut mend, mut go, mut test) = (None, false, false);
        self.window(ctx, title, "check", 560.0).open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new(crate::screen::thai::shape(&head)).font(bold(22.0)).color(c));
            ui.add_space(6.0);
            let room = (ctx.content_rect().height() - 420.0).clamp(150.0, 380.0);
            ScrollArea::vertical().auto_shrink([false, true]).max_height(room).show(ui, |ui| {
                for f in &l {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::hover());
                        mark(ui.painter(), f.weight, r.center(), 9.0);
                        let fix = f.mend.map(|m| match m {
                            Mend::Split => self.t("แยกซ้าย-ขวา", "Split left/right"),
                            Mend::Outputs => self.t("ตั้งช่องเสียง…", "Outputs…"),
                            Mend::Midi => self.t("ตั้งค่า MIDI…", "MIDI settings…"),
                            Mend::MidiOn => self.t("เปิด MIDI", "Unmute MIDI"),
                            Mend::NoSolo => self.t("ปิดโซโล่ทั้งหมด", "Turn all solos off"),
                            Mend::ClickOn | Mend::OwnClick => self.t("เปิดเสียงคลิก", "Unmute the click"),
                        });
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - if fix.is_some() { 160.0 } else { 8.0 });
                            ui.label(RichText::new(crate::screen::thai::shape(&f.text)).size(15.0).color(if f.weight >= Weight::Note { ink() } else { strong() }));
                            if !f.more.is_empty() {
                                note(ui, &crate::screen::thai::shape(&f.more));
                            }
                        });
                        if let Some(b) = fix {
                            // another device or other outputs would cut a song that is playing
                            if ui.add_enabled(!self.playing(), Button::new(b).min_size(vec2(146.0, 28.0))).clicked() {
                                mend = f.mend;
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });
            ui.separator();
            ui.add_space(4.0);
            let b = Button::new(RichText::new(self.t("เข้าโหมดขึ้นเวที", "Go on stage")).font(bold(17.0)).color(Color32::BLACK)).fill(GREEN);
            if ui.add_sized([ui.available_width(), 44.0], b).clicked() {
                go = true;
            }
            note(ui, self.t("ล็อกการแก้ไขทั้งหมด และบอกท่อนถัดไปกับจำนวนห้องที่เหลือตัวใหญ่ ๆ เฟดเดอร์ Mute Solo และแพดยังใช้ได้", "Locks all editing and shows the next section and the bars left in big type. Faders, mute, solo and pads still work"));
            ui.add_space(4.0);
            test = ui.button(self.t("ทดสอบว่าเครื่องนี้ไหวไหม…", "Is this computer up to it?…")).clicked();
        });
        self.check_win &= open;
        if test {
            (self.check_win, self.bench.win) = (false, true);
        }
        if go {
            self.go_on_stage();
        }
        if let Some(m) = mend {
            self.mend(m);
        }
    }
}
