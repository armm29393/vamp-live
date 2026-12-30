//! What the two newer skins are drawn with: keys that stand out, fields that lie deeper, words that are pressed, and a row that is a
//! fader itself. Greys go through `coat`; a colour only says how something stands, and is calmer than in the first skin.
use super::*;
pub use crate::screen::theme::{coat as c, paper};

pub const PLAY: Color32 = Color32::from_rgb(0x5c, 0xb8, 0x77);
pub const LOOP: Color32 = Color32::from_rgb(0xd7, 0x9a, 0x45);
pub const MUTE: Color32 = Color32::from_rgb(0xcc, 0x5f, 0x52);
pub const SOLO: Color32 = Color32::from_rgb(0xd3, 0xb4, 0x53);
/// a meter, which must not draw the eye
pub const LEVEL: Color32 = Color32::from_rgb(0x5a, 0x9a, 0x70);

/// The three strengths of words. What can be pressed is never weaker than `less`, or it looks as if it couldn't be.
pub fn say() -> Color32 {
    c(0xd6)
}
pub fn less() -> Color32 {
    c(0x94)
}
pub fn least() -> Color32 {
    c(0x68)
}
/// Under something that is on, and the words on it.
pub fn lit(col: Color32, k: f32) -> (Color32, Color32) {
    if light() { (mix(c(0x1a), col, k + 0.12), mix(deep(col), Color32::BLACK, 0.4)) } else { (mix(c(0x1a), col, k), mix(col, Color32::WHITE, 0.45)) }
}
pub fn at(o: Pos2, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(o + vec2(x, y), vec2(w.max(0.0), h.max(0.0)))
}
pub fn wide(p: &Painter, s: &str, font: FontId) -> f32 {
    p.layout_no_wrap(crate::screen::thai::shape(s), font, Color32::WHITE).size().x
}
/// Large words in the largest of a few sizes that fits. A size for every width would fill the graphics memory with letters.
pub fn large(p: &Painter, pos: Pos2, align: Align2, s: &str, most: f32, color: Color32, width: f32) -> Rect {
    const SIZES: [f32; 16] = [280.0, 240.0, 216.0, 180.0, 150.0, 126.0, 104.0, 88.0, 74.0, 62.0, 52.0, 44.0, 36.0, 30.0, 25.0, 21.0];
    let per = wide(p, s, bold(40.0)) / 40.0;
    let size = SIZES.into_iter().find(|z| *z <= most + 0.5 && per * z <= width).unwrap_or(SIZES[SIZES.len() - 1].min(most));
    line(p, pos, align, s, bold(size), color, width)
}
/// A name in one line, or in two where that keeps it larger.
fn folded<'a>(p: &Painter, s: &'a str, font: &FontId, width: f32) -> Vec<&'a str> {
    let w = |s: &str| wide(p, s, font.clone());
    if w(s) <= width {
        return vec![s];
    }
    let two = s.match_indices(' ').map(|(i, _)| (&s[..i], s[i..].trim_start())).min_by(|a, b| w(a.0).max(w(a.1)).total_cmp(&w(b.0).max(w(b.1))));
    two.map_or(vec![s], |(a, b)| vec![a, b])
}
/// The largest size, from `most` down to 11, in which a name fits at the foot of a bar.
pub fn foot_size(p: &Painter, s: &str, most: f32, width: f32) -> f32 {
    let mut z = most;
    while z > 11.0 && folded(p, s, &plain(z), width).iter().any(|l| wide(p, l, plain(z)) > width) {
        z -= 0.5;
    }
    z
}
/// A name at the foot of a bar, its last line at `pos`.
pub fn foot(p: &Painter, pos: Pos2, s: &str, most: f32, ink: Color32, width: f32) {
    let z = foot_size(p, s, most, width);
    for (i, l) in folded(p, s, &plain(z), width).into_iter().rev().enumerate() {
        line(p, pos - vec2(0.0, i as f32 * (z + 3.0)), Align2::LEFT_CENTER, l, plain(z), ink, width);
    }
}

/// What is on a key.
pub enum On<'a> {
    Pic(Icon, f32),
    Say(&'a str, f32),
}
/// Its colours when it is on.
pub type Lit = Option<(Color32, Color32)>;
/// A key that stands out from the ground.
pub fn cap(ui: &mut Ui, r: Rect, id: Id, label: &str, on: On, ink: Color32, lit: Lit, free: bool) -> Response {
    let free = free && ui.is_enabled();
    let e = ui.interact(r, id, if free { Sense::click() } else { Sense::hover() });
    e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, free, label));
    let (down, hot) = (free && e.is_pointer_button_down_on(), free && e.hovered());
    let (base, ink) = lit.unwrap_or((c(0x26), ink));
    let fill = if down { mix(base, Color32::BLACK, 0.18) } else if hot { mix(base, strong(), 0.05) } else { base };
    let p = ui.painter();
    p.rect_filled(r.translate(vec2(0.0, 1.0)), 3.0, c(0x0a));
    p.rect_filled(r, 3.0, fill);
    if !down {
        p.line_segment([r.left_top() + vec2(2.0, 0.5), r.right_top() + vec2(-2.0, 0.5)], stroke(1.0, mix(fill, if light() { Color32::WHITE } else { strong() }, 0.09)));
    }
    let ink = if free { ink } else { c(0x4e) };
    match on {
        On::Pic(i, z) => sign(p, i, r.center(), z, ink),
        On::Say(s, z) => fit(p, r.center(), Align2::CENTER_CENTER, s, plain(z), ink, r.width() - 8.0),
    }
    if e.has_focus() {
        p.rect_stroke(r, 3.0, stroke(1.5, strong()), StrokeKind::Inside);
    }
    if matches!(on, On::Pic(..)) { e.on_hover_text(label) } else { e }
}
/// The pictures on the keys for playing are filled, so that they are found at a glance.
pub fn sign(p: &Painter, i: Icon, m: Pos2, z: f32, ink: Color32) {
    let q = |x: f32, y: f32| m + vec2(x, y) * z;
    match i {
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![q(-0.62, -0.95), q(1.0, 0.0), q(-0.62, 0.95)], ink, Stroke::NONE));
        }
        Icon::Pause => {
            for x in [-0.45, 0.45] {
                p.rect_filled(Rect::from_center_size(q(x, 0.0), vec2(z * 0.5, z * 1.8)), 0.0, ink);
            }
        }
        // round once more, with a head on it: without one it is only a pill
        Icon::Loop => {
            let s = stroke((z * 0.15).clamp(1.3, 2.2), ink);
            let turn = |x: f32, from: f32| (0..=10).map(move |k| q(x, 0.0) + Vec2::angled((from + k as f32 * 18.0).to_radians()) * z * 0.62);
            let mut l = vec![q(-0.2, 0.62)];
            l.extend(turn(-0.55, 90.0));
            l.extend(turn(0.55, 270.0));
            l.push(q(0.3, 0.62));
            p.add(Shape::line(l, s));
            p.add(Shape::line(vec![q(0.62, 0.24), q(0.24, 0.62), q(0.62, 1.0)], s));
        }
        Icon::Rtz => {
            p.rect_filled(Rect::from_center_size(q(-0.8, 0.0), vec2(z * 0.24, z * 1.6)), 0.0, ink);
            p.add(Shape::convex_polygon(vec![q(-0.5, 0.0), q(0.75, -0.8), q(0.75, 0.8)], ink, Stroke::NONE));
        }
        _ => icon(p, i, m, z, ink),
    }
}
/// Words that are pressed, without a key under them.
pub fn word(ui: &mut Ui, r: Rect, id: Id, label: &str, size: f32, ink: Color32, back: Option<Color32>, free: bool) -> Response {
    let e = ui.interact(r, id, if free { Sense::click() } else { Sense::hover() });
    e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, free, label));
    let p = ui.painter();
    if let Some(b) = back {
        p.rect_filled(r, 3.0, b);
    }
    let ink = if !free { c(0x4e) } else if e.hovered() { strong() } else { ink };
    fit(p, r.center(), Align2::CENTER_CENTER, label, plain(size), ink, r.width() - 2.0);
    if e.has_focus() {
        p.rect_stroke(r.shrink(1.0), 3.0, stroke(1.5, strong()), StrokeKind::Inside);
    }
    e
}
/// A flat key: one of several to choose from, or a mute.
pub fn flat(ui: &mut Ui, r: Rect, id: Id, label: &str, font: FontId, on: bool, lit: (Color32, Color32), free: bool) -> Response {
    let e = ui.interact(r, id, if free { Sense::click() } else { Sense::hover() });
    e.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, free, on, label));
    let (back, ink) = if on { lit } else { (c(0x20), if e.hovered() && free { say() } else { less() }) };
    let p = ui.painter();
    p.rect_filled(r, 2.0, back);
    fit(p, r.center(), Align2::CENTER_CENTER, label, font, if free { ink } else { c(0x4e) }, r.width() - 4.0);
    if e.has_focus() {
        p.rect_stroke(r, 2.0, stroke(1.5, strong()), StrokeKind::Inside);
    }
    e
}
/// What one of several looks like when it is the one. On a light ground it has to be darker than the greys turned round make it, or its own
/// word is the hardest to read of all.
pub fn picked() -> (Color32, Color32) {
    if light() { (c(0x70), paper(0xf0)) } else { (c(0x45), strong()) }
}
/// A field that lies deeper than the ground.
pub fn well(p: &Painter, r: Rect) {
    p.rect_filled(r.translate(vec2(0.0, 1.0)), 2.0, c(0x27));
    p.rect_filled(r, 2.0, c(0x12));
    p.line_segment([r.left_top() + vec2(1.0, 0.5), r.right_top() + vec2(-1.0, 0.5)], stroke(1.0, c(0x0a)));
}

/// Which way a fader goes, and whether it starts from its middle.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    Side,
    Up,
    Middle,
}
/// The hand on a fader that fills `r` as far as it is open. Like the ones of the first skin it only moves by dragging, and a double click
/// opens it all the way, except on stage.
pub fn slide(ui: &mut Ui, r: Rect, id: Id, v: f32, name: &str, way: Way, swipe: bool) -> (Response, Option<f32>) {
    let e = ui.interact(r, id, Sense::click_and_drag());
    e.widget_info(|| WidgetInfo::slider(true, v as f64, name));
    let two = if swipe { crate::screen::swipe::drag(ui, &e, way != Way::Up) } else { None };
    if e.hovered() || e.dragged() {
        ui.ctx().set_cursor_icon(if way == Way::Up { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
    }
    let lo = if way == Way::Middle { -1.0 } else { 0.0 };
    if e.has_focus() {
        let (more, fewer) = if way == Way::Up { (Key::ArrowUp, Key::ArrowDown) } else { (Key::ArrowRight, Key::ArrowLeft) };
        let d = ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, more) as f32 - i.count_and_consume_key(Modifiers::NONE, fewer) as f32);
        if d != 0.0 {
            return (e, Some(((v + d * 0.05) * 20.0).round() / 20.0).map(|v| v.clamp(lo, 1.0)));
        }
    }
    if e.double_clicked() && (way == Way::Middle || !steady(ui)) {
        return (e, Some(if way == Way::Middle { 0.0 } else { 1.0 }));
    }
    if way == Way::Middle {
        // the middle is easy to find again
        let to = e.interact_pointer_pos().filter(|_| e.dragged()).map(|m| ((m.x - r.center().x) / (r.width() / 2.0).max(1.0)).clamp(-1.0, 1.0));
        return (e, to.map(|v| if v.abs() < 0.07 { 0.0 } else { v }));
    }
    let by = match (e.dragged(), way) {
        (true, Way::Up) => -e.drag_delta().y / r.height().max(1.0),
        (true, _) => e.drag_delta().x / r.width().max(1.0),
        // a row may be as wide as the screen: there it takes the same reach of the hand whatever its width
        _ => two.unwrap_or(0.0) / if way == Way::Up { r.height().max(1.0) } else { 220.0 },
    };
    let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
    let to = (by != 0.0).then(|| (v + by * fine).clamp(0.0, 1.0));
    (e, to)
}
/// How far a meter goes, with 60 dB shown.
pub fn reach(v: f32) -> f32 {
    (1.0 + 20.0 * v.max(1e-6).log10() / 60.0).clamp(0.0, 1.0)
}
/// A small bubble with what the hand is doing.
pub fn tag(p: &Painter, m: Pos2, text: &str, r: Rect) {
    let w = wide(p, text, bold(13.0)) + 20.0;
    let q = Rect::from_center_size(pos2(m.x.clamp(r.left() + w / 2.0, (r.right() - w / 2.0).max(r.left() + w / 2.0)), m.y), vec2(w, 26.0));
    p.rect_filled(q, 2.0, say());
    line(p, q.center(), Align2::CENTER_CENTER, text, bold(13.0), c(0x12), w);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::theme::{apart, put_on, THEMES};
    #[test]
    fn what_is_chosen_can_be_read() {
        for (k, t) in THEMES.iter().enumerate() {
            put_on(k);
            let (back, ink) = picked();
            assert!(apart(back, ink) >= 4.5, "{}: {:.1}", t.name.1, apart(back, ink));
        }
    }
    #[test]
    fn a_long_name_is_folded_before_it_shrinks() {
        let ctx = Context::default();
        crate::style(&ctx);
        let _ = ctx.run(RawInput::default(), |ctx| {
            let p = ctx.debug_painter();
            let two = |s, w| (foot_size(&p, s, 14.5, w), folded(&p, s, &plain(foot_size(&p, s, 14.5, w)), w).len());
            assert_eq!([two("Drums", 72.0), two("Electric Guitars", 72.0), two("Acoustic Guitars", 72.0)], [(14.5, 1), (14.5, 2), (14.5, 2)]);
            assert_eq!(two("Electric Guitars", 200.0), (14.5, 1));
            // one word can only shrink, and not without end
            let (z, n) = two("Percussion", 60.0);
            assert!((11.0..14.5).contains(&z) && n == 1, "{z}");
            assert_eq!(two("Incomprehensibilities", 40.0), (11.0, 1));
        });
    }
}
