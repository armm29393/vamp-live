//! The chosen section's two ends, dragged to another beat.
use super::waveform::Sound;
use super::*;

/// Room for a grip, beside the end it moves.
const GRIP: f32 = 13.0;

/// Where an end of a section goes that is dragged to `to`: the nearest beat that leaves at least one in the section.
pub(super) fn nearest_cut(s: &Song, sec: &Section, front: bool, to: f64) -> f64 {
    let now = if front { sec.start } else { sec.end };
    let fits = |c: f64| {
        let (a, b) = if front { (c, sec.end) } else { (sec.start, c) };
        b - a >= s.tempo_at(a + 1e-4).beat_secs() * 0.95
    };
    let l = s.cuts().into_iter().filter(|c| fits(*c)).chain([now]);
    l.min_by(|a, b| (a - to).abs().total_cmp(&(b - to).abs())).unwrap_or(now)
}

impl App {
    /// A frame round the chosen section with a grip at each end. The song stays as it is until the grip is let go: what will
    /// go is dimmed in its place, and what comes back is drawn over the neighbour. `x0` is where the section begins on the screen.
    pub(super) fn trim_grips(&mut self, ui: &Ui, r: Rect, body: Rect, s: &Song, i: usize, x0: f32, snd: &Sound) {
        let sec = &s.sections[i];
        let x = |t: f64| x0 + ((t - sec.start) * snd.pps) as f32;
        let p = ui.painter().with_clip_rect(r);
        let held = self.trim.filter(|t| t.sec == sec.id);
        let (mut a, mut b) = held.map_or((sec.start, sec.end), |t| if t.front { (t.to, sec.end) } else { (sec.start, t.to) });
        let (mut done, mut gone) = (false, held.is_some_and(|t| !t.grab.is_nan()));
        let mut hot = [false; 2];
        for (k, front) in [true, false].into_iter().enumerate() {
            let (edge, d) = if front { (x(a), -GRIP) } else { (x(b), GRIP) };
            let at = Rect::from_x_y_ranges(edge.min(edge + d)..=edge.max(edge + d), body.y_range()).expand2(vec2(3.0, 0.0));
            // a grip in the hand is still held when it has been taken out of the picture
            if !at.intersects(r) && held.is_none_or(|t| t.front != front) {
                continue;
            }
            let g = ui.interact(at.intersect(r), Id::new(("trim", front)), Sense::drag());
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
                t.to = nearest_cut(s, sec, front, sec.start + (m.x - t.grab - x0) as f64 / snd.pps);
                (a, b) = if front { (t.to, sec.end) } else { (sec.start, t.to) };
            }
            done |= g.drag_stopped();
            gone &= !g.dragged() && !done;
        }
        // drawn while it is dragged
        let col = kind_color(sec.kind);
        if self.trim.is_some() {
            for (from, to, cut) in [(sec.start, a, a > sec.start), (b, sec.end, b < sec.end), (a, sec.start, a < sec.start), (sec.end, b, b > sec.end)] {
                if to - from < 1e-6 {
                    continue;
                }
                let q = Rect::from_x_y_ranges(x(from)..=x(to), body.y_range());
                if cut {
                    p.rect_filled(q, 0.0, band().gamma_multiply(0.78));
                } else {
                    p.rect_filled(q, 0.0, mix(band(), col, 0.17));
                    let mut mesh = Mesh::default();
                    snd.draw(&mut mesh, body, (x0, sec.start), (q.left().max(r.left()), q.right().min(r.right())), col, f32::MIN, |_| 1.0);
                    p.add(mesh);
                }
            }
            // every beat it can snap to, also without the grid or far out
            for t in s.cuts() {
                let x = x(t);
                if x > r.left() && x < r.right() && t > a.min(sec.start) - 1e-3 && t < b.max(sec.end) + 1e-3 {
                    p.line_segment([pos2(x, body.bottom() - 7.0), pos2(x, body.bottom() - 1.0)], stroke(1.0, veil(120)));
                }
            }
        }
        let q = Rect::from_x_y_ranges(x(a)..=x(b), body.y_range());
        p.rect_stroke(q, 0.0, stroke(2.5, accent()), StrokeKind::Outside);
        for (front, hot) in [(true, hot[0]), (false, hot[1])] {
            let (edge, d, round) = if front { (q.left(), -1.0, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }) } else { (q.right(), 1.0, CornerRadius { nw: 0, sw: 0, ne: 6, se: 6 }) };
            let g = Rect::from_x_y_ranges(edge.min(edge + d * GRIP)..=edge.max(edge + d * GRIP), body.y_range()).expand2(vec2(0.0, 2.5));
            p.rect_filled(g, round, if hot { mix(accent(), Color32::WHITE, 0.25) } else { accent() });
            let c = g.center();
            p.add(Shape::line(vec![c + vec2(-d * 2.5, -7.0), c + vec2(d * 2.5, 0.0), c + vec2(-d * 2.5, 7.0)], stroke(2.0, Color32::WHITE)));
        }
        // the hand is gone without having let go
        if gone {
            self.trim = None;
        }
        let Some(t) = self.trim else { return };
        let was = if t.front { sec.start } else { sec.end };
        if t.to != was {
            let less = if t.front { t.to > was } else { t.to < was };
            let long = self.long(t.to, was);
            let long = if long.is_empty() { format!("{:.2} s", (t.to - was).abs()) } else { long };
            let text = self.tell(if less { msg!("ตัด {long}", "Cut {long}", long) } else { msg!("คืน {long}", "Add {long}", long) });
            let w = 24.0 + p.layout_no_wrap(crate::screen::thai::shape(&text), bold(14.0), ink()).size().x;
            // beside the grip, outside the section
            let c = x(t.to) + if t.front { -1.0 } else { 1.0 } * (GRIP + 8.0 + w / 2.0);
            let c = pos2(c.clamp(r.left() + w / 2.0 + 6.0, r.right() - w / 2.0 - 6.0), body.center().y);
            p.rect(Rect::from_center_size(c, vec2(w, 28.0)), 6.0, Color32::from_black_alpha(225), stroke(1.0, accent()), StrokeKind::Inside);
            line(&p, c, Align2::CENTER_CENTER, &text, bold(14.0), Color32::WHITE, w);
        }
        if done {
            self.trim = None;
            if t.to != was {
                self.new_step();
                let cut = self.song_mut().and_then(|s| s.trim_to(i, a, b));
                self.cues_gone(cut.unwrap_or(0));
            }
        }
    }
}
