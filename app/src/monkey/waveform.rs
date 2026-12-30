//! Hands on the waveform and the sections.
use super::*;

/// Two taps on the waveform while the song plays: queued, taken back, repeated, and on time.
#[test]
fn sections_change_with_two_taps() {
    let ctx = Context::default();
    crate::style(&ctx);
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    a.set = crate::sound::synth::demo_setlist(&std::env::temp_dir().join("livestems-taps")).unwrap();
    let mut time = 0.0;
    let mut frame = |a: &mut App, dt: f64, events: Vec<egui::Event>| {
        time += dt;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 900.0))), time: Some(time), events, focused: true, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            a.tick();
            a.screen(ctx);
        });
        // the player runs in real time beside this
        std::thread::sleep(Duration::from_millis(15));
    };
    let from = Instant::now();
    while !a.busy.is_empty() || from.elapsed().as_millis() < 300 {
        frame(&mut a, 0.05, vec![]);
        assert!(from.elapsed().as_secs() < 40, "the song gets ready");
    }
    // files that were never played before take a moment to get ready
    let from = Instant::now();
    let mut n = 0;
    while !a.playing() {
        if n % 10 == 0 {
            a.act(Action::PlayPause);
        }
        n += 1;
        frame(&mut a, 0.05, vec![]);
        assert!(from.elapsed().as_secs() < 40, "it plays");
    }
    // well inside the second section
    let end = a.set.songs[0].section_start(2);
    a.seek(end - 6.0);
    let from = Instant::now();
    while a.elem() != 1 {
        frame(&mut a, 0.05, vec![]);
        assert!(from.elapsed().as_secs() < 5, "it moves there");
    }
    // `gap` seconds between the taps, or only one tap
    let mut tap = |a: &mut App, i: usize, gap: Option<f64>| {
        a.scroll = Some(a.set.songs[0].section_start(i));
        frame(a, 1.0, vec![]);
        let r = ctx.read_response(Id::new("wave")).expect("on screen").rect;
        let pos = pos2(r.left() + 75.0 + 14.0, r.center().y);
        let b = |pressed| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        frame(a, 0.05, b(true));
        frame(a, 0.05, b(false));
        if let Some(g) = gap {
            frame(a, g - 0.05, b(true));
            frame(a, 0.05, b(false));
        }
        for _ in 0..2 {
            frame(a, 0.05, vec![]);
        }
        use std::sync::atomic::Ordering::Relaxed;
        (a.elem(), a.audio.sh.enq.load(Relaxed), a.audio.sh.looping.load(Relaxed))
    };
    assert_eq!(tap(&mut a, 3, None), (1, -1, 0), "one tap does nothing");
    assert_eq!(tap(&mut a, 3, Some(0.8)), (1, -1, 0), "nor do two slow ones");
    assert_eq!(tap(&mut a, 3, Some(0.3)), (1, 3, 0), "two taps queue it, and the song goes on");
    assert_eq!(tap(&mut a, 3, Some(0.2)), (1, -1, 0), "twice more takes it back");
    assert_eq!(tap(&mut a, 1, Some(0.2)), (1, -1, 1), "the one playing repeats");
    assert_eq!(tap(&mut a, 1, Some(0.2)), (1, -1, 0), "and is let go");
    tap(&mut a, 1, Some(0.2));
    assert_eq!(tap(&mut a, 3, Some(0.2)), (1, 3, 0), "another section ends the repeat");
    let from = Instant::now();
    while a.elem() == 1 {
        let left = end - a.now();
        std::thread::sleep(Duration::from_millis(5));
        assert!(left > -0.05 && from.elapsed().as_secs() < 8, "it leaves at the end");
    }
    assert_eq!(a.elem(), 3, "straight to the queued one");
    assert!(a.now() - a.set.songs[0].section_start(3) < 0.1, "from its first beat");
}
/// Dragged by hand, the strokes of the waveform move with the song under the finger, on any screen and at any size,
/// and everything stays where it was let go.
#[test]
fn waveform_is_dragged_as_one() {
    for (dots, zoom) in [(1.0f32, 1.0), (2.0, 1.0), (2.0, 2.7)] {
        let ctx = Context::default();
        crate::style(&ctx);
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
        a.set = crate::sound::synth::demo_setlist(&std::env::temp_dir().join("livestems-detect")).unwrap();
        a.zoom = zoom;
        let mut time = 0.0;
        // strokes in the middle of the window: (left edge, height)
        let line = std::cell::Cell::new(0.0f32);
        let mut frame = |a: &mut App, events: Vec<egui::Event>| -> Vec<(f32, f32)> {
            time += 0.02;
            let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 900.0))), time: Some(time), events, focused: true, ..Default::default() };
            raw.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(dots);
            let out = ctx.run(raw, |ctx| {
                a.tick();
                a.screen(ctx);
            });
            // the playhead: the only thin upright bar as high as the whole row
            let bars: Vec<Rect> = out.shapes.iter().filter_map(|s| if let Shape::Rect(r) = &s.shape { Some(r.rect) } else { None }).filter(|r| (r.width() - 3.0).abs() < 0.01 && r.height() > 100.0 && r.left() < 1000.0).collect();
            if let [one] = bars[..] {
                line.set(one.center().x);
            }
            let mesh = out.shapes.iter().filter_map(|s| if let Shape::Mesh(m) = &s.shape { Some(m) } else { None }).max_by_key(|m| m.vertices.len()).expect("a waveform");
            mesh.vertices.chunks(4).map(|v| (v[0].pos.x, v[3].pos.y - v[0].pos.y)).filter(|x| (500.0..900.0).contains(&x.0)).collect()
        };
        let from = Instant::now();
        while !a.busy.is_empty() || a.due().is_some() {
            frame(&mut a, vec![]);
            std::thread::sleep(Duration::from_millis(5));
            assert!(from.elapsed().as_secs() < 40, "ready");
        }
        a.seek(20.0);
        while (a.now() - 20.0).abs() > 0.01 {
            frame(&mut a, vec![]);
        }
        let y = ctx.read_response(Id::new("wave")).expect("on screen").rect.center().y;
        let b = |x: f32, pressed| egui::Event::PointerButton { pos: pos2(x, y), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(&mut a, vec![egui::Event::PointerMoved(pos2(700.0, y))]);
        frame(&mut a, vec![b(700.0, true)]);
        let mut old = frame(&mut a, vec![egui::Event::PointerMoved(pos2(680.0, y))]);
        let (start, mut x, mut gone, mut seen) = (old.clone(), 680.0, 0.0f32, 0.0);
        // the same strokes, each as high as before, `by` further
        let same = |old: &[(f32, f32)], new: &[(f32, f32)], by: f32| {
            let mut inside = old.iter().filter(|o| (510.0..890.0).contains(&(o.0 + by))).peekable();
            inside.peek().is_some() && inside.all(|o| new.iter().any(|n| (n.0 - o.0 - by).abs() < 0.02 && (n.1 - o.1).abs() < 0.02))
        };
        for step in [-1.0f32, -3.0, -0.5, -0.5, -7.0, -2.0, 4.0, -1.0, 0.5, -1.5, -40.0, 11.0] {
            x += step;
            gone += step;
            let new = frame(&mut a, vec![egui::Event::PointerMoved(pos2(x, y))]);
            assert_eq!(line.get(), 75.0, "the playhead stays put");
            assert!((a.at() - 20.0).abs() > 0.0 && a.at() == a.scroll.unwrap(), "and shows the time under it");
            // half a point is no whole pixel on a plain screen
            if (gone * dots).fract() == 0.0 {
                assert!(same(&old, &new, gone - seen), "all strokes went {} along", gone - seen);
                (old, seen) = (new, gone);
            }
        }
        assert!(same(&start, &old, gone));
        // let go: nothing jumps, now or when the player has caught up
        for ev in std::iter::once(vec![b(x, false)]).chain((0..30).map(|_| vec![])) {
            let new = frame(&mut a, ev);
            assert!((-1..=1).any(|k| same(&old, &new, k as f32 / dots)), "it stays where it was let go");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(a.scroll.is_none() && a.landing.is_none() && a.now() > 20.0);
    }
}
/// Stopped, one tap anywhere on a section puts the playhead at its start, and a second quick one changes nothing.
#[test]
fn a_tap_goes_to_the_start_of_a_section() {
    let ctx = Context::default();
    crate::style(&ctx);
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    a.set = crate::sound::synth::demo_setlist(&std::env::temp_dir().join("livestems-detect")).unwrap();
    let mut time = 0.0;
    let mut frame = |a: &mut App, dt: f64, events: Vec<egui::Event>| {
        time += dt;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 900.0))), time: Some(time), events, focused: true, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            a.tick();
            a.screen(ctx);
        });
        std::thread::sleep(Duration::from_millis(12));
    };
    let from = Instant::now();
    while !a.busy.is_empty() || from.elapsed().as_millis() < 300 {
        frame(&mut a, 0.05, vec![]);
        assert!(from.elapsed().as_secs() < 40, "ready");
    }
    let s = a.set.songs[0].clone();
    for (edit, taps) in [(Edit::Off, 1), (Edit::Off, 2), (Edit::Off, 3), (Edit::Setlist, 1), (Edit::Midi, 1)] {
        a.edit = edit;
        a.seek(0.0);
        for _ in 0..6 {
            frame(&mut a, 0.5, vec![]);
        }
        let r = ctx.read_response(Id::new("wave")).expect("on screen").rect;
        let pos = pos2(700.0, r.center().y);
        let b = |pressed| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        // what is under the mouse before the song moves
        let spot = (pos.x - 75.0) as f64 / (crate::screen::ui::WAVE_PPS * a.zoom as f64 * s.ratio());
        let i = s.locate(spot).0;
        assert!(i > 0 && (spot - s.section_start(i)) > 0.5);
        for _ in 0..taps {
            frame(&mut a, 0.05, b(true));
            frame(&mut a, 0.05, b(false));
        }
        for _ in 0..6 {
            frame(&mut a, 0.05, vec![]);
        }
        let want = if edit == Edit::Midi { spot } else { s.section_start(i) };
        assert!((a.now() - want).abs() < 0.03 && a.elem() == i && !a.playing(), "{edit:?}, {taps} taps: {} for {want}", a.now());
    }
}
/// A real hand on the row of sections: dragging, changing one's mind, the two keys, and undo.
#[test]
fn sections_move_by_hand() {
    for (size, set) in [(vec2(1366.0, 900.0), 1), (vec2(1060.0, 640.0), 4)] {
        let ctx = Context::default();
        crate::style(&ctx);
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
        a.set = crate::sound::synth::demo_setlist(&std::env::temp_dir().join("livestems-detect")).unwrap();
        // the second time round the row is far longer than the window
        for _ in 1..set {
            let s = &mut a.set.songs[0];
            for i in 0..s.sections.len() {
                s.duplicate_section(i);
            }
        }
        a.edit = Edit::Sections;
        let mut time = 0.0;
        let mut frame = |a: &mut App, events: Vec<egui::Event>| {
            time += 0.05;
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(time), events, focused: true, ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                a.tick();
                a.screen(ctx);
            });
            ctx.tessellate(out.shapes, 1.0);
        };
        let ids = |a: &App| a.set.songs[0].sections.iter().map(|s| s.id).collect::<Vec<_>>();
        let place = |id: Id| ctx.read_response(id).expect("on screen").rect;
        let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for _ in 0..3 {
            frame(&mut a, vec![]);
        }
        let was = ids(&a);
        let block = |k: usize| place(Id::new(("order", was[k])));
        let mut drag = |a: &mut App, from: Pos2, to: Pos2| {
            frame(a, vec![egui::Event::PointerMoved(from)]);
            frame(a, vec![b(from, true)]);
            for k in 1..=4 {
                frame(a, vec![egui::Event::PointerMoved(from.lerp(to, k as f32 / 4.0))]);
            }
            frame(a, vec![b(to, false)]);
            for _ in 0..3 {
                frame(a, vec![]);
            }
        };
        // the second one to just after the fourth
        let (from, to) = (block(1).center(), block(3).right_center());
        drag(&mut a, from, to);
        let mut want = was.clone();
        let x = want.remove(1);
        want.insert(3, x);
        assert_eq!(ids(&a), want);
        assert_eq!(a.sel_sec, Some(x), "what was moved stays chosen");
        a.undo(true);
        assert_eq!(ids(&a), was, "one step back undoes it");
        drag(&mut a, pos2(4.0, 4.0), pos2(4.0, 4.0));
        // a small slip, or letting go away from the row, moves nothing
        let from = block(1).center();
        drag(&mut a, from, from + vec2(9.0, 0.0));
        drag(&mut a, from, block(3).right_center() - vec2(0.0, 160.0));
        assert_eq!(ids(&a), was);
        // a tap chooses; the keys then move it one place and back
        drag(&mut a, from, from);
        assert_eq!((a.sel_sec, ids(&a)), (Some(was[1]), was.clone()));
        let k = place(Id::new(("move", 1usize))).center();
        drag(&mut a, k, k);
        want = was.clone();
        want.swap(1, 2);
        assert_eq!(ids(&a), want);
        // pressed twice in a row, each press can be undone by itself
        drag(&mut a, k, k);
        a.undo(true);
        assert_eq!(ids(&a), want);
        let k = place(Id::new(("move", 0usize))).center();
        drag(&mut a, k, k);
        assert_eq!(ids(&a), was);
        healthy(&a);
    }
}
/// Dragged while it plays, the song stays where it was put for three seconds and then goes back to the playhead.
#[test]
fn looking_ahead_goes_back_by_itself() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    while !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.see(&mut a);
    // as if it played, but standing still: the player that runs here would write over it
    a.audio.sh = std::sync::Arc::new(crate::sound::engine::Shared::new());
    a.audio.sh.playing.store(true, std::sync::atomic::Ordering::Relaxed);
    let y = h.ctx.read_response(Id::new("wave")).unwrap().rect.center().y;
    let b = |x: f32, pressed| egui::Event::PointerButton { pos: pos2(x, y), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let drag = |h: &mut Hand, a: &mut App| {
        h.frame(a, vec![egui::Event::PointerMoved(pos2(900.0, y))]);
        h.frame(a, vec![b(900.0, true)]);
        for k in 1..=5 {
            h.frame(a, vec![egui::Event::PointerMoved(pos2(900.0 - 60.0 * k as f32, y))]);
        }
        h.frame(a, vec![b(600.0, false)]);
    };
    // a frame here is 0.05 s
    let wait = |h: &mut Hand, a: &mut App, secs: f64| (0..(secs / 0.05).round() as usize).for_each(|_| drop(h.frame(a, vec![])));
    let start = h.see(&mut a);
    drag(&mut h, &mut a);
    let there = a.scroll.expect("looks ahead");
    assert!(there > 1.0);
    wait(&mut h, &mut a, 2.8);
    assert_eq!(a.scroll, Some(there), "not yet");
    // another drag gives it three more
    drag(&mut h, &mut a);
    let there = a.scroll.unwrap();
    wait(&mut h, &mut a, 2.8);
    assert_eq!(a.scroll, Some(there));
    // held still under the finger it waits as long as that takes
    h.frame(&mut a, vec![b(600.0, true)]);
    wait(&mut h, &mut a, 8.0);
    assert_eq!(a.scroll, Some(there));
    h.frame(&mut a, vec![b(600.0, false)]);
    wait(&mut h, &mut a, 3.6);
    assert_eq!(a.scroll, None, "back at the playhead");
    let names = |l: &[(String, Rect, Rect)]| l.iter().filter(|x| x.0 == "Verse 1" || x.0 == "Back to playhead").map(|x| (x.0.clone(), x.1.left().round() as i32)).collect::<Vec<_>>();
    assert_eq!(names(&h.see(&mut a)), names(&start), "and so is the picture");
    // the button does it at once
    drag(&mut h, &mut a);
    h.press(&mut a, "Back to playhead");
    wait(&mut h, &mut a, 0.5);
    assert_eq!(a.scroll, None);
    // caught while it slides back, it stays there
    drag(&mut h, &mut a);
    let there = a.scroll.unwrap();
    wait(&mut h, &mut a, 3.15);
    h.frame(&mut a, vec![b(600.0, true)]);
    let caught = a.scroll.expect("still on its way");
    assert!(caught > 0.0 && caught < there, "{caught} of {there}");
    h.frame(&mut a, vec![b(600.0, false)]);
    wait(&mut h, &mut a, 2.0);
    assert_eq!(a.scroll, Some(caught));
}
/// The size of the waveform is how tall it is, and all of the difference goes to the faders; two fingers bring it closer.
#[test]
fn waveform_height_makes_room_for_faders() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut seen = vec![];
        for k in 0..3 {
            a.st.wave_size = k;
            h.see(&mut a);
            let wave = h.ctx.read_response(Id::new("wave")).unwrap().rect;
            let fader = h.ctx.read_response(Id::new("master")).unwrap().rect.height();
            seen.push((wave.height(), fader, wave.bottom()));
        }
        assert!(seen[0].0 < seen[1].0 && seen[1].0 < seen[2].0, "{seen:?}");
        assert!(seen[0].1 > seen[1].1 + 30.0 && seen[1].1 >= seen[2].1 && seen[2].1 > 40.0, "{seen:?}");
        // the height leaves the zoom alone, and a pinch leaves the height alone
        assert_eq!(a.zoom, 1.0);
        let at = h.ctx.read_response(Id::new("wave")).unwrap().rect;
        h.frame(&mut a, vec![egui::Event::PointerMoved(at.center())]);
        h.frame(&mut a, vec![egui::Event::Zoom(1.5)]);
        h.see(&mut a);
        assert!((a.zoom - 1.5).abs() < 1e-3, "{}", a.zoom);
        assert_eq!(h.ctx.read_response(Id::new("wave")).unwrap().rect, at);
    }
    // settings from before keep the width that was on screen
    let old = |k: u8| {
        let mut v = serde_json::to_value(Settings { device: Some("-".into()), wave_size: k, ..Default::default() }).unwrap();
        v.as_object_mut().unwrap().remove("wave_zoom");
        let a = App::new(true, Some(serde_json::from_value(v).unwrap()));
        (a.st.wave_size, a.zoom)
    };
    assert_eq!([old(0), old(1), old(2)], [(0, 0.4375), (1, 1.0), (2, 2.25)]);
}
/// With snapping on, the song comes to rest on the start of a bar however it is moved, and only when a hand moved it.
#[test]
fn a_dragged_song_snaps_to_the_bar() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    let from = Instant::now();
    while !a.busy.is_empty() || a.due().is_some() {
        h.frame(&mut a, vec![]);
        std::thread::sleep(Duration::from_millis(5));
        assert!(from.elapsed().as_secs() < 40, "ready");
    }
    let s = a.set.songs[0].clone();
    let bar = s.tempos[0].bar_secs();
    let pps = crate::screen::ui::WAVE_PPS * s.ratio();
    let on_bar = |t: f64| (s.bar_near(t, None) - t).abs() < 1e-3;
    let y = h.ctx.read_response(Id::new("wave")).unwrap().rect.center().y;
    let b = |p: Pos2, pressed| egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let put = |h: &mut Hand, a: &mut App, t: f64| {
        a.seek(t);
        let from = Instant::now();
        while (a.now() - t).abs() > 1e-3 {
            h.frame(a, vec![]);
            std::thread::sleep(Duration::from_millis(2));
            assert!(from.elapsed().as_secs() < 5, "{} for {t}", a.now());
        }
    };
    // `n` pictures of 0.05 s, with time for the player to follow
    let wait = |h: &mut Hand, a: &mut App, n: usize| (0..n).for_each(|_| {
        h.frame(a, vec![]);
        std::thread::sleep(Duration::from_millis(8));
    });
    let drag = |h: &mut Hand, a: &mut App, secs: f64| {
        let by = -(secs * pps) as f32;
        h.frame(a, vec![egui::Event::PointerMoved(pos2(700.0, y))]);
        h.frame(a, vec![b(pos2(700.0, y), true)]);
        // in two steps: the first few points decide whether it is a press or a drag, and are lost when they come one by one
        for k in [0.5, 1.0] {
            h.frame(a, vec![egui::Event::PointerMoved(pos2(700.0 + by * k, y))]);
        }
        h.frame(a, vec![b(pos2(700.0 + by, y), false)]);
    };
    let start = s.section_start(2);
    // off, it stays right where it was let go
    put(&mut h, &mut a, start);
    drag(&mut h, &mut a, bar * 1.3);
    wait(&mut h, &mut a, 8);
    assert!((a.now() - start - bar * 1.3).abs() < 0.05 && !on_bar(a.now()), "{}", a.now());
    // the switch is in the View menu
    let row = h.see(&mut a).into_iter().find(|x| x.0.contains(" / 0") || x.0.contains(" / 1") || x.0.contains(" / 2")).expect("the clock").1.center().y;
    h.press_at(&mut a, pos2(1255.0, row));
    h.press(&mut a, "Snap to bar starts when dragging");
    assert!(a.st.snap);
    h.frame(&mut a, vec![egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    wait(&mut h, &mut a, 3);
    // a drag goes to the nearest one, on or back; the hand is followed until it lets go
    for (by, bars) in [(1.3, 1.0), (1.7, 2.0), (0.3, 0.0), (-0.6, -1.0), (-2.4, -2.0)] {
        put(&mut h, &mut a, start);
        drag(&mut h, &mut a, bar * by);
        assert!((a.scroll.unwrap() - start - bar * by).abs() < 0.05, "{by} bars: the picture is still under the hand, at {:?} from {start}", a.scroll);
        assert!((a.at() - start - bar * bars).abs() < 1e-6, "but the clock and the player are on the bar");
        wait(&mut h, &mut a, 1);
        let mid = a.landing.expect("on its way");
        assert!(mid.from != mid.to);
        wait(&mut h, &mut a, 8);
        assert!((a.now() - start - bar * bars).abs() < 1e-3 && a.scroll.is_none() && a.pushed.is_none(), "{by} bars: {} from {start}", a.now());
        assert_eq!(a.elem(), s.locate(start + bar * bars + 1e-3).0);
    }
    // one step of a wheel is less than half a bar and still goes on to the next, but a tremble does not
    let wheel = |x: f32| egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(x, 0.0), modifiers: Modifiers::NONE };
    put(&mut h, &mut a, start);
    h.frame(&mut a, vec![egui::Event::PointerMoved(pos2(700.0, y))]);
    for (by, bars) in [(-26.0f32, 1.0), (-26.0, 2.0), (26.0, 1.0), (-5.0, 1.0), (5.0, 1.0)] {
        assert!((by.abs() as f64) < bar * pps / 2.0);
        h.frame(&mut a, vec![wheel(by)]);
        wait(&mut h, &mut a, 22);
        assert!((a.now() - start - bar * bars).abs() < 1e-3 && a.scroll.is_none(), "wheel {by}: {} from {start}", a.now());
    }
    // steps close together add up from where the hand is, not from the bar
    put(&mut h, &mut a, start);
    for _ in 0..12 {
        h.frame(&mut a, vec![wheel(-(bar * pps / 4.0) as f32)]);
        h.frame(&mut a, vec![]);
    }
    wait(&mut h, &mut a, 22);
    assert!((a.now() - start - bar * 3.0).abs() < 1e-3, "{} from {start}", a.now());
    // the thin line under the song
    let mini = h.ctx.read_response(Id::new("mini")).unwrap().rect;
    for x in [0.31f32, 0.62, 0.0] {
        let p = |k: f32| pos2(mini.left() + mini.width() * k, mini.center().y);
        h.frame(&mut a, vec![egui::Event::PointerMoved(p(0.5))]);
        h.frame(&mut a, vec![b(p(0.5), true)]);
        for k in 1..=4 {
            h.frame(&mut a, vec![egui::Event::PointerMoved(p(0.5 + (x - 0.5) * k as f32 / 4.0))]);
        }
        h.frame(&mut a, vec![b(p(x), false)]);
        wait(&mut h, &mut a, 10);
        assert!(on_bar(a.now()) && (a.now() - x as f64 * s.map_len()).abs() < bar * 0.6 + 0.2 && a.scroll.is_none(), "{x}: {}", a.now());
    }
    // a place that no hand went to is left alone: a cue on the third beat stays there
    a.bring(start + bar * 0.5);
    wait(&mut h, &mut a, 10);
    assert!((a.now() - start - bar * 0.5).abs() < 1e-3);
    // while it plays, a drag only looks ahead
    a.audio.sh = std::sync::Arc::new(crate::sound::engine::Shared::new());
    a.audio.sh.playing.store(true, std::sync::atomic::Ordering::Relaxed);
    drag(&mut h, &mut a, bar * 1.3);
    let there = a.scroll.unwrap();
    wait(&mut h, &mut a, 10);
    assert!(a.scroll == Some(there) && !on_bar(there) && a.landing.is_none());
}
