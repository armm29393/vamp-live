//! The window for one song, and the page for a click or pad without a recording.
use super::*;

/// A song's own click sound, or the one for every song (`all`), whose name is shown as well.
fn own_click(ui: &mut Ui, id: &str, v: &mut Option<usize>, app: &str, all: usize) {
    let name = |k: usize| CLICK_SOUNDS[k.min(CLICK_SOUNDS.len() - 1)];
    let app = format!("{app} ({})", name(all));
    ComboBox::from_id_salt(id).width(170.0).height(320.0).selected_text(v.map_or(app.as_str(), name)).show_ui(ui, |ui| {
        ui.selectable_value(v, None, app.as_str());
        for (k, n) in clicks_by_name() {
            ui.selectable_value(v, Some(k), n);
        }
    });
}
const METERS: [(u8, u8); 10] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (7, 4), (6, 8), (7, 8), (9, 8), (12, 8)];

impl App {
    pub(super) fn song_window(&mut self, ctx: &Context) {
        let Some(id) = self.song_win else { return };
        let Some(i) = self.set.songs.iter().position(|s| s.id == id) else {
            self.song_win = None;
            return;
        };
        let mut open = true;
        let bare = self.set.songs[i].is_bare();
        let name = if self.set.songs[i].title.trim().is_empty() { self.set.songs[i].bare_name().into() } else { self.set.songs[i].title.clone() };
        self.window(ctx, &name, "song", 620.0).open(&mut open).show(ctx, |ui| {
            ScrollArea::vertical().auto_shrink([false, true]).max_height(600.0).show(ui, |ui| {
                if !bare {
                    return self.song_body(ui, i);
                }
                // the same short page it was made with; everything else is one press away
                let mut s = self.set.songs[i].clone();
                self.bare_page(ui, &mut s, self.playing() && i == self.cur);
                if s != self.set.songs[i] {
                    self.set.songs[i] = s;
                }
                ui.add_space(6.0);
                let more = self.t("ตัวเลือกทั้งหมด", "All options");
                CollapsingHeader::new(more).id_salt("all").open(self.show_clicks.then_some(true)).show(ui, |ui| self.song_body(ui, i));
            });
        });
        if !open {
            if bare {
                self.set.songs[i].name_bare();
            }
            self.song_win = None;
        }
    }
    /// Making a song from the app's own click and pad: one short page and one button.
    pub(super) fn bare_window(&mut self, ctx: &Context) {
        let Some(mut s) = self.bare.take() else { return };
        let (mut open, mut add) = (true, false);
        self.window(ctx, self.t("เพิ่มคลิก / แพด", "Add a click / pad"), "bare", 480.0).resizable(false).open(&mut open).show(ctx, |ui| {
            self.bare_page(ui, &mut s, false);
            ui.add_space(12.0);
            let b = Button::new(RichText::new(self.t("เพิ่มในเซ็ตลิสต์", "Add to setlist")).font(bold(15.0)).color(Color32::WHITE)).fill(Color32::from_rgb(0x2b, 0x7d, 0x4f));
            add = ui.add_enabled_ui(s.click || s.pad_on, |ui| ui.add_sized([ui.available_width(), 42.0], b).clicked()).inner;
        });
        if open {
            self.bare = Some(s);
        } else {
            self.page_taps.clear();
        }
        if add {
            self.add_bare();
        }
    }
    /// Name, click, pad and length. `live`: it is playing right now, so its place must be kept.
    fn bare_page(&mut self, ui: &mut Ui, s: &mut Song, live: bool) {
        let l = [
            self.t("ชื่อ", "Name"),
            self.t("คลิก", "Click"),
            self.t("แพด", "Pad"),
            self.t("เล่นไปเรื่อย ๆ จนกว่าจะกดหยุด", "Keep going until stopped"),
            self.t("จำนวนห้อง", "Bars"),
            self.t("เคาะจังหวะ", "Tap tempo"),
            self.t("คีย์", "Key"),
            self.t("เสียง", "Sound"),
            self.t("ตามแอป", "App default"),
        ];
        let all = self.st.click_sound;
        let was = (s.click, s.click_bars, s.tempos[0]);
        ui.horizontal(|ui| {
            ui.label(l[0]);
            let hint = s.bare_name();
            typed(ui, &mut s.title, 260.0, hint, 1);
        });
        ui.add_space(8.0);
        ui.switch(&mut s.click, l[1]);
        if s.click {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let o = s.tempos[0].bpm;
                let range = if live { (o / 4.0).max(20.0)..=(o * 4.0).min(300.0) } else { 20.0..=300.0 };
                let mut bpm = s.bpm;
                if ui.button(" – ").clicked() {
                    bpm = bpm.ceil() - 1.0;
                }
                if let Some(v) = late(ui, ("page bpm", s.id), s.bpm, range.clone(), 2, " BPM") {
                    bpm = v;
                }
                if ui.button(" + ").clicked() {
                    bpm = bpm.floor() + 1.0;
                }
                let t = &mut s.tempos[0];
                ComboBox::from_id_salt("page meter").width(60.0).selected_text(format!("{}/{}", t.num, t.den)).show_ui(ui, |ui| {
                    for (n, d) in METERS {
                        if ui.selectable_label((t.num, t.den) == (n, d), format!("{n}/{d}")).clicked() {
                            (t.num, t.den) = (n, d);
                        }
                    }
                });
                if ui.button(l[5]).clicked() {
                    if let Some(gap) = tapped(&mut self.page_taps) {
                        // in eighth-note time every tap is an eighth
                        bpm = tap_bpm(if t.den == 8 { gap * 2.0 } else { gap });
                    }
                }
                if bpm != s.bpm {
                    s.bpm = bpm.clamp(*range.start(), *range.end());
                    if !live {
                        s.tempos[0].bpm = s.bpm;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(l[7]);
                own_click(ui, "page click", &mut s.click_sound, l[8], all);
            });
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let mut forever = s.click_bars == 0;
                if ui.switch(&mut forever, l[3]).changed() {
                    s.click_bars = if forever { 0 } else { CLICK_BARS };
                }
                if !forever {
                    ui.label(l[4]);
                    count(ui, &mut s.click_bars, 1..=999);
                }
            });
        }
        ui.add_space(8.0);
        ui.switch(&mut s.pad_on, l[2]);
        if s.pad_on {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(l[6]);
                let now = s.pad_key.unwrap_or(if s.minor { (s.key + 3) % 12 } else { s.key }) % 12;
                ComboBox::from_id_salt("page key").width(60.0).selected_text(KEYS[now as usize]).show_ui(ui, |ui| {
                    for (k, n) in KEYS.iter().enumerate() {
                        if ui.selectable_label(k == now as usize, *n).clicked() {
                            // nothing is recorded in a key here, so the song simply is in it
                            (s.key, s.key_orig, s.minor, s.pad_key) = (k as u8, k as u8, false, None);
                        }
                    }
                });
                ui.label(l[7]);
                ComboBox::from_id_salt("page pad").selected_text(s.pad_sound.map(|p| PAD_SOUNDS[p.min(3)]).unwrap_or(l[8])).show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.pad_sound, None, l[8]);
                    for (k, n) in PAD_SOUNDS.iter().enumerate() {
                        ui.selectable_value(&mut s.pad_sound, Some(k), *n);
                    }
                });
            });
        }
        if was != (s.click, s.click_bars, s.tempos[0]) {
            s.fit_bare();
        }
    }
    fn song_body(&mut self, ui: &mut Ui, i: usize) {
        let locked = self.playing() && i == self.cur && !self.set.songs[i].tracks.is_empty();
        let now = if i == self.cur { self.now() } else { 0.0 };
        let (id, busy) = (self.set.songs[i].id, self.busy.contains(&"click"));
        macro_rules! t {
            ($a:expr, $b:expr) => {
                self.t($a, $b)
            };
        }
        let (a, b) = (t!("ชื่อเพลง", "Title"), t!("ศิลปิน", "Artist"));
        ui.horizontal(|ui| {
            let s = &mut self.set.songs[i];
            ui.label(a);
            typed(ui, &mut s.title, 210.0, "", 1);
            ui.label(b);
            typed(ui, &mut s.artist, 170.0, "", 1);
        });
        ui.horizontal(|ui| {
            let (q, _) = ui.allocate_exact_size(vec2(96.0, 48.0), Sense::hover());
            song_cover(ui, q, &self.set.songs[i], Color32::WHITE);
            if ui.button(t!("เลือกรูปปก…", "Choose a cover…")).clicked() {
                self.ask(Pick::Cover(Some(id)));
            }
            if self.set.songs[i].cover.is_some() && ui.button(t!("เอารูปออก", "Take it off")).clicked() {
                self.set.songs[i].cover = None;
            }
            let tip = self.t("ได้ไฟล์เดียวที่มี stem ท่อน คิว และมิกซ์ครบ เอาไปเปิดใน Vamp Live เครื่องอื่นได้", "One file with the stems, sections, cues and mix, to open in Vamp Live on another computer");
            if ui.button(self.t("ส่งออกเพลงนี้…", "Export this song…")).on_hover_text(tip).clicked() {
                self.send_song(self.set.songs[i].clone());
            }
        });
        // the stems are at the very bottom, where nobody would see it
        let bad = self.wants(&self.set.songs[i]).iter().filter(|w| self.failed.contains_key(w)).count();
        let mut to_stems = false;
        if bad > 0 {
            ui.horizontal(|ui| {
                ui.colored_label(deep(RED), self.tell(msg!("มี {n} ไฟล์ที่เปิดไม่ได้", "{n} file won't open" | "{n} files won't open"; n = bad)));
                to_stems = ui.button(t!("ไปที่ stem", "Go to the stems")).clicked();
            });
        }
        heading(ui, t!("คีย์และเทมโป", "Key and tempo"));
        self.tempo_key(ui, i, locked);
        let l = [
            t!("คีย์ของไฟล์ต้นฉบับ", "Key of the recording"),
            t!("ไมเนอร์", "Minor"),
            t!("เทมโปของไฟล์ต้นฉบับ", "Tempo of the recording"),
            t!("เวลา", "Time"),
            t!("เริ่มห้องแรกที่ (วินาที)", "First bar at (seconds)"),
            t!("+ เปลี่ยนเทมโปหรือเวลาที่หัวอ่าน", "+ Tempo or meter change at playhead"),
            t!("หาจังหวะจากแทร็กคลิก", "Find it from the click track"),
        ];
        let mut find = false;
        ui.add_enabled_ui(!locked, |ui| {
            let s = &mut self.set.songs[i];
            ui.horizontal(|ui| {
                ui.label(l[0]);
                let was = s.key_orig;
                ComboBox::from_id_salt("ko").width(60.0).selected_text(key_name(s.key_orig, s.minor)).show_ui(ui, |ui| {
                    for k in 0..12 {
                        ui.selectable_value(&mut s.key_orig, k, key_name(k, s.minor));
                    }
                });
                if was != s.key_orig {
                    // naming the recording's key must not change how it sounds
                    s.key = (s.key + 12 + s.key_orig - was) % 12;
                }
                ui.switch(&mut s.minor, l[1]);
            });
            let mut del = None;
            for k in 0..s.tempos.len() {
                ui.horizontal(|ui| {
                    ui.label(if k == 0 { l[2].to_string() } else { format!("  @ {}", clock(s.tempos[k].time)) });
                    let r = s.bpm / s.tempos[0].bpm;
                    if let Some(v) = late(ui, ("tb", k), s.tempos[k].bpm, 20.0..=300.0, 3, " BPM") {
                        s.tempos[k].bpm = v;
                        if k == 0 {
                            s.bpm = if (r - 1.0).abs() < 1e-9 { v } else { v * r };
                        }
                    }
                    ui.label(l[3]);
                    let t = &mut s.tempos[k];
                    ComboBox::from_id_salt(("ts", k)).width(60.0).selected_text(format!("{}/{}", t.num, t.den)).show_ui(ui, |ui| {
                        for (n, d) in METERS {
                            if ui.selectable_label((t.num, t.den) == (n, d), format!("{n}/{d}")).clicked() {
                                (t.num, t.den) = (n, d);
                            }
                        }
                    });
                    if k == 0 {
                        ui.label(l[4]);
                        if let Some(v) = late(ui, "t0", s.tempos[0].time, 0.0..=60.0, 3, "") {
                            s.tempos[0].time = v;
                        }
                    } else if ui.button("×").clicked() {
                        del = Some(k);
                    }
                });
            }
            if let Some(k) = del {
                s.tempos.remove(k);
            }
            ui.horizontal(|ui| {
                find = ui.add_enabled(!busy, Button::new(l[6])).clicked();
                if ui.button(l[5]).clicked() {
                    let (e, off) = s.locate(now);
                    if let Some(at) = s.sections.get(e).map(|x| s.snap_bar(x.start + off)) {
                        if s.tempos.iter().all(|t| (t.time - at).abs() > 0.05) && at > 0.05 && at < s.duration - 0.05 {
                            let t = s.tempo_at(at);
                            s.tempos.push(Tempo { time: at, ..t });
                            s.tempos.sort_by(|a, b| a.time.total_cmp(&b.time));
                        }
                    }
                }
            });
        });
        if find {
            self.find_click(id);
        }

        heading(ui, t!("คลิกและเสียงไกด์", "Click and voice guide"));
        let l = [t!("เสียงบอกชื่อท่อน", "Announce sections"), t!("ไกด์ที่มากับเพลง", "The song's own guide")];
        if std::mem::take(&mut self.show_clicks) {
            ui.scroll_to_cursor(Some(Align::Center));
        }
        ui.horizontal(|ui| self.which_click(ui, i));
        let s = &mut self.set.songs[i];
        ui.horizontal(|ui| {
            if let Some(mut on) = s.brought(B_GUIDE) {
                if ui.switch(&mut on, l[1]).changed() {
                    s.let_in(B_GUIDE, on);
                }
            }
            ui.switch(&mut s.voice_guide, l[0]);
        });
        if s.click {
            let bare = s.tracks.is_empty();
            self.click_beats(ui, i);
            if bare {
                self.click_length(ui, i);
            }
        }
        heading(ui, t!("แพด", "Pad"));
        let l = [
            t!("เปิดแพดพร้อมเพลงนี้", "Start the pad with this song"),
            t!("เฉพาะช่วงต้นและท้ายเพลง", "Only at the start and end"),
            t!("เล่นแพดต่อไปเพลงถัดไป", "Keep the pad into the next song"),
            t!("เสียง", "Sound"),
            t!("คีย์", "Key"),
            t!("ตามแอป", "App default"),
            t!("ตามเพลง", "Song key||the pad follows the song"),
        ];
        let s = &mut self.set.songs[i];
        ui.horizontal_wrapped(|ui| {
            ui.switch(&mut s.pad_on, l[0]);
            ui.add_enabled(s.pad_on, Check::new(&mut s.pad_intro_outro, l[1]));
            ui.switch(&mut s.continue_pad, l[2]);
        });
        ui.horizontal(|ui| {
            ui.label(l[3]);
            ComboBox::from_id_salt("ps").selected_text(s.pad_sound.map(|p| PAD_SOUNDS[p.min(3)]).unwrap_or(l[5])).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.pad_sound, None, l[5]);
                for (k, n) in PAD_SOUNDS.iter().enumerate() {
                    ui.selectable_value(&mut s.pad_sound, Some(k), *n);
                }
            });
            ui.label(l[4]);
            ComboBox::from_id_salt("pk").selected_text(s.pad_key.map(|p| KEYS[p as usize % 12]).unwrap_or(l[6])).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.pad_key, None, l[6]);
                for (k, n) in KEYS.iter().enumerate() {
                    ui.selectable_value(&mut s.pad_key, Some(k as u8), *n);
                }
            });
        });
        heading(ui, t!("จุดเริ่ม จุดจบ และการเปลี่ยนเพลง", "Start, end and transition"));
        let l = [
            t!("เริ่มที่หัวอ่าน", "Start at playhead"),
            t!("จบที่หัวอ่าน", "End at playhead"),
            t!("เริ่ม", "Start"),
            t!("จบ", "End"),
            t!("เฟดออก 5 วินาทีเมื่อจบ", "5 second fade at the end"),
            t!("เมื่อจบเพลง", "After this song"),
            t!("ส่งไทม์โค้ด เริ่มที่ (วินาที)", "Send timecode, starting at (seconds)"),
        ];
        let lang = self.st.lang;
        // the ones that were drawn on the waveform
        let s = &self.set.songs[i];
        let fades = [(false, t!("เฟดเข้า", "Fade in")), (true, t!("เฟดออก", "Fade out"))].into_iter().filter(|f| s.fade(f.0) > 0.0 && !(f.0 && s.end_fade));
        let fades = fades.map(|(o, n)| format!("{n} {}", self.fade_text(s, o, s.fade(o)))).collect::<Vec<_>>().join(" · ");
        let s = &mut self.set.songs[i];
        ui.horizontal(|ui| {
            let k = s.ratio();
            for (p, n, set) in [(&mut s.start_point, l[2], l[0]), (&mut s.end_point, l[3], l[1])] {
                match *p {
                    Some(v) => {
                        ui.label(format!("{n} {}", clock(v * k)));
                        if ui.button("×").clicked() {
                            *p = None;
                        }
                    }
                    None => {
                        if ui.add_enabled(now > 0.0, Button::new(set)).clicked() {
                            *p = Some(now);
                        }
                    }
                }
            }
            if let (Some(a), Some(b)) = (s.start_point, s.end_point) {
                if b <= a + 0.1 {
                    s.end_point = None;
                }
            }
            if ui.switch(&mut s.end_fade, l[4]).changed() {
                s.fade_out = 0.0;
            }
        });
        if !fades.is_empty() {
            note(ui, &fades);
        }
        ui.horizontal(|ui| {
            ui.label(l[5]);
            ComboBox::from_id_salt("tr").width(230.0).selected_text(lang.words(s.transition.words())).show_ui(ui, |ui| {
                for t in TRANSITIONS {
                    ui.selectable_value(&mut s.transition, t, lang.words(t.words()));
                }
            });
        });
        ui.horizontal(|ui| {
            ui.switch(&mut s.smpte, l[6]);
            if let Some(v) = late(ui, "sm", s.smpte_start, 0.0..=86399.0, 2, "") {
                s.smpte_start = v;
            }
        });
        heading(ui, t!("เวอร์ชันที่บันทึกไว้", "Saved versions"));
        note(ui, t!("เก็บคีย์ เทมโป การเรียงท่อน คิว และมิกซ์ ไว้สลับใช้ได้หลายแบบ", "Keep several versions of key, tempo, map, cues and mix"));
        let l = [t!("บันทึกเป็นเวอร์ชันใหม่", "Save as new version"), t!("ใช้", "Use"), t!("บันทึกทับ", "Overwrite")];
        self.arrangements(ui, i, l, locked);
        // last, as a song has many of them and they are hardly touched once it is in: key, tempo and click change from show to show
        self.song_files(ui, i, locked, to_stems);

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let l = if self.set.songs[i].lib == 0 { self.t("บันทึกลงคลังเพลง", "Save to library") } else { self.t("อัปเดตในคลังเพลง", "Update in library") };
            let tip = self.t("เก็บเพลงนี้พร้อมท่อน คิว และมิกซ์ ไว้ใช้ในเซ็ตลิสต์อื่น", "Keeps the song with its sections, cues and mix for other setlists");
            if ui.button(l).on_hover_text(tip).clicked() {
                self.keep_song(i);
            }
            if ui.button(self.t("ทำสำเนาเพลงนี้", "Duplicate this song")).clicked() {
                let mut s = self.set.songs[i].clone();
                s.id = new_id();
                s.color += 1;
                self.set.songs.insert(i + 1, s);
                if self.cur > i {
                    self.cur += 1;
                }
                self.pending = None;
            }
            if ui.add_enabled(!locked, Button::new(RichText::new(self.t("เอาออกจากเซ็ตลิสต์", "Remove from setlist")).color(deep(RED)))).clicked() {
                let m = self.t("เอาเพลงนี้ออกจากเซ็ตลิสต์?", "Remove this song from the setlist?");
                self.confirm = Some((m.into(), Confirm::RemoveSong(id)));
            }
        });
    }
    /// The files a song is made of. `here` brings them into sight.
    fn song_files(&mut self, ui: &mut Ui, i: usize, locked: bool, here: bool) {
        let id = self.set.songs[i].id;
        if here {
            // the heading leaves some room above itself
            ui.scroll_to_cursor(Some(Align::Min));
        }
        heading(ui, self.t("Stem", "Stem"));
        ui.horizontal(|ui| {
            if ui.add_enabled(!locked, Button::new(self.t("+ เพิ่ม stem…", "+ Add stems…"))).clicked() {
                self.ask(Pick::TracksFor(id));
            }
            note(ui, self.t("หรือลากไฟล์มาวางตอนหน้าต่างนี้เปิดอยู่", "Or drop files while this window is open"));
        });
        let (mut del, mut up) = (None, None);
        let bad: Vec<bool> = self.wants(&self.set.songs[i]).iter().map(|w| self.failed.contains_key(w)).collect();
        Grid::new("tracks").num_columns(5).striped(true).show(ui, |ui| {
            for k in 0..self.set.songs[i].tracks.len() {
                let look = crate::library::kit::look_of(&self.set.songs[i].tracks[k], &self.st.types, self.st.lang);
                let (q, _) = ui.allocate_exact_size(vec2(26.0, 30.0), Sense::hover());
                crate::library::kit::badge(ui.painter(), q.center(), 12.0, &look);
                self.track_type(ui, i, k, 136.0);
                let t = &mut self.set.songs[i].tracks[k];
                let r = typed(ui, &mut t.name, 170.0, "", 1);
                if bad.get(k) == Some(&true) {
                    ui.painter().rect_stroke(r.rect, 3.0, stroke(1.5, RED), StrokeKind::Outside);
                }
                r.on_hover_text(t.path.file_name().unwrap_or_default().to_string_lossy());
                let tid = t.id;
                if ui.add_enabled(!locked, Button::new(self.t("เปลี่ยนไฟล์…", "Replace…"))).clicked() {
                    self.ask(Pick::Swap(id, tid));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!locked && k > 0, Button::new("↑")).on_hover_text(self.t("เลื่อนขึ้น", "Move up")).clicked() {
                        up = Some(k);
                    }
                    if ui.add_enabled(!locked, Button::new("×")).on_hover_text(self.t("เอา stem นี้ออก", "Remove this stem")).clicked() {
                        del = Some(k);
                    }
                });
                ui.end_row();
            }
        });
        let s = &mut self.set.songs[i];
        if let Some(k) = up {
            s.tracks.swap(k, k - 1);
        }
        if let Some(k) = del {
            let t = s.tracks.remove(k);
            s.autos.iter_mut().for_each(|c| c.items.retain(|x| x.0 != Target::Track(t.id) && x.0 != Target::TrackMute(t.id)));
        }
    }
    /// The click that came with the song, or the app's own: turning one on turns the other off, as two would blur the beat.
    pub fn which_click(&mut self, ui: &mut Ui, i: usize) {
        let l = [self.t("คลิกที่มากับเพลง", "The song's own click"), self.t("คลิกของแอป", "Built-in click")];
        let Some(s) = self.set.songs.get_mut(i) else { return };
        if let Some(mut on) = s.brought(B_CLICK) {
            if ui.switch(&mut on, l[0]).changed() {
                s.let_in(B_CLICK, on);
                s.click &= !on;
            }
        }
        if ui.switch(&mut s.click, l[1]).changed() && s.click {
            s.let_in(B_CLICK, false);
        }
    }
    /// The click's volume and gain, for every song.
    pub fn click_loudness(&mut self, ui: &mut Ui) {
        let l = [self.t("ความดังคลิก", "Click volume"), self.t("เร่งคลิก (Gain)", "Click gain")];
        let tip = self.t("ใช้เมื่อดันความดังสุดแล้วยังเบาไป", "For when the volume is all the way up and still too quiet");
        ui.spacing_mut().slider_width = 130.0;
        Grid::new("click loudness").num_columns(2).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            ui.label(l[0]);
            let mut v = self.bus_mix(B_CLICK).vol * 100.0;
            ui.horizontal(|ui| {
                let slid = ui.add(Slider::new(&mut v, 0.0..=100.0).show_value(false)).changed();
                if number(ui, &mut v, 0.0..=100.0, 0, 1.0, "").changed() || slid {
                    self.set_value(Target::Bus(B_CLICK), v / 100.0);
                }
            });
            ui.end_row();
            ui.label(l[1]).on_hover_text(tip);
            ui.horizontal(|ui| {
                ui.add(Slider::new(&mut self.st.click_gain, 0.0..=CLICK_GAIN).show_value(false)).on_hover_text(tip);
                number(ui, &mut self.st.click_gain, 0.0..=CLICK_GAIN, 0, 0.1, " dB");
            });
            ui.end_row();
        });
    }
    /// Which beats the click plays and how loud, for every kind of meter the song has.
    pub fn click_beats(&mut self, ui: &mut Ui, i: usize) {
        let l = [
            self.t("จังหวะ 1", "Beat 1"),
            self.t("จังหวะ", "Beat"),
            self.t("จังหวะที่เหลือ", "Other beats"),
            self.t("เขบ็ต 1 ชั้น", "Eighths"),
            self.t("เขบ็ต 2 ชั้น", "Sixteenths"),
            self.t("เฉพาะ 1", "Only 1"),
        ];
        let lead = [
            self.t("นับเข้าก่อนเพลง", "Count in first"),
            self.t("ไม่นับ", "Off||no count-in"),
            self.t("1 ห้อง", "1 bar"),
            self.t("2 ห้อง", "2 bars"),
            self.t("นับด้วยท่อน Count Off ของเพลงอยู่แล้ว", "This song has its own Count Off"),
        ];
        let sound = [self.t("เสียงคลิกของเพลงนี้", "Click sound of this song"), self.t("ตามแอป", "App default")];
        let all = self.st.click_sound;
        let Some(s) = self.set.songs.get_mut(i) else { return };
        ui.horizontal(|ui| {
            ui.label(sound[0]);
            own_click(ui, "song click", &mut s.click_sound, sound[1], all);
        });
        if !s.tracks.is_empty() {
            let own = s.sections.first().is_some_and(|x| x.kind == Kind::CountOff);
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding = vec2(9.0, 5.0);
                ui.label(lead[0]);
                if own {
                    note(ui, lead[4]);
                } else {
                    for n in 0..3u8 {
                        ui.selectable_value(&mut s.lead_bars, n, lead[1 + n as usize]);
                    }
                }
            });
        }
        for eighths in [false, true] {
            let Some(t) = s.tempos.iter().find(|t| (t.den == 8) == eighths).copied() else { continue };
            let (v, off) = if eighths { (&mut s.click_vols_8, &mut s.click_off_8) } else { (&mut s.click_vols, &mut s.click_off) };
            // a muted one is shown as silent, and moving it lets it be heard
            let mut now = heard(v, off);
            let join = |from: usize, step: usize, by: &str| (from..=t.num as usize).step_by(step).map(|n| n.to_string()).collect::<Vec<_>>().join(by);
            let all = join(1, 1, "-");
            // (name, volumes)
            let quick = if eighths {
                let few = if t.threes() { join(1, 3, " · ") } else { l[5].into() };
                [(all, [1.0, 0.8, 0.6, 0.0]), (few, [1.0, 0.8, 0.0, 0.0]), (format!("+ {}", l[4]), [1.0, 0.8, 0.6, 0.4])]
            } else {
                [(all, [1.0, 0.8, 0.0, 0.0]), (format!("+ {}", l[3]), [1.0, 0.8, 0.6, 0.0]), (format!("+ {}", l[4]), [1.0, 0.8, 0.6, 0.4])]
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding = vec2(9.0, 5.0);
                ui.label(RichText::new(format!("{}/{}", t.num, t.den)).font(bold(14.0)));
                for (n, set) in quick {
                    // these choose which beats are heard; an accent that was turned off stays off
                    let on = (1..4).all(|k| (now[k] > 0.0) == (set[k] > 0.0));
                    if ui.selectable_label(on, n).clicked() && !on {
                        *v = [if no_accent(&now) { v[0] } else { set[0] }, set[1], set[2], set[3]];
                        off[1..].fill(false);
                        now = heard(v, off);
                    }
                }
            });
            let names = if eighths {
                [l[0].into(), format!("{} {}", l[1], join(if no_accent(&now) { 1 } else { 4 }, 3, " · ")), l[2].to_string(), l[4].into()]
            } else {
                [l[0].into(), l[2].into(), l[3].into(), l[4].to_string()]
            };
            Grid::new(("beats", eighths)).num_columns(2).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                for (k, n) in names.into_iter().enumerate() {
                    if k == 1 && eighths && !t.threes() {
                        continue;
                    }
                    ui.label(n);
                    let mut p = now[k] * 100.0;
                    ui.spacing_mut().slider_width = 130.0;
                    ui.horizontal(|ui| {
                        let slid = ui.add(Slider::new(&mut p, 0.0..=100.0).show_value(false)).changed();
                        if number(ui, &mut p, 0.0..=100.0, 0, 1.0, "").changed() || slid {
                            (v[k], off[k]) = (p / 100.0, false);
                        }
                    });
                    ui.end_row();
                }
            });
        }
    }
    fn click_length(&mut self, ui: &mut Ui, i: usize) {
        let l = [self.t("เล่นไปเรื่อย ๆ", "Keep going"), self.t("จำนวนห้อง", "Bars")];
        let s = &mut self.set.songs[i];
        ui.horizontal(|ui| {
            let mut forever = s.click_bars == 0;
            let was = (s.click_bars, s.tempos[0]);
            if ui.switch(&mut forever, l[0]).changed() {
                s.click_bars = if forever { 0 } else { CLICK_BARS };
            }
            if !forever {
                ui.label(l[1]);
                count(ui, &mut s.click_bars, 1..=999);
            }
            let bars = if s.click_bars == 0 { 4 } else { s.click_bars };
            let d = bars as f64 * s.tempos[0].bar_secs();
            // one section of whole bars, rebuilt when its length or meter changes
            if was.0 != s.click_bars || (s.sections.len() == 1 && (s.duration - d).abs() > 1e-6) {
                s.duration = d;
                s.sections.truncate(1);
                if let Some(x) = s.sections.first_mut() {
                    x.start = 0.0;
                    x.end = d;
                    x.infinite = s.click_bars == 0;
                }
                s.default_sections = s.sections.clone();
            }
        });
    }
    fn arrangements(&mut self, ui: &mut Ui, i: usize, l: [&str; 3], locked: bool) {
        let s = &mut self.set.songs[i];
        let mut del = None;
        for k in 0..s.arrangements.len() {
            ui.horizontal(|ui| {
                typed(ui, &mut s.arrangements[k].name, 200.0, "", 1);
                note(ui, &format!("{} · {:.0} BPM", key_name(s.arrangements[k].key, s.minor), s.arrangements[k].bpm));
                if ui.add_enabled(!locked, Button::new(l[1])).clicked() {
                    s.use_version(k);
                }
                if ui.button(l[2]).clicked() {
                    s.arrangements[k] = s.version(s.arrangements[k].name.clone());
                }
                if ui.button("×").clicked() {
                    del = Some(k);
                }
            });
        }
        if let Some(k) = del {
            s.arrangements.remove(k);
        }
        if ui.button(l[0]).clicked() {
            let n = format!("Version {}", s.arrangements.len() + 1);
            s.arrangements.push(s.version(n));
        }
    }
}
