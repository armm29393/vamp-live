//! Testing the computer: what the numbers mean, the window, and an app that is started for it and goes wrong.
use super::*;
use crate::app::check::Weight;
use crate::bench::{End, Numbers, Plan, Report, Run};

/// There is one folder for it, so one at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn said(a: &App, r: &Report) -> (Weight, Vec<(Weight, String)>) {
    (a.bench_head(r).0, a.bench_found(r).into_iter().map(|f| (f.weight, f.text)).collect())
}
#[test]
fn numbers_turn_into_an_answer() {
    let (_, a) = Hand::new(vec2(1366.0, 900.0));
    let good = Report::sample("benched");
    let calm = |f: fn(&mut Numbers)| {
        let mut r = good.clone();
        f(&mut r.calm);
        a.bench_head(&r).0
    };
    assert_eq!(a.bench_head(&good).0, Weight::Good);
    // the sound, with nothing in the way
    assert_eq!(calm(|n| n.gaps = 1), Weight::Look, "once may be something else that happened just then");
    assert_eq!(calm(|n| n.gaps = 2), Weight::Bad);
    assert_eq!(calm(|n| n.over = 2), Weight::Bad, "also where the device doesn't tell");
    assert_eq!(calm(|n| n.load_99 = 60.0), Weight::Look, "little is left");
    assert_eq!(calm(|n| n.stuck = true), Weight::Bad);
    assert_eq!(calm(|n| n.blocks = 0), Weight::Bad, "the device never asked for anything");
    // the screen doesn't stop a show
    assert_eq!(calm(|n| n.pics = 20.0), Weight::Look);
    assert_eq!(calm(|n| n.pic_max = 2000.0), Weight::Look);
    assert_eq!(calm(|n| n.look_max = 900.0), Weight::Look);
    // other apps can be closed, heat can't
    let bad = Numbers { gaps: 40, ..good.calm.clone() };
    assert_eq!(a.bench_head(&Report { busy: bad.clone(), ..good.clone() }).0, Weight::Look);
    assert_eq!(a.bench_head(&Report { hot: Some(bad), ..good.clone() }).0, Weight::Bad);
    let slow = said(&a, &Report { prep: 10.0, ..good.clone() });
    assert_eq!((slow.0, slow.1[0].1.as_str()), (Weight::Look, "Getting a whole setlist ready takes about 75 min"));
    for end in [End::Failed("no room".into()), End::Crashed("signal 6".into()), End::Hung] {
        let l = said(&a, &Report { end: end.clone(), ..Default::default() });
        assert_eq!((l.0, l.1.len()), (Weight::Bad, 1), "{end:?} is all there is to say");
    }
    // what is only worth knowing comes last
    assert_eq!(said(&a, &good).1.last().unwrap().0, Weight::Note);
    assert_eq!(said(&a, &Report { calm: Numbers { pic_max: 1500.0, ..good.calm.clone() }, ..good.clone() }).1[0].1, "The app stood still for a moment: 1.5 s at worst");
    // everything is in the text that is sent to somebody
    let t = a.bench_text(&good);
    assert!(t.contains("This computer is up to a show") && t.contains("[OK]") && t.contains("\"prep\": 900.0"), "{t}");
}
#[test]
fn the_test_is_never_in_the_way_of_a_show() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        let t = Instant::now();
        while a.due().is_some() || a.set.songs.is_empty() {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 90);
        }
        h.press(&mut a, "Before the show");
        h.press(&mut a, "Is this computer up to it?…");
        assert!(a.bench.win && !a.check_win);
        // with an answer in it as well
        a.bench.last = Some(Report::sample("benched-look"));
        (0..3).for_each(|_| drop(h.see(&mut a)));
        for w in ["Short test, about 2 min", "Long test, about 15 min", "Copy all of it"] {
            let l = h.see(&mut a);
            let (_, r, _) = l.iter().find(|x| x.0 == w).unwrap_or_else(|| panic!("{w} at {size:?}"));
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(*r), "{w} is whole at {size:?}");
        }
        a.act(Action::PlayPause);
        let t = Instant::now();
        while !a.playing() {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 10);
        }
        assert!(h.see(&mut a).iter().any(|x| x.0 == "Stop the song or the metronome first"));
        a.go_on_stage();
        assert!(!a.bench.win, "it isn't there on stage");
        healthy(&a);
    }
}
/// The test runs as another program, and whatever becomes of that, there is an answer and nothing stays behind.
#[cfg(unix)]
#[test]
fn another_app_that_goes_wrong() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let start = |app: &str| Run::with(std::path::Path::new(app), Plan::new(false, &Settings::default())).unwrap();
    let dir = data_dir().join("machine-test");
    let end = |mut r: Run| {
        let t = Instant::now();
        loop {
            if let Some(e) = r.look() {
                return e;
            }
            assert!(t.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    assert_eq!(end(start("/usr/bin/true")), None, "stopped by the person: no answer");
    assert!(!dir.exists());
    assert!(matches!(end(start("/usr/bin/false")).unwrap().end, End::Crashed(_)));
    assert!(Run::with(std::path::Path::new("/nobody/made/this"), Plan::new(false, &Settings::default())).is_err() && !dir.exists());
    // one that never ends goes with the window
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    let mut run = start("/bin/cat");
    assert!(dir.join("plan.json").exists() && run.look().is_none());
    (a.bench.win, a.bench.run) = (true, Some(run));
    assert!(h.see(&mut a).iter().any(|x| x.0 == "Stop the test"));
    a.bench.win = false;
    h.see(&mut a);
    assert!(a.bench.run.is_none() && !dir.exists());
    // too long is an answer too
    let mut run = start("/bin/cat");
    run.since = Instant::now().checked_sub(Duration::from_secs(4000)).unwrap();
    assert_eq!(end(run).unwrap().end, End::Hung);
    assert!(!dir.exists());
}
/// Nothing but stopping it can be done while a test runs: a song that somebody stopped would count against the computer.
#[cfg(unix)]
#[test]
fn nothing_can_be_pressed_meanwhile() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (size, view) in [(vec2(1366.0, 900.0), ""), (vec2(1060.0, 640.0), "settings"), (vec2(1366.0, 900.0), "sections")] {
        let (mut h, mut a) = Hand::new(size);
        let t = Instant::now();
        while a.due().is_some() || a.set.songs.is_empty() || !a.busy.is_empty() {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 90);
        }
        a.preview(view);
        h.see(&mut a);
        (a.bench.win, a.bench.run) = (true, Some(Run::with(std::path::Path::new("/bin/cat"), Plan::new(false, &a.st)).unwrap()));
        let stop = h.see(&mut a).into_iter().find(|x| x.0 == "Stop the test").unwrap().1.expand(14.0);
        let (set, st) = (a.set.clone(), a.st.clone());
        let mut seed = 5u32;
        let mut n = |max: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % max
        };
        let keys = [Key::Space, Key::Enter, Key::M, Key::S, Key::ArrowRight, Key::ArrowLeft, Key::Escape, Key::Backspace, Key::Num1, Key::Tab];
        for _ in 0..400 {
            let pos = pos2(n(size.x as u32) as f32, n(size.y as u32) as f32);
            if stop.contains(pos) {
                continue;
            }
            match n(4) {
                0 => {
                    let key = keys[n(keys.len() as u32) as usize];
                    let k = |pressed| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE };
                    h.frame(&mut a, vec![k(true), egui::Event::Text("x".into())]);
                    h.frame(&mut a, vec![k(false)]);
                }
                1 => drop(h.frame(&mut a, vec![egui::Event::PointerMoved(pos), egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(30.0, -40.0), modifiers: Modifiers::NONE }])),
                2 => {
                    // pulled, as a fader is
                    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
                    h.frame(&mut a, vec![egui::Event::PointerMoved(pos), b(pos, true)]);
                    h.frame(&mut a, vec![egui::Event::PointerMoved(pos + vec2(20.0, 60.0))]);
                    h.frame(&mut a, vec![b(pos + vec2(20.0, 60.0), false)]);
                }
                _ => h.press_at(&mut a, pos),
            }
            assert!(a.bench.run.is_some() && !a.live_now() && a.cur == 0, "{view}: still testing, and nothing plays");
        }
        assert!(a.set == set && a.st == st, "{view}: nothing was changed");
        h.press(&mut a, "Stop the test");
        assert!(a.bench.run.is_none());
        // and then everything works again
        a.bench.win = false;
        h.see(&mut a);
        h.frame(&mut a, vec![egui::Event::Key { key: Key::Space, physical_key: Some(Key::Space), pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        let t = Instant::now();
        while !a.playing() {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 5, "{view}: Space starts the song");
        }
    }
}
/// The real thing, in a window of its own, shorter than usual. `cargo build` first: it is that app that runs.
#[test]
#[ignore]
fn bench_whole() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(if cfg!(windows) { "target/debug/livestems.exe" } else { "target/debug/livestems" });
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    let go = |h: &mut Hand, a: &mut App, drag: f64| {
        a.bench.win = true;
        a.bench.run = Some(Run::with(&app, Plan { part: 4.0, tracks: 16, drag, ..Plan::new(false, &Settings::default()) }).unwrap());
        while a.bench.run.is_some() {
            h.see(a);
            std::thread::sleep(Duration::from_millis(50));
        }
        a.bench.last.take().unwrap()
    };
    let r = go(&mut h, &mut a, 0.0);
    println!("{}\n{}", a.bench_text(&r), r.trace);
    assert!(r.trace.contains("kept busy") && r.trace.lines().count() > 10 && std::fs::read_dir(data_dir().join("machine-tests")).map_or(true, |l| l.count() > 0));
    assert!(r.end == End::Done && r.calm.blocks > 100 && !r.calm.stuck && r.prep > 1.0);
    let r = go(&mut h, &mut a, 150.0);
    assert_eq!(a.bench_head(&r).0, Weight::Bad, "sound that takes longer to make than to play is noticed");
    assert!(!data_dir().join("machine-test").exists());
}
