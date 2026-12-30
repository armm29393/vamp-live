//! "Whole song": this section large on top, and below it the whole song as one line, tied together by a wedge. No track has a waveform
//! of its own: many of them at once are only restless.
use super::edit::Inks;
use super::sides::BAR;
use super::tape::*;
use super::*;

/// The sizes of everything, by the window.
struct Lay {
    tiny: bool,
    /// the songs, and the keys beside them
    list: f32,
    keys: f32,
    /// the row of a song, and the pad below them
    row: f32,
    pad: f32,
    /// this section and the next beside each other: the name above the sound
    name: f32,
    strip: f32,
    now: f32,
    next: f32,
    wedge: f32,
    band: f32,
    foot: f32,
}
impl Lay {
    fn new(all: Vec2, stage: bool) -> Self {
        let tiny = all.x < NARROW || all.y < 700.0;
        let pick = |a: f32, b: f32| if tiny { b } else { a };
        let (list, keys, next) = (pick(251.0, 196.0), pick(262.0, 210.0), pick(162.0, 110.0));
        Self {
            tiny,
            list,
            keys,
            row: if stage { pick(64.0, 52.0) } else { pick(52.0, 46.0) },
            pad: pick(138.0, 118.0),
            name: if stage { pick(128.0, 100.0) } else { pick(62.0, 48.0) },
            strip: if stage { pick(160.0, 112.0) } else { pick(178.0, 118.0) },
            now: all.x - list - 1.0 - keys - 14.0 - 10.0 - next,
            next,
            wedge: pick(20.0, 14.0),
            band: pick(92.0, 70.0),
            foot: pick(46.0, 42.0),
        }
    }
}
/// The names of the sections stand above the line of the whole song.
const NAMES: f32 = 26.0;

impl App {
    pub(super) fn whole(&mut self, ui: &mut Ui, all: Rect) -> f32 {
        let l = Lay::new(all.size(), self.stage);
        let p = ui.painter().clone();
        p.rect_filled(all, 0.0, c(0x1a));
        self.top_bar(ui, all.with_max_y(all.top() + BAR));
        let o = all.min + vec2(0.0, BAR);
        let edge = c(0x2b);
        p.rect_filled(at(o, l.list, 0.0, 1.0, all.height() - BAR), 0.0, edge);

        // on the left the songs, and the pad under them
        let pad = Rect::from_min_max(pos2(all.left(), all.bottom() - l.pad), pos2(all.left() + l.list, all.bottom()));
        self.song_list(ui, Rect::from_min_max(o, pos2(pad.right(), pad.top())), l.row);
        p.rect_filled(pad.with_max_y(pad.top() + 1.0), 0.0, edge);
        self.pad_row(ui, at(pad.min, 12.0, 10.0, l.list - 24.0, 26.0), false);
        self.piano(ui, Rect::from_min_max(pad.min + vec2(12.0, 43.0), pad.max - vec2(12.0, 11.0)));

        // the keys, with key, tempo and time under them
        let h = self.here();
        let k = o + vec2(l.list + 13.0, 11.0);
        let w = l.keys - 24.0;
        let (keys, low) = if self.stage {
            let (a, b) = if l.tiny { (66.0, 42.0) } else { (84.0, 48.0) };
            let t = (w - 8.0) / 3.0;
            let small = |i: f32| at(k, i * (t + 4.0), a + 4.0, t, b);
            ([small(0.0), at(k, 0.0, 0.0, w, a), small(1.0), small(2.0)], a + 4.0 + b)
        } else {
            let (a, [f, m, s]) = if l.tiny { (56.0, [38.0, 70.0, 33.0]) } else { (74.0, [46.0, 96.0, 42.0]) };
            ([at(k, 0.0, 0.0, f, a), at(k, f + 4.0, 0.0, m, a), at(k, f + m + 8.0, 0.0, s, a), at(k, f + m + s + 12.0, 0.0, s, a)], a)
        };
        self.play_keys(ui, keys, if self.stage { 17.0 } else { 14.0 });
        let y = low + 10.0;
        self.tempo_wells(ui, at(k, 0.0, y, w, 27.0), if l.tiny { [36.0, 80.0, 62.0] } else { [46.0, 96.0, 88.0] });
        let size = match (self.stage, l.tiny) {
            (true, false) => 34.0,
            (true, true) => 27.0,
            (false, false) => 26.0,
            _ => 21.0,
        };
        let y = y + 27.0 + if self.stage { 12.0 } else { 9.0 };
        self.times(&p, at(k, 2.0, y, w - 4.0, size * 1.3), size, h.as_ref());

        // this section and the next
        let block = l.name + l.strip;
        let x = o + vec2(l.list + 1.0 + l.keys, 0.0);
        let Some(h) = h else {
            let r = at(x, 0.0, l.name, l.now + 10.0 + l.next, l.strip);
            well(&p, r);
            line(&p, r.center(), Align2::CENTER_CENTER, self.t("ลากไฟล์เสียงหรือโฟลเดอร์เพลงมาวางที่นี่ได้เลย", "Drop audio files or song folders here"), plain(17.0), less(), r.width() - 20.0);
            return BAR + l.name + 4.0;
        };
        let tape = self.tape_of(self.cur);
        let edit = self.edit != Edit::Off;
        let me = if edit { self.in_hand(&h) } else { h.e };
        let [ends, part] = if edit {
            let all = l.now + 10.0 + l.next;
            self.edit_names(ui, at(x, 0.0, 0.0, all, l.name), &h, me, if l.tiny { (26.0, 14.0) } else { (32.0, 16.0) }, say(), l.tiny);
            let inks = Inks { back: c(0x12), out: c(0x1a), wave: [c(0x6f), c(0xb2)], far: [c(0x3d), c(0x4e)], lines: [c(0x30), c(0x1c)] };
            self.cut_strip(ui, at(x, 0.0, l.name, all, l.strip), &h, &tape, me, &inks)
        } else {
            spot(ui, Spot::Now, at(x, 0.0, 4.0, l.now, block - 4.0));
            spot(ui, Spot::Next, at(x, l.now + 10.0, 4.0, l.next, block - 4.0));
            self.names(&p, x, &l, &h);
            self.this_section(ui, at(x, 0.0, l.name, l.now, l.strip), &h, &tape);
            self.next_section(ui, at(x, l.now + 10.0, l.name, l.next, l.strip), &h, &tape, l.now);
            [(x.x, x.x + l.now), (0.0, 1.0)]
        };

        // the wedge, and the whole song under it
        let beam = if self.audio.sh.looping.load(Relaxed) > 0 { LOOP.gamma_multiply(0.12) } else { veil(14) };
        let band = at(o, l.list + 13.0, block + l.wedge, all.width() - l.list - 27.0, l.band);
        let y = o.y + block;
        // a song that was picked meanwhile takes their place for a while
        if !self.peek_line(ui, band.with_min_y(y + 6.0)) {
            let at_ = self.band(ui, band, &h, &tape, beam, me);
            // drawn out, the strip shows a part of the section, and the wedge leads to that part
            let at_ = (lerp(at_.0..=at_.1, part.0), lerp(at_.0..=at_.1, part.1));
            p.add(Shape::convex_polygon(vec![pos2(ends.0, y), pos2(ends.1, y), pos2(at_.1, band.top()), pos2(at_.0, band.top())], beam, Stroke::NONE));
            p.line_segment([pos2(ends.0, y), pos2(at_.0 + 0.5, band.top())], stroke(1.0, c(0x45)));
            p.line_segment([pos2(ends.1, y), pos2(at_.1 - 0.5, band.top())], stroke(1.0, c(0x45)));
        }

        // the mixer
        let y = band.bottom() + if l.tiny { 10.0 } else { 16.0 };
        let low = all.bottom() - l.foot;
        let desk = Rect::from_min_max(pos2(band.left(), y), pos2(band.right(), low - 8.0));
        if let Some(q) = if edit { self.pane(ui, desk, &h, me) } else { Some(desk) } {
            spot(ui, Spot::Mixer, q);
            self.desk(ui, q, deep(LEVEL), l.tiny);
        }

        p.rect_filled(Rect::from_min_max(pos2(o.x + l.list + 1.0, low), pos2(all.right(), low + 1.0)), 0.0, edge);
        let foot = Rect::from_center_size(pos2(band.center().x, low + l.foot / 2.0), vec2(band.width(), 30.0));
        let end = self.views(ui, foot.shrink2(vec2(0.0, 1.0)));
        let w = if l.tiny { 250.0 } else { (band.width() - 24.0) / 2.0 };
        self.master_row(ui, foot.with_min_x((foot.right() - w).max(end + 14.0)), deep(LEVEL));
        BAR + l.name + 4.0
    }
    /// What plays and what comes next, large enough to be seen from where one plays.
    fn names(&self, p: &Painter, x: Pos2, l: &Lay, h: &Here) {
        let y = x.y + l.name - if self.stage { 16.0 } else if l.tiny { 9.0 } else { 11.0 };
        let (big, mid, small) = match (self.stage, l.tiny) {
            (true, false) => (88.0, 40.0, 34.0),
            (true, true) => (62.0, 30.0, 25.0),
            (false, false) => (32.0, 20.0, 21.0),
            _ => (26.0, 17.0, 16.0),
        };
        // letters stand on one line, whatever their size
        let base = |size: f32| y + size * 0.24;
        let (t, col) = self.left_text(h);
        let w = line(p, pos2(x.x + l.now - 14.0, base(mid)), Align2::RIGHT_BOTTOM, &t, plain(mid), col, l.now * 0.5).width();
        large(p, pos2(x.x, base(big)), Align2::LEFT_BOTTOM, &h.a.now, big, say(), l.now - w - 34.0);
        let (mut t, col) = self.next_text(h);
        let room = l.next - 2.0;
        if let Some((song, part)) = self.two_lines(h) {
            line(p, pos2(x.x + l.now + 10.0, base(small) - small * 1.15), Align2::LEFT_BOTTOM, &song, plain((small * 0.62).max(13.0)), less(), room);
            t = part;
        }
        let size = [small, small * 0.85, small * 0.72, small * 0.6].into_iter().find(|z| wide(p, &t, plain(*z)) <= room).unwrap_or(small * 0.6);
        line(p, pos2(x.x + l.now + 10.0, base(size)), Align2::LEFT_BOTTOM, &t, plain(size), col, room);
    }
    fn this_section(&mut self, ui: &mut Ui, r: Rect, h: &Here, tape: &Tape) {
        let sec = &h.s.sections[h.e];
        let (from, len) = (h.s.section_start(h.e), sec.len().max(0.01));
        // only a song that stands still is moved by hand
        let e = ui.interact(r, Id::new("strip"), if h.on { Sense::hover() } else { Sense::click_and_drag() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Waveform"));
        self.hold_at(&e, true, |m| from + (((m.x - r.left()) / r.width()) as f64).clamp(0.0, 0.9999) * len);
        let cues = pins(&h.s).iter().any(|k| k.sec == sec.id);
        let body = r.with_max_y(r.bottom() - if cues { LANE } else { 0.0 });
        let p = ui.painter().with_clip_rect(body);
        p.rect_filled(body, 0.0, c(0x12));
        let pps = r.width() as f64 / len;
        let x = |t: f64| r.left() + ((t - sec.start) * pps) as f32;
        grid(&p, body, &bars(&h.s, sec.start, sec.end), x, [c(0x30), c(0x1c)], true);
        let slopes = self.slopes(&h.s);
        let part = |i: usize| { let l: Vec<_> = slopes.iter().filter(|f| f.i == i).collect(); move |t: f64| l.iter().map(|f| f.at(t)).product::<f32>() };
        let mut m = Mesh::default();
        let wave = body.with_min_y(body.top() + TOP).shrink2(vec2(0.0, 3.0));
        tape.draw(&mut m, wave, (r.left(), sec.start), (r.left(), r.right()), pps, [c(0x6f), c(0xb2)], part(h.e));
        p.add(m);
        let head = r.left() + ((h.t - from) * pps) as f32;
        p.rect_filled(body.with_max_x(head), 0.0, c(0x12).gamma_multiply(0.55));
        p.rect_filled(Rect::from_x_y_ranges(head - 1.0..=head + 1.0, body.y_range()), 0.0, if h.on { deep(PLAY) } else { say() });
        self.pin_row(ui, r.with_min_y(body.bottom()), &h.s, h.e, x);
    }
    /// The playhead goes where a hand holds it, on a bar with `snap` when that is chosen in the settings.
    pub(super) fn hold_at(&mut self, e: &Response, snap: bool, place: impl Fn(Pos2) -> f64) {
        if let Some(m) = e.interact_pointer_pos().filter(|_| e.is_pointer_button_down_on() || e.dragged()) {
            let t = place(m);
            let t = if snap && self.st.snap { self.song().map_or(t, |s| s.bar_near(t, None)) } else { t };
            (self.scroll, self.pushed, self.landing) = (Some(t), Some(0.0), None);
        } else if e.drag_stopped() || e.clicked() {
            self.pushed = None;
        } else if self.pushed.is_some() && !e.is_pointer_button_down_on() && e.ctx.dragged_id().is_none() && !e.ctx.input(|i| i.pointer.any_down()) {
            // let go where nobody saw it
            self.pushed = None;
        }
    }
    /// The first bars of what follows, fainter: the band sees what it is getting into. Pressed, it goes there.
    fn next_section(&mut self, ui: &mut Ui, r: Rect, h: &Here, tape: &Tape, wide: f32) {
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0.0, c(0x15));
        if let Some(o) = h.a.over {
            // the same of the song that comes, from the place it begins at. The key for it is with its name
            let e = ui.interact(r, Id::new("next section"), Sense::hover());
            e.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &h.a.next));
            let (s, tape) = (self.set.songs[o.song].clone(), self.tape_of(o.song));
            let (i, off) = s.locate(o.at + 1e-6);
            let sec = &s.sections[i];
            let pps = wide as f64 / (h.s.sections[h.e].len() * h.s.ratio()).max(0.01) * s.ratio();
            let from = sec.start + off;
            let x = |t: f64| r.left() + ((t - from) * pps) as f32;
            let end = sec.end.min(from + r.width() as f64 / pps);
            grid(&p, r, &bars(&s, from, end), x, [c(0x2b), c(0x1d)], true);
            let mut m = Mesh::default();
            tape.draw(&mut m, r.with_min_y(r.top() + TOP).shrink2(vec2(0.0, 3.0)), (r.left(), from), (r.left(), x(end).min(r.right())), pps, [c(0x3d), c(0x5b)], |_| 1.0);
            p.add(m);
            return;
        }
        let Some((i, sec)) = h.a.to.and_then(|i| Some((i, h.s.sections.get(i)?))).filter(|_| !h.s.endless()) else { return };
        let e = ui.interact(r, Id::new("next section"), Sense::click());
        let (l, _) = self.next_text(h);
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &l));
        // as wide as in this section, so that nothing changes its size when it moves over
        let pps = wide as f64 / h.s.sections[h.e].len().max(0.01);
        let x = |t: f64| r.left() + ((t - sec.start) * pps) as f32;
        let end = sec.end.min(sec.start + r.width() as f64 / pps);
        grid(&p, r, &bars(&h.s, sec.start, end), x, [c(0x2b), c(0x1d)], true);
        let mut m = Mesh::default();
        let wave = r.with_min_y(r.top() + TOP).shrink2(vec2(0.0, 3.0));
        tape.draw(&mut m, wave, (r.left(), sec.start), (r.left(), x(end).min(r.right())), pps, [c(0x3d), c(0x5b)], |_| 1.0);
        p.add(m);
        if e.has_focus() {
            p.rect_stroke(r, 0.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if e.clicked() && !h.a.again {
            self.pick_section(i);
        }
    }
    /// The whole song in one line with the names of its sections above. A section that is pressed waits for its turn; while editing it is
    /// chosen, or dragged to another place. The answer is where the section `me` lies.
    pub(super) fn band(&mut self, ui: &mut Ui, r: Rect, h: &Here, tape: &Tape, beam: Color32, me: usize) -> (f32, f32) {
        let s = &h.s;
        let k = r.width() as f64 / s.map_len().max(0.01);
        let wave = r.with_min_y(r.top() + NAMES);
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(wave, 0.0, c(0x12));
        let slopes = self.slopes(s);
        let mut m = Mesh::default();
        let (mut t0, mut here) = (0.0, (r.left(), r.left()));
        let place = |t: f64| r.left() + (t * k) as f32;
        for (i, x) in s.sections.iter().enumerate() {
            let (a, b) = (place(t0), place(t0 + x.len()));
            if i > 0 {
                p.rect_filled(Rect::from_min_max(pos2(a.round(), r.top() + 6.0), pos2(a.round() + 1.0, r.bottom())), 0.0, c(0x2c));
            }
            tape.draw(&mut m, wave.shrink2(vec2(0.0, 3.0)), (a, x.start), (a, b), k, [c(0x4e), c(0x7a)], |t| slopes.iter().filter(|f| f.i == i).map(|f| f.at(t)).product());
            if i == me {
                here = (a, b);
            }
            t0 += x.len();
        }
        p.add(m);
        for q in pins(s) {
            if let Some(i) = s.sections.iter().position(|x| x.id == q.sec) {
                shape(&p, q.kind, pos2(place(s.section_start(i) + q.off) + 3.0, r.bottom() - 6.0), 2.5, c(0x94));
            }
        }
        // where it begins and ends, when only a part of it is played
        for t in [s.start_point, s.end_point].into_iter().flatten() {
            p.rect_filled(Rect::from_x_y_ranges(place(t) - 1.0..=place(t) + 1.0, wave.y_range()), 0.0, deep(PLAY));
        }
        let head = place(h.t);
        p.rect_filled(wave.with_max_x(head), 0.0, c(0x12).gamma_multiply(0.55));
        p.rect_filled(Rect::from_x_y_ranges(here.0..=here.1, r.y_range()), 0.0, beam);
        for x in [here.0, here.1 - 1.0] {
            p.rect_filled(Rect::from_x_y_ranges(x..=x + 1.0, r.y_range()), 0.0, c(0x45));
        }
        p.rect_filled(Rect::from_x_y_ranges(head - 0.75..=head + 0.75, wave.y_range()), 0.0, if h.on { deep(PLAY) } else { say() });
        self.parts(ui, r, NAMES, h, me, |i, now| c(if now { 0xe6 } else if s.sections[i].kind == Kind::Chorus { 0xa9 } else { 0x83 }));
        here
    }
}
