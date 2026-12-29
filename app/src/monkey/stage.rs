//! Stage mode: into it, out of it, and what can't be done in between.
use super::*;
use crate::app::check::Weight;

fn ready(a: &mut App) {
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40);
    }
}
/// The songs without what may be moved during a show: levels, mutes, solos and the pad.
fn songs(a: &App) -> Vec<Song> {
    let plain = Song::default();
    let mut l = a.set.songs.clone();
    for s in &mut l {
        (s.master, s.buses, s.pad_key, s.pad_sound) = (plain.master, plain.buses.clone(), None, None);
        (s.click_vols, s.click_vols_8) = (plain.click_vols, plain.click_vols_8);
        (s.click_off, s.click_off_8) = (plain.click_off, plain.click_off_8);
        s.tracks.iter_mut().for_each(|t| (t.vol, t.mute, t.solo) = (1.0, false, false));
    }
    l
}
/// What is left to do before a show can be read off the key, without opening the window.
#[test]
fn the_key_to_the_check_says_how_things_stand() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        ready(&mut a);
        let sign = |h: &mut Hand, a: &mut App| {
            // it comes round by itself
            std::thread::sleep(Duration::from_millis(550));
            let l = h.see(a);
            let k = l.iter().find(|x| x.0 == "Before the show").unwrap().1;
            assert!(l.iter().all(|x| x.0 == "Before the show" || !x.1.shrink(1.0).intersects(k)), "nothing lies on the words");
            a.verdict()
        };
        assert_eq!(sign(&mut h, &mut a), Weight::Bad, "no sound device");
        a.preview("ready");
        assert_eq!(sign(&mut h, &mut a), Weight::Good, "{:?}", a.found.0);
        // muted on purpose, perhaps: nothing to do about it
        a.set.songs[0].tracks[0].mute = true;
        assert_eq!(sign(&mut h, &mut a), Weight::Good);
        a.st.auto_pan = false;
        assert_eq!(sign(&mut h, &mut a), Weight::Look, "the click is with the music");
        a.set.songs[2].tracks[1].solo = true;
        assert_eq!(sign(&mut h, &mut a), Weight::Bad, "the worst one counts");
        // the pointer resting on it brings up what there is to do
        let at = h.see(&mut a).into_iter().find(|x| x.0 == "Before the show").unwrap().1.center();
        h.frame(&mut a, vec![egui::Event::PointerMoved(at)]);
        (0..40).for_each(|_| drop(h.frame(&mut a, vec![])));
        let l = h.see(&mut a);
        for w in ["1 to put right first", "Solo is still on: everything else is silent"] {
            let (_, r, _) = l.iter().find(|x| x.0 == w).unwrap_or_else(|| panic!("{w} at {size:?}"));
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(*r), "{w} is whole at {size:?}");
        }
        // put right in the window, and the key knows
        h.press(&mut a, "Before the show");
        h.press(&mut a, "Turn all solos off");
        // the list is gone through again every 50 ms, and the row below moves up then
        std::thread::sleep(Duration::from_millis(60));
        h.press(&mut a, "Split left/right");
        a.check_win = false;
        assert_eq!(sign(&mut h, &mut a), Weight::Good);
    }
}
#[test]
fn stage_is_entered_and_left_by_hand() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        ready(&mut a);
        let on_screen = |h: &mut Hand, a: &mut App, what: &str| h.see(a).iter().any(|x| x.0 == what);
        h.press(&mut a, "Before the show");
        h.press(&mut a, "Go on stage");
        assert!(a.stage && !a.check_win);
        assert!(on_screen(&mut h, &mut a, "Stage mode") && !on_screen(&mut h, &mut a, "EDIT") && !on_screen(&mut h, &mut a, "Add song"));
        // the big line: where the song is and what follows
        let s = a.set.songs[0].clone();
        a.seek(s.section_start(2));
        let t = Instant::now();
        while a.elem() != 2 {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 10);
        }
        let l = h.see(&mut a);
        let bars = (s.sections[2].len() / s.tempos[0].bar_secs()).round().to_string();
        for w in [&s.sections[2].title(), &s.sections[3].title(), &bars, "bars left", &format!("Next song: {}", a.set.songs[1].title)] {
            let (_, r, clip) = l.iter().find(|x| x.0 == *w).unwrap_or_else(|| panic!("{w} at {size:?}, {:?}", a.ahead()));
            assert!(clip.contains_rect(*r) && Rect::from_min_size(Pos2::ZERO, size).contains_rect(*r), "{w} is whole at {size:?}: {r}");
        }
        // a press doesn't unlock it, and neither does letting go too early
        h.press(&mut a, "Hold to unlock");
        assert!(a.stage && a.toast.is_some());
        let at = h.see(&mut a).into_iter().find(|x| x.0 == "Hold to unlock").unwrap().1.center();
        let b = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for (frames, stays) in [(12, true), (18, false)] {
            h.frame(&mut a, vec![egui::Event::PointerMoved(at), b(true)]);
            (0..frames).for_each(|_| drop(h.frame(&mut a, vec![])));
            h.frame(&mut a, vec![b(false)]);
            assert_eq!(a.stage, stays, "after {frames} pictures");
        }
        assert!(on_screen(&mut h, &mut a, "EDIT") && !a.settings_win);
        healthy(&a);
    }
}
#[test]
fn faders_dont_jump_on_stage() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    ready(&mut a);
    h.see(&mut a);
    let id = a.set.songs[0].tracks[1].id;
    let vol = |a: &App| a.set.songs[0].tracks[1].vol;
    let at = h.ctx.read_response(Id::new(("ch", Target::Track(id)))).unwrap().rect.center();
    let twice = |h: &mut Hand, a: &mut App| {
        a.set_value(Target::Track(id), 0.4);
        h.press_at(a, at);
        for pressed in [true, false] {
            h.frame(a, vec![egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        h.see(a);
    };
    twice(&mut h, &mut a);
    assert_eq!(vol(&a), 1.0, "two taps are full volume in the studio");
    a.go_on_stage();
    h.see(&mut a);
    let at = h.ctx.read_response(Id::new(("ch", Target::Track(id)))).unwrap().rect.center();
    a.set_value(Target::Track(id), 0.4);
    h.press_at(&mut a, at);
    for pressed in [true, false] {
        h.frame(&mut a, vec![egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
    h.see(&mut a);
    assert_eq!(vol(&a), 0.4);
    // but it still moves by hand
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    std::thread::sleep(Duration::from_millis(5));
    (0..12).for_each(|_| drop(h.frame(&mut a, vec![])));
    h.frame(&mut a, vec![b(at, true)]);
    for k in 1..6 {
        h.frame(&mut a, vec![egui::Event::PointerMoved(at - vec2(0.0, k as f32 * 8.0))]);
    }
    h.frame(&mut a, vec![b(at - vec2(0.0, 40.0), false)]);
    assert!(vol(&a) > 0.45, "{}", vol(&a));
}
fn locked(seed: u64, size: Vec2, skin: usize) {
    let (mut h, mut a) = Hand::new(size);
    a.st.skin = skin;
    ready(&mut a);
    // something to undo, a menu and a window that were left open
    a.set.title = "Sunday".into();
    a.set.songs[0].title = "Changed".into();
    a.set.songs[0].tracks.iter_mut().filter(|t| t.bus == B_LOOPS).for_each(|t| t.bus = B_DRUMS);
    h.see(&mut a);
    (a.edit, a.settings_win, a.tempo_open, a.song_win) = (Edit::Sections, true, true, Some(a.set.songs[1].id));
    a.open_about();
    h.see(&mut a);
    a.go_on_stage();
    let (before, title) = (songs(&a), a.set.title.clone());
    let keys = [Key::Space, Key::Enter, Key::Home, Key::F, Key::P, Key::L, Key::I, Key::T, Key::M, Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Num2, Key::Escape, Key::Tab, Key::Backspace, Key::Delete];
    let mut r = Rng(seed);
    let start = Instant::now();
    let (mut n, mut played, mut at) = (0, 0, pos2(100.0, 100.0));
    while start.elapsed().as_secs() < 10 && n < 6000 {
        n += 1;
        let m = Modifiers::NONE;
        let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: m };
        match r.n(9) {
            0 => drop(h.frame(&mut a, vec![egui::Event::Key { key: keys[r.n(keys.len())], physical_key: None, pressed: true, repeat: false, modifiers: m }])),
            1 => {
                let modifiers = if r.n(2) == 0 { Modifiers::COMMAND | Modifiers::SHIFT } else { Modifiers::COMMAND };
                h.frame(&mut a, vec![egui::Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers }]);
            }
            2 => {
                let to = at + vec2(r.n(300) as f32 - 150.0, r.n(200) as f32 - 100.0);
                h.frame(&mut a, vec![egui::Event::PointerMoved(at), b(at, true)]);
                h.frame(&mut a, vec![egui::Event::PointerMoved(at.lerp(to, 0.5))]);
                h.frame(&mut a, vec![egui::Event::PointerMoved(to)]);
                h.frame(&mut a, vec![b(to, false)]);
            }
            3 => a.act(Action::all()[r.n(Action::all().len())]),
            4 => {
                // two quick ones on the same spot
                for pressed in [true, false, true, false] {
                    h.frame(&mut a, vec![b(at, pressed)]);
                }
            }
            _ => {
                at = pos2(r.n(size.x as usize) as f32, r.n(size.y as usize) as f32);
                h.frame(&mut a, vec![egui::Event::PointerMoved(at)]);
                h.frame(&mut a, vec![b(at, true)]);
                h.frame(&mut a, vec![b(at, false)]);
            }
        }
        played += a.playing() as usize;
        healthy(&a);
        assert!(a.stage && a.confirm.is_none() && a.edit == Edit::Off, "still locked, without a question in the way");
        assert!(!(a.settings_win || a.set_win || a.lib_win || a.check_win || a.tempo_open) && a.song_win.is_none() && a.bare.is_none() && a.form.is_none() && a.intake.is_none() && a.about.is_none() && a.new_list.is_none());
    }
    let after = songs(&a);
    for (x, y) in before.iter().zip(&after) {
        assert!(x == y, "{} is as it was", x.title);
    }
    assert_eq!((before.len(), title), (after.len(), a.set.title.clone()));
    assert!(n > 200 && played > n / 20, "enough was tried: {n}, {played} while playing");
    println!("{n} random actions on stage at {size:?}, {played} while playing");
}
#[test]
fn locked_wide() {
    locked(0x9e3779b97f4a7c15, vec2(1366.0, 900.0), 0);
}
#[test]
fn locked_small() {
    locked(0xd1b54a32d192ed03, vec2(1060.0, 640.0), 0);
}
#[test]
fn locked_in_the_other_skins() {
    std::thread::scope(|s| {
        s.spawn(|| locked(0x9e6c63d0876a9a47, vec2(1366.0, 900.0), 1));
        s.spawn(|| locked(0xc2b2ae3d27d4eb4f, vec2(1060.0, 640.0), 2));
    });
}
