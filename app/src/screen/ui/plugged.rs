//! The card about a device that was just plugged in. It lies beside what is needed during a song and goes away by itself.
use super::*;
use crate::app::check::Mend;
use crate::app::plugged::{New, Stand};

const WIDE: f32 = 392.0;
const HEAD: f32 = 36.0;
const ROW: f32 = 96.0;
/// On stage it is a line for each, and never lower than the lowest waveform: the faders stay free.
const LOW: f32 = 45.0;
const LOW_MOST: usize = 2;
/// In the newer skins it lies in the bar on top, the only place there that says nothing about the song: one device at a time.
const IN_BAR: f32 = 33.0;

/// What a device looks like, as far as its name and its outputs tell.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Box,
    Phones,
    Speaker,
    Screen,
    Midi,
}
fn look(n: &New) -> Look {
    let s = n.name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| s.contains(w));
    if n.outs == 0 {
        Look::Midi
    } else if has(&["headphone", "headset", "earphone", "airpods", "buds", "หูฟัง"]) {
        Look::Phones
    } else if has(&["hdmi", "displayport", "display", " tv", "tv "]) {
        Look::Screen
    } else if has(&["speaker", "soundbar", "homepod", "ลำโพง"]) {
        Look::Speaker
    } else {
        Look::Box
    }
}
/// Its picture, newly drawn: a box has as many sockets as the device has outputs, up to 16.
fn picture(p: &Painter, r: Rect, n: &New, on: bool) {
    let edge = grey(0x5a);
    let dark = tone(Color32::from_rgb(0x0d, 0x0e, 0x0f));
    let body = tone(Color32::from_rgb(0x2c, 0x2f, 0x32));
    let c = r.center();
    let ring = |at: Pos2, rad: f32| {
        p.circle(at, rad, dark, stroke(1.2, edge));
    };
    match look(n) {
        Look::Box => {
            let b = Rect::from_center_size(c, vec2(r.width(), 46.0));
            plate(p, b, body, edge, 6.0);
            for k in 0..2 {
                let at = b.left_top() + vec2(14.0 + 18.0 * k as f32, 15.0);
                ring(at, 7.0);
                p.circle_filled(at, 2.2, edge);
            }
            for k in 0..2 {
                let at = b.right_top() + vec2(-14.0 - 15.0 * k as f32, 15.0);
                p.circle(at, 5.5, grey(0x44), stroke(1.0, edge));
                p.line_segment([at, at + vec2(2.0, -4.5)], stroke(1.4, ink()));
            }
            p.circle_filled(b.center_top() + vec2(2.0, 15.0), 2.4, if on { GREEN } else { ORANGE });
            let l = n.outs.clamp(1, 16) as usize;
            let step = ((b.width() - 14.0) / l as f32).min(9.0);
            for k in 0..l {
                let at = pos2(b.center().x + (k as f32 - (l - 1) as f32 / 2.0) * step, b.bottom() - 10.0);
                p.circle(at, (step * 0.36).min(3.0), dark, stroke(1.0, if on { mix(edge, GREEN, 0.7) } else { edge }));
            }
        }
        Look::Phones => {
            let arc: Vec<Pos2> = (0..=24).map(|k| c + vec2(0.0, 2.0) + Vec2::angled(std::f32::consts::PI * (1.0 + k as f32 / 24.0)) * 23.0).collect();
            p.add(Shape::line(arc, stroke(4.0, edge)));
            for x in [-23.0, 23.0] {
                plate(p, Rect::from_center_size(c + vec2(x, 11.0), vec2(13.0, 24.0)), body, edge, 5.0);
            }
        }
        Look::Speaker => {
            plate(p, Rect::from_center_size(c, vec2(38.0, 56.0)), body, edge, 5.0);
            ring(c - vec2(0.0, 15.0), 6.0);
            ring(c + vec2(0.0, 9.0), 13.0);
            p.circle_filled(c + vec2(0.0, 9.0), 4.0, edge);
        }
        Look::Screen => {
            plate(p, Rect::from_center_size(c - vec2(0.0, 5.0), vec2(70.0, 42.0)), body, edge, 4.0);
            p.rect_filled(Rect::from_center_size(c - vec2(0.0, 5.0), vec2(62.0, 34.0)), 2.0, dark);
            p.line_segment([c + vec2(0.0, 16.0), c + vec2(0.0, 23.0)], stroke(4.0, edge));
            p.line_segment([c + vec2(-13.0, 24.0), c + vec2(13.0, 24.0)], stroke(2.5, edge));
        }
        Look::Midi => {
            p.circle(c, 25.0, body, stroke(1.2, edge));
            ring(c, 19.0);
            for k in 0..5 {
                p.circle_filled(c + Vec2::angled(std::f32::consts::PI * (0.02 + k as f32 * 0.24)) * 12.0, 2.3, VIOLET);
            }
            p.rect_filled(Rect::from_center_size(c - vec2(0.0, 17.0), vec2(8.0, 5.0)), 1.0, body);
        }
    }
}

impl App {
    pub(super) fn plugged_card(&mut self, ctx: &Context, top: f32) {
        let Some(mut l) = self.plugged_now() else { return };
        // a question comes first
        if self.confirm.is_some() {
            return;
        }
        let low = self.stage;
        let bar = low && self.st.skin > 0;
        if low {
            l.truncate(if bar { 1 } else { LOW_MOST });
        }
        let (head, row) = if bar { (0.0, IN_BAR) } else if low { (0.0, LOW) } else { (HEAD, ROW) };
        let size = vec2(WIDE, head + row * l.len() as f32);
        let all = ctx.content_rect();
        let at = if bar {
            let (a, b) = ctx.data(|d| d.get_temp::<(f32, f32)>(Id::new("bar room"))).unwrap_or((all.left(), all.right()));
            pos2(((a + b - WIDE) / 2.0).min(b - WIDE).max(all.left()), all.top() + 1.0)
        } else {
            pos2(all.right() - WIDE - 14.0, top)
        };
        Area::new(Id::new("plugged")).order(Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            // a press beside its keys goes no further
            let (r, _) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter().clone();
            p.add(ctx.style().visuals.window_shadow.as_shape(r, 12.0));
            p.rect(r, 12.0, tone(Color32::from_rgb(0x24, 0x26, 0x28)), stroke(1.0, grey(0x50)), StrokeKind::Inside);
            if !low {
                line(&p, pos2(r.left() + 16.0, r.top() + 21.0), Align2::LEFT_CENTER, self.t("พบอุปกรณ์ใหม่", "New device"), bold(13.0), dim(), 250.0);
            }
            if cross(ui, pos2(r.right() - 20.0, r.top() + if low { row / 2.0 } else { 20.0 }), Id::new("plugged close"), self.t("ปิด", "Close")) {
                // in the bar the next one takes its place
                let next = bar && self.plugged.as_mut().is_some_and(|p| {
                    p.list.retain(|n| n.name != l[0].name);
                    !p.list.is_empty()
                });
                if !next {
                    self.plugged = None;
                }
            }
            for (i, n) in l.iter().enumerate() {
                let q = Rect::from_min_size(r.min + vec2(0.0, head + row * i as f32), vec2(WIDE, row));
                if i > 0 {
                    p.line_segment([q.left_top() + vec2(16.0, 0.0), q.right_top() - vec2(16.0, 0.0)], stroke(1.0, hair()));
                }
                if low {
                    self.plugged_line(ui, q, n);
                } else {
                    self.plugged_row(ui, q, n);
                }
            }
            // a hand on its way to it has time; one that only rests there doesn't keep it
            if ui.rect_contains_pointer(r) && ui.input(|i| i.pointer.is_moving()) {
                self.plugged.iter_mut().for_each(|p| p.at = Instant::now());
            }
        });
    }
    fn plugged_row(&mut self, ui: &mut Ui, r: Rect, n: &New) {
        let p = ui.painter().clone();
        let how = self.stand(n);
        picture(&p, Rect::from_center_size(pos2(r.left() + 62.0, r.center().y - 3.0), vec2(92.0, 60.0)), n, matches!(how, Stand::Here | Stand::Midi));
        let (x, wide) = (r.left() + 124.0, r.width() - 124.0 - 16.0);
        line(&p, pos2(x, r.top() + 15.0), Align2::LEFT_CENTER, &n.name, bold(16.0), strong(), wide);
        let outs = if n.outs == 0 { "MIDI".to_string() } else { self.tell(msg!("ออกได้ {n} ช่อง", "{n} output" | "{n} outputs"; n = n.outs as usize)) };
        line(&p, pos2(x, r.top() + 36.0), Align2::LEFT_CENTER, &outs, plain(12.5), dim(), wide);
        let y = r.top() + 66.0;
        let Some((text, col)) = self.stand_text(how) else {
            self.use_key(ui, Rect::from_min_size(pos2(x, y - 15.0), vec2(120.0, 30.0)), n);
            return;
        };
        let text = match how {
            Stand::Playing => self.t("เล่นอยู่ เสียงยังออกที่เดิม", "Playing: the sound stays where it is"),
            _ => text,
        };
        // with more than two outputs there is something to set
        let set = how == Stand::Here && n.outs > 2 && !self.stage;
        line(&p, pos2(x, y), Align2::LEFT_CENTER, text, plain(13.0), col, if set { wide - 118.0 } else { wide });
        if set && key(ui, Rect::from_min_size(pos2(r.right() - 16.0 - 110.0, y - 15.0), vec2(110.0, 30.0)), Icon::None, self.t("ตั้งช่องเสียง…", "Outputs…"), ink(), None, true).clicked() {
            self.mend(Mend::Outputs);
            self.plugged = None;
        }
    }
    /// The same in one line, for the stage.
    fn plugged_line(&mut self, ui: &mut Ui, r: Rect, n: &New) {
        let p = ui.painter().clone();
        let (y, x) = (r.center().y, r.left() + 16.0);
        let outs = if n.outs == 0 { "MIDI".to_string() } else { self.tell(msg!("{n} ช่อง", "{n} out", n = n.outs)) };
        if r.height() < LOW {
            let q = line(&p, pos2(x, y), Align2::LEFT_CENTER, &n.name, bold(13.0), strong(), 160.0);
            line(&p, pos2(q.right() + 8.0, y), Align2::LEFT_CENTER, &outs, plain(11.5), dim(), 60.0);
        } else {
            line(&p, pos2(x, y - 9.0), Align2::LEFT_CENTER, &n.name, bold(14.0), strong(), 210.0);
            line(&p, pos2(x, y + 10.0), Align2::LEFT_CENTER, &format!("{} · {outs}", self.t("พบอุปกรณ์ใหม่", "New device")), plain(11.5), dim(), 210.0);
        }
        let end = r.right() - 42.0;
        match self.stand_text(self.stand(n)) {
            Some((text, col)) => drop(line(&p, pos2(end, y), Align2::RIGHT_CENTER, text, plain(12.5), col, 116.0)),
            None => self.use_key(ui, Rect::from_min_max(pos2(end - 100.0, y - 15.0), pos2(end, y + 15.0)), n),
        }
    }
    fn use_key(&mut self, ui: &mut Ui, r: Rect, n: &New) {
        if key(ui, r, Icon::None, self.t("ใช้ตัวนี้", "Use this"), ink(), Some(accent()), true).clicked() {
            self.use_new(n);
        }
    }
    /// What it says about a device; nothing when it can be used, which is a key.
    fn stand_text(&self, how: Stand) -> Option<(&'static str, Color32)> {
        Some(match how {
            Stand::Here => (self.t("เสียงออกที่นี่แล้ว", "The sound is here"), deep(GREEN)),
            Stand::Soon => (self.t("กำลังเปลี่ยนมาที่นี่…", "Moving here…"), dim()),
            Stand::Playing | Stand::Locked => (self.t("เสียงยังออกที่เดิม", "Sound not moved"), deep(ORANGE)),
            Stand::Midi => (self.t("พร้อมใช้", "Ready"), deep(GREEN)),
            Stand::Free => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn devices_are_known_by_their_names() {
        for (name, outs, l) in [
            ("Scarlett 18i8 USB", 8, Look::Box),
            ("USB Audio CODEC", 2, Look::Box),
            ("External Headphones", 2, Look::Phones),
            ("หูฟังภายนอก", 2, Look::Phones),
            ("LG HDR 4K DisplayPort", 2, Look::Screen),
            ("MacBook Pro Speakers", 2, Look::Speaker),
            ("ลำโพงของ MacBook Pro", 2, Look::Speaker),
            ("Foot Controller", 0, Look::Midi),
        ] {
            assert_eq!(look(&New { name: name.into(), outs }), l, "{name}");
        }
    }
}
