//! The metronome's window: how fast, which beats, and who hears it. It changes no song, so it is there in stage mode too.
use super::*;
use crate::app::check::Mend;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering::Relaxed;

const SIZE: Vec2 = vec2(352.0, 534.0);
/// Its window among those of the app.
pub fn metro_id() -> ViewportId {
    ViewportId::from_hash_of("metronome")
}
/// What it is lower by on stage, where there is nothing to choose about who hears it.
const LOW: f32 = 40.0;
const PAD: f32 = 18.0;
/// The list of presets.
const WIDE: f32 = 300.0;
/// The dial: its radius, where it begins and how far it goes round, and the tempos on it. Faster and slower ones are typed.
const DIAL: f32 = 86.0;
const FROM: f32 = 140.0 / 180.0 * PI;
const ROUND: f32 = 260.0 / 180.0 * PI;
const ON_DIAL: (f64, f64) = (40.0, 220.0);

fn on_dial(bpm: f64) -> f32 {
    ((bpm - ON_DIAL.0) / (ON_DIAL.1 - ON_DIAL.0)).clamp(0.0, 1.0) as f32
}
fn a_name(s: &str) -> String {
    s.trim().chars().take(60).collect::<String>().trim_end().to_string()
}
/// A small icon to press, like the cross beside it.
fn small(ui: &mut Ui, c: Pos2, id: Id, i: Icon, label: &str) -> bool {
    let e = ui.interact(Rect::from_center_size(c, vec2(26.0, 32.0)), id, Sense::click());
    e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let hot = e.hovered() || e.has_focus();
    if hot {
        ui.painter().circle_filled(c, 13.0, veil(18));
    }
    icon(ui.painter(), i, c, 6.0, if hot { strong() } else { dim() });
    e.on_hover_text(label).clicked()
}
fn short(m: &Metro) -> String {
    format!("{} · {}/{}", m.bpm, m.num, m.den)
}

impl App {
    /// The beat it is on while it runs, and how fresh that is, 1 to 0.
    pub fn metro_flash(&mut self) -> Option<(usize, f32)> {
        if !self.metro_on() {
            return None;
        }
        let (beat, tick) = (self.audio.sh.metro_beat.load(Relaxed), self.audio.sh.metro_tick.load(Relaxed));
        let new = self.levels.insert(9011, tick as f32).unwrap_or(-1.0) != tick as f32;
        Some((beat as usize, self.level(9010, new as u8 as f32)))
    }
    /// A window of the system's own beside the app's, so either can be in front and each has the keyboard to itself.
    pub(super) fn metro_window(&mut self, ctx: &Context) {
        // a song ends the metronome, so its window goes as well, with anything it was asking
        if self.playing() {
            self.metro_win = false;
            if matches!(self.confirm, Some((_, Confirm::MetroHere))) {
                self.confirm = None;
            }
        }
        if !self.metro_win {
            (self.metro_open, self.metro_spot) = (false, None);
            self.metro_named();
            return;
        }
        let size = if self.stage { SIZE - vec2(0.0, LOW) } else { SIZE };
        let new = !std::mem::replace(&mut self.metro_open, true);
        if new {
            // where it was last, or low in the middle of the app
            let app = ctx.input(|i| i.viewport().outer_rect);
            self.metro_spot = self.metro_seen.or(app.map(|r| pos2(r.center().x - size.x / 2.0, r.bottom() - size.y - 70.0)));
        }
        let title = self.t("เมโทรนอม", "Metronome");
        // it is shown from its second picture on: by then it is allowed beside an app that fills the screen
        let mut b = ViewportBuilder::default().with_title(title).with_visible(!new).with_app_id("vamplive").with_inner_size(size).with_resizable(false).with_maximize_button(false).with_icon(crate::system::icon::data(self.st.icon));
        b = b.with_window_level(if self.st.metro_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
        if let Some(p) = self.metro_spot {
            b = b.with_position(p);
        }
        if self.quiet {
            // the person keeps the keyboard while a picture is taken
            b = b.with_active(false);
        }
        let front = std::mem::replace(&mut self.metro_front, new) && !self.quiet;
        let mut fell = false;
        let mut face = |ctx: &Context, class: ViewportClass| {
            if class == ViewportClass::Embedded {
                // in tests and pictures it is drawn inside the app
                let all = ctx.content_rect();
                let frame = Frame::new().fill(ctx.style().visuals.window_fill).corner_radius(14.0).stroke(ctx.style().visuals.window_stroke).shadow(ctx.style().visuals.window_shadow);
                let w = egui::Window::new("metronome").id(Id::new("metronome")).title_bar(false).resizable(false).frame(frame).default_pos(pos2(all.center().x - size.x / 2.0, all.bottom() - size.y - 12.0));
                return w.show(ctx, |ui| self.metro_face(ui, size, false)).and_then(|w| w.inner).unwrap_or(false);
            }
            if front {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            crate::screen::theme::edge(ctx, self.is_dark(), new);
            let mut close = self.metro_keys(ctx);
            CentralPanel::default().frame(Frame::new().fill(ctx.style().visuals.window_fill)).show(ctx, |ui| self.metro_face(ui, size, true));
            if matches!(self.confirm, Some((_, Confirm::MetroHere))) {
                self.question(ctx);
            }
            self.toasts_beside(ctx);
            ctx.input(|i| {
                self.metro_seen = i.viewport().outer_rect.map(|r| r.min).or(self.metro_seen);
                close |= i.viewport().close_requested();
            });
            close
        };
        let close = ctx.show_viewport_immediate(metro_id(), b, |ctx, class| {
            let mut close = false;
            fell = !crate::screen::falls::whole(|| {
                #[cfg(test)]
                if crate::screen::falls::trip::METRO.take() {
                    crate::screen::falls::trip::after(3);
                }
                close = face(ctx, class);
            });
            close
        });
        if fell {
            crate::screen::falls::whole(|| self.fell());
        }
        if new && !ctx.embed_viewports() {
            crate::system::beside::full_screen(title);
            ctx.request_repaint();
        }
        if close {
            self.close_metro();
        }
    }
    /// The keyboard while the metronome's window has it: what plays the song elsewhere starts the metronome here, the key of a
    /// song calls up the preset with its number, and nothing reaches the setlist. True when the window is to be closed.
    fn metro_keys(&mut self, ctx: &Context) -> bool {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W)) {
            return true;
        }
        if ctx.wants_keyboard_input() || self.confirm.is_some() {
            return false;
        }
        let map = self.st.key_map.clone();
        let keys: Vec<(Key, Option<Action>, bool)> = ctx.input_mut(|i| {
            let mut l = vec![];
            i.events.retain(|e| {
                let egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } = e else { return true };
                if modifiers.command || modifiers.ctrl || modifiers.alt {
                    return true;
                }
                let k = crate::screen::ui::any_language(*key, *physical_key);
                let act = map.iter().find(|m| m.0 == k.name()).or_else(|| map.iter().find(|m| m.0 == key.name())).map(|m| m.1);
                let ours = matches!(k, Key::Space | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight) || matches!(act, Some(Action::PlayPause | Action::Metronome | Action::TapTempo | Action::Song(_)));
                if ours {
                    l.push((k, act, *repeat));
                }
                !ours
            });
            l
        });
        for (k, act, repeat) in keys {
            let bpm = self.st.metro.bpm;
            match (k, act) {
                (Key::Space, _) | (_, Some(Action::PlayPause | Action::Metronome)) if !repeat => self.act(Action::Metronome),
                (Key::Space, _) => {}
                (_, Some(Action::TapTempo)) if !repeat => self.metro_tap(),
                (_, Some(Action::Song(i))) if !repeat => self.metro_use(i as usize),
                (Key::ArrowUp | Key::ArrowRight, _) => self.st.metro.bpm = bpm.floor() + 1.0,
                (Key::ArrowDown | Key::ArrowLeft, _) => self.st.metro.bpm = bpm.ceil() - 1.0,
                _ => {}
            }
        }
        self.st.metro.tidy();
        false
    }
    /// What the window shows; `own` when it is a window of the system, with a title and a close button. True when it is closed.
    fn metro_face(&mut self, ui: &mut Ui, size: Vec2, own: bool) -> bool {
        let mut close = false;
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter().clone();
        let (left, wide) = (r.left() + PAD, size.x - PAD * 2.0);
        let flash = self.metro_flash();
        // `n` boxes side by side at a height
        let cell = |y: f32, h: f32, gap: f32, n: usize, i: usize| {
            let w = (wide - gap * (n - 1) as f32) / n as f32;
            Rect::from_min_size(pos2(left + (w + gap) * i as f32, r.top() + y), vec2(w, h))
        };
        let menu = if own {
            let on = self.st.metro_top;
            line(&p, pos2(left, r.top() + 24.0), Align2::LEFT_CENTER, self.t("Space เริ่ม/หยุด", "Space: start/stop"), plain(12.0), dim(), 110.0);
            let q = Rect::from_min_size(pos2(r.right() - PAD - 184.0, r.top() + 11.0), vec2(88.0, 26.0));
            if key(ui, q, Icon::None, self.t("อยู่บนสุด", "On top"), ink(), on.then_some(accent()), true).clicked() {
                self.st.metro_top = !on;
            }
            Rect::from_min_size(pos2(r.right() - PAD - 90.0, r.top() + 11.0), vec2(90.0, 26.0))
        } else {
            fit(&p, pos2(left, r.top() + 24.0), Align2::LEFT_CENTER, self.t("เมโทรนอม", "Metronome"), bold(16.0), strong(), 130.0);
            close = cross(ui, pos2(r.right() - 24.0, r.top() + 24.0), Id::new("metronome close"), self.t("ปิด", "Close"));
            Rect::from_min_size(pos2(r.right() - 142.0, r.top() + 11.0), vec2(96.0, 26.0))
        };
        let e = key(ui, menu, Icon::None, self.t("พรีเซ็ต", "Presets"), ink(), None, true);
        Popup::menu(&e).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.metro_presets(ui, own)).is_none().then(|| self.metro_named());

        self.metro_beats(ui, Rect::from_min_size(pos2(left, r.top() + 48.0), vec2(wide, 40.0)), flash);
        self.metro_dial(ui, pos2(r.center().x, r.top() + 194.0), flash.map(|f| f.1));
        let bpm = self.st.metro.bpm;
        for (right, y, by) in [(false, 148.0, -1.0), (false, 198.0, -5.0), (true, 148.0, 1.0), (true, 198.0, 5.0f64)] {
            let q = Rect::from_min_size(pos2(if right { r.right() - PAD - 46.0 } else { left }, r.top() + y), vec2(46.0, 44.0));
            if key(ui, q, Icon::None, &format!("{}{}", if by < 0.0 { "−" } else { "+" }, by.abs()), ink(), None, true).clicked() {
                self.st.metro.bpm = if by < 0.0 { bpm.ceil() } else { bpm.floor() } + by;
            }
        }
        if key(ui, cell(268.0, 38.0, 0.0, 1, 0), Icon::None, self.t("เคาะจังหวะ", "Tap tempo"), ink(), None, true).clicked() {
            self.metro_tap();
        }

        let m = self.st.metro;
        for (i, (num, den)) in METERS.into_iter().enumerate() {
            let here = (m.num, m.den) == (num, den);
            if key(ui, cell(316.0, 28.0, 5.0, METERS.len(), i), Icon::None, &format!("{num}/{den}"), ink(), here.then_some(accent()), true).clicked() && !here {
                self.st.metro.meter(num, den);
            }
        }
        let quarters = [(1, self.t("จังหวะหลัก", "Beats")), (2, self.t("เขบ็ต 1 ชั้น", "Eighths")), (3, self.t("สามพยางค์", "Triplets")), (4, self.t("เขบ็ต 2 ชั้น", "Sixteenths"))];
        let eighths = [(1, self.t("จังหวะหลัก", "Beats")), (2, self.t("เขบ็ต 2 ชั้น", "Sixteenths"))];
        let l = if m.den == 8 { &eighths[..] } else { &quarters[..] };
        for (i, (n, name)) in l.iter().enumerate() {
            if key(ui, cell(349.0, 28.0, 5.0, l.len(), i), Icon::None, name, ink(), (m.split == *n).then_some(accent()), true).clicked() {
                self.st.metro.split = *n;
            }
        }

        // who hears it. On stage there is nothing to choose: the band alone
        let y = 389.0;
        let all = self.metro_for_all();
        if !self.stage {
            for (i, (v, name, c)) in [(false, self.t("เฉพาะ in-ear", "In-ears only"), GREEN), (true, self.t("ทุกคนได้ยิน", "Everyone"), ORANGE)].into_iter().enumerate() {
                if key(ui, cell(y, 32.0, 5.0, 2, i), Icon::None, name, ink(), (all == v).then_some(c), true).clicked() {
                    self.metro_all = v;
                }
            }
        }
        let y = if self.stage { y - 2.0 } else { y + 38.0 };
        let (text, c, fix) = self.metro_note();
        let w = if fix.is_some() { wide - 112.0 } else { wide };
        // a long one gets smaller letters rather than run into the sound below
        let room = r.bottom() - 66.0 - (r.top() + y);
        let mut size = 12.0;
        let mut g = p.layout(crate::screen::thai::shape(&text), plain(size), c, w);
        while g.size().y > room && size > 9.0 {
            size -= 0.5;
            g = p.layout(crate::screen::thai::shape(&text), plain(size), c, w);
        }
        p.galley(pos2(left, r.top() + y), g, c);
        if let Some((m, name)) = fix {
            if key(ui, Rect::from_min_size(pos2(r.right() - PAD - 104.0, r.top() + y + 2.0), vec2(104.0, 30.0)), Icon::None, name, ink(), Some(ORANGE), true).clicked() {
                self.mend(m);
            }
        }

        self.metro_sounds(ui, Rect::from_min_size(pos2(left, r.bottom() - 70.0), vec2(wide, 30.0)));
        let y = r.bottom() - 18.0;
        fit(&p, pos2(left, y), Align2::LEFT_CENTER, self.t("ความดัง", "Volume"), plain(13.0), dim(), 70.0);
        ui.spacing_mut().slider_width = wide - 78.0;
        let mut v = self.st.metro.vol;
        if ui.put(Rect::from_min_max(pos2(left + 74.0, y - 12.0), pos2(r.right() - PAD, y + 12.0)), Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
            self.st.metro.vol = v;
        }
        self.st.metro.tidy();
        close
    }
    /// Its click sound, not that of the songs: one after the other to compare them while it runs, or picked by name.
    fn metro_sounds(&mut self, ui: &mut Ui, r: Rect) {
        let l = clicks_by_name();
        let now = self.metro_sound();
        let at = l.iter().position(|x| x.0 == now).unwrap_or(0);
        fit(ui.painter(), r.left_center(), Align2::LEFT_CENTER, self.t("เสียงคลิก", "Sound||of the click"), plain(13.0), dim(), 70.0);
        let q = Rect::from_min_max(r.min + vec2(74.0, 0.0), r.max);
        let mut to = None;
        for (x, i, name, by) in [(q.left(), Icon::Prev, self.t("เสียงก่อนหน้า", "Previous sound"), l.len() - 1), (q.right() - 34.0, Icon::Next, self.t("เสียงถัดไป", "Next sound"), 1)] {
            if key(ui, Rect::from_min_size(pos2(x, q.top()), vec2(34.0, q.height())), i, name, ink(), None, true).clicked() {
                to = Some(l[(at + by) % l.len()].0);
            }
        }
        let e = key(ui, q.shrink2(vec2(39.0, 0.0)), Icon::None, l[at].1, ink(), None, true);
        let c = e.rect.right_center() - vec2(14.0, 0.0);
        ui.painter().add(Shape::convex_polygon(vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)], dim(), Stroke::NONE));
        Popup::menu(&e).show(|ui| {
            ui.set_width(e.rect.width() - 14.0);
            for (k, n) in &l {
                if ui.selectable_label(*k == now, *n).clicked() {
                    to = Some(*k);
                }
            }
        });
        if to.is_some() {
            self.st.metro_sound = to;
        }
    }
    /// One bar: a block for every beat, as full as the beat is loud. A press makes it louder, and after the loudest silent.
    fn metro_beats(&mut self, ui: &mut Ui, r: Rect, flash: Option<(usize, f32)>) {
        let n = self.st.metro.num as usize;
        let gap = if n > 7 { 5.0 } else { 12.0 };
        let w = ((r.width() - gap * (n - 1) as f32) / n as f32).min(42.0);
        let x = r.center().x - (w * n as f32 + gap * (n - 1) as f32) / 2.0;
        let names = [self.t("เงียบ", "silent"), self.t("เบา", "soft"), self.t("ปกติ", "normal"), self.t("เน้น", "accent")];
        let tip = self.t("กดเพื่อเปลี่ยนน้ำหนัก: เน้น เงียบ เบา ปกติ", "Press to change it: accent, silent, soft, normal");
        for b in 0..n {
            let q = Rect::from_min_size(pos2(x + (w + gap) * b as f32, r.top()), vec2(w, r.height()));
            let l = self.st.metro.beats[b] as usize;
            let e = ui.interact(q.expand2(vec2(gap / 2.0, 3.0)), Id::new(("metronome beat", b)), Sense::click());
            e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{} {}", b + 1, names[l.min(3)])));
            let k = flash.filter(|f| f.0 == b).map_or(0.0, |f| f.1);
            let c = if l == 3 { GREEN } else { ink() };
            let h = (q.height() - 6.0) / 3.0;
            for i in 0..3 {
                let s = Rect::from_min_size(pos2(q.left(), q.bottom() - h * (i + 1) as f32 - 3.0 * i as f32), vec2(w, h));
                if i < l {
                    ui.painter().rect_filled(s, 2.5, mix(mix(face(), c, 0.5), mix(c, Color32::WHITE, 0.25), k));
                } else {
                    let edge = mix(hair(), ink(), if e.hovered() { 0.35 } else { 0.12 } + 0.5 * k);
                    ui.painter().rect(s, 2.5, face(), stroke(1.0, edge), StrokeKind::Inside);
                }
            }
            if e.has_focus() {
                ui.painter().rect_stroke(q.expand(3.0), 4.0, stroke(1.5, strong()), StrokeKind::Inside);
            }
            if e.on_hover_text(tip).clicked() {
                self.st.metro.beats[b] = (l as u8 + 1) % 4;
            }
        }
    }
    /// The tempo on a dial to turn, with the number and the way to start it inside.
    fn metro_dial(&mut self, ui: &mut Ui, c: Pos2, flash: Option<f32>) {
        let at = |k: f32, rad: f32| c + Vec2::angled(FROM + ROUND * k) * rad;
        let bpm = self.st.metro.bpm;
        let mut to = None;

        // turned by as much as the hand goes round. A press beside the knob brings it there, but on stage it never jumps
        let id = Id::new("metronome dial");
        let e = ui.interact(Rect::from_min_max(c - Vec2::splat(DIAL + 16.0), c + vec2(DIAL + 16.0, DIAL * 0.8)), id, Sense::click_and_drag());
        e.widget_info(|| WidgetInfo::slider(true, bpm, "BPM"));
        let grip = ui.data(|d| d.get_temp::<(f64, f32)>(id));
        let hand = e.interact_pointer_pos().filter(|_| e.is_pointer_button_down_on());
        let on_ring = |q: Pos2| (DIAL - 20.0..DIAL + 18.0).contains(&q.distance(c));
        let next = match (hand, grip) {
            (Some(q), None) if ui.input(|i| i.pointer.primary_pressed()) && on_ring(q) => {
                let a = (q - c).angle();
                if self.stage || q.distance(at(on_dial(bpm), DIAL)) < 24.0 {
                    Some((bpm, a))
                } else {
                    // over the opening the nearer end counts
                    let k = (a - FROM).rem_euclid(TAU) / ROUND;
                    let k = if k > (1.0 + TAU / ROUND) / 2.0 { 0.0 } else { k.min(1.0) };
                    let v = ON_DIAL.0 + (ON_DIAL.1 - ON_DIAL.0) * k as f64;
                    to = Some(v.round());
                    Some((v, a))
                }
            }
            (Some(q), Some((v, was))) => {
                let a = (q - c).angle();
                let turn = (a - was + PI).rem_euclid(TAU) - PI;
                let v = (v + (turn / ROUND) as f64 * (ON_DIAL.1 - ON_DIAL.0)).clamp(ON_DIAL.0.min(v), ON_DIAL.1.max(v));
                if (v - bpm).abs() > 0.6 {
                    to = Some(v.round());
                }
                Some((v, a))
            }
            _ => None,
        };
        ui.data_mut(|d| match next {
            Some(g) => d.insert_temp(id, g),
            None => d.remove::<(f64, f32)>(id),
        });
        let e = e.on_hover_and_drag_cursor(CursorIcon::Grab);

        let p = ui.painter().clone();
        let arc = |a: f32, b: f32, w: f32, col: Color32| {
            let n = ((b - a) * 90.0).ceil().max(1.0) as usize;
            p.add(Shape::line((0..=n).map(|i| at(a + (b - a) * i as f32 / n as f32, DIAL)).collect(), stroke(w, col)));
            p.circle_filled(at(a, DIAL), w / 2.0, col);
            p.circle_filled(at(b, DIAL), w / 2.0, col);
        };
        let k = on_dial(to.unwrap_or(bpm));
        let on = flash.is_some();
        arc(0.0, 1.0, 11.0, hair());
        arc(0.0, 1.0, 9.0, face());
        arc(0.0, k, 9.0, mix(face(), GREEN, if on { 0.75 } else { 0.45 }));
        for v in (60..=200).step_by(20) {
            p.circle_filled(at(on_dial(v as f64), DIAL), 1.3, veil(70));
        }
        let knob = at(k, DIAL);
        p.circle_filled(knob + vec2(0.0, 1.5), 13.0, shade(120));
        p.circle(knob, 13.0, mix(GREEN, Color32::WHITE, if next.is_some() || (e.hovered() && e.hover_pos().is_some_and(on_ring)) { 0.3 } else { 0.05 }), stroke(3.0, face()));

        // the number: dragged sideways or typed. Decimals only where there are some, or while typing
        let q = Rect::from_center_size(c - vec2(0.0, 30.0), vec2(112.0, 46.0));
        let mut u = ui.new_child(UiBuilder::new().max_rect(q).layout(Layout::centered_and_justified(Direction::TopDown)).id_salt("tempo"));
        let id = u.next_auto_id();
        let part = bpm.fract() != 0.0;
        let typing = u.memory(|m| m.has_focus(id));
        let s = u.style_mut();
        s.text_styles.insert(TextStyle::Button, bold(if part { 40.0 } else { 48.0 }));
        s.drag_value_text_style = TextStyle::Button;
        (s.spacing.interact_size, s.spacing.button_padding) = (q.size(), Vec2::ZERO);
        s.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        let mut v = bpm;
        let b = number(&mut u, &mut v, METRO_BPM.0..=METRO_BPM.1, (part || typing) as usize, 0.3, "").on_hover_text(self.t("ลากซ้าย-ขวา หรือกดแล้วพิมพ์", "Drag sideways, or click and type"));
        // what is being typed counts once it is finished: on the way to 120 lies 12
        let half = id.with("half");
        if b.has_focus() {
            if v != bpm {
                ui.data_mut(|d| d.insert_temp(half, v));
            }
        } else if let Some(t) = ui.data_mut(|d| d.remove_temp::<f64>(half)) {
            if !ui.input(|i| i.key_pressed(Key::Escape)) {
                to = Some(t);
            }
        } else if v != bpm {
            to = Some(if b.dragged() { v.round() } else { v });
        }
        let l = if self.st.metro.den == 8 { self.t("BPM (ตัวดำ)", "BPM (quarters)") } else { "BPM" };
        line(&p, c - vec2(0.0, 61.0), Align2::CENTER_CENTER, l, plain(11.0), dim(), 92.0);
        if let Some(v) = to {
            self.st.metro.bpm = v;
        }

        // off while a song plays: only one of them at a time
        let free = !self.playing();
        let (o, rad) = (c + vec2(0.0, 36.0), 29.0);
        let e = ui.interact(Rect::from_center_size(o, Vec2::splat(rad * 2.0)), Id::new("metronome play"), if free { Sense::click() } else { Sense::hover() });
        let l = if on { self.t("หยุดเมโทรนอม", "Stop the metronome") } else { self.t("เปิดเมโทรนอม", "Start the metronome") };
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, free, l));
        let col = if !free { hair() } else if self.asked_again() == Some(Action::Metronome) { ORANGE } else { GREEN };
        let col = mix(col, Color32::WHITE, 0.3 * flash.unwrap_or(0.0));
        let col = if e.is_pointer_button_down_on() { mix(col, Color32::BLACK, 0.25) } else if e.hovered() { mix(col, Color32::WHITE, 0.12) } else { col };
        p.circle_filled(o + vec2(0.0, 1.5), rad, shade(110));
        p.circle_filled(o, rad, col);
        if e.has_focus() {
            p.circle_stroke(o, rad + 3.0, stroke(1.5, strong()));
        }
        let ink = if free { Color32::from_rgb(0x10, 0x1c, 0x15) } else { dim() };
        if on {
            for x in [-6.5, 6.5] {
                p.rect_filled(Rect::from_center_size(o + vec2(x, 0.0), vec2(7.0, 23.0)), 1.5, ink);
            }
        } else {
            p.add(Shape::convex_polygon([vec2(-8.0, -12.5), vec2(13.5, 0.0), vec2(-8.0, 12.5)].map(|v| o + v).to_vec(), ink, Stroke::NONE));
        }
        let hint = self.st.key_map.iter().find(|m| m.1 == Action::Metronome).map(|m| format!("{l} ({})", m.0));
        if e.on_hover_text(hint.as_deref().unwrap_or(l)).clicked() {
            self.act(Action::Metronome);
        }
    }
    /// Tempos kept by name, and on stage only the choice among them.
    fn metro_presets(&mut self, ui: &mut Ui, own: bool) {
        ui.set_width(WIDE);
        let (mut pick, mut gone, mut pen, mut done) = (None, None, None, false);
        let mut naming = self.metro_rename.take().filter(|_| !self.stage);
        let used = self.metro_here();
        // the keys that call them up, where they are heard: in a window of its own
        let keys: Vec<Option<String>> = (0..self.st.metros.len()).map(|i| {
            let k = self.st.key_map.iter().find(|m| own && matches!(m.1, Action::Song(n) if n as usize == i))?;
            Some(Key::from_name(&k.0).map_or(k.0.clone(), |k| k.symbol_or_name().into()))
        }).collect();
        // Escape leaves the name as it was, and the list open
        if naming.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            naming = None;
        }
        if self.st.metros.is_empty() {
            note(ui, self.t("ยังไม่มีพรีเซ็ต ตั้งจังหวะที่ชอบแล้วบันทึกไว้เรียกใช้ได้", "None yet. Set a tempo you like and save it here"));
        }
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, (name, m)) in self.st.metros.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(WIDE, 32.0), Sense::hover());
                if let Some((_, text, new)) = naming.as_mut().filter(|n| n.0 == i) {
                    let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt(("metronome preset text", i)));
                    let e = typed(&mut c, text, WIDE, name, 1);
                    if std::mem::take(new) {
                        // all of it is marked, so that typing replaces it
                        e.request_focus();
                        let mut t = TextEdit::load_state(ui.ctx(), e.id).unwrap_or_default();
                        t.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(text.chars().count()))));
                        t.store(ui.ctx(), e.id);
                    }
                    done |= e.lost_focus();
                    continue;
                }
                let w = if self.stage { r.width() } else { r.width() - 62.0 };
                let q = Rect::from_min_size(r.min, vec2(w, r.height()));
                let e = ui.interact(q, Id::new(("metronome preset", i)), Sense::click());
                e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                let here = used == Some(i);
                if here || e.hovered() || e.has_focus() {
                    ui.painter().rect_filled(q, 5.0, if here { mix(face(), accent(), 0.3) } else { veil(14) });
                }
                let b = line(ui.painter(), q.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, &short(m), plain(13.0), dim(), 100.0);
                let mut x = 8.0;
                if keys.iter().any(|k| k.is_some()) {
                    if let Some(k) = &keys[i] {
                        line(ui.painter(), q.left_center() + vec2(14.0, 0.0), Align2::CENTER_CENTER, k, plain(12.0), dim(), 22.0);
                    }
                    x = 28.0;
                }
                line(ui.painter(), q.left_center() + vec2(x, 0.0), Align2::LEFT_CENTER, name, plain(14.0), ink(), b.left() - q.left() - x - 8.0);
                // the name of the one in use is there to be changed; any other press uses the preset
                let on_name = here && !self.stage && e.interact_pointer_pos().is_some_and(|q| q.x < b.left() - 8.0);
                if e.clicked() && on_name {
                    pen = Some(i);
                } else if e.clicked() {
                    pick = Some(i);
                }
                if !self.stage && small(ui, pos2(r.right() - 45.0, r.center().y), Id::new(("metronome preset pen", i)), Icon::Pen, self.t("แก้ชื่อ", "Rename")) {
                    pen = Some(i);
                }
                if !self.stage && cross(ui, pos2(r.right() - 16.0, r.center().y), Id::new(("metronome preset gone", i)), self.t("ลบ", "Delete")) {
                    gone = Some(i);
                }
            }
        });
        self.metro_rename = naming;
        if done || pen.is_some() || pick.is_some() || gone.is_some() {
            self.metro_named();
        }
        if let Some(i) = pen {
            self.metro_rename = Some((i, self.st.metros[i].0.clone(), true));
        }
        if let Some(i) = pick {
            self.metro_use(i);
            ui.close();
        }
        if let Some(i) = gone {
            self.st.metros.remove(i);
        }
        if self.stage {
            return;
        }
        ui.separator();
        let hint = self.t("ชื่อพรีเซ็ต", "Name||of a new preset");
        let save = self.t("บันทึก", "Save");
        let m = self.st.metro;
        ui.horizontal(|ui| {
            let e = typed(ui, &mut self.metro_name, 180.0, &format!("{hint} ({})", short(&m)), 1);
            let enter = e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.add_sized([78.0, 30.0], Button::new(save)).clicked() || enter {
                self.save_metro();
            }
        });
    }
    /// Sets the metronome to a preset. A number without one changes nothing.
    pub fn metro_use(&mut self, i: usize) {
        let Some((name, m)) = self.st.metros.get(i).cloned() else { return };
        self.st.metro_pick = name;
        // how loud it is belongs to the room, not to the tempo
        self.st.metro = Metro { vol: self.st.metro.vol, ..m };
        self.st.metro.tidy();
    }
    /// The preset in use, one at most: the one that was chosen as long as nothing was changed since, or else the first
    /// that is the same as what is set.
    pub fn metro_here(&self) -> Option<usize> {
        let same = |m: &(String, Metro)| Metro { vol: m.1.vol, ..self.st.metro } == m.1;
        let l = &self.st.metros;
        l.iter().position(|m| m.0 == self.st.metro_pick && same(m)).or_else(|| l.iter().position(same))
    }
    /// Keeps the tempo and the bar under the name that was typed, or under what they are. The same name again replaces it.
    pub fn save_metro(&mut self) {
        let m = self.st.metro;
        let name = a_name(&std::mem::take(&mut self.metro_name));
        let name = if name.is_empty() { format!("{} BPM", m.bpm) } else { name };
        match self.st.metros.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1 = m,
            None => self.st.metros.push((name.clone(), m)),
        }
        self.st.metro_pick = name;
    }
    /// What was typed becomes the preset's name, unless there is nothing to read or another one has it already.
    pub fn metro_named(&mut self) {
        let Some((i, name, _)) = self.metro_rename.take() else { return };
        let name = a_name(&name);
        if name.is_empty() || self.st.metros.get(i).is_none_or(|m| m.0 == name) {
            return;
        }
        if self.st.metros.iter().any(|m| m.0 == name) {
            let m = self.tell(msg!("มีพรีเซ็ตชื่อ “{name}” อยู่แล้ว", "There is a preset “{name}” already", name));
            return self.say(m);
        }
        let was = std::mem::replace(&mut self.st.metros[i].0, name.clone());
        if self.st.metro_pick == was {
            self.st.metro_pick = name;
        }
    }
    /// Where it is heard, or why it isn't, with a way out that is one press away.
    fn metro_note(&self) -> (String, Color32, Option<(Mend, &'static str)>) {
        let b = self.bus_mix(B_CLICK);
        if b.mute {
            return (self.t("บัสคลิกปิดเสียงอยู่ในมิกเซอร์ จึงไม่ได้ยิน", "The click is muted in the mixer, so it can't be heard").into(), deep(ORANGE), Some((Mend::ClickOn, self.t("เปิดเสียงคลิก", "Unmute the click"))));
        }
        if b.vol < 0.01 {
            return (self.t("เฟดเดอร์ของบัสคลิกอยู่ที่ 0 จึงไม่ได้ยิน", "The click's bus is at 0, so it can't be heard").into(), deep(ORANGE), None);
        }
        let o = self.click_outs();
        let out = if o.len() == 2 { format!("{}-{}", o.start + 1, o.end) } else { format!("{}", o.start + 1) };
        if self.metro_for_all() {
            return (self.t("ออกช่องดนตรีด้วย ลำโพงใหญ่จะได้ยิน ไว้ใช้ตอนซ้อม", "Goes to the music's outputs too, so the speakers play it. For rehearsals").into(), deep(ORANGE), None);
        }
        if self.click_leaks() {
            let fix = match self.audio.ch {
                _ if self.stage || self.playing() => None,
                2 => Some((Mend::Split, self.t("แยกซ้าย-ขวา", "Split left/right"))),
                _ => Some((Mend::Outputs, self.t("ตั้งช่องเสียง…", "Outputs…"))),
            };
            return (self.tell(msg!("ช่องคลิก (ช่อง {out}) เป็นช่องเดียวกับดนตรี ถ้าต่อเข้าลำโพงใหญ่ คนดูจะได้ยิน", "The click's output ({out}) has the music too: the audience may hear it", out)), deep(ORANGE), fix);
        }
        (self.tell(msg!("ออกช่อง {out} ช่องเดียวกับคลิกของเพลง ไม่ออกช่องดนตรี", "Comes out of output {out}, like the click of a song, and not with the music", out)), dim(), None)
    }
}
