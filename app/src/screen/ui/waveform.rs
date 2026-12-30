//! The song itself: sections, waveform, cues and the playhead.
use super::*;
use std::sync::Arc;

/// How far the playhead's line is from the left.
const HEAD: f32 = 75.0;

/// What a stretch of the recording sounds like, as a picture.
pub(super) struct Sound {
    pub peaks: Arc<Vec<u8>>,
    /// peaks to a second of the recording, and points on the screen
    pub per: f64,
    pub pps: f64,
}
impl Sound {
    /// Draws what lies between two places on the screen (`xs`): a pale shape with a lighter heart. `from` is a place on the
    /// screen and where in the recording that is: each stroke belongs to a place in the song, not on the screen, and is
    /// dragged along with it. Up to `played` it is darker, and as low as `part` says for a place in the recording.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, mesh: &mut Mesh, body: Rect, from: (f32, f64), xs: (f32, f32), col: Color32, played: f32, part: impl Fn(f64) -> f32) {
        let pad = ((body.height() - 40.0) * 0.27).clamp(8.0, 16.0).min(body.height() / 7.0);
        let mid = body.center().y + pad * 0.375;
        let half = body.height() / 2.0 - pad;
        let pale = mix(tone(Color32::from_rgb(0xd2, 0xd4, 0xd4)), col, 0.2);
        let mut n = (xs.0 - from.0).floor();
        while from.0 + n < xs.1 {
            let x = from.0 + n;
            let o = from.1 + n as f64 / self.pps;
            let (k0, k1) = ((o * self.per) as usize, ((o + 1.0 / self.pps) * self.per) as usize);
            let v = self.peaks.get(k0..(k1 + 1).min(self.peaks.len())).and_then(|l| l.iter().max()).copied().unwrap_or(0);
            let v = (v as f32 / 255.0 * part(o)).powf(1.15) * half;
            let c = if x < played { mix(band(), pale, 0.42) } else { mix(band(), pale, 0.74) };
            let v = v.max(0.5);
            mesh.add_colored_rect(Rect::from_min_max(pos2(x, mid - v), pos2(x + 1.0, mid + v)), c);
            if v > 2.0 {
                let v = v * 0.55;
                mesh.add_colored_rect(Rect::from_min_max(pos2(x, mid - v), pos2(x + 1.0, mid + v)), mix(c, pale, if x < played { 0.12 } else { 0.5 }));
            }
            n += 1.0;
        }
    }
}

/// A song as it lies on the screen, with the place that stands under the playhead's line.
pub(super) struct Lay<'a> {
    s: &'a Song,
    /// the whole row, and the part of it the blocks stand in
    r: Rect,
    body: Rect,
    /// where the line is, and how far the song has been moved under it
    head: f32,
    left: f64,
    pub snd: Sound,
}
impl<'a> Lay<'a> {
    pub fn new(ui: &Ui, s: &'a Song, r: Rect, body: Rect, view: f64, snd: Sound) -> Self {
        // the song moves by whole pixels of the screen, so everything drawn on it moves as one
        let dots = ui.ctx().pixels_per_point() as f64;
        Lay { s, r, body, head: r.left() + HEAD, left: (view * snd.pps * dots).round() / dots, snd }
    }
    /// Where a place in the song is on the screen.
    pub fn x(&self, t: f64) -> f32 {
        self.head + (t * self.snd.pps - self.left) as f32
    }
    /// The section at a place on the screen, and where it begins.
    pub fn under(&self, x: f32) -> Option<(usize, f64)> {
        let l = self.s.sections.iter().enumerate().map(|(i, sec)| (i, self.s.section_start(i), sec.len()));
        l.into_iter().find(|(_, t, len)| x >= self.x(*t) && x < self.x(t + len)).map(|(i, t, _)| (i, t))
    }
    /// The sections with their bars and what they sound like, `here` a little brighter. Up to `played`, a place on the screen,
    /// the sound is darker. Answers with the sections in sight.
    pub fn blocks(&self, p: &Painter, grid: bool, here: usize, played: f32, slopes: &[fades::Slope]) -> Vec<(usize, Rect)> {
        let (s, r, body, pps) = (self.s, self.r, self.body, self.snd.pps);
        let beats = s.beats();
        let inset = if body.height() < 56.0 { 4.0 } else { 12.0 };
        let mut t0 = 0.0;
        let mut mesh = Mesh::default();
        let mut seen = vec![];
        for (i, sec) in s.sections.iter().enumerate() {
            let (a, b) = (self.x(t0), self.x(t0 + sec.len()));
            if b > r.left() && a < r.right() {
                let col = kind_color(sec.kind);
                let q = Rect::from_min_max(pos2(a + 0.5, body.top()), pos2((b - 0.5).max(a + 2.0), body.bottom()));
                let here = i == here;
                p.rect(q, 8.0, mix(band(), col, if here { 0.17 } else { 0.11 }), stroke(1.0, mix(band(), col, if here { 0.55 } else { 0.32 })), StrokeKind::Inside);
                // bars, and beats when there is room
                if grid {
                    let every = if pps * 2.0 < 24.0 { 4 } else { 1 };
                    for bt in beats.iter().filter(|x| x.0 >= sec.start + 1e-3 && x.0 < sec.end - 1e-3) {
                        let bar = bt.1 == 0 && bt.2 % every == 1 % every;
                        if bar || (bt.1 != 0 && pps > 26.0) {
                            let x = self.x(t0 + bt.0 - sec.start);
                            let c = veil(if bar { 74 } else { 24 });
                            mesh.add_colored_rect(Rect::from_min_max(pos2(x, body.top() + inset), pos2(x + 1.0, body.bottom() - inset)), c);
                        }
                    }
                }
                // the first click stands right on the edge
                let edge = if s.tracks.is_empty() { 0.0 } else { 1.0 };
                self.snd.draw(&mut mesh, body, (a, sec.start), ((a + edge).max(r.left()), b.min(r.right()) - 1.0), col, played, |t| slopes.iter().filter(|f| f.i == i).map(|f| f.at(t)).product());
                seen.push((i, q));
            }
            t0 += sec.len();
        }
        p.add(mesh);
        seen
    }
    /// The badge of a section with its name, which stays in sight while the section goes by: `size` 1 is that of the big row.
    pub fn badge(&self, cl: &Painter, sec: &Section, q: Rect, y: f32, size: f32) {
        if self.s.unnamed() {
            return;
        }
        let col = kind_color(sec.kind);
        let x = (q.left() + 21.0).max(self.r.left() + 21.0).min((q.right() - 16.0).max(q.left() + 14.0));
        let c = pos2(x, y);
        cl.circle(c, 12.0 * size, if light() { face() } else { mix(band(), Color32::BLACK, 0.25) }, stroke(1.8 * size, col));
        line(cl, c, Align2::CENTER_CENTER, &sec.abbr(), plain(11.5 * size), strong(), 24.0 * size);
        if q.right() - x > 96.0 {
            let at = pos2(x + 7.0 + 12.0 * size, c.y);
            let g = cl.layout_no_wrap(sec.title(), plain(12.5 * size.max(0.88)), mix(col, strong(), 0.55));
            cl.rect_filled(Rect::from_min_max(pos2(at.x - 3.0, c.y - 9.0 * size), pos2(at.x + g.size().x + 5.0, c.y + 9.0 * size)), 4.0, mix(band(), col, 0.13).gamma_multiply(0.85));
            cl.galley(pos2(at.x, c.y - g.size().y / 2.0), g, ink());
        }
    }
    /// The playhead's line, from the top of the row down to `low`.
    pub fn line(&self, p: &Painter, low: f32, c: Color32) {
        let (x, top) = (self.head, self.r.top());
        p.rect_filled(Rect::from_min_max(pos2(x - 3.0, top), pos2(x + 3.0, low)), 0.0, shade(70));
        p.rect_filled(Rect::from_min_max(pos2(x - 1.5, top), pos2(x + 1.5, low)), 0.0, c);
        p.add(Shape::convex_polygon(vec![pos2(x - 6.0, top), pos2(x + 6.0, top), pos2(x, top + 7.0)], c, Stroke::NONE));
    }
    /// The whole song in one thin line at the bottom of the row, with a dot at `at`. Pressed or dragged, it says which place
    /// is wanted.
    pub fn thin(&self, ui: &Ui, p: &Painter, id: &str, here: usize, at: f64) -> Option<f64> {
        let (r, len) = (self.r, self.s.map_len());
        let bar = Rect::from_min_max(pos2(r.left() + 16.0, r.bottom() - 10.0), pos2(r.right() - 16.0, r.bottom() - 6.0));
        let xs = |t: f64| bar.left() + (t / len.max(0.01)) as f32 * bar.width();
        let mut t0 = 0.0;
        for (i, sec) in self.s.sections.iter().enumerate() {
            let c = mix(band(), kind_color(sec.kind), if i == here { 0.95 } else { 0.42 });
            p.rect_filled(Rect::from_min_max(pos2(xs(t0) + 1.0, bar.top()), pos2(xs(t0 + sec.len()) - 1.0, bar.bottom())), 2.0, c);
            t0 += sec.len();
        }
        p.circle_filled(pos2(xs(at), bar.center().y), 4.5, strong());
        let b = ui.interact(bar.expand2(vec2(0.0, 4.0)), Id::new(id), Sense::click_and_drag());
        let m = b.interact_pointer_pos().filter(|_| b.clicked() || b.dragged())?;
        Some(((m.x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64 * len)
    }
}

impl App {
    pub(super) fn waveform(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0.0, band());
        for y in [r.top(), r.bottom()] {
            p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], stroke(1.0, tone(Color32::from_rgb(0x0c, 0x0d, 0x0e))));
        }
        let Some(s) = self.song().cloned() else {
            let t = self.t("ลากไฟล์เสียงหรือโฟลเดอร์เพลงมาวางที่นี่ได้เลย", "Drop audio files or song folders here");
            p.text(r.center(), Align2::CENTER_CENTER, t, plain(17.0), dim());
            return;
        };
        // a song that was picked while this one plays takes most of the room for a while
        if self.peek_rows(ui, r) {
            return;
        }
        // blocks, a row for cues, then the whole song as a thin line
        let body = Rect::from_min_max(pos2(r.left(), r.top() + 12.0), pos2(r.right(), r.bottom() - 28.0));
        let touch = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 13.0));
        for s in [Spot::Now, Spot::Sections] {
            spot(ui, s, r);
        }
        let cue_y = body.bottom() + 9.0;
        let (now, len) = (self.now(), s.map_len());
        let on = self.playing();
        let pps = WAVE_PPS * self.zoom as f64 * s.ratio();
        let head = r.left() + HEAD;
        let resp = ui.interact(touch, Id::new("wave"), Sense::click_and_drag());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Waveform"));
        // looking ahead ends by itself: left alone for a while, the song slides back to what is playing
        let time = ui.input(|i| i.time);
        let mut view = self.scroll.unwrap_or(now);
        let ease = |k: f64| k * k * (3.0 - 2.0 * k);
        if on && self.scroll.is_some() {
            let k = ((time - self.looked - LOOK_SECS) / 0.35).clamp(0.0, 1.0);
            view += (now - view) * ease(k);
            if k >= 1.0 {
                self.scroll = None;
            }
        }
        // let go between two bars, it slides to the one it snaps to
        let mut sliding = false;
        if let Some(l) = self.landing.filter(|l| !on && self.scroll == Some(l.from) && l.to != l.from) {
            let k = ((time - l.at) / SNAP_SECS).clamp(0.0, 1.0);
            view += (l.to - view) * ease(k);
            sliding = k > 0.0;
            ui.ctx().request_repaint();
        }
        if resp.is_pointer_button_down_on() {
            // caught on its way back, it stays under the finger; two taps never land on different sections
            self.scroll = self.scroll.map(|_| view);
            self.pushed = self.pushed.map(|_| 0.0);
            self.looked = time;
        }
        if resp.dragged() {
            view = (view - resp.drag_delta().x as f64 / pps).clamp(0.0, len);
            (self.scroll, self.pushed) = (Some(view), Some(0.0));
        }
        // wherever the pointer is on the song: a grip or a key on top of it takes presses, not two fingers
        if ui.rect_contains_pointer(touch) && ui.ctx().dragged_id().is_none_or(|id| id == resp.id) {
            let (d, z) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if d.x != 0.0 {
                let (was, before) = (view, self.pushed.filter(|_| !sliding).unwrap_or(0.0));
                view = (view - d.x as f64 / pps).clamp(0.0, len);
                (self.scroll, self.looked, self.pushed) = (Some(view), time, Some(before + view - was));
            }
            self.zoom = (self.zoom * z).clamp(ZOOM.0, ZOOM.1);
        }
        // standing still, the song is moved under the playhead; while playing this only looks ahead
        let snap = self.pushed.filter(|_| self.st.snap && !on);
        let rest = |t: f64| snap.map_or(t, |by| s.bar_near(t, (by.abs() * pps > SNAP_STEP).then_some(t - by)));
        let moving = resp.dragged() || resp.is_pointer_button_down_on() || ui.ctx().is_being_dragged(Id::new("mini")) || ui.input(|i| i.smooth_scroll_delta.x != 0.0);
        // the bar it is about to snap to
        let mut goal = None;
        if on {
            if self.landing.take().is_some() {
                (self.scroll, self.pushed, view) = (None, None, now);
            }
        } else if let Some(t) = self.scroll {
            match self.landing.filter(|l| l.from == t) {
                _ if moving => {
                    self.landing = None;
                    goal = snap.map(|_| rest(t));
                }
                // the picture stays where the hand left it until the player has moved there
                Some(l) => {
                    goal = snap.map(|_| l.to);
                    let there = l.to == t || time >= l.at + SNAP_SECS;
                    if there && ((now - l.to).abs() * pps < 0.5 || l.since.elapsed().as_millis() > 300) {
                        (self.scroll, self.landing, self.pushed, view) = (None, None, None, now);
                    }
                }
                // the player goes there at once, so a song started right now starts on the bar
                None => {
                    let (to, pushed) = (rest(t), self.pushed);
                    let at = if pushed.is_some_and(|by| by != 0.0) { self.looked + SNAP_REST } else { time };
                    self.seek(to);
                    (self.scroll, self.pushed, goal) = (Some(t), pushed, snap.map(|_| to));
                    self.landing = Some(Landing { from: t, to, at, since: Instant::now() });
                }
            }
        }
        let lay = Lay::new(ui, &s, r, body, view, self.sound(self.cur));
        let xt = |t: f64| lay.x(t);
        let elem = if on || self.scroll.is_none() { self.elem() } else { s.locate(view + 1e-6).0 };
        let looping = self.audio.sh.looping.load(Relaxed);
        let slopes = self.slopes(&s);
        let mouse = resp.hover_pos();
        let hit = mouse.and_then(|m| lay.under(m.x));
        // the line never leaves its place. What has been played is darker, so it still shows when looking ahead
        let hx = if on && self.scroll.is_some() { xt(now) } else { head };
        for (i, q) in lay.blocks(&p, self.st.grid, elem, hx, &slopes) {
            let sec = &s.sections[i];
            let cl = p.with_clip_rect(q.intersect(r));
            lay.badge(&cl, sec, q, q.top() + 20.0, 1.0);
            let looped = looping > 0 && i == elem;
            if (sec.infinite || looped) && q.width() > 70.0 {
                let c = pos2(q.right() - 24.0, q.top() + 20.0);
                if looped {
                    cl.circle(c, 15.0, mix(band(), ORANGE, 0.2), stroke(1.5, ORANGE));
                }
                let g = if sec.infinite || looping == 2 { Icon::Infinite } else { Icon::Loop };
                icon(&cl, g, c, 9.0, if looped { strong() } else { veil(110) });
            }
            self.outline(ui, &p, i, q, looped);
        }
        match self.sel_sec.filter(|_| self.edit == Edit::Sections).and_then(|id| s.sections.iter().position(|x| x.id == id)) {
            Some(i) => self.trim_grips(ui, Rect::from_x_y_ranges(r.x_range(), body.y_range()).expand2(vec2(0.0, 3.0)), body, &s, i, xt(s.section_start(i)), &lay.snd),
            None => self.trim = None,
        }
        let whole = Rect::from_x_y_ranges(r.x_range(), body.y_range());
        self.fade_grips(ui, whole, body, &s, &slopes, |i, t| xt(s.section_start(i) + t - s.sections[i].start), pps);
        // cues sit under the song as small arrows
        let place = |sec: u64, off: f64| s.sections.iter().position(|x| x.id == sec).map(|i| s.section_start(i) + off);
        let mut on_cue = false;
        let marks: Vec<(Edit, u64, f64, &str)> = (s.midi.iter().map(|c| (Edit::Midi, c.id, c.section, c.offset, "")))
            .chain(s.voice.iter().map(|c| (Edit::Voice, c.id, c.section, c.offset, c.say.as_str())))
            .chain(s.autos.iter().map(|c| (Edit::Auto, c.id, c.section, c.offset, "")))
            .filter_map(|(k, id, sec, off, say)| Some((k, id, place(sec, off)?, say)))
            .collect();
        for (n, (kind, id, t, say)) in marks.iter().enumerate() {
            // cues at one spot stand side by side
            let same = |m: &&(Edit, u64, f64, &str)| (m.2 - t).abs() < 0.01;
            let (before, all) = (marks[..n].iter().filter(same).count(), marks.iter().filter(same).count());
            let x = xt(*t) + (before as f32 - (all - 1) as f32 / 2.0) * 11.0;
            if x < r.left() - 90.0 || x > r.right() + 10.0 {
                continue;
            }
            let (sel, c) = match kind {
                Edit::Auto => (self.sel_auto == Some(*id), ORANGE),
                Edit::Voice => (self.sel_voice == Some(*id), SKY),
                _ => (self.sel_midi == Some(*id), VIOLET),
            };
            let k = if sel { 1.5 } else { 1.0 };
            if sel {
                p.line_segment([pos2(x, body.top()), pos2(x, cue_y)], stroke(1.5, c));
            }
            p.add(Shape::convex_polygon(vec![pos2(x, cue_y - 5.0 * k), pos2(x + 5.0 * k, cue_y + 3.0 * k), pos2(x - 5.0 * k, cue_y + 3.0 * k)], c, Stroke::NONE));
            let mut wide = 6.0;
            if !say.is_empty() {
                let q = line(&p, pos2(x + 5.0 * k + 4.0, cue_y - 0.5), Align2::LEFT_CENTER, say, plain(11.0), mix(c, strong(), 0.35), 90.0);
                wide = q.right() - x;
            }
            if mouse.is_some_and(|m| m.x > x - 6.0 && m.x < x + wide && m.y > body.bottom() - 4.0) && resp.clicked() && !self.stage {
                on_cue = true;
                self.edit = *kind;
                match kind {
                    Edit::Auto => self.sel_auto = Some(*id),
                    Edit::Voice => self.sel_voice = Some(*id),
                    _ => self.sel_midi = Some(*id),
                }
            }
        }
        // start and end points
        for (t, k) in [(s.start_point, 1.0), (s.end_point, -1.0)] {
            if let Some(t) = t {
                let x = xt(t);
                p.line_segment([pos2(x, body.top()), pos2(x, body.bottom())], stroke(1.5, GREEN));
                p.add(Shape::convex_polygon(vec![pos2(x, body.bottom() - 12.0), pos2(x + 8.0 * k, body.bottom() - 6.0), pos2(x, body.bottom())], GREEN, Stroke::NONE));
            }
        }
        if let Some(x) = goal.map(xt) {
            p.rect_filled(Rect::from_min_max(pos2(x - 1.0, body.top()), pos2(x + 1.5, body.bottom())), 0.0, SKY);
        }
        // faint while the song under it is not what is being heard
        let c = if on && self.scroll.is_some() { grey(0x80) } else { strong() };
        lay.line(&p, cue_y + 4.0, c);
        if resp.clicked() && !on_cue {
            if let (Some((i, t0)), Some(m)) = (hit, mouse) {
                if self.edit == Edit::Sections {
                    self.sel_sec = Some(s.sections[i].id);
                }
                if on {
                    // one tap changes nothing in a running show; it takes two
                    if self.edit != Edit::Sections && resp.double_clicked() {
                        self.pick_section(i);
                    }
                } else if resp.double_clicked() || resp.triple_clicked() {
                    // the first tap has brought another part of the song under the mouse; this one was meant for the same section
                } else if matches!(self.edit, Edit::Off | Edit::Setlist) || m.y < body.top() + 34.0 {
                    self.seek(t0);
                } else {
                    // things are split and placed at the playhead, so here it goes to the very spot
                    self.seek(view + (m.x - head) as f64 / pps);
                }
            }
        }
        if on && self.scroll.is_some() {
            let q = Rect::from_min_size(pos2(r.right() - 160.0, body.bottom() - 38.0), vec2(148.0, 30.0));
            if key(ui, q, Icon::None, self.t("กลับไปที่กำลังเล่น", "Back to playhead"), ink(), Some(accent()), true).clicked() {
                self.looked = time - LOOK_SECS;
            }
        }
        if let Some(t) = lay.thin(ui, &p, "mini", elem, if on { now } else { view }) {
            (self.scroll, self.looked, self.pushed) = (Some(t), time, Some(0.0));
        }
    }
    /// What a song sounds like, as wide as it is shown now.
    pub(super) fn sound(&mut self, i: usize) -> Sound {
        let k = self.set.songs[i].ratio();
        let (peaks, frames) = self.wave(i);
        Sound { peaks, per: k * self.audio.rate as f64 / frames as f64, pps: WAVE_PPS * self.zoom as f64 * k }
    }
    /// Marks the section that repeats, and the one that was asked for.
    pub(super) fn outline(&self, ui: &Ui, p: &Painter, i: usize, q: Rect, looped: bool) {
        if looped {
            p.rect_stroke(q, 8.0, stroke(1.5, ORANGE), StrokeKind::Inside);
        }
        if self.audio.sh.enq.load(Relaxed) == i as i32 {
            let a = (ui.input(|i| i.time) * 6.0).sin() as f32 * 0.35 + 0.65;
            p.rect_stroke(q, 8.0, stroke(2.5, strong().gamma_multiply(a)), StrokeKind::Inside);
        }
    }
}
