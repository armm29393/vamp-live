//! What lies around the middle in both skins: the bar on top, the keys for playing, the songs, the pad and the row below.
use super::*;

/// The height of the bar on top, with the line under it.
pub const BAR: f32 = 35.0;
/// The keys in it touch each other. What the tour lights around one of them stays off the next.
const NARROWER: Vec2 = vec2(4.0, 0.0);

/// The name of a section over its place: a shorter one where the full one doesn't fit, and none where that doesn't either.
/// The answer is how wide it is.
pub fn part_label(p: &Painter, q: Rect, y: f32, full: String, x: &crate::model::Section, on: bool, ink: Color32) -> Option<f32> {
    let font = if on { bold(13.0) } else { plain(13.0) };
    let room = q.width() - 9.0;
    let l = [Some(full), x.brief()].into_iter().flatten().find(|l| wide(p, l, font.clone()) <= room * 1.12).unwrap_or_else(|| x.abbr());
    let w = wide(p, &l, font.clone());
    if w > room * 1.12 + 3.0 {
        return None;
    }
    fit(p, pos2(q.left() + 6.0, y), Align2::LEFT_CENTER, &l, font, ink, room.max(8.0) + 2.0);
    Some(w)
}
impl App {
    /// The name of the setlist on the left; on the right the check, the metronome, editing, the settings, the sound device and the stage.
    pub(super) fn top_bar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r.with_min_y(r.bottom() - 1.0), 0.0, c(0x2b));
        let y = r.center().y - 0.5;
        let edit = self.edit != Edit::Off;
        let mut x = r.right() - 7.0;
        let mut place = |w: f32| {
            x -= w;
            Rect::from_min_max(pos2(x, r.top() + 3.0), pos2(x + w, r.bottom() - 4.0))
        };
        let room = |l: &str| wide(&p, l, plain(13.0)).min(210.0) + 20.0;
        if self.stage {
            let l = self.t("ค้างไว้เพื่อปลดล็อก", "Hold to unlock");
            let q = place(room(l) + 6.0);
            let (b, k) = self.held_down(ui, q, l);
            p.rect_filled(q, 3.0, c(if b.hovered() { 0x2b } else { 0x20 }));
            p.rect_filled(Rect::from_min_size(q.min, vec2(q.width() * k, q.height())), 3.0, mix(c(0x20), LOOP, 0.45));
            fit(&p, q.center(), Align2::CENTER_CENTER, l, plain(13.0), deep(LOOP), q.width() - 8.0);
        } else {
            let l = self.t("ขึ้นเวที", "Go on stage");
            let q = place(room(l));
            spot(ui, Spot::Stage, q.shrink2(NARROWER));
            if word(ui, q, Id::new("to stage"), l, 13.0, say(), None, true).clicked() {
                self.go_on_stage();
            }
        }
        // where the sound comes out, which is in the settings
        let (n, col) = if self.audio.silent() { (self.t("ไม่มีลำโพง", "No output").to_string(), RED) } else { (self.audio.name.clone(), if self.away().is_some() { RED } else { PLAY }) };
        let q = place(wide(&p, &n, plain(13.0)).min(200.0) + 32.0);
        let free = !self.stage;
        if word(ui, q.with_min_x(q.left() + 20.0), Id::new("sound device"), &n, 13.0, less(), None, free).on_hover_text(&n).clicked() {
            (self.settings_win, self.tab) = (true, Tab::Outputs);
        }
        p.circle_filled(pos2(q.left() + 15.0, y), 3.0, deep(col));
        if !self.stage {
            let l = self.t("ตั้งค่า", "Settings");
            if word(ui, place(room(l)), Id::new("key settings"), l, 13.0, if self.settings_win { strong() } else { less() }, self.settings_win.then(|| c(0x26)), true).clicked() {
                self.settings_win = !self.settings_win;
            }
            let l = if edit { self.t("เสร็จ", "Done") } else { self.t("แก้ไข", "Edit") };
            let q = place(room(l));
            spot(ui, Spot::Edit, q.shrink2(NARROWER));
            if word(ui, q, Id::new("key edit"), l, 13.0, if edit { picked().1 } else { less() }, edit.then(|| picked().0), true).clicked() {
                self.edit = if edit { Edit::Off } else { Edit::Sections };
            }
        }
        if edit {
            let l = self.t("คืนท่อนเดิมทั้งเพลง", "Reset all sections");
            let id = self.song().map(|s| s.id);
            if word(ui, place(room(l)), Id::new("reset map"), l, 13.0, less(), None, id.is_some()).clicked() {
                let m = self.t("ยกเลิกการเรียงท่อนทั้งหมดของเพลงนี้?", "Undo every section change in this song?");
                self.confirm = id.map(|id| (m.into(), Confirm::ResetMap(id)));
            }
            let l = self.t("เลิกทำ", "Undo");
            if word(ui, place(room(l)), Id::new("key undo"), l, 13.0, less(), None, self.can_undo()).clicked() {
                self.undo(true);
            }
        } else {
            // one press away, on stage as well; it blinks on the beat and says how fast it goes
            let on = self.metro_on();
            let l = self.t("เมโทรนอม", "Metronome");
            let l = if on { format!("{l} {}", self.st.metro.bpm) } else { l.to_string() };
            let back = if on { Some(mix(lit(PLAY, 0.18).0, PLAY, 0.45 * self.levels.get(&9010).copied().unwrap_or(0.0))) } else { self.metro_win.then(|| c(0x26)) };
            let free = !self.playing();
            let mut e = word(ui, place(room(&l)), Id::new("key metronome"), &l, 13.0, if on { lit(PLAY, 0.2).1 } else { less() }, back, free);
            if !free {
                e = e.on_hover_text(self.t("หยุดเพลงก่อน จึงจะเปิดเมโทรนอมได้", "Stop the song to open the metronome"));
            }
            if e.clicked() {
                (self.metro_win, self.metro_front) = (true, self.metro_win);
            }
            if !self.stage {
                let l = self.t("เช็กก่อนขึ้นเวที", "Before the show");
                let q = place(room(l) + 18.0);
                spot(ui, Spot::Check, q.shrink2(NARROWER));
                let w = self.verdict();
                let mut e = word(ui, q.with_min_x(q.left() + 16.0), Id::new("key check"), l, 13.0, if self.check_win { strong() } else { less() }, None, true);
                mark(&p, w, pos2(q.left() + 13.0, y), 6.0);
                if !self.check_win {
                    e = e.on_hover_ui(|ui| self.check_tip(ui));
                }
                if e.clicked() {
                    self.check_win = !self.check_win;
                }
            }
        }
        // the setlist's name opens what can be done with setlists
        let left = r.left() + 14.0;
        let room = x - left - 16.0;
        let w = wide(&p, &self.set.title, bold(14.0)).min((room - 60.0).max(80.0)).min(300.0);
        let q = Rect::from_min_max(pos2(left - 7.0, r.top() + 3.0), pos2(left + w + 20.0, r.bottom() - 4.0));
        let e = ui.interact(q, Id::new("key setlists"), if self.stage { Sense::hover() } else { Sense::click() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, free, self.t("เซ็ตลิสต์", "Setlists")));
        let ink = if e.hovered() && free { strong() } else { say() };
        let end = line(&p, pos2(left, y), Align2::LEFT_CENTER, &self.set.title, bold(14.0), ink, w + 2.0).right();
        let mut from = end + 12.0;
        if free {
            let m = pos2(end + 9.0, y + 1.0);
            p.add(Shape::line(vec![m + vec2(-3.5, -2.0), m + vec2(0.0, 2.0), m + vec2(3.5, -2.0)], stroke(1.2, if e.hovered() { strong() } else { least() })));
            from += 12.0;
        }
        if e.has_focus() {
            p.rect_stroke(q, 3.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        self.list_menu(&e);
        let total: f64 = self.set.songs.iter().map(|s| s.map_len() * s.ratio()).sum();
        let l = format!("{}  {}", self.tell(msg!("{n} เพลง", "{n} song" | "{n} songs"; n = self.set.songs.len())), clock(total));
        if x - from > 90.0 {
            from = line(&p, pos2(from, y), Align2::LEFT_CENTER, &l, plain(13.0), less(), x - from - 10.0).right();
        }
        // where the card about a new device may lie on stage
        ui.data_mut(|d| d.insert_temp(Id::new("bar room"), (from, x)));
    }

    /// Back to the start, play, round again and fade out. `l` are their places.
    pub(super) fn play_keys(&mut self, ui: &mut Ui, l: [Rect; 4], size: f32) {
        let some = !self.set.songs.is_empty();
        let (on, again) = (self.playing(), self.asked_again());
        let sure = |a: Action| (again == Some(a)).then(|| lit(LOOP, 0.4));
        let [first, play, loop_, fade] = l;
        spot(ui, Spot::Play, play);
        spot(ui, Spot::Loop, loop_);
        if cap(ui, first, Id::new("rtz"), self.t("กลับต้นเพลง", "Return to start"), On::Pic(Icon::Rtz, size * 0.62), c(0xc4), sure(Action::Rtz), some).clicked() {
            self.act(Action::Rtz);
        }
        // while songs are still getting ready the key is grey and shows how far they are. A press on it says why
        let due = self.due().filter(|_| !on && some);
        let (i, l, ink) = match due {
            Some(d) => (Icon::Play, self.due_text(d), c(0x5c)),
            None if on => (Icon::Pause, self.t("หยุด", "Pause").into(), deep(PLAY)),
            None => (Icon::Play, self.t("เล่น", "Play").into(), deep(PLAY)),
        };
        let state = sure(Action::PlayPause).or(on.then(|| lit(PLAY, 0.24)));
        if cap(ui, play, Id::new("key play"), &l, On::Pic(i, size), ink, state, some).clicked() {
            self.act(Action::PlayPause);
        }
        if let Some(d) = due.filter(|_| self.cleared.is_none()) {
            let bar = Rect::from_min_max(pos2(play.left() + 10.0, play.bottom() - 9.0), pos2(play.right() - 10.0, play.bottom() - 6.0));
            ui.painter().rect_filled(bar, 1.0, c(0x12));
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * d.part, 3.0)), 1.0, less());
        }
        // a click or a pad goes on by itself, so there is nothing to press
        let endless = self.song().is_some_and(|s| s.endless());
        let looping = self.audio.sh.looping.load(Relaxed);
        let l = if endless { self.t("คลิก/แพดวนเองจนกว่าจะกดหยุด", "A click or pad goes on until you stop it") } else { self.t("วนท่อนนี้จนกว่าจะกดอีกที", "Loop this section until pressed again") };
        if cap(ui, loop_, Id::new("key loop"), l, On::Pic(Icon::Loop, size * 0.72), c(0xc4), (looping > 0 && !endless).then(|| lit(LOOP, 0.24)), some && !endless).clicked() {
            self.act(if looping == 1 { Action::Loop } else { Action::Infinite });
        }
        let fading = self.audio.sh.fading.load(Relaxed);
        if cap(ui, fade, Id::new("key fade"), self.t("เฟดออก", "Fade out"), On::Pic(Icon::Fade, size * 0.62), c(0xc4), fading.then(|| lit(LOOP, 0.24)), on).clicked() {
            self.act(Action::Fade);
        }
    }
    /// How fast, in which key and in how many beats: the texts, for whoever shows them.
    pub(super) fn tempo_texts(&self) -> Option<[String; 3]> {
        let s = self.song()?;
        let t = s.tempo_at(s.sections.get(self.elem()).map_or(0.0, |x| x.start));
        let bpm = t.bpm / s.ratio();
        let bpm = if (bpm - bpm.round()).abs() < 0.05 { format!("{bpm:.0}") } else { format!("{bpm:.1}") };
        Some([key_name(s.key, s.minor).to_string(), bpm, format!("{}/{}", t.num, t.den)])
    }
    /// The three of them are one key, which opens what they can be changed with.
    pub(super) fn tempo_key_area(&mut self, ui: &mut Ui, r: Rect) -> Response {
        let some = self.song().is_some() && !self.stage;
        let e = ui.interact(r, Id::new("key tempo"), if some { Sense::click() } else { Sense::hover() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, some, self.t("เทมโปและคีย์", "Tempo and key")));
        self.tempo_popup(ui, &e);
        e
    }
    /// How much of a flash is left since the last beat.
    pub(super) fn beat_flash(&mut self) -> f32 {
        let beat = self.audio.sh.beat.load(Relaxed) as f32;
        let fresh = self.level(9000, 0.0);
        let last = self.levels.insert(9001, beat).unwrap_or(0.0);
        if last != beat { self.level(9000, 1.0) } else { fresh }
    }
    pub(super) fn tempo_wells(&mut self, ui: &mut Ui, r: Rect, w: [f32; 3]) {
        let e = self.tempo_key_area(ui, r);
        let flash = self.beat_flash();
        let p = ui.painter();
        let texts = self.tempo_texts();
        let mut x = r.left();
        for (k, w) in w.into_iter().enumerate() {
            let q = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
            x += w + 4.0;
            well(p, q);
            if e.hovered() && !self.stage {
                p.rect_filled(q, 2.0, veil(8));
            }
            let Some(t) = &texts else { continue };
            if k == 1 {
                let n = p.layout_no_wrap(t[1].clone(), plain(14.5), say()).size().x;
                let u = p.layout_no_wrap("BPM".into(), plain(11.0), less()).size().x;
                let x = q.center().x - (n + u + 6.0) / 2.0;
                p.text(pos2(x, q.center().y), Align2::LEFT_CENTER, &t[1], plain(14.5), say());
                p.text(pos2(x + n + 6.0, q.center().y + 1.0), Align2::LEFT_CENTER, "BPM", plain(11.0), less());
                if self.st.vu_metronome && self.playing() {
                    let col = if self.audio.sh.accent.load(Relaxed) { deep(PLAY) } else { less() };
                    p.rect_filled(q.with_min_y(q.bottom() - 2.0), 0.0, mix(c(0x12), col, flash));
                }
            } else {
                p.text(q.center(), Align2::CENTER_CENTER, &t[k], plain(14.5), say());
            }
        }
        if e.has_focus() {
            p.rect_stroke(r.expand(1.0), 2.0, stroke(1.5, strong()), StrokeKind::Outside);
        }
    }
    /// How far the song has come, and how long it still goes on.
    pub(super) fn times(&self, p: &Painter, r: Rect, size: f32, h: Option<&Here>) {
        let Some(h) = h else { return };
        let (len, k) = (h.s.map_len(), h.s.ratio());
        let y = r.center().y;
        p.text(pos2(r.left(), y), Align2::LEFT_CENTER, clock(h.t * k), plain(size), say());
        // one that goes round until it is stopped has no end to count down to
        if h.s.endless() {
            return;
        }
        let q = p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, clock((len - h.t) * k), plain(size), less());
        line(p, pos2(q.left() - 7.0, y + size * 0.14), Align2::RIGHT_CENTER, self.t("เหลือ", "left"), plain(12.5), less(), 70.0);
    }

    /// The songs, one to a row. While editing they are dragged into another order.
    pub(super) fn song_list(&mut self, ui: &mut Ui, r: Rect, row: f32) {
        let edit = self.edit != Edit::Off;
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt("songs"));
        inner.set_clip_rect(r.intersect(ui.clip_rect()));
        spot(ui, Spot::Songs, r.with_max_y(r.top() + row * self.set.songs.len() as f32));
        let focus = self.pending.unwrap_or(self.cur);
        let jump = ui.data(|d| d.get_temp::<usize>(Id::new("tile_at"))) != Some(focus);
        let look = self.look_at.take();
        let mut moved = None;
        ScrollArea::vertical().id_salt("songs").auto_shrink(false).show(&mut inner, |ui| {
            let n = self.set.songs.len();
            let add = if self.stage { 0.0 } else { 40.0 };
            let (a, _) = ui.allocate_exact_size(vec2(r.width(), row * n as f32 + add), Sense::hover());
            for i in 0..n {
                let q = Rect::from_min_size(a.min + vec2(0.0, row * i as f32), vec2(r.width(), row));
                if (jump && i == focus) || look == Some(i) {
                    ui.scroll_to_rect(q.expand2(vec2(0.0, row)), None);
                    ui.data_mut(|d| d.insert_temp(Id::new("tile_at"), focus));
                }
                if ui.is_rect_visible(q) {
                    self.song_row(ui, q, i, edit, a.top(), &mut moved);
                }
            }
            if !self.stage {
                let l = self.t("เพิ่มเพลง", "Add song");
                let q = Rect::from_min_size(a.min + vec2(0.0, row * n as f32), vec2(r.width(), add));
                spot(ui, Spot::Add, q);
                let e = ui.interact(q, Id::new("add song"), Sense::click());
                e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Add song"));
                let ink = if e.hovered() { say() } else { less() };
                icon(ui.painter(), Icon::Plus, pos2(q.left() + 17.0, q.center().y), 5.0, ink);
                line(ui.painter(), pos2(q.left() + 34.0, q.center().y), Align2::LEFT_CENTER, l, plain(14.0), ink, q.width() - 40.0);
                if e.has_focus() {
                    ui.painter().rect_stroke(q.shrink(1.0), 2.0, stroke(1.5, strong()), StrokeKind::Inside);
                }
                Popup::menu(&e).show(|ui| self.add_menu(ui));
            }
        });
        if let Some((from, to)) = moved {
            self.move_song(from, to);
        }
    }
    pub(super) fn move_song(&mut self, from: usize, to: usize) {
        let Some(id) = self.set.songs.get(self.cur).map(|s| s.id) else { return };
        self.new_step();
        let s = self.set.songs.remove(from);
        self.set.songs.insert(to.min(self.set.songs.len()), s);
        self.cur = self.set.songs.iter().position(|s| s.id == id).unwrap_or(0);
        self.pending = None;
    }
    /// Asks before a song leaves the setlist. The one that plays stays.
    pub(super) fn drop_song(&mut self, i: usize) {
        if i == self.cur && self.playing() {
            let m = self.t("หยุดเพลงก่อนจึงจะลบได้", "Stop the song before removing it");
            return self.say(m);
        }
        let Some((id, song)) = self.set.songs.get(i).map(|s| (s.id, s.title.clone())) else { return };
        self.confirm = Some((self.tell(msg!("เอาเพลงนี้ออกจากเซ็ตลิสต์ “{song}”?", "Remove from the setlist: “{song}”?", song)), Confirm::RemoveSong(id)));
    }
    fn song_row(&mut self, ui: &mut Ui, r: Rect, i: usize, edit: bool, top: f32, moved: &mut Option<(usize, usize)>) {
        let s = self.set.songs[i].clone();
        let (cur, wait) = (i == self.cur, self.pending == Some(i));
        let e = ui.interact(r, Id::new(("tile", s.id)), if edit { Sense::click_and_drag() } else { Sense::click() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &s.title));
        let p = ui.painter().clone();
        let back = if cur { Some(c(0x2b)) } else if wait { Some(c(0x20)) } else { e.hovered().then(|| c(0x1e)) };
        if let Some(b) = back {
            p.rect_filled(r, 0.0, b);
        }
        p.rect_filled(r.with_min_y(r.bottom() - 1.0), 0.0, c(0x13));
        let hover = ui.rect_contains_pointer(r);
        let (y1, y2) = (r.center().y - r.height() * 0.17, r.center().y + r.height() * 0.21);
        let big = r.height() > 50.0;
        if edit {
            for d in [-2.5, 2.5] {
                p.line_segment([pos2(r.left() + 13.0, y1 + d), pos2(r.left() + 23.0, y1 + d)], stroke(1.2, least()));
            }
        } else if cur && self.playing() {
            sign(&p, Icon::Play, pos2(r.left() + 18.0, y1), 5.0, deep(PLAY));
        } else {
            p.text(pos2(r.left() + 18.0, y1), Align2::CENTER_CENTER, i + 1, plain(13.0), least());
        }
        let x = r.left() + 34.0;
        let ends = if wait { 78.0 } else if edit { 62.0 } else { 34.0 };
        let ink = if cur { c(0xe6) } else if wait { say() } else { c(0xb4) };
        let font = if cur { bold(if big { 15.0 } else { 14.5 }) } else { plain(if big { 15.0 } else { 14.5 }) };
        line(&p, pos2(x, y1), Align2::LEFT_CENTER, &s.title, font, ink, r.right() - x - ends);
        let (have, of, bad) = self.load_state(&s);
        let small = |t: &str, col: Color32| line(&p, pos2(x, y2), Align2::LEFT_CENTER, t, plain(12.0), col, r.right() - x - ends);
        if let Some(b) = &bad {
            small(self.t("มีไฟล์ที่เปิดไม่ได้", "Some files won't open"), deep(RED));
            e.clone().on_hover_text(self.tell(b.clone()));
        } else if have < of {
            small(self.wait_text(), less());
            p.rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 2.0), vec2(r.width() * have as f32 / of as f32, 2.0)), 0.0, less());
        } else {
            for (t, d) in [(key_name(s.key, s.minor).to_string(), 0.0), (format!("{:.0}", s.bpm), 32.0), (clock(s.map_len() * s.ratio()), 66.0)] {
                // the key for going there may need the room
                if wait && x + d + 30.0 > r.right() - 74.0 {
                    continue;
                }
                p.text(pos2(x + d, y2), Align2::LEFT_CENTER, t, plain(12.0), less());
            }
        }
        if e.has_focus() {
            p.rect_stroke(r.shrink(1.0), 2.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if e.clicked() && !edit {
            self.pick_song(i);
        }
        if edit {
            self.song_drag(ui, &e, r, i, top, moved);
            let q = Rect::from_min_max(pos2(r.right() - 30.0, r.top()), r.max);
            let b = ui.interact(q, Id::new(("more", s.id)), Sense::click());
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Remove"));
            let (m, col) = (q.center(), if b.hovered() || b.has_focus() { deep(MUTE) } else { less() });
            for k in [-1.0, 1.0] {
                p.line_segment([m + vec2(-4.0, -4.0 * k), m + vec2(4.0, 4.0 * k)], stroke(1.4, col));
            }
            if b.clicked() {
                self.drop_song(i);
            }
        }
        if wait {
            let q = Rect::from_min_max(pos2(r.right() - 74.0, r.top() + 8.0), r.max - vec2(8.0, 9.0));
            return self.go_key(ui, q);
        }
        // how it leads to the next one, and what can be set about it
        let m = pos2(r.right() - if edit { 44.0 } else { 17.0 }, y1);
        let q = Rect::from_center_size(m, vec2(30.0, 26.0));
        let b = ui.interact(q, Id::new(("tr", s.id)), if self.stage { Sense::hover() } else { Sense::click() });
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s.transition.name()));
        let on = s.transition.runs_on();
        trans_icon(&p, s.transition, m, if b.hovered() && !self.stage { strong() } else if on { deep(PLAY) } else { least() });
        let b = b.on_hover_text(self.trans_text(s.transition));
        if !self.stage {
            self.trans_menu(&b, i);
            if (hover || cur) && !edit {
                let m = pos2(m.x, y2 + 1.0);
                let b = ui.interact(Rect::from_center_size(m, vec2(30.0, 24.0)), Id::new(("more", s.id)), Sense::click());
                b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Song settings"));
                icon(&p, Icon::Dots, m, 8.0, if b.hovered() { strong() } else { least() });
                if b.on_hover_text(self.t("ตั้งค่าเพลงนี้", "Song settings")).clicked() {
                    self.song_win = Some(s.id);
                }
            }
        }
    }
    /// A row held by hand: a line shows where it would go.
    fn song_drag(&mut self, ui: &Ui, e: &Response, r: Rect, i: usize, top: f32, moved: &mut Option<(usize, usize)>) {
        let key = Id::new("tile_to");
        if let Some(m) = e.interact_pointer_pos().filter(|_| e.dragged()) {
            // the gap nearest to the hand
            let gap = (((m.y - top) / r.height()).round().max(0.0) as usize).min(self.set.songs.len());
            let y = top + gap as f32 * r.height();
            ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), y - 1.0), pos2(r.right(), y + 2.0)), 0.0, say());
            ui.data_mut(|d| d.insert_temp(key, if gap > i { gap - 1 } else { gap }));
        }
        if e.drag_stopped() {
            *moved = ui.data(|d| d.get_temp::<usize>(key)).filter(|to| *to != i).map(|to| (i, to));
        }
    }

    /// The sections as keys over the whole song in `r`, with their names in its upper part. Pressed while the song plays, one waits for its
    /// turn, and pressed again it doesn't; `me` is the one that is up.
    pub(super) fn parts(&mut self, ui: &mut Ui, r: Rect, names: f32, h: &Here, me: usize, ink: impl Fn(usize, bool) -> Color32) {
        let k = r.width() as f64 / h.s.map_len().max(0.01);
        spot(ui, Spot::Sections, r);
        let asked = self.audio.sh.enq.load(Relaxed);
        let edit = self.edit != Edit::Off;
        let p = ui.painter().with_clip_rect(r);
        let (mut t0, mut held) = (0.0, None);
        for (i, x) in h.s.sections.iter().enumerate() {
            let q = Rect::from_min_max(pos2(r.left() + (t0 * k) as f32, r.top()), pos2(r.left() + ((t0 + x.len()) * k) as f32, r.bottom()));
            t0 += x.len();
            let full = self.part_name(&h.s, i);
            let e = ui.interact(q, Id::new(("part", x.id)), if edit { Sense::click_and_drag() } else { Sense::click() });
            e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &full));
            let soon = !edit && asked == i as i32;
            let now = i == me || soon;
            if e.hovered() && !now {
                p.rect_filled(q, 0.0, veil(9));
            }
            let w = part_label(&p, q, r.top() + names / 2.0, full, x, now, ink(i, now));
            if w.is_some_and(|w| x.infinite && q.width() - w > 34.0) {
                icon(&p, Icon::Infinite, pos2(q.right() - 13.0, r.top() + names / 2.0), 6.0, deep(LOOP));
            }
            if soon || e.has_focus() {
                p.rect_stroke(q, 0.0, stroke(1.5, if soon { c(0x9c) } else { strong() }), StrokeKind::Inside);
            }
            if e.clicked() {
                if edit {
                    // chosen again, the whole of it is in sight again
                    self.cut_view = None;
                    self.choose(i);
                } else {
                    self.pick_section(i);
                }
            }
            if let Some(m) = e.interact_pointer_pos().filter(|_| edit && e.dragged()) {
                held = Some((i, m, false));
            } else if edit && e.drag_stopped() {
                held = Some((i, e.interact_pointer_pos().unwrap_or(q.center()), true));
            }
        }
        // a section in the hand: where it would go, and which one it is
        let Some((i, m, done)) = held else { return };
        let mids: Vec<f32> = (0..h.s.sections.len()).map(|j| r.left() + ((h.s.section_start(j) + h.s.sections[j].len() / 2.0) * k) as f32).collect();
        let to = mids.iter().position(|x| m.x < *x).unwrap_or(mids.len());
        let x = r.left() + (h.s.section_start(to) * k) as f32;
        let x = x.clamp(r.left() + 1.5, r.right() - 1.5);
        p.rect_filled(Rect::from_x_y_ranges(x - 1.5..=x + 1.5, r.y_range()), 0.0, say());
        tag(&p, pos2(m.x, r.center().y), &self.part_name(&h.s, i), r);
        // left of itself or right of itself is where it is already
        if done && to != i && to != i + 1 {
            self.move_section(i, if to > i { to - 1 } else { to });
        }
    }

    /// The pad's keys as a small piano.
    pub(super) fn piano(&mut self, ui: &mut Ui, r: Rect) {
        let some = self.song().is_some();
        let now = self.song().map_or(99, |s| s.pad_key.unwrap_or(if s.minor { (s.key + 3) % 12 } else { s.key }));
        let on = self.audio.sh.pad_on.load(Relaxed);
        let w = r.width() / 7.0;
        let white = [0u8, 2, 4, 5, 7, 9, 11].into_iter().enumerate().map(|(i, k)| (k, at(r.min, i as f32 * w, 0.0, w - 1.0, r.height()), true));
        let black = [(1u8, 0.0), (3, 1.0), (6, 3.0), (8, 4.0), (10, 5.0)].into_iter().map(|(k, i)| (k, at(r.min, (i + 0.68) * w, 0.0, w * 0.62, r.height() * 0.61), false));
        for (k, q, pale) in white.chain(black).collect::<Vec<_>>() {
            let e = ui.interact(q, Id::new(("pad", k)), if some { Sense::click() } else { Sense::hover() });
            e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, some, KEYS[k as usize]));
            let p = ui.painter();
            let base = if pale { c(0x2b) } else { c(0x10) };
            let (fill, ink) = if k == now { if on { lit(PLAY, 0.38) } else { picked() } } else { (if e.hovered() { mix(base, strong(), 0.06) } else { base }, if pale { c(0x8a) } else { c(0x6b) }) };
            let round = CornerRadius { nw: 0, ne: 0, sw: 3, se: 3 };
            if !pale {
                p.rect_filled(q.expand(1.0), round, c(0x1a));
            }
            p.rect_filled(q, round, fill);
            p.text(pos2(q.center().x, q.bottom() - 11.0), Align2::CENTER_CENTER, KEYS[k as usize], plain(if pale { 12.0 } else { 10.5 }), ink);
            if e.has_focus() {
                p.rect_stroke(q, round, stroke(1.5, strong()), StrokeKind::Inside);
            }
            if e.clicked() {
                if on && k == now {
                    self.act(Action::Pad);
                } else {
                    self.pad_key(k);
                }
            }
        }
    }
    /// Below the mixer: which rows it shows, and what is out of the ordinary. The answer is where it ends.
    pub(super) fn views(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let p = ui.painter().clone();
        let mut x = r.left();
        let mut tab = |ui: &mut Ui, l: &'static str, id: &'static str, on: bool, gap: f32| {
            let w = wide(&p, l, plain(13.0)) + 20.0;
            let q = Rect::from_min_size(pos2(x + gap, r.top()), vec2(w, r.height()));
            x = q.right();
            let e = ui.interact(q, Id::new(id), Sense::click());
            e.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, l));
            if on {
                ui.painter().rect_filled(q, 2.0, c(0x2b));
            }
            line(ui.painter(), q.center(), Align2::CENTER_CENTER, l, plain(13.0), if on || e.hovered() { say() } else { less() }, w);
            if e.has_focus() {
                ui.painter().rect_stroke(q, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
            }
            e.clicked()
        };
        if self.edit != Edit::Off {
            for (i, (m, l, id)) in [
                (Edit::Sections, self.t("ท่อนเพลง", "Sections"), "tab sections"),
                (Edit::Midi, self.t("คิว MIDI", "MIDI cues"), "tab midi"),
                (Edit::Voice, self.t("เสียงบอกคิว", "Voice cues"), "tab voice"),
                (Edit::Auto, self.t("ออโตเมชัน", "Automation"), "tab auto"),
            ].into_iter().enumerate() {
                if tab(ui, l, id, self.edit == m, if i == 0 { 0.0 } else { 2.0 }) {
                    self.edit = m;
                }
            }
            if self.edit != Edit::Auto {
                return x;
            }
        }
        let gap = if self.edit == Edit::Off { 0.0 } else { 18.0 };
        for (m, l, id, gap) in [(MixView::Buses, self.t("กลุ่ม", "Groups"), "groups", gap), (MixView::Tracks, self.t("ทุกแทร็ก", "All tracks"), "tracks", 2.0)] {
            if tab(ui, l, id, self.mix == m, gap) {
                self.mix = m;
            }
        }
        if self.edit != Edit::Off {
            return x;
        }
        if self.mix == MixView::Tracks && !self.stage {
            for (on, l, id, gap) in [(false, self.t("ระดับเสียง", "Volume"), "volumes", 18.0), (true, self.t("แพน", "Pan"), "pans", 2.0)] {
                if tab(ui, l, id, self.pans == on, gap) {
                    self.pans = on;
                }
            }
        }
        // only when there is something to say
        if self.st.midi_mute || self.song().is_some_and(|s| !s.midi.is_empty()) {
            let l = self.t("ปิด MIDI", "MUTE MIDI");
            let q = Rect::from_min_size(pos2(x + 18.0, r.top()), vec2(wide(&p, l, plain(13.0)) + 20.0, r.height()));
            if flat(ui, q, Id::new("mute midi"), l, plain(13.0), self.st.midi_mute, lit(MUTE, 0.36), true).clicked() {
                self.act(Action::MuteMidi);
            }
            x = q.right();
        }
        if !self.taken.is_empty() {
            let l = self.t("คืนออโตเมชัน", "Resync");
            let q = Rect::from_min_size(pos2(x + 8.0, r.top()), vec2(wide(&p, l, plain(13.0)) + 20.0, r.height()));
            if flat(ui, q, Id::new("resync"), l, plain(13.0), true, lit(PLAY, 0.24), true).clicked() {
                self.taken.clear();
            }
            x = q.right();
        }
        x
    }
}
