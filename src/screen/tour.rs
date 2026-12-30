//! A short tour of the main screen, on the screen itself: one part after the other is lit, with a card beside it that says what it is
//! for. What is lit can be pressed, and the rest waits behind a veil. It can be left at every step.
use crate::app::*;
use crate::model::*;
use crate::screen::ui::*;
use eframe::egui::*;
use std::sync::atomic::Ordering::Relaxed;

/// Parts of the main screen, wherever a skin has them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spot {
    Play,
    /// the section that plays, and how long it still goes on
    Now,
    Sections,
    /// what comes after this section
    Next,
    Loop,
    Songs,
    /// takes the picked song in
    Go,
    Mixer,
    Check,
    Stage,
    Add,
    Edit,
}
/// Said by whoever draws one of them, for each picture anew.
pub fn spot(ui: &Ui, s: Spot, r: Rect) {
    let r = r.intersect(ui.clip_rect());
    if r.is_positive() {
        let now = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| d.insert_temp(Id::new(("spot", s)), (now, r)));
    }
}
/// Where these are in the picture that is being drawn, or was just drawn, with some air around them. Not every skin has all of them.
pub fn lit(ctx: &Context, l: &[Spot]) -> Vec<Rect> {
    let now = ctx.cumulative_pass_nr();
    // the ring around them stays on the screen
    let inside = ctx.content_rect().shrink(3.0);
    let find = |s: &Spot| ctx.data(|d| d.get_temp::<(u64, Rect)>(Id::new(("spot", *s)))).filter(|x| now <= x.0 + 1).map(|x| x.1.expand(AIR));
    l.iter().filter_map(find).map(|r| Rect::from_min_max(r.min.floor(), r.max.ceil()).intersect(inside)).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Play,
    Section,
    Loop,
    Song,
    Mix,
    Show,
    Own,
}
const STEPS: [Step; 7] = [Step::Play, Step::Section, Step::Loop, Step::Song, Step::Mix, Step::Show, Step::Own];
impl Step {
    /// What is lit, and what else once the person has done what the card says.
    fn spots(self) -> (&'static [Spot], &'static [Spot]) {
        match self {
            Step::Play => (&[Spot::Play], &[Spot::Now]),
            Step::Section => (&[Spot::Sections], &[Spot::Next]),
            Step::Loop => (&[Spot::Loop], &[]),
            Step::Song => (&[Spot::Songs, Spot::Go], &[]),
            Step::Mix => (&[Spot::Mixer], &[]),
            Step::Show => (&[Spot::Check, Spot::Stage], &[]),
            Step::Own => (&[Spot::Add, Spot::Edit], &[]),
        }
    }
    /// The keys on the keyboard for the same.
    fn keys(self) -> &'static [Action] {
        match self {
            Step::Play => &[Action::PlayPause],
            Step::Section => &[Action::PrevSection, Action::NextSection],
            Step::Loop => &[Action::Infinite],
            Step::Song => &[Action::PrevSong, Action::NextSong, Action::Select],
            _ => &[],
        }
    }
    /// Is there something to do, or only to read?
    fn asks(self) -> bool {
        matches!(self, Step::Play | Step::Section | Step::Loop | Step::Song)
    }
}

/// Kept while the tour goes on.
pub struct Tour {
    at: usize,
    /// what the card asked for was done
    did: bool,
    /// the song and the section that were up when this step began
    was: (usize, usize),
    /// when that was, on the picture's clock
    since: Option<f64>,
    /// when the stage was entered from here
    away: Option<f64>,
}

/// From what is lit to the veil, and from there to the card.
const AIR: f32 = 4.0;
const GAP: f32 = 12.0;
/// The card is this wide and as high as its words need.
const WIDE: f32 = 372.0;
const PAD: f32 = 18.0;
const FOOT: f32 = 34.0;
/// Whoever was on stage for longer than this, in seconds, played a show and didn't just look at it.
const A_LOOK: f64 = 60.0;

/// The screen without what is lit, in rectangles beside and under each other.
fn around(all: Rect, lit: &[Rect]) -> Vec<Rect> {
    let mut ys: Vec<f32> = lit.iter().flat_map(|r| [r.top(), r.bottom()]).chain([all.top(), all.bottom()]).collect();
    ys.sort_by(f32::total_cmp);
    let mut l = vec![];
    for y in ys.windows(2).filter(|y| y[1] > y[0]) {
        let mut row: Vec<&Rect> = lit.iter().filter(|r| r.top() < y[1] && r.bottom() > y[0]).collect();
        row.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let mut x = all.left();
        for r in row {
            if r.left() > x {
                l.push(Rect::from_min_max(pos2(x, y[0]), pos2(r.left(), y[1])));
            }
            x = x.max(r.right());
        }
        if all.right() > x {
            l.push(Rect::from_min_max(pos2(x, y[0]), pos2(all.right(), y[1])));
        }
    }
    l
}
/// Where the card stands: next to what is lit, whole on the screen, and over none of it if there is a way.
fn beside(all: Rect, lit: &[Rect], size: Vec2) -> Rect {
    let corners = Rect::from_min_max(all.min + Vec2::splat(GAP), (all.max - size - Vec2::splat(GAP)).max(all.min + Vec2::splat(GAP)));
    let over = |r: &Rect| lit.iter().map(|l| l.intersect(*r)).filter(|x| x.is_positive()).map(|x| x.area()).sum::<f32>();
    let ways = lit.iter().flat_map(|l| {
        let c = l.center() - size / 2.0;
        [pos2(c.x, l.bottom() + GAP), pos2(c.x, l.top() - GAP - size.y), pos2(l.right() + GAP, c.y), pos2(l.left() - GAP - size.x, c.y)]
    });
    let at = |p: Pos2| Rect::from_min_size(corners.clamp(p).round(), size);
    ways.map(at).min_by(|a, b| over(a).total_cmp(&over(b))).unwrap_or_else(|| at(all.center() - size / 2.0))
}

impl App {
    /// Shows a person around who is new here, or asks for it in the settings.
    pub fn start_tour(&mut self) {
        // what is open would lie over what is shown, and a row that was put away has to be there
        self.keep_locked();
        self.show = [true; 3];
        if self.set.songs.is_empty() && !self.busy.contains(&"demo") {
            // an empty setlist that has a name is meant for something else, and stays on the disk as it is
            if !self.is_blank() {
                self.open_list(self.blank_list());
            }
            self.make_demo();
        }
        self.tour_to(0);
    }
    pub fn tour_to(&mut self, at: usize) {
        self.tour = (at < STEPS.len()).then(|| Tour { at, did: false, was: (self.cur, self.elem()), since: None, away: None });
    }
    /// Is something open that lies over the main screen, or changes it?
    fn anything_open(&self) -> bool {
        self.hello || self.edit != Edit::Off || self.confirm.is_some() || self.song_win.is_some() || self.bare.is_some() || self.form.is_some() || self.about.is_some() || self.theirs.is_some()
            || self.new_list.is_some() || self.set_win || self.settings_win || self.lib_win || self.check_win || self.tempo_open || self.bench.win || self.intake.is_some() || self.reading.is_some() || self.saving.is_some()
    }
    /// Has the person done what the card says?
    fn tour_done(&self, s: Step, was: (usize, usize)) -> bool {
        let sh = &self.audio.sh;
        match s {
            Step::Play => self.playing(),
            // standing still the song goes there at once
            Step::Section => sh.enq.load(Relaxed) >= 0 || (!self.playing() && self.elem() != was.1),
            Step::Loop => sh.looping.load(Relaxed) > 0,
            Step::Song => self.going_to().is_some() || self.cur != was.0,
            _ => false,
        }
    }
    /// What the card says, before that and after it.
    fn tour_words(&self, s: Step, did: bool) -> (&'static str, &'static str) {
        let (skin, on) = (self.st.skin, self.playing());
        let title = match s {
            Step::Play => self.t("เล่นเพลง", "Play a song"),
            Step::Section => self.t("ไปท่อนอื่น", "Jump to a section"),
            Step::Loop => self.t("วนท่อนเดิม", "Loop a section"),
            Step::Song => self.t("ไปเพลงถัดไป", "Go to the next song"),
            Step::Mix => self.t("มิกซ์เสียง", "Set the mix"),
            Step::Show => self.t("เช็กก่อนขึ้นเวที", "Check before the show"),
            Step::Own => self.t("ใส่เพลงของคุณเอง", "Add your own songs"),
        };
        let say = match (s, did) {
            (Step::Play, false) if self.due().is_some() || self.busy.contains(&"demo") => self.t("กำลังเตรียมเพลงฝึกเล่น พอปุ่มเป็นสีเขียวแล้วกดได้เลย", "The practice songs are still getting ready. Press play once it turns green"),
            (Step::Play, false) => self.t("กดเล่นได้เลย คลิกจะนับเข้าให้ก่อน แล้วเพลงค่อยเริ่ม", "Press play. The click counts the band in first"),
            (Step::Play, true) => match skin {
                0 => self.t("เส้นตั้งในเวฟฟอร์มคือจุดที่เล่นอยู่ กดเล่นอีกทีเพื่อหยุด", "The upright line in the waveform is where the song is. Press play again to stop"),
                1 => self.t("ข้างบนคือท่อนที่กำลังเล่นกับจำนวนห้องที่เหลือ แถบข้างล่างคือทั้งเพลง กดเล่นอีกทีเพื่อหยุด", "On top is the section that plays, with how many bars are left of it. Under it lies the whole song. Press play again to stop"),
                _ => self.t("ตัวใหญ่คือท่อนที่กำลังเล่น ตัวเลขคือจำนวนห้องที่เหลือ กดเล่นอีกทีเพื่อหยุด", "The big name is the section that plays, and the number is how many bars are left of it. Press play again to stop"),
            },
            (Step::Section, false) if skin == 0 => self.t("ดับเบิลคลิกท่อนในเวฟฟอร์ม พอจบท่อนที่เล่นอยู่ เพลงก็ไปท่อนนั้น", "Double-click a section in the waveform. The song goes there when the current section ends"),
            (Step::Section, false) => self.t("กดชื่อท่อนในแถวนี้ พอจบท่อนที่เล่นอยู่ เพลงก็ไปท่อนนั้น", "Press a name in this row. The song goes there when the current section ends"),
            (Step::Section, true) if on => self.t("ท่อนนี้เป็นคิวถัดไปแล้ว ถ้าเปลี่ยนใจ เลือกท่อนเดิมอีกทีเพื่อยกเลิก", "That section comes next. Changed your mind? Pick it again to take it back"),
            (Step::Section, true) => self.t("ตอนไม่มีเพลงเล่นอยู่ เลือกแล้วไปทันที", "While nothing plays, it goes there at once"),
            (Step::Loop, false) => self.t("ท่อนที่เล่นอยู่จะวนไปจนกว่าจะกดอีกที ใช้ตอนโซโล่ยาวกว่าที่ซ้อม หรืออยากร้องท่อนฮุกอีกรอบ", "The current section repeats until you press this again, for a solo that runs long or one more chorus"),
            (Step::Loop, true) => self.t("กำลังวนอยู่ กดอีกทีแล้วเพลงจะเดินต่อเมื่อจบท่อน", "It repeats now. Press again, and the song moves on when the section ends"),
            (Step::Song, false) if skin == 0 => self.t("กดเพลงเพื่อเลือก แล้วกดเครื่องหมายถูกข้างบน พอจบท่อนที่เล่นอยู่ เพลงใหม่ก็เริ่ม", "Press a song to pick it, then the tick above. It starts when the current section ends"),
            (Step::Song, false) => self.t("กดเพลงเพื่อเลือก แล้วกด “ไปเลย” พอจบท่อนที่เล่นอยู่ เพลงใหม่ก็เริ่ม", "Press a song to pick it, then “Go”. It starts when the current section ends"),
            (Step::Song, true) if self.going_to().is_some() => self.t("เพลงใหม่จะเริ่มเมื่อจบท่อนนี้ ถ้าอยากให้เริ่มเมื่อจบห้อง กดอีกที", "It starts when this section ends. Press once more to start it after this bar"),
            (Step::Song, true) if on => self.t("เปลี่ยนเพลงแล้ว วงได้ยินคลิกนับเข้าให้ก่อนเหมือนเดิม", "There it is, and the band was counted in"),
            (Step::Song, true) => self.t("ตอนไม่มีเพลงเล่นอยู่ กดเพลงไหนก็เปิดขึ้นมาทันที", "While nothing plays, a song opens at once"),
            (Step::Mix, _) if self.st.swipe => self.t("ลากเฟดเดอร์ด้วยเมาส์หรือ 2 นิ้วเพื่อปรับความดัง M ปิดเสียง S ฟังเดี่ยว ส่วน Click กับ Guide มีไว้ให้วงฟัง แยกช่องเสียงออกได้ใน ตั้งค่า > ช่องเสียงออก", "Drag a fader with the mouse or two fingers to set how loud it is. M mutes, S solos. Click and Guide are for the band's ears, so give them outputs of their own in Settings > Outputs"),
            (Step::Mix, _) => self.t("ลากเฟดเดอร์เพื่อปรับความดัง M ปิดเสียง S ฟังเดี่ยว ส่วน Click กับ Guide มีไว้ให้วงฟัง แยกช่องเสียงออกได้ใน ตั้งค่า > ช่องเสียงออก", "Drag a fader to set how loud it is. M mutes, S solos. Click and Guide are for the band's ears, so give them outputs of their own in Settings > Outputs"),
            (Step::Show, _) if skin == 0 => self.t("ปุ่มนี้ไล่ดูไฟล์ ช่องเสียง และระดับเสียงทั้งเซ็ต แล้วบอกว่าต้องแก้อะไร จากตรงนั้นกดขึ้นเวทีได้ ซึ่งจะล็อกการแก้ไขไว้ทั้งหมด", "This looks through files, outputs and levels, and says what to fix. From there you go on stage, which locks all editing"),
            (Step::Show, _) => self.t("ปุ่มซ้ายไล่ดูไฟล์ ช่องเสียง และระดับเสียงทั้งเซ็ต แล้วบอกว่าต้องแก้อะไร ส่วนปุ่มขวาล็อกการแก้ไขไว้ทั้งหมดระหว่างโชว์", "The button on the left looks through files, outputs and levels, and says what to fix. The one on the right locks all editing during the show"),
            (Step::Own, _) => self.t("ลากโฟลเดอร์ stem หรือโปรเจกต์ Ableton มาวางในหน้าต่างนี้ได้เลย แอปหาเทมโปกับคีย์ให้ แล้วแบ่งท่อนได้ใน “แก้ไข” ถ้าอยากดูวิธีใช้อีกครั้ง เปิดได้ที่ ตั้งค่า > ทั่วไป", "Drop a folder of stems or an Ableton project on this window. The app finds tempo and key, and in “Edit” you cut the song into sections. This tour stays in Settings > General"),
        };
        (title, say)
    }
    /// Lights a part of the screen and puts the card beside it.
    pub fn tour_card(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let Some(t) = &mut self.tour else { return };
        let (at, step, was) = (t.at, STEPS[t.at], t.was);
        if self.stage {
            // somebody who only has a look comes back to the tour. After a show nothing may be in the way
            if now - *t.away.get_or_insert(now) > A_LOOK {
                self.tour = None;
            }
            return;
        }
        if t.away.is_some() {
            return self.tour_to(at + 1);
        }
        if self.anything_open() || Popup::is_any_open(ctx) {
            // that is in front until it is closed. Whoever brings songs in has seen enough
            if step == Step::Own && self.confirm.is_none() {
                self.tour = None;
            }
            return;
        }
        let did = self.tour_done(step, was);
        let Some(t) = &mut self.tour else { return };
        let did = did || t.did;
        if did != t.did {
            (t.did, t.since) = (did, None);
        }
        let age = (now - *t.since.get_or_insert(now)) as f32;
        let (title, say) = self.tour_words(step, did);

        let all = ctx.content_rect();
        let (first, more) = step.spots();
        let (mut shown, more) = (lit(ctx, first), lit(ctx, more));
        // the card doesn't move away under the hand when more is lit
        let both: Vec<Rect> = shown.iter().chain(&more).copied().collect();
        if did {
            shown.extend(more);
        }

        // the veil catches what isn't meant for the lit part; messages and menus lie above it. It is one mesh, as rectangles with
        // soft edges would show where they meet
        let p = ctx.layer_painter(LayerId::new(Order::Middle, Id::new(("veil", 0))));
        let mut m = Mesh::default();
        for (k, r) in around(all, &shown).into_iter().enumerate() {
            let a = Area::new(Id::new(("veil", k))).order(Order::Middle).fixed_pos(r.min).constrain(false).fade_in(false).sense(Sense::click_and_drag());
            a.show(ctx, |ui| ui.allocate_exact_size(r.size(), Sense::click_and_drag()));
            m.add_colored_rect(r, Color32::from_black_alpha(if light() { 96 } else { 150 }));
        }
        p.add(m);
        // the ring closes in on it
        let k = if self.st.power_saver || self.quiet { 1.0 } else { 1.0 - (1.0 - (age / 0.3).clamp(0.0, 1.0)).powi(3) };
        for r in &shown {
            p.rect_stroke(r.expand((1.0 - k) * 12.0), 3.0, stroke(2.0, accent().gamma_multiply(k)), StrokeKind::Outside);
        }

        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("tour")));
        let tick = if did { 24.0 } else { 0.0 };
        let text = p.layout(crate::screen::thai::shape(say), plain(15.0), ink(), WIDE - PAD * 2.0 - tick);
        let r = beside(all, &both, vec2(WIDE, PAD + 24.0 + 10.0 + text.size().y + 18.0 + FOOT + PAD));
        let (mut to, mut leave) = (None, self.confirm.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)));
        Area::new(Id::new("tour")).order(Order::Foreground).fixed_pos(r.min).constrain(false).fade_in(false).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(r.size(), Sense::click_and_drag());
            let v = ui.visuals();
            let (fill, edge, shadow) = (v.window_fill, v.window_stroke, v.window_shadow);
            ui.painter().add(shadow.as_shape(r, 12.0));
            ui.painter().rect(r, 12.0, fill, edge, StrokeKind::Inside);
            let inner = r.shrink(PAD);
            let p = ui.painter().clone();
            let y = inner.top() + 12.0;
            let n = self.tell(msg!("{n} จาก {all}", "{n} of {all}", n = at + 1, all = STEPS.len()));
            let n = line(&p, pos2(inner.right(), y), Align2::RIGHT_CENTER, &n, plain(13.0), dim(), 80.0);
            let room = n.left() - inner.left() - 12.0;
            let q = line(&p, pos2(inner.left(), y), Align2::LEFT_CENTER, title, bold(17.0), strong(), room);
            // a title that needs the room keeps it, whatever the language
            if q.width() + 10.0 + self.tour_caps(&p, step, None) <= room {
                self.tour_caps(&p, step, Some(pos2(q.right() + 10.0, y)));
            }
            let from = pos2(inner.left() + tick, inner.top() + 34.0);
            if did {
                icon(&p, Icon::Select, from + vec2(-tick + 7.0, 10.0), 8.0, deep(GREEN));
            }
            p.galley(from, text, ink());

            let foot = inner.with_min_y(inner.bottom() - FOOT);
            let last = at + 1 == STEPS.len();
            let mut x = foot.right();
            let mut place = |w: f32| {
                x -= w + 8.0;
                Rect::from_min_size(pos2(x + 8.0, foot.top()), vec2(w, FOOT))
            };
            let l = if last { self.t("จบแล้ว", "Done||with the tour") } else { self.t("ต่อไป", "Next||step of the tour") };
            // it stands out once there is nothing left to do here
            if key(ui, place(96.0), Icon::None, l, ink(), (did || !step.asks()).then_some(accent()), true).clicked() {
                to = Some(at + 1);
            }
            if at > 0 && key(ui, place(84.0), Icon::None, self.t("ย้อน", "Back||to the step before"), dim(), None, true).clicked() {
                to = Some(at - 1);
            }
            if !last {
                let q = Rect::from_min_size(foot.min, vec2(84.0, FOOT));
                leave |= key(ui, q, Icon::None, self.t("ข้าม", "Skip||the rest of the tour"), dim(), None, true).clicked();
            }
        });
        if leave {
            self.tour = None;
        } else if let Some(k) = to {
            self.tour_to(k);
        }
    }
    /// The keys on the keyboard for a step as they are set now, drawn as they look. The answer is how wide they are; without a place
    /// they are only measured.
    fn tour_caps(&self, p: &Painter, s: Step, at: Option<Pos2>) -> f32 {
        let mut x = 0.0;
        for a in s.keys() {
            let Some((k, _)) = self.st.key_map.iter().find(|m| m.1 == *a) else { continue };
            let k = match k.as_str() {
                "Left" => "←",
                "Right" => "→",
                "Up" => "↑",
                "Down" => "↓",
                k => k,
            };
            let g = p.layout_no_wrap(k.into(), plain(12.0), dim());
            let w = (g.size().x + 12.0).max(22.0);
            if let Some(at) = at {
                let r = Rect::from_min_size(at + vec2(x, -10.0), vec2(w, 20.0));
                p.rect(r, 5.0, face(), stroke(1.0, hair()), StrokeKind::Inside);
                p.galley(r.center() - g.size() / 2.0, g, dim());
            }
            x += w + 5.0;
        }
        x
    }
}

#[cfg(test)]
impl App {
    /// Which step it is at, whether that is done, and what is lit for it before and after.
    pub fn tour_at(&self) -> Option<(usize, bool, (&'static [Spot], &'static [Spot]))> {
        self.tour.as_ref().map(|t| (t.at, t.did, STEPS[t.at].spots()))
    }
    pub fn tour_says(&self) -> Option<(&'static str, &'static str)> {
        self.tour.as_ref().map(|t| self.tour_words(STEPS[t.at], t.did))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }
    #[test]
    fn the_veil_covers_everything_but_what_is_lit() {
        let all = rect(0.0, 0.0, 1000.0, 600.0);
        for lit in [vec![], vec![rect(100.0, 100.0, 50.0, 40.0)], vec![rect(0.0, 0.0, 200.0, 30.0), rect(700.0, 10.0, 300.0, 60.0)], vec![rect(300.0, 200.0, 100.0, 100.0), rect(350.0, 250.0, 300.0, 350.0)], vec![all]] {
            let l = around(all, &lit);
            for y in (5..600).step_by(10) {
                for x in (5..1000).step_by(10) {
                    let c = pos2(x as f32, y as f32);
                    let (veiled, open) = (l.iter().filter(|r| r.contains(c)).count(), lit.iter().any(|r| r.contains(c)));
                    assert_eq!(veiled, !open as usize, "{c} with {lit:?} lit");
                }
            }
        }
    }
    #[test]
    fn the_card_stands_beside_what_is_lit() {
        let all = rect(0.0, 0.0, 1060.0, 640.0);
        let size = vec2(372.0, 210.0);
        for lit in [vec![rect(14.0, 353.0, 196.0, 82.0)], vec![rect(0.0, 300.0, 1060.0, 340.0)], vec![rect(0.0, 0.0, 1060.0, 300.0)], vec![rect(0.0, 35.0, 200.0, 480.0)], vec![rect(860.0, 40.0, 200.0, 600.0)], vec![rect(400.0, 3.0, 120.0, 28.0), rect(960.0, 3.0, 90.0, 28.0)]] {
            let r = beside(all, &lit, size);
            assert!(all.contains_rect(r) && lit.iter().all(|l| !l.intersect(r).is_positive()), "{r} with {lit:?} lit");
        }
        // nothing to stand beside, or no room beside it
        assert_eq!(beside(all, &[], size).center().round(), all.center().round());
        assert!(all.contains_rect(beside(all, &[all], size)));
    }
}
