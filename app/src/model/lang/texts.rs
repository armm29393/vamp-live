//! Finds every text in the source, keeps the files in `lang/` in step with it, and checks what translators wrote.
//! `LIVESTEMS_TEXTS=write cargo test texts` writes them again.
use super::*;
use std::path::PathBuf;

/// The one way to put it right, wherever something is out of step.
const HOW: &str = "run: LIVESTEMS_TEXTS=write cargo test texts";

/// Any text shown while a test runs has to be one that can be translated.
pub fn listed(en: &str) {
    // a list that is just being written can't be asked
    assert!(known().contains_key(en) || std::env::var_os("LIVESTEMS_TEXTS").is_some(), "“{en}” isn't in lang/template.json; {HOW}");
}

struct Found {
    en: String,
    /// goes by a number
    counts: bool,
    at: String,
}
/// A text in quotes at the start of `s`, and what comes after it.
fn quoted(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    let q = s.chars().next().filter(|q| matches!(q, '"' | '\''))?;
    let (mut out, mut c) = (String::new(), s.char_indices().skip(1));
    while let Some((i, x)) = c.next() {
        match x {
            '\\' => match c.next()?.1 {
                'n' => out.push('\n'),
                x @ ('"' | '\'' | '\\') => out.push(x),
                x => panic!("\\{x} in a text to be translated: {out}"),
            },
            x if x == q => return Some((out, &s[i + 1..])),
            x => out.push(x),
        }
    }
    None
}
fn after<'a>(s: &'a str, sign: char) -> Option<&'a str> {
    s.trim_start().strip_prefix(sign)
}
/// Two texts with a comma between, and a third after a bar: (English, does it go by a number)
fn pair(s: &str) -> Option<(String, bool)> {
    let (_, s) = quoted(s)?;
    let (en, s) = quoted(after(s, ',')?)?;
    match after(s, '|') {
        Some(s) => Some((quoted(s)?.0, true)),
        None => Some((en, false)),
    }
}
fn scan(name: &str, src: &str, l: &mut Vec<Found>) {
    // tests in the middle of a file go too, but their lines still count
    let mut whole = src.to_string();
    while let Some(i) = whole.find("#[cfg(test)]\nmod tests {") {
        let end = whole[i..].find("\n}\n").map_or(whole.len(), |e| i + e + 3);
        whole.replace_range(i..end, &"\n".repeat(whole[i..end].matches('\n').count()));
    }
    let src = whole.as_str();
    let forms: &[&str] = if name.ends_with(".html") { &["T("] } else { &[".t(", " t!(", "(t!(", "[t!(", "msg!(", "Words(", "Words::same("] };
    let mut at: Vec<(usize, &str)> = forms.iter().flat_map(|f| src.match_indices(f).map(|(i, _)| (i, *f))).collect();
    at.sort();
    for (i, f) in at {
        let start = src[..i].rfind('\n').map_or(0, |i| i + 1);
        let (line, rest) = (src[..i].matches('\n').count() + 1, &src[i + f.len()..]);
        // told about in a comment, or part of a longer name
        if src[start..].trim_start().starts_with("//") || f == "T(" && src[..i].ends_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        let at = format!("{name}:{line}");
        let found = if f == "Words::same(" { quoted(rest).map(|q| (q.0, false)) } else { pair(rest) };
        match found {
            Some((en, counts)) => {
                assert!(!en.trim().is_empty(), "{at}: no English");
                l.push(Found { en, counts, at });
            }
            // the player has a t() of its own, and what these are made of takes what it is given
            None if rest.starts_with([')', '$']) || rest.starts_with("th, en)") || f == "Words(" => {}
            None => panic!("{at}: only two plain texts can be found and translated here. See msg! and Words"),
        }
    }
}
fn sources(d: &std::path::Path, l: &mut Vec<PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    for p in all {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "monkey") {
                sources(&p, l);
            }
        } else if p.extension().is_some_and(|e| e == "rs" || e == "html") && !p.ends_with("tests.rs") && !p.ends_with("lang/texts.rs") && !p.ends_with("model/lang.rs") {
            l.push(p);
        }
    }
}
/// Every text once, in the order of the source.
fn all() -> Vec<Found> {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let (mut files, mut l) = (vec![], vec![]);
    sources(&here.join("src"), &mut files);
    for p in files {
        scan(&p.strip_prefix(&here).unwrap().to_string_lossy(), &std::fs::read_to_string(&p).unwrap(), &mut l);
    }
    let mut once: Vec<Found> = vec![];
    for f in l {
        match once.iter().find(|o| o.en == f.en) {
            Some(o) => assert_eq!(o.counts, f.counts, "“{}” goes by a number at one of {} and {} only", f.en, o.at, f.at),
            None => once.push(f),
        }
    }
    once
}
/// The kinds of number a language has, "other" last.
fn forms(code: &str) -> Vec<&'static str> {
    ["one", "two", "few", "many", "other"].into_iter().filter(|f| *f == "other" || (0..200).any(|n| form(code, n) == *f)).collect()
}
/// A file as people get to see it: every text on a line of its own, in the order of the source, with "" for what is missing.
/// Translations nobody asks for any more are kept at the end, as their text may only have been put another way.
fn written(code: &str, f: &File, all: &[Found]) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    let empty = |t: &Text| match t {
        Text::One(s) => s.is_empty(),
        Text::Forms(m) => m.values().all(|s| s.is_empty()),
    };
    let one = |en: &str, t: Option<&Text>, counts: bool| {
        let v = match (t, counts) {
            (Some(Text::One(s)), _) if !s.is_empty() || !counts => q(s),
            (_, true) => {
                let get = |k: &str| match t { Some(Text::Forms(m)) => m.get(k).map_or("", |s| s), _ => "" };
                format!("{{ {} }}", forms(code).iter().map(|k| format!("{}: {}", q(k), q(get(k)))).collect::<Vec<_>>().join(", "))
            }
            (Some(Text::Forms(m)), _) => serde_json::to_string(m).unwrap(),
            _ => q(""),
        };
        format!("    {}: {v}", q(en))
    };
    let list = |l: Vec<String>| if l.is_empty() { "{}".to_string() } else { format!("{{\n{}\n  }}", l.join(",\n")) };
    let texts = list(all.iter().map(|x| one(&x.en, f.texts.get(&x.en), x.counts)).collect());
    let gone = f.texts.iter().chain(&f.unused).filter(|(k, t)| !empty(t) && !all.iter().any(|x| x.en == **k)).map(|(k, t)| one(k, Some(t), false)).collect::<Vec<_>>();
    let gone = if gone.is_empty() { String::new() } else { format!(",\n  \"unused\": {}", list(gone)) };
    format!("{{\n  \"language\": {},\n  \"translators\": {},\n  \"texts\": {texts}{gone}\n}}\n", q(&f.language), serde_json::to_string(&f.translators).unwrap())
}

#[test]
fn every_file_has_every_text() {
    let (all, write) = (all(), std::env::var("LIVESTEMS_TEXTS").is_ok_and(|v| v == "write"));
    assert!(all.len() > 600, "only {} texts found", all.len());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lang");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    for p in files {
        let code = p.file_stem().unwrap().to_string_lossy().to_string();
        let now = std::fs::read_to_string(&p).unwrap();
        let mut f: File = serde_json::from_str(&now).unwrap_or_else(|e| panic!("lang/{code}.json: {e}"));
        if code == "template" {
            f = File { language: String::new(), translators: vec![], texts: BTreeMap::new(), unused: BTreeMap::new() };
        }
        let want = written(&code, &f, &all);
        if write && now != want {
            std::fs::write(&p, want).unwrap();
        } else if code == "template" {
            assert!(now == want, "the texts in the source have changed; {HOW}");
        } else {
            // half a translation is welcome, and so is any order: only what can't be used is turned down
            let old: Vec<_> = f.texts.keys().filter(|k| !all.iter().any(|x| x.en == **k)).collect();
            assert!(old.is_empty(), "lang/{code}.json has texts that aren't in the app: {old:?}; {HOW}");
        }
    }
}
#[test]
fn every_language_can_be_used() {
    for (code, json) in OURS {
        let (p, wrong) = Pack::read(code, json).unwrap_or_else(|e| panic!("lang/{code}.json: {e}"));
        assert!(wrong.is_empty(), "lang/{code}.json: {wrong:#?}");
        assert!(p.name != p.code, "lang/{code}.json: “language” should be the language's own name for itself");
        println!("{code}: {}%", p.done());
    }
}
#[test]
fn a_file_becomes_a_language() {
    let json = r#"{ "language": "Русский", "texts": {
        "Settings": "Настройки", "Fade out": "", "Import {n} songs": { "one": "{n} песня", "few": "{n} песни", "many": "{n} песен", "other": "" },
        "New device: {name}": "Новое устройство", "Again||the same section once more": "Ещё раз||once more" } }"#;
    // some editors on Windows put a mark in front
    let (p, wrong) = Pack::read("ru", &format!("\u{feff}{json}")).unwrap();
    assert!(wrong.len() == 1 && wrong[0].contains("{name}"), "one that lost its name: {wrong:?}");
    assert_eq!((p.name.as_str(), p.done()), ("Русский", 0), "a few texts of many are not yet one percent");
    let l = Lang::More(Box::leak(Box::new(p)));
    assert_eq!((l.t("ตั้งค่า", "Settings"), l.t("เฟดออก", "Fade out"), l.t("วนท่อนนี้อีก", "Again||the same section once more")), ("Настройки", "Fade out", "Ещё раз"));
    assert_eq!(Lang::En.t("วนท่อนนี้อีก", "Again||the same section once more"), "Again");
    let songs = |l: Lang, n: usize| l.tell(&msg!("นำเข้า {n} เพลง", "Import {n} song" | "Import {n} songs"; n));
    assert_eq!([1, 3, 5, 11, 22].map(|n| songs(l, n)), ["1 песня", "3 песни", "5 песен", "11 песен", "22 песни"]);
    assert_eq!([1, 2].map(|n| songs(Lang::En, n)), ["Import 1 song", "Import 2 songs"]);
    // the letters are the font's own once a window has been drawn, as other tests here do
    assert_eq!(crate::screen::thai::plain(&songs(Lang::Th, 2)), "นำเข้า 2 เพลง");
    // a name with braces in it is only a name
    let new = |l: Lang| l.tell(&msg!("พบอุปกรณ์ใหม่: {name}", "New device: {name}", name = "{n} {name"));
    assert_eq!([new(Lang::En), new(l)], ["New device: {n} {name"; 2], "English, as the translation can't be used");
    assert_eq!(fill("a { b", &[]), "a { b");
    // and what can't be a language
    assert!(Pack::read("ru", "{ \"language\": \"x\",\n \"texts\": { \"a\" \"b\" } }").err().unwrap().contains("line 2"), "says where");
    assert!(Pack::read("my language", "{}").is_err() && Pack::read("en", json).is_err() && Pack::read("pt-BR", json).is_ok());
}
#[test]
fn a_new_computer_begins_in_its_own_language() {
    let pack = |code: &str, share: usize| {
        let l: Vec<&String> = known().keys().collect();
        let texts = l[..l.len() * share / 100].iter().map(|k| (k.to_string(), Text::One("x".into()))).collect();
        Lang::More(Box::leak(Box::new(Pack::new(code, code.into(), vec![], texts))))
    };
    let all = [Lang::En, Lang::Th, pack("es", 100), pack("fr", 30), pack("pt", 100), pack("pt-BR", 90), pack("zh-Hans", 100)];
    let code = |read: &[&str], country: &str| Lang::suits(&all, &read.iter().map(|l| l.to_string()).collect::<Vec<_>>(), country).code();
    for (read, country, want) in [
        // Thai, wherever that is, and a computer in Thailand that was left in English
        (&["th-TH", "en-US"][..], "TH", "th"),
        (&["th"], "US", "th"),
        (&["en-TH", "th-TH"], "TH", "th"),
        (&["en-US"], "TH", "th"),
        (&[], "TH", "th"),
        // English elsewhere, and for whoever reads something in Thailand that the app hasn't got
        (&["en-US", "th-TH"], "US", "en"),
        (&["ja-JP", "en-US", "th-TH"], "TH", "en"),
        (&["ja-JP"], "JP", "en"),
        (&[], "", "en"),
        // a language out of a file goes by the list alone, and a half-done one isn't chosen for anybody
        (&["es-419", "en-US"], "MX", "es"),
        (&["es-ES"], "TH", "es"),
        (&["fr-FR", "es-ES"], "FR", "es"),
        (&["PT-br"], "BR", "pt-BR"),
        (&["pt-PT"], "PT", "pt"),
        (&["zh-Hans-CN"], "CN", "zh-Hans"),
        (&["est-EE", "zh-Hant-TW", "ภาษาไทย"], "EE", "en"),
    ] {
        assert_eq!(code(read, country), want, "{read:?} in {country:?}");
    }
}
#[test]
fn saved_as_before() {
    let s = |l: Lang| serde_json::to_string(&l).unwrap();
    assert_eq!([s(Lang::Th), s(Lang::En), s(Lang::of("eo"))], ["\"Th\"", "\"En\"", "\"eo\""]);
    let r = |t: &str| serde_json::from_str::<Lang>(t).unwrap();
    assert!(r("\"Th\"") == Lang::Th && r("\"En\"") == Lang::En);
    // its file is gone: English shows, and the choice is still there tomorrow
    assert_eq!((r("\"eo\"").t("ตั้งค่า", "Settings"), r("\"eo\"").code()), ("Settings", "eo"));
}
