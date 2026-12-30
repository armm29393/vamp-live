//! The row on top: tempo, clock, play and the menus beside them.
use super::*;

impl App {
    pub(super) fn transport(&mut self, ui: &mut Ui, r: Rect) {
        let g = 10.0;
        // on stage the four keys at the end make room for the one that unlocks
        let lock = 150.0;
        let ends = if self.stage { lock + g * 6.0 } else { 74.0 + 58.0 * 3.0 + g * 9.0 };
        let used = 40.0 * 3.0 + 78.0 + 146.0 + 74.0 + ends + 4.0 * 2.0;
        let flex = r.width() - used - g;
        let mut x = r.left();
        let mut next = |w: f32, gap: f32| {
            let c = Rect::from_min_size(pos2(x, r.top()), vec2(w.max(20.0), r.height() - 4.0));
            x += w.max(20.0) + gap;
            c
        };
        let some = !self.set.songs.is_empty();
        if key(ui, next(40.0, 4.0), Icon::Prev, self.t("เพลงก่อนหน้า", "Previous song"), dim(), None, some).clicked() {
            self.act(Action::PrevSong);
        }
        let waiting = self.pending.is_some();
        let l = [self.t("ไปเพลงที่เลือก เมื่อจบท่อนนี้", "Go to the picked song after this section"), self.t("ไปเพลงที่เลือก เมื่อจบห้องนี้", "Go to the picked song after this bar"), self.t("กำลังไป", "Going||to the picked song")][self.go_stage()];
        let r = next(40.0, 4.0);
        spot(ui, Spot::Go, r);
        if key(ui, r, Icon::Select, l, ink(), waiting.then_some(accent()), waiting && self.go_stage() < 2).clicked() {
            self.act(Action::Select);
        }
        if key(ui, next(40.0, g), Icon::Next, self.t("เพลงถัดไป", "Next song"), dim(), None, some).clicked() {
            self.act(Action::NextSong);
        }

        // tempo over meter and key; the line between them flashes on the beat
        let tr = next(78.0, g);
        let resp = ui.allocate_rect(tr, if some && !self.stage { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, self.t("เทมโปและคีย์", "Tempo and key")));
        let beat = self.audio.sh.beat.load(Relaxed);
        let fresh = self.level(9000, 0.0);
        let last = self.levels.insert(9001, beat as f32).unwrap_or(0.0);
        let flash = if last != beat as f32 { self.level(9000, 1.0) } else { fresh };
        let p = ui.painter().clone();
        if resp.hovered() && !self.stage {
            p.rect_filled(tr, 5.0, veil(8));
        }
        let c = tr.center();
        if let Some(s) = self.song() {
            let t = s.tempo_at(s.sections.get(self.elem()).map(|x| x.start).unwrap_or(0.0));
            let bpm = t.bpm / s.ratio();
            let txt = if (bpm - bpm.round()).abs() < 0.05 { format!("{bpm:.0}") } else { format!("{bpm:.1}") };
            line(&p, c - vec2(0.0, 15.0), Align2::CENTER_CENTER, &txt, plain(20.0), ink(), 76.0);
            line(&p, c + vec2(0.0, 15.0), Align2::CENTER_CENTER, &format!("{}/{}  {}", t.num, t.den, key_name(s.key, s.minor)), plain(16.0), ink(), 76.0);
        }
        let on = self.playing();
        let lit = self.st.vu_metronome && on;
        let col = if self.audio.sh.accent.load(Relaxed) { GREEN } else { ink() };
        p.line_segment([c - vec2(26.0, 0.0), c + vec2(26.0, 0.0)], stroke(if lit { 1.0 + 2.0 * flash } else { 1.0 }, if lit { mix(hair(), col, flash) } else { grey(0x55) }));
        if self.show_clicks && self.song_win.is_none() {
            self.show_clicks = false;
            self.tempo_open = true;
        }
        self.tempo_popup(ui, &resp);

        // clock
        let cr = next(146.0, g);
        plate(&p, cr, face(), hair(), 5.0);
        if let Some(s) = self.song() {
            let (now, len, k) = (self.at(), s.map_len(), s.ratio());
            let count = self.audio.sh.counting_in.load(Relaxed);
            let left = clock((len - now) * k);
            let big = if left.len() < 5 { format!("0{left}") } else { left };
            line(&p, cr.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, &big, plain(28.0), if count { deep(ORANGE) } else { ink() }, 140.0);
            let sub = if count { self.t("กำลังนับเข้า", "Counting in").to_string() } else { format!("{} / {}", clock(now * k), clock(len * k)) };
            line(&p, cr.center() + vec2(0.0, 17.0), Align2::CENTER_CENTER, &sub, plain(14.0), dim(), 140.0);
        }

        let again = self.asked_again();
        let pad = self.audio.sh.pad_on.load(Relaxed);
        if key(ui, next(74.0, g), Icon::None, self.t("แพด", "PAD"), GREEN, pad.then_some(GREEN), some).clicked() {
            self.act(Action::Pad);
        }
        if key(ui, next(flex * 0.29, g), Icon::Rtz, self.t("กลับต้นเพลง", "Return to start"), ink(), (again == Some(Action::Rtz)).then_some(ORANGE), some).clicked() {
            self.act(Action::Rtz);
        }
        // while songs are still getting ready the key is grey and shows how far they are. A press on it says why
        let due = self.due().filter(|_| !on && some);
        let (i, l, c) = match due {
            Some(d) => (Icon::Play, self.due_text(d), grey(0x66)),
            None if on => (Icon::Pause, self.t("หยุด", "Pause").into(), GREEN),
            None => (Icon::Play, self.t("เล่น", "Play").into(), GREEN),
        };
        let r = next(flex * 0.42, g);
        spot(ui, Spot::Play, r);
        if key(ui, r, i, &l, c, on.then_some(if again == Some(Action::PlayPause) { ORANGE } else { GREEN }), some).clicked() {
            self.act(Action::PlayPause);
        }
        if let Some(d) = due.filter(|_| self.cleared.is_none()) {
            let bar = Rect::from_min_max(pos2(r.left() + 12.0, r.bottom() - 9.0), pos2(r.right() - 12.0, r.bottom() - 6.0));
            p.rect_filled(bar, 1.5, shade(160));
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * d.part, 3.0)), 1.5, ink());
        }
        let fading = self.audio.sh.fading.load(Relaxed);
        if key(ui, next(flex * 0.29, g), Icon::Fade, self.t("เฟดออก", "Fade out"), ink(), fading.then_some(ORANGE), on).clicked() {
            self.act(Action::Fade);
        }
        if self.stage {
            return self.unlock(ui, next(lock, 0.0));
        }
        let e = key(ui, next(74.0, g), Icon::None, self.t("แก้ไข", "EDIT"), ink(), (self.edit != Edit::Off).then_some(accent()), true);
        spot(ui, Spot::Edit, e.rect);
        Popup::menu(&e).show(|ui| {
            for (m, n) in [
                (Edit::Off, self.t("ปิดโหมดแก้ไข", "Stop editing")),
                (Edit::Setlist, self.t("เรียงและลบเพลงในเซ็ตลิสต์", "Setlist order")),
                (Edit::Sections, self.t("ท่อนเพลง", "Song sections")),
                (Edit::Voice, self.t("เสียงบอกคิว", "Voice cues")),
                (Edit::Auto, self.t("ออโตเมชันมิกเซอร์", "Mixer automation")),
                (Edit::Midi, self.t("คิว MIDI", "MIDI cues")),
            ] {
                if ui.selectable_label(self.edit == m, n).clicked() {
                    self.edit = m;
                }
            }
            ui.separator();
            if ui.button(self.t("ปุ่มลัดและ MIDI ควบคุม…", "Keyboard & MIDI control…")).clicked() {
                self.settings_win = true;
                self.tab = Tab::Mapping;
            }
            ui.separator();
            if ui.button(self.t("เลิกทำ", "Undo")).clicked() {
                self.undo(true);
            }
            if ui.button(self.t("ทำซ้ำ", "Redo")).clicked() {
                self.undo(false);
            }
        });
        let e = key(ui, next(58.0, g), Icon::List, self.t("เซ็ตลิสต์", "Setlists"), ink(), None, true);
        self.list_menu(&e);
        let e = key(ui, next(58.0, g), Icon::Stack, self.t("มุมมอง", "View"), ink(), None, true);
        Popup::menu(&e).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let n = [self.t("เซ็ตลิสต์", "Setlist"), self.t("เวฟฟอร์ม", "Waveform"), self.t("มิกเซอร์", "Mixer")];
            for (i, n) in n.into_iter().enumerate() {
                ui.switch(&mut self.show[i], n);
            }
            ui.separator();
            ui.label(self.t("ความสูงเวฟฟอร์ม", "Waveform height"));
            ui.horizontal(|ui| {
                for (i, n) in [self.t("เตี้ย", "Low"), self.t("กลาง", "Medium"), self.t("สูง", "Tall")].into_iter().enumerate() {
                    ui.selectable_value(&mut self.st.wave_size, i as u8, n);
                }
            });
            let how = if cfg!(target_os = "macos") { self.t("ซูม: กางหรือหุบ 2 นิ้วบนเวฟฟอร์ม หรือ ⌘ + ล้อเมาส์", "Zoom: pinch on the waveform, or ⌘ + mouse wheel") } else { self.t("ซูม: กางหรือหุบ 2 นิ้วบนเวฟฟอร์ม หรือ Ctrl + ล้อเมาส์", "Zoom: pinch on the waveform, or Ctrl + mouse wheel") };
            ui.label(RichText::new(how).size(12.0).color(dim()));
            let l = self.t("แสดงเส้นห้องเพลง", "Show bar lines");
            ui.switch(&mut self.st.grid, l);
            let l = self.t("ลากแล้ว snap เข้าหัวห้อง", "Snap to bar starts when dragging");
            ui.switch(&mut self.st.snap, l);
        });
        if key(ui, next(58.0, 0.0), Icon::Gear, self.t("ตั้งค่า", "Settings"), ink(), self.settings_win.then_some(accent()), true).clicked() {
            self.settings_win = !self.settings_win;
        }
    }
    /// What opens under the tempo: key, tempo and which beats click.
    pub(super) fn tempo_popup(&mut self, ui: &Ui, resp: &Response) {
        if resp.clicked() {
            self.tempo_open = !self.tempo_open;
        }
        // egui remembers a single open menu, so a list inside this one would close it. It is kept open here
        // instead, and while a list is open a press belongs to that list.
        let close = if Popup::is_any_open(ui.ctx()) { PopupCloseBehavior::IgnoreClicks } else { PopupCloseBehavior::CloseOnClickOutside };
        let mut open = self.tempo_open;
        // a song with several meters has more here than a small window can hold
        Popup::menu(&resp)
            .open_bool(&mut open)
            .close_behavior(close)
            .show(|ui| {
                let h = ui.ctx().content_rect().height() - 24.0;
                ScrollArea::vertical().max_height(h).min_scrolled_height(h).show(ui, |ui| self.tempo_menu(ui))
            });
        self.tempo_open = open;
    }
    pub fn add_menu(&mut self, ui: &mut Ui) {
        if ui.button(RichText::new(self.t("คลังเพลงของฉัน…", "My song library…")).font(bold(14.0))).clicked() {
            self.lib_win = true;
            self.load_library();
        }
        ui.separator();
        ui.label(RichText::new(self.t("นำเข้า stem ของคุณ", "Import your own stems")).size(12.0).color(dim()));
        self.import_menu(ui);
        ui.separator();
        self.other_songs(ui);
    }
    /// Songs that need no files.
    pub fn other_songs(&mut self, ui: &mut Ui) {
        if ui.button(self.t("คลิก / แพด… (ไม่ต้องมีไฟล์)", "Click / Pad… (no files needed)")).clicked() {
            self.bare = Some(Song::click_pad());
            self.lib_win = false;
        }
        if ui.button(self.t("เพิ่มเพลงฝึกเล่น 3 เพลง", "Add the 3 practice songs")).clicked() && !self.busy.contains(&"demo") {
            self.make_demo();
        }
    }
    fn tempo_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(250.0);
        let locked = self.playing() && self.song().is_some_and(|s| !s.tracks.is_empty());
        self.tempo_key(ui, self.cur, locked);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.add_sized([110.0, 44.0], Button::new(self.t("เคาะจังหวะ", "Tap tempo"))).clicked() {
                self.tap();
            }
            if let Some(b) = self.tap_bpm {
                ui.label(RichText::new(format!("{b:.0} BPM")).font(bold(18.0)));
                if !locked && ui.button(self.t("ใช้", "Use")).clicked() {
                    if let Some(s) = self.song_mut() {
                        s.bpm = b;
                    }
                }
            }
        });
        // which beats click, within reach while the song plays
        ui.separator();
        let i = self.cur;
        self.which_click(ui, i);
        let Some(s) = self.song() else { return };
        let (on, any) = (s.click, s.has_click());
        if s.brought(B_CLICK) == Some(true) {
            ui.set_max_width(320.0);
            let file = self.t("คลิกที่มากับเพลงเลือกจังหวะไม่ได้ ถ้าจะเลือกจังหวะให้ใช้คลิกของแอป", "The beats of the song's own click can't be chosen. Use the built-in one for that.");
            ui.label(RichText::new(file).size(12.0).color(deep(ORANGE)));
        }
        if any {
            self.click_loudness(ui);
        }
        if on {
            self.click_beats(ui, i);
        }
    }
    /// Key and tempo of a song, also used in the song window.
    pub fn tempo_key(&mut self, ui: &mut Ui, i: usize, locked: bool) {
        if locked {
            ui.label(RichText::new(self.t("หยุดเพลงก่อน จึงจะเปลี่ยนคีย์หรือเทมโปได้", "Stop the song to change its key or tempo")).color(deep(ORANGE)));
        }
        let (tk, tt, back) = (self.t("คีย์", "Key"), self.t("เทมโป", "Tempo"), self.t("ค่าเดิม", "Original"));
        let Some(s) = self.set.songs.get_mut(i) else { return };
        ui.add_enabled_ui(!locked, |ui| {
            ui.horizontal(|ui| {
                ui.label(tk);
                if ui.button(" – ").clicked() {
                    s.key = (s.key + 11) % 12;
                }
                ComboBox::from_id_salt("key").width(60.0).selected_text(key_name(s.key, s.minor)).show_ui(ui, |ui| {
                    for k in 0..12 {
                        ui.selectable_value(&mut s.key, k, key_name(k, s.minor));
                    }
                });
                if ui.button(" + ").clicked() {
                    s.key = (s.key + 1) % 12;
                }
                if s.key != s.key_orig && ui.button(format!("{back} ({})", key_name(s.key_orig, s.minor))).clicked() {
                    s.key = s.key_orig;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tt);
                let o = s.tempos[0].bpm;
                if ui.button(" – ").clicked() {
                    s.bpm = (s.bpm.ceil() - 1.0).max(20.0);
                }
                if let Some(v) = late(ui, ("bpm", s.id), s.bpm, (o / 4.0).max(20.0)..=(o * 4.0).min(300.0), 2, " BPM") {
                    s.bpm = v;
                }
                if ui.button(" + ").clicked() {
                    s.bpm = (s.bpm.floor() + 1.0).min(300.0);
                }
                if (s.bpm - o).abs() > 1e-6 && ui.button(format!("{back} ({o:.1})")).clicked() {
                    s.bpm = o;
                }
            });
        });
    }
}
