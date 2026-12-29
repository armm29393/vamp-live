//! Languages other than Thai and English.
use super::*;
use std::collections::BTreeSet;

/// The views of `App::preview` that show texts, each on an app that has just started.
const VIEWS: [&str; 37] = [
    "setlist", "sections", "fades", "trim", "midi", "auto", "voice", "song", "clicksong", "bustracks", "lists", "newlist", "settings", "outputs", "mapping", "buses", "pad", "clicks", "look", "remote", "storage", "about", "library", "import", "newtype",
    "addto", "bare", "bench", "benched-look", "check", "metro", "plugged", "stage", "nocount", "six", "order", "solo",
];
fn ready(size: Vec2) -> (Hand, App) {
    let (h, mut a) = Hand::new(size);
    let start = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed().as_secs() < 40, "practice songs load");
    }
    (h, a)
}
/// Every text goes through the language: in one where all of them look different, no English is left.
fn nothing_in_english(size: Vec2) {
    let all: BTreeSet<String> = serde_json::from_str::<serde_json::Value>(TEMPLATE).unwrap()["texts"].as_object().unwrap().keys().map(|k| k.split("||").next().unwrap().to_string()).filter(|k| !k.contains('{')).collect();
    // names stay as they are in every language, and so does what the practice songs have in them: a track and a spoken word
    let names: BTreeSet<&str> = BUSES.iter().map(|b| b.0).chain(KINDS.iter().map(|k| k.title())).chain(CLICK_SOUNDS).chain(PAD_SOUNDS).chain(["English", "Loop", "Build"]).collect();
    let look = |views: &[&str]| {
        let mut left = BTreeSet::new();
        for v in views {
            let (mut h, mut a) = ready(size);
            a.preview(v);
            a.st.lang = Lang::More(Pack::long());
            left.extend(h.see(&mut a).into_iter().filter(|t| all.contains(&t.0) && !names.contains(t.0.as_str())).map(|t| format!("{v}: {}", t.0)));
        }
        left
    };
    let left: BTreeSet<String> = std::thread::scope(|s| {
        let l: Vec<_> = VIEWS.chunks(VIEWS.len().div_ceil(3)).map(|v| s.spawn(|| look(v))).collect();
        l.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(left.is_empty(), "{left:#?}");
}
#[test]
fn nothing_in_english_wide() {
    nothing_in_english(vec2(1366.0, 900.0));
}
#[test]
fn nothing_in_english_small() {
    nothing_in_english(vec2(1060.0, 640.0));
}
/// A translator's own file: chosen in the settings, read again when it is saved, and explained when it is broken.
#[test]
fn a_translation_follows_its_file() {
    let d = std::env::temp_dir().join(format!("livestems-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (mut h, mut a) = ready(vec2(1366.0, 900.0));
    a.langs.dir = Some(d.clone());
    a.translate();
    assert!(d.join("template.json").exists() && d.join("README.md").exists());
    let write = |t: &str| std::fs::write(d.join("es.json"), t).unwrap();
    let sees = |h: &mut Hand, a: &mut App, what: &str| {
        // the folder is looked at once a second
        std::thread::sleep(Duration::from_millis(1050));
        let all = h.see(a);
        assert!(all.iter().any(|t| t.0.contains(what)), "{what} in {:?}", all.iter().map(|t| &t.0).collect::<Vec<_>>());
    };
    write(r#"{ "language": "Español", "translators": ["Ana"], "texts": { "Settings": "Ajustes" } }"#);
    a.preview("settings");
    sees(&mut h, &mut a, "Español");
    h.press(&mut a, "Español");
    assert_eq!(a.st.lang.code(), "es");
    sees(&mut h, &mut a, "Ajustes");
    write(r#"{ "language": "Español", "translators": ["Ana"], "texts": { "Settings": "Configuración" } }"#);
    sees(&mut h, &mut a, "Configuración");
    // half a file: what was there stays, and the page says which file it is
    write(r#"{ "language": "Español", "texts": { "Settings": "#);
    sees(&mut h, &mut a, "es.json");
    sees(&mut h, &mut a, "Configuración");
    // what a translator has written is never written over
    a.translate();
    assert!(std::fs::read_to_string(d.join("es.json")).unwrap().ends_with("\"Settings\": "));
    std::fs::remove_dir_all(&d).unwrap();
}
