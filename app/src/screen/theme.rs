//! Themes: the greys of the screen, and the one colour that marks what is chosen or waiting.
//!
//! Colours that tell something on stage are the same in every theme, in `look.rs`: green plays, orange loops or warns, red
//! mutes or deletes. All greys are written as they are in the first theme and pass through `tone`, which leaves them alone
//! there. A new grey goes through `tone` or `grey` too, never straight to the screen.
use crate::model::Words;
use eframe::egui::{self, Color32, Context, CornerRadius, Id, Shadow, Stroke};
use std::cell::Cell;

pub struct Theme {
    pub name: Words,
    /// how much darker the dark greys are, in steps of 255; the light ones hardly change. Below 0 the greys turn round:
    /// dark words on a soft grey, never white, as a bright screen hurts the eyes on a dark stage
    black: f32,
    /// how much of red, green and blue the dark greys have, or on a light ground all of them. A tint colours a light ground, it
    /// makes it no brighter than the grey one
    tint: [f32; 3],
    /// what is chosen, waiting, or to be dragged
    accent: Color32,
    /// the same behind white words
    fill: Color32,
    /// meters and the numbers that are read most
    vu: Color32,
}
const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
/// Saved by index, so don't reorder. The first one changes nothing.
pub const THEMES: [Theme; 14] = [
    Theme { name: Words("ถ่าน", "Charcoal"), black: 0.0, tint: [1.0; 3], accent: rgb(0x4a93f5), fill: rgb(0x2f6fc8), vu: rgb(0xa7dfd2) },
    Theme { name: Words("ดำสนิท", "Black"), black: 33.0, tint: [1.0; 3], accent: rgb(0x4a93f5), fill: rgb(0x2f6fc8), vu: rgb(0xa7dfd2) },
    Theme { name: Words("เที่ยงคืน", "Midnight"), black: 0.0, tint: [0.72, 0.86, 1.36], accent: rgb(0x7c8cff), fill: rgb(0x4b59cf), vu: rgb(0xa9c8ff) },
    Theme { name: Words("พลัม", "Plum"), black: 0.0, tint: [1.16, 0.8, 1.14], accent: rgb(0xf06fa8), fill: rgb(0xb53c75), vu: rgb(0xf2bcd6) },
    Theme { name: Words("อุ่น", "Warm"), black: 0.0, tint: [1.26, 0.98, 0.78], accent: rgb(0x6ba6ea), fill: rgb(0x376da8), vu: rgb(0xffd9a0) },
    Theme { name: Words("กระดาษ", "Paper"), black: -1.0, tint: [1.0; 3], accent: rgb(0x2253a2), fill: rgb(0x2f6fc8), vu: rgb(0x17523e) },
    Theme { name: Words("ป่าสน", "Pine"), black: 0.0, tint: [0.76, 1.08, 0.9], accent: rgb(0xdcd97f), fill: rgb(0x68661c), vu: rgb(0xbfe3b4) },
    Theme { name: Words("หินชนวน", "Slate"), black: 0.0, tint: [1.28, 1.44, 1.66], accent: rgb(0x86a8ff), fill: rgb(0x3f62bd), vu: rgb(0xc3d6ee) },
    Theme { name: Words("หมอก", "Mist"), black: -1.0, tint: [0.977, 1.001, 1.026], accent: rgb(0x3d43a6), fill: rgb(0x4b59cf), vu: rgb(0x263d72) },
    Theme { name: Words("ทราย", "Sand"), black: -1.0, tint: [1.018, 1.001, 0.952], accent: rgb(0x1f5191), fill: rgb(0x376da8), vu: rgb(0x5a3d14) },
    Theme { name: Words("เสจ", "Sage"), black: -1.0, tint: [0.984, 1.006, 0.972], accent: rgb(0x2a4c98), fill: rgb(0x3a69b8), vu: rgb(0x2a4f1e) },
    Theme { name: Words("กุหลาบ", "Rose"), black: -1.0, tint: [1.021, 0.994, 0.996], accent: rgb(0x96265c), fill: rgb(0xb53c75), vu: rgb(0x6b1f45) },
    Theme { name: Words("ลาเวนเดอร์", "Lavender"), black: -1.0, tint: [1.003, 0.988, 1.024], accent: rgb(0x7d2a72), fill: rgb(0x94408a), vu: rgb(0x43306b) },
    Theme { name: Words("ศิลาดล", "Celadon"), black: -1.0, tint: [0.962, 1.003, 1.0], accent: rgb(0x1d3f94), fill: rgb(0x2f56b0), vu: rgb(0x12504a) },
];

impl Theme {
    pub fn tone(&self, c: Color32) -> Color32 {
        if self.light() {
            // grounds keep their order, as a field is deeper than the back and a key stands out from it, words turn round
            const GROUND: [(f32, f32); 8] = [(4.0, 158.0), (13.0, 172.0), (21.0, 190.0), (24.0, 222.0), (32.0, 208.0), (38.0, 220.0), (44.0, 226.0), (52.0, 232.0)];
            const WORDS: [(f32, f32); 7] = [(54.0, 172.0), (76.0, 146.0), (96.0, 116.0), (120.0, 92.0), (152.0, 72.0), (196.0, 40.0), (255.0, 14.0)];
            let v = (c.r() as f32 + c.g() as f32 + c.b() as f32) / 3.0;
            let t: &[(f32, f32)] = if v < 53.0 { &GROUND } else { &WORDS };
            let k = t.windows(2).find(|w| v <= w[1].0).unwrap_or(&t[t.len() - 2..]);
            let n = k[0].1 + (k[1].1 - k[0].1) * ((v - k[0].0) / (k[1].0 - k[0].0)).clamp(0.0, 1.0);
            return self.paper(n as u8);
        }
        let f = |v: u8, tint: f32| {
            let (v, clear) = (v as f32, v as f32 / 255.0);
            let dark = 1.0 - clear;
            ((v - self.black * dark * dark) * (tint + (1.0 - tint) * clear)).round().clamp(0.0, 255.0) as u8
        };
        Color32::from_rgb(f(c.r(), self.tint[0]), f(c.g(), self.tint[1]), f(c.b(), self.tint[2]))
    }
    /// A grey of the light ground in this theme. The darker it is the more colour it has, or waveforms and lines would look grey
    /// on a coloured ground.
    fn paper(&self, v: u8) -> Color32 {
        let v = v as f32;
        let [r, g, b] = self.tint.map(|t| (v * t.powf(3.0 - 2.0 * v / 255.0)).round().min(255.0) as u8);
        Color32::from_rgb(r, g, b)
    }
    pub fn light(&self) -> bool {
        self.black < 0.0
    }
    pub fn accent(&self) -> Color32 {
        self.accent
    }
    pub fn vu(&self) -> Color32 {
        self.vu
    }
    pub fn hair(&self) -> Color32 {
        if self.light() { self.paper(0xaa) } else { self.tone(rgb(0x303234)) }
    }
}

thread_local! {
    /// The theme in use. The whole screen is drawn by one thread.
    static NOW: Cell<usize> = const { Cell::new(0) };
}
fn now() -> &'static Theme {
    &THEMES[NOW.get()]
}
/// A colour of the first theme as it is in the one in use.
pub fn tone(c: Color32) -> Color32 {
    now().tone(c)
}
pub fn grey(v: u8) -> Color32 {
    tone(Color32::from_gray(v))
}
/// A grey as it is on the light ground, for one that is chosen by hand there.
pub fn paper(v: u8) -> Color32 {
    now().paper(v)
}
/// A grey of the two newer skins. They have more grounds lying in and on each other than the first one, so on a light ground each
/// of them has a place of its own; elsewhere it is an ordinary grey.
pub fn coat(v: u8) -> Color32 {
    if !light() {
        return grey(v);
    }
    const GROUND: [(u8, u8); 8] = [(0x08, 0x9c), (0x0b, 0xa6), (0x12, 0xbc), (0x1a, 0xcc), (0x20, 0xda), (0x26, 0xdf), (0x2b, 0xe3), (0x32, 0xea)];
    const WORDS: [(u8, u8); 10] = [(0x3d, 0xa0), (0x45, 0x92), (0x4e, 0x8a), (0x5c, 0x78), (0x68, 0x6c), (0x77, 0x5e), (0x94, 0x4c), (0xb4, 0x32), (0xd6, 0x1b), (0xe6, 0x0f)];
    let t: &[(u8, u8)] = if v <= 0x36 { &GROUND } else { &WORDS };
    let k = t.windows(2).find(|w| v <= w[1].0).unwrap_or(&t[t.len() - 2..]);
    let f = |x: u8| x as f32;
    paper((f(k[0].1) + (f(k[1].1) - f(k[0].1)) * ((f(v) - f(k[0].0)) / (f(k[1].0) - f(k[0].0))).clamp(0.0, 1.0)).round() as u8)
}
/// Behind everything.
pub fn bg() -> Color32 {
    tone(rgb(0x1e2021))
}
/// The rows that lie deeper, such as the waveform's.
pub fn band() -> Color32 {
    tone(rgb(0x151617))
}
/// The face of a key.
pub fn face() -> Color32 {
    tone(rgb(0x171819))
}
/// Thin lines and edges.
pub fn hair() -> Color32 {
    now().hair()
}
/// Words, and those that matter less.
pub fn ink() -> Color32 {
    tone(rgb(0xeceeef))
}
pub fn dim() -> Color32 {
    tone(rgb(0x969a9d))
}
pub fn light() -> bool {
    now().light()
}
/// White, or what stands for it on a light ground.
pub fn strong() -> Color32 {
    tone(Color32::WHITE)
}
/// A thin veil that lifts what lies under it from the ground.
pub fn veil(a: u8) -> Color32 {
    if light() { Color32::from_black_alpha(a) } else { Color32::from_white_alpha(a) }
}
/// A shadow, weaker on a light ground.
pub fn shade(a: u8) -> Color32 {
    Color32::from_black_alpha(if light() { a / 4 } else { a })
}
/// A colour that tells something, deep enough to be read on a light ground.
pub fn deep(c: Color32) -> Color32 {
    if light() { deeper(c) } else { c }
}
/// The same colour, at most as bright as a dark grey.
fn deeper(c: Color32) -> Color32 {
    let k = (0.095 / bright(c)).powf(1.0 / 2.2).min(1.0);
    let f = |v: u8| (v as f32 * k) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}
/// The same colour behind dark words.
fn pale(c: Color32) -> Color32 {
    let f = |v: u8| 255 - ((255 - v) as f32 * 0.445) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}
/// How bright a colour is to the eye, 0 to 1.
fn bright(c: Color32) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}
/// How far apart two colours are in brightness, 1 to 21, as accessibility rules measure it.
#[cfg(test)]
pub fn apart(a: Color32, b: Color32) -> f32 {
    let (a, b) = (bright(a), bright(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
pub fn accent() -> Color32 {
    now().accent
}
pub fn vu() -> Color32 {
    now().vu
}

/// Colours come from this theme from here on, also while nothing is drawn.
pub fn put_on(k: usize) {
    NOW.set(k.min(THEMES.len() - 1));
}
/// Draws something in the colours of another theme, such as a picture of it.
pub fn dressed_as(k: usize, draw: impl FnOnce()) {
    let was = NOW.get();
    put_on(k);
    draw();
    put_on(was);
}
/// Has the system draw the edge of this window as dark as what is in it. `new` is for a window that was opened just now. It is told
/// again when the computer changes, as Windows goes by that then.
pub fn edge(ctx: &Context, dark: bool, new: bool) {
    let (id, now) = (Id::new(("edge", ctx.viewport_id())), (dark, ctx.system_theme()));
    if new || ctx.data(|d| d.get_temp(id)) != Some(now) {
        ctx.data_mut(|d| d.insert_temp(id, now));
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }));
    }
}
/// Draws with this theme from here on. Called for every frame; the ready-made controls are only told when it changed.
pub fn dress(ctx: &Context, k: usize) {
    let k = k.min(THEMES.len() - 1);
    put_on(k);
    let id = Id::new("theme");
    if ctx.data(|d| d.get_temp::<usize>(id)) == Some(k) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, k));
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        let line = |c| Stroke { width: 1.0, color: c };
        v.window_fill = tone(rgb(0x232527));
        v.window_stroke = line(grey(0x3c));
        v.window_shadow = Shadow { offset: [0, 12], blur: 40, spread: 0, color: shade(170) };
        v.popup_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: shade(150) };
        v.panel_fill = bg();
        v.extreme_bg_color = band();
        v.faint_bg_color = veil(5);
        v.override_text_color = Some(ink());
        // words are dark on a light ground, also on what is chosen
        v.selection.bg_fill = if light() { pale(now().fill) } else { now().fill };
        v.selection.stroke = line(strong());
        v.dark_mode = !light();
        v.text_cursor.stroke.color = if light() { ink() } else { rgb(0xc0deff) };
        v.widgets.noninteractive.bg_stroke = line(grey(0x36));
        let g = |v: u8, on_light: u8| if light() { paper(on_light) } else { grey(v) };
        v.widgets.noninteractive.fg_stroke = line(g(0x8c, 0x48));
        for (w, fill, edge, mark, l) in [
            (&mut v.widgets.inactive, 0x34, 0x34, 0xb4, [0xe4, 0xa8, 0xb6, 0x40]),
            (&mut v.widgets.hovered, 0x40, 0x5a, 0xf0, [0xec, 0xa0, 0x84, 0x10]),
            (&mut v.widgets.active, 0x2a, 0x6a, 0xff, [0xc6, 0x98, 0x74, 0x10]),
            (&mut v.widgets.open, 0x2b, 0x5a, 0xd2, [0xda, 0xa4, 0x84, 0x20]),
        ] {
            w.weak_bg_fill = g(fill, l[0]);
            w.bg_fill = g(fill + 0x14, l[1]);
            w.bg_stroke = line(g(edge, l[2]));
            w.fg_stroke = Stroke { color: g(mark, l[3]), ..w.fg_stroke };
            w.corner_radius = CornerRadius::same(7);
            w.expansion = 0.0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::look::{GREEN, ORANGE, RED, SKY, VIOLET};
    fn hue(c: Color32) -> f32 {
        let h = eframe::egui::ecolor::Hsva::from(c).h;
        h * 360.0
    }
    #[test]
    fn the_first_theme_leaves_every_colour_alone() {
        for v in 0..=255 {
            let c = Color32::from_rgb(v, 255 - v, v / 2);
            assert_eq!(THEMES[0].tone(c), c);
        }
    }
    #[test]
    fn every_theme_can_be_read_and_told_apart() {
        for (k, t) in THEMES.iter().enumerate() {
            let n = t.name.1;
            let at = |c| t.tone(rgb(c));
            for (what, c, least) in [("words", 0xeceeef, 11.0), ("lesser words", 0x969a9d, 4.5)] {
                for (on, b) in [("the back", 0x1e2021), ("a key", 0x171819), ("a window", 0x232527)] {
                    let got = apart(at(c), at(b));
                    assert!(got >= least, "{n}: {what} on {on}: {got:.1}");
                }
            }
            assert!(apart(t.fill, Color32::WHITE) >= 4.5, "{n}: white on what is chosen: {:.1}", apart(t.fill, Color32::WHITE));
            assert!(apart(t.accent, at(0x1e2021)) >= 4.5 && apart(t.vu, at(0x040405)) >= if t.light() { 3.0 } else { 9.0 }, "{n}: {:.1} {:.1}", apart(t.accent, at(0x1e2021)), apart(t.vu, at(0x040405)));
            // an edge is seen against both sides of it
            assert!(apart(t.hair(), at(0x1e2021)) >= 1.15 && apart(t.hair(), at(0x171819)) >= 1.15, "{n}: edges");
            // what is chosen is never taken for what plays, loops, is muted, or is a cue
            for (m, c) in [("green", GREEN), ("orange", ORANGE), ("red", RED), ("sky", SKY), ("violet", VIOLET)] {
                let d = (hue(t.accent) - hue(c)).abs();
                assert!(d.min(360.0 - d) >= 19.0, "{n}: like {m}, {d:.0}");
                if t.light() {
                    let (c, d) = (deeper(c), (hue(deeper(c)) - hue(c)).abs());
                    assert!(apart(c, at(0x1e2021)) >= 4.5 && d.min(360.0 - d) < 6.0, "{n}: {m} as words, {:.1}", apart(c, at(0x1e2021)));
                    // no large area may glare, whatever its tint
                    assert!([0x1e2021, 0x171819, 0x232527, 0x343434].iter().all(|b| bright(at(*b)) < bright(Color32::from_gray(236))), "{n}: too bright");
                }
            }
            assert!(THEMES[..k].iter().all(|o| o.tone(rgb(0x1e2021)) != t.tone(rgb(0x1e2021))), "{n} looks like another one");
        }
    }
}
