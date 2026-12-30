//! What the phones may ask for, over the network as they do it, with the player running.
use super::*;
use serde_json::Value;
use std::sync::atomic::Ordering::Relaxed;

fn with_phone() -> App {
    let (_, mut a) = Hand::new(vec2(1366.0, 900.0));
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40, "ready");
    }
    a.preview("remote");
    a.tick();
    a
}
fn ask(a: &mut App, what: &str) -> String {
    use std::io::{Read, Write};
    let mut c = std::net::TcpStream::connect(("127.0.0.1", a.remote.as_ref().unwrap().port)).unwrap();
    write!(c, "{what} HTTP/1.1\r\nX-Pin: 123456\r\n\r\n").unwrap();
    let mut s = String::new();
    c.read_to_string(&mut s).unwrap();
    a.tick();
    s
}
fn press(a: &mut App, what: &str) {
    assert!(ask(a, &format!("POST /do/{what}")).starts_with("HTTP/1.1 200"));
}
fn state(a: &mut App) -> Value {
    // phones are told a few dozen times a second, not at every look
    std::thread::sleep(Duration::from_millis(35));
    a.tick();
    serde_json::from_str(ask(a, "GET /state").split("\r\n\r\n").nth(1).unwrap()).unwrap()
}
fn until(a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !ok(a) {
        a.tick();
        std::thread::sleep(Duration::from_millis(2));
        assert!(t.elapsed().as_secs() < 10, "{what}: at {}, section {}", a.now(), a.elem());
    }
}
/// A moment in which the player takes what it was told.
fn settle(a: &mut App) {
    for _ in 0..15 {
        a.tick();
        std::thread::sleep(Duration::from_millis(4));
    }
}
fn asked(a: &App) -> (i32, bool) {
    (a.audio.sh.enq.load(Relaxed), a.audio.sh.hurry.load(Relaxed))
}
/// The phone asks before it changes the song of a running show. A press that didn't ask only makes the song wait.
#[test]
fn phone_changes_songs_only_when_asked_twice() {
    let mut a = with_phone();
    let id: Vec<u64> = a.set.songs.iter().map(|s| s.id).collect();
    let v = state(&mut a);
    assert_eq!((v["songs"][1]["id"].as_str().unwrap(), v["songs"][1]["r"].as_bool(), v["pend"].is_null()), (id[1].to_string().as_str(), Some(true), true));
    // standing still it is one press
    ask(&mut a, &format!("POST /do/song:{}", id[1]));
    assert_eq!((a.cur, a.pending), (1, None));
    ask(&mut a, "POST /do/prev");
    assert_eq!((a.cur, a.pending), (0, None));
    // the player that runs here would write over it
    a.audio.sh = std::sync::Arc::new(crate::sound::engine::Shared::new());
    a.audio.sh.playing.store(true, std::sync::atomic::Ordering::Relaxed);
    ask(&mut a, &format!("POST /do/song:{}", id[2]));
    assert_eq!((a.cur, a.pending), (0, Some(2)), "it waits, as on the computer");
    ask(&mut a, "POST /do/next");
    assert_eq!((a.cur, a.pending), (0, Some(1)));
    ask(&mut a, "POST /do/song:12345:yes");
    ask(&mut a, "POST /do/song:x:yes");
    assert_eq!(a.cur, 0, "no such song");
    // told to come, it does so when the section is over; told once more, when the bar is
    assert!(state(&mut a)["going"].is_null());
    for (what, want) in [("yes", 1), ("yes", 1), ("now", 2), ("yes", 2)] {
        ask(&mut a, &format!("POST /do/song:{}:{what}", id[2]));
        assert_eq!((a.cur, a.pending, state(&mut a)["going"].as_u64()), (0, Some(2), Some(want)), "{what}");
    }
    // the song that plays takes it back, and one that is only picked isn't on its way
    ask(&mut a, &format!("POST /do/song:{}", id[0]));
    assert!(a.pending.is_none() && state(&mut a)["going"].is_null());
    ask(&mut a, &format!("POST /do/song:{}:now", id[2]));
    ask(&mut a, &format!("POST /do/song:{}", id[1]));
    assert!(a.pending == Some(1) && state(&mut a)["going"].is_null());
    healthy(&a);
}
/// The same with the player: what the phone is told while the song is on its way, and when it comes.
#[test]
fn a_phone_brings_the_next_song_in() {
    let mut a = with_phone();
    let (one, two) = (a.set.songs[0].clone(), a.set.songs[1].clone());
    let bar = one.tempos[0].bar_secs();
    let e = one.sections.iter().position(|x| x.len() > 3.5 * bar).expect("a long section");
    press(&mut a, "play:1");
    until(&mut a, "plays", |a| a.playing());
    let from = one.section_start(e);
    a.seek(from + 0.2);
    until(&mut a, "there", |a| a.elem() == e && a.now() > from + 0.15);
    press(&mut a, &format!("song:{}:yes", two.id));
    settle(&mut a);
    let v = state(&mut a);
    let bars = (one.sections[e].len() / bar).round() as u64;
    assert_eq!((v["then"]["n"].as_str().unwrap(), v["bars"].as_u64(), v["going"].as_u64()), (two.title.as_str(), Some(bars), Some(1)));
    press(&mut a, &format!("song:{}:now", two.id));
    settle(&mut a);
    let v = state(&mut a);
    assert_eq!((v["bars"].as_u64(), v["going"].as_u64()), (Some(1), Some(2)));
    let (t, mut last) = (Instant::now(), 0.0);
    while a.cur == 0 {
        if a.audio.sh.song.load(Relaxed) == one.id {
            last = a.now();
        }
        a.tick();
        std::thread::sleep(Duration::from_millis(2));
        assert!(t.elapsed().as_secs() < 8);
    }
    assert!((last - from - bar).abs() < 0.1, "{} of {bar}", last - from);
    let v = state(&mut a);
    assert!(v["going"].is_null() && v["pend"].is_null() && v["song"] == 1);
    healthy(&a);
}
/// A tap changes the section when the bar is over, a held one when the section is, and each takes itself back.
#[test]
fn phone_changes_sections_at_the_bar() {
    let mut a = with_phone();
    let s = a.set.songs[0].clone();
    // a section of more than three bars, to have room in it
    let bar = s.tempos[0].bar_secs() / s.ratio();
    let e = s.sections.iter().position(|x| x.len() > 3.5 * s.tempos[0].bar_secs()).expect("a long section");
    let to = if e + 2 < s.sections.len() { e + 2 } else { 0 };
    let from = s.section_start(e);
    a.seek(from);
    until(&mut a, "there", |a| a.elem() == e);
    // standing still, a tap only moves the playhead
    press(&mut a, &format!("sec:{to}:bar:{}", s.id));
    until(&mut a, "moved", |a| a.elem() == to);
    a.seek(from);
    until(&mut a, "back", |a| a.elem() == e);
    press(&mut a, "play:1");
    until(&mut a, "playing", |a| a.playing() && a.now() > from + 0.05);
    for (what, want) in [("bar", (to as i32, true)), ("bar", (-1, false)), ("end", (to as i32, false)), ("bar", (to as i32, true)), ("end", (to as i32, false)), ("end", (-1, false))] {
        press(&mut a, &format!("sec:{to}:{what}:{}", s.id));
        settle(&mut a);
        assert_eq!(asked(&a), want, "after {what}");
    }
    // a press meant for the song before does nothing in this one, and neither do sections that don't exist
    for c in ["sec:1:bar:77", "sec:99:bar", "sec:x:bar", "sec::bar"] {
        press(&mut a, c);
    }
    settle(&mut a);
    assert_eq!((asked(&a), a.elem()), ((-1, false), e));
    a.seek(from + 0.2);
    settle(&mut a);
    press(&mut a, &format!("sec:{to}:bar:{}", s.id));
    settle(&mut a);
    let v = state(&mut a);
    assert_eq!((v["enq"].as_u64(), v["hurry"].as_bool(), v["bars"].as_u64()), (Some(to as u64), Some(true), Some(1)));
    assert_eq!(v["then"]["n"].as_str().unwrap(), s.sections[to].title());
    let mut last = 0.0;
    let t = Instant::now();
    while a.elem() == e {
        last = a.now();
        a.tick();
        std::thread::sleep(Duration::from_millis(2));
        assert!(t.elapsed().as_secs() < 8);
    }
    assert!(a.elem() == to && (last - from - bar * s.ratio()).abs() < 0.08, "left {} s into the section, a bar is {}", last - from, bar * s.ratio());
    healthy(&a);
}
/// What a phone shows is a moment old: each press says what it wants, so one that comes late does no harm.
#[test]
fn late_presses_on_the_phone_do_no_harm() {
    let mut a = with_phone();
    press(&mut a, "play:0");
    settle(&mut a);
    assert!(!a.playing(), "stopping what has stopped doesn't start it");
    press(&mut a, "play:1");
    until(&mut a, "playing", |a| a.playing());
    press(&mut a, "play:1");
    settle(&mut a);
    assert!(a.playing(), "and starting what plays doesn't stop it");
    let looping = |a: &App| a.audio.sh.looping.load(Relaxed);
    for (what, want) in [("loop:0", 0), ("loop:2", 2), ("loop:2", 2), ("loop:1", 1), ("loop:0", 0), ("loop:0", 0), ("loop:9", 2), ("loop:0", 0)] {
        press(&mut a, what);
        settle(&mut a);
        assert_eq!(looping(&a), want, "{what}");
    }
    // on stage a stop is still asked for twice, and the phone is told so
    a.go_on_stage();
    press(&mut a, "play:0");
    settle(&mut a);
    assert!(a.playing() && state(&mut a)["sure"] == "play");
    std::thread::sleep(Duration::from_millis(100));
    press(&mut a, "play:0");
    until(&mut a, "stopped", |a| !a.playing());
    healthy(&a);
}
/// A click among the song's stems goes by the main fader on the phone too.
#[test]
fn phone_leaves_the_songs_own_click_to_the_main_fader() {
    let mut a = with_phone();
    let s = &mut a.set.songs[0];
    s.tracks.insert(0, Track { id: 77, bus: B_CLICK, solo: true, ..s.tracks[0].clone() });
    let v = state(&mut a);
    let shown = v["tracks"].as_array().unwrap();
    assert!(shown.len() == a.set.songs[0].tracks.len() - 1 && shown.iter().all(|t| t["i"] != "77") && v["solo"] == false);
    assert!(v["mix"].as_array().unwrap().iter().any(|m| m["i"] == B_CLICK));
    press(&mut a, "tvol:77:0.1");
    press(&mut a, "tmute:77:1");
    assert!(a.set.songs[0].tracks[0].vol > 0.1 && !a.set.songs[0].tracks[0].mute);
}
/// The one who mixes moves tracks of this song by their id, on stage as well, and sees what sounds.
#[test]
fn phone_mixes_tracks() {
    let mut a = with_phone();
    a.go_on_stage();
    let id: Vec<u64> = a.set.songs[0].tracks.iter().map(|t| t.id).collect();
    let other = a.set.songs[1].clone();
    let v = state(&mut a);
    assert_eq!(v["tracks"].as_array().unwrap().iter().map(|t| t["i"].as_str().unwrap().to_string()).collect::<Vec<_>>(), id.iter().map(u64::to_string).collect::<Vec<_>>());
    press(&mut a, &format!("tvol:{}:0.350", id[1]));
    // twice the same is still muted
    press(&mut a, &format!("tmute:{}:1", id[1]));
    press(&mut a, &format!("tmute:{}:1", id[1]));
    let t = &a.set.songs[0].tracks[1];
    assert_eq!((t.vol, t.mute), (0.35, true));
    press(&mut a, &format!("tmute:{}:0", id[1]));
    press(&mut a, &format!("mute:{B_CLICK}:1"));
    press(&mut a, &format!("mute:{B_CLICK}:1"));
    assert!(!a.set.songs[0].tracks[1].mute && a.bus_mix(B_CLICK).mute);
    press(&mut a, &format!("mute:{B_CLICK}:0"));
    assert!(!a.bus_mix(B_CLICK).mute);
    // too loud is full; nonsense and tracks of another song are passed over
    press(&mut a, &format!("tvol:{}:7", id[0]));
    let before = a.set.songs.clone();
    for c in [format!("tvol:{}:0.1", other.tracks[0].id), format!("tvol:{}:NaN", id[0]), format!("tvol:{}:", id[0]), "tvol:x:0.5".into(), "tmute:1:1".into(), "vol:x:0.2".into(), "mute:999:1".into()] {
        press(&mut a, &c);
    }
    assert!(a.set.songs == before && before[0].tracks[0].vol == 1.0);
    // a track on a muted bus says so, and a solo does as well
    let b = a.set.songs[0].tracks[0].bus;
    a.bus_mix_mut(b).unwrap().mute = true;
    a.bus_mix_mut(B_PAD).unwrap().solo = true;
    let v = state(&mut a);
    assert_eq!((v["tracks"][0]["off"].as_str(), v["solo"].as_bool()), (Some(a.st.bus_names[b].as_str()), Some(true)));
    a.bus_mix_mut(b).unwrap().mute = false;
    a.bus_mix_mut(B_PAD).unwrap().solo = false;
    // the meters move, though the window on the computer isn't drawn at all, and fall back when it is over
    let loud = |v: &Value| v["tracks"].as_array().unwrap().iter().any(|t| t["l"].as_u64().unwrap() > 20) && v["mix"][0]["l"].as_u64().unwrap() > 20;
    assert!(!loud(&state(&mut a)));
    press(&mut a, "play:1");
    let t = Instant::now();
    while !loud(&state(&mut a)) {
        assert!(t.elapsed().as_secs() < 8, "something sounds");
    }
    a.audio.send(crate::sound::engine::Cmd::Stop);
    until(&mut a, "stopped", |a| !a.playing());
    // the sound card is a moment behind, longer on a busy computer
    let t = Instant::now();
    while loud(&state(&mut a)) {
        assert!(t.elapsed().as_secs() < 3, "it falls quiet");
    }
    healthy(&a);
}
/// A click or a pad goes on until it is stopped: no key, press or phone may end its repeat by mistake.
#[test]
fn a_click_goes_on_until_it_is_stopped() {
    let mut a = with_phone();
    let mut s = Song { title: "Free".into(), pad_on: false, voice_guide: false, ..Song::click_pad() };
    s.id = 4242;
    s.bpm = 300.0;
    (s.tempos[0].bpm, s.tempos[0].num) = (300.0, 2);
    s.fit_bare();
    let len = s.sections[0].len();
    assert!(s.endless() && len < 1.7, "four short bars");
    a.set.songs.push(s);
    a.go_song(3);
    until(&mut a, "loaded", |a| a.audio.sh.song.load(Relaxed) == 4242);
    let looping = |a: &App| a.audio.sh.looping.load(Relaxed);
    for playing in [false, true] {
        if playing {
            until(&mut a, "ready", |a| a.due().is_none());
            press(&mut a, "play:1");
            until(&mut a, "playing", |a| a.playing());
        }
        for x in [Action::NextSection, Action::PrevSection, Action::Loop, Action::Infinite, Action::NextSection] {
            a.act(x);
            settle(&mut a);
            assert_eq!((looping(&a), asked(&a).0), (2, -1), "{x:?}");
        }
        a.pick_section(0);
        for c in ["loop:0", "loop:1", "loop", "inf", "sec:0:bar:4242", "sec:0:end:4242", "sec:0"] {
            press(&mut a, c);
            settle(&mut a);
            assert_eq!((looping(&a), asked(&a).0), (2, -1), "{c}");
        }
        assert_eq!(state(&mut a)["endless"], true);
    }
    let t = Instant::now();
    while t.elapsed().as_secs_f64() < len * 1.3 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(a.playing() && a.cur == 3, "past its end it still plays");
    // with a number of bars it ends by itself: it can be repeated, and the arrows still do nothing
    let set = |a: &mut App, bars: u32| {
        a.set.songs[3].click_bars = bars;
        a.set.songs[3].fit_bare();
        settle(a);
    };
    set(&mut a, 400);
    assert_eq!((looping(&a), a.playing()), (0, true), "counted from now on");
    a.act(Action::NextSection);
    settle(&mut a);
    assert_eq!(looping(&a), 0);
    a.act(Action::Loop);
    settle(&mut a);
    assert_eq!(looping(&a), 1);
    assert_eq!(state(&mut a)["endless"], false);
    // and set back while it plays, it goes on again
    set(&mut a, 0);
    assert_eq!((looping(&a), a.playing()), (2, true));
    press(&mut a, "play:0");
    until(&mut a, "stopped", |a| !a.playing());
    // songs with files are as they were
    a.go_song(0);
    let id = a.set.songs[0].id;
    until(&mut a, "loaded", |a| a.audio.sh.song.load(Relaxed) == id);
    a.act(Action::Loop);
    settle(&mut a);
    assert_eq!(looping(&a), 1);
    healthy(&a);
}
#[test]
fn a_phone_cant_start_a_song_while_others_get_ready() {
    let mut a = with_phone();
    a.preview("getting");
    let s = state(&mut a);
    assert_eq!((s["wait"].as_u64(), s["songs"][0]["r"].as_bool(), s["songs"][1]["r"].as_bool()), (Some(2), Some(true), Some(false)));
    a.toast = None;
    press(&mut a, "play:1");
    for _ in 0..30 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!a.playing() && a.toast.is_some());
}
/// In a newer skin the phone is told every colour its page asks for, in any theme, and what lies in the section that plays.
#[test]
fn the_phone_follows_the_skin() {
    let mut a = with_phone();
    assert!(state(&mut a)["look"].is_null(), "the first one has a page of its own");
    let page = ask(&mut a, "GET /");
    // what the page sets by itself
    let own = ["p", "l", "k", "c", "h", "f", "w", "t", "big", "mid", "strip", "then"];
    let asked: std::collections::BTreeSet<&str> = page.split("var(--").skip(1).map(|x| x.split([')', ',']).next().unwrap()).filter(|x| !own.contains(x)).collect();
    assert!(asked.len() > 20, "{asked:?}");
    let s = a.set.songs[0].clone();
    for (skin, theme) in [(1, 0), (1, 5), (1, 9), (2, 0), (2, 3), (2, 5), (2, 11)] {
        (a.st.skin, a.st.theme) = (skin, theme);
        a.seek(s.section_start(3) + 0.6 * s.sections[3].len());
        settle(&mut a);
        let v = state(&mut a);
        let l = &v["look"];
        for k in asked.iter().map(|k| &l["v"][*k]).chain([&l["now"][1], &l["rest"][1], &l["then"][1], &l["nowink"]]).chain(l["cells"].as_array().unwrap()) {
            assert!(k.as_str().is_some_and(|k| k.len() == 7 && k.starts_with('#')), "{k} of {asked:?}");
        }
        assert_eq!((l["k"].as_u64(), l["now"][0].as_str().unwrap(), l["then"][0].as_str().unwrap()), (Some(skin as u64), s.sections[3].title().as_str(), s.sections[4].title().as_str()));
        assert_eq!((l["secs"].as_array().unwrap().len(), v["sections"].as_array().unwrap().len()), (s.sections.len(), s.sections.len()));
        // the names on the keys of the sections can be read
        let col = |v: &serde_json::Value| Color32::from_hex(v.as_str().unwrap()).unwrap();
        for (k, x) in l["secs"].as_array().unwrap().iter().zip(&s.sections) {
            let got = crate::screen::theme::apart(col(&k[0]), col(&k[1]));
            assert!(k.as_array().unwrap().len() == 4 && got >= 4.5, "{} in skin {skin}, theme {theme}: {got:.1}", x.title());
        }
        assert!((l["at"].as_f64().unwrap() - 0.6).abs() < 0.01, "{}", l["at"]);
        let (marks, bars) = (l["marks"].as_array().unwrap(), l["bars"].as_str().unwrap());
        assert!(marks.len() == bars.len() && marks[0] == 0.0 && bars.starts_with("1000100") && marks.windows(2).all(|w| w[0].as_f64() < w[1].as_f64()));
        assert_eq!((l["num"].is_null(), l["wave"].is_null()), (skin == 1, skin == 2));
        assert!(skin == 2 || l["wave"].as_str().unwrap().len() == 600 && l["wave"].as_str().unwrap().contains(|c| c != '0'));
    }
    // without a song there are the colours, and nothing to say
    a.set.songs.clear();
    a.cur = 0;
    let v = state(&mut a);
    assert!(v["look"]["v"]["bg"].is_string() && v["look"]["now"].is_null());
}
