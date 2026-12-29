//! What a phone is told of a skin: its colours in the theme of the screen, and what lies in the section that plays. The page has the
//! layout (`system/remote.html`) and knows neither themes nor kinds of sections.
use super::tape::*;
use super::*;
use serde_json::{json, Map, Value};

/// How many strokes the sound of a section has on a phone.
const STROKES: usize = 300;

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

impl App {
    /// None in the first skin, whose page has colours of its own.
    pub fn phone_look(&mut self) -> Option<Value> {
        // the window may not have been drawn since the theme was chosen
        crate::screen::theme::put_on(self.st.theme);
        let lights = match self.st.skin {
            0 => return None,
            k => k == 2,
        };
        let mut v = Map::new();
        let mut put = |k: &str, c: Color32| v.insert(k.into(), hex(c).into());
        let ground = if lights { lights::ground() } else { c(0x1a) };
        for (k, v) in [("sunk", 0x11), ("key", 0x26), ("up", 0x2b), ("flat", 0x20), ("edge", 0x0a), ("line", 0x30), ("still", 0x1c), ("knob", 0xbd), ("hi", 0xe6)] {
            put(k, c(v));
        }
        for (k, col) in [("bg", ground), ("ink", say()), ("dim", less()), ("low", least()), ("play", deep(PLAY)), ("loop", deep(LOOP)), ("meter", if lights { c(0x8b) } else { deep(LEVEL) })] {
            put(k, col);
        }
        for (k, (back, ink)) in [("on", lit(PLAY, 0.24)), ("hot", lit(LOOP, 0.24)), ("sure", lit(LOOP, 0.4)), ("mute", lit(MUTE, 0.36)), ("pick", picked())] {
            put(k, back);
            put(&format!("{k}ink"), ink);
        }
        let mut l = json!({"k": self.st.skin, "v": v});
        let Some(s) = self.song().cloned().filter(|s| !s.sections.is_empty()) else { return Some(l) };
        let (e, t) = (self.elem().min(s.sections.len() - 1), self.now());
        let h = self.here_at(s, t, e);
        let (s, sec, kind) = (&h.s, &h.s.sections[e], h.s.sections[e].kind);

        let words = |(t, c): (String, Color32)| json!([t, hex(c)]);
        l["now"] = words((h.a.now.clone(), if lights { lights::lamp(kind, 0.76) } else { say() }));
        l["rest"] = words(self.left_text(&h));
        if lights && !h.count && (h.on || self.due().is_none()) {
            l["num"] = words((h.a.bars.map_or("∞".into(), |n| n.to_string()), c(if h.a.bars.is_some_and(|n| n <= 4) { 0xb4 } else { 0x5f })));
        }
        let (then, col) = self.next_text(&h);
        let to = h.a.over.and(h.a.next_kind).or(h.a.to.and_then(|i| s.sections.get(i)).map(|x| x.kind)).filter(|_| lights);
        l["then"] = words((then, to.map_or(col, |k| lights::lamp(k, 1.0))));
        if let Some([key, bpm, num]) = self.tempo_texts() {
            let (about, left) = (format!("{key}   {bpm} BPM   {num}"), clock((s.map_len() - t) * s.ratio()));
            l["sub"] = if s.endless() { about.into() } else { self.tell(msg!("{about}   เหลือ {time}", "{about}   {time} left", about, time = left)).into() };
        }
        // each section: its ground, its words, its ground while it plays, and its colour alone. Words in the colour of the ground they
        // stand on are hard to read, most of all on a light one
        let on = if lights { Color32::from_gray(if light() { 0xf0 } else { 0x0d }) } else { picked().1 };
        l["nowink"] = hex(on).into();
        l["secs"] = s.sections.iter().map(|x| if lights { [lights::lamp(x.kind, 0.2), say(), lights::lamp(x.kind, 0.92), lights::lamp(x.kind, 1.0)] } else { [c(0x20), c(0xa9), picked().0, c(0xe6)] }.map(hex)).collect();

        // where in the section the playhead is, how many seconds that takes, and its beats: a 1 begins a bar
        let len = sec.len().max(0.01);
        let place = |t: f64| (((t - sec.start) / len).clamp(0.0, 1.0) * 1e5).round() / 1e5;
        let beats = cells(s, sec);
        l["at"] = place(sec.start + t - s.section_start(e)).into();
        l["span"] = (len * s.ratio()).into();
        l["marks"] = beats.iter().map(|b| place(b.0)).collect();
        l["bars"] = beats.iter().map(|b| if b.1 { '1' } else { '0' }).collect::<String>().into();
        if lights {
            l["cells"] = json!([hex(lights::gone()), hex(lights::lamp(kind, 0.92)), hex(lights::lamp(kind, 0.36))]);
        } else {
            let slopes: Vec<_> = self.slopes(s).into_iter().filter(|f| f.i == e).collect();
            let tape = self.tape_of(self.cur);
            l["wave"] = (0..STROKES).map(|i| {
                let at = |i: usize| sec.start + len * i as f64 / STROKES as f64;
                format!("{:02x}", (tape.high(at(i), at(i + 1), slopes.iter().map(|f| f.at(at(i))).product()) * 255.0) as u8)
            }).collect::<String>().into();
            l["cells"] = json!([hex(c(0x12)), hex(c(0x6f)), hex(c(0xb2)), hex(c(0x30))]);
        }
        Some(l)
    }
}
