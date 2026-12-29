//! The person's song library, and the track types they make themselves.
use crate::app::*;
use crate::screen::intake::{mini, size, tick, title, type_menu, Chosen};
use crate::library::kit::{self, Look};
use crate::model::*;
use crate::library::stems::{self, Progress};
use crate::screen::ui::*;
use eframe::egui::{self, *};

impl App {
    // ---------- the library ----------
    pub fn load_library(&mut self) {
        self.work("library", 0, || Done::Library(stems::library()));
    }
    pub fn forget(&mut self, lib: u64) {
        if self.quiet {
            return;
        }
        if let Err(e) = stems::forget(lib) {
            self.say(e.to_string());
        }
        self.load_library();
    }
    /// Keeps a song from the setlist, as it is now, in the library.
    pub fn keep_song(&mut self, i: usize) {
        if self.quiet {
            return;
        }
        let mut s = self.set.songs[i].clone();
        let m = match stems::keep(&mut s, self.st.keep_copies, None, &Progress::default()) {
            Ok(()) => {
                let x = &mut self.set.songs[i];
                (x.lib, x.tracks, x.cover) = (s.lib, s.tracks, s.cover);
                self.t("บันทึกลงคลังเพลงแล้ว", "Saved to your library").to_string()
            }
            Err(e) => e.to_string(),
        };
        self.say(m);
        self.load_library();
    }

    /// The two ways to bring files in.
    pub fn import_menu(&mut self, ui: &mut Ui) {
        if ui.button(self.t("เลือกไฟล์ stem…", "Choose stem files…")).clicked() {
            self.ask(Pick::Songs);
        }
        if ui.button(self.t("เลือกทั้งโฟลเดอร์… (โฟลเดอร์ละเพลง)", "Choose folders… (one song each)")).clicked() {
            self.ask(Pick::Folder);
        }
        if ui.button(self.t("โปรเจกต์ Ableton (.als)…", "Ableton project (.als)…")).clicked() {
            self.ask(Pick::Live);
        }
        if self.has_theirs() && ui.button(self.t("เพลงจากแอป Playback ในเครื่องนี้…", "Songs from the Playback app on this Mac…")).clicked() {
            self.open_theirs();
        }
        if ui.button(self.t("เพลงที่ส่งออกจาก Vamp Live (.vamplive)…", "Song exported from Vamp Live (.vamplive)…")).clicked() {
            self.ask(Pick::SongFrom);
        }
    }
    pub fn library_window(&mut self, ctx: &Context) {
        if !self.lib_win {
            return;
        }
        let mut open = true;
        let h = (ctx.content_rect().height() - 190.0).clamp(300.0, 540.0);
        let name = self.t("เพิ่มเพลง", "Add a song");
        egui::Window::new(RichText::new(name).font(bold(17.0)))
            .id(Id::new("library"))
            .collapsible(false)
            .resizable(false)
            .default_pos(pos2((ctx.content_rect().width() - 760.0) / 2.0 - 16.0, 70.0))
            .fixed_size(vec2(760.0, h))
            .open(&mut open)
            .show(ctx, |ui| self.library_body(ui, h));
        self.lib_win &= open;
    }
    fn library_body(&mut self, ui: &mut Ui, h: f32) {
        ui.horizontal(|ui| {
            let mut f = std::mem::take(&mut self.lib_find);
            typed(ui, &mut f, 300.0, self.t("ค้นหาชื่อเพลง ศิลปิน คีย์…", "Search title, artist, key…"), 1);
            self.lib_find = f;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = ui.add(Button::new(RichText::new(self.t("+ นำเข้า stem", "+ Import stems")).color(Color32::WHITE)).fill(Color32::from_rgb(0x2b, 0x7d, 0x4f)));
                Popup::menu(&b).show(|ui| self.import_menu(ui));
                let b = ui.button(self.t("เพลงแบบอื่น", "Other songs"));
                Popup::menu(&b).show(|ui| self.other_songs(ui));
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("เพลงของฉัน", "My songs")).font(bold(15.0)));
            ui.label(RichText::new(format!("{}", self.lib.len())).color(dim()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(self.tell(msg!("เพลงในเซ็ตลิสต์: {n}", "In setlist: {n}", n = self.set.songs.len()))).color(dim()));
            });
        });
        ui.separator();
        let left = h - 96.0;
        if self.lib.is_empty() {
            ui.vertical_centered(|ui| {
                ui.set_min_height(left);
                ui.add_space(left * 0.2);
                let (q, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                kit::draw(ui.painter(), kit::Art::Wave, q.center(), 26.0, grey(0x70));
                ui.label(RichText::new(self.t("ยังไม่มีเพลงของคุณ", "No songs of yours yet")).font(bold(18.0)));
                ui.label(RichText::new(self.t("ลากโฟลเดอร์ stem มาวางในหน้าต่างแอปได้เลย หรือกดปุ่ม + นำเข้า stem", "Drop a folder of stems anywhere on the window, or press + Import stems")).color(dim()));
            });
            return;
        }
        let l: Vec<usize> = (0..self.lib.len()).filter(|i| crate::screen::panels::found(&self.lib[*i].song, &self.lib_find)).collect();
        ScrollArea::vertical().auto_shrink(false).max_height(left).show(ui, |ui| {
            if l.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(self.t("ไม่พบเพลงที่ค้นหา", "Nothing found")).color(dim())));
            }
            for i in l {
                self.library_row(ui, i);
            }
        });
    }
    fn library_row(&mut self, ui: &mut Ui, i: usize) {
        let e = self.lib[i].clone();
        let s = &e.song;
        let here = self.set.songs.iter().position(|x| x.lib == s.lib);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 58.0), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, here.is_some(), &s.title));
        let p = ui.painter().clone();
        p.rect_filled(r, 7.0, if resp.hovered() || resp.has_focus() { grey(0x2e) } else { tone(Color32::from_rgb(0x20, 0x22, 0x23)) });
        let c = pos2(r.left() + 22.0, r.center().y);
        p.circle(c, 11.0, if here.is_some() { accent() } else { face() }, stroke(1.0, if here.is_some() { accent() } else { grey(0x5a) }));
        if here.is_some() {
            tick(&p, c);
        }
        let art = Rect::from_min_size(pos2(r.left() + 44.0, r.top() + 7.0), vec2(44.0, 44.0));
        song_cover(ui, art, s, Color32::WHITE);
        let x = art.right() + 12.0;
        let name = if s.artist.is_empty() { s.title.clone() } else { format!("{} – {}", s.title, s.artist) };
        line(&p, pos2(x, r.top() + 20.0), Align2::LEFT_CENTER, &name, bold(15.0), ink(), r.right() - x - 60.0);
        let t = s.tempos[0];
        let (sub, col) = if e.missing {
            (self.t("หาไฟล์เสียงบางไฟล์ไม่พบ", "Some audio files are missing").to_string(), deep(RED))
        } else {
            // without copies there is next to nothing in the app's folder
            let at = if e.bytes < 100_000 { self.t("ใช้ไฟล์จากที่เดิม", "files stay where they are").to_string() } else { size(e.bytes) };
            (format!("{}  ·  {:.0} BPM  ·  {}/{}  ·  {} stem  ·  {}  ·  {at}", key_name(s.key, s.minor), s.bpm, t.num, t.den, s.tracks.len(), clock(s.duration)), dim())
        };
        line(&p, pos2(x, r.top() + 40.0), Align2::LEFT_CENTER, &sub, plain(12.0), col, r.right() - x - 60.0);
        let q = Rect::from_center_size(pos2(r.right() - 28.0, r.center().y), vec2(38.0, 32.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(q).id_salt(("more", s.lib)));
        let more = key(&mut c, q, Icon::Dots, self.t("ตัวเลือก", "Options"), dim(), None, true);
        Popup::menu(&more).show(|ui| {
            if let Some(k) = here {
                if ui.button(self.t("แก้ไขรายละเอียด…", "Edit details…")).clicked() {
                    self.song_win = self.set.songs.get(k).map(|s| s.id);
                    self.lib_win = false;
                }
                if ui.button(self.t("เพิ่มเข้าเซ็ตลิสต์อีกครั้ง", "Add to the setlist again")).clicked() {
                    self.put(s.clone());
                }
            }
            if ui.button(self.t("ส่งออกเป็นไฟล์เดียว…", "Export as one file…")).clicked() {
                self.send_song(s.clone());
            }
            if ui.button(self.t("เปิดโฟลเดอร์ไฟล์", "Show the files")).clicked() && !self.quiet {
                let dir = stems::library_dir().join(s.lib.to_string());
                crate::app::langs::show_folder(&dir);
            }
            if ui.button(RichText::new(self.t("ลบออกจากคลังเพลง…", "Delete from library…")).color(deep(RED))).clicked() {
                let u = stems::users(s.lib, &self.set);
                if u.is_empty() {
                    let m = self.tell(msg!("ลบ “{song}”? สำเนาไฟล์ในแอปจะหายไป ไฟล์ต้นฉบับที่คุณนำเข้ายังอยู่", "Delete “{song}”? The app's copies go; the files you imported stay", song = s.title));
                    self.confirm = Some((m, Confirm::Forget(s.lib)));
                } else {
                    let m = self.tell(msg!("ยังลบไม่ได้ เพลงนี้อยู่ในเซ็ตลิสต์: {lists}", "Still used in setlists: {lists}", lists = u.join(", ")));
                    self.say(m);
                }
            }
        });
        if resp.clicked() {
            match here {
                None => self.put(s.clone()),
                Some(k) if k == self.cur && self.playing() => {
                    let m = self.t("เพลงนี้กำลังเล่นอยู่", "This song is playing");
                    self.say(m);
                }
                Some(k) => {
                    let m = self.t("เอาเพลงนี้ออกจากเซ็ตลิสต์? เพลงยังอยู่ในคลัง", "Remove this song from the setlist? It stays in your library");
                    self.confirm = Some((m.into(), Confirm::RemoveSong(self.set.songs[k].id)));
                }
            }
        }
    }

    // ---------- own track types ----------
    pub fn new_type(&mut self, of: u64) {
        self.form = Some((MyType { id: 0, name: String::new(), art: 18, color: kit::SWATCHES[0], bus: B_OTHER }, of));
    }
    /// The type menu for a track that is already in a song.
    pub fn track_type(&mut self, ui: &mut Ui, song: usize, k: usize, w: f32) {
        let t = &self.set.songs[song].tracks[k];
        let (look, id) = (kit::look_of(t, &self.st.types, self.st.lang), t.id);
        match type_menu(ui, ("tt", id), w, &look, &t.kind, &self.st.types, self.st.lang, self.t("+ สร้างชนิดใหม่…", "+ New type…")) {
            Chosen::Type(kind, bus) => {
                let t = &mut self.set.songs[song].tracks[k];
                (t.kind, t.bus) = (kind, bus);
            }
            Chosen::Make => self.new_type(id),
            Chosen::No => {}
        }
    }
    pub fn type_form(&mut self, ctx: &Context) {
        let Some((mut m, of)) = self.form.take() else { return };
        let (mut save, mut shut, mut edit, mut del) = (false, false, None, None);
        let r = Modal::new(Id::new("type form")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new(if m.id == 0 { self.t("สร้างชนิดแทร็กใหม่", "New track type") } else { self.t("แก้ไขชนิดแทร็ก", "Edit track type") }).font(bold(18.0)));
            ui.add_space(6.0);
            let l = Look { name: String::new(), art: kit::ARTS[m.art as usize % kit::ARTS.len()], color: Color32::from_rgb(m.color[0], m.color[1], m.color[2]), bus: m.bus };
            ui.horizontal(|ui| {
                let (q, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                kit::badge(ui.painter(), q.center(), 22.0, &l);
                ui.vertical(|ui| {
                    ui.label(RichText::new(self.t("ชื่อ", "Name")).color(dim()).size(12.0));
                    typed(ui, &mut m.name, 340.0, self.t("เช่น แตรวง ซาวด์พิเศษ", "Like Horn stabs"), 1);
                });
            });
            title(ui, self.t("ไอคอน", "Icon"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for (i, a) in kit::ARTS.iter().enumerate() {
                    let (q, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    let on = i == m.art as usize;
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, format!("{a:?}")));
                    plate(ui.painter(), q, if resp.hovered() { grey(0x2c) } else { face() }, if on || resp.has_focus() { strong() } else { hair() }, 6.0);
                    kit::draw(ui.painter(), *a, q.center(), 10.0, if on { l.color } else { dim() });
                    if resp.clicked() {
                        m.art = i as u8;
                    }
                }
            });
            title(ui, self.t("สี", "Colour"));
            ui.horizontal(|ui| {
                for c in kit::SWATCHES {
                    let (q, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, c == m.color, format!("{c:?}")));
                    ui.painter().circle_filled(q.center(), 10.0, Color32::from_rgb(c[0], c[1], c[2]));
                    if c == m.color || resp.has_focus() {
                        ui.painter().circle_stroke(q.center(), 13.0, stroke(1.5, strong()));
                    }
                    if resp.clicked() {
                        m.color = c;
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(self.t("ส่งไปบัส", "Goes to bus"));
                ComboBox::from_id_salt("tb").width(170.0).height(400.0).selected_text(crate::screen::thai::shape(&self.st.bus_names[m.bus.min(NBUS - 1)])).show_ui(ui, |ui| {
                    for (b, n) in self.st.bus_names.iter().enumerate().filter(|b| b.0 != B_PAD) {
                        ui.selectable_value(&mut m.bus, b, crate::screen::thai::shape(n));
                    }
                });
            });
            if !self.st.types.is_empty() {
                title(ui, self.t("ชนิดของฉัน", "My types"));
                ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                    for t in &self.st.types {
                        ui.horizontal(|ui| {
                            let l = kit::look(&format!("my:{}", t.id), 0, &self.st.types, self.st.lang);
                            let (q, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            kit::badge(ui.painter(), q.center(), 12.0, &l);
                            if ui.button(crate::screen::thai::shape(&t.name)).clicked() {
                                edit = Some(t.clone());
                            }
                            if mini(ui, "×").clicked() {
                                del = Some(t.id);
                            }
                        });
                    }
                });
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                shut = ui.add_sized([130.0, 36.0], Button::new(self.t("ยกเลิก", "Cancel"))).clicked();
                ui.add_enabled_ui(!m.name.trim().is_empty(), |ui| {
                    save = ui.add_sized([130.0, 36.0], Button::new(RichText::new(self.t("บันทึก", "Save")).color(Color32::WHITE)).fill(Color32::from_rgb(0x2b, 0x7d, 0x4f))).clicked();
                });
            });
        });
        shut |= r.should_close();
        if let Some(id) = del {
            self.st.types.retain(|t| t.id != id);
            if m.id == id {
                m.id = 0;
            }
        }
        if save {
            m.name = m.name.trim().chars().take(30).collect();
            if let Some(t) = self.st.types.iter_mut().find(|t| t.id == m.id && m.id != 0) {
                *t = m.clone();
            } else {
                m.id = new_id();
                self.st.types.push(m.clone());
            }
            let kind = format!("my:{}", m.id);
            if let Some(s) = self.intake.iter_mut().flat_map(|i| &mut i.drafts).flat_map(|d| &mut d.stems).find(|s| s.id == of) {
                (s.kind, s.bus) = (kind.clone(), m.bus);
            }
            if let Some(t) = self.set.songs.iter_mut().flat_map(|s| &mut s.tracks).find(|t| t.id == of) {
                (t.kind, t.bus) = (kind, m.bus);
            }
        } else if !shut {
            self.form = Some((edit.unwrap_or(m), of));
        }
    }
}
