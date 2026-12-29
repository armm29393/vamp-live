//! A song that was picked while another one plays: its sections lie where those of the playing song were, to choose where it begins.
//! Everything about the song that plays stays as it is, above it.
use super::*;
use crate::screen::ui::peek::latest;

/// The line with its name and the two ways on, and the names of the sections under it.
const LINE: f32 = 26.0;
const NAMES: f32 = 22.0;

impl App {
    /// Says whether there is one. Left alone it makes way again, and only goes on waiting. A press on a section begins it there,
    /// a drag at any bar: on a line of the whole song a hand can't mean less.
    pub(super) fn peek_line(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let Some((i, mut k)) = self.pending.zip(self.peeked()) else { return false };
        let time = ui.input(|i| i.time);
        k.since.get_or_insert(time);
        let looked = k.looked.unwrap_or(time);
        k.looked = Some(looked);
        if !k.chosen && time - looked > PEEK_SECS {
            self.peek = None;
            return false;
        }
        let s = self.set.songs[i].clone();
        let (most, lights) = (latest(&s), self.st.skin == 2);
        let body = r.with_min_y(r.top() + LINE + 2.0);
        let per = body.width() as f64 / s.map_len().max(0.01);
        let place = |t: f64| body.left() + (t * per) as f32;
        let names = if lights { body.height() - 7.0 } else { NAMES };
        let block = |n: usize| { let t = s.section_start(n); Rect::from_min_max(pos2(place(t), body.top()), pos2(place(t + s.sections[n].len()), body.bottom())) };

        let e = ui.interact(body, Id::new("peek"), Sense::click_and_drag());
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Waveform of the picked song"));
        if let Some(m) = e.interact_pointer_pos().filter(|_| e.clicked() || e.dragged() || e.drag_stopped()) {
            let t = ((m.x - body.left()) as f64 / per).clamp(0.0, most);
            let to = if e.clicked() { s.section_start(s.locate(t).0) } else { s.bar_near(t, None) };
            (k.to, k.pushed, k.chosen) = (to.min(most), None, true);
            k.view = k.to;
            if !e.dragged() {
                self.warm_at(i, k.to);
            }
        }
        if e.is_pointer_button_down_on() || e.dragged() {
            k.looked = Some(time);
        }
        // the keys for the sections have moved it
        k.view = k.to;
        self.peek = Some(k);

        let p = ui.painter().with_clip_rect(body.expand(1.0));
        let here = s.locate(k.to + 1e-6).0;
        let x = place(k.to);
        if lights {
            for (n, sec) in s.sections.iter().enumerate() {
                let q = block(n);
                let lamp = q.with_min_y(q.bottom() - 6.0).with_max_x((q.right() - 3.0).max(q.left() + 1.0));
                p.rect_filled(lamp, 0.0, lights::lamp(sec.kind, 0.2));
                // what lies before the place won't be heard
                if lamp.right() > x {
                    p.rect_filled(lamp.with_min_x(lamp.left().max(x)), 0.0, lights::lamp(sec.kind, if n == here { 0.95 } else { 0.5 }));
                }
            }
        } else {
            let wave = body.with_min_y(body.top() + NAMES);
            p.rect_filled(wave, 0.0, c(0x12));
            let (tape, slopes) = (self.tape_of(i), self.slopes(&s));
            let mut m = Mesh::default();
            for (n, sec) in s.sections.iter().enumerate() {
                let q = block(n);
                if n > 0 {
                    p.rect_filled(Rect::from_min_max(pos2(q.left().round(), q.top() + 5.0), pos2(q.left().round() + 1.0, q.bottom())), 0.0, c(0x2c));
                }
                tape.draw(&mut m, wave.shrink2(vec2(0.0, 2.0)), (q.left(), sec.start), (q.left(), q.right()), per, [c(0x6f), c(0xb2)], |t| slopes.iter().filter(|f| f.i == n).map(|f| f.at(t)).product());
            }
            p.add(m);
            p.rect_filled(wave.with_max_x(x), 0.0, c(0x12).gamma_multiply(0.7));
        }
        let mouse = e.hover_pos().filter(|_| !e.dragged());
        for (n, sec) in s.sections.iter().enumerate() {
            let q = block(n);
            let on = n == here;
            if !on && mouse.is_some_and(|m| q.contains(m)) {
                p.rect_filled(q, 0.0, veil(9));
            }
            part_label(&p, q, body.top() + names / 2.0, self.part_name(&s, n), sec, on, c(if on { 0xe6 } else if q.right() <= x { 0x5c } else { 0x94 }));
        }
        let x = x.clamp(body.left() + 1.0, body.right() - 1.0);
        p.rect_filled(Rect::from_min_max(pos2(x - 1.0, body.top() + if lights { names } else { 0.0 }), pos2(x + 1.0, body.bottom())), 0.0, say());

        // its name, and the two ways on
        let p = ui.painter().clone();
        let mut right = r.right();
        let mut key = |ui: &mut Ui, id: &str, l: &str, ink: Color32, lit: Lit| {
            let q = Rect::from_min_max(pos2(right - wide(&p, l, plain(13.0)) - 26.0, r.top()), pos2(right, r.top() + LINE - 2.0));
            right = q.left() - 5.0;
            cap(ui, q, Id::new(id), l, On::Say(l, 13.0), ink, lit, true).clicked()
        };
        let go = key(ui, "start here", self.t("เริ่มจากตรงนี้", "Start here"), say(), Some(picked()));
        let back = key(ui, "back to playing", self.t("กลับเพลงที่เล่นอยู่", "Back to playing song"), less(), None);
        let y = r.top() + LINE / 2.0 - 1.0;
        let q = line(&p, pos2(r.left(), y), Align2::LEFT_CENTER, &s.title, bold(15.0), c(0xe6), (right - r.left()) * 0.55);
        let at = clock(k.to * s.ratio());
        let l = if s.unnamed() { at } else { format!("{}  {at}", self.part_name(&s, here)) };
        let l = self.tell(msg!("เริ่มที่ {place}", "from {place}", place = l));
        line(&p, pos2(q.right() + 12.0, y), Align2::LEFT_CENTER, &l, plain(13.0), less(), right - q.right() - 20.0);
        if go {
            self.act(Action::Select);
        } else if back {
            self.pick_song(self.cur);
        }
        ui.ctx().request_repaint();
        true
    }
}
