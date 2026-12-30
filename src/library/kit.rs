//! Track types: what plays on a stem, how it's called, its bus, colour and little drawing.
use crate::screen::look::{mix, stroke, tone};
use crate::model::{Lang, MyType, Track, Words, B_CLICK, B_DRUMS, B_GUIDE, B_LOOPS, B_OTHER, B_PERC, B_REF, NBUS};
use eframe::egui::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Art {
    Metro,
    Talk,
    Drum,
    Shaker,
    Loop,
    Bass,
    Piano,
    Synth,
    Pad,
    Guitar,
    Acoustic,
    Violin,
    Horn,
    Mic,
    Choir,
    Spark,
    Wave,
    Pipes,
    Note,
}
pub const ARTS: [Art; 19] = [
    Art::Metro,
    Art::Talk,
    Art::Drum,
    Art::Shaker,
    Art::Loop,
    Art::Bass,
    Art::Piano,
    Art::Synth,
    Art::Pad,
    Art::Guitar,
    Art::Acoustic,
    Art::Violin,
    Art::Horn,
    Art::Mic,
    Art::Choir,
    Art::Spark,
    Art::Wave,
    Art::Pipes,
    Art::Note,
];
pub struct Part {
    pub key: &'static str,
    pub name: Words,
    pub bus: usize,
    pub art: Art,
}
const fn p(key: &'static str, name: Words, bus: usize, art: Art) -> Part {
    Part { key, name, bus, art }
}
pub const PARTS: [Part; 27] = [
    p("click", Words("คลิก", "Click"), B_CLICK, Art::Metro),
    p("guide", Words("ไกด์บอกท่อน", "Guide voice"), B_GUIDE, Art::Talk),
    p("drums", Words("กลองชุด", "Drums"), B_DRUMS, Art::Drum),
    p("edrums", Words("กลองไฟฟ้า", "Electronic drums"), B_DRUMS, Art::Drum),
    p("perc", Words("เพอร์คัชชัน", "Percussion"), B_PERC, Art::Shaker),
    p("loop", Words("ลูป", "Loop"), B_LOOPS, Art::Loop),
    p("bass", Words("เบส", "Bass"), 5, Art::Bass),
    p("sbass", Words("ซินธ์เบส", "Synth bass"), 5, Art::Bass),
    p("piano", Words("เปียโน", "Piano"), 6, Art::Piano),
    p("epiano", Words("เปียโนไฟฟ้า", "Electric piano"), 7, Art::Piano),
    p("keys", Words("คีย์บอร์ด", "Keys"), 7, Art::Synth),
    p("organ", Words("ออร์แกน", "Organ"), 7, Art::Synth),
    p("synth", Words("ซินธ์", "Synth"), 7, Art::Synth),
    p("pad", Words("แพด", "Pad"), 7, Art::Pad),
    p("eg", Words("กีตาร์ไฟฟ้า", "Electric guitar"), 8, Art::Guitar),
    p("solo", Words("โซโล่กีตาร์", "Lead guitar"), 8, Art::Guitar),
    p("ag", Words("กีตาร์โปร่ง", "Acoustic guitar"), 9, Art::Acoustic),
    p("strings", Words("เครื่องสาย", "Strings"), 10, Art::Violin),
    p("brass", Words("เครื่องเป่า", "Horns"), 11, Art::Horn),
    p("vox", Words("ร้องนำ", "Lead vocal"), 12, Art::Mic),
    p("bgv", Words("คอรัส", "Backing vocals"), 12, Art::Choir),
    p("choir", Words("ประสานเสียง", "Choir"), 12, Art::Choir),
    p("fx", Words("เอฟเฟกต์", "FX"), 13, Art::Spark),
    p("folk", Words("ดนตรีพื้นบ้าน", "Folk instruments"), B_OTHER, Art::Pipes),
    p("inst", Words("ดนตรีรวม", "Instrumental"), B_OTHER, Art::Wave),
    p("mix", Words("มิกซ์เต็มเพลง (อ้างอิง)", "Full mix (reference)"), B_REF, Art::Wave),
    p("other", Words("อื่น ๆ", "Other"), B_OTHER, Art::Note),
];
pub fn part(key: &str) -> &'static Part {
    PARTS.iter().find(|p| p.key == key).unwrap_or(&PARTS[PARTS.len() - 1])
}

/// Works out what plays on a file from its name, in English or Thai.
pub fn guess(name: &str) -> &'static str {
    let n = name.to_lowercase();
    // "EG2" and "BGV1" are the words "eg" and "bgv"
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).map(|w| w.trim_end_matches(|c: char| c.is_ascii_digit())).collect();
    let has = |k: &[&str]| k.iter().any(|x| n.contains(x));
    let word = |k: &[&str]| words.iter().any(|w| k.contains(w));
    if has(&["click", "metronome", "คลิก", "เมโทรนอม"]) || word(&["clk", "metro"]) {
        "click"
    } else if has(&["guide", "ไกด์", "บอกท่อน"]) || word(&["gde", "cue", "cues", "count"]) {
        "guide"
    } else if has(&["reference", "original song", "full mix", "stereo mix", "fullmix", "มิกซ์"]) || word(&["ref", "master", "mixdown"]) {
        "mix"
    } else if has(&["instrumental", "backing track", "minus one", "ดนตรีรวม", "แบ็คกิ้ง"]) {
        "inst"
    } else if has(&["loop", "ลูป"]) {
        "loop"
    } else if has(&["perc", "shaker", "tambo", "conga", "cajon", "bongo", "เพอร์"]) || word(&["tamb"]) {
        "perc"
    } else if has(&["808", "edrum", "e-drum", "e drum", "drum machine", "กลองไฟฟ้า"]) && !has(&["bass"]) {
        "edrums"
    } else if has(&["drum", "kick", "snare", "hihat", "hi-hat", "overhead", "cymbal", "กลอง"]) || word(&["oh", "hh", "tom", "toms", "ride", "crash", "bd", "sd"]) {
        "drums"
    } else if has(&["synth bass", "synthbass", "sub bass", "subbass", "ซินธ์เบส"]) || word(&["sub"]) {
        "sbass"
    } else if has(&["bass", "เบส"]) {
        "bass"
    } else if has(&["rhodes", "wurli", "electric piano", "epiano", "e-piano", "e piano", "เปียโนไฟฟ้า"]) || word(&["ep"]) {
        "epiano"
    } else if has(&["piano", "เปียโน"]) || word(&["pno"]) {
        "piano"
    } else if has(&["acoustic", "กีตาร์โปร่ง", "ukulele", "banjo", "mandolin"]) || word(&["ag", "ac", "acgt", "acgtr"]) {
        "ag"
    } else if has(&["guitar solo", "lead guitar", "gtr solo", "lead gtr", "โซโล่"]) {
        "solo"
    } else if has(&["electric", "guitar", "gtr", "กีตาร์"]) || word(&["eg", "egt", "gt"]) {
        "eg"
    } else if has(&["string", "violin", "cello", "viola", "orch", "เครื่องสาย", "ไวโอลิน"]) {
        "strings"
    } else if has(&["horn", "brass", "trumpet", "trombone", "sax", "flute", "เครื่องเป่า", "แซก", "ทรัมเป็ต"]) {
        "brass"
    } else if has(&["choir", "ประสานเสียง"]) {
        "choir"
    } else if has(&["bgv", "backing v", "background v", "harmony", "harmonies", "คอรัส", "alto", "tenor", "soprano"]) || word(&["bv", "bvs", "bvox"]) {
        "bgv"
    } else if has(&["vocal", "vox", "voice", "ร้อง", "นักร้อง"]) || word(&["ld"]) {
        "vox"
    } else if has(&["organ", "ออร์แกน"]) || word(&["b"]) && n.contains("b3") {
        "organ"
    } else if has(&["synth", "arp", "ซินธ์"]) {
        "synth"
    } else if has(&["pad", "แพด"]) {
        "pad"
    } else if has(&["key", "คีย์บอร์ด"]) {
        "keys"
    } else if has(&["riser", "swell", "impact", "effect", "ambien", "เอฟเฟกต์"]) || word(&["fx", "sfx"]) {
        "fx"
    } else if has(&["พิณ", "แคน", "ระนาด", "ขลุ่ย", "โปงลาง", "ซออู้", "ซอด้วง", "phin", "khaen", "ranad", "khlui"]) {
        "folk"
    } else {
        "other"
    }
}

/// Name, drawing, colour and usual bus of a track type, ready to show.
#[derive(Clone)]
pub struct Look {
    pub name: String,
    pub art: Art,
    pub color: Color32,
    pub bus: usize,
}
pub fn look(key: &str, bus: usize, mine: &[MyType], lang: Lang) -> Look {
    if let Some(m) = key.strip_prefix("my:").and_then(|i| i.parse::<u64>().ok()).and_then(|i| mine.iter().find(|m| m.id == i)) {
        return Look { name: m.name.clone(), art: ARTS[m.art as usize % ARTS.len()], color: Color32::from_rgb(m.color[0], m.color[1], m.color[2]), bus: m.bus.min(NBUS - 1) };
    }
    // songs from before there were types, and types that were deleted, go by their bus
    let p = PARTS.iter().find(|p| p.key == key).or_else(|| PARTS.iter().find(|p| p.bus == bus)).unwrap_or(&PARTS[PARTS.len() - 1]);
    Look { name: lang.words(p.name).into(), art: p.art, color: hue(p.bus), bus: p.bus }
}
pub fn look_of(t: &Track, mine: &[MyType], lang: Lang) -> Look {
    look(&t.kind, t.bus, mine, lang)
}
pub fn hue(bus: usize) -> Color32 {
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    match bus {
        B_CLICK => c(0xb4, 0xba, 0xc0),
        B_GUIDE => c(0x5c, 0xbd, 0xd8),
        B_DRUMS => c(0xf2, 0x8a, 0x3c),
        B_PERC => c(0xe9, 0xb0, 0x3a),
        B_LOOPS => c(0xd8, 0xd0, 0x4a),
        5 => c(0x56, 0x8f, 0xf0),
        6 => c(0x42, 0xc0, 0xa4),
        7 => c(0x4d, 0xc8, 0x74),
        8 => c(0xec, 0x5b, 0x5b),
        9 => c(0xc9, 0x8a, 0x5a),
        10 => c(0xa9, 0x7c, 0xec),
        11 => c(0xf0, 0xc2, 0x4e),
        12 => c(0xec, 0x6a, 0xa8),
        13 => c(0x7c, 0x88, 0xf2),
        _ => c(0x9a, 0xa2, 0xaa),
    }
}
/// Colours to choose from for own types.
pub const SWATCHES: [[u8; 3]; 9] = [[0xf2, 0x8a, 0x3c], [0xe9, 0xb0, 0x3a], [0x4d, 0xc8, 0x74], [0x42, 0xc0, 0xa4], [0x5c, 0xbd, 0xd8], [0x56, 0x8f, 0xf0], [0xa9, 0x7c, 0xec], [0xec, 0x6a, 0xa8], [0xec, 0x5b, 0x5b]];

/// A type's drawing on its round, tinted ground.
pub fn badge(p: &Painter, c: Pos2, r: f32, l: &Look) {
    let col = crate::screen::theme::deep(l.color);
    p.circle(c, r, mix(tone(Color32::from_rgb(0x1a, 0x1c, 0x1d)), col, 0.2), stroke(1.0, mix(tone(Color32::from_rgb(0x1a, 0x1c, 0x1d)), col, 0.5)));
    draw(p, l.art, c, r * 0.6, mix(col, crate::screen::theme::strong(), 0.25));
}
/// Line drawings about `r` in radius.
pub fn draw(p: &Painter, a: Art, c: Pos2, r: f32, col: Color32) {
    let s = stroke((r * 0.15).clamp(1.1, 2.0), col);
    let at = |x: f32, y: f32| c + vec2(x, y) * r;
    let l = |v: &[(f32, f32)]| {
        p.add(Shape::line(v.iter().map(|v| at(v.0, v.1)).collect(), s));
    };
    let ring = |v: &[(f32, f32)]| {
        p.add(Shape::closed_line(v.iter().map(|v| at(v.0, v.1)).collect(), s));
    };
    let oval = |x: f32, y: f32, w: f32, h: f32| {
        p.add(Shape::closed_line((0..24).map(|i| { let t = i as f32 / 24.0 * TAU; at(x + w * t.cos(), y + h * t.sin()) }).collect(), s));
    };
    let arc = |x: f32, y: f32, q: f32, a: f32, b: f32| {
        p.add(Shape::line((0..=14).map(|i| { let t = a + (b - a) * i as f32 / 14.0; at(x + q * t.cos(), y + q * t.sin()) }).collect(), s));
    };
    let dot = |x: f32, y: f32, q: f32| {
        p.circle_filled(at(x, y), q * r, col);
    };
    match a {
        Art::Metro => {
            ring(&[(-0.35, -0.9), (0.35, -0.9), (0.75, 0.9), (-0.75, 0.9)]);
            l(&[(0.0, 0.55), (0.6, -0.6)]);
            l(&[(-0.62, 0.45), (0.62, 0.45)]);
        }
        Art::Talk => {
            ring(&[(-0.95, -0.75), (0.95, -0.75), (0.95, 0.4), (0.05, 0.4), (-0.45, 0.9), (-0.45, 0.4), (-0.95, 0.4)]);
            for x in [-0.42, 0.0, 0.42] {
                dot(x, -0.18, 0.11);
            }
        }
        Art::Drum => {
            oval(0.0, -0.25, 0.9, 0.36);
            l(&[(-0.9, -0.25), (-0.9, 0.45)]);
            l(&[(0.9, -0.25), (0.9, 0.45)]);
            p.add(Shape::line((0..=12).map(|i| { let t = PI * i as f32 / 12.0; at(0.9 * t.cos(), 0.45 + 0.36 * t.sin()) }).collect(), s));
            l(&[(-0.1, -0.3), (-0.75, -1.0)]);
            l(&[(0.1, -0.3), (0.75, -1.0)]);
        }
        Art::Shaker => {
            p.circle_stroke(at(0.0, 0.0), r * 0.85, s);
            for i in 0..4 {
                let t = PI / 4.0 + i as f32 * TAU / 4.0;
                dot(0.85 * t.cos(), 0.85 * t.sin(), 0.24);
            }
        }
        Art::Loop => {
            arc(0.0, 0.0, 0.8, -PI * 0.9, -PI * 0.15);
            arc(0.0, 0.0, 0.8, PI * 0.1, PI * 0.85);
            l(&[(0.35, -0.55), (0.78, -0.32), (0.92, -0.8)]);
            l(&[(-0.35, 0.55), (-0.78, 0.32), (-0.92, 0.8)]);
        }
        Art::Bass => {
            oval(-0.42, 0.42, 0.5, 0.45);
            l(&[(-0.08, 0.1), (0.75, -0.75)]);
            l(&[(0.55, -0.95), (0.95, -0.55)]);
            dot(-0.42, 0.42, 0.13);
        }
        Art::Piano => {
            ring(&[(-0.95, -0.65), (0.95, -0.65), (0.95, 0.65), (-0.95, 0.65)]);
            for x in [-0.32, 0.32] {
                l(&[(x, 0.65), (x, -0.1)]);
                p.rect_filled(Rect::from_center_size(at(x, -0.25), vec2(0.3, 0.8) * r), 0.0, col);
            }
        }
        Art::Synth => {
            ring(&[(-1.0, -0.6), (1.0, -0.6), (1.0, 0.6), (-1.0, 0.6)]);
            l(&[(-1.0, -0.05), (1.0, -0.05)]);
            for x in [-0.5, 0.0, 0.5] {
                l(&[(x, -0.05), (x, 0.6)]);
            }
            for x in [-0.65, -0.3, 0.05] {
                dot(x, -0.33, 0.1);
            }
        }
        Art::Pad => {
            for (y, h) in [(-0.45, 0.22), (0.0, 0.22), (0.45, 0.22)] {
                p.add(Shape::line((0..=18).map(|i| { let t = i as f32 / 18.0; at(-0.95 + 1.9 * t, y + h * (t * TAU).sin()) }).collect(), s));
            }
        }
        Art::Guitar => {
            ring(&[(-0.95, 0.1), (-0.55, 0.05), (-0.3, -0.2), (-0.05, 0.05), (0.0, 0.35), (-0.1, 0.85), (-0.5, 0.75), (-0.95, 0.65), (-0.75, 0.4)]);
            l(&[(-0.35, 0.3), (0.7, -0.75)]);
            l(&[(0.5, -0.85), (0.95, -0.95), (0.85, -0.5)]);
        }
        Art::Acoustic => {
            oval(-0.5, 0.5, 0.45, 0.42);
            oval(-0.12, 0.12, 0.3, 0.28);
            l(&[(0.08, -0.1), (0.75, -0.78)]);
            l(&[(0.58, -0.95), (0.95, -0.6)]);
            dot(-0.28, 0.28, 0.13);
        }
        Art::Violin => {
            oval(-0.25, 0.55, 0.42, 0.36);
            oval(-0.25, -0.02, 0.32, 0.28);
            l(&[(-0.25, 0.4), (-0.25, -0.95)]);
            l(&[(0.75, -0.9), (0.4, 0.9)]);
        }
        Art::Horn => {
            l(&[(-0.95, 0.0), (0.35, 0.0), (0.95, -0.55), (0.95, 0.55), (0.35, 0.0)]);
            arc(-0.2, 0.0, 0.36, 0.0, PI);
            for x in [-0.45, -0.2, 0.05] {
                l(&[(x, 0.0), (x, -0.42)]);
            }
        }
        Art::Mic => {
            p.rect_stroke(Rect::from_center_size(at(0.0, -0.4), vec2(0.72, 1.15) * r), r * 0.36, s, StrokeKind::Middle);
            arc(0.0, -0.15, 0.72, 0.0, PI);
            l(&[(0.0, 0.57), (0.0, 0.95)]);
            l(&[(-0.4, 0.95), (0.4, 0.95)]);
        }
        Art::Choir => {
            for (x, y, k) in [(-0.6, -0.15, 0.8f32), (0.6, -0.15, 0.8), (0.0, -0.45, 1.0)] {
                p.circle_stroke(at(x, y), r * 0.28 * k, s);
            }
            arc(0.0, 0.85, 0.62, -PI, 0.0);
            arc(-0.72, 0.85, 0.42, -PI, -PI * 0.42);
            arc(0.72, 0.85, 0.42, -PI * 0.58, 0.0);
        }
        Art::Spark => {
            for (x, y, k) in [(-0.2, 0.15, 0.8f32), (0.65, -0.6, 0.38)] {
                let v: Vec<Pos2> = (0..8).map(|i| { let t = i as f32 * TAU / 8.0; let q = if i % 2 == 0 { k } else { k * 0.3 }; at(x + q * t.cos(), y + q * t.sin()) }).collect();
                p.add(Shape::closed_line(v, s));
            }
        }
        Art::Wave => {
            for (i, h) in [0.25, 0.65, 0.95, 0.5, 0.8, 0.3].into_iter().enumerate() {
                let x = -0.9 + i as f32 * 0.36;
                l(&[(x, -h), (x, h)]);
            }
        }
        Art::Pipes => {
            for (i, h) in [0.95, 0.8, 0.6, 0.4].into_iter().enumerate() {
                let x = -0.6 + i as f32 * 0.4;
                l(&[(x, -0.9), (x, h)]);
            }
            l(&[(-0.85, -0.3), (0.85, -0.3)]);
            l(&[(-0.85, 0.05), (0.85, 0.05)]);
        }
        Art::Note => {
            oval(-0.35, 0.6, 0.36, 0.28);
            l(&[(0.0, 0.55), (0.0, -0.9), (0.65, -0.55), (0.65, -0.1)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_find_their_type() {
        for (n, k) in [
            ("Kick In", "drums"),
            ("01 กลอง", "drums"),
            ("เบส", "bass"),
            ("EG 2", "eg"),
            ("EG2", "eg"),
            ("กีตาร์โปร่ง", "ag"),
            ("BGV1", "bgv"),
            ("Lead Vocal", "vox"),
            ("Synth Bass", "sbass"),
            ("808 Bass", "bass"),
            ("Rhodes", "epiano"),
            ("Bass Drum", "drums"),
            ("Instrumental", "inst"),
            ("Full Mix", "mix"),
            ("พิณ", "folk"),
            ("Bottom", "other"),
            ("Discount", "other"),
            ("Lead Guitar", "solo"),
            ("Hammond Organ", "organ"),
            ("xyz", "other"),
        ] {
            assert_eq!(guess(n), k, "{n}");
        }
    }
    #[test]
    fn old_and_own_types_are_shown() {
        let mine = [MyType { id: 9, name: "Horn stabs".into(), art: 12, color: [1, 2, 3], bus: 11 }];
        assert_eq!(look("my:9", 0, &mine, Lang::En).name, "Horn stabs");
        assert_eq!(look("my:8", 5, &mine, Lang::En).name, "Bass", "a deleted type falls back to the bus");
        assert_eq!(look("", B_DRUMS, &[], Lang::Th).name, "กลองชุด");
        assert!((0..NBUS).all(|b| !look("", b, &[], Lang::Th).name.is_empty()));
    }
}
