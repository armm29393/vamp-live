//! The settings window and its tabs.
use super::*;
use crate::screen::theme;
use crate::system::icon;

/// A square to scan: dark on white with the empty edge that cameras need, in whole points so it stays sharp.
fn qr(ui: &mut Ui, text: &str) {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
    let (n, dot) = (q.size() + 8, 5.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(n as f32 * dot), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, "QR"));
    let at = r.min.round();
    let mut m = Mesh::default();
    m.add_colored_rect(Rect::from_min_size(at, r.size()), Color32::WHITE);
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|x| q.get_module(*x, y)) {
            m.add_colored_rect(Rect::from_min_size(at + vec2((x + 4) as f32, (y + 4) as f32) * dot, Vec2::splat(dot)), Color32::BLACK);
        }
    }
    ui.painter().add(m);
}

/// The plate behind something to pick by its looks: clear about which one is in use, and which one the pointer is on.
pub(super) fn chosen(ui: &Ui, r: Rect, on: bool, resp: &Response) {
    let fill = veil(if on { 14 } else if resp.hovered() { 8 } else { 0 });
    let edge = if resp.has_focus() { stroke(1.5, strong()) } else if on { stroke(2.0, accent()) } else { Stroke::NONE };
    ui.painter().rect(r, 10.0, fill, edge, StrokeKind::Inside);
}

/// The screen in small, in the colours of a theme that may not be in use. It is as wide as `r`, and drawn for 95 points.
fn sample(p: &Painter, r: Rect, t: &theme::Theme) {
    let z = r.width() / 95.0;
    let at = |c: u32| t.tone(Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
    p.rect(r, 6.0, at(0x1e2021), stroke(1.0, at(0x3c3c3c)), StrokeKind::Outside);
    // keys, the last one open
    for k in 0..4 {
        let (q, c) = (Rect::from_min_size(r.min + vec2(6.0 + k as f32 * 21.5, 6.0) * z, vec2(18.0, 11.0) * z), t.accent());
        let on = k == 3;
        p.rect(q, 2.5, if on { mix(at(0x171819), c, 0.2) } else { at(0x171819) }, stroke(1.0, if on { mix(at(0x171819), c, 0.85) } else { t.hair() }), StrokeKind::Inside);
        if k == 1 {
            p.rect_filled(Rect::from_center_size(q.center(), vec2(6.0, 4.0) * z), 1.0, GREEN);
        }
    }
    // the waveform between the ends of a section
    let row = Rect::from_min_max(pos2(r.left(), r.top() + 22.0 * z), pos2(r.right(), r.top() + 44.0 * z));
    p.rect_filled(row, 0.0, at(0x151617));
    for (k, h) in [3.0, 6.0, 9.0, 7.0, 4.0, 8.0, 9.0, 6.0, 8.0, 5.0, 3.0, 6.0, 8.0, 4.0].iter().enumerate() {
        let (x, h) = (row.left() + (11.0 + k as f32 * 5.6) * z, h * 0.9 * z);
        p.line_segment([pos2(x, row.center().y - h), pos2(x, row.center().y + h)], stroke(2.0 * z, t.vu().gamma_multiply(0.8)));
    }
    for x in [row.left() + 4.0 * z, row.right() - 4.0 * z] {
        p.line_segment([pos2(x, row.top() + 1.0), pos2(x, row.bottom() - 1.0)], stroke(2.5 * z, t.accent()));
    }
    // a line of words and one that matters less
    for (y, w, c) in [(51.0, 46.0, 0xeceeef), (58.0, 66.0, 0x969a9d)] {
        p.line_segment([r.min + vec2(7.0, y) * z, r.min + vec2(7.0 + w, y) * z], stroke(2.0 * z, at(c)));
    }
}

impl App {
    pub(super) fn settings_window(&mut self, ctx: &Context) {
        if !self.settings_win {
            (self.learn, self.kept) = (Learn::Off, (None, None));
            return;
        }
        let mut open = true;
        let title = self.t("ตั้งค่า", "Settings");
        self.window(ctx, title, "settings", 640.0).open(&mut open).show(ctx, |ui| {
            // long names take a second line
            ui.horizontal_wrapped(|ui| {
                for (t, n) in [
                    (Tab::General, self.t("ทั่วไป", "General")),
                    (Tab::Look, self.t("หน้าตา", "Look")),
                    (Tab::Outputs, self.t("ช่องเสียงออก", "Outputs")),
                    (Tab::Midi, "MIDI"),
                    (Tab::Mapping, self.t("ปุ่มลัด", "Controls")),
                    (Tab::Remote, self.t("รีโมต", "Remote")),
                    (Tab::Storage, self.t("พื้นที่เก็บ", "Storage")),
                ] {
                    if ui.selectable_label(self.tab == t, RichText::new(n).size(15.0)).clicked() {
                        self.tab = t;
                    }
                }
                let about = RichText::new(self.t("เกี่ยวกับแอป", "About")).size(15.0).color(dim());
                let w = ui.painter().layout_no_wrap(about.text().into(), plain(15.0), dim()).size().x + ui.spacing().button_padding.x * 2.0;
                let b = if ui.available_size_before_wrap().x > w {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.selectable_label(false, about)).inner
                } else {
                    ui.selectable_label(false, about)
                };
                if b.clicked() {
                    self.open_about();
                }
            });
            ui.separator();
            // a page with a lot on it takes the room the screen has, instead of beginning as a small window
            let most = (ui.ctx().content_rect().height() - 250.0).clamp(200.0, 560.0);
            ScrollArea::vertical().auto_shrink([false, true]).max_height(560.0).min_scrolled_height(most).show(ui, |ui| match self.tab {
                Tab::General => self.tab_general(ui),
                Tab::Look => self.tab_look(ui),
                Tab::Outputs => self.tab_outputs(ui),
                Tab::Midi => self.tab_midi(ui),
                Tab::Mapping => self.tab_mapping(ui),
                Tab::Remote => self.tab_remote(ui),
                Tab::Storage => self.tab_storage(ui),
            });
        });
        self.settings_win &= open;
    }
    /// How the screen is laid out, its colours and the app's icon, all to pick by a picture of them.
    fn tab_look(&mut self, ui: &mut Ui) {
        heading(ui, self.t("สกิน", "Skin"));
        ui.horizontal(|ui| {
            // the one a new computer begins with comes first, and the oldest last
            for (k, words) in SKINS.into_iter().enumerate().rev() {
                let (r, resp) = ui.allocate_exact_size(vec2(170.0, 128.0), Sense::click());
                let (on, name) = (self.st.skin == k, self.st.lang.words(words));
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
                chosen(ui, r, on, &resp);
                let q = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(154.0, 95.5));
                skin_sample(ui.painter(), q, k);
                ui.painter().rect_stroke(q, 0.0, stroke(1.0, hair()), StrokeKind::Outside);
                line(ui.painter(), pos2(r.center().x, r.bottom() - 12.5), Align2::CENTER_CENTER, name, plain(13.5), if on { strong() } else { dim() }, r.width() - 6.0);
                if resp.clicked() && !on {
                    self.st.skin = k;
                    self.mix = if k == 0 { MixView::Tracks } else { MixView::Buses };
                }
            }
        });
        // the first one has it in a menu of its own
        if self.st.skin > 0 {
            let l = self.t("ลากแล้ว snap เข้าหัวห้อง", "Snap to bar starts when dragging");
            ui.switch(&mut self.st.snap, l);
        }
        heading(ui, self.t("โทนและธีมสี", "Tone and theme"));
        ui.horizontal_wrapped(|ui| {
            for (t, l) in self.tones() {
                ui.selectable_value(&mut self.st.tone, t, l);
            }
        });
        // only what can be on the screen is there to choose from: one row for a tone, both when the computer decides. The one in use
        // comes first
        let auto = self.st.tone == Tone::Auto;
        for light in [!self.is_dark(), self.is_dark()].into_iter().take(1 + auto as usize) {
            if auto {
                let when = if light { self.t("ตอนเครื่องเป็นโหมดสว่าง", "While the computer is light") } else { self.t("ตอนเครื่องเป็นโหมดมืด", "While the computer is dark") };
                ui.add_space(2.0);
                note(ui, when);
            }
            ui.horizontal_wrapped(|ui| {
                for (k, t) in theme::THEMES.iter().enumerate().filter(|(_, t)| t.light() == light) {
                    let (r, resp) = ui.allocate_exact_size(vec2(84.0, 80.0), Sense::click());
                    let (on, name) = (k == if light { self.st.theme_light } else { self.st.theme }, self.st.lang.words(t.name));
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
                    chosen(ui, r, on, &resp);
                    sample(ui.painter(), Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(72.0, 50.0)), t);
                    line(ui.painter(), pos2(r.center().x, r.bottom() - 12.0), Align2::CENTER_CENTER, name, plain(12.5), if on { strong() } else { dim() }, r.width() - 6.0);
                    if resp.clicked() {
                        self.pick_theme(k);
                    }
                }
            });
        }
        note(ui, self.t("สีที่มีความหมายเหมือนกันทุกธีม: เขียว = เล่น ส้ม = ลูปหรือเตือน แดง = ปิดเสียงหรือลบ", "Colours that tell something stay the same: green plays, orange loops or warns, red mutes or deletes"));
        heading(ui, self.t("ไอคอนแอป", "App icon"));
        ui.horizontal(|ui| {
            for (k, (words, ..)) in icon::ICONS.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(84.0, 88.0), Sense::click());
                let (on, name) = (self.st.icon == k, self.st.lang.words(*words));
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
                chosen(ui, r, on, &resp);
                paint_picture(ui, Rect::from_center_size(pos2(r.center().x, r.top() + 36.0), Vec2::splat(64.0)), &icon::picture(k), Color32::WHITE);
                line(ui.painter(), pos2(r.center().x, r.bottom() - 12.0), Align2::CENTER_CENTER, name, plain(12.5), if on { strong() } else { dim() }, r.width() - 6.0);
                if resp.clicked() {
                    self.st.icon = k;
                }
            }
        });
        note(ui, if cfg!(target_os = "macos") {
            self.t("เปลี่ยนไอคอนใน Dock ตอนแอปเปิดอยู่ พอปิดแอปจะกลับเป็นแบบหลากสี", "Changes the icon in the Dock while the app is open. Closed, it shows the colours again")
        } else {
            self.t("แถบงานของ Windows จะเปลี่ยนตอนเปิดแอปครั้งหน้า", "The Windows taskbar follows the next time the app starts")
        });
    }
    pub(super) fn tones(&self) -> [(Tone, &'static str); 3] {
        [(Tone::Auto, self.t("ตามเครื่อง", "Same as the computer")), (Tone::Dark, self.t("มืด", "Dark")), (Tone::Light, self.t("สว่าง", "Light"))]
    }
    /// The languages to choose from, each by its own name. True when another one was chosen just now.
    pub(super) fn lang_menu(&mut self, ui: &mut Ui, wide: f32) -> bool {
        let was = self.st.lang;
        ComboBox::from_id_salt("lang").width(wide).truncate().height(400.0).selected_text(crate::screen::thai::shape(was.name())).show_ui(ui, |ui| {
            for l in self.langs.clone() {
                let b = ui.selectable_value(&mut self.st.lang, l, crate::screen::thai::shape(l.name()));
                if let Lang::More(p) = l {
                    if !p.by.is_empty() {
                        b.on_hover_text(self.tell(msg!("แปลโดย {names}", "Translated by {names}", names = p.by.join(", "))));
                    }
                }
            }
        });
        self.st.lang != was
    }
    fn pick_lang(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // whoever ends up in a language they can't read finds the way back
            ui.label("Language / ภาษา");
            self.lang_menu(ui, 170.0);
        });
        if let Lang::More(p) = self.st.lang {
            if p.done() < 100 {
                note(ui, &self.tell(msg!("แปลแล้ว {n}% ที่เหลือเป็นภาษาอังกฤษ", "{n}% translated. The rest is in English", n = p.done())));
            }
        }
    }
    fn tab_general(&mut self, ui: &mut Ui) {
        self.pick_lang(ui);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let l = self.t("ดูวิธีใช้", "Show me around");
            // what it lays over the screen would be in the way of a song
            if ui.add_enabled(!self.live_now(), Button::new(l)).clicked() {
                self.start_tour();
            }
            note(ui, self.t("7 ขั้นสั้น ๆ บนหน้าจอหลัก", "7 short steps on the main screen"));
        });
        heading(ui, self.t("คลิกและเสียงไกด์", "Click and voice guide"));
        let l = [
            self.t("เสียงคลิก", "Click sound"),
            self.t("เสียงไกด์", "Guide voice"),
            self.t("นับทุกจังหวะก่อนเข้าท่อน", "Count every beat before a section"),
            self.t("นับเข้า 1 ห้องเมื่อเริ่มจากต้นท่อน", "Count one bar in when starting at a section"),
            self.t("เส้นใต้เทมโปกะพริบตามจังหวะ", "Flash the line under the tempo on the beat"),
        ];
        ui.horizontal(|ui| {
            ui.label(l[0]);
            ComboBox::from_id_salt("cs").height(320.0).selected_text(CLICK_SOUNDS[self.st.click_sound]).show_ui(ui, |ui| {
                for (k, n) in clicks_by_name() {
                    ui.selectable_value(&mut self.st.click_sound, k, n);
                }
            });
            ui.label(l[1]);
            // without recordings the computer speaks in their place, and there is nothing to choose them by
            let ours = crate::sound::guide::has_recordings();
            let now = if ours || self.st.guide_lang != RECORDED { self.st.guide_lang.clone() } else { ENGLISH.into() };
            let name = GUIDE_LANGS.iter().find(|g| g.0 == now).map(|g| g.1).unwrap_or("?");
            ComboBox::from_id_salt("gl").selected_text(name).show_ui(ui, |ui| {
                for (c, n) in GUIDE_LANGS.into_iter().filter(|g| ours || g.0 != RECORDED) {
                    if ui.selectable_label(now == c, n).clicked() {
                        self.st.guide_lang = c.into();
                    }
                }
            });
        });
        if cfg!(windows) && (self.st.guide_lang != RECORDED || !crate::sound::guide::has_recordings()) {
            note(ui, self.t("ใช้เสียงพูดที่ติดตั้งไว้ใน Windows (Settings > Time & language > Speech) ถ้าไม่มีภาษานี้จะใช้เสียงอังกฤษแทน", "Uses the voices installed in Windows (Settings > Time & language > Speech); without one for this language, it speaks English"));
        }
        self.click_loudness(ui);
        ui.switch(&mut self.st.count_each, l[2]);
        ui.switch(&mut self.st.preroll, l[3]);
        ui.switch(&mut self.st.vu_metronome, l[4]);
        heading(ui, self.t("แพด", "Pad"));
        let l = [
            self.t("เสียงแพดปกติ", "Default pad sound"),
            self.t("เวลาเฟดเปลี่ยนแพด", "Pad crossfade"),
            self.t("เพลงใหม่ให้เปิดแพดด้วย", "New songs start with the pad"),
            self.t("คีย์แพดเปลี่ยนตามเพลง", "Pad key follows the song"),
        ];
        ui.horizontal(|ui| {
            ui.label(l[0]);
            ComboBox::from_id_salt("dps").selected_text(PAD_SOUNDS[self.st.pad_sound]).show_ui(ui, |ui| {
                for (k, n) in PAD_SOUNDS.iter().enumerate() {
                    ui.selectable_value(&mut self.st.pad_sound, k, *n);
                }
            });
            ui.label(l[1]);
            number(ui, &mut self.st.pad_fade, 0.5..=15.0, 2, 0.05, " s");
        });
        ui.switch(&mut self.st.pad_with_songs, l[2]);
        ui.switch(&mut self.st.pad_linked, l[3]);
        heading(ui, self.t("มิกเซอร์", "Mixer"));
        let l = [
            self.t("เพลงใหม่เริ่มที่เฟดเดอร์ 80%", "New songs start with faders at 80%"),
            self.t("จำระดับบัสแยกแต่ละเพลง", "Bus levels are kept per song"),
            self.t("จำระดับรวมแยกแต่ละเพลง", "Master level is kept per song"),
            self.t("เปิดเสียงแทร็กอ้างอิง (Reference)", "Play reference tracks"),
            self.t("โหมดประหยัดแบต (ภาพขยับช้าลง)", "Save power (slower picture)"),
        ];
        let two = [self.t("ลาก 2 นิ้วบนแทร็กแพดเพื่อเลื่อนเฟดเดอร์", "Drag two fingers on the trackpad to move a fader"), self.t("กลับทิศการลาก 2 นิ้ว", "Reverse the two-finger direction")];
        let tip = self.t("ชี้ที่เฟดเดอร์แล้วลาก 2 นิ้วไปตามแนวเฟดเดอร์", "Point at a fader and drag two fingers along it");
        ui.switch(&mut self.st.swipe, two[0]).on_hover_text(tip);
        if self.st.swipe {
            let how = self.t("ความไวของ 2 นิ้ว", "Two-finger speed");
            let tip = self.t("ลองเลื่อนเฟดเดอร์ได้เลย ไม่ต้องปิดหน้าต่างนี้", "Try it on a fader, this window can stay open");
            ui.horizontal(|ui| {
                ui.label(how);
                for (k, (name, _)) in SWIPES.into_iter().enumerate() {
                    ui.selectable_value(&mut self.st.swipe_speed, k, self.st.lang.words(name)).on_hover_text(tip);
                }
            });
        }
        if self.st.swipe && !cfg!(target_os = "macos") {
            ui.switch(&mut self.st.swipe_flip, two[1]);
        }
        ui.switch(&mut self.st.fader80, l[0]);
        ui.switch(&mut self.st.song_buses, l[1]);
        ui.switch(&mut self.st.song_master, l[2]);
        ui.switch(&mut self.st.reference, l[3]);
        let l2 = [self.t("สีจาง ๆ หลังแทร็กตามชนิดเครื่องดนตรี", "Faint colour behind tracks, by instrument"), self.t("ชนิดแทร็กของฉัน…", "My track types…")];
        ui.switch(&mut self.st.tint, l2[0]);
        if ui.button(l2[1]).clicked() {
            self.new_type(0);
        }
        ui.switch(&mut self.st.power_saver, l[4]);
    }
    fn tab_outputs(&mut self, ui: &mut Ui) {
        let d = self.devices.lock().unwrap().clone();
        let ch = self.audio.ch;
        let l = [
            self.t("อุปกรณ์เสียง", "Sound device"),
            self.t("ตามเครื่อง", "System default"),
            self.t("แยกหูซ้าย-ขวา: คลิกกับไกด์ออกซ้าย ดนตรีออกขวา", "Split left/right: click and guide left, music right"),
            self.t("สเตอริโอ", "Stereo"),
            self.t("ปิด", "Off"),
        ];
        let locked = self.live_now();
        ui.add_enabled_ui(!locked, |ui| {
            ui.horizontal(|ui| {
                ui.label(l[0]);
                ComboBox::from_id_salt("dev").width(300.0).selected_text(self.st.device.clone().unwrap_or(l[1].into())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.st.device, None, l[1]);
                    for (n, c) in &d.list {
                        ui.selectable_value(&mut self.st.device, Some(n.clone()), format!("{n} ({c} ch)"));
                    }
                });
            });
        });
        note(ui, &format!("{} · {} Hz · {ch} ch", self.audio.name, self.audio.rate));
        ui.add_enabled(ch == 2, Check::new(&mut self.st.auto_pan, l[2]));
        heading(ui, self.t("แต่ละบัสออกช่องไหน", "Where each bus goes"));
        let pick = |ui: &mut Ui, salt: (&str, usize), v: &mut u16, st: bool| {
            let show = |c: u16| if st { format!("{}-{}", c + 1, c + 2) } else { format!("{}", c + 1) };
            ComboBox::from_id_salt(salt).width(70.0).selected_text(show(*v)).show_ui(ui, |ui| {
                let mut c = 0;
                while c + (st as u16) < ch.min(64) {
                    ui.selectable_value(v, c, show(c));
                    c += if st { 2 } else { 1 };
                }
            });
        };
        Grid::new("routes").num_columns(3).striped(true).show(ui, |ui| {
            for b in 0..NBUS {
                typed(ui, &mut self.st.bus_names[b], 170.0, "", 1);
                let r = &mut self.st.routes[b];
                pick(ui, ("r", b), &mut r.ch, r.stereo);
                if ui.switch(&mut r.stereo, l[3]).changed() && r.stereo {
                    r.ch -= r.ch % 2;
                }
                ui.end_row();
            }
        });
        heading(ui, self.t("ไทม์โค้ดและเสียงเช็กระบบสำรอง", "Timecode and redundancy tone"));
        ui.horizontal(|ui| {
            ui.label("SMPTE LTC");
            ComboBox::from_id_salt("sr").height(360.0).selected_text(self.st.smpte_rate.map(|r| SMPTE_RATES[r.min(11)].0).unwrap_or(l[4])).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.st.smpte_rate, None, l[4]);
                for (k, r) in SMPTE_RATES.iter().enumerate() {
                    ui.selectable_value(&mut self.st.smpte_rate, Some(k), r.0);
                }
            });
            if self.st.smpte_rate.is_some() {
                pick(ui, ("sc", 0), &mut self.st.smpte_ch, false);
            }
        });
        let mut sine = self.st.sine_ch.is_some();
        let n = self.t("ส่งเสียง 440 Hz ค้างไว้ ให้กล่องสลับเครื่องสำรอง", "Send a steady 440 Hz tone for a switcher");
        ui.horizontal(|ui| {
            if ui.switch(&mut sine, n).changed() {
                self.st.sine_ch = if sine { Some(ch.saturating_sub(1)) } else { None };
            }
            if let Some(c) = &mut self.st.sine_ch {
                pick(ui, ("si", 0), c, false);
            }
        });
        if ch <= 2 && (self.st.smpte_rate.is_some() || sine) {
            ui.label(RichText::new(self.t("ลำโพงตอนนี้มีแค่ 2 ช่อง เสียงนี้อาจปนกับดนตรี ควรต่ออินเตอร์เฟซที่มีหลายช่อง", "Only 2 outputs here: this may mix with the music. Use an interface with more outputs.")).color(deep(ORANGE)));
        }
    }
    fn tab_midi(&mut self, ui: &mut Ui) {
        let p = self.midi.ports.lock().unwrap().clone();
        let vir = if crate::system::midi::HAS_VIRTUAL { self.t("พอร์ตเสมือน Vamp Live", "Vamp Live virtual port") } else { self.t("ยังไม่ได้เลือกพอร์ต", "No port chosen") };
        let (l1, l2) = (self.t("ช่อง", "Channel"), self.t("ปิด", "Off"));
        let a = self.t("ส่ง MIDI ออก", "Send MIDI");
        ui.switch(&mut self.st.midi_out, a);
        heading(ui, self.t("บัส MIDI ออก", "MIDI output buses"));
        Grid::new("mb").num_columns(4).striped(true).show(ui, |ui| {
            for (i, n) in MIDI_BUSES.iter().enumerate() {
                let b = &mut self.st.midi_buses[i];
                ui.switch(&mut b.2, *n);
                ComboBox::from_id_salt(("mp", i)).width(240.0).selected_text(if b.0.is_empty() { vir } else { b.0.as_str() }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut b.0, String::new(), vir);
                    for o in &p.outs {
                        ui.selectable_value(&mut b.0, o.clone(), o);
                    }
                });
                ui.label(l1);
                let mut c = b.1 + 1;
                if count(ui, &mut c, 1..=16).changed() {
                    b.1 = c - 1;
                }
                ui.end_row();
            }
        });
        if !crate::system::midi::HAS_VIRTUAL {
            note(ui, self.t("ถ้าจะส่งไปแอปอื่นในเครื่องเดียวกัน Windows ต้องมีพอร์ตเสมือนจากโปรแกรมอื่นก่อน เช่น loopMIDI", "To reach another app on this computer, Windows needs a virtual port from another program first, such as loopMIDI"));
        }
        heading(ui, "MIDI Clock");
        let c = &mut self.st.midi_clock;
        let shown = match c {
            None => l2.to_string(),
            Some(s) if s.is_empty() => vir.into(),
            Some(s) => s.clone(),
        };
        ComboBox::from_id_salt("mc").width(260.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(c, None, l2);
            ui.selectable_value(c, Some(String::new()), vir);
            for o in &p.outs {
                ui.selectable_value(c, Some(o.clone()), o);
            }
        });
        heading(ui, self.t("อุปกรณ์ที่รับสัญญาณอยู่", "Listening to"));
        if p.ins.is_empty() {
            note(ui, self.t("ยังไม่พบอุปกรณ์ เสียบได้เลย แอปจะเห็นเอง", "Nothing connected yet; plug something in any time"));
        }
        p.ins.iter().for_each(|i| {
            ui.label(i);
        });
    }
    fn tab_mapping(&mut self, ui: &mut Ui) {
        note(ui, self.t("กดช่องที่ต้องการ แล้วกดปุ่มบนคีย์บอร์ด หรือเหยียบแป้น / ขยับปุ่มบนอุปกรณ์ MIDI (Esc = ยกเลิก)", "Click a box, then press a key, or a pedal or knob on your MIDI gear (Esc cancels)"));
        if self.learn != Learn::Off && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.learn = Learn::Off;
        }
        if ui.button(self.t("คืนค่าปุ่มคีย์บอร์ดเดิม", "Default keyboard shortcuts")).clicked() {
            self.st.key_map = default_keys();
        }
        let wait = self.t("รอสัญญาณ…", "Waiting…");
        Grid::new("map").num_columns(5).striped(true).show(ui, |ui| {
            ui.label("");
            ui.label(self.t("คีย์บอร์ด", "Keyboard"));
            ui.label("");
            ui.label("MIDI");
            ui.end_row();
            for a in Action::all() {
                ui.label(a.name(self.st.lang));
                if a.is_fader() {
                    ui.label("");
                    ui.label("");
                } else {
                    let k = self.st.key_map.iter().find(|m| m.1 == a).map(|m| m.0.clone());
                    let on = self.learn == Learn::Key(a);
                    if ui.add_sized([110.0, 24.0], Button::new(if on { wait } else { k.as_deref().unwrap_or("—") }).selected(on)).clicked() {
                        self.learn = Learn::Key(a);
                    }
                    if k.is_some() && ui.small_button("×").clicked() {
                        self.st.key_map.retain(|m| m.1 != a);
                    } else if k.is_none() {
                        ui.label("");
                    }
                }
                let m = self.st.midi_map.iter().find(|m| m.1 == a).map(|m| m.0);
                let txt = m.map(|(t, c, n)| match t {
                    0xB => format!("CC {n} · ch {}", c + 1),
                    0xC => format!("Program {n} · ch {}", c + 1),
                    _ => format!("Note {n} · ch {}", c + 1),
                });
                let on = self.learn == Learn::Midi(a);
                if ui.add_sized([150.0, 24.0], Button::new(if on { wait } else { txt.as_deref().unwrap_or("—") }).selected(on)).clicked() {
                    self.learn = Learn::Midi(a);
                }
                if m.is_some() && ui.small_button("×").clicked() {
                    self.st.midi_map.retain(|m| m.1 != a);
                }
                ui.end_row();
            }
        });
    }
    fn tab_remote(&mut self, ui: &mut Ui) {
        ui.label(self.t("ใช้มือถือหรือแท็บเล็ตที่ต่อ Wi-Fi เดียวกัน สั่งเล่น เปลี่ยนเพลง เลือกท่อน และปรับเสียง", "Use a phone or tablet on the same Wi-Fi to play, change songs and sections, and mix"));
        note(ui, self.t("เปิดพร้อมกันได้หลายเครื่อง แต่ละเครื่องเลือกเองว่าจะ “คุมเพลง” หรือ “คุมเสียง”", "Several can be open at once. Each one chooses whether it runs the songs or mixes"));
        let mut on = self.remote.is_some();
        if ui.switch(&mut on, self.t("เปิดรีโมต", "Turn the remote on")).changed() {
            self.remote_on(on);
        }
        let l = self.t("เปิดรีโมตเองทุกครั้งที่เปิดแอป", "Turn it on whenever the app opens");
        ui.switch(&mut self.st.remote_at_start, l);
        let Some(r) = &self.remote else { return };
        ui.add_space(10.0);
        let Some(url) = r.url() else {
            ui.label(RichText::new(self.t("คอมพิวเตอร์ยังไม่ได้ต่อ Wi-Fi หรือสายแลน ต่อแล้ว QR จะขึ้นตรงนี้เอง", "This computer isn't on a network yet. The code to scan appears here once it is")).color(deep(ORANGE)));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            return;
        };
        let mut fresh = false;
        ui.horizontal_top(|ui| {
            // the code goes behind the #, a part of the address the browser keeps to itself
            qr(ui, &format!("{url}/#{}", self.st.remote_pin));
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(self.t("สแกนด้วยกล้องมือถือ", "Scan with the phone's camera")).font(bold(17.0)).color(strong()));
                ui.label(self.t("แล้วแตะลิงก์ที่ขึ้นมา ไม่ต้องใส่รหัส", "Then tap the link. No code to type"));
                ui.add_space(12.0);
                note(ui, self.t("หรือพิมพ์ที่อยู่นี้ในเบราว์เซอร์ แล้วใส่รหัส", "Or type this address in the browser, then the code"));
                ui.label(RichText::new(&url).font(bold(18.0)).color(vu()));
                ui.label(RichText::new(&self.st.remote_pin).font(bold(26.0)).color(strong()));
                ui.add_space(6.0);
                fresh = ui.button(self.t("เปลี่ยนรหัสใหม่", "New code")).clicked();
            });
        });
        ui.add_space(8.0);
        note(ui, self.t("มือถือที่เคยเชื่อมต่อจะจำรหัสไว้ ถ้าต้องการตัดเครื่องเก่าออก ให้เปลี่ยนรหัสใหม่", "Phones that have connected remember the code. A new code shuts them all out"));
        note(ui, self.t("QR มีรหัสอยู่ในตัว ใครที่ต่อ Wi-Fi เดียวกันแล้วสแกนได้ก็สั่งแอปได้", "The QR code holds the code: anyone on this Wi-Fi who scans it can control the app"));
        note(ui, self.t("รีโมตจะปิดเองเมื่อปิดแอป", "The remote stops with the app"));
        if fresh {
            self.st.remote_pin.clear();
            self.remote_on(true);
        }
    }
    fn tab_storage(&mut self, ui: &mut Ui) {
        if self.kept.1.is_none() {
            self.load_library();
        }
        self.watch_cache();
        heading(ui, self.t("แคช", "Cache"));
        note(ui, self.t("เสียงที่แอปเตรียมไว้ตามคีย์และเทมโปที่ใช้ เพื่อให้เล่นสดได้ไม่สะดุด", "Audio the app keeps ready in the key and tempo you use, so it plays without hiccups"));
        let k = self.kept.0.unwrap_or_default();
        let size = |n: u64| if self.kept.0.is_none() { "…".into() } else { crate::screen::intake::size(n) };
        ui.label(RichText::new(size(k.used + k.spare)).font(bold(24.0)).color(vu()));
        for (l, n, c) in [
            (self.t("เพลงในเซ็ตลิสต์ใช้อยู่", "Used by your setlists"), k.used, deep(GREEN)),
            (self.t("ไม่ใช้แล้ว ล้างได้", "No longer needed"), k.spare, if k.spare > 0 { deep(ORANGE) } else { dim() }),
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, c);
                ui.label(l);
                ui.label(RichText::new(size(n)).font(bold(14.0)));
            });
        }
        if k.unknown > 0 {
            note(ui, self.t("มีไฟล์เพลงหรือเซ็ตลิสต์ที่เปิดไม่ได้ เช่น อยู่ในไดรฟ์ที่ไม่ได้เสียบ แคชของเพลงเหล่านั้นนับว่าไม่ใช้แล้ว", "Some song files or setlists can't be opened, perhaps on a drive that isn't plugged in. Their cache counts as no longer needed"));
        }
        ui.add_space(4.0);
        // the disk is the player's while something plays
        let free = !self.live_now();
        ui.horizontal(|ui| {
            if ui.add_enabled(free && k.spare > 0, Button::new(self.t("ล้างแคชที่ไม่ใช้แล้ว", "Clear unused cache"))).clicked() {
                self.clear_spare();
            }
            if ui.add_enabled(free && k.used + k.spare > 0, Button::new(RichText::new(self.t("ล้างแคชทั้งหมด…", "Clear all cache…")).color(dim())).frame(false)).clicked() {
                let m = self.t("ล้างแคชทั้งหมด? ทุกเพลงต้องเตรียมใหม่ก่อนจะเล่นได้ อย่าทำก่อนขึ้นเวที ไฟล์เพลงของคุณยังอยู่", "Clear all cache? Every song has to be prepared again before it can play, so don't do this before a show. Your own files stay");
                self.confirm = Some((m.into(), Confirm::ClearCache));
            }
        });
        if self.cleared.is_some() {
            note(ui, self.t("ล้างหมดแล้ว แอปจะเตรียมเสียงของเซ็ตนี้ใหม่ตอนที่กดเล่นหรือเปิดหน้าเช็กก่อนขึ้นเวที", "All of it is cleared. The songs of this setlist are prepared again once you press play or open the check before a show"));
            if ui.button(self.t("เตรียมเสียงตอนนี้", "Prepare them now")).clicked() {
                self.cleared = None;
            }
        } else {
            note(ui, self.t("เพลงในคลังและไฟล์ของคุณไม่ถูกลบ ที่แอปล้างเองคือแคชที่ไม่ได้ใช้เกิน 30 วัน ใช้เพลงนั้นอีกเมื่อไรก็เตรียมใหม่ให้", "Songs in your library and your own files stay. Only cache nobody needed for 30 days goes by itself, and it is made again when you use the song"));
        }
        heading(ui, self.t("คลังเพลง", "Library"));
        let l = self.t("เก็บสำเนา stem ที่นำเข้าไว้ในแอป", "Keep copies of imported stems in the app");
        ui.switch(&mut self.st.keep_copies, l);
        let kept: u64 = self.lib.iter().map(|e| e.bytes).sum();
        ui.label(self.tell(msg!("คลังเพลงของคุณ: {n} · {size}", "Your library: {n} · {size}", n = self.lib.len(), size = crate::screen::intake::size(kept))));
        heading(ui, self.t("เริ่มใหม่", "Start over"));
        note(ui, self.t("ลบเซ็ตลิสต์ คลังเพลง การตั้งค่า และแคช แล้วปิดแอป เปิดครั้งหน้าจะเหมือนใช้ครั้งแรก ไฟล์เพลงต้นฉบับที่อยู่นอกแอปไม่ถูกลบ", "Deletes setlists, the library, settings and cache, then closes the app. Next time it opens as it did the first time. Your own files outside the app stay"));
        if ui.add_enabled(!self.heard_now(), Button::new(RichText::new(self.t("รีเซ็ตแอป…", "Reset the app…")).color(deep(RED)))).clicked() {
            let m = self.t("รีเซ็ตแอป? เซ็ตลิสต์ เพลงในคลัง และการตั้งค่าทั้งหมดจะหาย เอาคืนไม่ได้ แล้วแอปจะปิด", "Reset the app? All setlists, songs in the library and settings are lost for good, and the app closes");
            self.confirm = Some((m.into(), Confirm::ResetApp));
        }
    }
}
