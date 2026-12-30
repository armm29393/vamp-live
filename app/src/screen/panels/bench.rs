//! Testing the computer: starting a test, waiting for it, and what came of it. See `bench/mod.rs`.
use super::*;
use crate::app::check::Weight;
use crate::bench::{self, Plan, Run};

impl App {
    /// While a test runs nothing can be done but stopping it: not in the app that is tested, where one key would stop the song
    /// and the computer get the blame, and not in the one that waits for the answer. What lies over the screen catches the
    /// presses, this the rest.
    pub fn bench_only(&mut self, ctx: &Context) {
        if !self.bench.testing() {
            return;
        }
        ctx.memory_mut(|m| m.stop_text_input());
        ctx.input_mut(|i| {
            i.events.retain(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone | Event::WindowFocused(_)));
            i.raw.dropped_files.clear();
            i.raw.hovered_files.clear();
            (i.smooth_scroll_delta, i.raw_scroll_delta) = (Vec2::ZERO, Vec2::ZERO);
        });
    }
    /// Runs whether the window is open or not; with it closed there is no test either.
    pub(super) fn bench_window(&mut self, ctx: &Context) {
        if bench::going() {
            return bench::overlay(ctx, self);
        }
        if !self.bench.win {
            self.bench.run = None;
            return;
        }
        if !std::mem::replace(&mut self.bench.read, true) && !self.quiet {
            self.bench.last = bench::last();
            bench::tidy();
        }
        // a song comes first, whoever started it
        if self.live_now() && self.bench.run.take().is_some() {
            let m = self.t("หยุดการทดสอบแล้ว เพราะมีเพลงหรือเมโทรนอมเล่นอยู่", "The test was stopped, as a song or the metronome is playing");
            self.say(m);
        }
        if let Some(r) = self.bench.run.as_mut() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            if let Some(end) = r.look() {
                self.bench.run = None;
                if let Some(r) = end {
                    self.keep_report(&r);
                    self.bench.last = Some(r);
                }
                // it was in front of this one until now
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        if self.bench.run.is_some() {
            let frame = Frame::popup(&ctx.style()).inner_margin(Margin::same(22));
            Modal::new(Id::new("bench waits")).frame(frame).show(ctx, |ui| self.bench_waits(ui));
            return;
        }
        let mut open = true;
        let title = self.t("ทดสอบเครื่อง", "Test this computer");
        let mut start = None;
        self.window(ctx, title, "bench", 580.0).open(&mut open).show(ctx, |ui| {
            self.bench_answer(ui);
            start = self.bench_begin(ui);
        });
        self.bench.win &= open;
        if let Some(long) = start.filter(|_| !self.quiet) {
            let mut plan = Plan::new(long, &self.st);
            // that copy doesn't ask the computer
            plan.st.tone = if self.is_dark() { Tone::Dark } else { Tone::Light };
            match Run::start(plan) {
                Ok(r) => {
                    self.bench.run = Some(r);
                    // a window of its own, which nothing here could lie over
                    self.metro_win = false;
                }
                Err(e) => self.say(e.to_string()),
            }
        }
    }
    fn bench_waits(&mut self, ui: &mut Ui) {
        let since = self.bench.run.as_ref().map_or(0.0, |r| r.since.elapsed().as_secs_f64());
        ui.horizontal(|ui| {
            ui.spinner();
            let m = self.tell(msg!("กำลังทดสอบในอีกหน้าต่าง ผ่านไปแล้ว {time} นาที", "Testing in another window, for {time} min so far", time = clock(since)));
            ui.label(RichText::new(m).font(bold(16.0)).color(strong()));
        });
        ui.label(self.t("อย่าเพิ่งใช้เครื่องจนกว่าจะเสร็จ ผลจะขึ้นตรงนี้เอง", "Leave the computer alone until it is done. The answer comes up here"));
        ui.add_space(6.0);
        if ui.button(self.t("ยกเลิกการทดสอบ", "Stop the test")).clicked() {
            self.bench.run = None;
        }
    }
    fn bench_answer(&mut self, ui: &mut Ui) {
        let Some(r) = self.bench.last.clone() else { return };
        let (w, head) = self.bench_head(&r);
        let c = match w {
            Weight::Bad => RED,
            Weight::Look => ORANGE,
            _ => GREEN,
        };
        ui.label(RichText::new(crate::screen::thai::shape(&head)).font(bold(26.0)).color(deep(c)));
        note(ui, &format!("{} · {} · {:.0} GB · {}", r.computer.model, r.computer.chip, r.computer.ram_gb, r.computer.system));
        ui.add_space(4.0);
        let room = (ui.ctx().content_rect().height() - 424.0).clamp(150.0, 420.0);
        ScrollArea::vertical().auto_shrink([false, true]).max_height(room).show(ui, |ui| {
            for f in self.bench_found(&r) {
                ui.horizontal_top(|ui| {
                    let (q, _) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::hover());
                    mark(ui.painter(), f.weight, q.center(), 9.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(crate::screen::thai::shape(&f.text)).size(15.0).color(if f.weight == Weight::Note { ink() } else { strong() }));
                        if !f.more.is_empty() {
                            note(ui, &crate::screen::thai::shape(&f.more));
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
        ui.horizontal(|ui| {
            if ui.button(self.t("คัดลอกผลทั้งหมด", "Copy all of it")).clicked() {
                ui.ctx().copy_text(self.bench_text(&r));
                let m = self.t("คัดลอกแล้ว", "Copied");
                self.say(m);
            }
            if ui.button(self.t("เปิดโฟลเดอร์ไฟล์ log", "Show the log file")).clicked() && !self.quiet {
                crate::app::langs::show_folder(&bench::kept());
            }
        });
        note(ui, &self.tell(msg!("ส่งไฟล์นี้ให้คนช่วยวิเคราะห์ได้: {name}", "Send this file to whoever is to look into it: {name}", name = r.file())));
        ui.separator();
    }
    /// What it does and the two ways to begin. The answer: which one was pressed, the long one or not.
    fn bench_begin(&mut self, ui: &mut Ui) -> Option<bool> {
        if self.bench.last.is_none() {
            ui.label(self.t("ดูว่าเครื่องนี้ใช้หน้างานไหวไหม โดยเล่นเพลงจำลองที่หนักกว่าเพลงจริง ทั้งตอนปกติและตอนมีแอปอื่นแย่งเครื่อง", "Finds out whether this computer is up to a show. It plays made-up songs heavier than real ones, first alone and then with the computer kept busy"));
            for s in [
                self.t("• ไม่มีเสียงออก และไม่แตะเพลงหรือการตั้งค่าของคุณ", "• Nothing is heard, and your songs and settings aren't touched"),
                self.t("• เสียบ audio interface กับสายชาร์จให้เหมือนวันงานก่อน", "• First plug in the audio interface and the charger, as at the show"),
                self.t("• ใช้ที่ว่างในดิสก์ชั่วคราวราว 1 GB เสร็จแล้วลบให้เอง", "• It needs about 1 GB of disk space for a while, and clears it up itself"),
            ] {
                ui.label(s);
            }
        }
        ui.add_space(4.0);
        let name = if self.audio.name.is_empty() { "-".to_string() } else { self.audio.name.clone() };
        let m = self.tell(msg!("จะทดสอบกับ: {device}", "To be tested with: {device}", device = name));
        ui.label(RichText::new(m).color(ink()));
        let mut long = None;
        ui.add_enabled_ui(!self.live_now(), |ui| {
            let w = (ui.available_width() - 10.0) / 2.0;
            ui.horizontal(|ui| {
                for (l, name) in [(false, self.t("ทดสอบแบบสั้น ราว 2 นาที", "Short test, about 2 min")), (true, self.t("ทดสอบแบบยาว ราว 15 นาที", "Long test, about 15 min"))] {
                    let b = Button::new(RichText::new(name).font(bold(15.0)).color(if l { strong() } else { Color32::BLACK }));
                    if ui.add_sized([w, 42.0], if l { b } else { b.fill(GREEN) }).clicked() {
                        long = Some(l);
                    }
                }
            });
        });
        if self.live_now() {
            ui.label(RichText::new(self.t("หยุดเพลงหรือเมโทรนอมก่อน จึงจะทดสอบได้", "Stop the song or the metronome first")).color(deep(ORANGE)));
        }
        note(ui, self.t("แบบยาวบอกได้ด้วยว่าเครื่องร้อนแล้วยังไหวไหม ควรทำสักครั้งกับเครื่องที่ไม่มีพัดลม", "The long one also tells how it is once the computer is hot. Do it once on a computer without a fan"));
        long
    }
    /// Beside the numbers there is a text that can be sent to somebody.
    fn keep_report(&mut self, r: &bench::Report) {
        let dir = bench::kept();
        let ok = save_json(&dir.join("last.json"), r).and_then(|_| std::fs::write(dir.join(r.file()), format!("{}\n{}", self.bench_text(r), r.trace)));
        if let Err(e) = ok {
            self.say(e.to_string());
        }
    }
}
