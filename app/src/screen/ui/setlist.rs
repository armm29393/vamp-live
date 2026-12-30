//! The songs as a row of cards, and the badges between them that say how one leads to the next.
use super::*;

/// Little line drawings of two songs meeting.
pub(super) fn trans_icon(p: &Painter, t: Transition, c: Pos2, col: Color32) {
    let s = stroke(1.6, col);
    let l = |v: Vec<Vec2>| {
        p.add(Shape::line(v.into_iter().map(|d| c + d).collect(), s));
    };
    let tip = |x: f32, k: f32| {
        p.add(Shape::convex_polygon(vec![c + vec2(x, -4.0), c + vec2(x + 5.0 * k, 0.0), c + vec2(x, 4.0)], col, Stroke::NONE));
    };
    match t {
        Transition::CueNextSong => {
            l(vec![vec2(-7.0, 0.0), vec2(2.0, 0.0)]);
            tip(2.0, 1.0);
        }
        Transition::StayInSong => {
            l(vec![vec2(-8.0, 0.0), vec2(0.0, 0.0)]);
            tip(0.0, 1.0);
            l(vec![vec2(7.5, -5.0), vec2(7.5, 5.0)]);
        }
        Transition::CueFirstSong => {
            l(vec![vec2(8.0, 0.0), vec2(0.0, 0.0)]);
            tip(0.0, -1.0);
            l(vec![vec2(-7.5, -5.0), vec2(-7.5, 5.0)]);
        }
        Transition::AutoLink => {
            for x in [-3.6, 3.6] {
                p.rect_stroke(Rect::from_center_size(c + vec2(x, 0.0), vec2(10.0, 7.0)), 3.5, s, StrokeKind::Middle);
            }
        }
        Transition::Overlap => {
            l(vec![vec2(-7.0, -4.0), vec2(3.0, -4.0), vec2(3.0, 1.0)]);
            l(vec![vec2(-3.0, -1.0), vec2(-3.0, 4.0), vec2(7.0, 4.0)]);
        }
        Transition::Crossfade => {
            for k in [1.0, -1.0] {
                l((0..=12)
                    .map(|i| {
                        let x = i as f32 / 12.0;
                        vec2(-7.0 + 14.0 * x, -5.0 * k * (x * std::f32::consts::PI).cos())
                    })
                    .collect());
            }
        }
    }
}

impl App {
    pub(super) fn tiles(&mut self, ui: &mut Ui, r: Rect) {
        let inner = Rect::from_min_max(pos2(r.left(), r.top() + 6.0), r.max);
        spot(ui, Spot::Songs, inner);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(inner).id_salt("tiles"));
        let h = inner.height();
        let art = h - 52.0;
        let w = (art * 1.95).clamp(150.0, 250.0);
        let step = w + 18.0;
        let pad = 16.0;
        let mut moved: Option<(usize, usize)> = None;
        let focus = self.pending.unwrap_or(self.cur);
        let jump = ui.data(|d| d.get_temp::<usize>(Id::new("tile_at"))) != Some(focus);
        ScrollArea::horizontal().auto_shrink(false).scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut ui, |ui| {
            let n = self.set.songs.len();
            let (area, _) = ui.allocate_exact_size(vec2(pad * 2.0 + step * n as f32 + w * 0.62, h), Sense::hover());
            let left = area.left() + pad;
            // the add button first: the last badge lies partly over it
            let add = Rect::from_min_size(pos2(left + n as f32 * step, area.top() + 10.0), vec2(w * 0.62, art - 10.0));
            if !self.stage {
                let a = ui.interact(add, Id::new("add song"), Sense::click());
                a.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Add song"));
                spot(ui, Spot::Add, add.with_max_y(add.bottom() + 28.0));
                let p = ui.painter();
                p.rect(add, 6.0, if a.hovered() { veil(12) } else { Color32::TRANSPARENT }, stroke(1.0, grey(0x3a)), StrokeKind::Inside);
                icon(p, Icon::Plus, add.center(), 11.0, dim());
                line(p, pos2(add.left() + 2.0, add.bottom() + 17.0), Align2::LEFT_CENTER, self.t("เพิ่มเพลง", "Add song"), plain(14.0), dim(), add.width());
                Popup::menu(&a).show(|ui| self.add_menu(ui));
            }
            let look = self.look_at.take();
            for i in 0..n {
                let tr = Rect::from_min_size(pos2(left + i as f32 * step, area.top()), vec2(w, h));
                if look == Some(i) {
                    ui.scroll_to_rect(tr.expand(step), None);
                }
                if jump && i == focus {
                    ui.scroll_to_rect(tr.expand(step * 0.6), None);
                    ui.data_mut(|d| d.insert_temp(Id::new("tile_at"), focus));
                }
                if ui.is_rect_visible(tr.expand(40.0)) {
                    self.tile(ui, tr, i, step, left, &mut moved);
                }
            }
            // while songs are being moved the corners belong to the remove buttons
            for i in 0..if self.edit == Edit::Setlist { 0 } else { n } {
                let tr = Rect::from_min_size(pos2(left + i as f32 * step, area.top()), vec2(w, h));
                if ui.is_rect_visible(tr.expand(40.0)) {
                    self.badge(ui, tr, i);
                }
            }
        });
        if let Some((from, to)) = moved {
            let id = self.set.songs[self.cur].id;
            let s = self.set.songs.remove(from);
            self.set.songs.insert(to.min(self.set.songs.len()), s);
            self.cur = self.set.songs.iter().position(|s| s.id == id).unwrap_or(0);
            self.pending = None;
        }
    }
    fn tile(&mut self, ui: &mut Ui, r: Rect, i: usize, step: f32, left: f32, moved: &mut Option<(usize, usize)>) {
        let s = self.set.songs[i].clone();
        let editing = self.edit == Edit::Setlist;
        let resp = ui.interact(r, Id::new(("tile", s.id)), if editing { Sense::click_and_drag() } else { Sense::click() });
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &s.title));
        let p = ui.painter().clone();
        let cur = i == self.cur;
        let wait = self.pending == Some(i);
        let art = Rect::from_min_max(r.min + vec2(0.0, 10.0), pos2(r.right(), r.bottom() - 52.0));
        p.rect_filled(art.translate(vec2(0.0, 2.0)), 6.0, shade(120));
        // songs that aren't on stage step back
        let tint = if cur || wait { Color32::WHITE } else if resp.hovered() { Color32::from_gray(190) } else { Color32::from_gray(135) };
        song_cover(ui, art, &s, tint);
        let (have, of, bad) = self.load_state(&s);
        if have < of {
            let bar = Rect::from_min_max(pos2(art.left() + 8.0, art.bottom() - 9.0), pos2(art.right() - 8.0, art.bottom() - 6.0));
            p.rect_filled(bar, 1.5, Color32::from_black_alpha(160));
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * have as f32 / of as f32, 3.0)), 1.5, Color32::WHITE);
        }
        if cur || wait {
            p.rect_stroke(art, 6.0, stroke(2.0, if wait { accent() } else { strong() }), StrokeKind::Outside);
        }
        // title and key, then the facts
        let playing = cur && self.playing();
        let y = art.bottom() + 17.0;
        let mut x = r.left() + 2.0;
        if cur {
            icon(&p, if playing { Icon::Pause } else { Icon::Play }, pos2(x + 6.0, y), 6.0, deep(GREEN));
            x += 18.0;
        }
        let k = format!("({})", key_name(s.key, s.minor));
        let ink = if cur { strong() } else { grey(0xc4) };
        let kw = p.layout_no_wrap(k.clone(), plain(15.0), ink).size().x;
        let q = line(&p, pos2(x, y), Align2::LEFT_CENTER, &s.title, if cur { bold(15.0) } else { plain(15.0) }, ink, r.right() - x - kw - 34.0);
        line(&p, pos2(q.right() + 6.0, y), Align2::LEFT_CENTER, &k, plain(15.0), ink, kw + 2.0);
        let (sub, c) = if let Some(e) = &bad {
            resp.clone().on_hover_text(self.tell(e.clone()));
            (self.t("มีไฟล์ที่เปิดไม่ได้", "Some files won't open").to_string(), deep(RED))
        } else if wait {
            (self.going_text().unwrap_or(self.t("กด ✓ เพื่อไปเพลงนี้", "Press ✓ to go")).to_string(), mix(accent(), strong(), 0.35))
        } else if have < of {
            (self.t("กำลังเตรียมเสียง…", "Getting ready…").to_string(), dim())
        } else {
            let a = if s.artist.is_empty() { String::new() } else { format!("  ·  {}", s.artist) };
            (format!("{:.0} BPM  ·  {}{a}", s.bpm, clock(s.map_len() * s.ratio())), dim())
        };
        line(&p, pos2(r.left() + 2.0, y + 19.0), Align2::LEFT_CENTER, &sub, plain(12.0), c, r.width() - 6.0);

        if resp.clicked() && !editing {
            self.pick_song(i);
        }
        if editing && resp.dragged() {
            if let Some(q) = resp.interact_pointer_pos() {
                let to = (((q.x - left) / step).floor().max(0.0) as usize).min(self.set.songs.len() - 1);
                let x = left + to as f32 * step + if to > i { step - 9.0 } else { -9.0 };
                p.line_segment([pos2(x, art.top()), pos2(x, art.bottom())], stroke(3.0, accent()));
                ui.data_mut(|d| d.insert_temp(Id::new("tile_to"), to));
            }
        }
        if editing && resp.drag_stopped() {
            if let Some(to) = ui.data(|d| d.get_temp::<usize>(Id::new("tile_to"))).filter(|t| *t != i) {
                *moved = Some((i, to));
            }
        }
        if editing {
            let c = art.left_top() + vec2(4.0, 4.0);
            let b = ui.interact(Rect::from_center_size(c, Vec2::splat(32.0)), Id::new(("more", s.id)), Sense::click());
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Remove"));
            p.circle(c, 12.0, if b.hovered() { mix(RED, Color32::WHITE, 0.2) } else { RED }, stroke(2.0, bg()));
            p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], stroke(2.0, Color32::WHITE));
            if b.clicked() {
                if cur && self.playing() {
                    let m = self.t("หยุดเพลงก่อนจึงจะลบได้", "Stop the song before removing it");
                    self.say(m);
                } else {
                    self.confirm = Some((self.tell(msg!("เอาเพลงนี้ออกจากเซ็ตลิสต์ “{song}”?", "Remove from the setlist: “{song}”?", song = s.title)), Confirm::RemoveSong(s.id)));
                }
            }
            for (k, d) in [(-1i32, Icon::Prev), (1, Icon::Next)] {
                let q = Rect::from_center_size(pos2(r.center().x + k as f32 * 26.0, art.center().y), Vec2::splat(40.0));
                let to = i as i32 + k;
                if to >= 0 && (to as usize) < self.set.songs.len() {
                    let b = ui.interact(q, Id::new(("mv", s.id, k)), Sense::click());
                    p.circle_filled(q.center(), 17.0, Color32::from_black_alpha(if b.hovered() { 230 } else { 165 }));
                    icon(&p, d, q.center(), 8.0, Color32::WHITE);
                    if b.clicked() {
                        *moved = Some((i, to as usize));
                    }
                }
            }
        } else if !self.stage {
            let c = pos2(r.right() - 12.0, y);
            let b = ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), Id::new(("more", s.id)), Sense::click());
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Song settings"));
            icon(&p, Icon::Dots, c, 9.0, if b.hovered() { strong() } else { dim() });
            if b.on_hover_text(self.t("ตั้งค่าเพลงนี้", "Song settings")).clicked() {
                self.song_win = Some(s.id);
            }
        }
    }
    pub(super) fn trans_text(&self, t: Transition) -> String {
        self.st.lang.meaning(t.words()).map_or(t.name().into(), |m| format!("{} – {m}", t.name()))
    }
    /// How this song hands over to the next, on the corner between them.
    pub(super) fn badge(&mut self, ui: &mut Ui, r: Rect, i: usize) {
        let s = self.set.songs[i].clone();
        let p = ui.painter().clone();
        let art = Rect::from_min_max(r.min + vec2(0.0, 10.0), pos2(r.right(), r.bottom() - 52.0));
        let c = pos2(r.right() + 9.0, art.top() + 6.0);
        let b = ui.interact(Rect::from_center_size(c, Vec2::splat(34.0)), Id::new(("tr", s.id)), if self.stage { Sense::hover() } else { Sense::click() });
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s.transition.name()));
        let on = s.transition.runs_on();
        p.circle(c, 15.0, if b.hovered() { grey(0x44) } else { grey(0x2b) }, stroke(1.5, if on { GREEN } else { grey(0x50) }));
        trans_icon(&p, s.transition, c, strong());
        let b = b.on_hover_text(self.trans_text(s.transition));
        if !self.stage {
            self.trans_menu(&b, i);
        }
    }
    /// The ways one song can lead to the next, to choose from.
    pub(super) fn trans_menu(&mut self, b: &Response, i: usize) {
        let Some(s) = self.set.songs.get(i).cloned() else { return };
        Popup::menu(b).show(|ui| {
            ui.set_min_width(290.0);
            for t in TRANSITIONS {
                let (q, b) = ui.allocate_exact_size(vec2(290.0, 42.0), Sense::click());
                b.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, s.transition == t, t.name()));
                let p = ui.painter();
                if b.hovered() {
                    p.rect_filled(q, 6.0, veil(14));
                }
                trans_icon(p, t, pos2(q.left() + 20.0, q.center().y), ink());
                let mean = self.st.lang.meaning(t.words());
                line(p, pos2(q.left() + 42.0, q.center().y - if mean.is_some() { 9.0 } else { 0.0 }), Align2::LEFT_CENTER, t.name(), plain(14.5), ink(), 200.0);
                if let Some(m) = mean {
                    line(p, pos2(q.left() + 42.0, q.center().y + 10.0), Align2::LEFT_CENTER, m, plain(12.0), dim(), 220.0);
                }
                if s.transition == t {
                    icon(p, Icon::Select, pos2(q.right() - 18.0, q.center().y), 8.0, accent());
                }
                if b.clicked() {
                    self.set.songs[i].transition = t;
                }
            }
        });
    }
}
