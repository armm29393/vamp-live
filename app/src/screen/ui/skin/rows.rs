//! The mixer of the newer skins: each row or bar is its own fader, with the name on it and the level along its edge.
use super::paint::*;
use super::*;

/// What one fader of the mixer is for.
struct Ch {
    vol: (Target, f32),
    mute: (Target, bool),
    solo: bool,
    name: String,
    /// where its level is kept, and what it is now
    lv: (u32, f32),
    /// a track's balance and its place in the song
    pan: Option<(usize, f32)>,
}
/// A row, or a place where the song has neither its own click nor the app's.
enum Row {
    Ch(Ch),
    Missing(usize),
}
/// How far a name at the foot of a bar stands from its edge, and the room it has.
fn foot_edge(w: f32) -> f32 {
    if w < 100.0 { 8.0 } else { 12.0 }
}
fn foot_room(w: f32) -> f32 {
    w - foot_edge(w) - 4.0
}

impl App {
    fn bus_row(&self, b: usize) -> Row {
        let m = self.bus_mix(b);
        Row::Ch(Ch { vol: (Target::Bus(b), m.vol), mute: (Target::BusMute(b), m.mute), solo: m.solo, name: self.st.bus_names[b].clone(), lv: (b as u32, self.meters.buses[b]), pan: None })
    }
    fn rows(&self) -> Vec<Row> {
        let Some(s) = self.song() else { return vec![] };
        let used = self.used_buses();
        let all = self.mix == MixView::Tracks;
        let mut l = vec![];
        for b in [B_CLICK, B_GUIDE] {
            match self.silent(b) {
                Some(true) => l.push(Row::Missing(b)),
                Some(false) => {}
                None if used.contains(&b) => l.push(self.bus_row(b)),
                None => {}
            }
        }
        if all {
            // a click and a guide among them go by the rows above
            l.extend(s.tracks.iter().enumerate().filter(|(_, t)| !t.for_band()).map(|(i, t)| {
                Row::Ch(Ch { vol: (Target::Track(t.id), t.vol), mute: (Target::TrackMute(t.id), t.mute), solo: t.solo, name: t.name.clone(), lv: (100 + i as u32, self.meters.tracks.get(i).copied().unwrap_or(0.0)), pan: Some((i, t.pan)) })
            }));
        } else {
            // the pad has a place of its own
            l.extend(used.into_iter().filter(|b| *b > B_GUIDE && *b != B_PAD).map(|b| self.bus_row(b)));
        }
        l
    }
    fn solo(&mut self, x: &Ch) {
        match x.vol.0 {
            Target::Bus(b) => {
                if let Some(m) = self.bus_mix_mut(b) {
                    m.solo = !m.solo;
                }
            }
            Target::Track(id) => {
                if let Some(t) = self.song_mut().and_then(|s| s.tracks.iter_mut().find(|t| t.id == id)) {
                    t.solo = !t.solo;
                }
            }
            _ => {}
        }
    }
    /// M and S, side by side in `r`.
    fn ms(&mut self, ui: &mut Ui, r: Rect, x: &Ch, font: f32) {
        let id = Id::new(("ch", x.vol.0));
        let (m, how) = self.shown(x.mute.0, x.mute.1 as u8 as f32);
        let w = (r.width() - 3.0) / 2.0;
        let [a, b] = [0.0, w + 3.0].map(|d| Rect::from_min_size(r.min + vec2(d, 0.0), vec2(w, r.height())));
        if flat(ui, a, id.with("m"), "M", bold(font), m > 0.5, lit(if how == Some(ORANGE) { LOOP } else { MUTE }, 0.36), true).clicked() {
            self.set_value(x.mute.0, if m > 0.5 { 0.0 } else { 1.0 });
        }
        if flat(ui, b, id.with("s"), "S", bold(font), x.solo, lit(SOLO, 0.33), true).clicked() {
            self.solo(x);
        }
    }
    /// Is anything else soloed, so that this one is silent?
    fn quiet_row(&self, x: &Ch) -> bool {
        let m = self.shown(x.mute.0, x.mute.1 as u8 as f32).0 > 0.5;
        let Some(s) = self.song() else { return m };
        let any = match x.vol.0 {
            Target::Bus(_) => (0..NBUS).any(|b| self.bus_mix(b).solo),
            _ => s.tracks.iter().any(|t| t.mix().2),
        };
        m || (any && !x.solo)
    }
    /// All of them in rows, two or three beside each other.
    pub(super) fn desk(&mut self, ui: &mut Ui, r: Rect, level: Color32, small: bool) {
        let l = self.rows();
        let n = l.len();
        if n == 0 {
            return;
        }
        let cols = if n > 14 { 3 } else { 2 };
        let rows = n.div_ceil(cols).max(if cols == 3 { 8 } else { 5 });
        let h = (r.height() / rows as f32).floor().clamp(30.0, 62.0);
        let gap = if cols == 3 { 18.0 } else { 24.0 };
        let w = (r.width() - gap * (cols - 1) as f32) / cols as f32;
        let over = h * n.div_ceil(cols) as f32 > r.height() + 1.0;
        let per = n.div_ceil(cols).max(rows.min(n));
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt("desk"));
        inner.set_clip_rect(r.expand(1.0).intersect(ui.clip_rect()));
        ScrollArea::vertical().id_salt("desk").auto_shrink(false).show(&mut inner, |ui| {
            let (a, _) = ui.allocate_exact_size(vec2(r.width(), (h * per as f32).max(r.height() - 1.0)), Sense::hover());
            for (i, x) in l.into_iter().enumerate() {
                let q = at(a.min, (i / per) as f32 * (w + gap), (i % per) as f32 * h, w, h - 6.0);
                if !ui.is_rect_visible(q) {
                    continue;
                }
                match x {
                    Row::Ch(x) => self.row(ui, q, &x, level, small, !over),
                    Row::Missing(b) => self.missing(ui, q, b),
                }
            }
        });
    }
    /// No click (or guide) is on in this song: here it is.
    fn missing(&mut self, ui: &mut Ui, r: Rect, b: usize) {
        let p = ui.painter().clone();
        p.rect_filled(r, 2.0, c(0x16));
        fit(&p, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, &self.st.bus_names[b], plain(14.5), least(), r.width() * 0.4);
        let l = if b == B_CLICK { self.t("เปิดคลิก", "Turn on||the click") } else { self.t("เปิดไกด์", "Turn on||the voice guide") };
        let q = Rect::from_min_max(pos2(r.right() - 110.0, r.top() + 2.0), r.max - vec2(2.0, 2.0));
        if cap(ui, q, Id::new(("missing", b)), l, On::Say(l, 13.0), deep(LOOP), None, true).clicked() {
            self.turn_on(b);
        }
    }
    fn row(&mut self, ui: &mut Ui, r: Rect, x: &Ch, level: Color32, small: bool, swipe: bool) {
        let tall = r.height() > 46.0;
        // the click and the guide have no balance, but stand in one column with tracks that do
        let side = if tall { 91.0 } else if small && self.mix == MixView::Tracks { 55.0 } else { 71.0 };
        let f = Rect::from_min_max(r.min, pos2(r.right() - side - 3.0, r.bottom()));
        self.ms(ui, Rect::from_min_max(pos2(r.right() - side, r.top()), r.max), x, if tall { 13.0 } else { 11.5 });
        let lv = self.level(x.lv.0, x.lv.1);
        let pans = x.pan.filter(|_| self.pans && !self.stage && self.edit == Edit::Off);
        let off = self.quiet_row(x);
        let ink = if off { least() } else { say() };
        let (v, mark) = self.shown(x.vol.0, x.vol.1);
        let id = Id::new(("ch", x.vol.0));
        let (e, to) = match pans {
            Some((_, v)) => slide(ui, f, Id::new(("pan", id)), v, &format!("Pan {}", x.name), Way::Middle, false),
            None => slide(ui, f, id, v, &x.name, Way::Side, swipe),
        };
        let p = ui.painter().with_clip_rect(f.intersect(ui.clip_rect()));
        p.rect_filled(f, 2.0, c(0x11));
        let kept = mark == Some(ORANGE);
        let fill = if kept { mix(c(0x1c), LOOP, 0.16) } else if off { c(0x1c) } else { c(0x26) };
        let place = |v: f32| f.left() + f.width() * v;
        match pans {
            Some((_, v)) => {
                let (m, u) = (f.center().x, place(0.5 + v / 2.0));
                p.rect_filled(Rect::from_x_y_ranges(m.min(u)..=m.max(u), f.y_range()), 0.0, fill);
                p.rect_filled(Rect::from_x_y_ranges(m - 0.5..=m + 0.5, f.y_range()), 0.0, c(0x4a));
                p.rect_filled(Rect::from_x_y_ranges(u.clamp(f.left() + 1.5, f.right() - 1.5) - 1.5..=u.clamp(f.left() + 1.5, f.right() - 1.5) + 1.5, f.y_range()), 0.0, c(0xbd));
            }
            None => {
                let u = place(v).clamp(f.left() + 1.5, f.right() - 1.5);
                p.rect_filled(Rect::from_x_y_ranges(f.left()..=u, f.y_range()), 2.0, fill);
                if lv > 1e-3 && !off {
                    p.rect_filled(Rect::from_min_max(pos2(f.left(), f.bottom() - 3.0), pos2(f.left() + (u - f.left()) * reach(lv), f.bottom())), 0.0, if lv >= 0.99 { RED } else { level });
                }
                let col = match mark {
                    Some(ORANGE) => LOOP,
                    Some(GREEN) => PLAY,
                    Some(_) => MUTE,
                    None => c(if off { 0x5c } else { 0xbd }),
                };
                p.rect_filled(Rect::from_x_y_ranges(u - 1.5..=u + 1.5, f.y_range()), 0.0, col);
            }
        }
        p.line_segment([f.left_top() + vec2(1.0, 0.5), f.right_top() + vec2(-1.0, 0.5)], stroke(1.0, c(0x08)));
        let tell = |v: f32| if v.abs() < 0.01 { String::new() } else { format!("{}{:.0}", if v < 0.0 { "L" } else { "R" }, v.abs() * 100.0) };
        let note = if kept { self.t("จำไว้", "Stored").to_string() } else if e.dragged() && pans.is_none() { format!("{:.0}", v * 100.0) } else { x.pan.filter(|_| !self.stage).map_or(String::new(), |p| tell(p.1)) };
        let far = if kept || self.shown(x.mute.0, 0.0).1 == Some(ORANGE) { 26.0 } else { 9.0 };
        let right = if note.is_empty() { 0.0 } else { line(&p, pos2(f.right() - far, f.center().y), Align2::RIGHT_CENTER, &note, plain(12.0), less(), 60.0).width() + 8.0 };
        fit(&p, pos2(f.left() + 12.0, f.center().y - 1.0), Align2::LEFT_CENTER, &x.name, plain(if tall { 16.0 } else { 14.0 }), ink, f.width() - 24.0 - right);
        if e.has_focus() {
            p.rect_stroke(f, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if let Some(v) = to {
            match pans {
                Some((i, _)) => {
                    if let Some(t) = self.song_mut().and_then(|s| s.tracks.get_mut(i)) {
                        t.pan = v;
                    }
                }
                None => self.set_value(x.vol.0, v),
            }
        }
        self.forget_key(ui, pos2(f.right() - 14.0, f.center().y), &[x.vol.0, x.mute.0]);
    }
    /// The groups as upright bars beside each other.
    pub(super) fn upright(&mut self, ui: &mut Ui, r: Rect, gap: f32) {
        let l = self.rows();
        if l.is_empty() {
            return;
        }
        let w = ((r.width() + gap) / l.len() as f32 - gap).clamp(58.0, 160.0);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt("upright"));
        ScrollArea::horizontal().id_salt("upright").auto_shrink(false).show(&mut inner, |ui| {
            let (a, _) = ui.allocate_exact_size(vec2((w + gap) * l.len() as f32 - gap, r.height() - 1.0), Sense::hover());
            // the names keep one size among them; only one that can't be read otherwise is smaller
            let p = ui.painter().clone();
            let size = l.iter().filter_map(|x| if let Row::Ch(x) = x { Some(foot_size(&p, &x.name, 14.5, foot_room(w))) } else { None }).fold(14.5, f32::min).max(12.5);
            for (i, x) in l.into_iter().enumerate() {
                let q = at(a.min, i as f32 * (w + gap), 0.0, w, a.height());
                if !ui.is_rect_visible(q) {
                    continue;
                }
                match x {
                    Row::Ch(x) => self.bar(ui, q, &x, size),
                    Row::Missing(b) => {
                        let l = if b == B_CLICK { self.t("เปิดคลิก", "Turn on||the click") } else { self.t("เปิดไกด์", "Turn on||the voice guide") };
                        ui.painter().rect_filled(q.with_max_y(q.bottom() - 42.0), 2.0, c(0x14));
                        fit(ui.painter(), pos2(q.center().x, q.bottom() - 58.0), Align2::CENTER_CENTER, &self.st.bus_names[b], plain(14.5), least(), q.width() - 8.0);
                        if cap(ui, q.with_min_y(q.bottom() - 38.0), Id::new(("missing", b)), l, On::Say(l, 13.0), deep(LOOP), None, true).clicked() {
                            self.turn_on(b);
                        }
                    }
                }
            }
        });
    }
    fn bar(&mut self, ui: &mut Ui, r: Rect, x: &Ch, size: f32) {
        let f = r.with_max_y(r.bottom() - 42.0);
        self.ms(ui, r.with_min_y(r.bottom() - 38.0), x, 13.0);
        let lv = self.level(x.lv.0, x.lv.1);
        let off = self.quiet_row(x);
        let (v, mark) = self.shown(x.vol.0, x.vol.1);
        let (e, to) = slide(ui, f, Id::new(("ch", x.vol.0)), v, &x.name, Way::Up, true);
        let p = ui.painter().with_clip_rect(f.intersect(ui.clip_rect()));
        p.rect_filled(f, 2.0, c(0x11));
        let y = (f.bottom() - f.height() * v).clamp(f.top() + 1.5, f.bottom() - 1.5);
        p.rect_filled(f.with_min_y(y), 2.0, c(if off { 0x17 } else { 0x20 }));
        if lv > 1e-3 && !off {
            p.rect_filled(Rect::from_min_max(pos2(f.left(), f.bottom() - (f.bottom() - y) * reach(lv)), pos2(f.left() + 4.0, f.bottom())), 0.0, if lv >= 0.99 { RED } else { c(0x8b) });
        }
        let col = match mark {
            Some(ORANGE) => LOOP,
            Some(GREEN) => PLAY,
            Some(_) => MUTE,
            None => c(if off { 0x5c } else { 0xa5 }),
        };
        p.rect_filled(Rect::from_min_max(pos2(f.left(), y - 1.5), pos2(f.right(), y + 1.5)), 0.0, col);
        foot(&p, pos2(f.left() + foot_edge(f.width()), f.bottom() - 16.0), &x.name, size, if off { least() } else { say() }, foot_room(f.width()));
        if e.dragged() {
            let up = if y - f.top() > 26.0 { -13.0 } else { 14.0 };
            p.text(pos2(f.center().x, y + up), Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), bold(13.0), say());
        }
        if e.has_focus() {
            p.rect_stroke(f, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if let Some(v) = to {
            self.set_value(x.vol.0, v);
        }
        self.forget_key(ui, pos2(f.right() - 14.0, f.top() + 14.0), &[x.vol.0, x.mute.0]);
    }
    /// The volume of everything.
    pub(super) fn master_row(&mut self, ui: &mut Ui, r: Rect, level: Color32) {
        let (v, mark) = self.shown(Target::Master, self.master());
        let lv = self.meters.master;
        let lv = [0, 1].map(|k| self.level(200 + k as u32, lv[k]));
        let (e, to) = slide(ui, r, Id::new("master"), v, "Master", Way::Side, true);
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 2.0, c(0x11));
        let u = (r.left() + r.width() * v).clamp(r.left() + 1.5, r.right() - 1.5);
        p.rect_filled(r.with_max_x(u), 2.0, if mark == Some(ORANGE) { mix(c(0x1c), LOOP, 0.16) } else { c(0x26) });
        for (k, lv) in lv.into_iter().enumerate() {
            if lv > 1e-3 {
                let y = r.bottom() - 4.0 + k as f32 * 2.0;
                p.rect_filled(Rect::from_min_max(pos2(r.left(), y), pos2(r.left() + (u - r.left()) * reach(lv), y + 1.5)), 0.0, if lv >= 0.99 { RED } else { level });
            }
        }
        p.rect_filled(Rect::from_x_y_ranges(u - 1.5..=u + 1.5, r.y_range()), 0.0, match mark {
            Some(ORANGE) => LOOP,
            Some(GREEN) => PLAY,
            Some(_) => MUTE,
            None => c(0xbd),
        });
        line(&p, pos2(r.left() + 12.0, r.center().y - 1.0), Align2::LEFT_CENTER, self.t("รวม", "Master"), bold(14.0), say(), r.width() - 60.0);
        if e.dragged() {
            line(&p, pos2(r.right() - 9.0, r.center().y - 1.0), Align2::RIGHT_CENTER, &format!("{:.0}", v * 100.0), plain(12.0), less(), 60.0);
        }
        if e.has_focus() {
            p.rect_stroke(r, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if let Some(v) = to {
            self.set_value(Target::Master, v);
        }
        self.forget_key(ui, pos2(r.right() - 14.0, r.center().y), &[Target::Master]);
    }
    /// The pad: its volume, its sound, and whether it is on.
    pub(super) fn pad_row(&mut self, ui: &mut Ui, r: Rect, key: bool) {
        let b = self.bus_mix(B_PAD);
        let lv = self.level(B_PAD as u32, self.meters.buses[B_PAD]);
        let (v, _) = self.shown(Target::Bus(B_PAD), b.vol);
        let on = self.audio.sh.pad_on.load(Relaxed);
        let some = self.song().is_some();
        let (w1, w2) = if r.width() < 200.0 { (38.0, 62.0) } else { (46.0, 68.0) };
        let flip = Rect::from_min_max(pos2(r.right() - w1, r.top()), r.max);
        let more = Rect::from_min_max(pos2(flip.left() - 3.0 - w2, r.top()), pos2(flip.left() - 3.0, r.bottom()));
        let f = Rect::from_min_max(r.min, pos2(more.left() - 3.0, r.bottom()));
        let (e, to) = slide(ui, f, Id::new(("ch", Target::Bus(B_PAD))), v, "Pad", Way::Side, true);
        let p = ui.painter().with_clip_rect(f);
        p.rect_filled(f, 2.0, c(0x11));
        let u = (f.left() + f.width() * v).clamp(f.left() + 1.5, f.right() - 1.5);
        p.rect_filled(f.with_max_x(u), 2.0, c(if b.mute { 0x1c } else { 0x26 }));
        if lv > 1e-3 && !b.mute {
            p.rect_filled(Rect::from_min_max(pos2(f.left(), f.bottom() - 2.5), pos2(f.left() + (u - f.left()) * reach(lv), f.bottom())), 0.0, LEVEL);
        }
        p.rect_filled(Rect::from_x_y_ranges(u - 1.5..=u + 1.5, f.y_range()), 0.0, c(0xbd));
        fit(&p, pos2(f.left() + 9.0, f.center().y), Align2::LEFT_CENTER, self.t("แพด", "PAD"), plain(13.0), if b.mute { least() } else { say() }, f.width() - 14.0);
        if e.has_focus() {
            p.rect_stroke(f, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if let Some(v) = to {
            self.set_value(Target::Bus(B_PAD), v);
        }
        // what it sounds like, and the key where there is no keyboard for it
        let sound = self.song().and_then(|s| s.pad_sound).unwrap_or(self.st.pad_sound).min(PAD_SOUNDS.len() - 1);
        let now = self.song().map_or(0, |s| s.pad_key.unwrap_or(if s.minor { (s.key + 3) % 12 } else { s.key }));
        let l = if key { format!("{} {}", PAD_SOUNDS[sound], KEYS[now as usize % 12]) } else { PAD_SOUNDS[sound].to_string() };
        let e = cap(ui, more, Id::new("pad more"), self.t("เสียงแพด", "Pad sound"), On::Say(&l, 12.5), less(), b.mute.then(|| lit(MUTE, 0.3)), some);
        Popup::menu(&e).show(|ui| {
            for (i, n) in PAD_SOUNDS.iter().enumerate() {
                if ui.selectable_label(i == sound, *n).clicked() {
                    if let Some(s) = self.song_mut() {
                        s.pad_sound = Some(i);
                    }
                }
            }
            if key {
                ui.separator();
                Grid::new("pad keys").show(ui, |ui| {
                    for k in 0..12u8 {
                        if ui.add_sized([44.0, 32.0], Button::selectable(k == now, KEYS[k as usize])).clicked() {
                            self.pad_key(k);
                        }
                        if k % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
            }
            ui.separator();
            let (link, mute) = (self.t("ตามเพลง", "LINK"), self.t("ปิดเสียง", "Mute"));
            ui.switch(&mut self.st.pad_linked, link);
            let mut m = b.mute;
            if ui.switch(&mut m, mute).changed() {
                self.set_value(Target::BusMute(B_PAD), m as u8 as f32);
            }
        });
        let l = if on { self.t("เปิด", "On||the pad") } else { self.t("ปิด", "Off||the pad") };
        if flat(ui, flip, Id::new("pad on"), l, plain(12.5), on, lit(PLAY, 0.25), some).clicked() {
            self.act(Action::Pad);
        }
    }
}
