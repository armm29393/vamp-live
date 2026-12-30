//! The first start: what a new person is asked, and the tour of the main screen.
use super::trim::ready;
use super::*;
use crate::screen::theme::{self, THEMES};
use crate::screen::tour::{lit, Spot};
use std::sync::atomic::Ordering::Relaxed;

const SIZES: [Vec2; 2] = [vec2(1366.0, 900.0), vec2(1060.0, 640.0)];

/// Every skin at both sizes, with the practice songs ready.
fn each(f: impl Fn(&mut Hand, &mut App) + Sync) {
    std::thread::scope(|t| {
        for (skin, size) in (0..3).flat_map(|k| SIZES.map(|s| (k, s))) {
            let f = &f;
            t.spawn(move || {
                let (mut h, mut a) = Hand::new(size);
                (a.st.skin, a.mix) = (skin, if skin == 0 { MixView::Tracks } else { MixView::Buses });
                ready(&mut a);
                h.see(&mut a);
                f(&mut h, &mut a);
                healthy(&a);
            });
        }
    });
}
fn key(h: &mut Hand, a: &mut App, key: Key) {
    h.frame(a, vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    h.see(a);
}
fn until(h: &mut Hand, a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
    let since = Instant::now();
    while !ok(a) {
        h.see(a);
        std::thread::sleep(Duration::from_millis(5));
        assert!(since.elapsed().as_secs() < 20, "{what} in skin {} at {:?}", a.st.skin, h.size);
    }
}
fn place(h: &Hand, id: Id) -> Rect {
    h.ctx.read_response(id).map(|r| r.interact_rect).unwrap_or_else(|| panic!("{id:?} at {:?}", h.size))
}
/// Is this whole on the screen, wherever it is written?
fn sees(h: &mut Hand, a: &mut App, what: &str) -> bool {
    let screen = Rect::from_min_size(Pos2::ZERO, h.size);
    let what = crate::screen::thai::shape(what);
    h.see(a).iter().any(|x| x.0 == what && x.2.contains_rect(x.1) && screen.contains_rect(x.1))
}

#[test]
fn a_new_person_is_asked_first() {
    each(|h, a| {
        a.hello = true;
        for w in ["Before you start", "Language / ภาษา", "English", "Same as the computer", "Dark", "Light", "Show me around", "Skip, I've used it before"] {
            assert!(sees(h, a, w), "{w} at {:?}", h.size);
        }
        // the show waits: neither its keys on the screen nor those of the keyboard do anything
        let play = lit(&h.ctx, &[Spot::Play])[0].center();
        h.press_at(a, play);
        key(h, a, Key::Space);
        key(h, a, Key::I);
        std::thread::sleep(Duration::from_millis(60));
        h.see(a);
        assert!(a.hello && !a.playing() && a.audio.sh.looping.load(Relaxed) == 0);
        // what is chosen shows at once, and nothing happens to a setlist that is there already, as when only the settings were lost
        let set = a.set.clone();
        h.press(a, "English");
        assert!(sees(h, a, "ไทย"), "the menu is open, over the window");
        key(h, a, Key::Escape);
        assert!(a.hello && !sees(h, a, "ไทย"), "Escape shuts the menu and leaves the window");
        h.choose(a, "English", "ไทย");
        assert!(a.st.lang == Lang::Th && sees(h, a, "ก่อนเริ่มใช้") && !sees(h, a, "English"));
        h.choose(a, "ไทย", "English");
        assert_eq!(a.st.lang, Lang::En);
        for (name, tone) in [("Light", Tone::Light), ("Dark", Tone::Dark), ("Same as the computer", Tone::Auto)] {
            h.press(a, name);
            h.see(a);
            assert_eq!(a.st.tone, tone);
            assert_eq!(theme::light(), tone == Tone::Light, "{name}");
        }
        assert!(a.hello && !a.st.greeted, "it stays until it is answered");
        h.press(a, "Skip, I've used it before");
        assert!(!a.hello && a.st.greeted && a.tour.is_none());
        assert!(!sees(h, a, "Before you start") && a.set == set);
        // the menu is opened with the keyboard: this Enter is not an answer
        (a.hello, a.st.greeted) = (true, false);
        h.see(a);
        key(h, a, Key::Tab);
        key(h, a, Key::Enter);
        assert!(a.hello && a.tour.is_none() && sees(h, a, "ไทย"), "the menu is open at {:?}", h.size);
        key(h, a, Key::ArrowDown);
        key(h, a, Key::Escape);
        assert!(a.hello && !sees(h, a, "ไทย"));
        // the same with the keyboard, and the other answer
        key(h, a, Key::Escape);
        assert!(!a.hello && a.st.greeted && a.tour.is_none());
        a.hello = true;
        key(h, a, Key::Enter);
        assert!(!a.hello && a.tour.is_some());
        (a.hello, a.tour) = (true, None);
        h.press(a, "Show me around");
        assert!(!a.hello && a.st.greeted && a.tour.is_some());
        // songs are dropped in right away: that person needs no words
        (a.hello, a.tour) = (true, None);
        let file = egui::DroppedFile { path: Some("/nobody/has/this.wav".into()), ..Default::default() };
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)), time: Some(h.time + 0.05), dropped_files: vec![file], focused: true, ..Default::default() };
        drop(h.ctx.run(raw, |ctx| a.screen(ctx)));
        assert!(!a.hello && a.st.greeted && a.tour.is_none());
        until(h, a, "the file is given up", |a| a.reading.is_none() && a.busy.is_empty());
    });
}
/// Whoever knows the app begins with an empty setlist. The songs to practise on come with the tour, and into the same one.
#[test]
fn practice_songs_come_with_the_tour_alone() {
    const DROP: &str = "Drop audio files or song folders here";
    each(|h, a| {
        a.open_list(a.blank_list());
        let id = a.set.id;
        a.hello = true;
        for (now, l, name) in [("English", "ไทย", "เซ็ตลิสต์ใหม่"), ("ไทย", "English", "New setlist")] {
            h.choose(a, now, l);
            assert_eq!((a.set.id, a.set.title.as_str()), (id, name), "it is called so in the language that is chosen");
        }
        // behind the window the words for an empty setlist are left out where it would cut them
        assert!(a.st.skin != 2 || h.see(a).iter().all(|x| x.0 != DROP));
        h.press(a, "Skip, I've used it before");
        for _ in 0..30 {
            assert!(!a.busy.contains(&"demo") && a.set.songs.is_empty() && a.toast.is_none(), "nothing is made: {:?}", a.busy);
            h.see(a);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(sees(h, a, DROP) && !sees(h, a, "This song has no audio tracks"));
        assert!(!a.can_undo(), "there is nothing before it");
        healthy(a);

        a.hello = true;
        h.press(a, "Show me around");
        // asked before the next picture: where earlier tests left the songs in their folder, they are ready by then
        assert!(a.busy.contains(&"demo") && a.tour_says().unwrap().1.starts_with("The practice songs are still getting ready"));
        h.see(a);
        // the card stands beside the play key at once, and is the only one to say what is going on
        let (card, play) = (h.ctx.memory(|m| m.area_rect(Id::new("tour"))).unwrap(), lit(&h.ctx, &[Spot::Play])[0]);
        assert!(!card.intersects(play) && Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(card));
        assert!(!sees(h, a, "Making the practice songs…"));
        until(h, a, "the practice songs", |a| a.busy.is_empty() && a.due().is_none());
        assert_eq!((a.set.id, a.set.title.as_str(), a.set.songs.len()), (id, "Practice set", 3));
        assert_eq!(a.tour_at().map(|t| (t.0, t.1)), Some((0, false)));
        assert!(a.tour_says().unwrap().1.starts_with("Press play"));
    });
}
/// They go where they are asked for: an empty setlist with a name keeps it, and the tour takes one of its own instead.
#[test]
fn an_empty_setlist_with_a_name_keeps_it() {
    let (mut h, mut a) = Hand::new(SIZES[1]);
    ready(&mut a);
    let named = |id: u64| Setlist { id, title: "Sunday".into(), date: "2027-01-03".into(), ..Default::default() };
    a.open_list(named(7));
    a.make_demo();
    until(&mut h, &mut a, "three songs", |a| a.busy.is_empty());
    assert_eq!((a.set.songs.len(), Setlist { songs: vec![], ..a.set.clone() }), (3, named(7)));
    a.make_demo();
    until(&mut h, &mut a, "three more", |a| a.busy.is_empty());
    assert_eq!((a.set.songs.len(), a.set.id), (6, 7));
    a.open_list(named(8));
    a.start_tour();
    until(&mut h, &mut a, "songs for the tour", |a| a.busy.is_empty());
    assert!(a.set.id != 8 && a.set.title == "Practice set" && a.set.songs.len() == 3 && a.tour.is_some());
    // whoever opens another setlist while they are being made doesn't find them in there
    a.make_demo();
    a.open_list(named(9));
    until(&mut h, &mut a, "they are made", |a| a.busy.is_empty());
    assert_eq!(a.set, named(9));
    healthy(&a);
}
#[test]
fn the_tour_finds_its_way_in_every_skin() {
    each(|h, a| {
        for lang in [Lang::En, Lang::Th] {
            a.st.lang = lang;
            a.start_tour();
            let screen = Rect::from_min_size(Pos2::ZERO, h.size);
            for n in 0..7 {
                h.see(a);
                let (at, did, (now, _)) = a.tour_at().unwrap();
                let (title, say) = a.tour_says().unwrap();
                let which = format!("step {n} in skin {} at {:?} in {lang:?}", a.st.skin, h.size);
                assert!(at == n && !did, "{which}");
                let l = lit(&h.ctx, now);
                // the first skin goes on stage from another window, and in the others the key for going there is with its song
                let without = if a.st.skin == 0 { Spot::Stage } else { Spot::Go };
                assert_eq!(l.len(), now.iter().filter(|s| **s != without).count(), "{which}");
                let card = h.ctx.memory(|m| m.area_rect(Id::new("tour"))).unwrap();
                assert!(screen.contains_rect(card), "{which}: {card}");
                assert!(l.iter().all(|r| r.is_positive() && screen.contains_rect(*r)), "{which}: {l:?}");
                assert!(l.iter().all(|r| !r.intersect(card).is_positive()), "{which}: {card} over {l:?}");
                let words = h.see(a);
                for w in [title, say] {
                    let w = crate::screen::thai::shape(w);
                    let (_, r, _) = words.iter().rev().find(|x| x.0 == w).unwrap_or_else(|| panic!("{which}: {w}"));
                    assert!(card.contains_rect(*r), "{which}: {w} is whole");
                }
                let next = if n < 6 { a.t("ต่อไป", "Next||step of the tour") } else { a.t("จบแล้ว", "Done||with the tour") };
                h.press(a, &crate::screen::thai::shape(next));
            }
            assert!(a.tour.is_none(), "over after the last one");
        }
    });
}
#[test]
fn what_the_tour_lights_can_be_tried_and_nothing_else() {
    each(|h, a| {
        let skin = a.st.skin;
        let step = |a: &App| a.tour_at().map(|t| (t.0, t.1));
        let mid = |h: &Hand, s: Spot| lit(&h.ctx, &[s])[0].center();
        a.start_tour();
        h.see(a);
        // behind the veil: another song, the loop, the mixer and what is in the first row
        let id = a.set.songs[1].id;
        let (edit, vol) = (mid(h, Spot::Edit), a.set.songs[0].clone());
        for p in [place(h, Id::new(("tile", id))).center(), mid(h, Spot::Loop), mid(h, Spot::Mixer), mid(h, Spot::Check), edit] {
            // the card may lie there too, which is as good
            h.press_at(a, p);
        }
        h.see(a);
        assert!(step(a) == Some((0, false)) && (a.cur, a.pending) == (0, None) && a.edit == Edit::Off && !a.check_win && a.audio.sh.looping.load(Relaxed) == 0);
        assert!(a.set.songs[0] == vol && a.tour.is_some());

        let p = mid(h, Spot::Play);
        h.press_at(a, p);
        until(h, a, "it plays", |a| a.tour_at().unwrap().1);
        assert!(a.playing());
        h.press(a, "Next");
        h.see(a);
        assert_eq!(step(a), Some((1, false)));
        // a section further on, which waits for its turn
        let (n, sec) = a.set.songs[0].sections.iter().enumerate().nth(3).map(|(n, s)| (n, s.id)).unwrap();
        if skin > 0 {
            let p = place(h, Id::new(("part", sec))).center();
            h.press_at(a, p);
        } else {
            let r = lit(&h.ctx, &[Spot::Sections])[0];
            for _ in 0..2 {
                h.press_at(a, r.center());
            }
        }
        until(h, a, "the section waits", |a| a.tour_at().unwrap().1);
        assert!(if skin > 0 { a.audio.sh.enq.load(Relaxed) == n as i32 } else { a.audio.sh.enq.load(Relaxed) > 0 });
        h.press(a, "Next");
        h.see(a);
        let p = mid(h, Spot::Loop);
        h.press_at(a, p);
        until(h, a, "it goes round", |a| a.tour_at().unwrap().1);
        assert_eq!(a.audio.sh.looping.load(Relaxed), 2);
        h.press(a, "Next");
        h.see(a);
        // another song: picked first, and then sent for
        let p = place(h, Id::new(("tile", id))).center();
        h.press_at(a, p);
        h.see(a);
        assert_eq!((a.pending, step(a)), (Some(1), Some((3, false))));
        let p = if skin == 0 { mid(h, Spot::Go) } else { place(h, Id::new("select")).center() };
        h.press_at(a, p);
        until(h, a, "it is on its way", |a| a.tour_at().unwrap().1);
        h.press(a, "Next");
        h.see(a);
        // the mixer: only the click is muted, whatever is drawn how
        let mute = Id::new(("ch", Target::Bus(B_CLICK))).with("m");
        let was = a.bus_mix(B_CLICK).mute;
        let p = place(h, mute).center();
        h.press_at(a, p);
        h.see(a);
        assert_ne!(a.bus_mix(B_CLICK).mute, was);
        h.press(a, "Next");
        h.see(a);
        // a window that opens has the screen to itself, and the card comes back after it
        let p = mid(h, Spot::Check);
        h.press_at(a, p);
        assert!(a.check_win && !sees(h, a, "6 of 7"));
        a.check_win = false;
        assert!(sees(h, a, "6 of 7"));
        a.go_on_stage();
        assert!(a.stage && !sees(h, a, "6 of 7") && !sees(h, a, "7 of 7"));
        a.leave_stage();
        a.toast = None;
        assert!(sees(h, a, "7 of 7"), "whoever only had a look goes on");
        let p = mid(h, Spot::Add);
        h.press_at(a, p);
        h.see(a);
        assert!(a.tour.is_none() && Popup::is_any_open(&h.ctx), "whoever brings songs in has seen enough");
    });
}
#[test]
fn the_tour_can_be_left_at_every_step() {
    let (mut h, mut a) = Hand::new(SIZES[1]);
    a.st.skin = 2;
    ready(&mut a);
    for n in 0..7 {
        a.tour_to(n);
        key(&mut h, &mut a, Key::Escape);
        assert!(a.tour.is_none(), "{n}");
        if n < 6 {
            a.tour_to(n);
            h.press(&mut a, "Skip");
            assert!(a.tour.is_none(), "{n}");
        }
        if n > 0 {
            a.tour_to(n);
            h.press(&mut a, "Back");
            assert_eq!(a.tour_at().unwrap().0, n - 1);
        }
    }
    // the keys of the show work all the while
    a.tour_to(0);
    key(&mut h, &mut a, Key::Space);
    until(&mut h, &mut a, "it plays", |a| a.playing());
    // after a show there is nothing in the way
    a.go_on_stage();
    h.see(&mut a);
    assert!(a.tour.is_some());
    h.time += 61.0;
    h.see(&mut a);
    assert!(a.tour.is_none());
    a.leave_stage();
    // it is in the settings, where it waits for a song to be over
    a.settings_win = true;
    h.press(&mut a, "Show me around");
    assert!(a.tour.is_none() && a.settings_win);
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "it stops", |a| !a.live_now());
    h.press(&mut a, "Show me around");
    assert!(a.tour.is_some() && !a.settings_win);
    // without songs there is nothing to show it with
    a.tour = None;
    a.set.songs.clear();
    a.cur = 0;
    a.start_tour();
    assert!(a.busy.contains(&"demo"));
    until(&mut h, &mut a, "the practice songs", |a| !a.set.songs.is_empty() && a.busy.is_empty());
    healthy(&a);
}
#[test]
fn both_tones_have_a_theme_of_their_own() {
    let (mut h, mut a) = Hand::new(SIZES[0]);
    a.preview("look");
    let names = |h: &mut Hand, a: &mut App| THEMES.iter().filter(|t| sees(h, a, t.name.1)).map(|t| t.light()).collect::<Vec<_>>();
    for (tone, dark, light) in [("Dark", true, false), ("Light", false, true), ("Same as the computer", true, true)] {
        h.press(&mut a, tone);
        let l = names(&mut h, &mut a);
        assert_eq!((l.contains(&false), l.contains(&true)), (dark, light), "only what can be on the screen is there to choose: {tone}");
    }
    for computer in [true, false] {
        a.follow(computer);
        h.press(&mut a, "Plum");
        h.press(&mut a, "Sage");
        h.see(&mut a);
        assert_eq!((THEMES[a.st.theme].name.1, THEMES[a.st.theme_light].name.1), ("Plum", "Sage"));
        assert_eq!(theme::light(), !computer);
    }
    // in a low window as well there is one to be seen that changes the screen
    h.size = SIZES[1];
    for (computer, name) in [(true, "Pine"), (false, "Rose")] {
        a.follow(computer);
        h.press(&mut a, name);
        assert_eq!(THEMES[a.worn()].name.1, name);
    }
}
