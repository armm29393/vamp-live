//! The page about the app. Its picture is the app's own mark, grown into a row of stems that moves with the music.
use super::*;
use std::collections::VecDeque;

/// Kept while the page is open. Times are on the picture's clock.
#[derive(Default)]
pub struct About {
    since: Option<f64>,
    /// how loud the music was lately, newest first
    past: VecDeque<(f64, f32)>,
    copied: Option<f64>,
}

const SIZE: Vec2 = vec2(560.0, 545.0);
fn card() -> Color32 {
    tone(Color32::from_rgb(0x19, 0x1b, 0x1d))
}
/// The bars of the mark: colour and height, 1 being `TALL`.
const MARK: [(Color32, f32); 5] = [
    (Color32::from_rgb(0xa7, 0xdf, 0xd2), 0.48),
    (Color32::from_rgb(0x5e, 0xa6, 0xf2), 0.6),
    (Color32::from_rgb(0xff, 0x9f, 0x2a), 0.62),
    (Color32::from_rgb(0xec, 0x74, 0x80), 0.6),
    (Color32::from_rgb(0xb9, 0x8b, 0xea), 0.48),
];
/// The stems on either side of it, from the middle outwards.
const SIDES: [[f32; 6]; 2] = [[0.36, 0.46, 0.3, 0.38, 0.2, 0.26], [0.42, 0.34, 0.4, 0.24, 0.32, 0.16]];
/// How far below the middle a bar stands, by how many bars it is away from there: down and up again, the V first.
const DIP: [f32; 4] = [27.0, -5.0, -36.0, -5.0];
/// From one bar to the next, how wide a bar is, and how high one of 1 is.
const STEP: f32 = 34.0;
const WIDE: f32 = 20.0;
const TALL: f32 = 124.0;
/// How long the sound takes from one bar to the next on its way out, in seconds.
const TRAVEL: f64 = 0.055;

/// Which bar of the mark a bus moves: drums, bass, voices, everything with chords, the rest. None for what the audience
/// never hears.
fn bar_of(bus: usize) -> Option<usize> {
    match bus {
        B_CLICK | B_GUIDE | B_REF => None,
        B_DRUMS | B_PERC => Some(0),
        5 => Some(1),
        12 => Some(2),
        6..=11 => Some(3),
        _ => Some(4),
    }
}
/// 0 to 1 over the upper 40 dB, so the bars move as much as the music does.
fn loud(v: f32) -> f32 {
    (1.0 + v.max(1e-6).log10() / 2.0).clamp(0.0, 1.0)
}
/// Light around a bar with round ends, fading to nothing `reach` away from it.
fn light(r: Rect, reach: f32, c: Color32) -> Mesh {
    const RINGS: u32 = 12;
    const ROUND: u32 = 48;
    let rad = r.width() / 2.0;
    let mut m = Mesh::default();
    for ring in 0..=RINGS {
        let t = ring as f32 / RINGS as f32;
        for k in 0..ROUND {
            // half of the points go round the upper end, half round the lower one
            let a = (k as f32 + 0.5) / ROUND as f32 * std::f32::consts::TAU;
            let end = if a.sin() < 0.0 { r.top() + rad } else { r.bottom() - rad };
            m.colored_vertex(pos2(r.center().x, end) + Vec2::angled(a) * (rad + reach * t), c.gamma_multiply((1.0 - t).powf(2.4)));
            if ring > 0 {
                let (i, j) = (ring * ROUND + k, ring * ROUND + (k + 1) % ROUND);
                m.add_triangle(i, j, i - ROUND);
                m.add_triangle(j, j - ROUND, i - ROUND);
            }
        }
    }
    m
}
/// The commit the app was built from and when that was made, as `build.rs` found them.
fn build() -> Option<(&'static str, &'static str)> {
    option_env!("LIVESTEMS_BUILD")?.split_once(' ')
}
fn computer() -> String {
    let os = match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        o => o,
    };
    let chip = match (os, std::env::consts::ARCH) {
        ("macOS", "aarch64") => "Apple silicon",
        ("macOS", _) => "Intel",
        (_, "x86_64") => "64-bit",
        (_, a) => a,
    };
    format!("{os}, {chip}")
}
/// "2026-12-28 11:49" as a person writes it.
fn written(when: &str, lang: Lang) -> Option<String> {
    let (date, time) = when.split_once(' ')?;
    let mut d = date.split('-').map(|x| x.parse::<usize>().ok());
    let (y, m, d) = (d.next()??, d.next()??, d.next()??);
    let month = lang.words(*day::MONTHS.get(m.checked_sub(1)?)?);
    Some(lang.tell(&msg!("{day} {month} {year} {time}", "{day} {month} {year} {time}", day = d, month, year = y, time)))
}

impl App {
    pub fn open_about(&mut self) {
        if self.stage {
            let m = self.t("ล็อกอยู่ ปลดล็อกก่อนจึงจะเปิดหน้านี้ได้", "Locked. Unlock to open this page");
            return self.say(m);
        }
        self.about.get_or_insert_default();
    }
    /// What helps to tell which app on which computer something happened with.
    fn details(&self) -> String {
        let b = build().map(|b| format!(" ({}, {})", b.0, b.1)).unwrap_or_default();
        format!("Vamp Live {}{b}\n{}\nSound: {}", env!("CARGO_PKG_VERSION"), computer(), self.sound_line())
    }
    fn sound_line(&self) -> String {
        if self.audio.silent() {
            return self.t("ไม่มีลำโพง", "No output").into();
        }
        format!("{}, {} kHz", self.audio.name, self.audio.rate as f64 / 1000.0)
    }
    pub(super) fn about_window(&mut self, ctx: &Context) {
        let Some(mut a) = self.about.take() else { return };
        let now = ctx.input(|i| i.time);
        let age = now - *a.since.get_or_insert(now);
        let mut open = self.confirm.is_some() || ctx.wants_keyboard_input() || !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let frame = Frame::new().fill(card()).corner_radius(18.0).stroke(stroke(1.0, grey(0x3a))).shadow(ctx.style().visuals.window_shadow);
        let mid = ctx.content_rect().center();
        egui::Window::new("about").id(Id::new("about")).title_bar(false).resizable(false).frame(frame).pivot(Align2::CENTER_CENTER).default_pos(mid).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(SIZE, Sense::hover());
            self.stems(ui, Rect::from_min_size(r.min, vec2(SIZE.x, 216.0)), &mut a.past, now, age);
            let p = ui.painter().clone();
            let x = r.center().x;
            line(&p, pos2(x, r.top() + 238.0), Align2::CENTER_CENTER, "Vamp Live", bold(40.0), strong(), SIZE.x);
            fit(&p, pos2(x, r.top() + 276.0), Align2::CENTER_CENTER, self.t("เล่นมัลติแทร็กสดบนเวที ฟรี และทุกอย่างอยู่ในเครื่องนี้", "Plays multitrack songs live. Free, and everything stays on this computer."), plain(15.0), grey(0xc4), SIZE.x - 48.0);

            // names end and values begin at one line down the page
            let axis = r.left() + 176.0;
            let mut y = r.top() + 322.0;
            let mut row = |name: &str, value: &str| {
                line(&p, pos2(axis - 9.0, y), Align2::RIGHT_CENTER, name, plain(14.0), dim(), 150.0);
                line(&p, pos2(axis + 9.0, y), Align2::LEFT_CENTER, value, plain(14.0), ink(), r.right() - axis - 36.0);
                y += 25.0;
            };
            row(self.t("รุ่น", "Version"), env!("CARGO_PKG_VERSION"));
            if let Some((id, when)) = build() {
                row(self.t("Build", "Build||of the app"), &format!("{} ({id})", written(when, self.st.lang).unwrap_or_else(|| when.into())));
            }
            row(self.t("เครื่องนี้", "This computer"), &computer());
            row(self.t("เสียงออก", "Sound||the device it comes out of"), &self.sound_line());
            row(self.t("สร้างด้วย", "Built with"), "Rust, egui, cpal, Symphonia, Signalsmith Stretch");
            row(self.t("สัญญาอนุญาต", "License"), self.t("GNU GPL 3 ไม่มีการรับประกัน", "GNU GPL 3, without any warranty"));

            let done = a.copied.is_some_and(|t| now - t < 2.0);
            let l = if done { self.t("คัดลอกแล้ว", "Copied") } else { self.t("คัดลอกรายละเอียด", "Copy details") };
            let b = Rect::from_center_size(pos2(x, r.bottom() - 46.0), vec2(168.0, 34.0));
            let tip = self.t("เอาไปวางตอนแจ้งปัญหา", "To paste when you report a problem");
            if key(ui, b, Icon::None, l, ink(), done.then_some(GREEN), true).on_hover_text(tip).clicked() {
                ctx.copy_text(crate::screen::thai::plain(&self.details()));
                a.copied = Some(now);
            }

            open &= !cross(ui, pos2(r.right() - 28.0, r.top() + 28.0), Id::new("about close"), self.t("ปิด", "Close"));
        });
        if open {
            self.about = Some(a);
        }
    }
    /// The five bars of the mark move with their own part of the band, and what is heard runs outwards from them.
    /// While nothing plays they only sway, and with the power saver on they stand still.
    fn stems(&mut self, ui: &Ui, r: Rect, past: &mut VecDeque<(f64, f32)>, now: f64, age: f64) {
        let on = self.playing();
        let mut heard = [0.0f32; 5];
        for (b, v) in self.meters.buses.iter().enumerate() {
            if let Some(k) = bar_of(b) {
                heard[k] = heard[k].max(*v);
            }
        }
        let heard: [f32; 5] = std::array::from_fn(|k| loud(self.level(9100 + k as u32, heard[k])));
        past.push_front((now, heard.iter().fold(0.0, |a, b| a.max(*b))));
        past.truncate(64);
        let live = ui.ctx().animate_bool_with_time(ui.id().with("live"), on, 0.4);
        let still = self.st.power_saver;
        let bar = |from_mid: f32, rest: f32, heard: f32| {
            let far = from_mid.abs();
            // they grow out of dots when the page opens, the middle first
            let k = (((age - 0.03 * far as f64) / 0.5).clamp(0.0, 1.0) - 1.0) as f32;
            let grown = 1.0 + k * k * k;
            let sway = if still { 1.0 } else { 1.0 + 0.07 * (now * 1.7 - from_mid as f64 * 0.6).sin() as f32 };
            let h = rest * (sway + ((0.45 + 0.8 * heard) - sway) * live) * grown;
            let dip = DIP[far as usize % 4] * (1.0 - 0.09 * (far - 2.0).max(0.0));
            Rect::from_center_size(pos2(r.center().x + from_mid * STEP, r.center().y + 8.0 + dip), vec2(WIDE, (h * TALL).max(WIDE)))
        };
        let p = ui.painter();
        let mark: [Rect; 5] = std::array::from_fn(|k| bar(k as f32 - 2.0, MARK[k].1, heard[k]));
        // light first, so no bar stands in the light of the next one
        for (q, (c, _)) in mark.iter().zip(MARK) {
            p.add(light(*q, 52.0, c.gamma_multiply(0.26)));
        }
        for (side, rests) in SIDES.iter().enumerate() {
            for (n, rest) in rests.iter().enumerate() {
                let out = n as f64 + 1.0;
                let then = past.iter().find(|x| now - x.0 >= out * TRAVEL).map_or(0.0, |x| x.1);
                let (way, c) = if side == 0 { (-1.0, MARK[4 - n % 5].0) } else { (1.0, MARK[n % 5].0) };
                let fade = 0.34 * (1.0 - n as f32 / 6.0) + 0.2 * then * live * (1.0 - n as f32 / 7.0);
                p.rect_filled(bar(way * (2.0 + out as f32), *rest, then), WIDE / 2.0, mix(card(), c, fade));
            }
        }
        for (q, (c, _)) in mark.iter().zip(MARK) {
            p.rect_filled(*q, WIDE / 2.0, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_written_out() {
        assert_eq!(written("2026-12-28 11:49", Lang::En).as_deref(), Some("28 Dec 2026 11:49"));
        assert_eq!(written("2026-01-05 09:07", Lang::Th).as_deref(), Some("5 ม.ค. 2026 09:07"));
        for s in ["", "2026-13-01 10:00", "2026-00-01 10:00", "soon enough"] {
            assert_eq!(written(s, Lang::Th), None, "{s}");
        }
    }
    #[test]
    fn every_part_of_the_band_moves_the_mark() {
        let name = |b: usize| BUSES[b].0;
        assert_eq!((name(5), name(12)), ("Bass", "Vocals"));
        assert!((0..5).all(|k| (0..NBUS).any(|b| bar_of(b) == Some(k))));
        // only the band hears these
        assert!([B_CLICK, B_GUIDE, B_REF].iter().all(|b| bar_of(*b).is_none()));
        assert_eq!((loud(0.0), loud(0.01), loud(1.0), loud(2.0)), (0.0, 0.0, 1.0, 1.0));
    }
}
