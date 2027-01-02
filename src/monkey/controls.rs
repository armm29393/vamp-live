//! Windows, keys, the trackpad and the phone.
use super::*;

/// The window's red button can't be pressed while something plays, and comes back when it stops.
#[test]
fn close_button_is_off_while_playing() {
    let ctx = Context::default();
    crate::style(&ctx);
    let app = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    // the way it really runs: the keeper on its own thread, and the window drawing beside it
    let keeper = std::sync::Arc::new(crate::app::keeper::Keeper::start(app));
    let mut root = crate::Root::of(keeper.clone(), None);
    let frame = |root: &mut crate::Root| {
        let out = ctx.run(RawInput::default(), |ctx| eframe::App::update(root, ctx, &mut eframe::Frame::_new_kittest()));
        std::thread::sleep(Duration::from_millis(5));
        out.viewport_output[&ViewportId::ROOT].commands.iter().filter_map(|c| if let ViewportCommand::EnableButtons { close, minimized, maximize } = c { Some((*close, *minimized, *maximize)) } else { None }).collect::<Vec<_>>()
    };
    let from = Instant::now();
    let ready = || { let a = keeper.app(); a.busy.is_empty() && a.due().is_none() };
    while !ready() {
        assert!(frame(&mut root).is_empty(), "untouched while nothing plays");
        assert!(from.elapsed().as_secs() < 40, "ready");
    }
    for (on, want) in [(true, (false, true, true)), (false, (true, true, true))] {
        keeper.app().act(Action::PlayPause);
        let mut said = vec![];
        for _ in 0..60 {
            said.extend(frame(&mut root));
        }
        assert_eq!((keeper.app().playing(), said), (on, vec![want]), "said once");
    }
}
/// The import window has to stay smooth with every stem's picture on screen.
#[test]
fn import_window_is_quick() {
    let dir = std::env::temp_dir().join("livestems-detect");
    let songs = crate::sound::synth::demo_setlist(&dir).unwrap().songs;
    let files: Vec<_> = songs.iter().flat_map(|s| s.tracks.iter().map(|t| t.path.clone())).collect();
    let (d, _) = crate::library::stems::read(&files, &Default::default()).unwrap();
    assert_eq!((d.len(), d[0].stems.len()), (1, 18));
    let ctx = Context::default();
    crate::style(&ctx);
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    a.set = crate::sound::synth::demo_setlist(&dir).unwrap();
    let wait = Instant::now();
    while !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(wait.elapsed().as_secs() < 40);
    }
    let mut time = 0.0;
    let mut cost = |a: &mut App, what: &str| {
        let start = Instant::now();
        for _ in 0..120 {
            time += 1.0 / 60.0;
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 900.0))), time: Some(time), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                a.tick();
                a.screen(ctx);
            });
            ctx.tessellate(out.shapes, 2.0);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / 120.0;
        println!("{ms:.1} ms per picture: {what}");
        assert!(ms < 14.0, "{what}");
    };
    cost(&mut a, "main screen");
    a.got(d, vec![], crate::screen::intake::What::New(None));
    cost(&mut a, "importing 18 stems");
}
/// Two fingers on the trackpad move the fader under the pointer while that is switched on, and nothing else.
#[test]
fn two_fingers_move_a_fader() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        h.see(&mut a);
        let track = |a: &App, k: usize| a.set.songs[0].tracks[k].vol;
        let place = |h: &Hand, a: &App, k: usize| h.ctx.read_response(Id::new(("ch", Target::Track(a.set.songs[0].tracks[k].id)))).unwrap().rect;
        let swipe = |h: &mut Hand, a: &mut App, at: Pos2, by: Vec2| {
            (0..3).for_each(|_| drop(h.frame(a, vec![egui::Event::PointerMoved(at)])));
            for _ in 0..10 {
                h.frame(a, vec![egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: by / 10.0, modifiers: Modifiers::NONE }]);
            }
            h.see(a);
        };
        let at = place(&h, &a, 1).center();
        let was = track(&a, 1);
        a.st.swipe = false;
        swipe(&mut h, &mut a, at, vec2(0.0, 60.0));
        assert_eq!(track(&a, 1), was, "whoever switched it off scrolls");
        (a.st.swipe, a.st.swipe_speed) = (true, SWIPES.len() - 1);
        // down, as far as the fingers went, and only this one
        let others: Vec<f32> = (0..a.set.songs[0].tracks.len()).filter(|k| *k != 1).map(|k| track(&a, k)).collect();
        swipe(&mut h, &mut a, at, vec2(6.0, 60.0));
        let travel = place(&h, &a, 1).height() - 38.0;
        assert!((was - track(&a, 1) - 60.0 / travel).abs() < 0.01, "{was} {} {travel}", track(&a, 1));
        assert_eq!(others, (0..a.set.songs[0].tracks.len()).filter(|k| *k != 1).map(|k| track(&a, k)).collect::<Vec<_>>());
        assert_eq!(place(&h, &a, 1).center(), at, "the row stays put");
        swipe(&mut h, &mut a, at, vec2(0.0, -60.0));
        assert!((was - track(&a, 1)).abs() < 0.01, "and up again");
        // slower ones go less far for the same fingers
        for (k, (_, by)) in SWIPES.iter().enumerate() {
            a.st.swipe_speed = k;
            swipe(&mut h, &mut a, at, vec2(0.0, 60.0));
            assert!((was - track(&a, 1) - 60.0 * by / travel).abs() < 0.01, "speed {k}: {was} {}", track(&a, 1));
            swipe(&mut h, &mut a, at, vec2(0.0, -60.0));
            assert!((was - track(&a, 1)).abs() < 0.01, "speed {k}: and up again");
        }
        // sideways looks along the row and moves no fader
        swipe(&mut h, &mut a, at, vec2(-60.0, 20.0));
        assert!((was - track(&a, 1)).abs() < 0.01);
        // the click's fader follows as well, without opening the ones beside it
        let click = h.ctx.read_response(Id::new(("ch", Target::Bus(B_CLICK)))).unwrap().rect.center();
        swipe(&mut h, &mut a, click, vec2(0.0, 50.0));
        assert!(a.bus_mix(B_CLICK).vol < 0.95 && !a.click_open);
        // what lies over a fader keeps it still
        let was = track(&a, 1);
        a.settings_win = true;
        h.see(&mut a);
        let under = place(&h, &a, 1).center_top() + vec2(0.0, 12.0);
        assert!(h.ctx.layer_id_at(under).is_some_and(|l| l.order != Order::Background), "the window covers it");
        swipe(&mut h, &mut a, under, vec2(0.0, 60.0));
        assert_eq!(track(&a, 1), was);
        healthy(&a);
    }
}
/// The shortcuts work with the keyboard set to any language: pressing 2 gives "/" in Thai.
#[test]
fn shortcuts_work_in_any_language() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    while !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.see(&mut a);
    let press = |h: &mut Hand, a: &mut App, key: Key, place: Key| {
        for pressed in [true, false] {
            h.frame(a, vec![egui::Event::Key { key, physical_key: Some(place), pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
    };
    // the row of numbers in English, in Thai (only 2 and, on Windows, 3 are signs there) and in French
    for (key, place, song) in [(Key::Num2, Key::Num2, 1), (Key::Num1, Key::Num1, 0), (Key::Slash, Key::Num2, 1), (Key::Minus, Key::Num3, 2), (Key::Quote, Key::Num3, 2), (Key::Num1, Key::Num1, 0)] {
        press(&mut h, &mut a, key, place);
        assert_eq!(a.cur, song, "{key:?} at {place:?}");
    }
    // a letter that stands elsewhere is still itself, and so are arrows on the number pad
    a.go_song(1);
    press(&mut h, &mut a, Key::ArrowUp, Key::Num8);
    assert_eq!(a.cur, 0);
    let was = a.audio.sh.looping.load(std::sync::atomic::Ordering::Relaxed);
    press(&mut h, &mut a, Key::N, Key::L);
    assert_eq!(a.audio.sh.looping.load(std::sync::atomic::Ordering::Relaxed), was);
    // a sign chosen in the settings is found by its place, or by its name if it was saved that way
    a.st.key_map.push(("Slash".into(), Action::Song(2)));
    press(&mut h, &mut a, Key::Slash, Key::Slash);
    assert_eq!(a.cur, 2);
    press(&mut h, &mut a, Key::Slash, Key::Num2);
    assert_eq!(a.cur, 1, "2 in Thai is still 2");
    // picking a key while in Thai keeps the key, not the sign
    a.learn = Learn::Key(Action::Fade);
    press(&mut h, &mut a, Key::Slash, Key::Num2);
    assert!(a.st.key_map.contains(&("2".into(), Action::Fade)) && a.learn == Learn::Off);
}
/// The song window's export button is in sight at once, in both window sizes and both languages.
#[test]
fn song_export_can_be_reached() {
    for (size, lang, export) in [(vec2(1366.0, 900.0), Lang::Th, "ส่งออกเพลงนี้…"), (vec2(1060.0, 640.0), Lang::En, "Export this song…")] {
        let (mut h, mut a) = Hand::new(size);
        a.st.lang = lang;
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        a.song_win = Some(a.set.songs[0].id);
        // with a picture chosen there is one more button beside it
        a.set.songs[0].cover = Some("none.png".into());
        h.press(&mut a, &crate::screen::thai::shape(export));
        assert!(a.parcel.is_none() && a.busy.is_empty(), "no panel in a test");
    }
}
/// Each theme and icon can be picked by its picture, and the whole screen follows with the next frame.
#[test]
fn the_look_can_be_changed() {
    use crate::screen::theme::{self, THEMES};
    let (mut h, mut a) = Hand::new(vec2(1060.0, 640.0));
    (a.settings_win, a.tab) = (true, Tab::Look);
    for (k, t) in THEMES.iter().enumerate().rev() {
        // the computer is as this theme is
        a.follow(!t.light());
        h.press(&mut a, t.name.1);
        h.see(&mut a);
        assert_eq!(a.worn(), k);
        let (v, back) = (h.ctx.style().visuals.clone(), t.tone(Color32::from_rgb(0x1e, 0x20, 0x21)));
        assert_eq!((v.panel_fill, theme::bg(), theme::accent()), (back, back, t.accent()), "{}", t.name.1);
    }
    // the icons are further down the page in a window this low
    let down = egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -400.0), modifiers: Modifiers::NONE };
    h.frame(&mut a, vec![egui::Event::PointerMoved(pos2(530.0, 400.0)), down]);
    (0..20).for_each(|_| drop(h.frame(&mut a, vec![])));
    for (k, name) in [(1, "Orange"), (0, "Colours")] {
        h.press(&mut a, name);
        assert_eq!(a.st.icon, k, "{name}");
    }
}
/// What changes from show to show comes first in the song's window and its files come last. One that won't open is told of on top all the
/// same, with the way there.
#[test]
fn the_files_are_at_the_end_of_the_song_window() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        a.song_win = Some(a.set.songs[0].id);
        h.see(&mut a);
        let win = h.ctx.memory(|m| m.area_rect(Id::new("song"))).unwrap();
        let scroll = |h: &mut Hand, a: &mut App, by: f32| {
            h.frame(a, vec![egui::Event::PointerMoved(win.center()), egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, by), modifiers: Modifiers::NONE }]);
            (0..20).for_each(|_| drop(h.frame(a, vec![])));
        };
        // read from top to bottom
        let parts = ["Key and tempo", "Click and voice guide", "Pad", "Start, end and transition", "Saved versions", "Stem", "+ Add stems…", "Replace…", "Remove from setlist"];
        let mut seen: Vec<String> = vec![];
        for _ in 0..12 {
            let mut l: Vec<_> = h.see(&mut a).into_iter().filter(|x| win.contains_rect(x.1) && x.2.contains_rect(x.1) && parts.contains(&x.0.as_str())).collect();
            l.sort_by(|x, y| x.1.top().total_cmp(&y.1.top()));
            for x in l {
                if !seen.contains(&x.0) {
                    seen.push(x.0);
                }
            }
            scroll(&mut h, &mut a, -120.0);
        }
        assert_eq!(seen, parts, "{size:?}");
        scroll(&mut h, &mut a, 9000.0);
        assert!(!h.see(&mut a).iter().any(|x| x.0 == "Go to the stems"));
        let w = a.wants(&a.set.songs[0])[1].clone();
        a.failed.insert(w, Msg::raw("gone"));
        assert!(h.see(&mut a).iter().any(|x| x.0 == "1 file won't open" && x.2.contains_rect(x.1)));
        h.press(&mut a, "Go to the stems");
        (0..40).for_each(|_| drop(h.frame(&mut a, vec![])));
        let l = h.see(&mut a);
        assert!(["Stem", "+ Add stems…"].iter().all(|w| l.iter().any(|x| x.0 == *w && x.2.contains_rect(x.1))), "{size:?}");
        healthy(&a);
    }
}
#[test]
fn the_page_about_the_app_opens_and_closes() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        a.settings_win = true;
        h.press(&mut a, "About");
        let l = h.see(&mut a);
        let (page, screen) = (h.ctx.memory(|m| m.area_rect(Id::new("about"))).unwrap(), Rect::from_min_size(Pos2::ZERO, size));
        assert!(screen.contains_rect(page), "{page} at {size:?}");
        for w in ["Vamp Live", "Version", env!("CARGO_PKG_VERSION"), "No output", "Copy details"] {
            let (_, r, clip) = l.iter().rev().find(|x| x.0 == w).unwrap_or_else(|| panic!("{w} at {size:?}"));
            assert!(clip.contains_rect(*r) && page.contains_rect(*r), "{w} is whole at {size:?}");
        }
        h.press(&mut a, "Copy details");
        assert!(h.copied.starts_with(concat!("Vamp Live ", env!("CARGO_PKG_VERSION"))) && h.copied.ends_with("Sound: No output"), "{}", h.copied);
        assert!(h.see(&mut a).iter().any(|x| x.0 == "Copied"));
        // the keys of the show work meanwhile, and Escape puts the page away but not the window under it
        let k = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
        h.frame(&mut a, k(Key::P));
        assert!(a.about.is_some());
        h.frame(&mut a, k(Key::Escape));
        assert!(a.about.is_none() && a.settings_win);
        a.open_about();
        h.see(&mut a);
        let x = h.ctx.read_response(Id::new("about close")).unwrap().rect.center();
        h.press_at(&mut a, x);
        assert!(a.about.is_none() && a.settings_win);
        a.go_on_stage();
        a.open_about();
        assert!(a.about.is_none() && a.toast.is_some(), "nothing covers the show");
    }
}
#[test]
fn the_metronome_is_one_press_away() {
    for (size, stage) in [(vec2(1366.0, 900.0), false), (vec2(1060.0, 640.0), false), (vec2(1060.0, 640.0), true)] {
        let (mut h, mut a) = Hand::new(size);
        if stage {
            a.go_on_stage();
        }
        let find = |h: &mut Hand, a: &mut App, w: &str| h.see(a).into_iter().rev().find(|x| x.0 == w);
        h.press(&mut a, "Metronome");
        assert!(a.metro_win && !a.metro_on(), "opening it makes no sound");
        let l = h.see(&mut a);
        let (win, screen) = (h.ctx.memory(|m| m.area_rect(Id::new("metronome"))).unwrap(), Rect::from_min_size(Pos2::ZERO, size));
        assert!(screen.contains_rect(win), "{win} at {size:?}");
        for w in ["120", "−5", "+1", "Tap tempo", "6/8", "Triplets", "Volume"] {
            let (_, r, clip) = l.iter().rev().find(|x| x.0 == w && win.contains(x.1.center())).unwrap_or_else(|| panic!("{w} at {size:?}"));
            assert!(clip.contains_rect(*r) && win.contains_rect(*r), "{w} is whole at {size:?}");
        }
        assert_eq!(l.iter().any(|x| x.0 == "Everyone"), !stage, "on stage nobody else can be let in");
        h.press(&mut a, "+5");
        h.press(&mut a, "−1");
        h.press(&mut a, "3/4");
        h.press(&mut a, "Triplets");
        assert_eq!((a.st.metro.bpm, a.st.metro.num, a.st.metro.den, a.st.metro.split), (124.0, 3, 4, 3));
        // eighth-note meters have no triplets
        h.press(&mut a, "6/8");
        h.see(&mut a);
        assert!(a.st.metro.split <= 2 && find(&mut h, &mut a, "Triplets").is_none());
        // typed in, with a point
        let at = find(&mut h, &mut a, "124").unwrap().1.center();
        h.press_at(&mut a, at);
        h.frame(&mut a, vec![egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        h.frame(&mut a, vec![egui::Event::Text("87.5".into())]);
        assert_eq!(a.st.metro.bpm, 124.0, "half a number is no tempo");
        let k = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
        h.frame(&mut a, k(Key::Enter));
        h.see(&mut a);
        assert_eq!(a.st.metro.bpm, 87.5);
        assert!(find(&mut h, &mut a, "87.5").is_some());
        // kept under a name, changed, and back again. On stage they are there to choose from, and that is all
        if stage {
            a.st.metros.push(("Slow one".into(), a.st.metro));
        } else {
            a.metro_name = "Slow one".into();
            h.press(&mut a, "Presets");
            h.press(&mut a, "Save");
            h.press(&mut a, "Presets");
        }
        a.st.metro.meter(4, 4);
        (a.st.metro.bpm, a.st.metro.vol) = (150.0, 0.4);
        h.press(&mut a, "Presets");
        assert_eq!(find(&mut h, &mut a, "Save").is_some(), !stage);
        assert_eq!(h.ctx.read_response(Id::new(("metronome preset pen", 0usize))).is_some(), !stage, "on stage they keep their names");
        h.press(&mut a, "Slow one");
        assert_eq!((a.st.metro.bpm, a.st.metro.num, a.st.metro.den, a.st.metro.vol), (87.5, 6, 8, 0.4));
        assert!(find(&mut h, &mut a, "Slow one").is_none(), "the list goes away");
        // a beat, pressed
        let one = |h: &Hand, id: Id| h.ctx.read_response(id).unwrap().rect.center();
        let at = one(&h, Id::new(("metronome beat", 1usize)));
        (0..2).for_each(|_| { h.press_at(&mut a, at); (0..12).for_each(|_| drop(h.frame(&mut a, vec![]))) });
        assert_eq!(a.st.metro.beats[..6], [3, 3, 1, 2, 1, 1]);
        // the dial, turned by its knob: a quarter of its way
        a.st.metro.bpm = 130.0;
        h.see(&mut a);
        let c = one(&h, Id::new("metronome dial"));
        let c = pos2(c.x, h.ctx.read_response(Id::new("metronome dial")).unwrap().rect.top() + 102.0);
        let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let on = |deg: f32| c + Vec2::angled((deg - 90.0).to_radians()) * 86.0;
        h.frame(&mut a, vec![egui::Event::PointerMoved(on(0.0))]);
        h.frame(&mut a, vec![egui::Event::PointerMoved(on(0.0)), b(on(0.0), true)]);
        (1..=13).for_each(|i| drop(h.frame(&mut a, vec![egui::Event::PointerMoved(on(i as f32 * 5.0))])));
        h.frame(&mut a, vec![b(on(65.0), false)]);
        h.see(&mut a);
        assert!((a.st.metro.bpm - 175.0).abs() <= 1.0, "{}", a.st.metro.bpm);
        // a press beside the knob brings it there, except on stage
        h.press_at(&mut a, on(-65.0));
        h.see(&mut a);
        let now = a.st.metro.bpm;
        assert!(if stage { now >= 174.0 } else { (now - 85.0).abs() <= 1.0 }, "{now}");
        a.st.metro.bpm = 87.5;
        // its key starts it, and the key of the row says how fast
        let t = Instant::now();
        h.frame(&mut a, k(Key::M));
        while !a.metro_on() {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 10);
        }
        assert!(find(&mut h, &mut a, "Metronome 87.5").is_some());
        healthy(&a);
    }
}
/// The app is put back as new only after a question, and then it closes.
#[test]
fn a_reset_asks_first_and_then_closes() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        (a.settings_win, a.tab) = (true, Tab::Storage);
        (0..3).for_each(|_| drop(h.see(&mut a)));
        // it lies at the end of the page
        for _ in 0..20 {
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -200.0), modifiers: Modifiers::NONE };
            h.frame(&mut a, vec![egui::Event::PointerMoved(pos2(size.x / 2.0, size.y / 2.0)), wheel]);
        }
        h.press(&mut a, "Reset the app…");
        assert!(matches!(a.confirm, Some((_, crate::app::Confirm::ResetApp))) && !a.quit_ok);
        h.press(&mut a, "Cancel");
        assert!(a.confirm.is_none() && !a.quit_ok && !a.resetting);
        h.press(&mut a, "Reset the app…");
        h.press(&mut a, "Yes");
        assert!(a.quit_ok && a.resetting, "it closes, and saves nothing more");
    }
}
/// A pad that sounds holds off whatever would close the app, but not the metronome, which finds the tempo of what is sung.
#[test]
fn a_pad_alone_keeps_the_app_open_and_leaves_the_metronome() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    // its sound is made in the background, so the key may have to be pressed again
    for i in 0..1500 {
        if i % 50 == 0 && !a.heard_now() {
            a.act(crate::model::Action::Pad);
        }
        a.tick();
        h.see(&mut a);
        if a.heard_now() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(a.heard_now() && !a.live_now() && !a.playing());
    a.reset_app();
    assert!(!a.quit_ok && !a.resetting);
    h.press(&mut a, "Metronome");
    assert!(a.metro_win);
}
/// The page about the cache tells what the songs need from what was left behind, and its key takes away only that.
#[test]
fn clearing_the_cache_leaves_the_songs_ready() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        let t = Instant::now();
        let ready = |a: &App| !a.set.songs.is_empty() && a.set.songs.iter().all(|s| { let l = a.load_state(s); l.0 == l.1 && l.2.is_none() });
        while !ready(&a) {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 40);
        }
        let dir = crate::sound::cache::dir();
        let mine: Vec<_> = a.set.songs.iter().flat_map(|s| a.wants(s)).map(|w| crate::sound::cache::file(&dir, &w).unwrap()).collect();
        // left behind by a song in another key, some days ago
        let old = dir.join(format!("{:016x}.pcm", new_id()));
        std::fs::write(&old, vec![0; 3_000_000]).unwrap();
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(300_000)).unwrap();
        (a.settings_win, a.tab) = (true, Tab::Storage);
        while a.kept.0.is_none_or(|k| k.spare < 3_000_000) {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 60, "{:?}", a.kept.0);
        }
        assert!(a.kept.0.unwrap().used > 0);
        h.press(&mut a, "Clear unused cache");
        while old.exists() || a.toast.is_none() || a.busy.contains(&"clearing") {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 60);
        }
        assert!(a.toast.as_ref().unwrap().0.starts_with("Cache cleared"));
        assert!(mine.iter().all(|f| f.exists()) && ready(&a), "the songs are as ready as before");
        // all of it only after a question
        h.press(&mut a, "Clear all cache…");
        assert!(matches!(a.confirm, Some((_, crate::app::Confirm::ClearCache))) && ready(&a));
        // it stays cleared, says so, and there is a key for having it all back
        h.press(&mut a, "Yes");
        (0..20).for_each(|_| drop(h.see(&mut a)));
        assert!(a.cleared.is_some() && !ready(&a) && mine.iter().all(|f| f.exists()), "a test deletes nothing the others need");
        h.press(&mut a, "Prepare them now");
        while !ready(&a) {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 60);
        }
        assert!(a.cleared.is_none() && !h.see(&mut a).iter().any(|x| x.0 == "Prepare them now"));
        healthy(&a);
    }
}
