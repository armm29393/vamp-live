//! Choosing songs from the Playback app on this computer. What is chosen goes on to the same check as any other import.
use crate::app::*;
use crate::library::playback::{self, Found, Why};
use crate::library::stems::Progress;
use crate::model::*;
use crate::screen::intake::{size, tick, What};
use crate::screen::ui::*;
use eframe::egui::{self, *};
use std::sync::Arc;

/// The songs there, while the window about them is open.
pub struct Theirs {
    pub ver: u64,
    /// `None` while they are being looked up
    pub list: Option<Result<Vec<Found>, Msg>>,
    pub on: Vec<(i64, i64)>,
}

impl App {
    /// Pictures and tests only look where they are told to, never into the person's own songs.
    pub fn has_theirs(&self) -> bool {
        (!self.quiet || std::env::var_os("LIVESTEMS_PLAYBACK").is_some()) && playback::home().is_some()
    }
    pub fn open_theirs(&mut self) {
        let Some(home) = playback::home().filter(|_| self.has_theirs()) else { return };
        let ver = new_id();
        self.lib_win = false;
        self.theirs = Some(Theirs { ver, list: None, on: vec![] });
        self.busy.push("theirs");
        self.work("theirs", ver, move || Done::Theirs(ver, playback::look(&home)));
    }
    pub fn got_theirs(&mut self, ver: u64, r: Result<Vec<Found>, Msg>) {
        self.busy.retain(|b| *b != "theirs");
        if let Some(t) = self.theirs.as_mut().filter(|t| t.ver == ver) {
            t.list = Some(r);
        }
    }
    /// Reads the ticked songs, then asks about each as with any other files.
    pub fn take_theirs(&mut self) {
        if self.reading.is_some() || self.saving.is_some() {
            let m = self.t("กำลังอ่านไฟล์ชุดก่อนอยู่ รอสักครู่", "Still reading the last files");
            return self.say(m);
        }
        let Some(Theirs { list: Some(Ok(l)), on, .. }) = self.theirs.take() else { return };
        let l: Vec<Found> = l.into_iter().filter(|f| on.contains(&f.id) && f.why.is_none()).collect();
        if l.is_empty() {
            return;
        }
        self.busy.push("import");
        let (ver, pr) = (new_id(), Arc::new(Progress::default()));
        self.reading = Some((ver, pr.clone(), What::New(None)));
        self.work("read", ver, move || Done::Read(ver, playback::open(&l, &pr)));
    }

    pub fn theirs_window(&mut self, ctx: &Context) {
        let Some(mut t) = self.theirs.take() else { return };
        let (mut open, mut go) = (true, false);
        let h = (ctx.content_rect().height() - 190.0).clamp(300.0, 540.0);
        egui::Window::new(RichText::new(self.t("นำเข้าจาก Playback", "Import from Playback")).font(bold(17.0)))
            .id(Id::new("theirs"))
            .collapsible(false)
            .resizable(false)
            .default_pos(pos2((ctx.content_rect().width() - 760.0) / 2.0 - 16.0, 70.0))
            .fixed_size(vec2(760.0, h))
            .open(&mut open)
            .show(ctx, |ui| go = self.theirs_body(ui, h, &mut t));
        if open {
            self.theirs = Some(t);
        }
        if go {
            self.take_theirs();
        }
    }
    fn theirs_body(&mut self, ui: &mut Ui, h: f32, t: &mut Theirs) -> bool {
        ui.set_min_height(h);
        let l = match &t.list {
            Some(Ok(l)) if !l.is_empty() => l,
            other => {
                ui.vertical_centered(|ui| {
                    ui.add_space(h * 0.3);
                    match other {
                        None => {
                            ui.spinner();
                            ui.label(self.t("กำลังดูเพลงใน Playback…", "Looking at the songs in Playback…"));
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(self.tell(e.clone())).color(deep(ORANGE)));
                        }
                        Some(Ok(_)) => {
                            ui.label(RichText::new(self.t("ยังไม่มีเพลงในเซ็ตลิสต์ของ Playback", "No songs in Playback's setlists yet")).color(dim()));
                        }
                    }
                });
                return false;
            }
        };
        let can: Vec<(i64, i64)> = l.iter().filter(|f| f.why.is_none()).map(|f| f.id).collect();
        let mut go = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("ท่อน จังหวะ คีย์ และระดับเสียงมาด้วย แอปแค่คัดลอก ของใน Playback อยู่เหมือนเดิม", "Sections, tempo, key and levels come along. Vamp Live only copies; Playback stays as it is")).color(dim()).size(12.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let all = !can.is_empty() && can.iter().all(|c| t.on.contains(c));
                if ui.add_enabled(!can.is_empty(), Button::new(if all { self.t("ไม่เลือกเลย", "Choose none") } else { self.t("เลือกทั้งหมด", "Choose all") })).clicked() {
                    t.on = if all { vec![] } else { can.clone() };
                }
            });
        });
        ui.separator();
        let many = l.iter().any(|f| f.list != l[0].list);
        ScrollArea::vertical().auto_shrink(false).max_height(h - 92.0).show(ui, |ui| {
            let mut last = None;
            for f in l {
                if many && last != Some(&f.list) {
                    crate::screen::intake::title(ui, &crate::screen::thai::shape(&f.list));
                    last = Some(&f.list);
                }
                if self.theirs_row(ui, f, t.on.contains(&f.id)) {
                    match t.on.iter().position(|o| *o == f.id) {
                        Some(i) => drop(t.on.remove(i)),
                        None => t.on.push(f.id),
                    }
                }
            }
        });
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let n = t.on.len();
            let s = if n == 0 { self.t("เลือกเพลงก่อน", "Choose songs first").to_string() } else { self.tell(msg!("นำเข้า {n} เพลง", "Import {n} song" | "Import {n} songs"; n)) };
            let b = Button::new(RichText::new(s).color(if n > 0 { strong() } else { dim() })).min_size(vec2(150.0, 32.0));
            go = ui.add_enabled(n > 0, if n > 0 { b.fill(Color32::from_rgb(0x2b, 0x7d, 0x4f)) } else { b }).clicked();
        });
        go
    }
    /// One song; true when it was pressed.
    fn theirs_row(&self, ui: &mut Ui, f: &Found, on: bool) -> bool {
        let can = f.why.is_none();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 58.0), if can { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, can, on, &f.title));
        let p = ui.painter().clone();
        p.rect_filled(r, 7.0, if can && (resp.hovered() || resp.has_focus()) { grey(0x2e) } else { tone(Color32::from_rgb(0x20, 0x22, 0x23)) });
        let c = pos2(r.left() + 22.0, r.center().y);
        if can {
            p.circle(c, 11.0, if on { accent() } else { face() }, stroke(1.0, if on { accent() } else { grey(0x5a) }));
        }
        if on {
            tick(&p, c);
        }
        let art = Rect::from_min_size(pos2(r.left() + 44.0, r.top() + 7.0), vec2(44.0, 44.0));
        let tint = if can { Color32::WHITE } else { Color32::from_gray(0x70) };
        match &f.cover {
            Some(c) => paint_picture(ui, art, c, tint),
            None => paint_cover(ui, art, f.id.0.unsigned_abs() as usize, &f.title, tint),
        }
        let x = art.right() + 12.0;
        let name = if f.artist.is_empty() { f.title.clone() } else { format!("{} – {}", f.title, f.artist) };
        line(&p, pos2(x, r.top() + 20.0), Align2::LEFT_CENTER, &name, bold(15.0), if can { ink() } else { dim() }, r.right() - x - 14.0);
        let (sub, col) = match f.why {
            Some(Why::Lent) => (self.t("เพลงเช่า เล่นได้ใน Playback เท่านั้น", "On loan: plays in Playback only").to_string(), deep(ORANGE)),
            Some(Why::Absent) => (self.t("ยังโหลดไม่ครบใน Playback เปิด Playback แล้วโหลดเพลงนี้ก่อน", "Not fully downloaded. Open Playback and download it first").to_string(), deep(ORANGE)),
            Some(Why::Bare) => (self.t("เป็นคลิกอย่างเดียว สร้างในแอปนี้ได้จากเมนู คลิก / แพด", "Only a click. Make one here with Click / Pad").to_string(), dim()),
            None => {
                let key = f.plan.key.map(|k| format!("{}  ·  ", key_name(k.0, k.1))).unwrap_or_default();
                let t = f.plan.tempos.first().map(|t| format!("{:.0} BPM  ·  {}/{}  ·  ", t.bpm, t.num, t.den)).unwrap_or_default();
                let n = f.plan.sections.len();
                (format!("{key}{t}{}  ·  {} stem  ·  {}  ·  {}", self.tell(msg!("{n} ท่อน", "{n} section" | "{n} sections"; n)), f.stems(), clock(f.plan.secs), size(f.bytes)), dim())
            }
        };
        line(&p, pos2(x, r.top() + 40.0), Align2::LEFT_CENTER, &sub, plain(12.0), col, r.right() - x - 14.0);
        resp.clicked()
    }
}
