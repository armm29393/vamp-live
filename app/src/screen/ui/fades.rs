//! How the music comes in at the start of a song and goes out at its end, drawn on the waveform and dragged there.
use super::*;

const TAB: Vec2 = vec2(24.0, 18.0);

/// A fade on its way to another length. The song changes when it is let go.
#[derive(Clone, Copy, Debug)]
pub struct FadeDrag {
    pub out: bool,
    /// in seconds of the recording
    pub secs: f64,
    /// how far from its place on the screen the hand took it
    pub grab: f32,
}
/// A fade as it is shown: its section, where the music is silent and where it is whole, in seconds of the recording.
#[derive(Clone, Copy)]
pub(super) struct Slope {
    pub i: usize,
    out: bool,
    pub edge: f64,
    pub tip: f64,
    pub curve: Curve,
}
impl Slope {
    /// How much of the music is let through at a place in the recording.
    pub fn at(&self, t: f64) -> f32 {
        if self.tip == self.edge { 1.0 } else { self.curve.at(((t - self.edge) / (self.tip - self.edge)) as f32) }
    }
}
/// The line of a fade, from where the music is silent to where it is whole.
pub(super) fn trace(silent: Pos2, whole: Pos2, c: Curve) -> Vec<Pos2> {
    let n = if c == Curve::Straight { 1 } else { 32 };
    (0..=n).map(|k| k as f32 / n as f32).map(|x| pos2(lerp(silent.x..=whole.x, x), lerp(silent.y..=whole.y, c.at(x)))).collect()
}
/// A small picture of a fade's shape, the way it goes in the song.
pub fn curve_icon(p: &Painter, at: Rect, c: Curve, out: bool, ink: Color32) {
    let (a, b) = if out { (at.right_bottom(), at.left_top()) } else { (at.left_bottom(), at.right_top()) };
    p.add(Shape::line(trace(a, b, c), stroke(1.8, ink)));
}

impl App {
    /// The way in and the way out, with what the hand is doing to one of them.
    pub(super) fn slopes(&self, s: &Song) -> Vec<Slope> {
        [false, true].into_iter().filter_map(|out| {
            let (i, a, b) = s.fade_room(out)?;
            let secs = self.fade_drag.filter(|d| d.out == out).map_or(s.fade(out), |d| d.secs);
            Some(if out { Slope { i, out, edge: b, tip: b - secs, curve: s.fade_curves[1] } } else { Slope { i, out, edge: a, tip: a + secs, curve: s.fade_curves[0] } })
        }).collect()
    }
    /// A line for each fade and, while sections are edited, a grip where the music is whole. `x` gives a place on the screen
    /// for one in the recording, for a section.
    pub(super) fn fade_grips(&mut self, ui: &Ui, r: Rect, body: Rect, s: &Song, slopes: &[Slope], x: impl Fn(usize, f64) -> f32, pps: f64) {
        let p = ui.painter().with_clip_rect(r);
        let edit = self.edit == Edit::Sections && !self.stage;
        if !edit || !ui.ctx().is_being_dragged(Id::new(("fade", self.fade_drag.is_some_and(|d| d.out)))) && !ui.input(|i| i.pointer.any_released()) {
            self.fade_drag = None;
        }
        for f in slopes {
            let (edge, tip) = (x(f.i, f.edge), x(f.i, f.tip));
            let d = if f.out { -1.0 } else { 1.0 };
            let held = self.fade_drag.is_some_and(|d| d.out == f.out);
            if f.tip != f.edge {
                let c = if held { strong() } else { veil(150) };
                p.add(Shape::line(trace(pos2(edge, body.bottom() - 2.0), pos2(tip, body.top() + 2.0), f.curve), stroke(1.5, c)));
            }
            // on the side where the music is whole, but never outside the section, where the grips for trimming are
            let x0 = if f.out { tip - TAB.x } else { tip };
            let (lo, hi) = (x(f.i, s.sections[f.i].start) + 4.0, x(f.i, s.sections[f.i].end) - TAB.x - 4.0);
            let x0 = if hi > lo { x0.clamp(lo, hi) } else { (lo + hi) / 2.0 };
            let at = Rect::from_min_size(pos2(x0, body.bottom() - 3.0 - TAB.y), TAB);
            if !edit || (!at.intersects(r) && !held) {
                continue;
            }
            let name = if f.out { self.t("เฟดออก", "Fade out") } else { self.t("เฟดเข้า", "Fade in") };
            let tip_text = if f.out { self.t("ลากเพื่อให้เพลงค่อย ๆ เบาลงตอนจบ", "Drag to let the music go out slowly") } else { self.t("ลากเพื่อให้เพลงค่อย ๆ ดังขึ้นตอนเริ่ม", "Drag to let the music come in slowly") };
            let g = ui.interact(at.intersect(r), Id::new(("fade", f.out)), Sense::drag());
            g.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, name));
            let hot = g.hovered() || g.dragged();
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if held {
                p.line_segment([pos2(tip, body.top()), pos2(tip, body.bottom())], stroke(1.5, accent()));
            }
            p.rect(at, 4.0, if hot { mix(accent(), strong(), 0.25) } else { accent() }, stroke(1.0, shade(90)), StrokeKind::Outside);
            let c = at.center();
            p.add(Shape::convex_polygon(vec![c + vec2(-d * 7.0, 5.0), c + vec2(d * 7.0, 5.0), c + vec2(d * 7.0, -5.0)], strong(), Stroke::NONE));
            let Some(m) = g.interact_pointer_pos() else {
                if self.fade_drag.is_none() {
                    g.on_hover_text(tip_text);
                }
                continue;
            };
            if g.drag_started() {
                let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(m);
                self.fade_drag = Some(FadeDrag { out: f.out, secs: s.fade(f.out), grab: from.x - tip });
            }
            let Some(mut h) = self.fade_drag.filter(|h| h.out == f.out) else { continue };
            // the beat nearest to the hand, as far as this fade may reach
            let to = f.edge + ((m.x - h.grab - edge) as f64 / pps);
            let most = s.fade_most(f.out);
            let beats = s.cuts().into_iter().map(|c| (c - f.edge) * d as f64).filter(|l| *l > 1e-3 && *l < most + 1e-3);
            let want = (to - f.edge) * d as f64;
            h.secs = beats.chain([0.0]).min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs())).unwrap_or(0.0).min(most);
            self.fade_drag = Some(h);
            let long = self.fade_text(s, f.out, h.secs);
            let text = format!("{name} {long}");
            let w = 24.0 + p.layout_no_wrap(crate::screen::thai::shape(&text), bold(14.0), ink()).size().x;
            let c = pos2((x(f.i, f.edge + h.secs * d as f64) + d * (TAB.x + 10.0 + w / 2.0)).clamp(r.left() + w / 2.0 + 6.0, r.right() - w / 2.0 - 6.0), body.center().y);
            p.rect(Rect::from_center_size(c, vec2(w, 28.0)), 6.0, shade(225), stroke(1.0, accent()), StrokeKind::Inside);
            line(&p, c, Align2::CENTER_CENTER, &text, bold(14.0), strong(), w);
            if g.drag_stopped() {
                self.fade_drag = None;
                if (h.secs - s.fade(f.out)).abs() > 1e-6 {
                    self.new_step();
                    if let Some(s) = self.song_mut() {
                        s.set_fade(h.out, h.secs);
                    }
                }
            }
        }
    }
    /// How long a fade is in bars and beats, or in seconds where it isn't a number of beats.
    pub fn fade_text(&self, s: &Song, out: bool, secs: f64) -> String {
        let Some((_, a, b)) = s.fade_room(out).filter(|_| secs > 1e-3) else { return self.t("ไม่มี", "none").into() };
        let tip = if out { b - secs } else { a + secs };
        if s.cuts().iter().any(|c| (c - tip).abs() < 2e-3) || secs > b - a - 2e-3 {
            let l = if out { self.long_in(s, tip, b) } else { self.long_in(s, a, tip) };
            if !l.is_empty() {
                return l;
            }
        }
        self.tell(msg!("{secs} วินาที", "{secs} s", secs = format!("{:.1}", secs * s.ratio())))
    }
}
