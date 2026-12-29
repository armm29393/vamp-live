//! Another song looked at while one plays, so that it can begin somewhere else than at its start.
use super::waveform::Lay;
use super::*;

/// How long the picture takes to open and to go back.
const OPEN_SECS: f64 = 0.18;
const BACK_SECS: f64 = 0.35;

fn ease(k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}
/// The last place a song can begin at: begun in its last bar it would be over at once.
pub(super) fn latest(s: &Song) -> f64 {
    let len = s.map_len();
    (s.end_point.unwrap_or(len).min(len) - s.tempos[0].bar_secs()).max(0.0)
}

impl App {
    /// The picked song is to begin at its next section, or at the one before.
    pub fn peek_section(&mut self, next: bool) {
        let Some((i, mut k)) = self.pending.zip(self.peeked()) else { return };
        let s = &self.set.songs[i];
        let at = s.locate(k.to + 1e-6).0;
        let to = if next { (at + 1).min(s.sections.len() - 1) } else { at.saturating_sub(1) };
        let t = s.section_start(to).min(latest(s));
        // at either end there is no further to go
        let further = if next { t > k.to } else { t < k.to };
        if further {
            (k.to, k.pushed, k.chosen) = (t, None, true);
            self.warm_at(i, t);
        }
        k.looked = None;
        self.peek = Some(k);
    }
    /// The song that plays as a low strip, and under it the one that was picked, both with their lines at the same place.
    /// Moved or tapped, that one begins at what stands under its line, and stays. Left alone, it makes way again and only
    /// goes on waiting. Says whether there is one.
    pub(super) fn peek_rows(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let Some((i, mut k)) = self.pending.zip(self.peeked()) else { return false };
        let time = ui.input(|i| i.time);
        let since = *k.since.get_or_insert(time);
        let mut looked = k.looked.unwrap_or(time);
        let gone = if k.chosen { 0.0 } else { (time - looked - PEEK_SECS) / BACK_SECS };
        if gone >= 1.0 {
            self.peek = None;
            return false;
        }
        // what a hand was doing to the song that plays has come to its end
        if self.scroll.is_some() && !self.playing() {
            self.seek(self.at());
        }
        (self.scroll, self.landing, self.pushed, self.trim, self.fade_drag) = (None, None, None, None, None);
        let s = self.set.songs[i].clone();
        let low = (r.height() * 0.3).clamp(30.0, 72.0);
        let open = ease((time - since) / OPEN_SECS) * (1.0 - ease(gone));
        // it comes up from below at its whole height
        let cut = (r.bottom() - (r.height() - low) * open as f32).round();
        let row = Rect::from_min_size(pos2(r.left(), cut), vec2(r.width(), r.height() - low));
        self.playing_strip(ui, Rect::from_min_max(r.min, pos2(r.right(), cut)));

        let clip = row.intersect(r);
        let p = ui.painter().with_clip_rect(clip);
        p.rect_filled(clip, 0.0, band());
        let body = Rect::from_min_max(pos2(r.left(), row.top() + 10.0), pos2(r.right(), row.bottom() - 16.0));
        let touch = Rect::from_min_max(row.min, pos2(r.right(), row.bottom() - 13.0)).intersect(r);
        let resp = ui.interact(touch, Id::new("peek"), Sense::click_and_drag());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Waveform of the picked song"));
        let most = latest(&s);
        let pps = WAVE_PPS * self.zoom as f64 * s.ratio();
        let mut held = resp.is_pointer_button_down_on() || ui.ctx().is_being_dragged(Id::new("peek mini"));
        if resp.dragged() {
            k.view = (k.view - resp.drag_delta().x as f64 / pps).clamp(0.0, most);
            (k.pushed, k.chosen) = (Some(0.0), true);
        }
        if ui.rect_contains_pointer(touch) && ui.ctx().dragged_id().is_none_or(|id| id == resp.id) {
            let (d, z) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if d.x != 0.0 {
                let was = k.view;
                k.view = (was - d.x as f64 / pps).clamp(0.0, most);
                (k.pushed, k.chosen) = (Some(k.pushed.unwrap_or(0.0) + k.view - was), true);
                looked = time;
            }
            if z != 1.0 {
                self.zoom = (self.zoom * z).clamp(ZOOM.0, ZOOM.1);
                looked = time;
            }
        }
        // two fingers or the wheel rest for a moment before it snaps
        held |= k.pushed.is_some_and(|by| by != 0.0) && time - looked < SNAP_REST;
        if let Some(by) = k.pushed {
            k.to = if self.st.snap { s.bar_near(k.view, (by.abs() * pps > SNAP_STEP).then_some(k.view - by)).min(most) } else { k.view };
            if !held {
                k.pushed = None;
                self.warm_at(i, k.to);
            }
        } else if k.view != k.to && !held {
            let d = k.to - k.view;
            let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.1) as f64;
            k.view = if d.abs() * pps < 0.5 { k.to } else { k.view + d * (1.0 - (-dt * 18.0).exp()) };
        }
        if resp.is_pointer_button_down_on() || resp.dragged() {
            looked = time;
        }

        let lay = Lay::new(ui, &s, row, body, k.view, self.sound(i));
        let (x, here) = (lay.x(k.view), s.locate(k.view + 1e-6).0);
        // what lies before the line won't be heard, and is darker
        let seen = lay.blocks(&p, self.st.grid, here, x, &self.slopes(&s));
        let size = if body.height() < 56.0 { 0.8 } else { 1.0 };
        for (n, q) in seen {
            lay.badge(&p.with_clip_rect(q.intersect(clip)), &s.sections[n], q, q.top() + 17.0 * size, size);
        }
        if k.pushed.is_some() && self.st.snap {
            let x = lay.x(k.to);
            p.rect_filled(Rect::from_min_max(pos2(x - 1.0, body.top()), pos2(x + 1.5, body.bottom())), 0.0, SKY);
        }
        // the edge between the two, and the line: in the colour of the card that waits
        p.line_segment([row.left_top(), row.right_top()], stroke(2.0, accent()));
        lay.line(&p, body.bottom() + 2.0, mix(accent(), strong(), 0.45));
        // the first tap has brought another section under the mouse: a second quick one was meant for the same
        if resp.clicked() && !resp.double_clicked() && !resp.triple_clicked() {
            if let Some((_, t)) = resp.interact_pointer_pos().and_then(|m| lay.under(m.x)) {
                (k.to, k.pushed, k.chosen) = (t.min(most), None, true);
                self.warm_at(i, k.to);
            }
        }
        if let Some(t) = lay.thin(ui, &p, "peek mini", here, k.view) {
            (k.view, k.pushed, k.chosen) = (t.min(most), Some(0.0), true);
            k.to = k.view;
            looked = time;
        }
        (k.since, k.looked) = (Some(since), Some(looked));
        self.peek = Some(k);

        // its name and the two ways on, in the corner that has not been reached yet
        let h = (body.height() - 8.0).clamp(20.0, 30.0);
        let mut right = r.right() - 12.0;
        let mut next = |w: f32| {
            let q = Rect::from_min_size(pos2(right - w, body.bottom() - h - 4.0), vec2(w, h));
            right = q.left() - 8.0;
            q
        };
        let (go, back) = (next(132.0), next(164.0));
        // on its way in or out it can't be pressed by mistake
        if open > 0.99 {
            if key(ui, go, Icon::None, self.t("เริ่มจากตรงนี้", "Start here"), strong(), Some(accent()), true).clicked() {
                self.act(Action::Select);
            }
            if key(ui, back, Icon::None, self.t("กลับเพลงที่เล่นอยู่", "Back to playing song"), ink(), None, true).clicked() {
                self.pick_song(self.cur);
            }
            title(&p, pos2(right, go.center().y), &s.title, mix(accent(), strong(), 0.6), 220.0);
        }
        ui.ctx().request_repaint();
        true
    }
    /// The song that plays, low but as wide as ever. A press on it goes back to it.
    fn playing_strip(&mut self, ui: &Ui, r: Rect) {
        let Some(s) = self.song().cloned() else { return };
        let p = ui.painter().with_clip_rect(r);
        let body = r.shrink2(vec2(0.0, 4.0));
        let lay = Lay::new(ui, &s, r, body, self.now(), self.sound(self.cur));
        let (here, looping) = (self.elem(), self.audio.sh.looping.load(Relaxed) > 0);
        for (i, q) in lay.blocks(&p, self.st.grid, here, lay.x(self.now()), &self.slopes(&s)) {
            lay.badge(&p.with_clip_rect(q.intersect(r)), &s.sections[i], q, q.center().y, 0.75);
            self.outline(ui, &p, i, q, looping && i == here);
        }
        lay.line(&p, r.bottom(), strong());
        title(&p, pos2(r.right() - 12.0, r.center().y), &s.title, ink(), 220.0);
        let b = ui.interact(r, Id::new("strip"), Sense::click());
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &s.title));
        if b.clicked() {
            self.pick_song(self.cur);
        }
    }
}
/// The name of a song, ending at a place on its waveform.
fn title(p: &Painter, end: Pos2, name: &str, c: Color32, most: f32) {
    let w = p.layout_no_wrap(crate::screen::thai::shape(name), bold(12.5), c).size().x.min(most);
    let q = Rect::from_min_max(pos2(end.x - w - 16.0, end.y - 10.0), pos2(end.x, end.y + 10.0));
    p.rect_filled(q, 5.0, band().gamma_multiply(0.88));
    line(p, pos2(q.left() + 8.0, end.y), Align2::LEFT_CENTER, name, bold(12.5), c, most);
}
