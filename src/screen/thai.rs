//! Puts Thai vowels and tone marks at the right height.
//! The drawing library places letters one by one, so a mark over a bare consonant would float.
//! Many Thai fonts carry ready-made low and left-shifted forms for exactly this.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

/// Set when the font in use has those extra forms.
pub static FORMS: AtomicBool = AtomicBool::new(false);

/// Same number of letters and bytes as before, so text cursors keep working.
pub fn shape(s: &str) -> String {
    if !FORMS.load(Relaxed) || !s.chars().any(|c| ('\u{e01}'..='\u{e5b}').contains(&c)) {
        return s.into();
    }
    place(s)
}
fn place(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let tall = |c: char| matches!(c, 'ป' | 'ฝ' | 'ฟ' | 'ฬ');
    let over = |c: char| matches!(c, '\u{e31}' | '\u{e34}'..='\u{e37}' | '\u{e4d}');
    let under = |c: char| matches!(c, '\u{e38}'..='\u{e3a}');
    let mut out = String::with_capacity(s.len());
    let to = |a: u32, n: u32| char::from_u32(a + n).unwrap_or(' ');
    for i in 0..c.len() {
        let x = c[i];
        // the consonant this mark sits on
        let mut b = i;
        while b > 0 && (over(c[b]) || under(c[b]) || ('\u{e47}'..='\u{e4e}').contains(&c[b])) {
            b -= 1;
        }
        let base = c[b];
        let left = tall(base) && b < i;
        let y = match x {
            '\u{e48}'..='\u{e4c}' => {
                let n = x as u32 - 0xe48;
                let high = c[b..i].iter().any(|v| over(*v)) || c.get(i + 1) == Some(&'\u{e33}');
                match (high, left) {
                    (true, false) => x,
                    (true, true) => to(0xf713, n),
                    (false, true) => to(0xf705, n),
                    (false, false) => to(0xf70a, n),
                }
            }
            '\u{e34}'..='\u{e37}' if left => to(0xf701, x as u32 - 0xe34),
            '\u{e31}' if left => '\u{f710}',
            '\u{e4d}' if left => '\u{f711}',
            '\u{e47}' if left => '\u{f712}',
            '\u{e38}'..='\u{e3a}' if matches!(base, 'ฎ' | 'ฏ') => to(0xf718, x as u32 - 0xe38),
            'ญ' if c.get(i + 1).is_some_and(|v| under(*v)) => '\u{f70f}',
            'ฐ' if c.get(i + 1).is_some_and(|v| under(*v)) => '\u{f700}',
            _ => x,
        };
        out.push(y);
    }
    out
}
/// The letters as anyone else writes them, for what leaves the app: only this font has the others.
pub fn plain(s: &str) -> String {
    let from = |a: char, x: char, to: u32| char::from_u32(to + (x as u32 - a as u32)).unwrap_or(x);
    s.chars().map(|x| match x {
        '\u{f713}'..='\u{f717}' => from('\u{f713}', x, 0xe48),
        '\u{f70a}'..='\u{f70e}' => from('\u{f70a}', x, 0xe48),
        '\u{f705}'..='\u{f709}' => from('\u{f705}', x, 0xe48),
        '\u{f701}'..='\u{f704}' => from('\u{f701}', x, 0xe34),
        '\u{f718}'..='\u{f71a}' => from('\u{f718}', x, 0xe38),
        '\u{f710}' => '\u{e31}',
        '\u{f711}' => '\u{e4d}',
        '\u{f712}' => '\u{e47}',
        '\u{f70f}' => 'ญ',
        '\u{f700}' => 'ฐ',
        _ => x,
    }).collect()
}
/// For the app's own labels: each one is shaped once and kept.
pub fn label(s: &'static str) -> &'static str {
    static KEPT: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);
    if s.is_ascii() {
        return s;
    }
    // a mistake elsewhere must not take all labels along
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    k.get_or_insert_with(HashMap::new).entry(s).or_insert_with(|| Box::leak(shape(s).into_boxed_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_find_their_height() {
        assert_eq!(place("ก่อน"), "ก\u{f70a}อน", "low over a bare consonant");
        assert_eq!(place("ที่"), "ที่", "high over a vowel");
        assert_eq!(place("น้ำ"), "น้ำ", "high before sara am");
        assert_eq!(place("ปี่"), "ป\u{f702}\u{f713}", "left of a tall consonant");
        assert_eq!(place("ฟ้า"), "ฟ\u{f706}า");
        let s = "เซ็ตลิสต์ ปุ่ม Abc";
        assert_eq!((place(s).len(), place(s).chars().count()), (s.len(), s.chars().count()));
    }
    #[test]
    fn what_leaves_the_app_is_written_as_usual() {
        for s in ["ห้องที่เหลือ", "“Box” หลุด เพลงรออยู่ที่ Verse เสียบกลับแล้วกดเล่นต่อได้", "ปี่ ฝั่ง ฟื้น ป่า ป็น ปํ กฎุ ญู ฐุ น้ำ ก์ Abc"] {
            assert!(place(s) != s && plain(&place(s)) == s, "{s}");
        }
    }
}
