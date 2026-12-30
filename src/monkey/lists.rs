//! A new setlist, put together and opened on the real screen.
use super::*;
use crate::library::stems::Entry;
use crate::model::day;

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
/// The practice songs as a library. What is on the disk belongs to all tests.
fn library(a: &mut App) {
    let start = Instant::now();
    while a.busy.contains(&"library") || start.elapsed().as_millis() < 60 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    a.lib = a.set.songs.iter().enumerate().map(|(k, s)| Entry { song: Song { lib: k as u64 + 1, ..s.clone() }, bytes: 0, missing: false }).collect();
}
fn titles(s: &Setlist) -> Vec<&str> {
    s.songs.iter().map(|s| s.title.as_str()).collect()
}
/// The song in one of the two lists: the last text with this title that is in that half of the page.
fn song(h: &mut Hand, a: &mut App, title: &str, right: bool) -> Pos2 {
    let half = h.size.x / 2.0 - 16.0;
    let l = h.see(a);
    l.iter().rev().find(|t| t.0 == title && (t.1.left() > half) == right && t.1.top() > 200.0).unwrap_or_else(|| panic!("{title} on the {}", if right { "right" } else { "left" })).1.center()
}
fn typing(h: &mut Hand, a: &mut App, s: &str) {
    h.frame(a, vec![egui::Event::Text(s.into())]);
}
/// Name, day, songs and their order on one page, and one press opens it.
#[test]
fn a_new_setlist_is_made_on_one_page() {
    for (size, skin) in [(vec2(1366.0, 900.0), 0), (vec2(1060.0, 640.0), 0), (vec2(1366.0, 900.0), 1), (vec2(1060.0, 640.0), 2)] {
        let (mut h, mut a) = ready(size);
        a.st.skin = skin;
        let before = a.set.clone();
        // the name of the setlist leads there, in every skin
        h.press(&mut a, "Practice set");
        h.press(&mut a, "+ New setlist…");
        library(&mut a);
        // the keyboard is at the name already, and a space there starts no song
        h.see(&mut a);
        typing(&mut h, &mut a, "Early service");
        h.frame(&mut a, vec![egui::Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }, egui::Event::Text(" ".into())]);
        assert!(!a.playing() && a.new_list.as_ref().unwrap().set.title == "Early service ");
        let sunday = day::sunday(crate::system::today());
        h.press(&mut a, &Lang::En.day(sunday, false));
        for t in ["Open Road", "First Light", "Slow River"] {
            let at = song(&mut h, &mut a, t, false);
            h.press_at(&mut a, at);
        }
        let new = |a: &App| a.new_list.as_ref().unwrap().set.clone();
        assert_eq!((titles(&new(&a)), new(&a).date), (vec!["Open Road", "First Light", "Slow River"], day::date(sunday)));
        // pressed again, one goes
        let at = song(&mut h, &mut a, "First Light", false);
        h.press_at(&mut a, at);
        assert_eq!(titles(&new(&a)), ["Open Road", "Slow River"]);
        h.press_at(&mut a, at);
        // the last one is dragged to the top
        let (from, to) = (song(&mut h, &mut a, "First Light", true), song(&mut h, &mut a, "Open Road", true));
        let b = |pos, pressed| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        h.frame(&mut a, vec![egui::Event::PointerMoved(from)]);
        h.frame(&mut a, b(from, true));
        for k in 1..=8 {
            h.frame(&mut a, vec![egui::Event::PointerMoved(from.lerp(to, k as f32 / 8.0))]);
        }
        h.frame(&mut a, b(to, false));
        assert_eq!(titles(&new(&a)), ["First Light", "Open Road", "Slow River"]);
        assert!(a.set == before, "the open one is left alone until then");
        h.press(&mut a, "Create setlist");
        assert!(a.new_list.is_none() && a.set.id != before.id);
        assert_eq!((a.set.title.as_str(), titles(&a.set)), ("Early service ", vec!["First Light", "Open Road", "Slow River"]));
        assert!(a.set.songs.iter().all(|s| before.songs.iter().all(|o| o.id != s.id)), "songs of its own");
        healthy(&a);
    }
}
/// Last week's songs for another day: they stay as they were set, and the setlist is called after its day.
#[test]
fn a_copy_keeps_the_songs_as_they_are() {
    let (mut h, mut a) = ready(vec2(1366.0, 900.0));
    a.set.songs[1].key = 9;
    a.set.songs[1].tracks[0].vol = 0.31;
    let before = a.set.clone();
    h.press(&mut a, "Practice set");
    h.press(&mut a, "Copy this setlist…");
    assert_eq!(a.new_list.as_ref().unwrap().set.songs.len(), 3);
    let day = day::sunday(crate::system::today()) + 7;
    h.press(&mut a, &Lang::En.day(day, false));
    h.press(&mut a, "Create setlist");
    assert_eq!((&a.set.title, &a.set.date), (&Lang::En.day(day, true), &day::date(day)));
    let bare = |s: &Setlist| s.songs.iter().map(|s| Song { id: 0, ..s.clone() }).collect::<Vec<_>>();
    assert!(bare(&a.set) == bare(&before) && a.set.id != before.id);
    // without a day it is told apart from the one it came from
    a.new_list(Some(before));
    h.press(&mut a, "Create setlist");
    assert_eq!(a.set.title, "Practice set 2");
    // in Thai the name is written in letters every program knows
    a.st.lang = Lang::Th;
    a.new_list(None);
    a.new_list.as_mut().unwrap().set.date = "2027-01-03".into();
    let make = a.t("สร้างเซ็ตลิสต์", "Create setlist");
    h.press(&mut a, make);
    assert_eq!((a.set.title.as_str(), a.set.songs.len()), ("อา. 3 ม.ค. 2027", 0));
    healthy(&a);
}
/// A song that plays goes on whatever is pressed there: nothing opens before it has stopped.
#[test]
fn a_new_setlist_never_stops_a_song() {
    let (mut h, mut a) = ready(vec2(1366.0, 900.0));
    let start = Instant::now();
    while a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed().as_secs() < 40, "the songs get ready");
    }
    a.act(Action::PlayPause);
    let id = a.set.id;
    h.press(&mut a, "Practice set");
    assert!(a.playing());
    h.press(&mut a, "+ New setlist…");
    h.press(&mut a, "Create setlist");
    assert!(a.playing() && a.set.id == id && a.new_list.is_some(), "it waits with what was chosen");
    a.act(Action::PlayPause);
    let start = Instant::now();
    while a.playing() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed().as_secs() < 5, "it stops");
    }
    h.press(&mut a, "Create setlist");
    assert!(!a.playing() && a.set.id != id && a.new_list.is_none());
}
/// The same with a disk under it. Needs a data folder of its own: LIVESTEMS_DATA=<empty folder> cargo test setlists_on_the_disk -- --ignored
#[test]
#[ignore]
fn setlists_on_the_disk() {
    let st = Settings { device: Some("-".into()), skin: 0, ..Default::default() };
    let mut h = Hand::of(vec2(1366.0, 900.0));
    let mut a = App::new(false, Some(st));
    let saved = |id: u64| load_json::<Setlist>(&App::list_path(id));
    let on_disk = |what: &str| std::fs::read_dir(data_dir().join(what)).into_iter().flatten().count();
    // an empty folder is a new computer, where the person is asked first, and only once. Whoever knows the app has an empty setlist
    h.press(&mut a, "Skip, I've used it before");
    let start = Instant::now();
    while start.elapsed().as_millis() < 1500 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let blank = a.set.clone();
    assert!(blank.title == "New setlist" && blank.songs.is_empty() && saved(blank.id) == Some(blank.clone()));
    assert_eq!(["setlists", "practice songs", "cache"].map(on_disk), [1, 0, 0], "nothing is made that nobody asked for");
    assert!(!a.can_undo(), "there is nothing before the first setlist");
    drop(a);
    let mut a = App::new(false, None);
    assert!(a.set == blank && !a.hello && a.busy.is_empty(), "and it is still there after the next start");
    // the practice songs, when they are asked for, go into it
    a.make_demo();
    let start = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed().as_secs() < 40, "practice songs load");
    }
    a.autosave(true);
    assert!(a.set.id == blank.id && on_disk("setlists") == 1);
    a.set.songs[0].tracks[0].vol = 0.42;
    let first = a.set.clone();
    // the change from a moment ago is written before another one opens
    h.press(&mut a, "Practice set");
    h.press(&mut a, "+ New setlist…");
    h.see(&mut a);
    typing(&mut h, &mut a, "Second");
    h.press(&mut a, "Create setlist");
    let second = a.set.id;
    assert!(saved(first.id).unwrap() == first && saved(second).is_some_and(|s| s.title == "Second" && s.songs.is_empty()));
    // and back, straight from the menu
    h.press(&mut a, "Second");
    h.press(&mut a, "Practice set");
    assert!(a.set == first);
    // the other one is copied, and then deleted, in the window with all of them
    let more = |h: &mut Hand, a: &mut App, what: &str| {
        h.press(a, "Practice set");
        h.press(a, "All setlists…");
        let r = h.see(a).into_iter().rev().find(|t| t.0 == "Second").unwrap().1;
        let right = h.ctx.memory(|m| m.area_rect(Id::new("lists"))).unwrap().right();
        h.press_at(a, pos2(right - 50.0, r.center().y + 7.0));
        h.press(a, what);
    };
    more(&mut h, &mut a, "Copy…");
    assert_eq!(a.new_list.take().map(|n| n.set.songs.len()), Some(0));
    more(&mut h, &mut a, "Delete…");
    h.press(&mut a, "Yes");
    assert!(saved(second).is_none() && a.set == first && a.lists.len() == 1);
    a.autosave(true);
    drop(a);
    let b = App::new(false, None);
    assert!(b.set == first && !b.hello, "the next start opens what was open");
    drop(b);
    // whoever has settings but no setlist that can be read has used the app before: nothing is asked, and no practice songs come
    std::fs::write(App::list_path(first.id), "{ half").unwrap();
    let b = App::new(false, None);
    assert!(!b.hello && b.busy.is_empty() && b.is_blank() && b.set.id != first.id && b.toast.is_some());
}
