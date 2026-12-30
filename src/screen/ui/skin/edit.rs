//! Changing a song in the two newer skins. Everything stays where it is while a song plays: the large strip shows the chosen section
//! with some of the recording around it and a grip at each end, the line of the whole song is there to choose and move sections, and
//! what belongs to the chosen tab stands where the mixer was.
use super::tape::*;
use super::*;
use crate::screen::panels::{beat_near, nudge, where_is};
use crate::screen::ui::fades::{curve_icon, trace};
use crate::screen::ui::trim::nearest_cut;

/// How wide a grip is, and how far outside it a hand still gets hold of it.
const GRIP: f32 = 12.0;
/// The keys of a panel, and what lies between two rows.
const KEY: f32 = 32.0;
/// How much of the chosen section always stays in the strip, and how far the strip can be drawn out: points to a second.
const KEEP: f64 = 48.0;
const MOST: f64 = WAVE_PPS * ZOOM.1 as f64;

/// What the strip is painted with: the ground, the recording outside the section, and the lines of bars and beats.
pub(super) struct Inks {
    pub back: Color32,
    pub out: Color32,
    pub wave: [Color32; 2],
    pub far: [Color32; 2],
    pub lines: [Color32; 2],
}
/// Something done to the chosen section.
enum Do {
    Move(usize),
    Split,
    Twice,
    Join,
    Drop,
}
/// The rows of a panel, from the top down.
struct Rows {
    r: Rect,
    y: f32,
    h: f32,
    gap: f32,
}
impl Rows {
    /// `n` rows in `r`, as far apart as there is room for.
    fn new(r: Rect, n: f32) -> Self {
        let h = (r.height() / n - 3.0).clamp(24.0, KEY);
        Self { r, y: r.top(), h, gap: ((r.height() - h * n) / (n - 1.0)).clamp(2.0, 8.0) }
    }
    fn next(&mut self) -> Rect {
        self.tall(1)
    }
    /// Several rows as one.
    fn tall(&mut self, n: usize) -> Rect {
        let q = Rect::from_min_size(pos2(self.r.left(), self.y), vec2(self.r.width(), self.h * n as f32 + 4.0 * (n - 1) as f32));
        self.y = q.bottom() + self.gap;
        q
    }
}
/// A name in front of the controls, and the room left for them.
fn named(p: &Painter, r: Rect, w: f32, name: &str, ink: Color32) -> Rect {
    fit(p, r.left_center(), Align2::LEFT_CENTER, name, plain(13.5), ink, w - 8.0);
    r.with_min_x(r.left() + w)
}
/// Places beside each other, 4 apart.
fn split(r: Rect, n: usize) -> impl Fn(usize) -> Rect {
    let w = (r.width() - 4.0 * (n - 1) as f32) / n as f32;
    move |i| at(r.min, i as f32 * (w + 4.0), 0.0, w, r.height())
}
/// A value with a key on each side for less and more. The answer is -1, 0 or 1.
fn step(ui: &mut Ui, r: Rect, id: Id, name: &str, value: &str) -> i32 {
    let k = r.height();
    let less = cap(ui, r.with_max_x(r.left() + k), id.with("-"), &format!("{name} −"), On::Say("−", 16.0), say(), None, true).clicked();
    let more = cap(ui, r.with_min_x(r.right() - k), id.with("+"), &format!("{name} +"), On::Say("+", 16.0), say(), None, true).clicked();
    let q = Rect::from_min_max(pos2(r.left() + k + 4.0, r.top()), pos2(r.right() - k - 4.0, r.bottom()));
    well(ui.painter(), q);
    fit(ui.painter(), q.center(), Align2::CENTER_CENTER, value, plain(13.5), say(), q.width() - 8.0);
    more as i32 - less as i32
}
/// The same for a number, which can be dragged and typed as well.
fn figure(ui: &mut Ui, r: Rect, id: Id, name: &str, v: &mut u8, suffix: &str) {
    let k = r.height();
    if cap(ui, r.with_max_x(r.left() + k), id.with("-"), &format!("{name} −"), On::Say("−", 16.0), say(), None, *v > 0).clicked() {
        *v -= 1;
    }
    if cap(ui, r.with_min_x(r.right() - k), id.with("+"), &format!("{name} +"), On::Say("+", 16.0), say(), None, *v < 127).clicked() {
        *v += 1;
    }
    let q = Rect::from_min_max(pos2(r.left() + k + 4.0, r.top()), pos2(r.right() - k - 4.0, r.bottom()));
    well(ui.painter(), q);
    let mut c = ui.new_child(UiBuilder::new().max_rect(q).layout(Layout::left_to_right(Align::Center)).id_salt(id));
    bare(&mut c, q);
    number(&mut c, v, 0..=127, 0, 0.25, suffix);
}
/// Fields of egui without a look of their own: the ground under them is painted already.
fn bare(ui: &mut Ui, q: Rect) {
    let s = ui.style_mut();
    let w = &mut s.visuals.widgets;
    for w in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open, &mut w.noninteractive] {
        (w.weak_bg_fill, w.bg_fill, w.bg_stroke, w.expansion) = (Color32::TRANSPARENT, Color32::TRANSPARENT, Stroke::NONE, 0.0);
        w.fg_stroke.color = say();
    }
    s.visuals.extreme_bg_color = Color32::TRANSPARENT;
    s.visuals.text_edit_bg_color = Some(Color32::TRANSPARENT);
    s.visuals.selection.stroke = stroke(1.0, less());
    s.spacing.interact_size = q.size();
    s.spacing.button_padding = vec2(2.0, 0.0);
    s.text_styles.insert(TextStyle::Button, plain(13.5));
}

impl App {
    /// The section that is being changed: the one that was chosen, or else the one the playhead is in.
    pub(super) fn in_hand(&mut self, h: &Here) -> usize {
        let i = self.sel_sec.and_then(|id| h.s.sections.iter().position(|x| x.id == id)).unwrap_or(h.e);
        self.sel_sec = Some(h.s.sections[i].id);
        i
    }
    /// Chooses a section, and puts the playhead there while nothing plays.
    pub(super) fn choose(&mut self, i: usize) {
        let Some((id, a, b)) = self.song().and_then(|s| Some((s.sections.get(i)?.id, s.section_start(i), s.section_start(i + 1)))) else { return };
        self.sel_sec = Some(id);
        let t = self.at();
        if !self.playing() && !(a - 1e-3..b - 1e-3).contains(&t) {
            self.bring(a);
        }
    }
    /// How far an end of a section is from where it was in the recording's own order: "Cut 1 bar 2 beats".
    fn trimmed(&self, s: &Song, i: usize, front: bool, at: f64) -> String {
        let x = &s.sections[i];
        let end = |d: &Section| if front { d.start } else { d.end };
        let l = &s.default_sections;
        let home = l.iter().find(|d| d.id == x.id).map(end)
            .or_else(|| l.iter().flat_map(|d| [d.start, d.end]).find(|t| (t - at).abs() < 1e-3))
            .or_else(|| l.iter().find(|d| d.start <= (x.start + x.end) / 2.0 && d.end > (x.start + x.end) / 2.0).map(end))
            .unwrap_or(at);
        if (home - at).abs() < 1e-3 {
            return self.t("ไม่ตัด", "Not cut").into();
        }
        let long = self.long_in(s, home, at);
        let long = if long.is_empty() { format!("{:.2} s", (home - at).abs()) } else { long };
        self.tell(if front == (at > home) { msg!("ตัด {long}", "Cut {long}", long) } else { msg!("เพิ่ม {long}", "{long} more", long) })
    }

    /// Above the strip: what is being changed, and what can be done with all of it. `sizes` are of the name and of its length.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn edit_names(&mut self, ui: &mut Ui, r: Rect, h: &Here, i: usize, sizes: (f32, f32), ink: Color32, short: bool) {
        let (s, x) = (&h.s, &h.s.sections[i]);
        let n = s.sections.len();
        let near = |k: usize| self.part_name(s, k);
        let left = if i > 0 { self.tell(msg!("ย้ายไปก่อน {section}", "Move before {section}", section = near(i - 1))) } else { self.t("อยู่หน้าสุดแล้ว", "Already first").into() };
        let right = if i + 1 < n { self.tell(msg!("ย้ายไปหลัง {section}", "Move after {section}", section = near(i + 1))) } else { self.t("อยู่ท้ายสุดแล้ว", "Already last").into() };
        let joins = s.sections.get(i + 1).is_some_and(|b| (b.start - x.end).abs() < 1e-3);
        let splits = h.e == i && {
            let at = s.snap_bar(x.start + h.t - s.section_start(i));
            let bar = s.tempo_at(at).bar_secs() * 0.95;
            at - x.start >= bar && x.end - at >= bar
        };
        let long = |a: &'static str, b: &'static str| if short { b } else { a };
        let l = [
            (Do::Move(i.saturating_sub(1)), "move left", None, left, i > 0),
            (Do::Move(i + 1), "move right", None, right, i + 1 < n),
            (Do::Split, "split", Some(long(self.t("แบ่งที่หัวอ่าน", "Split at playhead"), self.t("แบ่ง", "Split"))), self.t("แบ่งท่อนนี้ที่หัวอ่าน แต่ละส่วนต้องยาวอย่างน้อย 1 ห้อง", "Splits this section at the playhead. Each part must be at least one bar long").into(), splits),
            (Do::Twice, "twice", Some(self.t("ทำซ้ำ", "Duplicate")), self.t("ใส่ท่อนนี้เพิ่มอีกรอบต่อท้ายตัวเอง", "Puts this section in once more, right after itself").into(), true),
            (Do::Join, "join", Some(long(self.t("รวมกับท่อนถัดไป", "Join with next"), self.t("รวม", "Join"))), if joins || i + 1 >= n { self.t("รวมกับท่อนถัดไป", "Join with next").into() } else { self.t("ท่อนถัดไปไม่ได้อยู่ติดกันในเพลงต้นฉบับ", "The next section isn't its neighbour in the recording").into() }, joins),
            (Do::Drop, "drop section", Some(self.t("ลบ", "Delete")), self.t("เอาท่อนนี้ออกจากเพลง", "Takes this section out of the song").into(), n > 1),
        ];
        let p = ui.painter().clone();
        let mut end = r.right();
        let mut todo = None;
        for (what, id, words, tip, free) in l.into_iter().rev() {
            let w = words.map_or(30.0, |t| wide(&p, t, plain(13.0)) + if short { 16.0 } else { 22.0 });
            let q = Rect::from_min_max(pos2(end - w, r.bottom() - 38.0), pos2(end, r.bottom() - 8.0));
            end = q.left() - 4.0;
            let e = cap(ui, q, Id::new(id), words.unwrap_or(&tip), On::Say(words.unwrap_or(""), 13.0), say(), None, free);
            if words.is_none() {
                let (d, ink) = (if id == "move left" { -1.0 } else { 1.0 }, if free { say() } else { c(0x4e) });
                let m = q.center();
                p.line_segment([m - vec2(d * 5.0, 0.0), m + vec2(d * 5.0, 0.0)], stroke(1.6, ink));
                p.add(Shape::line(vec![m + vec2(d, -4.0), m + vec2(d * 5.0, 0.0), m + vec2(d, 4.0)], stroke(1.6, ink)));
            }
            if e.on_hover_text(tip).clicked() {
                todo = Some(what);
            }
        }
        // letters stand on one line, whatever their size
        let base = |size: f32| r.bottom() - if sizes.0 > 60.0 { 14.0 } else { 10.0 } + size * 0.24;
        let room = end - r.left() - 12.0;
        let length = format!("{}  {}", self.long_in(s, x.start, x.end), clock(x.len() * s.ratio()));
        let w = wide(&p, &length, plain(sizes.1)) + 14.0;
        let name = self.part_name(s, i);
        let fits = wide(&p, &name, bold(21.0)) + w <= room;
        let q = large(&p, pos2(r.left(), base(sizes.0)), Align2::LEFT_BOTTOM, &name, sizes.0, ink, if fits { room - w } else { room });
        if fits {
            line(&p, pos2(q.right() + 14.0, base(sizes.1)), Align2::LEFT_BOTTOM, &length, plain(sizes.1), less(), w);
        }
        if let Some(what) = todo {
            self.alter(what, i, h.t);
        }
    }
    fn alter(&mut self, what: Do, i: usize, t: f64) {
        if let Do::Move(to) = what {
            return self.move_section(i, to);
        }
        self.new_step();
        let Some(s) = self.song_mut() else { return };
        let to = match what {
            Do::Split => {
                let (k, n) = (s.sections[i].kind, s.sections[i].num);
                if let Err(e) = s.add_section_at(t, k, n) {
                    let e = self.tell(e);
                    return self.say(e);
                }
                i + 1
            }
            Do::Twice => {
                s.duplicate_section(i);
                i + 1
            }
            Do::Join => {
                s.combine_with_next(i);
                i
            }
            _ => {
                s.remove_section(i);
                i.min(s.sections.len() - 1)
            }
        };
        // the picture goes there with it
        self.sel_sec = None;
        self.choose(to);
    }

    /// What of the recording is in the strip: the chosen section with some of what is around it, until two fingers move it or draw it
    /// larger. It goes along when the playhead leaves it, but never while a hand is at something.
    fn cut_sight(&mut self, ui: &Ui, r: Rect, h: &Here, i: usize) -> (f64, f64) {
        let (s, sec, w) = (&h.s, &h.s.sections[i], r.width() as f64);
        // while a grip is in the hand the picture stays where it was
        let (key, last) = (Id::new("cut window"), Id::new("cut head"));
        if let Some(v) = self.trim.filter(|t| t.sec == sec.id).and_then(|_| ui.data(|d| d.get_temp::<(f64, f64)>(key))) {
            return v;
        }
        let room = (s.tempo_at(sec.start + 1e-3).bar_secs() * 1.5).max(sec.len() * 0.17);
        let whole = (sec.start - room, sec.end + room);
        let (lo, hi) = (whole.0.min(0.0), whole.1.max(s.duration));
        let own = self.cut_view.filter(|v| v.0 == sec.id);
        let (mut from, mut len) = own.map_or((whole.0, whole.1 - whole.0), |v| (v.1, v.2 - v.1));
        let mut moved = own.is_some();
        let free = ui.ctx().dragged_id().is_none();
        // wherever the pointer is on the strip: a grip or a cue on top of it takes presses, not two fingers
        if free && ui.rect_contains_pointer(r) {
            let (d, z, m) = ui.input(|i| (i.smooth_scroll_delta.x as f64, i.zoom_delta() as f64, i.pointer.hover_pos()));
            if let Some(m) = m.filter(|_| d != 0.0 || z != 1.0) {
                // what is under the pointer stays there
                let k = ((m.x - r.left()) / r.width()) as f64;
                let to = (len / z).clamp(w / MOST.max(w / (whole.1 - whole.0) * 2.0), hi - lo);
                from += (len - to) * k - d * to / w;
                (len, moved) = (to, true);
            }
        }
        if moved {
            let t = (h.e == i).then(|| sec.start + h.t - s.section_start(i));
            let was = ui.data(|d| d.get_temp::<(u64, f64)>(last)).filter(|l| l.0 == sec.id).map(|l| l.1);
            let seen = |t: f64| t >= from && t <= from + len;
            if let (Some(t), Some(was), true) = (t, was, free) {
                if !seen(t) && (t - was).abs() > 1e-6 && (seen(was) || !h.on) {
                    from = t - len * 0.06;
                }
            }
            let keep = (KEEP * len / w).min(sec.len());
            from = from.clamp(sec.start + keep - len, sec.end - keep).min(hi - len).max(lo);
            self.cut_view = Some((sec.id, from, from + len));
        }
        ui.data_mut(|d| {
            d.insert_temp(key, (from, from + len));
            if h.e == i { d.insert_temp(last, (sec.id, sec.start + h.t - s.section_start(i))) } else { d.remove::<(u64, f64)>(last) }
        });
        (from, from + len)
    }
    /// The chosen section with some of the recording around it, in `r` with the lane for cues at its foot. The answer is where it
    /// begins and ends on the screen, and which part of it that is, from 0 to 1.
    pub(super) fn cut_strip(&mut self, ui: &mut Ui, r: Rect, h: &Here, tape: &Tape, i: usize, inks: &Inks) -> [(f32, f32); 2] {
        let s = &h.s;
        let sec = &s.sections[i];
        let body = r.with_max_y(r.bottom() - LANE);
        let held = self.trim.filter(|t| t.sec == sec.id);
        let (from, to) = self.cut_sight(ui, r, h, i);
        let pps = r.width() as f64 / (to - from).max(0.01);
        let x = |t: f64| r.left() + ((t - from) * pps) as f32;

        // the playhead goes to the beat that is pressed
        let e = ui.interact(body, Id::new("strip"), if h.on { Sense::hover() } else { Sense::click_and_drag() });
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Waveform"));
        let begins = s.section_start(i);
        let beats: Vec<f64> = s.beats().into_iter().map(|b| b.0).filter(|b| *b > sec.start - 1e-3 && *b < sec.end - 1e-3).collect();
        self.hold_at(&e, false, |m| {
            let t = from + (m.x - r.left()) as f64 / pps;
            begins + beats.iter().copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).map_or(0.0, |b| (b - sec.start).max(0.0))
        });

        // its two ends
        let (mut a, mut b) = held.map_or((sec.start, sec.end), |t| if t.front { (t.to, sec.end) } else { (sec.start, t.to) });
        let (mut done, mut gone) = (false, held.is_some_and(|t| !t.grab.is_nan()));
        let mut hot = [false; 2];
        let grips = self.edit == Edit::Sections;
        for (k, front) in [true, false].into_iter().enumerate().filter(|_| grips) {
            let (edge, d) = if front { (x(a), -1.0) } else { (x(b), 1.0) };
            let (near, far) = (edge - d * 5.0, edge + d * (GRIP + 7.0));
            let at = Rect::from_x_y_ranges(near.min(far)..=near.max(far), body.y_range());
            // out of the picture there is nothing to get hold of
            if !at.intersects(body) && held.is_none_or(|t| t.front != front) {
                continue;
            }
            let g = ui.interact(at.intersect(body), Id::new(("trim", front)), Sense::drag());
            let tip = if front { self.t("ลากเพื่อตัดต้นท่อน ทีละจังหวะ", "Drag to trim the start, by the beat") } else { self.t("ลากเพื่อตัดท้ายท่อน ทีละจังหวะ", "Drag to trim the end, by the beat") };
            g.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, tip));
            hot[k] = g.hovered() || g.dragged();
            if hot[k] {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            let Some(m) = g.interact_pointer_pos() else {
                let _ = if held.is_none() { g.on_hover_text(tip) } else { g };
                continue;
            };
            let now = if front { sec.start } else { sec.end };
            if g.drag_started() {
                self.trim = Some(Trim { sec: sec.id, front, to: now, grab: ui.input(|i| i.pointer.press_origin()).unwrap_or(m).x - x(now) });
            }
            if let Some(t) = &mut self.trim {
                t.to = nearest_cut(s, sec, front, from + (m.x - t.grab - r.left()) as f64 / pps);
                (a, b) = if front { (t.to, sec.end) } else { (sec.start, t.to) };
            }
            done |= g.drag_stopped();
            gone &= !g.dragged() && !done;
        }

        // the recording runs on underneath; what is in the section stands out of it
        let p = ui.painter().with_clip_rect(body);
        let (xa, xb) = (x(a), x(b));
        // as much of it as is in the picture
        let (ia, ib) = (xa.clamp(r.left(), r.right()), xb.clamp(r.left(), r.right()));
        let wave = body.with_min_y(body.top() + TOP).shrink2(vec2(0.0, 3.0));
        p.rect_filled(body, 0.0, inks.out);
        p.rect_filled(Rect::from_x_y_ranges(xa..=xb, body.y_range()), 0.0, inks.back);
        let mut m = Mesh::default();
        for (u, v) in [(body.left(), ia), (ib, body.right())] {
            if v > u {
                tape.draw(&mut m, wave, (r.left(), from), (u, v), pps, inks.far, |_| 1.0);
            }
        }
        p.add(m);
        grid(&p, Rect::from_x_y_ranges(xa - 1.0..=xb, body.y_range()), &bars(s, a, b), x, inks.lines, true);
        let slopes: Vec<_> = self.slopes(s).into_iter().filter(|f| f.i == i).collect();
        let mut m = Mesh::default();
        tape.draw(&mut m, wave, (r.left(), from), (ia, ib), pps, inks.wave, |t| slopes.iter().map(|f| f.at(t)).product());
        p.add(m);
        for f in slopes.iter().filter(|f| f.tip != f.edge) {
            p.add(Shape::line(trace(pos2(x(f.edge), wave.bottom() - 2.0), pos2(x(f.tip), wave.top() + 2.0), f.curve), stroke(1.5, say())));
        }
        if h.e == i {
            let u = x(sec.start + h.t - begins);
            p.rect_filled(Rect::from_x_y_ranges(u - 1.0..=u + 1.0, body.y_range()), 0.0, if h.on { deep(PLAY) } else { say() });
        }
        if grips {
            // every beat an end can go to
            if self.trim.is_some() {
                for t in s.cuts() {
                    let u = x(t);
                    if u > body.left() && u < body.right() {
                        p.rect_filled(Rect::from_min_max(pos2(u, body.bottom() - 7.0), pos2(u + 1.0, body.bottom())), 0.0, veil(90));
                    }
                }
            }
            for (edge, d, hot) in [(xa, -1.0, hot[0]), (xb, 1.0, hot[1])] {
                let q = Rect::from_x_y_ranges((edge + d * GRIP).min(edge)..=(edge + d * GRIP).max(edge), body.y_range());
                p.rect_filled(q, 0.0, c(if hot { 0xa9 } else { 0x83 }));
                for k in [-2.0, 1.0] {
                    p.rect_filled(Rect::from_center_size(q.center() + vec2(k + 0.5, 0.0), vec2(1.0, 16.0)), 0.0, c(0x2b));
                }
            }
        }
        // the hand is gone without having let go
        if gone {
            self.trim = None;
        }
        if let Some(t) = self.trim {
            let l = self.trimmed(s, i, t.front, t.to);
            let w = wide(&p, &l, bold(13.0)) + 20.0;
            tag(&p, pos2(x(t.to) + if t.front { 14.0 + w / 2.0 } else { -14.0 - w / 2.0 }, body.bottom() - 22.0), &l, body);
            if done {
                self.trim = None;
                if t.to != if t.front { sec.start } else { sec.end } {
                    self.new_step();
                    let cut = self.song_mut().and_then(|s| s.trim_to(i, a, b));
                    self.cues_gone(cut.unwrap_or(0));
                }
            }
        }
        self.pin_row(ui, r.with_min_y(body.bottom()), s, i, x);
        [(ia, ib), ((ia - xa) / (xb - xa).max(0.01), (ib - xa) / (xb - xa).max(0.01))]
    }

    /// What belongs to the chosen tab. The answer is the room left for the mixer, which automation is made with.
    pub(super) fn pane(&mut self, ui: &mut Ui, r: Rect, h: &Here, i: usize) -> Option<Rect> {
        match self.edit {
            Edit::Auto => return Some(self.pane_auto(ui, r, h)),
            Edit::Midi | Edit::Voice => self.pane_cues(ui, r, h, i),
            _ => self.pane_section(ui, r, h, i),
        }
        None
    }
    fn pane_section(&mut self, ui: &mut Ui, r: Rect, h: &Here, i: usize) {
        let lang = self.st.lang;
        let p = ui.painter().clone();
        let between = if r.width() < 860.0 { 18.0 } else { 26.0 };
        let w = (r.width() - between * 2.0) / 3.32;
        let cols = [at(r.min, 0.0, 0.0, w * 1.32, r.height()), at(r.min, w * 1.32 + between, 0.0, w, r.height()), at(r.min, w * 2.32 + between * 2.0, 0.0, w, r.height())];
        let mut x = h.s.sections[i].clone();

        // what it is called: keys and no menu, as a song that was just brought in has many sections to name
        let l = Rows::new(cols[0], 6.0);
        let step_y = l.h + 4.0;
        for (k, kind) in KINDS.into_iter().enumerate() {
            let q = split(at(cols[0].min, 0.0, (k / 4) as f32 * step_y, cols[0].width(), l.h), 4)(k % 4);
            let on = x.kind == kind;
            let name = if kind == Kind::Blank { if h.s.is_bare() { h.s.bare_name() } else { lang.words(kind.words()) } } else { kind.title() };
            let e = flat(ui, q, Id::new(("kind", k)), name, if on { bold(13.0) } else { plain(13.0) }, on, picked(), true);
            if e.clicked() {
                x.kind = kind;
            }
            if let Some(m) = lang.meaning(kind.words()).filter(|m| *m != name) {
                e.on_hover_text(m);
            }
        }
        let last = split(at(cols[0].min, 0.0, 5.0 * step_y, cols[0].width(), l.h), 4);
        let q = last(1).union(last(3));
        let name = self.t("เลขท่อน", "Number");
        let q = named(&p, q.with_min_x(q.left() + 8.0), wide(&p, name, plain(13.5)) + 12.0, name, less());
        let value = if x.num > 0 { x.num.to_string() } else { self.t("ไม่มีเลข", "None||no number").into() };
        x.num = (x.num as i32 + step(ui, q, Id::new("number"), name, &value)).clamp(0, 20) as u8;

        // how much of the recording it takes, and how it is played
        let mut l = Rows::new(cols[1], 6.0);
        let names = [self.t("ตัดหน้า", "Trim front"), self.t("ตัดท้าย", "Trim end"), self.t("ทีละ", "by")];
        let label = names.iter().map(|t| wide(&p, t, plain(13.5))).fold(56.0, f32::max) + 12.0;
        let mut cut = None;
        for (k, front) in [true, false].into_iter().enumerate() {
            let q = named(&p, l.next(), label, names[k], less());
            let value = self.trimmed(&h.s, i, front, if front { x.start } else { x.end });
            let d = step(ui, q, Id::new(("cut", front)), names[k], &value);
            if d != 0 {
                let n = d * if self.trim_beats { 1 } else { h.s.tempo_at(if front { x.start + 1e-3 } else { x.end - 1e-3 }).num as i32 };
                cut = Some(if front { (n, 0) } else { (0, n) });
            }
        }
        let q = named(&p, l.next(), label, names[2], less());
        let two = split(q, 2);
        for (k, name) in [self.t("ห้อง", "Bar"), self.t("จังหวะ", "Beat")].into_iter().enumerate() {
            if flat(ui, two(k), Id::new(("unit", k)), name, plain(13.0), self.trim_beats == (k == 1), picked(), true).clicked() {
                self.trim_beats = k == 1;
            }
        }
        let (yes, no) = (self.t("เปิด", "On||a switch"), self.t("ปิด", "Off||a switch"));
        for (k, (name, v)) in [(self.t("วนไม่จบ", "Infinite"), &mut x.infinite), (self.t("เสียงไกด์บอกท่อน", "Voice guide"), &mut x.guide), (self.t("นับเข้าเมื่อวน", "Count in on loop"), &mut x.count_in)].into_iter().enumerate() {
            let q = l.next();
            let key = q.with_min_x(q.right() - 62.0);
            fit(&p, q.left_center(), Align2::LEFT_CENTER, name, plain(13.5), less(), q.width() - 72.0);
            let e = ui.interact(key, Id::new(("flag", k)), Sense::click());
            e.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *v, name));
            let (back, ink) = if *v { picked() } else { (c(0x20), if e.hovered() { say() } else { less() }) };
            p.rect_filled(key, 2.0, back);
            fit(&p, key.center(), Align2::CENTER_CENTER, if *v { yes } else { no }, plain(13.0), ink, 56.0);
            if e.has_focus() {
                p.rect_stroke(key, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
            }
            if e.clicked() {
                *v = !*v;
            }
        }
        if x != h.s.sections[i] {
            if let Some(to) = self.song_mut().and_then(|s| s.sections.get_mut(i)) {
                *to = x;
            }
        }
        if let Some((front, back)) = cut {
            self.new_step();
            match self.song_mut().and_then(|s| s.trim_section(i, front, back)) {
                Some(n) => self.cues_gone(n),
                None => self.say(self.t("ตัดได้ไม่เกินความยาวเพลง และต้องเหลืออย่างน้อย 1 จังหวะ", "It has to stay inside the song and keep one beat")),
            }
        }

        // how the music comes in and goes out, wherever in the song that is
        let mut l = Rows::new(cols[2], 6.0);
        let names = [self.t("เฟดเข้า", "Fade in"), self.t("เฟดออก", "Fade out")];
        let places = [false, true].map(|out| h.s.fade_room(out).map(|r| (r.0, self.tell(msg!("ที่ {section}", "in {section}", section = self.part_name(&h.s, r.0))))));
        // one width for both, so that their keys stand under each other
        let most = names.iter().map(|n| wide(&p, n, plain(13.5))).chain(places.iter().flatten().map(|x| wide(&p, &x.1, plain(12.5)))).fold(0.0, f32::max);
        let label = most.min(cols[2].width() * 0.36) + 12.0;
        for ((out, name), place) in [false, true].into_iter().zip(names).zip(places) {
            let Some((at_, place)) = place else { continue };
            let secs = h.s.fade(out);
            let q = named(&p, l.next(), label, name, less());
            let d = step(ui, q, Id::new(("fade", out)), name, &self.fade_text(&h.s, out, secs));
            let q = l.next();
            fit(&p, q.left_center(), Align2::LEFT_CENTER, &place, plain(12.5), least(), label - 8.0);
            let four = split(q.with_min_x(q.left() + label), 4);
            let mut shape = None;
            for (k, curve) in CURVES.into_iter().enumerate() {
                let q = four(k);
                let on = secs > 0.0 && h.s.fade_curves[out as usize] == curve;
                let words = lang.words(curve.words());
                let e = ui.interact(q, Id::new(("curve", out, k)), Sense::click());
                e.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, format!("{name} · {words}")));
                let (back, ink) = if on { picked() } else { (c(0x20), if e.hovered() { say() } else { less() }) };
                p.rect_filled(q, 2.0, back);
                curve_icon(&p, Rect::from_center_size(q.center(), vec2(18.0, 12.0)), curve, out, ink);
                if e.has_focus() {
                    p.rect_stroke(q, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
                }
                if e.on_hover_text(words).clicked() {
                    shape = Some(curve);
                }
            }
            if d == 0 && shape.is_none() {
                continue;
            }
            let bar = h.s.tempo_at(h.s.sections[at_].start + 1e-3).num as i32;
            let by = if self.trim_beats { 1 } else { bar };
            self.new_step();
            if let Some(s) = self.song_mut() {
                if d != 0 {
                    s.step_fade(out, d * by);
                }
                if let Some(c) = shape {
                    s.fade_curves[out as usize] = c;
                    // a shape alone changes nothing: two bars of it are heard
                    if secs <= 0.0 {
                        s.step_fade(out, 2 * bar);
                    }
                }
            }
            // what was changed is shown
            self.choose(at_);
        }
    }

    /// Where a cue stands, in words.
    fn place_name(&self, s: &Song, sec: u64, off: f64) -> String {
        where_is(s, sec, off).replace(" · ", " ")
    }
    /// The key that adds a cue, which says where it would go. While the song plays that changes all the time.
    fn add_words(&self, h: &Here) -> String {
        match beat_near(&h.s, h.t).filter(|_| !h.on) {
            Some((sec, off)) => self.tell(msg!("เพิ่มที่ {place}", "Add at {place}", place = self.place_name(&h.s, sec, off))),
            None => self.t("เพิ่มที่หัวอ่าน", "Add at playhead").into(),
        }
    }
    fn add_cue(&mut self, kind: Edit, t: f64) {
        self.new_step();
        let copied = self.clip_auto.clone();
        let Some(s) = self.song_mut() else { return };
        let Some((section, offset)) = beat_near(s, t) else { return };
        let id = new_id();
        match kind {
            Edit::Midi => s.midi.push(MidiCue { id, section, offset, bus: 0, kind: MidiKind::Note, a: 60, b: 127, text: String::new(), not_in_loop: false }),
            Edit::Voice => {
                // the word used last is often wanted again
                let say = s.voice.last().map_or("Build".into(), |c| c.say.clone());
                s.voice.push(VoiceCue { id, section, offset, say, not_in_loop: false });
            }
            // with `Setlist`, what was copied is put there
            Edit::Setlist => {
                if let Some(c) = copied {
                    s.autos.push(AutoCue { id, section, offset, ..c });
                }
            }
            _ => {
                let name = format!("Cue {}", s.autos.len() + 1);
                s.autos.push(AutoCue { id, section, offset, name, beats: 4, items: vec![] });
            }
        }
        self.sel_sec = Some(section);
        self.choose_cue(if kind == Edit::Setlist { Edit::Auto } else { kind }, id);
    }
    /// All cues of a kind, in the order of the song.
    fn cues(&self, s: &Song, kind: Edit) -> Vec<(usize, Pin)> {
        let mut l: Vec<(usize, Pin)> = pins(s).into_iter().filter(|q| q.kind == kind).filter_map(|q| Some((s.sections.iter().position(|x| x.id == q.sec)?, q))).collect();
        l.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.off.total_cmp(&b.1.off)));
        l
    }
    /// A small key as wide as its words. `x` goes on behind it.
    fn small_key(&self, ui: &mut Ui, x: &mut f32, r: Rect, id: &str, words: &str) -> bool {
        let q = Rect::from_min_size(pos2(*x, r.top()), vec2(wide(ui.painter(), words, plain(13.0)) + 24.0, r.height()));
        *x = q.right() + 4.0;
        cap(ui, q, Id::new(id), words, On::Say(words, 13.0), say(), None, true).clicked()
    }
    /// The cues of the song on the left, and the chosen one on the right.
    fn pane_cues(&mut self, ui: &mut Ui, r: Rect, h: &Here, i: usize) {
        let midi = self.edit == Edit::Midi;
        let between = if r.width() < 860.0 { 18.0 } else { 26.0 };
        let w = (r.width() - between) / 2.12;
        let left = at(r.min, 0.0, 0.0, w * 1.12, r.height());
        let right = at(r.min, w * 1.12 + between, 0.0, w, r.height());

        let head = left.with_max_y(left.top() + KEY);
        let mut x = head.left();
        let words = self.add_words(h);
        if self.small_key(ui, &mut x, head, "add cue", &words) {
            self.add_cue(self.edit, h.t);
        }
        if midi {
            let sec = h.s.sections[i].id;
            if h.s.midi.iter().any(|c| c.section == sec) && self.small_key(ui, &mut x, head, "copy cues", self.t("คัดลอกทั้งท่อน", "Copy section's cues")) {
                self.clip = h.s.midi.iter().filter(|c| c.section == sec).cloned().collect();
                self.say(self.tell(msg!("คัดลอกแล้ว {n}", "Copied {n}", n = self.clip.len())));
            }
            if !self.clip.is_empty() && x < head.right() - 60.0 && self.small_key(ui, &mut x, head, "paste cues", self.t("วางในท่อนนี้", "Paste here")) {
                self.new_step();
                let (clip, len) = (self.clip.clone(), h.s.sections[i].len());
                if let Some(s) = self.song_mut() {
                    s.midi.extend(clip.into_iter().filter(|c| c.offset < len).map(|c| MidiCue { id: new_id(), section: sec, ..c }));
                }
            }
        }
        self.cue_list(ui, left.with_min_y(head.bottom() + 8.0), h);

        let some = if midi { self.sel_midi.is_some_and(|x| h.s.midi.iter().any(|c| c.id == x)) } else { self.sel_voice.is_some_and(|x| h.s.voice.iter().any(|c| c.id == x)) };
        if !some {
            let l = if midi { self.t("เลือกคิวเพื่อแก้", "Choose a cue to change it") } else { self.t("เลือกคิวเพื่อแก้ ควรวางก่อนถึงจุดจริงราว 2 ห้อง", "Choose a cue to change it. Put it about two bars ahead") };
            fit(ui.painter(), pos2(right.left(), right.top() + KEY / 2.0), Align2::LEFT_CENTER, l, plain(13.5), less(), right.width());
        } else if midi {
            self.one_midi(ui, right);
        } else {
            self.one_voice(ui, right, h.on);
        }
    }
    fn cue_list(&mut self, ui: &mut Ui, r: Rect, h: &Here) {
        let midi = self.edit == Edit::Midi;
        let l = self.cues(&h.s, self.edit);
        well(ui.painter(), r);
        if l.is_empty() {
            let t = if midi { self.t("เพลงนี้ยังไม่มีคิว MIDI", "This song has no MIDI cues yet") } else { self.t("เพลงนี้ยังไม่มีเสียงบอกคิว", "This song has no voice cues yet") };
            fit(ui.painter(), pos2(r.left() + 12.0, r.top() + 20.0), Align2::LEFT_CENTER, t, plain(13.5), less(), r.width() - 24.0);
            return;
        }
        let sel = if midi { self.sel_midi } else { self.sel_voice };
        // a chosen cue is brought into sight once
        let seen = Id::new("cue seen");
        let jump = ui.data(|d| d.get_temp::<Option<u64>>(seen)) != Some(sel);
        ui.data_mut(|d| d.insert_temp(seen, sel));
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r).id_salt("cue list"));
        inner.set_clip_rect(r.intersect(ui.clip_rect()));
        let mut hit = None;
        ScrollArea::vertical().id_salt("cue list").auto_shrink(false).show(&mut inner, |ui| {
            let (a, _) = ui.allocate_exact_size(vec2(r.width(), 30.0 * l.len() as f32), Sense::hover());
            for (k, (_, q)) in l.iter().enumerate() {
                let row = at(a.min, 0.0, k as f32 * 30.0, a.width(), 30.0);
                let on = sel == Some(q.id);
                if on && jump {
                    ui.scroll_to_rect(row, None);
                }
                if !ui.is_rect_visible(row) {
                    continue;
                }
                let place = self.place_name(&h.s, q.sec, q.off);
                let e = ui.interact(row, Id::new(("cue", q.id)), Sense::click());
                e.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, format!("{place} {}", q.text)));
                let p = ui.painter();
                if on || e.hovered() {
                    p.rect_filled(row, 0.0, if on { c(0x32) } else { veil(8) });
                }
                let ink = if on { say() } else { c(0xb4) };
                let y = row.center().y;
                let first = (row.width() * 0.34).min(150.0);
                line(p, pos2(row.left() + 12.0, y), Align2::LEFT_CENTER, &place, plain(13.0), ink, first - 18.0);
                let x = row.left() + first;
                if let Some(m) = h.s.midi.iter().find(|m| m.id == q.id && midi) {
                    p.text(pos2(x, y), Align2::LEFT_CENTER, MIDI_BUSES[m.bus.min(7)], plain(13.0), ink);
                    line(p, pos2(x + 72.0, y), Align2::LEFT_CENTER, &format!("{} {}", self.midi_word(m.kind), m.a), plain(13.0), ink, 92.0);
                    line(p, pos2(x + 168.0, y), Align2::LEFT_CENTER, &m.text, plain(13.0), less(), (row.right() - x - 176.0).max(1.0));
                } else {
                    p.text(pos2(x, y), Align2::LEFT_CENTER, &q.text, plain(13.0), ink);
                    let word = CUE_WORDS.iter().find(|w| w.1 == q.text).and_then(|w| self.st.lang.meaning(*w)).unwrap_or("");
                    line(p, pos2(x + 122.0, y), Align2::LEFT_CENTER, word, plain(13.0), less(), (row.right() - x - 130.0).max(1.0));
                }
                if e.has_focus() {
                    p.rect_stroke(row, 0.0, stroke(1.5, strong()), StrokeKind::Inside);
                }
                if e.clicked() {
                    hit = Some(q.id);
                }
            }
        });
        if let Some(id) = hit {
            self.choose_cue(self.edit, id);
        }
    }
    fn midi_word(&self, k: MidiKind) -> &'static str {
        match k {
            MidiKind::Note => self.t("โน้ต", "Note"),
            MidiKind::NoteOff => self.t("ปล่อยโน้ต", "Note off"),
            MidiKind::Cc => "CC",
            MidiKind::Program => "Program",
        }
    }
    /// Where a cue stands, with a key on each side that moves it by a beat.
    fn place_row(&mut self, ui: &mut Ui, r: Rect, label: f32, sec: u64, off: f64) -> Option<(u64, f64)> {
        let name = self.t("ตำแหน่ง", "Place");
        let q = if label > 0.0 { named(ui.painter(), r, label, name, less()) } else { r };
        let s = self.song()?;
        let place = self.place_name(s, sec, off);
        let d = step(ui, q, Id::new("place"), name, &place);
        let to = if d == 0 { None } else { nudge(self.song()?, sec, off, d as f64) }?;
        self.sel_sec = Some(to.0);
        Some(to)
    }
    fn one_midi(&mut self, ui: &mut Ui, r: Rect) {
        let Some(mut m) = self.sel_midi.and_then(|x| self.song()?.midi.iter().find(|c| c.id == x)).cloned() else { return };
        let was = m.clone();
        let mut l = Rows::new(r, 6.5);
        let p = ui.painter().clone();
        let memo = self.t("เตือนความจำ", "Label");
        let names = [self.t("ตำแหน่ง", "Place"), self.t("ส่งไปที่", "Send to"), self.t("ชนิด", "Kind"), memo];
        let label = names.iter().map(|t| wide(&p, t, plain(13.5))).fold(48.0, f32::max) + 12.0;
        if let Some(to) = self.place_row(ui, l.next(), label, m.section, m.offset) {
            (m.section, m.offset) = to;
        }
        let q = l.tall(2);
        let h = l.h;
        named(&p, q.with_max_y(q.top() + h), label, names[1], less());
        for (k, name) in MIDI_BUSES.into_iter().enumerate() {
            let q = split(at(q.min, label, (k / 4) as f32 * (h + 4.0), q.width() - label, h), 4)(k % 4);
            if flat(ui, q, Id::new(("bus", k)), name, plain(13.0), m.bus == k, picked(), true).clicked() {
                m.bus = k;
            }
        }
        let four = split(named(&p, l.next(), label, names[2], less()), 4);
        for (k, kind) in [MidiKind::Note, MidiKind::NoteOff, MidiKind::Cc, MidiKind::Program].into_iter().enumerate() {
            if flat(ui, four(k), Id::new(("midi", k)), self.midi_word(kind), plain(13.0), m.kind == kind, picked(), true).clicked() {
                m.kind = kind;
            }
        }
        let q = named(&p, l.next(), label, self.midi_word(m.kind), less());
        // middle C written as C3, as in most stage gear
        let note = if matches!(m.kind, MidiKind::Note | MidiKind::NoteOff) { format!("  {}{}", KEYS[m.a as usize % 12], m.a as i32 / 12 - 2) } else { String::new() };
        let two = split(q, 2);
        figure(ui, if m.kind == MidiKind::Program { q } else { two(0) }, Id::new("midi a"), self.midi_word(m.kind), &mut m.a, &note);
        if m.kind != MidiKind::Program {
            let q = two(1).with_min_x(two(1).left() + 6.0);
            figure(ui, q, Id::new("midi b"), self.t("ค่า", "Value"), &mut m.b, "");
        }
        let q = l.next();
        let (skip, off) = (self.t("ข้ามเมื่อวนซ้ำ", "Skip on repeats"), self.t("ลบ", "Delete"));
        let del = q.with_min_x(q.right() - wide(&p, off, plain(13.0)) - 24.0);
        let s = Rect::from_min_max(pos2(del.left() - 4.0 - wide(&p, skip, plain(13.0)) - 18.0, q.top()), pos2(del.left() - 4.0, q.bottom()));
        let q = named(&p, q.with_max_x(s.left() - 4.0), label, memo, less());
        self.words_field(ui, q, "memo", &mut m.text);
        if flat(ui, s, Id::new("skip"), skip, plain(13.0), m.not_in_loop, picked(), true).clicked() {
            m.not_in_loop = !m.not_in_loop;
        }
        let gone = cap(ui, del, Id::new("drop cue"), off, On::Say(off, 13.0), say(), None, true).clicked();
        if gone || m != was {
            if gone {
                self.new_step();
                self.sel_midi = None;
            }
            if let Some(s) = self.song_mut() {
                if gone {
                    s.midi.retain(|c| c.id != was.id);
                } else if let Some(c) = s.midi.iter_mut().find(|c| c.id == was.id) {
                    *c = m;
                }
            }
        }
    }
    /// A line of text the person types.
    fn words_field(&self, ui: &mut Ui, r: Rect, id: &str, s: &mut String) {
        well(ui.painter(), r);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::left_to_right(Align::Center)).id_salt(id));
        c.set_clip_rect(r.intersect(ui.clip_rect()));
        bare(&mut c, r);
        c.spacing_mut().interact_size = vec2(8.0, 8.0);
        typed(&mut c, s, r.width(), "", 1);
    }
    fn one_voice(&mut self, ui: &mut Ui, r: Rect, on: bool) {
        let Some(mut v) = self.sel_voice.and_then(|x| self.song()?.voice.iter().find(|c| c.id == x)).cloned() else { return };
        let was = v.clone();
        let p = ui.painter().clone();
        let lang = self.st.lang;
        // the words in three columns, or in four where it is low
        let (cols, k) = if r.height() < 286.0 { (4, 28.0f32.min((r.height() - 92.0) / 5.0)) } else { (3, KEY) };
        let q = r.with_max_y(r.top() + KEY);
        if let Some(to) = self.place_row(ui, q, wide(&p, self.t("ตำแหน่ง", "Place"), plain(13.5)) + 14.0, v.section, v.offset) {
            (v.section, v.offset) = to;
        }
        let top = q.bottom() + 8.0;
        for (i, w) in CUE_WORDS.into_iter().enumerate() {
            let q = split(at(pos2(r.left(), top), 0.0, (i / cols) as f32 * (k + 4.0), r.width(), k), cols)(i % cols);
            let e = flat(ui, q, Id::new(("word", i)), w.1, plain(13.0), v.say == w.1, picked(), true);
            if e.clicked() {
                v.say = w.1.into();
            }
            if let Some(m) = lang.meaning(w) {
                e.on_hover_text(m);
            }
        }
        let y = top + CUE_WORDS.len().div_ceil(cols) as f32 * (k + 4.0) + 4.0;
        let q = at(pos2(r.left(), y), 0.0, 0.0, r.width(), KEY.min(r.bottom() - y));
        let mut x = q.right();
        let mut key = |words: &str, pad: f32| {
            let w = wide(&p, words, plain(13.0)) + pad;
            x -= w + 4.0;
            Rect::from_min_size(pos2(x + 4.0, q.top()), vec2(w, q.height()))
        };
        let (hear, skip, off) = (self.t("ฟังเสียง", "Listen"), self.t("ข้ามเมื่อวนซ้ำ", "Skip on repeats"), self.t("ลบ", "Delete"));
        let gone = cap(ui, key(off, 24.0), Id::new("drop cue"), off, On::Say(off, 13.0), say(), None, true).clicked();
        if cap(ui, key(hear, 24.0), Id::new("hear cue"), hear, On::Say(hear, 13.0), say(), None, !on).clicked() {
            if let Some(v) = self.voices.cues.get(v.say.as_str()).cloned() {
                self.audio.send(crate::sound::engine::Cmd::Say(v));
            }
        }
        if flat(ui, key(skip, 20.0), Id::new("skip"), skip, plain(13.0), v.not_in_loop, picked(), true).clicked() {
            v.not_in_loop = !v.not_in_loop;
        }
        if let Some(m) = CUE_WORDS.iter().find(|w| w.1 == v.say).and_then(|w| lang.meaning(*w)) {
            fit(&p, q.left_center(), Align2::LEFT_CENTER, m, plain(13.5), less(), x - q.left() - 10.0);
        }
        if gone || v != was {
            if gone {
                self.new_step();
                self.sel_voice = None;
            }
            if let Some(s) = self.song_mut() {
                if gone {
                    s.voice.retain(|c| c.id != was.id);
                } else if let Some(c) = s.voice.iter_mut().find(|c| c.id == was.id) {
                    *c = v;
                }
            }
        }
    }

    /// The cues that move the mixer, above the mixer itself: what is moved there is kept in the chosen one.
    fn pane_auto(&mut self, ui: &mut Ui, r: Rect, h: &Here) -> Rect {
        let head = r.with_max_y(r.top() + KEY);
        let mut x = head.left();
        let words = self.add_words(h);
        if self.small_key(ui, &mut x, head, "add cue", &words) {
            self.add_cue(Edit::Auto, h.t);
        }
        if self.clip_auto.is_some() && self.small_key(ui, &mut x, head, "paste cues", self.t("วางที่หัวอ่าน", "Paste at playhead")) {
            self.add_cue(Edit::Setlist, h.t);
        }
        // all of them beside each other
        let l = self.cues(&h.s, Edit::Auto);
        let q = head.with_min_x(x + 4.0);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(q).id_salt("autos"));
        inner.set_clip_rect(q.intersect(ui.clip_rect()));
        let seen = Id::new("cue seen");
        let jump = ui.data(|d| d.get_temp::<Option<u64>>(seen)) != Some(self.sel_auto);
        ui.data_mut(|d| d.insert_temp(seen, self.sel_auto));
        let mut hit = None;
        ScrollArea::horizontal().id_salt("autos").auto_shrink(false).scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut inner, |ui| {
            let p = ui.painter().clone();
            let l: Vec<_> = l.iter().map(|(_, k)| (k, self.place_name(&h.s, k.sec, k.off))).map(|(k, at)| { let w = [wide(&p, &at, plain(13.0)), wide(&p, &k.text, plain(13.0))]; (k, at, w) }).collect();
            let (a, _) = ui.allocate_exact_size(vec2(l.iter().map(|x| x.2[0] + x.2[1] + 34.0).sum(), KEY), Sense::hover());
            let mut x = a.left();
            for (k, at_, w) in l {
                let q = Rect::from_min_size(pos2(x, a.top()), vec2(w[0] + w[1] + 30.0, KEY));
                x = q.right() + 4.0;
                let on = self.sel_auto == Some(k.id);
                if on && jump {
                    ui.scroll_to_rect(q, None);
                }
                let e = ui.interact(q, Id::new(("cue", k.id)), Sense::click());
                e.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, format!("{at_} {}", k.text)));
                let (back, ink) = if on { picked() } else { (c(0x20), if e.hovered() { say() } else { c(0xb4) }) };
                p.rect_filled(q, 2.0, back);
                let u = line(&p, pos2(q.left() + 11.0, q.center().y), Align2::LEFT_CENTER, &at_, plain(13.0), ink, 400.0).right();
                line(&p, pos2(u + 8.0, q.center().y), Align2::LEFT_CENTER, &k.text, plain(13.0), if on { ink } else { less() }, 400.0);
                if e.has_focus() {
                    p.rect_stroke(q, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
                }
                if e.clicked() {
                    hit = Some(k.id);
                }
            }
        });
        if let Some(id) = hit {
            // pressed once more it lets go, and the mixer is the mixer again
            if self.sel_auto == Some(id) { self.sel_auto = None } else { self.choose_cue(Edit::Auto, id) }
        }
        let row = |k: f32| head.translate(vec2(0.0, k * (KEY + 8.0)));
        let Some(mut a) = self.sel_auto.and_then(|x| self.song()?.autos.iter().find(|c| c.id == x)).cloned() else {
            let l = if h.s.autos.is_empty() { self.t("เพิ่มคิว แล้วขยับ fader ที่อยากให้คิวนั้นจำ", "Add a cue, then move the faders it should store") } else { self.t("เลือกคิว แล้วขยับ fader ที่อยากให้คิวนั้นจำ", "Choose a cue, then move the faders it should store") };
            fit(ui.painter(), row(1.0).left_center(), Align2::LEFT_CENTER, l, plain(13.5), less(), r.width());
            return r.with_min_y(row(1.0).bottom() + 12.0);
        };
        let was = a.clone();
        let p = ui.painter().clone();
        // in one row where that fits, and in two where it doesn't
        let q = row(1.0);
        let place = q.with_max_x(q.left() + 210.0);
        if let Some(to) = self.place_row(ui, place, 0.0, a.section, a.offset) {
            (a.section, a.offset) = to;
        }
        let words = self.t("ใช้เวลา", "Takes");
        let mut x = place.right() + 16.0;
        let mut put = |w: f32, gap: f32| { let q = Rect::from_min_size(pos2(x, q.top()), vec2(w, KEY)); x += w + gap; q };
        let label = put(wide(&p, words, plain(13.5)), 10.0);
        line(&p, label.left_center(), Align2::LEFT_CENTER, words, plain(13.5), less(), 200.0);
        let value = if a.beats == 0 { self.t("ทันที", "At once").to_string() } else { self.tell(msg!("{n} จังหวะ", "{n} beat" | "{n} beats"; n = a.beats as usize)) };
        a.beats = (a.beats as i32 + step(ui, put(158.0, 16.0), Id::new("beats"), words, &value)).clamp(0, 64) as u32;
        let (copy, off) = (self.t("คัดลอก", "Copy"), self.t("ลบ", "Delete"));
        let wides = [copy, off].map(|t| wide(&p, t, plain(13.0)) + 24.0);
        let keep = self.t("คงเดิม", "As it is");
        let also = [(Target::PadOn, self.t("แพด", "Pad"), [self.t("เปิด", "On||the pad"), self.t("ปิด", "Off||the pad")], [1.0, 0.0]), (Target::MidiMute, "MIDI", [self.t("เปิด", "On||a switch"), self.t("ปิด", "Off||a switch")], [0.0, 1.0])];
        let need: f32 = also.iter().map(|k| wide(&p, k.1, plain(13.5)) + 26.0 + [keep, k.2[0], k.2[1]].iter().map(|t| wide(&p, t, plain(13.0)) + 22.0).sum::<f32>()).sum();
        let right = q.right() - wides[0] - wides[1] - 4.0;
        let two = x + need + 130.0 > right;
        let name = Rect::from_min_max(pos2(x, q.top()), pos2(if two { right - 8.0 } else { (right - need - 8.0).min(x + 220.0) }, q.bottom()));
        self.words_field(ui, name, "cue name", &mut a.name);
        let mut x = if two { q.left() } else { name.right() + 16.0 };
        let y = if two { row(2.0) } else { q };
        for (t, words, l, values) in also {
            x = line(&p, pos2(x, y.center().y), Align2::LEFT_CENTER, words, plain(13.5), less(), 200.0).right() + 10.0;
            let now = a.items.iter().find(|i| i.0 == t).map(|i| i.1);
            for (words, v) in [(keep, None), (l[0], Some(values[0])), (l[1], Some(values[1]))] {
                let q = Rect::from_min_size(pos2(x, y.top()), vec2(wide(&p, words, plain(13.0)) + 18.0, KEY));
                x = q.right() + 4.0;
                if flat(ui, q, Id::new(("also", t, v.map(|v| v as u8))), words, plain(13.0), now == v, picked(), true).clicked() {
                    a.items.retain(|i| i.0 != t);
                    a.items.extend(v.map(|v| (t, v)));
                }
            }
            x += 12.0;
        }
        let del = q.with_min_x(q.right() - wides[1]);
        if cap(ui, Rect::from_min_size(pos2(right, q.top()), vec2(wides[0], KEY)), Id::new("copy cue"), copy, On::Say(copy, 13.0), say(), None, true).clicked() {
            self.clip_auto = Some(a.clone());
            self.say(self.t("คัดลอกคิวแล้ว วางหัวอ่านแล้วกดวาง", "The cue is copied. Put the playhead somewhere and paste it"));
        }
        let gone = cap(ui, del, Id::new("drop cue"), off, On::Say(off, 13.0), say(), None, true).clicked();
        if gone {
            self.new_step();
            self.sel_auto = None;
        }
        if gone || a != was {
            if let Some(s) = self.song_mut() {
                if gone {
                    s.autos.retain(|c| c.id != was.id);
                } else if let Some(c) = s.autos.iter_mut().find(|c| c.id == was.id) {
                    *c = a;
                }
            }
        }
        r.with_min_y(if two { row(2.0) } else { q }.bottom() + 12.0)
    }
    /// A cross at the end of a row whose place the chosen cue has stored: it stores it no longer.
    pub(super) fn forget_key(&mut self, ui: &mut Ui, m: Pos2, l: &[Target]) {
        let kept = |a: &AutoCue| a.items.iter().any(|i| l.contains(&i.0));
        let Some(id) = self.sel_auto.filter(|_| self.edit == Edit::Auto) else { return };
        if !self.song().is_some_and(|s| s.autos.iter().any(|a| a.id == id && kept(a))) {
            return;
        }
        let e = ui.interact(Rect::from_center_size(m, vec2(24.0, 24.0)), Id::new(("forget", l[0])), Sense::click());
        let tip = self.t("ไม่ต้องจำอันนี้", "Don't store this one");
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
        let ink = if e.hovered() || e.has_focus() { strong() } else { less() };
        for k in [-1.0, 1.0] {
            ui.painter().line_segment([m + vec2(-3.5, -3.5 * k), m + vec2(3.5, 3.5 * k)], stroke(1.4, ink));
        }
        if e.on_hover_text(tip).clicked() {
            if let Some(a) = self.song_mut().and_then(|s| s.autos.iter_mut().find(|a| a.id == id)) {
                a.items.retain(|i| !l.contains(&i.0));
            }
        }
    }
}
