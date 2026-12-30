//! Colours, line icons, buttons, faders and song covers.
pub use super::theme::{accent, deep, light, shade, strong, veil, band, bg, dim, face, grey, hair, ink, tone, vu};
use crate::app::check::Weight;
use eframe::egui::{self, *};

/// These tell something, so they are the same in every theme.
pub const RED: Color32 = Color32::from_rgb(0xff, 0x50, 0x48);
pub const GREEN: Color32 = Color32::from_rgb(0x46, 0xc2, 0x7a);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x9f, 0x2a);
pub const SKY: Color32 = Color32::from_rgb(0x5c, 0xbd, 0xd8);
pub const VIOLET: Color32 = Color32::from_rgb(0xb0, 0x7c, 0xe8);

pub fn stroke(w: f32, c: Color32) -> Stroke {
    Stroke { width: w, color: c }
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn plain(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
/// One line of text, shortened to fit.
pub fn line(p: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, width: f32) -> Rect {
    #[cfg(any(test, debug_assertions))]
    crate::screen::falls::trip::step();
    let mut job = text::LayoutJob::simple_singleline(crate::screen::thai::shape(s), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(4.0));
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}
/// The same, but the letters shrink before anything is cut off.
pub fn fit(p: &Painter, pos: Pos2, align: Align2, s: &str, mut font: FontId, color: Color32, width: f32) {
    let t = crate::screen::thai::shape(s);
    while font.size > 9.0 && p.layout_no_wrap(t.clone(), font.clone(), color).size().x > width {
        font.size -= 0.5;
    }
    line(p, pos, align, s, font, color, width);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    None,
    Play,
    Pause,
    Rtz,
    Prev,
    Next,
    Select,
    Fade,
    List,
    Stack,
    Gear,
    Loop,
    Infinite,
    Plus,
    Mixer,
    Dots,
    Lock,
    Pen,
}
/// Thin line icons, about `r` in radius.
pub fn icon(p: &Painter, i: Icon, c: Pos2, r: f32, col: Color32) {
    let s = stroke((r * 0.13).clamp(1.2, 2.0), col);
    let at = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    let path = |v: Vec<Pos2>| {
        p.add(Shape::line(v, s));
    };
    let shut = |v: Vec<Pos2>| {
        p.add(Shape::closed_line(v, s));
    };
    match i {
        Icon::None => {}
        Icon::Play => shut(vec![at(-0.7, -0.95), at(0.95, 0.0), at(-0.7, 0.95)]),
        Icon::Pause => {
            for x in [-0.45, 0.45] {
                p.rect_stroke(Rect::from_center_size(at(x, 0.0), vec2(r * 0.42, r * 1.8)), 1.0, s, StrokeKind::Middle);
            }
        }
        Icon::Rtz => {
            p.rect_stroke(Rect::from_center_size(at(-0.78, 0.0), vec2(r * 0.26, r * 1.8)), 1.0, s, StrokeKind::Middle);
            shut(vec![at(-0.4, 0.0), at(0.9, -0.9), at(0.9, 0.9)]);
        }
        Icon::Prev | Icon::Next => {
            let k = if i == Icon::Next { 1.0 } else { -1.0 };
            path(vec![at(-0.35 * k, -0.75), at(0.4 * k, 0.0), at(-0.35 * k, 0.75)]);
        }
        Icon::Select => path(vec![at(-0.75, 0.05), at(-0.2, 0.6), at(0.8, -0.55)]),
        Icon::Fade => {
            // level falling away
            path(vec![at(1.0, 0.85), at(-0.95, 0.85), at(-0.95, -0.9)]);
            path(
                (0..=16)
                    .map(|k| {
                        let x = k as f32 / 16.0;
                        at(-0.95 + 1.95 * x, 0.85 - 1.7 * (1.0 - x).powf(2.2))
                    })
                    .collect(),
            );
        }
        Icon::List => {
            for y in [-0.7, -0.1, 0.5] {
                p.circle_filled(at(-0.9, y), s.width * 0.75, col);
                path(vec![at(-0.55, y), at(if y > 0.0 { 0.1 } else { 0.5 }, y)]);
            }
            // a note beside the lines
            path(vec![at(0.62, 0.72), at(0.62, -0.25), at(1.0, -0.42)]);
            p.circle_filled(at(0.42, 0.74), r * 0.22, col);
        }
        Icon::Stack => {
            p.rect_stroke(Rect::from_center_size(c, vec2(r * 1.9, r * 1.6)), 3.0, s, StrokeKind::Middle);
            path(vec![at(-0.95, -0.28), at(0.95, -0.28)]);
            path(vec![at(-0.95, 0.26), at(0.95, 0.26)]);
        }
        Icon::Gear => {
            let mut v = vec![];
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                for (d, m) in [(-0.27, 0.72), (-0.16, 1.0), (0.16, 1.0), (0.27, 0.72)] {
                    v.push(at((a + d).cos() * m, (a + d).sin() * m));
                }
            }
            shut(v);
            p.circle_stroke(c, r * 0.34, s);
        }
        Icon::Loop => {
            // an open track with a gap at the bottom
            let mut v = vec![at(-0.18, 0.5)];
            for (cx, a0) in [(-0.45, 0.5), (0.45, 1.5)] {
                v.extend((0..=10).map(|k| {
                    let a = (a0 + k as f32 / 10.0) * std::f32::consts::PI;
                    at(cx + a.cos() * 0.5, a.sin() * 0.5)
                }));
            }
            v.push(at(0.18, 0.5));
            path(v);
        }
        Icon::Infinite => {
            shut(
                (0..40)
                    .map(|k| {
                        let a = k as f32 / 40.0 * std::f32::consts::TAU;
                        let d = 1.0 + a.sin().powi(2);
                        at(a.cos() / d, a.sin() * a.cos() / d * 1.35)
                    })
                    .collect(),
            );
        }
        Icon::Plus => {
            path(vec![at(-0.75, 0.0), at(0.75, 0.0)]);
            path(vec![at(0.0, -0.75), at(0.0, 0.75)]);
        }
        Icon::Mixer => {
            for (x, y) in [(-0.75, 0.3), (0.0, -0.35), (0.75, 0.1)] {
                path(vec![at(x, -0.95), at(x, y - 0.18)]);
                path(vec![at(x, y + 0.18), at(x, 0.95)]);
                p.rect_stroke(Rect::from_center_size(at(x, y), vec2(r * 0.46, r * 0.34)), 1.0, s, StrokeKind::Middle);
            }
        }
        Icon::Dots => {
            for x in [-0.6, 0.0, 0.6] {
                p.circle_filled(at(x, 0.0), r * 0.17, col);
            }
        }
        Icon::Lock => {
            p.rect_stroke(Rect::from_center_size(at(0.0, 0.42), vec2(r * 1.6, r * 1.15)), 2.0, s, StrokeKind::Middle);
            let mut v = vec![at(-0.5, -0.16)];
            v.extend((0..=10).map(|k| {
                let a = (1.0 + k as f32 / 10.0) * std::f32::consts::PI;
                at(a.cos() * 0.5, -0.45 + a.sin() * 0.5)
            }));
            v.push(at(0.5, -0.16));
            path(v);
        }
        Icon::Pen => {
            shut(vec![at(-0.9, 0.9), at(-0.74, 0.3), at(0.46, -0.9), at(0.9, -0.46), at(-0.3, 0.74)]);
            path(vec![at(0.16, -0.6), at(0.6, -0.16)]);
        }
    }
}

/// The dark key every control sits on.
pub fn plate(p: &Painter, r: Rect, fill: Color32, edge: Color32, radius: f32) {
    p.rect_filled(r.translate(vec2(0.0, 1.5)), radius, shade(110));
    p.rect_filled(r, radius, fill);
    p.rect_stroke(r, radius, stroke(1.0, edge), StrokeKind::Inside);
    let y = r.top() + 1.5;
    p.line_segment([pos2(r.left() + radius, y), pos2(r.right() - radius, y)], stroke(1.0, Color32::from_white_alpha(if light() { 110 } else { 9 })));
}
/// A button with an icon, or its label when there is no icon. `lit` is the colour of an active one,
/// `ink` the usual colour of what is drawn on it.
pub fn key(ui: &mut Ui, r: Rect, i: Icon, label: &str, ink: Color32, lit: Option<Color32>, on: bool) -> Response {
    let (ink, lit) = (if [GREEN, ORANGE, RED, SKY, VIOLET].contains(&ink) { deep(ink) } else { ink }, lit.map(deep));
    let (resp, c) = blank(ui, r, label, ink, lit, on);
    if i == Icon::None {
        fit(ui.painter(), r.center(), Align2::CENTER_CENTER, label, plain(14.0), c, r.width() - 10.0);
        resp
    } else {
        icon(ui.painter(), i, r.center(), (r.height().min(r.width()) * 0.2).clamp(6.0, 14.0), c);
        resp.on_hover_text(label)
    }
}
/// A button that says how things stand behind it, before its label.
pub fn marked(ui: &mut Ui, r: Rect, w: Weight, label: &str, lit: Option<Color32>) -> Response {
    let (resp, c) = blank(ui, r, label, ink(), lit, true);
    // the two of them in the middle, side by side
    let (p, room) = (ui.painter(), r.width() - 32.0);
    let wide = p.layout_no_wrap(crate::screen::thai::shape(label), plain(14.0), c).size().x.min(room);
    let x = (r.center().x - (wide + 20.0) / 2.0).round();
    mark(p, w, pos2(x + 7.0, r.center().y), 7.0);
    fit(p, pos2(x + 20.0, r.center().y), Align2::LEFT_CENTER, label, plain(14.0), c, room);
    resp
}
/// How something stands, told apart by shape as well as by colour.
pub fn mark(p: &Painter, w: Weight, c: Pos2, r: f32) {
    // drawn, not written: a letter is centred by its line, which leaves the sign itself too low
    let s = stroke(r * 0.27, Color32::BLACK);
    match w {
        Weight::Bad => {
            p.circle_filled(c, r, RED);
            for k in [-1.0, 1.0] {
                p.line_segment([c - vec2(r * 0.36, r * 0.36 * k), c + vec2(r * 0.36, r * 0.36 * k)], s);
            }
        }
        Weight::Look => {
            p.circle_filled(c, r, ORANGE);
            p.line_segment([c - vec2(0.0, r * 0.58), c + vec2(0.0, r * 0.12)], s);
            p.circle_filled(c + vec2(0.0, r * 0.42), r * 0.16, Color32::BLACK);
        }
        Weight::Note => drop(p.circle_stroke(c, r * 0.45, stroke(1.5, dim()))),
        Weight::Good => icon(p, Icon::Select, c, r * 0.9, GREEN),
    }
}
/// The key without anything on it, and the colour for what goes there.
fn blank(ui: &mut Ui, r: Rect, label: &str, ink: Color32, lit: Option<Color32>, on: bool) -> (Response, Color32) {
    let e = ui.is_enabled() && on;
    let resp = ui.allocate_rect(r, if e { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, e, label));
    let hot = e && resp.hovered();
    let down = e && resp.is_pointer_button_down_on();
    let base = match lit {
        Some(c) => mix(face(), c, 0.2),
        None => face(),
    };
    let fill = if down { mix(base, Color32::BLACK, 0.35) } else if hot { mix(base, strong(), 0.07) } else { base };
    let p = ui.painter();
    plate(p, r, fill, lit.map(|c| mix(face(), c, 0.85)).unwrap_or(if e { hair() } else { tone(Color32::from_rgb(0x26, 0x28, 0x29)) }), 5.0);
    let c = if !e { grey(0x4c) } else { lit.map(|c| mix(c, strong(), 0.25)).unwrap_or(ink) };
    if resp.has_focus() {
        p.rect_stroke(r, 5.0, stroke(1.5, strong()), StrokeKind::Inside);
    }
    (resp, c)
}
/// The cross that closes a window without a title bar.
pub fn cross(ui: &mut Ui, c: Pos2, id: Id, label: &str) -> bool {
    let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(32.0)), id, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    if hot {
        p.circle_filled(c, 14.0, veil(18));
    }
    for k in [-1.0, 1.0] {
        p.line_segment([c - vec2(4.5, 4.5 * k), c + vec2(4.5, 4.5 * k)], stroke(1.5, if hot { strong() } else { dim() }));
    }
    resp.clicked()
}
/// Small round button, as used for solo and mute.
pub fn round(ui: &mut Ui, c: Pos2, rad: f32, id: Id, label: &str, on: bool, col: Color32) -> bool {
    let r = Rect::from_center_size(c, Vec2::splat(rad * 2.0));
    let resp = ui.interact(r.expand(2.0), id, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, label));
    let p = ui.painter();
    let fill = if on { col } else if resp.hovered() { grey(0x2c) } else { face() };
    p.circle(c, rad, fill, stroke(1.0, if on { col } else { grey(0x3c) }));
    p.text(c, Align2::CENTER_CENTER, label, bold(11.0), if on { grey(16) } else { dim() });
    if resp.has_focus() {
        p.circle_stroke(c, rad + 2.0, stroke(1.5, strong()));
    }
    resp.clicked()
}

/// A box for a whole number.
pub fn count<N: emath::Numeric>(ui: &mut Ui, v: &mut N, range: std::ops::RangeInclusive<N>) -> Response {
    number(ui, v, range, 0, 0.25, "")
}
/// A box for a number, dragged or typed. Nothing but digits, and one point where there may be decimals, gets in.
/// Use this or `count` for every number the person can type.
pub fn number<N: emath::Numeric>(ui: &mut Ui, v: &mut N, range: std::ops::RangeInclusive<N>, dec: usize, speed: f64, suffix: &str) -> Response {
    let id = ui.next_auto_id();
    let range_ends = (range.start().to_f64(), range.end().to_f64());
    if ui.memory(|m| m.has_focus(id)) {
        ui.input_mut(|i| only_digits(&mut i.events, dec > 0));
    }
    let r = ui.add(DragValue::new(v).range(range).max_decimals(dec).speed(speed).suffix(suffix));
    // what is being typed; a second point goes
    if let Some(t) = ui.data(|d| d.get_temp::<String>(id)).filter(|t| t.matches('.').count() > 1) {
        let (a, b) = t.split_once('.').unwrap_or_default();
        let t = format!("{a}.{}", b.replace('.', ""));
        if let Ok(x) = t.parse::<f64>() {
            *v = N::from_f64(x.clamp(range_ends.0, range_ends.1));
        }
        ui.data_mut(|d| d.insert_temp(id, t));
    }
    r
}
/// Leaves only what belongs in a number of all that was typed or pasted. Thai digits become plain ones, and so does a
/// key of the number row while the keyboard is set to Thai, where it would give a letter.
fn only_digits(events: &mut Vec<egui::Event>, point: bool) {
    use egui::Event::{Ime, Key as Pressed, Paste, Text};
    let clean = |s: &str| -> String {
        s.chars()
            .filter_map(|c| match c {
                '0'..='9' => Some(c),
                '๐'..='๙' => char::from_digit(c as u32 - '๐' as u32, 10),
                '.' | ',' if point => Some('.'),
                _ => None,
            })
            .collect()
    };
    let mut key = None;
    events.retain_mut(|e| match e {
        Pressed { physical_key, pressed: true, modifiers, .. } => {
            key = physical_key.filter(|_| !modifiers.shift).map(|k| k.symbol_or_name());
            true
        }
        Text(t) => {
            let thai = t.chars().any(|c| ('\u{e01}'..='\u{e5b}').contains(&c));
            let c = clean(t);
            *t = match key.take() {
                Some(k) if c.is_empty() && k.len() == 1 && (k.as_bytes()[0].is_ascii_digit() || (point && thai && k == ".")) => k.into(),
                _ => c,
            };
            !t.is_empty()
        }
        Paste(t) | Ime(ImeEvent::Commit(t)) => {
            *t = clean(t);
            !t.is_empty()
        }
        Ime(ImeEvent::Preedit(_)) => false,
        _ => true,
    });
}
/// Set for every picture: on stage nothing jumps at a double click.
pub fn set_steady(ctx: &Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("steady"), on));
}
pub fn steady(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp(Id::new("steady"))).unwrap_or(false)
}
/// Vertical fader. It only moves by dragging, so a stray tap on stage changes nothing. With the setting for it on, two
/// fingers on the trackpad drag it as well.
/// Double-click returns to full, except on stage, where that would be a sudden jump in loudness.
pub fn fader(ui: &mut Ui, r: Rect, id: Id, v: f32, mark: Color32, name: &str) -> Option<f32> {
    fader_as(ui, r, id, v, mark, name, 1.0, |v| format!("{:.0}", v * 100.0))
}
/// A fader that isn't a volume: `rest` is where a double click puts it, `say` how its value is written.
#[allow(clippy::too_many_arguments)]
pub fn fader_as(ui: &mut Ui, r: Rect, id: Id, v: f32, mark: Color32, name: &str, rest: f32, say: impl Fn(f32) -> String) -> Option<f32> {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    resp.widget_info(|| WidgetInfo::slider(true, v as f64, name));
    let two = crate::screen::swipe::drag(ui, &resp, false);
    let (cw, ch) = (60.0f32.min(r.width()), 38.0f32.min(r.height() * 0.4));
    let travel = (r.height() - ch).max(1.0);
    let x = r.center().x;
    let p = ui.painter();
    let slot = Rect::from_center_size(r.center(), vec2(5.0, r.height()));
    p.rect_filled(slot, 2.5, tone(Color32::from_rgb(4, 4, 5)));
    let n = if travel > 150.0 { 10 } else { 5 };
    for k in 0..=n {
        let y = r.top() + ch / 2.0 + travel * k as f32 / n as f32;
        let w = if k % 2 == 0 { 27.0 } else { 20.0f32 }.min(r.width() / 2.0 - 1.0);
        for s in [-1.0, 1.0] {
            p.line_segment([pos2(x + s * w, y), pos2(x + s * 10.0, y)], stroke(1.0, grey(0x3e)));
        }
    }
    let y = r.bottom() - ch / 2.0 - travel * v.clamp(0.0, 1.0);
    let c = Rect::from_center_size(pos2(x, y), vec2(cw, ch));
    let hot = resp.hovered() || resp.dragged() || two.is_some();
    for (g, a) in [(5.0, 40), (3.0, 60), (1.0, 90)] {
        p.rect_filled(c.translate(vec2(0.0, 3.0)).expand(g * 0.5), 5.0, shade(a));
    }
    p.rect_filled(c, 4.0, if hot { tone(Color32::from_rgb(0x25, 0x27, 0x29)) } else { tone(Color32::from_rgb(0x1a, 0x1b, 0x1d)) });
    // ridges for the finger
    let mut k = 5.0;
    while k < ch / 2.0 - 1.0 {
        for s in [-1.0, 1.0] {
            let y = y + s * k;
            p.line_segment([pos2(c.left() + 2.0, y), pos2(c.right() - 2.0, y)], stroke(1.0, tone(Color32::from_rgb(0x0c, 0x0d, 0x0e))));
            p.line_segment([pos2(c.left() + 2.0, y + 1.0), pos2(c.right() - 2.0, y + 1.0)], stroke(1.0, veil(12)));
        }
        k += 3.0;
    }
    p.rect_stroke(c, 4.0, stroke(1.0, grey(0x33)), StrokeKind::Inside);
    p.line_segment([pos2(c.left() + 3.0, y), pos2(c.right() - 3.0, y)], stroke(2.0, mark));
    if resp.dragged() || two.is_some() {
        let q = Rect::from_center_size(pos2(x, (c.top() - 13.0).max(r.top() + 8.0)), vec2(36.0, 18.0));
        p.rect_filled(q, 5.0, Color32::from_black_alpha(220));
        p.text(q.center(), Align2::CENTER_CENTER, say(v), bold(12.0), Color32::WHITE);
    }
    if resp.has_focus() {
        p.rect_stroke(c, 4.0, stroke(1.5, strong()), StrokeKind::Outside);
        let d = ui.input(|i| i.num_presses(Key::ArrowUp) as f32 - i.num_presses(Key::ArrowDown) as f32);
        if d != 0.0 {
            return Some((v + d * 0.05).clamp(0.0, 1.0));
        }
    }
    if resp.double_clicked() && !steady(ui) {
        return Some(rest);
    }
    let by = if resp.dragged() { -resp.drag_delta().y } else { two.unwrap_or(0.0) };
    if by != 0.0 {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        return Some((v + by * fine / travel).clamp(0.0, 1.0));
    }
    None
}
pub fn meter(p: &Painter, r: Rect, v: f32) {
    p.rect_filled(r, 2.0, tone(Color32::from_rgb(4, 4, 5)));
    // 60 dB shown
    let h = (1.0 + 20.0 * v.max(1e-6).log10() / 60.0).clamp(0.0, 1.0) * r.height();
    if h > 0.5 {
        let c = if v >= 0.99 { RED } else { vu() };
        let q = Rect::from_min_max(pos2(r.left() + 1.0, r.bottom() - h), pos2(r.right() - 1.0, r.bottom()));
        p.rect_filled(q.expand(1.5), 2.0, c.gamma_multiply(0.18));
        p.rect_filled(q, 1.0, c);
    }
}

/// A sliding switch with its label.
pub struct Check<'a> {
    on: &'a mut bool,
    label: String,
}
impl<'a> Check<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<String>) -> Self {
        Check { on, label: label.into() }
    }
}
impl Widget for Check<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let g = ui.painter().layout_no_wrap(self.label.clone(), plain(14.0), ink());
        let (r, mut resp) = ui.allocate_exact_size(vec2(34.0 + 8.0 + g.size().x, 26.0), Sense::click());
        if resp.clicked() {
            *self.on = !*self.on;
            resp.mark_changed();
        }
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *self.on, &self.label));
        let k = ui.ctx().animate_bool(resp.id, *self.on);
        let t = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(34.0, 20.0));
        let p = ui.painter();
        p.rect_filled(t, 10.0, mix(grey(0x3d), GREEN, k));
        p.circle_filled(pos2(t.left() + 10.0 + 14.0 * k, t.center().y), 8.0, Color32::WHITE);
        if resp.has_focus() {
            p.rect_stroke(t, 10.0, stroke(1.5, strong()), StrokeKind::Outside);
        }
        p.galley(pos2(t.right() + 8.0, r.center().y - g.size().y / 2.0), g, ink());
        resp
    }
}
pub trait Switch {
    fn switch(&mut self, on: &mut bool, label: impl Into<String>) -> Response;
}
impl Switch for Ui {
    fn switch(&mut self, on: &mut bool, label: impl Into<String>) -> Response {
        self.add(Check::new(on, label))
    }
}

// ---------- covers ----------
const PALETTES: [[[f32; 3]; 4]; 6] = [
    [[14., 15., 36.], [62., 42., 96.], [196., 86., 124.], [255., 182., 128.]],
    [[7., 24., 32.], [15., 72., 90.], [64., 160., 152.], [232., 216., 170.]],
    [[24., 12., 11.], [92., 36., 26.], [202., 88., 48.], [248., 196., 96.]],
    [[10., 20., 18.], [28., 66., 54.], [94., 148., 112.], [234., 226., 182.]],
    [[10., 13., 28.], [30., 46., 100.], [74., 120., 206.], [208., 226., 255.]],
    [[22., 12., 24.], [74., 32., 64.], [164., 74., 124.], [244., 186., 198.]],
];
/// An abstract picture for a song: the number picks its look, the title its details.
pub fn cover(n: usize, title: &str, w: usize, h: usize) -> ColorImage {
    let pal = &PALETTES[(n * 5 + 1) % 6];
    let seed = title.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let ph = (seed % 628) as f32 / 100.0;
    let ramp = |t: f32| {
        let t = t.clamp(0.0, 0.9999) * 3.0;
        let (i, f) = (t as usize, t.fract());
        std::array::from_fn::<f32, 3, _>(|k| pal[i][k] + (pal[i + 1][k] - pal[i][k]) * f)
    };
    let soft = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let px = 1.6 / h as f32;
    let asp = w as f32 / h as f32;
    let mut out = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let (u, v) = (i as f32 / h as f32, j as f32 / h as f32);
            let blend = |a: [f32; 3], b: [f32; 3], k: f32| std::array::from_fn::<f32, 3, _>(|c| a[c] + (b[c] - a[c]) * k);
            let mut c = match n % 4 {
                0 => {
                    // low sun behind hills
                    let mut c = ramp(0.22 + 0.5 * v);
                    let d = ((u - asp * 0.66).powi(2) + (v - 0.44).powi(2)).sqrt();
                    c = blend(c, ramp(0.95), 0.45 * (-d * 3.2).exp());
                    c = blend(c, ramp(0.98), soft(0.2 + px, 0.2 - px, d));
                    for l in 0..4 {
                        let l = l as f32;
                        let y = 0.56 + l * 0.115 + 0.055 * (u * (2.1 + l * 0.8) + ph + l * 1.9).sin() + 0.02 * (u * 5.3 + ph * 2.0 + l).sin();
                        c = blend(c, ramp(0.42 - l * 0.13), soft(y - px, y + px, v));
                    }
                    c
                }
                1 => {
                    // slow folds of light
                    let q = u * 1.5 + 0.55 * (v * 3.1 + ph).sin();
                    let f = 0.5 + 0.5 * (q * 2.4 + 1.3 * (v * 2.2 - u * 0.9 + ph).sin()).sin();
                    let g = 0.5 + 0.5 * (q * 5.0 + v * 4.0 + ph).sin();
                    ramp(0.08 + 0.72 * f.powf(1.6) + 0.12 * g * f)
                }
                2 => {
                    // wide rings
                    let d = ((u - asp * 0.2).powi(2) + (v - 1.12).powi(2)).sqrt();
                    let k = d * 5.2 + ph;
                    let (ring, f) = (k.floor(), k.fract());
                    let t = |r: f32| 0.16 + 0.6 * (0.5 + 0.5 * (r * 1.7 + ph).sin());
                    let e = px * 5.2;
                    blend(ramp(t(ring) + 0.1 * f), ramp(t(ring + 1.0)), soft(1.0 - e, 1.0, f))
                }
                _ => {
                    // beams
                    let k = u * 0.8 + v * 0.62;
                    let b = (0.5 + 0.5 * (k * 7.0 + ph).sin()).powi(3) * (1.0 - v * 0.75);
                    let b2 = (0.5 + 0.5 * (k * 2.6 - ph).sin()).powi(2);
                    ramp(0.1 + 0.42 * b2 + 0.4 * b)
                }
            };
            // darker towards the edges
            let e = ((u / asp - 0.5).powi(2) * 1.1 + (v - 0.5).powi(2) * 0.9) * 0.9;
            c = c.map(|x| x * (0.94 - e));
            out.push(Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8));
        }
    }
    ColorImage::new([w, h], out)
}
/// A chosen picture, cut to the middle.
fn cut(ui: &Ui, r: Rect, tex: &egui::TextureHandle, tint: Color32) {
    let s = tex.size_vec2();
    let k = (r.width() / r.height()) / (s.x / s.y).max(1e-3);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), if k > 1.0 { vec2(1.0, 1.0 / k) } else { vec2(k, 1.0) });
    ui.painter().add(epaint::RectShape::filled(r, 6.0, tint).with_texture(tex.id(), uv));
}
pub fn paint_picture(ui: &Ui, r: Rect, pic: &std::sync::Arc<ColorImage>, tint: Color32) {
    let id = Id::new(("picture", std::sync::Arc::as_ptr(pic) as usize, pic.size));
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let t = ui.ctx().load_texture("picture", pic.clone(), TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    cut(ui, r, &tex, tint);
}
/// The song's own picture, or the made-up one.
pub fn song_cover(ui: &Ui, r: Rect, s: &crate::model::Song, tint: Color32) {
    if let Some(p) = &s.cover {
        let id = Id::new(("own cover", p));
        let tex = ui.ctx().data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)).unwrap_or_else(|| {
            let t = std::fs::read(p).ok().and_then(|b| crate::library::stems::picture(&b)).map(|c| ui.ctx().load_texture("own cover", c, TextureOptions::LINEAR));
            ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
        if let Some(t) = tex {
            return cut(ui, r, &t, tint);
        }
    }
    paint_cover(ui, r, s.color, &s.title, tint);
}
/// Paints a song's cover with rounded corners; made once and kept.
pub fn paint_cover(ui: &Ui, r: Rect, n: usize, title: &str, tint: Color32) {
    let id = Id::new(("cover", n % 12, title));
    let ctx = ui.ctx();
    let tex = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let t = ctx.load_texture("cover", cover(n, title, 472, 236), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    // keep the picture's shape whatever the tile's
    let k = (r.width() / r.height() / 2.0).min(1.0);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(k, 1.0));
    ui.painter().add(epaint::RectShape::filled(r, 6.0, tint).with_texture(tex.id(), uv));
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A click on a box, then `events` one by one; the number it leaves behind and what the box showed.
    fn types(dec: usize, events: Vec<Vec<egui::Event>>) -> (f64, String) {
        let ctx = Context::default();
        let place = std::cell::Cell::new(Id::NULL);
        let (mut v, mut time, mut at) = (7.0f64, 0.0, Pos2::ZERO);
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.1;
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), time: Some(time), events, focused: true, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let r = number(ui, &mut v, 0.0..=300.0, dec, 1.0, " BPM");
                    at = r.rect.center();
                    place.set(r.id);
                });
            });
            at
        };
        let at = frame(vec![]);
        let b = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![b(true)]);
        frame(vec![b(false)]);
        frame(vec![]);
        events.into_iter().for_each(|e| {
            frame(e);
        });
        let shown = ctx.data(|d| d.get_temp::<String>(place.get())).expect("being typed in");
        frame(vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        frame(vec![]);
        (v, shown)
    }
    #[test]
    fn only_numbers_go_into_number_boxes() {
        use egui::Event::{Ime, Key as Pressed, Paste, Text};
        let each = |s: &str| s.chars().map(|c| vec![Text(c.to_string())]).collect::<Vec<_>>();
        let key = |k: Key, t: &str| vec![Pressed { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: Modifiers::NONE }, Text(t.into())];
        assert_eq!(types(0, each("a1ก2-/ x.8e")), (128.0, "128".into()));
        assert_eq!(types(2, each("1a2.5.7")), (12.57, "12.57".into()), "one point only");
        assert_eq!(types(2, each("98,5")), (98.5, "98.5".into()));
        assert_eq!(types(0, each("๑๒๐")), (120.0, "120".into()), "Thai digits");
        // the number row of a keyboard that is set to Thai
        assert_eq!(types(2, vec![key(Key::Num1, "ๅ"), key(Key::Num2, "/"), key(Key::Num4, "ภ"), key(Key::Period, "ใ"), key(Key::Num5, "ถ")]).1, "124.5");
        assert_eq!(types(0, vec![vec![Paste("tempo 140 bpm".into())]]), (140.0, "140".into()));
        assert_eq!(types(0, vec![vec![Ime(ImeEvent::Preedit("か".into()))], vec![Ime(ImeEvent::Commit("か9".into()))]]), (9.0, "9".into()));
        // nothing usable: the number stays, and so does what the box says
        assert_eq!(types(0, each("abc กขค")), (7.0, "7".into()));
        assert_eq!(types(0, each("9999")).0, 300.0, "no more than the most");
    }
    /// The sign lies in the middle of its circle, as far from the top as from the bottom.
    #[test]
    fn signs_lie_in_the_middle() {
        let c = pos2(40.0, 30.0);
        for (w, r) in [(Weight::Bad, 7.0), (Weight::Look, 7.0), (Weight::Bad, 9.0), (Weight::Look, 9.0)] {
            let ctx = Context::default();
            let out = ctx.run(RawInput::default(), |ctx| mark(&ctx.layer_painter(LayerId::background()), w, c, r));
            let mut ink = Rect::NOTHING;
            for s in &out.shapes {
                match &s.shape {
                    Shape::Circle(o) if o.fill == Color32::BLACK => ink |= Rect::from_center_size(o.center, Vec2::splat(o.radius * 2.0)),
                    Shape::Circle(o) => assert!(o.center == c && o.radius == r),
                    Shape::LineSegment { points, .. } => ink |= Rect::from_two_pos(points[0], points[1]),
                    s => panic!("{s:?} is not drawn from the middle"),
                }
            }
            assert!(ink.is_positive() && (ink.center() - c).length() < 0.01, "{w:?}: {ink}");
            assert!(ink.height() < r * 1.4, "{w:?} stays inside");
        }
    }
}
