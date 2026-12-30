//! The show without its window: hanging for seconds, or breaking down in the middle of a picture.
use super::*;
use crate::app::keeper::Keeper;
use crate::screen::falls::trip;
use std::sync::atomic::Ordering::Relaxed;

fn ready() -> App {
    let (_, mut a) = Hand::new(vec2(1366.0, 900.0));
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40, "ready");
    }
    a
}
/// Four songs of two and a half seconds, each going over into the next.
fn short(a: &mut App) -> Vec<u64> {
    let s = a.set.songs[0].clone();
    a.set.songs = (0..4).map(|_| Song { id: new_id(), end_point: Some(2.5), transition: Transition::AutoLink, ..s.clone() }).collect();
    let t = Instant::now();
    while a.due().is_some() || t.elapsed().as_millis() < 60 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    a.set.songs.iter().map(|s| s.id).collect()
}
fn wait(what: &str, secs: u64, mut ok: impl FnMut() -> bool) {
    let t = Instant::now();
    while !ok() {
        std::thread::sleep(Duration::from_millis(2));
        assert!(t.elapsed().as_secs() < secs, "{what}");
    }
}
/// The window hangs in the middle of a picture, holding the app, for longer than three songs last.
#[test]
fn songs_pedals_and_phones_go_on_while_the_window_hangs() {
    let mut a = ready();
    let ids = short(&mut a);
    a.preview("remote");
    let (pedal, input) = crossbeam_channel::bounded(16);
    a.midi.input = input;
    let note = |n: u8| (0x9, 0, n);
    a.st.midi_map = vec![(note(1), Action::PlayPause), (note(2), Action::MuteClick)];
    let (sh, port) = (a.audio.sh.clone(), a.remote.as_ref().unwrap().port);
    let phone = |what: &str| {
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "{what} HTTP/1.1\r\nX-Pin: 123456\r\n\r\n").unwrap();
        let mut s = String::new();
        c.read_to_string(&mut s).unwrap();
        s
    };
    let k = Keeper::start(a);
    // the keeper alone starts it: nothing is drawn in this test at all
    pedal.send((note(1), 100)).unwrap();
    wait("a pedal starts the song", 3, || sh.playing.load(Relaxed));

    let mut a = k.app();
    a.st.power_saver = true;
    let track = a.set.songs[3].tracks[0].id;
    a.set.songs[3].tracks[0].pan = 0.25;
    assert_eq!(a.cur, 0);
    let song = || sh.song.load(Relaxed);
    wait("the song after next comes", 9, || song() == ids[2]);
    assert!(sh.playing.load(Relaxed));
    pedal.send((note(2), 100)).unwrap();
    phone("POST /do/vol:2:0.25");
    wait("the phone sees both", 2, || {
        let s = phone("GET /state");
        let v: serde_json::Value = serde_json::from_str(s.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let bus = |b: u64| v["mix"].as_array().unwrap().iter().find(|m| m["i"] == b).cloned().unwrap_or_default();
        v["song"] == 2 && bus(0)["m"] == true && bus(2)["v"] == 0.25
    });
    wait("and the one after that", 5, || song() == ids[3]);
    pedal.send((note(1), 100)).unwrap();
    wait("a pedal stops it", 1, || !sh.playing.load(Relaxed));
    std::thread::sleep(Duration::from_millis(60));
    pedal.send((note(1), 100)).unwrap();
    wait("and starts it again", 1, || sh.playing.load(Relaxed));
    let t = sh.t.load(Relaxed);
    assert_eq!((a.cur, a.st.buses[B_CLICK].mute), (0, false), "the window has seen nothing of it yet");

    // it answers again: the song plays on from where it is, and nothing either of them did is lost
    drop(a);
    wait("taken back", 1, || k.app().cur == 3);
    std::thread::sleep(Duration::from_millis(60));
    let a = k.app();
    assert!(a.playing() && song() == ids[3] && (t..t + 48_000).contains(&sh.t.load(Relaxed)), "not begun again");
    assert_eq!((a.st.buses[B_CLICK].mute, a.st.buses[2].vol, a.st.power_saver), (true, 0.25, true));
    assert_eq!(a.set.songs[3].tracks.iter().find(|t| t.id == track).unwrap().pan, 0.25);
    healthy(&a);
}
/// Whatever a pedal can change is brought back from the stand-in, with the levels in the settings or in each song.
#[test]
fn everything_a_pedal_does_is_taken_back() {
    let mut a = ready();
    let track = a.set.songs[0].tracks[0].id;
    for own in [false, true] {
        (a.st.song_buses, a.st.song_master, a.st.pad_linked) = (own, own, true);
        a.metro_win = own;
        for x in Action::all() {
            a.tick();
            let b = a.meanwhile(|b| match x {
                Action::BusFader(n) => b.set_value(Target::Bus(n as usize), 0.123 + n as f32 / 100.0),
                Action::Master => b.set_value(Target::Master, if own { 0.4 } else { 0.6 }),
                Action::TapTempo => {
                    b.act(x);
                    std::thread::sleep(Duration::from_millis(333));
                    b.act(x);
                }
                _ => b.act(x),
            });
            assert!(a.set == b.set && a.st == b.st && (a.cur, a.pending) == (b.cur, b.pending), "{x:?}, own levels: {own}");
            // what was started is stopped again, and nothing waits
            if a.live_now() {
                a.act(if a.playing() { Action::PlayPause } else { Action::Metronome });
            }
            (a.confirm, a.pending, a.metro_win) = (None, None, own);
            std::thread::sleep(Duration::from_millis(12));
        }
        a.cur = 0;
        a.tick();
        let b = a.meanwhile(|b| {
            b.set_value(Target::Track(track), if own { 0.3 } else { 0.7 });
            b.set_value(Target::TrackMute(track), !own as u8 as f32);
        });
        assert!(a.set == b.set && a.set.songs[0].tracks[0].vol == if own { 0.3 } else { 0.7 });
    }
    // a song that was told to come while nobody looked, and one that was taken back
    a.cur = 0;
    // the keys and pads that were changed on the way are still being made on a busy computer, and until then nothing starts
    wait("ready", 20, || { a.tick(); a.due().is_none() });
    a.act(Action::PlayPause);
    wait("plays", 3, || { a.tick(); a.playing() });
    a.pick_song(1);
    a.peek_section(true);
    let b = a.meanwhile(|b| b.act(Action::Select));
    let on = |a: &App| a.going_to().map(|g| (g.0, g.1.at));
    assert!(on(&a).is_some_and(|g| g.0 == 1 && g.1.is_some()) && b.going_to().is_none(), "{:?}", on(&a));
    a.tick();
    a.meanwhile(|b| b.act(Action::Loop));
    assert!(on(&a).is_none() && a.pending == Some(1));
    a.pick_song(0);
    a.act(Action::PlayPause);
    wait("stopped", 3, || { a.tick(); !a.playing() });
    // songs that were moved or taken away by the picture that hung
    a.cur = 0;
    a.tick();
    let l: Vec<u64> = a.set.songs.iter().map(|s| s.id).collect();
    let b = a.meanwhile(|b| b.go_song(1));
    assert_eq!((b.cur, a.cur, a.set.songs[a.cur].id), (1, 1, l[1]));
    healthy(&a);
}
/// Songs whose copies were cleared rest behind a window that hangs too, until a pedal wants to play.
#[test]
fn cleared_songs_rest_while_the_window_hangs() {
    let mut a = ready();
    a.confirmed(crate::app::Confirm::ClearCache);
    a.tick();
    a.meanwhile(|b| (0..10).for_each(|_| { b.tick(); std::thread::sleep(Duration::from_millis(5)) }));
    a.tick();
    assert!(a.cleared.is_some() && a.pcms.is_empty());
    a.meanwhile(|b| b.act(Action::PlayPause));
    assert!(a.cleared.is_none() && !a.playing());
    wait("made again", 20, || { a.tick(); a.due().is_none() });
    healthy(&a);
}
/// One picture of the app as its window draws it, with a mistake at the text with this number.
fn picture(h: &mut Hand, a: &mut App, events: Vec<egui::Event>, wrong: u32) -> usize {
    h.time += 0.05;
    let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)), time: Some(h.time), events, focused: true, ..Default::default() };
    let out = h.ctx.run(raw, |ctx| {
        a.tick();
        trip::after(wrong);
        a.draw(ctx);
        trip::after(0);
    });
    h.ctx.tessellate(out.shapes, 1.0).len()
}
/// Wherever a picture breaks off, the next one is whole and the song has not noticed.
#[test]
fn a_mistake_in_the_drawing_costs_one_picture() {
    let (mut h, _) = Hand::new(vec2(1366.0, 900.0));
    let mut r = Rng(0x5a5a_1234_9e37_79b9);
    let mut a = ready();
    a.act(Action::PlayPause);
    wait("plays", 3, || a.audio.sh.playing.load(Relaxed));
    let sh = a.audio.sh.clone();
    let mut fell = 0;
    for v in ["", "sections", "midi", "auto", "voice", "order", "buses", "pad", "song", "settings", "outputs", "mapping", "look", "storage", "library", "lists", "newlist", "clickpad", "check", "bench", "about", "metro", "plugged", "import", "stage"] {
        a.preview(v);
        let whole = (0..4).map(|_| picture(&mut h, &mut a, vec![], 0)).last().unwrap();
        for _ in 0..12 {
            // under a press as well, which leaves things held
            let pos = pos2(r.n(1366) as f32, r.n(900) as f32);
            let down = |pressed| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE }];
            a.falls = Default::default();
            let n = 1 + r.n(45) as u32;
            picture(&mut h, &mut a, down(true), n);
            fell += a.falls.any() as usize;
            let after = picture(&mut h, &mut a, down(false), 0);
            assert!(after * 2 > whole && !a.is_plain(), "{v} is there again after text {n}: {after} of {whole}");
            healthy(&a);
        }
        (a.settings_win, a.lib_win, a.set_win, a.check_win, a.about, a.song_win, a.bare, a.intake, a.metro_win, a.new_list) = (false, false, false, false, None, None, None, None, false, None);
        a.edit = Edit::Off;
    }
    println!("{fell} pictures broke");
    assert!(fell > 150, "most of them broke: {fell}");
    assert!(sh.playing.load(Relaxed) && a.playing());
    let t = sh.t.load(Relaxed);
    std::thread::sleep(Duration::from_millis(60));
    assert!(sh.t.load(Relaxed) > t || sh.song.load(Relaxed) != a.set.songs[0].id, "and the song goes on");
}
/// A mistake that comes back with every picture: a plain screen takes over, and the show is run from there.
#[test]
fn a_screen_that_keeps_breaking_is_replaced_by_a_plain_one() {
    let (mut h, _) = Hand::new(vec2(1060.0, 640.0));
    let mut a = ready();
    a.preview("settings");
    for n in 1..=3 {
        assert!(!a.is_plain(), "not before the third");
        picture(&mut h, &mut a, vec![], 3);
        assert_eq!(a.settings_win, n < 2, "the second one closes what is open");
    }
    assert!(a.is_plain());
    let see = |h: &mut Hand, a: &mut App, events: Vec<egui::Event>| {
        h.time += 0.05;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)), time: Some(h.time), events, focused: true, ..Default::default() };
        let out = h.ctx.run(raw, |ctx| {
            a.tick();
            a.draw(ctx);
        });
        out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect::<Vec<_>>()
    };
    let press = |h: &mut Hand, a: &mut App, what: &str| {
        let l = (0..3).map(|_| see(h, a, vec![])).last().unwrap();
        let r = l.iter().find(|x| x.0 == what).unwrap_or_else(|| panic!("{what} in {l:?}")).1;
        assert!(Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(r), "{what} fits the smallest window");
        for down in [true, false] {
            see(h, a, vec![egui::Event::PointerMoved(r.center()), egui::Event::PointerButton { pos: r.center(), button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]);
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    press(&mut h, &mut a, "Play");
    assert!(a.playing());
    press(&mut h, &mut a, "Next section");
    assert!(a.audio.sh.enq.load(Relaxed) > 0);
    press(&mut h, &mut a, "Pause");
    assert!(!a.playing());
    // the keyboard does what it always does
    let key = |pressed| egui::Event::Key { key: Key::Space, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    see(&mut h, &mut a, vec![key(true), key(false)]);
    std::thread::sleep(Duration::from_millis(30));
    assert!(a.playing());
    press(&mut h, &mut a, "Pause");
    // the metronome's window isn't there, so it can be stopped from here
    a.act(Action::Metronome);
    std::thread::sleep(Duration::from_millis(30));
    press(&mut h, &mut a, "Stop the metronome");
    assert!(!a.metro_on() && a.is_plain());
    press(&mut h, &mut a, "Try the usual screen again");
    assert!(!a.is_plain() && see(&mut h, &mut a, vec![]).len() > 40);
    // it may have been that song: with another one the usual screen is tried again
    (0..3).for_each(|_| { picture(&mut h, &mut a, vec![], 3); });
    assert!(a.is_plain());
    press(&mut h, &mut a, "Next song");
    see(&mut h, &mut a, vec![]);
    assert!(a.cur == 1 && !a.is_plain());
    healthy(&a);
}
/// The metronome in a window of its own breaks: the net is in there, or the app's own window would lose its picture too.
#[test]
fn a_mistake_in_the_other_window_stays_there() {
    let (mut t, mut a) = beside::Two::new();
    a.metro_win = true;
    t.settle(&mut a);
    let (drawn, seen) = (t.drawn(), t.h.see(&mut a).len());
    assert!(t.reads("Tap tempo"));
    // how much there is in the app's own window, in one picture with or without a mistake in the other
    let mut texts = |a: &mut App, wrong: bool| {
        t.h.time += 0.01;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, t.h.size)), time: Some(t.h.time), ..Default::default() };
        let out = t.h.ctx.clone().run(raw, |ctx| {
            trip::METRO.set(wrong);
            a.draw(ctx);
            trip::after(0);
        });
        out.shapes.iter().filter(|s| matches!(s.shape, Shape::Text(_))).count()
    };
    let whole = texts(&mut a, false);
    assert!(!a.falls.any() && whole > 40);
    assert!(texts(&mut a, true) >= whole, "this very picture is whole in the app's own window");
    assert!(a.falls.any() && a.toast.is_some());
    t.settle(&mut a);
    assert!(t.drawn() > drawn && t.reads("Tap tempo") && t.h.see(&mut a).len() >= seen, "both are whole again");
}
/// The meters keep what was loudest until it has been drawn, however often the player is read meanwhile.
#[test]
fn meters_wait_for_the_next_picture() {
    let (mut h, _) = Hand::new(vec2(1366.0, 900.0));
    let mut a = ready();
    let sh = a.audio.sh.clone();
    for v in [0.5f32, 0.2] {
        sh.tracks[1].store(v.to_bits(), Relaxed);
        a.read_meters();
    }
    assert_eq!(a.meters.tracks[1], 0.5);
    // a phone doesn't wait for pictures: there it falls all the same
    a.preview("remote");
    let on_phone = |a: &App| a.remote_state()["tracks"][1]["l"].as_u64().unwrap();
    sh.tracks[1].store(0.5f32.to_bits(), Relaxed);
    a.read_meters();
    let loud = on_phone(&a);
    std::thread::sleep(Duration::from_millis(400));
    a.read_meters();
    assert!(loud > 20 && on_phone(&a) + 15 < loud && a.meters.tracks[1] == 0.5, "{loud} then {}", on_phone(&a));
    picture(&mut h, &mut a, vec![], 0);
    a.tick();
    assert!(a.meters.tracks[1] < 0.1);
}
