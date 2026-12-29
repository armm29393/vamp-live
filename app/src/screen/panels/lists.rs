//! The setlists: the menu that opens another one, the page where a new one is put together, and the window with all of them.
use super::*;
use crate::model::day;
use crate::screen::intake::tick;
use crate::screen::thai::plain as letters;
use std::path::{Path, PathBuf};

/// How many setlists the menu shows. The rest are in the window.
const FEW: usize = 7;
const GREEN_KEY: Color32 = Color32::from_rgb(0x2b, 0x7d, 0x4f);

/// A setlist that is being put together. The open one stays as it is until this one is made.
#[derive(Clone, Default)]
pub struct NewList {
    pub set: Setlist,
    /// the name of the one it was copied from
    from: String,
    find: String,
    /// the keyboard still has to go to the name
    fresh: bool,
}
impl NewList {
    /// Empty, or with the songs of another one just as they are there.
    pub fn of(from: Option<Setlist>) -> NewList {
        let from = from.unwrap_or_default();
        let songs = from.songs.into_iter().map(|s| Song { id: new_id(), ..s }).collect();
        NewList { set: Setlist { id: new_id(), notes: from.notes, songs, ..Default::default() }, from: from.title, find: String::new(), fresh: true }
    }
    /// What it is called when the person doesn't say.
    fn name(&self, lang: Lang) -> String {
        match day::day(&self.set.date) {
            Some(d) => lang.day(d, true),
            None if !self.from.is_empty() => format!("{} 2", self.from),
            None => lang.t("เซ็ตลิสต์ใหม่", "New setlist").into(),
        }
    }
}

impl App {
    /// Opens the page for a new setlist, see `NewList::of`.
    pub fn new_list(&mut self, from: Option<Setlist>) {
        self.new_list = Some(NewList::of(from));
        (self.set_win, self.lib_win) = (false, false);
        self.load_library();
    }
    fn saved_list(&mut self, p: &Path) -> Option<Setlist> {
        let s = load_json::<Setlist>(p);
        if s.is_none() {
            let m = self.t("เปิดเซ็ตลิสต์นี้ไม่ได้", "Couldn't open this setlist");
            self.say(m);
        }
        s
    }
    fn open_saved(&mut self, p: &Path) {
        if let Some(s) = self.saved_list(p) {
            self.open_list(s);
            self.set_win = false;
        }
    }
    /// Behind the setlist key and the name of the setlist. `e` is what was pressed.
    pub fn list_menu(&mut self, e: &Response) {
        // while a song plays none of them can be opened, so the disk is left alone
        if e.clicked() && !self.playing() {
            self.refresh_lists();
        }
        Popup::menu(e).show(|ui| {
            ui.set_min_width(290.0);
            if ui.button(RichText::new(self.t("+ เซ็ตลิสต์ใหม่…", "+ New setlist…")).font(bold(14.0))).clicked() {
                self.new_list(None);
            }
            if !self.set.songs.is_empty() && ui.button(self.t("ทำสำเนาเซ็ตนี้…", "Copy this setlist…")).clicked() {
                self.new_list(Some(self.set.clone()));
            }
            ui.separator();
            if self.playing() {
                note(ui, self.t("หยุดเพลงก่อน จึงจะเปิดเซ็ตลิสต์อื่นได้", "Stop the song to open another setlist"));
            } else {
                for l in self.lists.iter().take(FEW).cloned().collect::<Vec<_>>() {
                    if self.list_row(ui, &l, 290.0, 0.0, true).clicked() {
                        self.open_saved(&l.0);
                    }
                }
            }
            if ui.button(self.t("เซ็ตลิสต์ทั้งหมด…", "All setlists…")).clicked() {
                self.refresh_lists();
                self.set_win = true;
            }
            ui.separator();
            if ui.button(self.t("เพิ่มเพลงในเซ็ตนี้…", "Add songs to this setlist…")).clicked() {
                self.lib_win = true;
                self.load_library();
            }
        });
    }
    /// One saved setlist: its name over its day and how many songs it has. `room` is kept free at the right end; without any it
    /// lines up with the other lines of a menu.
    fn list_row(&self, ui: &mut Ui, (p, title, date, n): &(PathBuf, String, String, usize), w: f32, room: f32, on: bool) -> Response {
        let here = *p == App::list_path(self.set.id);
        let (r, b) = ui.allocate_exact_size(vec2(w, 44.0), if on && !here { Sense::click() } else { Sense::hover() });
        b.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, on, here, title));
        let q = ui.painter();
        if here || (on && (b.hovered() || b.has_focus())) {
            q.rect_filled(r.expand2(vec2(if room > 0.0 { 0.0 } else { 7.0 }, 0.0)), 6.0, veil(if here { 9 } else { 16 }));
        }
        let x = r.left() + if room > 0.0 { 10.0 } else { 2.0 };
        let wide = r.right() - room - x - if here { 34.0 } else { 10.0 };
        line(q, pos2(x, r.top() + 15.0), Align2::LEFT_CENTER, title, bold(14.5), if on || here { ink() } else { dim() }, wide);
        // one that is called after its day doesn't say it twice
        let when = day::day(date).map_or(date.clone(), |d| self.st.lang.day(d, true));
        let when = if letters(&when) == *title { String::new() } else { when };
        let songs = self.tell(msg!("{n} เพลง", "{n} song" | "{n} songs"; n = *n));
        line(q, pos2(x, r.top() + 32.0), Align2::LEFT_CENTER, &if when.is_empty() { songs } else { format!("{when}  ·  {songs}") }, plain(12.0), dim(), wide);
        if here {
            icon(q, Icon::Select, pos2(r.right() - room - 18.0, r.center().y), 8.0, accent());
        }
        b
    }
    /// A date to type, and the days it is most likely to be.
    fn pick_day(&self, ui: &mut Ui, date: &mut String) {
        ui.label(self.t("วันที่", "Date"));
        typed(ui, date, 106.0, "2026-12-31", 1);
        let today = crate::system::today();
        let sunday = day::sunday(today);
        for (d, name) in [(today, self.t("วันนี้", "Today").to_string()), (sunday, self.st.lang.day(sunday, false)), (sunday + 7, self.st.lang.day(sunday + 7, false))] {
            if ui.selectable_label(day::day(date) == Some(d), name).clicked() {
                *date = day::date(d);
            }
        }
    }

    // ---------- a new one ----------
    pub(super) fn new_list_window(&mut self, ctx: &Context) {
        // a copy, so that a picture that breaks off doesn't take the songs along
        let Some(mut n) = self.new_list.clone() else { return };
        let (mut open, mut make) = (true, false);
        let h = (ctx.content_rect().height() - 190.0).clamp(300.0, 540.0);
        egui::Window::new(RichText::new(self.t("เซ็ตลิสต์ใหม่", "New setlist")).font(bold(17.0)))
            .id(Id::new("new list"))
            .collapsible(false)
            .resizable(false)
            .default_pos(pos2((ctx.content_rect().width() - 760.0) / 2.0 - 16.0, 70.0))
            .fixed_size(vec2(760.0, h))
            .open(&mut open)
            .show(ctx, |ui| make = self.new_list_body(ui, h, &mut n));
        if !open {
            self.new_list = None;
            return;
        }
        self.new_list = Some(n.clone());
        if make {
            if n.set.title.trim().is_empty() {
                n.set.title = letters(&n.name(self.st.lang));
            }
            let (id, m) = (n.set.id, self.tell(msg!("เปิดเซ็ตลิสต์ใหม่แล้ว: {name}", "Your new setlist is open: {name}", name = n.set.title)));
            // the page closes once the setlist is really open: the old one may have to be saved first
            self.open_list(n.set);
            if self.set.id == id {
                self.say(m);
            }
        }
    }
    /// True when it is to be made.
    fn new_list_body(&mut self, ui: &mut Ui, h: f32, n: &mut NewList) -> bool {
        let top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            ui.label(self.t("ชื่อ", "Name"));
            let hint = n.name(self.st.lang);
            let e = typed(ui, &mut n.set.title, 230.0, &hint, 1);
            if std::mem::take(&mut n.fresh) {
                e.request_focus();
            }
            self.pick_day(ui, &mut n.set.date);
        });
        ui.add_space(8.0);
        let gap = 20.0;
        let (w, tall) = ((ui.available_width() - gap) / 2.0, (h - (ui.cursor().top() - top) - 52.0).max(140.0));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let part = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
                ui.allocate_ui_with_layout(vec2(w, tall), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(vec2(w, tall));
                    ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
                    add(ui);
                });
            };
            part(ui, &mut |ui| self.to_choose(ui, n));
            ui.add_space(gap);
            part(ui, &mut |ui| self.in_order(ui, n));
        });
        ui.add_space(8.0);
        let playing = self.playing();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let b = Button::new(RichText::new(self.t("สร้างเซ็ตลิสต์", "Create setlist")).font(bold(15.0)).color(Color32::WHITE)).fill(GREEN_KEY).min_size(vec2(170.0, 36.0));
            let b = ui.add_enabled(!playing, b);
            if playing {
                note(ui, self.t("หยุดเพลงก่อน จึงจะเปิดเซ็ตลิสต์อื่นได้", "Stop the song to open another setlist"));
            }
            b.clicked()
        })
        .inner
    }
    /// The library: a press puts a song at the end of the setlist, another one takes it out.
    fn to_choose(&self, ui: &mut Ui, n: &mut NewList) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("คลังเพลง", "Library")).font(bold(14.0)));
            let w = ui.available_width() - 8.0;
            typed(ui, &mut n.find, w, self.t("ค้นหาชื่อเพลง ศิลปิน คีย์…", "Search title, artist, key…"), 1);
        });
        ui.add_space(5.0);
        let l: Vec<&Song> = self.lib.iter().map(|e| &e.song).filter(|s| found(s, &n.find)).collect();
        if l.is_empty() {
            let m = if self.lib.is_empty() { self.t("ยังไม่มีเพลงในคลัง สร้างเซ็ตก่อน แล้วลากโฟลเดอร์ stem มาวางในแอปได้เลย", "Your library is empty. Create the setlist, then drop folders of stems on the app") } else { self.t("ไม่พบเพลงที่ค้นหา", "Nothing found") };
            ui.add_space(20.0);
            ui.label(RichText::new(m).color(dim()));
            return;
        }
        ScrollArea::vertical().id_salt("to choose").auto_shrink(false).show(ui, |ui| {
            for s in l {
                let at = n.set.songs.iter().rposition(|x| x.lib == s.lib);
                let (r, b) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 44.0), Sense::click());
                b.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, at.is_some(), &s.title));
                song_line(ui, r, s, b.hovered() || b.has_focus(), 30.0, 10.0);
                let (p, c) = (ui.painter(), pos2(r.left() + 17.0, r.center().y));
                if at.is_some() {
                    p.circle_filled(c, 10.0, accent());
                    tick(p, c);
                } else {
                    p.circle_stroke(c, 10.0, stroke(1.0, grey(0x5a)));
                    icon(p, Icon::Plus, c, 5.0, dim());
                }
                if b.clicked() {
                    match at {
                        Some(k) => drop(n.set.songs.remove(k)),
                        None => n.set.songs.push(Song { id: new_id(), pad_on: s.pad_on || self.st.pad_with_songs, ..s.clone() }),
                    }
                }
            }
        });
    }
    /// The songs of the new setlist, to drag into their order.
    fn in_order(&self, ui: &mut Ui, n: &mut NewList) {
        ui.horizontal(|ui| {
            // as high as the row beside it
            ui.set_min_height(30.0);
            ui.label(RichText::new(self.t("ในเซ็ตนี้", "In this setlist")).font(bold(14.0)));
            let secs: f64 = n.set.songs.iter().map(|s| s.map_len() * s.ratio()).sum();
            let songs = self.tell(msg!("{n} เพลง", "{n} song" | "{n} songs"; n = n.set.songs.len()));
            ui.label(RichText::new(format!("{songs}  ·  {}", clock(secs))).size(12.0).color(dim()));
            if n.set.songs.len() > 1 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(10.0);
                    note(ui, self.t("ลากเพื่อเรียง", "Drag to sort"));
                });
            }
        });
        ui.add_space(5.0);
        if n.set.songs.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(self.t("กดเพลงทางซ้ายเพื่อใส่ ลากขึ้นลงเพื่อเรียง", "Press songs on the left to put them in, drag them into order")).color(dim()));
            return;
        }
        let (mut out, mut moved) = (None, None);
        ScrollArea::vertical().id_salt("chosen").auto_shrink(false).show(ui, |ui| {
            let (top, step) = (ui.cursor().top(), 44.0 + ui.spacing().item_spacing.y);
            for (i, s) in n.set.songs.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 44.0), Sense::hover());
                let b = ui.interact(r, Id::new(("chosen", s.id)), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
                b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &s.title));
                song_line(ui, r, s, b.hovered() || b.dragged(), 30.0, 38.0);
                let p = ui.painter().clone();
                line(&p, pos2(r.left() + 17.0, r.center().y), Align2::CENTER_CENTER, &(i + 1).to_string(), bold(14.0), dim(), 28.0);
                if b.dragged() {
                    p.rect_stroke(r, 7.0, stroke(1.5, accent()), StrokeKind::Inside);
                    if let Some(q) = b.interact_pointer_pos() {
                        let to = (((q.y - top) / step).floor().max(0.0) as usize).min(n.set.songs.len() - 1);
                        moved = (to != i).then_some((i, to));
                        // held at an end of the list, it goes on
                        let seen = ui.clip_rect();
                        let by = if q.y > seen.bottom() - 18.0 { -7.0 } else if q.y < seen.top() + 18.0 { 7.0 } else { 0.0 };
                        if by != 0.0 {
                            ui.scroll_with_delta(vec2(0.0, by));
                            ui.ctx().request_repaint();
                        }
                    }
                }
                let c = pos2(r.right() - 20.0, r.center().y);
                let x = ui.interact(Rect::from_center_size(c, Vec2::splat(32.0)), Id::new(("leave", s.id)), Sense::click());
                x.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Remove"));
                let col = if x.hovered() { ink() } else { dim() };
                for k in [-1.0, 1.0] {
                    p.line_segment([c - vec2(4.5, 4.5 * k), c + vec2(4.5, 4.5 * k)], stroke(1.6, col));
                }
                if x.clicked() {
                    out = Some(i);
                }
            }
        });
        if let Some(i) = out {
            n.set.songs.remove(i);
        } else if let Some((i, to)) = moved {
            let s = n.set.songs.remove(i);
            n.set.songs.insert(to, s);
        }
    }

    // ---------- all of them ----------
    pub(super) fn list_window(&mut self, ctx: &Context) {
        if !self.set_win {
            return;
        }
        let mut open = true;
        let title = self.t("เซ็ตลิสต์", "Setlists");
        self.window(ctx, title, "lists", 680.0).open(&mut open).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new(self.t("+ เซ็ตลิสต์ใหม่", "+ New setlist")).color(Color32::WHITE)).fill(GREEN_KEY)).clicked() {
                    self.new_list(None);
                }
                if ui.button(self.t("เปิดเซ็ตลิสต์ที่ได้รับมา…", "Open a shared setlist…")).clicked() {
                    self.ask(Pick::Open);
                }
            });
            heading(ui, self.t("ที่เปิดอยู่", "Open now"));
            ui.horizontal_wrapped(|ui| {
                ui.label(self.t("ชื่อ", "Name"));
                typed(ui, &mut self.set.title, 190.0, "", 1);
                let mut d = std::mem::take(&mut self.set.date);
                self.pick_day(ui, &mut d);
                self.set.date = d;
            });
            ui.horizontal(|ui| {
                ui.label(self.t("โน้ต", "Notes"));
                typed(ui, &mut self.set.notes, 400.0, "", 1);
                if ui.button(self.t("ส่งออกพร้อมไฟล์เสียง…", "Export with audio…")).clicked() {
                    self.ask(Pick::ExportTo);
                }
            });
            heading(ui, self.t("ทั้งหมด", "All||setlists"));
            let playing = self.playing();
            if playing {
                note(ui, self.t("หยุดเพลงก่อน จึงจะเปิดเซ็ตลิสต์อื่นได้", "Stop the song to open another setlist"));
            }
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for l in self.lists.clone() {
                    let b = self.list_row(ui, &l, ui.available_width() - 10.0, 46.0, !playing);
                    let q = Rect::from_center_size(pos2(b.rect.right() - 24.0, b.rect.center().y), vec2(36.0, 30.0));
                    let mut c = ui.new_child(UiBuilder::new().max_rect(q).id_salt(("list", &l.0)));
                    let more = key(&mut c, q, Icon::Dots, self.t("ตัวเลือก", "Options"), dim(), None, true);
                    let here = l.0 == App::list_path(self.set.id);
                    Popup::menu(&more).show(|ui| {
                        if ui.button(self.t("ทำสำเนา…", "Copy…||a setlist")).clicked() {
                            let s = if here { Some(self.set.clone()) } else { self.saved_list(&l.0) };
                            if s.is_some() {
                                self.new_list(s);
                            }
                        }
                        if ui.add_enabled(!playing || !here, Button::new(RichText::new(self.t("ลบ…", "Delete…")).color(deep(RED)))).clicked() {
                            let m = self.tell(msg!("ลบเซ็ตลิสต์ “{name}”? ไฟล์เสียงต้นฉบับยังอยู่", "Delete the setlist “{name}”? Your audio files stay", name = l.1));
                            self.confirm = Some((m, Confirm::DeleteList(l.0.clone())));
                        }
                    });
                    if b.clicked() {
                        self.open_saved(&l.0);
                    }
                }
            });
            if self.bad_lists > 0 {
                note(ui, &self.tell(msg!("เซ็ตลิสต์ที่เปิดอ่านไม่ได้ (ไฟล์ยังอยู่ในเครื่อง): {n}", "Setlists that can't be read (their files are still there): {n}", n = self.bad_lists)));
            }
        });
        self.set_win &= open;
    }
}
/// What is typed into a search finds a song by its title, artist or key.
pub fn found(s: &Song, find: &str) -> bool {
    let find = find.trim().to_lowercase();
    find.is_empty() || format!("{} {} {}", s.title, s.artist, key_name(s.key, s.minor)).to_lowercase().contains(&find)
}
/// A song in one of the two lists, with room kept free at both ends.
fn song_line(ui: &Ui, r: Rect, s: &Song, lit: bool, left: f32, right: f32) {
    let p = ui.painter();
    p.rect_filled(r, 7.0, if lit { grey(0x2e) } else { tone(Color32::from_rgb(0x20, 0x22, 0x23)) });
    let art = Rect::from_min_size(pos2(r.left() + left + 5.0, r.top() + 6.0), vec2(32.0, 32.0));
    song_cover(ui, art, s, Color32::WHITE);
    let x = art.right() + 10.0;
    line(p, pos2(x, r.top() + 15.0), Align2::LEFT_CENTER, &s.title, bold(14.0), ink(), r.right() - right - x);
    let by = if s.artist.is_empty() { String::new() } else { format!("  ·  {}", s.artist) };
    line(p, pos2(x, r.top() + 32.0), Align2::LEFT_CENTER, &format!("{}  ·  {:.0} BPM{by}", key_name(s.key, s.minor), s.bpm), plain(12.0), dim(), r.right() - right - x);
}
