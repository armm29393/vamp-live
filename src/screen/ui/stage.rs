//! What stage mode puts on top: this section, how long it still goes on, and what comes after it.
use super::*;
use crate::app::stage::HOLD;

/// Room for the big line, by the height of the window.
pub(super) fn height(all: f32) -> f32 {
    if all < 760.0 { 128.0 } else { 150.0 }
}
impl App {
    pub(super) fn big_line(&mut self, ui: &mut Ui, r: Rect) {
        let r = Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 4.0), pos2(r.right() - 14.0, r.bottom() - 8.0));
        let p = ui.painter().clone();
        let h = self.ahead();
        let on = self.playing();
        let count = self.audio.sh.counting_in.load(Relaxed);
        let c = h.kind.map_or(ink(), kind_color);
        plate(&p, r, mix(face(), c, 0.12), mix(hair(), c, 0.5), 8.0);
        // the last bar is the moment to look up
        let last = on && !count && h.bars == Some(1);
        let num = Rect::from_min_max(pos2(r.right() - 190.0, r.top()), r.max);
        let left = Rect::from_min_max(r.min + vec2(22.0, 0.0), pos2(r.left() + (num.left() - r.left()) * 0.56, r.bottom()));
        let next = Rect::from_min_max(pos2(left.right() + 24.0, r.top()), pos2(num.left() - 16.0, r.bottom()));
        for x in [left.right() + 8.0, num.left()] {
            p.line_segment([pos2(x, r.top() + 16.0), pos2(x, r.bottom() - 20.0)], stroke(1.0, veil(26)));
        }
        let (top, mid, low) = (r.top() + 20.0, r.center().y - 2.0, r.bottom() - 25.0);
        let big = r.height() * 0.4;

        let wait = !on && self.due().is_some();
        let l = if count { self.t("กำลังนับเข้า", "Counting in") } else if on { self.t("ตอนนี้", "Now") } else if wait { self.t("กำลังเตรียมเสียง ยังเล่นไม่ได้", "Getting ready, can't play yet") } else { self.t("พร้อมเล่นจาก", "Ready to play from") };
        line(&p, pos2(left.left(), top), Align2::LEFT_CENTER, l, plain(14.0), if count || wait { deep(ORANGE) } else { dim() }, left.width());
        fit(&p, pos2(left.left(), mid), Align2::LEFT_CENTER, &h.now, bold(big), mix(c, strong(), 0.45), left.width());
        if let Some(s) = self.song().filter(|_| h.kind.is_some()) {
            line(&p, pos2(left.left(), low), Align2::LEFT_CENTER, &s.title, plain(14.0), ink(), left.width());
        }

        let l = if h.again { self.t("วนท่อนนี้อีก", "Again||the same section once more") } else { self.t("ต่อไป", "Next") };
        line(&p, pos2(next.left(), top), Align2::LEFT_CENTER, l, plain(14.0), if h.again { deep(ORANGE) } else { dim() }, next.width());
        let to = self.next_song().map(|i| self.set.songs[i].title.clone());
        let nc = h.next_kind.map_or(ink(), kind_color);
        let end = self.t("จบเพลง", "End of song").to_string();
        fit(&p, pos2(next.left(), mid), Align2::LEFT_CENTER, if h.next.is_empty() { &end } else { &h.next }, bold(big * 0.66), mix(nc, strong(), 0.45), next.width());
        let (l, c2) = match (&to, self.pending) {
            (Some(_), Some(_)) if self.go_stage() > 0 => (if self.go_stage() == 1 { self.t("กด ✓ อีกครั้งเพื่อไปเมื่อจบห้องนี้", "Press ✓ again to go after this bar") } else { self.going_text().unwrap_or_default() }.to_string(), mix(accent(), strong(), 0.35)),
            (Some(t), Some(_)) => (self.tell(msg!("กด ✓ เพื่อไปเพลง {song}", "Press ✓ for {song}", song = t)), mix(accent(), strong(), 0.35)),
            (Some(t), None) => (self.tell(msg!("เพลงถัดไป: {song}", "Next song: {song}", song = t)), ink()),
            _ => (self.t("เพลงสุดท้าย", "Last song").to_string(), dim()),
        };
        line(&p, pos2(next.left(), low), Align2::LEFT_CENTER, &l, plain(14.0), c2, next.width());

        let x = num.center().x;
        match h.bars {
            Some(n) => {
                let c = if last { deep(ORANGE) } else { strong() };
                p.text(pos2(x, mid - 6.0), Align2::CENTER_CENTER, n.to_string(), bold(r.height() * 0.52), c);
                let l = self.tell(msg!("ห้องที่เหลือ", "bar left" | "bars left"; n = n as usize));
                line(&p, pos2(x, low), Align2::CENTER_CENTER, &l, plain(14.0), if last { deep(ORANGE) } else { dim() }, num.width());
            }
            None => {
                icon(&p, Icon::Infinite, pos2(x, mid - 6.0), r.height() * 0.28, deep(ORANGE));
                line(&p, pos2(x, low), Align2::CENTER_CENTER, if self.song().is_some_and(|s| s.endless()) { self.t("วนไม่จบ", "Until stopped") } else { self.t("วนไม่จบ", "Until released") }, plain(14.0), dim(), num.width());
            }
        }
        // how far the section has come
        let bar = Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - 9.0), pos2(r.right() - 10.0, r.bottom() - 5.0));
        p.rect_filled(bar, 2.0, shade(120));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * h.part.clamp(0.0, 1.0), bar.height())), 2.0, c);
    }
    /// The way out of stage mode: held down, so that a stray press doesn't do it.
    pub(super) fn unlock(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.t("ค้างไว้เพื่อปลดล็อก", "Hold to unlock");
        let (b, k) = self.held_down(ui, r, l);
        let p = ui.painter();
        plate(p, r, if b.hovered() { mix(face(), strong(), 0.07) } else { face() }, hair(), 5.0);
        if k > 0.0 {
            p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k, r.height())).shrink(1.0), 5.0, mix(face(), ORANGE, 0.5));
        }
        icon(p, Icon::Lock, pos2(r.center().x, r.top() + r.height() * 0.36), 10.0, deep(ORANGE));
        fit(p, pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, l, plain(12.5), ink(), r.width() - 10.0);
    }
    /// The key itself, and how much of the time it has been held. Held long enough, it unlocks.
    pub(super) fn held_down(&mut self, ui: &mut Ui, r: Rect, l: &'static str) -> (Response, f32) {
        // felt as a drag as well: a press alone stops counting as one after 0.8 s, just when this is done
        let b = ui.interact(r, Id::new("unlock"), Sense::click_and_drag());
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, l));
        let time = ui.input(|i| i.time);
        let from = if b.is_pointer_button_down_on() { Some(self.held.unwrap_or(time)) } else { None };
        let k = from.map_or(0.0, |t| ((time - t) / HOLD).clamp(0.0, 1.0));
        if k > 0.0 {
            ui.ctx().request_repaint();
        }
        self.held = from;
        if k >= 1.0 {
            self.leave_stage();
        } else if b.clicked() {
            self.say(l);
        }
        (b, k as f32)
    }
}
