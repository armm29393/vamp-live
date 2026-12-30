//! Faders, meters and switches for tracks and buses, and the pad keys.
use super::*;

/// Left and right balance: drag sideways, double-click for the middle.
fn pan_bar(ui: &mut Ui, r: Rect, id: Id, v: f32, name: &str, free: bool) -> Option<f32> {
    let resp = ui.interact(r, id, if free { Sense::click_and_drag() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::slider(true, v as f64, format!("Pan {name}")));
    let p = ui.painter();
    let b = Rect::from_min_max(pos2(r.left() + 12.0, r.center().y - 1.5), pos2(r.right() - 12.0, r.center().y + 1.5));
    let x = |v: f32| b.center().x + v * b.width() / 2.0;
    p.rect_filled(b, 1.5, tone(Color32::from_rgb(4, 4, 5)));
    p.line_segment([pos2(b.center().x, r.center().y - 4.0), pos2(b.center().x, r.center().y + 4.0)], stroke(1.0, grey(0x50)));
    let hot = free && (resp.hovered() || resp.dragged() || resp.has_focus());
    if v.abs() > 0.01 {
        p.line_segment([pos2(b.center().x, b.center().y), pos2(x(v), b.center().y)], stroke(3.0, SKY));
    }
    for (l, q, a) in [("L", r.left(), Align2::LEFT_CENTER), ("R", r.right(), Align2::RIGHT_CENTER)] {
        let on = (l == "L" && v < -0.01) || (l == "R" && v > 0.01);
        p.text(pos2(q, r.center().y), a, l, plain(10.0), if on { SKY } else { grey(0x6e) });
    }
    p.circle_filled(pos2(x(v), b.center().y), if hot { 5.5 } else { 4.5 }, if v.abs() > 0.01 { SKY } else { grey(0xa0) });
    if resp.has_focus() {
        let d = ui.input(|i| i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32);
        if d != 0.0 {
            return Some(((v + d * 0.1) * 10.0).round() / 10.0).map(|v| v.clamp(-1.0, 1.0));
        }
    }
    if resp.double_clicked() {
        return Some(0.0);
    }
    let m = resp.interact_pointer_pos().filter(|_| resp.dragged())?;
    let to = ((m.x - b.center().x) / (b.width() / 2.0).max(1.0)).clamp(-1.0, 1.0);
    // the middle is easy to find again
    Some(if to.abs() < 0.08 { 0.0 } else { to })
}

/// The room below the mixer for the bar that scrolls it.
const LANE: f32 = 8.0;
/// Channels in a row, to be scrolled when there are more than fit in `r`. The bar runs in the lane below them: on top of them it would
/// grow over the balance as soon as the mouse comes near.
fn side_by_side(ui: &mut Ui, r: Rect, name: &str, show: impl FnOnce(&mut Ui)) {
    let mut c = ui.new_child(UiBuilder::new().max_rect(r.with_max_y(r.bottom() + LANE)).id_salt(name));
    let s = &mut c.spacing_mut().scroll;
    (s.bar_width, s.floating_width, s.bar_outer_margin) = (LANE - 2.0, 3.0, 1.0);
    ScrollArea::horizontal().id_salt(name).auto_shrink(false).show(&mut c, |ui| {
        ui.spacing_mut().scroll = Default::default();
        show(ui);
    });
}

/// The arrow beside a fader that others hide behind: it points to where they come out, or back.
fn tab(ui: &mut Ui, r: Rect, id: Id, open: bool, tip: &str) -> bool {
    let b = ui.interact(r, id, Sense::click()).on_hover_text(tip);
    b.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, open, tip));
    let p = ui.painter();
    p.rect_filled(r, 4.0, veil(if b.hovered() { 18 } else { 7 }));
    let (c, d) = (r.center(), if open { -4.0 } else { 4.0 });
    p.add(Shape::convex_polygon(vec![c + vec2(d, 0.0), c + vec2(-d, -6.0), c + vec2(-d, 6.0)], if b.hovered() || open { ink() } else { dim() }, Stroke::NONE));
    b.clicked()
}
/// The room the arrow takes, and the plate under what comes out.
const TAB: f32 = 20.0;

impl App {
    /// What a control shows: its value, and the mark's colour when something else moves it.
    pub(super) fn shown(&self, t: Target, base: f32) -> (f32, Option<Color32>) {
        if self.edit == Edit::Auto {
            if let Some(c) = self.sel_auto.and_then(|id| self.song().and_then(|s| s.autos.iter().find(|c| c.id == id))) {
                if let Some(i) = c.items.iter().find(|i| i.0 == t) {
                    return (i.1, Some(ORANGE));
                }
            }
        }
        let (v, auto) = self.live(t, base);
        (v, if auto { Some(GREEN) } else if self.taken.contains(&t) { Some(RED) } else { None })
    }
    /// Solo, mute and meter on the left, the fader beside them, the name below.
    #[allow(clippy::too_many_arguments)]
    fn channel(&mut self, ui: &mut Ui, r: Rect, name: &str, sub: &str, mark: Color32, vol: (Target, f32), mute: (Target, bool), solo: bool, lv: (u32, f32)) -> bool {
        let id = Id::new(("ch", vol.0));
        let level = self.level(lv.0, lv.1);
        let low = r.bottom() - 46.0;
        let x = r.left() + 17.0;
        let (m, mc) = self.shown(mute.0, mute.1 as u8 as f32);
        let hit = round(ui, pos2(x, r.top() + 14.0), 12.0, id.with("s"), "S", solo, Color32::from_rgb(0xf2, 0xc6, 0x3c));
        if round(ui, pos2(x, r.top() + 43.0), 12.0, id.with("m"), "M", m > 0.5, if mc == Some(ORANGE) { ORANGE } else { RED }) {
            self.set_value(mute.0, if m > 0.5 { 0.0 } else { 1.0 });
        }
        meter(ui.painter(), Rect::from_min_max(pos2(x - 2.0, r.top() + 64.0), pos2(x + 2.0, low.max(r.top() + 66.0))), level);
        let fr = Rect::from_min_max(pos2(r.left() + 34.0, r.top() + 2.0), pos2(r.right() - 3.0, low));
        let (v, c) = self.shown(vol.0, vol.1);
        let off = m > 0.5;
        if let Some(n) = fader(ui, fr, id, v, c.unwrap_or(if off { grey(0x50) } else { mark }), name) {
            // taps on the click's fader open and close the ones beside it: two quick ones must not turn it up
            let taps = vol.0 == Target::Bus(B_CLICK) && self.song().is_some_and(|s| s.has_click()) && ui.ctx().read_response(id).is_some_and(|r| r.double_clicked());
            if !taps {
                self.set_value(vol.0, n);
            }
        }
        let p = ui.painter();
        fit(p, pos2(r.center().x, low + 19.0), Align2::CENTER_CENTER, name, plain(13.5), if off { grey(0x60) } else { ink() }, r.width() - 4.0);
        line(p, pos2(r.center().x, low + 36.0), Align2::CENTER_CENTER, sub, plain(10.5), grey(0x6e), r.width() - 4.0);
        hit
    }
    fn bus_channel(&mut self, ui: &mut Ui, r: Rect, b: usize) {
        let m = self.bus_mix(b);
        let lv = self.meters.buses[b];
        let name = self.st.bus_names[b].clone();
        let route = self.st.routes[b];
        let out = if route.stereo { format!("{}-{}", route.ch + 1, route.ch + 2) } else { format!("{}", route.ch + 1) };
        if self.channel(ui, r, &name, &out, SKY, (Target::Bus(b), m.vol), (Target::BusMute(b), m.mute), m.solo, (b as u32, lv)) {
            if let Some(m) = self.bus_mix_mut(b) {
                m.solo = !m.solo;
            }
        }
    }
    /// Whether a song with sounds has no click (or guide) that is on, its own or the app's, and if so whether it may be turned on now.
    pub(super) fn silent(&self, b: usize) -> Option<bool> {
        let s = self.song().filter(|s| !s.tracks.is_empty())?;
        // its own only has to be unmuted, which is allowed on stage. Words placed by hand don't stand in for it
        let own = s.brought(b);
        let off = if b == B_CLICK { !s.click } else { !s.voice_guide && (own.is_some() || s.voice.is_empty()) };
        (off && own != Some(true)).then_some(own.is_some() || !self.stage)
    }
    pub(super) fn turn_on(&mut self, b: usize) {
        let Some(s) = self.song_mut() else { return };
        let (own, one) = (s.brought(b), s.sections.len() < 2);
        if own.is_some() {
            s.let_in(b, true);
        } else if b == B_CLICK {
            s.click = true;
        } else {
            s.voice_guide = true;
        }
        if b == B_GUIDE && one && own.is_none() {
            let m = self.t("เพลงนี้ยังเป็นท่อนเดียว แบ่งท่อนก่อนที่ แก้ไข > ท่อนเพลง แล้วจะมีเสียงบอกท่อน", "This song is one section; split it under Edit > Sections to hear them announced");
            self.say(m);
        }
    }
    pub(super) fn mixer(&mut self, ui: &mut Ui, r: Rect) {
        let side = Rect::from_min_max(pos2(r.right() - 226.0, r.top()), r.max);
        ui.painter().rect_filled(side, 0.0, tone(Color32::from_rgb(0x1a, 0x1c, 0x1d)));
        spot(ui, Spot::Mixer, r);
        let r = Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 16.0), pos2(r.right(), r.bottom() - LANE));
        let w = 104.0;
        // click and guide are always within reach
        let subs = self.click_faders(ui, Rect::from_min_size(r.min + vec2(w, 0.0), vec2(0.0, r.height())));
        for (b, x) in [(B_CLICK, 0.0), (B_GUIDE, w + subs)] {
            let q = Rect::from_min_size(r.min + vec2(x, 0.0), vec2(w, r.height()));
            self.bus_channel(ui, q, b);
            // a tap on the fader opens the ones for each kind of click; moving it doesn't
            if b == B_CLICK && ui.ctx().read_response(Id::new(("ch", Target::Bus(b)))).is_some_and(|r| r.clicked_by(PointerButton::Primary)) && self.song().is_some_and(|s| s.has_click()) {
                self.click_open = !self.click_open;
            }
            // a song in which neither its own nor the app's click (or guide) is on says so right here
            if self.silent(b) == Some(true) {
                let l = if b == B_CLICK { self.t("เปิดคลิก", "Turn on||the click") } else { self.t("เปิดไกด์", "Turn on||the voice guide") };
                let at = Rect::from_center_size(pos2(q.center().x, q.top() + (q.height() - 46.0) * 0.6), vec2(w - 6.0, 44.0));
                if key(ui, at, Icon::None, l, ink(), Some(ORANGE), true).clicked() {
                    self.turn_on(b);
                }
            }
        }
        let x = r.left() + 2.0 * w + subs + 10.0;
        for x in [x, side.left()] {
            ui.painter().line_segment([pos2(x, r.top() - 4.0), pos2(x, r.bottom() - 44.0)], stroke(1.0, tone(Color32::from_rgb(0x0e, 0x0f, 0x10))));
        }
        let mid = Rect::from_min_max(pos2(x + 10.0, r.top()), pos2(side.left() - 10.0, r.bottom()));
        let mut c = ui.new_child(UiBuilder::new().max_rect(mid).id_salt("mid"));
        c.set_clip_rect(mid.expand2(vec2(4.0, LANE)).intersect(ui.clip_rect()));
        match self.mix {
            MixView::Pad => self.pads(&mut c, mid),
            MixView::Tracks => self.strip(&mut c, mid),
            MixView::Buses => self.bus_strip(&mut c, mid),
        }
        self.right(ui, Rect::from_min_max(pos2(side.left() + 14.0, r.top()), pos2(side.right() - 14.0, r.bottom())));
    }
    /// The arrow beside the click's fader and, when it is open, the click's gain and a fader for every kind of click:
    /// accent, 1/4, 1/8 and 1/16 of the meter at the playhead. A recorded click has the gain only. `r` is a line at the right of the click; the answer is the room taken.
    fn click_faders(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        const W: f32 = 70.0;
        let Some(s) = self.song().filter(|s| s.has_click() && !s.sections.is_empty()) else { return TAB };
        let (i, off) = s.locate(self.at());
        let t = s.tempo_at(s.sections[i].start + off + 1e-4);
        let eighths = t.den == 8;
        let (vols, off) = if eighths { (s.click_vols_8, s.click_off_8) } else { (s.click_vols, s.click_off) };
        let list = |from: usize, step: usize| (from..=t.num as usize).step_by(step).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        // without an accent the one joins the other beats
        let bare = no_accent(&heard(&vols, &off));
        let first = if bare && !t.threes() { 1 } else { 2 };
        let others = (first..=t.num as usize).filter(|n| !t.threes() || n % 3 != 1).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        // where each is heard: the counts themselves, or what lies between them
        let between = self.t("ระหว่างจังหวะ", "in between");
        let one = if bare { String::new() } else { "1".into() };
        let counts = if eighths { [one, list(if bare { 1 } else { 4 }, 3), others, between.into()] } else { [one, list(first, 1), "+".into(), "e  a".into()] };
        let kinds: Vec<usize> = (0..4).filter(|k| s.click && (*k != 1 || !eighths || t.threes())).collect();
        let grown = ui.ctx().animate_bool_with_time(Id::new("click faders"), self.click_open, 0.18);
        let room = ((kinds.len() + 1) as f32 * W + 10.0) * grown;

        let low = r.bottom() - 46.0;
        let at = Rect::from_min_max(pos2(r.left() + 1.0, r.top()), pos2(r.left() + TAB - 3.0, low));
        if tab(ui, at, Id::new("click faders"), self.click_open, self.t("ความดังของคลิกแต่ละแบบ", "Volume of each kind of click")) {
            self.click_open = !self.click_open;
        }
        if room < 1.0 {
            return TAB;
        }
        let area = Rect::from_min_max(pos2(r.left() + TAB, r.top() - 8.0), pos2(r.left() + TAB + room - 4.0, r.bottom()));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area).id_salt("click faders in"));
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        ui.painter().rect(area, 7.0, tone(Color32::from_rgb(0x17, 0x18, 0x1a)), stroke(1.0, hair()), StrokeKind::Inside);
        let place = |n: usize| Rect::from_min_size(pos2(area.left() + 3.0 + n as f32 * W, r.top()), vec2(W, r.height()));
        // beside the click's volume, which it adds to
        let (q, db) = (place(0), self.st.click_gain);
        let f = Rect::from_min_max(pos2(q.left() + 3.0, q.top() + 2.0), pos2(q.right() - 3.0, low));
        let up = db >= 0.5;
        if let Some(v) = fader_as(&mut ui, f, Id::new("click gain"), db / CLICK_GAIN, if up { ORANGE } else { grey(0x50) }, "Gain", 0.0, |v| format!("+{:.0}", v * CLICK_GAIN)) {
            self.st.click_gain = v * CLICK_GAIN;
        }
        let p = ui.painter();
        fit(p, pos2(q.center().x, low + 19.0), Align2::CENTER_CENTER, self.t("Gain", "Gain"), plain(13.5), if up { deep(ORANGE) } else { ink() }, W - 4.0);
        fit(p, pos2(q.center().x, low + 38.0), Align2::CENTER_CENTER, &format!("+{db:.0} dB"), plain(10.5), grey(0x6e), W - 4.0);
        for (n, k) in kinds.into_iter().enumerate() {
            let q = place(n + 1);
            let name = ["Accent", "1/4", "1/8", "1/16"][k];
            let (v, on) = (vols[k], vols[k] > 0.0 && !off[k] && !(k == 0 && bare));
            let f = Rect::from_min_max(pos2(q.left() + 3.0, q.top() + 2.0), pos2(q.right() - 3.0, low));
            if let Some(v) = fader(&mut ui, f, Id::new(("click kind", k)), v, if on { SKY } else { grey(0x08) }, name) {
                if let Some(s) = self.song_mut() {
                    if eighths { s.click_vols_8[k] = v } else { s.click_vols[k] = v }
                }
            }
            // the name is the switch: there is no room for a round one, and the volume stays where it is
            let nr = Rect::from_min_max(pos2(q.left() + 3.0, low + 7.0), pos2(q.right() - 3.0, low + 30.0));
            let tip = if on { self.t("กดเพื่อปิดเสียง", "Press to mute") } else { self.t("กดเพื่อเปิดเสียง", "Press to hear it") };
            let e = ui.interact(nr, Id::new(("click kind on", k)), Sense::click()).on_hover_text(tip);
            e.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, name));
            if e.clicked() {
                if let Some(s) = self.song_mut() {
                    s.click_switch(eighths, k);
                }
            }
            let p = ui.painter();
            // what isn't heard is grey, its name and the line on its fader
            if e.hovered() || e.has_focus() {
                p.rect(nr, 5.0, veil(14), stroke(1.0, if e.has_focus() { strong() } else { hair() }), StrokeKind::Inside);
            }
            fit(p, nr.center(), Align2::CENTER_CENTER, name, plain(13.5), if on { ink() } else { grey(0x60) }, nr.width() - 6.0);
            fit(p, pos2(q.center().x, low + 38.0), Align2::CENTER_CENTER, &counts[k], plain(10.5), grey(0x6e), W - 4.0);
        }
        TAB + room
    }
    fn strip(&mut self, ui: &mut Ui, r: Rect) {
        // a click and a guide among them go by the faders on the left. The others keep their place in the song's own list
        let tracks: Vec<(usize, Track)> = self.song().map(|s| s.tracks.iter().cloned().enumerate().filter(|(_, t)| !t.for_band()).collect()).unwrap_or_default();
        if tracks.is_empty() {
            if self.song().is_some() {
                let t = self.t("เพลงนี้ไม่มีแทร็กเสียง", "This song has no audio tracks");
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t, plain(15.0), dim());
            }
            return;
        }
        let mut moved = None;
        let g = 6.0;
        let w = ((r.width() + g) / tracks.len() as f32 - g).clamp(98.0, 146.0);
        let free = !self.playing() && !self.stage;
        side_by_side(ui, r, "strip", |ui| {
            let (a, _) = ui.allocate_exact_size(vec2(tracks.len() as f32 * (w + g) - g, r.height()), Sense::hover());
            for (n, (i, t)) in tracks.iter().enumerate() {
                let q = Rect::from_min_size(a.min + vec2(n as f32 * (w + g), 0.0), vec2(w, a.height()));
                if !ui.is_rect_visible(q) {
                    continue;
                }
                if let Some(m) = self.track_channel(ui, q, *i, t, free) {
                    let to = (((m.x - a.left()) / (w + g)) as i64).clamp(0, tracks.len() as i64 - 1) as usize;
                    if to != n {
                        moved = Some((*i, tracks[to].0));
                    }
                }
            }
        });
        if let (Some((a, b)), Some(s)) = (moved, self.song_mut()) {
            let t = s.tracks.remove(a);
            s.tracks.insert(b, t);
        }
    }
    /// One track: its channel, drawing, name and balance. With `free` it can be picked up by its name; the answer is where the hand holds it.
    fn track_channel(&mut self, ui: &mut Ui, q: Rect, i: usize, t: &Track, free: bool) -> Option<Pos2> {
        let look = crate::library::kit::look_of(t, &self.st.types, self.st.lang);
        if self.st.tint {
            ui.painter().rect_filled(q.expand2(vec2(2.0, 4.0)), 7.0, mix(bg(), look.color, 0.1));
        }
        let lv = self.meters.tracks.get(i).copied().unwrap_or(0.0);
        if self.channel(ui, q, "", "", strong(), (Target::Track(t.id), t.vol), (Target::TrackMute(t.id), t.mute), t.solo, (100 + i as u32, lv)) {
            if let Some(x) = self.song_mut().and_then(|s| s.tracks.get_mut(i)) {
                x.solo = !x.solo;
            }
        }
        let low = q.bottom() - 46.0;
        // drawing and name; dragging them moves the strip
        let nr = Rect::from_min_max(pos2(q.left(), low + 7.0), pos2(q.right(), low + 30.0));
        let bus = &self.st.bus_names[t.bus.min(NBUS - 1)];
        let tip = format!("{} · {}\n{}", look.name, crate::screen::thai::shape(bus), if free { self.t("ลากเพื่อย้ายที่", "Drag to move") } else { "" });
        let h = ui.interact(nr, Id::new(("move", t.id)), if free { Sense::drag() } else { Sense::hover() }).on_hover_text(tip.trim_end());
        let p = ui.painter();
        let ink = if t.mute { grey(0x60) } else if h.hovered() || h.dragged() { strong() } else { ink() };
        crate::library::kit::badge(p, pos2(q.left() + 14.0, nr.center().y), 10.0, &look);
        fit(p, pos2(q.left() + 29.0, nr.center().y), Align2::LEFT_CENTER, &t.name, plain(13.5), ink, q.width() - 32.0);
        if let Some(v) = pan_bar(ui, Rect::from_min_max(pos2(q.left() + 12.0, low + 31.0), pos2(q.right() - 12.0, low + 45.0)), Id::new(("pan", t.id)), t.pan, &t.name, !self.stage) {
            if let Some(x) = self.song_mut().and_then(|s| s.tracks.get_mut(i)) {
                x.pan = v;
            }
        }
        h.interact_pointer_pos().filter(|_| h.dragged())
    }
    /// The buses. One with several tracks has an arrow: they come out right beside it, and the other buses make room.
    /// The faders keep their width, so what is already on screen before that bus stays where it is.
    fn bus_strip(&mut self, ui: &mut Ui, r: Rect) {
        const G: f32 = 6.0;
        let tracks = self.song().map(|s| s.tracks.clone()).unwrap_or_default();
        let list: Vec<(usize, Vec<usize>)> = (self.used_buses().into_iter().filter(|b| *b > B_GUIDE))
            .map(|b| (b, (0..tracks.len()).filter(|i| tracks[*i].bus == b).collect::<Vec<_>>()))
            .map(|(b, l)| (b, if l.len() > 1 { l } else { vec![] }))
            .collect();
        let tabs = list.iter().filter(|x| !x.1.is_empty()).count() as f32 * TAB;
        let w = ((r.width() + G - tabs) / list.len().max(1) as f32 - G).clamp(98.0, 146.0);
        let tw = w.min(112.0);
        // how far each one stands open
        let inside = |l: &Vec<usize>| l.len() as f32 * (tw + G) + G;
        let grown: Vec<f32> = list.iter().map(|(b, l)| ui.ctx().animate_bool_with_time(Id::new(("bus tracks", *b)), self.open_buses[*b] && !l.is_empty(), 0.18)).collect();
        // there is room to scroll from the start
        let whole: f32 = list.iter().zip(&grown).map(|((b, l), k)| w + G + if l.is_empty() { 0.0 } else { TAB + (inside(l) + G) * if self.open_buses[*b] { 1.0 } else { *k } }).sum::<f32>() - G;
        side_by_side(ui, r, "bus strip", |ui| {
            let (a, _) = ui.allocate_exact_size(vec2(whole, r.height()), Sense::hover());
            let mut x = a.left();
            for ((b, l), k) in list.iter().zip(grown) {
                let q = Rect::from_min_size(pos2(x, a.top()), vec2(w, a.height()));
                x += w + G;
                if ui.is_rect_visible(q) {
                    self.bus_channel(ui, q, *b);
                }
                if l.is_empty() {
                    continue;
                }
                let at = Rect::from_min_max(pos2(q.right() + 2.0, a.top()), pos2(q.right() + TAB - 2.0, a.bottom() - 46.0));
                x += TAB;
                if ui.is_rect_visible(at) {
                    let tip = self.tell(msg!("แทร็กในบัสนี้ · {n}", "Tracks in this bus · {n}", n = l.len()));
                    if tab(ui, at, Id::new(("bus tab", *b)), self.open_buses[*b], &tip) {
                        self.open_buses[*b] = !self.open_buses[*b];
                        self.bus_shown = self.open_buses[*b].then_some(*b);
                    }
                    ui.painter().text(at.center() + vec2(0.0, 17.0), Align2::CENTER_CENTER, l.len(), plain(10.5), grey(0x6e));
                }
                let full = inside(l) + G;
                // what is coming out is brought in sight, its bus first. Asked for once: egui adds up what is asked in a row
                if self.bus_shown == Some(*b) {
                    self.bus_shown = None;
                    let all = Rect::from_min_max(q.min, pos2((at.right() + full).min(q.left() + r.width()), q.bottom()));
                    ui.scroll_to_rect_animation(all, None, style::ScrollAnimation::duration(0.18));
                }
                let room = full * k;
                if room < G + 1.0 {
                    continue;
                }
                let area = Rect::from_min_max(pos2(at.right() + 2.0, a.top() - 6.0), pos2(at.right() + 2.0 + room - G, a.bottom()));
                x += room;
                if !ui.is_rect_visible(area) {
                    continue;
                }
                let mut ui = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("bus tracks in", *b)));
                ui.set_clip_rect(area.intersect(ui.clip_rect()));
                ui.painter().rect(area, 7.0, tone(Color32::from_rgb(0x17, 0x18, 0x1a)), stroke(1.0, hair()), StrokeKind::Inside);
                for (n, i) in l.iter().enumerate() {
                    let q = Rect::from_min_size(pos2(area.left() + G + n as f32 * (tw + G), a.top()), vec2(tw, a.height()));
                    if ui.is_rect_visible(q) {
                        self.track_channel(&mut ui, q, *i, &tracks[*i], false);
                    }
                }
            }
        });
    }
    pub(super) fn right(&mut self, ui: &mut Ui, r: Rect) {
        let col = 70.0;
        let l = match self.mix {
            MixView::Tracks => self.t("แทร็ก", "TRACKS"),
            MixView::Buses => self.t("บัส", "BUSES"),
            MixView::Pad => self.t("แพด", "PAD"),
        };
        // three dots say which of the three views is up
        for k in 0..3 {
            let on = k == self.mix as usize;
            ui.painter().circle_filled(pos2(r.left() - 7.0, r.top() + 18.0 + k as f32 * 9.0), 2.0, if on { strong() } else { grey(0x4a) });
        }
        let g = 12.0;
        let h = ((r.height() - 3.0 * g - 8.0) / 4.0).clamp(26.0, 56.0);
        let lp = self.audio.sh.looping.load(Relaxed);
        // a click or a pad goes on by itself, so there is nothing to press
        let by_itself = self.song().is_some_and(|s| s.endless());
        let some = self.song().is_some() && !by_itself;
        let why = by_itself.then(|| self.t("คลิก/แพดวนเองจนกว่าจะกดหยุด", "A click or pad goes on until you stop it"));
        let items = [
            (Icon::Mixer, l, None, Action::MixerMode, true),
            (Icon::None, self.t("ปิด MIDI", "MUTE MIDI"), self.st.midi_mute.then_some(RED), Action::MuteMidi, true),
            (Icon::Loop, why.unwrap_or(self.t("วนท่อนนี้อีกรอบ", "Loop once more")), (lp == 1 && some).then_some(ORANGE), Action::Loop, some),
            (Icon::Infinite, why.unwrap_or(self.t("วนไม่จบ", "Loop until released")), (lp == 2 && some).then_some(ORANGE), Action::Infinite, some),
        ];
        for (k, (i, l, lit, a, e)) in items.into_iter().enumerate() {
            let q = Rect::from_min_size(pos2(r.left() + 4.0, r.top() + k as f32 * (h + g)), vec2(col, h));
            if a == Action::Infinite {
                spot(ui, Spot::Loop, q);
            }
            let hit = key(ui, q, if k == 0 { Icon::None } else { i }, l, grey(0xa6), lit, e).clicked();
            if hit {
                self.act(a);
            }
        }
        let low = r.bottom() - 46.0;
        for k in 0..2 {
            let v = self.meters.master[k];
            let v = self.level(200 + k as u32, v);
            let x = r.left() + col + 22.0 + k as f32 * 11.0;
            meter(ui.painter(), Rect::from_min_max(pos2(x - 2.0, r.top() + 2.0), pos2(x + 2.0, low)), v);
        }
        let fr = Rect::from_min_max(pos2(r.right() - 76.0, r.top() + 2.0), pos2(r.right() - 6.0, low));
        let (v, c) = self.shown(Target::Master, self.master());
        if let Some(n) = fader(ui, fr, Id::new("master"), v, c.unwrap_or(SKY), "Master") {
            self.set_value(Target::Master, n);
        }
        fit(ui.painter(), pos2(fr.center().x, low + 19.0), Align2::CENTER_CENTER, self.t("รวม", "Master"), plain(13.5), ink(), 76.0);
        if !self.taken.is_empty() {
            let q = Rect::from_min_size(pos2(r.left() + 4.0, low + 6.0), vec2(col + 28.0, 26.0));
            if key(ui, q, Icon::None, self.t("คืนออโตเมชัน", "Resync"), ink(), Some(GREEN), true).clicked() {
                self.taken.clear();
            }
        }
    }
    fn pads(&mut self, ui: &mut Ui, r: Rect) {
        let Some(s) = self.song().cloned() else { return };
        let on = self.audio.sh.pad_on.load(Relaxed);
        self.bus_channel(ui, Rect::from_min_size(r.min, vec2(104.0, r.height())), B_PAD);
        let r = Rect::from_min_max(r.min + vec2(124.0, 0.0), r.max);
        // sound on the left, link on the right
        let sound = s.pad_sound.unwrap_or(self.st.pad_sound).min(PAD_SOUNDS.len() - 1);
        let bar = Rect::from_min_size(r.min, vec2(r.width() - 112.0, 40.0));
        plate(ui.painter(), bar, face(), hair(), 5.0);
        let w = bar.width() / PAD_SOUNDS.len() as f32;
        for (i, n) in PAD_SOUNDS.iter().enumerate() {
            let q = Rect::from_min_size(bar.min + vec2(i as f32 * w, 0.0), vec2(w, bar.height())).shrink(4.0);
            let b = ui.interact(q, Id::new(("pad sound", i)), Sense::click());
            b.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, i == sound, *n));
            if i == sound || b.hovered() {
                ui.painter().rect_filled(q, 4.0, grey(if i == sound { 0x36 } else { 0x24 }));
            }
            ui.painter().text(q.center(), Align2::CENTER_CENTER, *n, plain(14.0), if i == sound { strong() } else { dim() });
            if b.clicked() {
                if let Some(x) = self.song_mut() {
                    x.pad_sound = Some(i);
                }
            }
        }
        let q = Rect::from_min_max(pos2(bar.right() + 12.0, bar.top()), pos2(r.right(), bar.bottom()));
        if key(ui, q, Icon::None, self.t("ตามเพลง", "LINK"), dim(), self.st.pad_linked.then_some(GREEN), true).clicked() {
            self.st.pad_linked = !self.st.pad_linked;
        }
        let g = Rect::from_min_max(r.min + vec2(0.0, 54.0), pos2(r.right(), r.bottom() - 8.0));
        let auto = if s.minor { (s.key + 3) % 12 } else { s.key };
        let now = s.pad_key.unwrap_or(auto);
        let gap = 12.0;
        let sz = vec2((g.width() - 5.0 * gap) / 6.0, (g.height() - gap) / 2.0);
        // black keys above the white ones, near where a piano has them
        for (n, k) in [1u8, 3, 6, 8, 10, 11, 0, 2, 4, 5, 7, 9].into_iter().enumerate() {
            let q = Rect::from_min_size(g.min + vec2((n % 6) as f32 * (sz.x + gap), (n / 6) as f32 * (sz.y + gap)), sz);
            let resp = ui.interact(q, Id::new(("pad", k)), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, KEYS[k as usize]));
            let (lit, mine) = (on && k == now, k == now);
            let p = ui.painter();
            let fill = if lit { grey(0x38) } else if resp.hovered() { grey(0x22) } else { face() };
            plate(p, q, fill, if lit { strong() } else if mine { grey(0x6a) } else { hair() }, 5.0);
            p.text(q.center(), Align2::CENTER_CENTER, KEYS[k as usize], plain(20.0), if lit { strong() } else { grey(0xa6) });
            if k == auto {
                line(p, q.center_bottom() - vec2(0.0, 9.0), Align2::CENTER_BOTTOM, self.t("คีย์ของเพลง", "Song key"), plain(11.0), deep(GREEN), sz.x);
            }
            if resp.clicked() {
                if lit {
                    self.act(Action::Pad);
                } else {
                    self.pad_key(k);
                }
            }
        }
    }
}
