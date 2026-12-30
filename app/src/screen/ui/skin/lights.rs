//! "Stage lights": the name of this section as large as it goes, how many bars are left of it, and a cell for every beat, all in the
//! section's own colour on a dark stage. It has no waveform: it is there to be read from where one plays.
use super::edit::Inks;
use super::sides::BAR;
use super::tape::*;
use super::*;

/// What colour a section lights up in.
fn hue(k: Kind) -> Color32 {
    let [r, g, b] = if light() {
        // the same colours, dark enough for a light ground
        match k {
            Kind::Intro => [14, 106, 126],
            Kind::Verse => [132, 42, 148],
            Kind::PreChorus => [118, 98, 0],
            Kind::Chorus | Kind::PostChorus => [172, 86, 0],
            Kind::Bridge => [180, 34, 68],
            Kind::Interlude | Kind::Instrumental | Kind::Solo => [36, 82, 186],
            Kind::Breakdown | Kind::Turnaround => [128, 74, 40],
            Kind::Refrain | Kind::Rap => [16, 114, 68],
            Kind::Tag | Kind::Vamp => [66, 114, 20],
            _ => [84, 92, 106],
        }
    } else {
        k.color()
    };
    Color32::from_rgb(r, g, b)
}
/// The stage itself.
pub fn ground() -> Color32 {
    if light() { paper(205) } else { c(0x0d) }
}
/// A beat that is over.
pub fn gone() -> Color32 {
    if light() { paper(0xc1) } else { c(0x19) }
}
/// A light in the colour of a section, turned up as far as `a`.
pub fn lamp(k: Kind, a: f32) -> Color32 {
    mix(ground(), hue(k), a)
}
/// The place of the section that follows, and the words on it: brighter over the last four bars, with `left` of them to go. The words
/// keep their one colour and the light stays under half, so that they are never harder to read than before.
fn coming(k: Kind, left: Option<f32>) -> (Color32, Color32) {
    (lamp(k, left.map_or(0.24, |l| (0.32 + (4.0 - l) * 0.035).clamp(0.32, 0.46))), c(0xe6))
}

/// The sizes of everything, by the window.
struct Lay {
    tiny: bool,
    songs: f32,
    /// the name of the section, and the number beside it
    big: f32,
    size: f32,
    beats: f32,
    next: f32,
    /// the keys on the left
    keys: f32,
    gap: f32,
}
impl Lay {
    fn new(all: Vec2) -> Self {
        let tiny = all.x < NARROW || all.y < 790.0;
        let pick = |a: f32, b: f32| if tiny { b } else { a };
        // a large window has room for larger letters
        let more = ((all.y - 840.0) * 0.5).clamp(0.0, 90.0);
        Self { tiny, songs: pick(40.0, 34.0), big: pick(232.0 + more, 150.0), size: pick(if more > 60.0 { 280.0 } else if more > 25.0 { 240.0 } else { 216.0 }, 150.0), beats: pick(76.0, 54.0), next: pick(252.0, 190.0), keys: pick(240.0, 190.0), gap: pick(24.0, 16.0) }
    }
}

impl App {
    pub(super) fn lights(&mut self, ui: &mut Ui, all: Rect) -> f32 {
        let l = Lay::new(all.size());
        let p = ui.painter().clone();
        p.rect_filled(all, 0.0, ground());
        self.top_bar(ui, all.with_max_y(all.top() + BAR));
        let (x0, w) = (all.left() + 14.0, all.width() - 28.0);
        let row = |y: f32, h: f32| Rect::from_min_size(pos2(x0, y), vec2(w, h));
        let songs = row(all.top() + BAR + if l.tiny { 0.0 } else { 3.0 }, l.songs);
        spot(ui, Spot::Songs, songs);
        self.song_line(ui, songs, if l.tiny { 15.0 } else { 17.0 });

        let big = row(songs.bottom() + if l.tiny { 2.0 } else { 6.0 }, l.big);
        let beats = row(big.bottom() + 6.0, l.beats);
        let pins = row(beats.bottom() + 2.0, 18.0);
        let rule = row(beats.bottom() + if l.tiny { 22.0 } else { 24.0 }, 34.0);
        let h = self.here();
        let edit = self.edit != Edit::Off;
        let me = h.as_ref().map_or(0, |h| if edit { self.in_hand(h) } else { h.e });
        if let Some(h) = h.as_ref().filter(|_| edit) {
            // a section is cut by its sound, so here there is a waveform after all
            let kind = h.s.sections[me].kind;
            let name = if l.tiny { 50.0 } else { 96.0 };
            let tape = self.tape_of(self.cur);
            self.edit_names(ui, row(songs.bottom(), name), h, me, if l.tiny { (44.0, 15.0) } else { (88.0, 20.0) }, lamp(kind, 0.76), false);
            let inks = Inks { back: lamp(kind, 0.13), out: c(0x17), wave: [lamp(kind, 0.4), lamp(kind, 0.72)], far: [c(0x3d), c(0x4e)], lines: [lamp(kind, 0.36), lamp(kind, 0.2)] };
            let y = songs.bottom() + name;
            self.cut_strip(ui, row(y, pins.bottom() - y), h, &tape, me, &inks);
            self.rule(ui, rule, h, me);
        } else if let Some(h) = &h {
            let now = beats.with_max_x(beats.right() - 6.0 - l.next);
            spot(ui, Spot::Now, big);
            self.big_name(&p, big, &l, h);
            self.beat_cells(ui, now, h);
            self.next_cell(ui, beats.with_min_x(now.right() + 6.0), h);
            let sec = &h.s.sections[h.e];
            let k = now.width() as f64 / sec.len().max(0.01);
            // a song that was picked meanwhile takes the place of the cues and of the whole song for a while
            if !self.peek_line(ui, Rect::from_min_max(pos2(x0, beats.bottom() + 5.0), rule.right_bottom() + vec2(0.0, 8.0))) {
                self.pin_row(ui, pins.with_max_x(now.right()), &h.s, h.e, |t| now.left() + ((t - sec.start) * k) as f32);
                self.rule(ui, rule, h, h.e);
            }
        } else if !self.hello {
            // the first window would cut it in two
            line(&p, big.center(), Align2::CENTER_CENTER, self.t("ลากไฟล์เสียงหรือโฟลเดอร์เพลงมาวางที่นี่ได้เลย", "Drop audio files or song folders here"), plain(21.0), less(), w);
        }

        // the keys on the left, the mixer beside them
        let foot = row(all.bottom() - 40.0, 30.0);
        let y = rule.bottom() + if l.tiny { 16.0 } else { 24.0 };
        let low = foot.top() - if l.tiny { 10.0 } else { 14.0 };
        let keys = Rect::from_min_max(pos2(x0, y), pos2(x0 + l.keys, low));
        self.lights_keys(ui, keys, &l, h.as_ref());
        let mix = Rect::from_min_max(pos2(keys.right() + l.gap, y), pos2(x0 + w, low));
        let room = match &h {
            Some(h) if edit => self.pane(ui, mix, h, me),
            _ => Some(mix),
        };
        if let Some(q) = room {
            spot(ui, Spot::Mixer, q);
            if self.mix == MixView::Tracks { self.desk(ui, q, c(0x8b), l.tiny) } else { self.upright(ui, q, if l.tiny { 6.0 } else { 10.0 }) }
        }

        self.pad_row(ui, foot.with_max_x(keys.right()), true);
        let end = self.views(ui, foot.with_min_x(mix.left()).shrink2(vec2(0.0, 1.0)));
        let w = if l.tiny { 210.0 } else { (mix.width() - 24.0) / 2.0 };
        self.master_row(ui, foot.with_min_x((foot.right() - w).max(end + 14.0)), c(0x8b));
        beats.top() - all.top()
    }
    fn big_name(&self, p: &Painter, r: Rect, l: &Lay, h: &Here) {
        let kind = h.s.sections[h.e].kind;
        let y = r.center().y;
        let wait = h.count || (!h.on && self.due().is_some());
        let room = match h.a.bars {
            _ if wait => {
                let (t, col) = self.left_text(h);
                line(p, pos2(r.right(), y), Align2::RIGHT_CENTER, &t, bold(30.0), col, r.width() * 0.3).width()
            }
            // it brightens when it is time to look up
            Some(n) => p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, n, bold(if n > 99 { l.size * 0.6 } else { l.size }), c(if n <= 4 { 0xb4 } else { 0x5f })).width(),
            None => {
                let z = l.size * 0.26;
                icon(p, Icon::Infinite, pos2(r.right() - z - 6.0, y), z, c(0x5f));
                z * 2.0 + 12.0
            }
        };
        // the edge of a large letter stands a little inside its own box, unless it leans
        let lean = h.a.now.starts_with(['A', 'J', 'T', 'V', 'W', 'Y']);
        large(p, pos2(r.left() - if lean { 0.0 } else { l.size * 0.05 }, y), Align2::LEFT_CENTER, &h.a.now, l.size, lamp(kind, 0.76), r.width() - room - 40.0);
    }
    /// A cell for every beat of this section: those gone by are out, this one is the brightest.
    fn beat_cells(&mut self, ui: &mut Ui, r: Rect, h: &Here) {
        let sec = &h.s.sections[h.e];
        let (from, len) = (h.s.section_start(h.e), sec.len().max(0.01));
        let e = ui.interact(r, Id::new("strip"), if h.on { Sense::hover() } else { Sense::click_and_drag() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Beats"));
        self.hold_at(&e, true, |m| from + (((m.x - r.left()) / r.width()) as f64).clamp(0.0, 0.9999) * len);
        let mut l = cells(&h.s, sec);
        let n = l.len() as f32;
        // a song that nobody has split has too many beats for a cell each
        if r.width() / n < 5.0 {
            l.retain(|b| b.1);
        }
        let firsts = l.iter().filter(|b| b.1).count() as f32;
        let gap = if firsts > 60.0 { 1.0 } else if firsts > 12.0 { 3.0 } else { 6.0 };
        let place = |t: f64| r.left() + r.width() * ((t - sec.start) / len) as f32;
        let t = sec.start + h.t - from + 0.02;
        let p = ui.painter();
        for (i, b) in l.iter().enumerate() {
            let next = l.get(i + 1);
            let (a, z) = (place(b.0), next.map_or(r.right(), |n| place(n.0) - if n.1 { gap } else { 1.0 }));
            let col = if next.is_some_and(|n| n.0 <= t) { gone() } else { lamp(sec.kind, if b.0 <= t { 0.92 } else { 0.36 }) };
            p.rect_filled(Rect::from_min_max(pos2(a, r.top()), pos2(z.max(a + 0.5), r.bottom())), 0.0, col);
        }
    }
    /// What follows, in its own colour: dim at first, and brighter with every beat of the last four bars.
    fn next_cell(&mut self, ui: &mut Ui, r: Rect, h: &Here) {
        let (t, col) = self.next_text(h);
        spot(ui, Spot::Next, r);
        let to = h.a.to.filter(|_| !h.s.endless()).filter(|i| *i < h.s.sections.len());
        let e = ui.interact(r, Id::new("next section"), if to.is_some() { Sense::click() } else { Sense::hover() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, to.is_some(), &t));
        let p = ui.painter();
        let (back, ink) = match h.a.over.and(h.a.next_kind).or(to.map(|i| h.s.sections[i].kind)) {
            Some(kind) => {
                let sec = &h.s.sections[h.e];
                let tempo = h.s.tempo_at(sec.end - 1e-3);
                let end = h.a.over.map_or(sec.end, |o| o.cut);
                let left = ((end - sec.start - h.part() as f64 * sec.len()) / tempo.bar_secs()) as f32;
                coming(kind, (h.on && h.a.bars.is_some_and(|b| b <= 4)).then_some(left))
            }
            None => (c(0x15), col),
        };
        p.rect_filled(r, 0.0, back);
        if let Some((song, part)) = self.two_lines(h) {
            let y = r.top() + r.height() * 0.3;
            line(p, pos2(r.left() + 16.0, y), Align2::LEFT_CENTER, &song, plain((r.height() * 0.24).clamp(12.0, 17.0)), ink, r.width() - 24.0);
            fit(p, pos2(r.left() + 16.0, r.top() + r.height() * 0.67), Align2::LEFT_CENTER, &part, bold((r.height() * 0.42).min(30.0)), ink, r.width() - 24.0);
            return;
        }
        let size = [34.0, 28.0, 23.0, 19.0, 16.0].into_iter().find(|z| *z < r.height() * 0.62 && wide(p, &t, bold(*z)) <= r.width() - 28.0).unwrap_or(15.0);
        line(p, pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, &t, bold(size), ink, r.width() - 24.0);
        if e.has_focus() {
            p.rect_stroke(r, 0.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if let Some(i) = to.filter(|_| e.clicked() && !h.a.again) {
            self.pick_section(i);
        }
    }
    /// The whole song as a row of lights with the names of its sections.
    pub(super) fn rule(&mut self, ui: &mut Ui, r: Rect, h: &Here, me: usize) {
        let k = r.width() as f64 / h.s.map_len().max(0.01);
        let p = ui.painter().clone();
        let mut t0 = 0.0;
        for (i, x) in h.s.sections.iter().enumerate() {
            let (a, b) = (r.left() + (t0 * k) as f32, r.left() + ((t0 + x.len()) * k) as f32);
            t0 += x.len();
            let on = if i == me { 0.95 } else if self.edit == Edit::Off && t0 <= h.t { 0.22 } else { 0.5 };
            p.rect_filled(Rect::from_min_max(pos2(a, r.bottom() - 5.0), pos2((b - 3.0).max(a + 1.0), r.bottom())), 0.0, lamp(x.kind, on));
        }
        for t in [h.s.start_point, h.s.end_point].into_iter().flatten() {
            let x = r.left() + (t * k) as f32;
            p.rect_filled(Rect::from_min_max(pos2(x - 1.0, r.bottom() - 9.0), pos2(x + 1.0, r.bottom())), 0.0, deep(PLAY));
        }
        self.parts(ui, r, 27.0, h, me, |_, now| c(if now { 0xe6 } else { 0x80 }));
        let x = r.left() + (h.t * k) as f32;
        p.rect_filled(Rect::from_min_max(pos2(x - 1.0, r.bottom() - 8.0), pos2(x + 1.0, r.bottom() + 3.0)), 0.0, say());
    }
    fn lights_keys(&mut self, ui: &mut Ui, r: Rect, l: &Lay, h: Option<&Here>) {
        let (a, b) = if l.tiny { (82.0, 46.0) } else { (116.0, 58.0) };
        let t = (r.width() - 8.0) / 3.0;
        let small = |i: f32| at(r.min, i * (t + 4.0), a + 4.0, t, b);
        self.play_keys(ui, [small(0.0), at(r.min, 0.0, 0.0, r.width(), a), small(1.0), small(2.0)], if l.tiny { 17.0 } else { 20.0 });
        let p = ui.painter().clone();
        let y = a + b + 4.0 + if l.tiny { 10.0 } else { 18.0 };
        self.times(&p, at(r.min, 0.0, y, r.width(), 40.0), if l.tiny { 25.0 } else { 32.0 }, h);
        let q = at(r.min, 0.0, y + 40.0 + if l.tiny { 0.0 } else { 6.0 }, r.width(), 24.0);
        let e = self.tempo_key_area(ui, q.expand2(vec2(6.0, 2.0)));
        let flash = self.beat_flash();
        if e.hovered() && !self.stage {
            p.rect_filled(e.rect, 3.0, veil(9));
        }
        if e.has_focus() {
            p.rect_stroke(e.rect, 3.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        let Some([key, bpm, num]) = self.tempo_texts() else { return };
        let font = plain(if l.tiny { 14.0 } else { 16.0 });
        let beat = if self.st.vu_metronome && self.playing() { mix(less(), say(), flash) } else { less() };
        p.text(q.left_center(), Align2::LEFT_CENTER, format!("{bpm} BPM"), font.clone(), beat);
        p.text(q.center(), Align2::CENTER_CENTER, num, font.clone(), less());
        line(&p, q.right_center(), Align2::RIGHT_CENTER, &self.tell(msg!("คีย์ {key}", "Key {key}", key)), font, less(), 90.0);
    }

    /// The songs in one line, with a sign between them for how one leads to the next.
    fn song_line(&mut self, ui: &mut Ui, r: Rect, size: f32) {
        const GAP: f32 = 44.0;
        let edit = self.edit != Edit::Off;
        let focus = self.pending.unwrap_or(self.cur);
        let jump = ui.data(|d| d.get_temp::<usize>(Id::new("tile_at"))) != Some(focus);
        let look = self.look_at.take();
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt("song line"));
        inner.set_clip_rect(r.expand2(vec2(6.0, 0.0)).intersect(ui.clip_rect()));
        let mut moved = None;
        ScrollArea::horizontal().id_salt("song line").auto_shrink(false).scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut inner, |ui| {
            let p = ui.painter().clone();
            // as wide as the longest of its words
            let go = self.go_words().into_iter().map(|l| wide(&p, l, plain(13.5))).fold(0.0, f32::max);
            let add = self.t("เพิ่มเพลง", "Add song");
            // the same room for a title whether it is up or not, so that none of them moves
            let ends: Vec<f32> = (0..self.set.songs.len()).map(|i| if edit { 24.0 } else if self.pending == Some(i) { go + 34.0 } else if i == self.cur && !self.stage { 26.0 } else { 0.0 }).collect();
            let wides: Vec<f32> = self.set.songs.iter().map(|s| wide(&p, &s.title, bold(size)).min(300.0) + 2.0).collect();
            let all: f32 = wides.iter().chain(&ends).sum::<f32>() + GAP * wides.len() as f32 + if self.stage { 0.0 } else { wide(&p, add, plain(size)) + 30.0 };
            let (a, _) = ui.allocate_exact_size(vec2(all, r.height()), Sense::hover());
            let mut x = a.left();
            let places: Vec<Rect> = wides.iter().zip(&ends).map(|(w, e)| { let q = Rect::from_min_size(pos2(x, a.top()), vec2(w + e, r.height())); x = q.right() + GAP; q }).collect();
            for (i, q) in places.iter().enumerate() {
                if (jump && i == focus) || look == Some(i) {
                    ui.scroll_to_rect(q.expand2(vec2(120.0, 0.0)), None);
                    ui.data_mut(|d| d.insert_temp(Id::new("tile_at"), focus));
                }
                self.song_word(ui, *q, i, wides[i], size, edit, GAP, &places, &mut moved);
            }
            if !self.stage {
                let q = Rect::from_min_size(pos2(x, a.top()), vec2(wide(&p, add, plain(size)) + 26.0, r.height()));
                spot(ui, Spot::Add, q);
                let e = ui.interact(q, Id::new("add song"), Sense::click());
                e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Add song"));
                let ink = if e.hovered() || e.has_focus() { say() } else { less() };
                icon(&p, Icon::Plus, pos2(q.left() + 6.0, q.center().y), 5.0, ink);
                line(&p, pos2(q.left() + 20.0, q.center().y), Align2::LEFT_CENTER, add, plain(size), ink, q.width());
                Popup::menu(&e).show(|ui| self.add_menu(ui));
            }
        });
        if let Some((from, to)) = moved {
            self.move_song(from, to);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn song_word(&mut self, ui: &mut Ui, r: Rect, i: usize, w: f32, size: f32, edit: bool, gap: f32, places: &[Rect], moved: &mut Option<(usize, usize)>) {
        let s = self.set.songs[i].clone();
        let (cur, wait) = (i == self.cur, self.pending == Some(i));
        let p = ui.painter().clone();
        let q = r.with_max_x(r.left() + w);
        let e = ui.interact(q.expand2(vec2(6.0, 0.0)), Id::new(("tile", s.id)), if edit { Sense::click_and_drag() } else { Sense::click() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &s.title));
        let (have, of, bad) = self.load_state(&s);
        let ink = if bad.is_some() { deep(RED) } else if cur { c(0xe6) } else if wait || e.hovered() { say() } else { less() };
        line(&p, q.left_center(), Align2::LEFT_CENTER, &s.title, if cur { bold(size) } else { plain(size) }, ink, w + 1.0);
        if have < of {
            let y = r.bottom() - 6.0;
            p.rect_filled(Rect::from_min_size(pos2(q.left(), y), vec2(w * have as f32 / of as f32, 2.0)), 0.0, less());
        }
        if e.has_focus() {
            p.rect_stroke(q.expand2(vec2(5.0, -4.0)), 3.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if e.clicked() && !edit {
            self.pick_song(i);
        }
        let about = match &bad {
            Some(b) => self.tell(b.clone()),
            None => format!("{}  {:.0} BPM  {}", key_name(s.key, s.minor), s.bpm, clock(s.map_len() * s.ratio())),
        };
        let m = pos2(r.right() - 9.0, r.center().y);
        if edit {
            let to = Id::new("tile_to");
            if let Some(h) = e.interact_pointer_pos().filter(|_| e.dragged()) {
                let at = places.iter().position(|q| h.x < q.center().x).unwrap_or(places.len());
                let x = places.get(at).map_or(places[places.len() - 1].right() + gap / 2.0, |q| q.left() - gap / 2.0);
                p.rect_filled(Rect::from_min_max(pos2(x - 1.5, r.top() + 4.0), pos2(x + 1.5, r.bottom() - 4.0)), 0.0, say());
                ui.data_mut(|d| d.insert_temp(to, if at > i { at - 1 } else { at }));
            }
            if e.drag_stopped() {
                *moved = ui.data(|d| d.get_temp::<usize>(to)).filter(|to| *to != i).map(|to| (i, to));
            }
            let b = ui.interact(Rect::from_center_size(m, vec2(26.0, r.height())), Id::new(("more", s.id)), Sense::click());
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Remove"));
            let col = if b.hovered() || b.has_focus() { deep(MUTE) } else { less() };
            for k in [-1.0, 1.0] {
                p.line_segment([m + vec2(-4.0, -4.0 * k), m + vec2(4.0, 4.0 * k)], stroke(1.4, col));
            }
            if b.clicked() {
                self.drop_song(i);
            }
        } else if wait {
            self.go_key(ui, r.with_min_x(q.right() + 10.0).shrink2(vec2(0.0, 5.0)));
        } else {
            e.on_hover_text(about);
            if cur && !self.stage {
                let b = ui.interact(Rect::from_center_size(m, vec2(26.0, r.height())), Id::new(("more", s.id)), Sense::click());
                b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Song settings"));
                icon(&p, Icon::Dots, m, 8.0, if b.hovered() { strong() } else { less() });
                if b.on_hover_text(self.t("ตั้งค่าเพลงนี้", "Song settings")).clicked() {
                    self.song_win = Some(s.id);
                }
            }
        }
        let m = pos2(r.right() + gap / 2.0, r.center().y);
        let b = ui.interact(Rect::from_center_size(m, vec2(28.0, r.height())), Id::new(("tr", s.id)), if self.stage { Sense::hover() } else { Sense::click() });
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, s.transition.name()));
        trans_icon(&p, s.transition, m, if b.hovered() && !self.stage { strong() } else if s.transition.runs_on() { mix(ground(), deep(PLAY), 0.75) } else { c(0x4e) });
        let b = b.on_hover_text(self.trans_text(s.transition));
        if !self.stage {
            self.trans_menu(&b, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::theme::{apart, put_on, THEMES};
    #[test]
    fn what_follows_can_be_read_until_it_comes() {
        for (k, t) in THEMES.iter().enumerate() {
            put_on(k);
            for kind in KINDS {
                for left in [None, Some(4.0), Some(3.0), Some(2.0), Some(1.0), Some(0.1), Some(0.0)] {
                    let (back, ink) = coming(kind, left);
                    let got = apart(back, ink);
                    assert!(got >= 4.5, "{} with {left:?} bars left, {}: {got:.1}", kind.title(), t.name.1);
                }
            }
            for (what, c) in [("a key", c(0x20)), ("the ground", ground())] {
                assert!(apart(less(), c) >= 4.5, "what can be pressed on {what}, {}: {:.1}", t.name.1, apart(less(), c));
            }
        }
    }
}
