//! Another song picked while one plays: looked at, given a place to begin at, and gone over to.
use super::*;
use std::sync::atomic::Ordering::Relaxed;

fn b(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}
fn until(h: &mut Hand, a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !ok(a) {
        h.frame(a, vec![]);
        std::thread::sleep(Duration::from_millis(3));
        assert!(t.elapsed().as_secs() < 40, "{what}: song {} at {}, {:?}", a.cur, a.now(), a.peek);
    }
}
/// The first song plays, from its second section on.
fn playing(size: Vec2) -> (Hand, App) {
    let (mut h, mut a) = Hand::new(size);
    until(&mut h, &mut a, "ready", |a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "plays", |a| a.playing());
    let t = a.set.songs[0].section_start(1);
    a.seek(t);
    until(&mut h, &mut a, "there", |a| a.elem() == 1);
    (h, a)
}
/// Pictures of 0.05 s each, by the picture's own clock.
fn wait(h: &mut Hand, a: &mut App, secs: f64) {
    (0..(secs / 0.05).round() as usize).for_each(|_| drop(h.frame(a, vec![])));
}
fn rect(h: &Hand, id: &'static str) -> Option<Rect> {
    h.ctx.viewport(|v| v.prev_pass.widgets.get(Id::new(id)).map(|w| w.rect))
}
/// Presses a song's card. Its name also stands on the waveform, further down.
fn card(h: &mut Hand, a: &mut App, name: &str) {
    let r = h.see(a).into_iter().find(|x| x.0 == name).expect("on its card").1;
    h.press_at(a, r.center());
}
fn drag(h: &mut Hand, a: &mut App, by: f32) {
    let from = rect(h, "peek").expect("on screen").center();
    h.frame(a, vec![egui::Event::PointerMoved(from)]);
    h.frame(a, vec![b(from, true)]);
    for k in [0.5, 1.0] {
        h.frame(a, vec![egui::Event::PointerMoved(from + vec2(by * k, 0.0))]);
    }
    h.frame(a, vec![b(from + vec2(by, 0.0), false)]);
}

#[test]
fn a_picked_song_left_alone_makes_way_again() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = playing(size);
        h.see(&mut a);
        let (wave, fader) = (rect(&h, "wave").unwrap(), rect(&h, "master").unwrap());
        card(&mut h, &mut a, "Slow River");
        assert!(a.pending == Some(1) && a.peeked().is_some_and(|k| !k.chosen) && a.cur == 0);
        wait(&mut h, &mut a, 0.5);
        // the one that plays is still there, but lower than the other, and nothing else has moved
        let (strip, low) = (rect(&h, "strip").unwrap(), rect(&h, "peek").unwrap());
        assert!(rect(&h, "wave").is_none() && strip.height() >= 28.0 && low.height() > strip.height() && strip.bottom() <= low.top(), "{strip:?} {low:?}");
        assert!(strip.top() >= wave.top() - 0.5 && low.bottom() <= wave.bottom() + 0.5);
        assert_eq!(rect(&h, "master").unwrap(), fader, "a hand on a fader keeps it");
        wait(&mut h, &mut a, 4.2);
        assert!(a.peeked().is_some(), "not yet");
        wait(&mut h, &mut a, 0.8);
        assert!(a.peeked().is_none() && rect(&h, "wave") == Some(wave) && rect(&h, "strip").is_none());
        assert!(a.pending == Some(1) && a.playing() && a.cur == 0, "it goes on waiting");
        // picked again it is shown again, and once more in between gives it five more seconds
        for _ in 0..2 {
            card(&mut h, &mut a, "Slow River");
            wait(&mut h, &mut a, 4.0);
            assert!(a.peeked().is_some());
        }
        wait(&mut h, &mut a, 1.6);
        assert!(a.peeked().is_none());
        // without a place of its own it begins where it always has
        a.act(Action::Select);
        until(&mut h, &mut a, "the other song", |a| a.cur == 1 && a.audio.sh.song.load(Relaxed) == a.set.songs[1].id);
        assert!(a.playing() && a.now() < 1.0, "{}", a.now());
    }
}
#[test]
fn a_picked_song_begins_where_it_was_put() {
    for (size, snap) in [(vec2(1366.0, 900.0), false), (vec2(1060.0, 640.0), true)] {
        let (mut h, mut a) = playing(size);
        a.st.snap = snap;
        card(&mut h, &mut a, "Slow River");
        wait(&mut h, &mut a, 0.3);
        let s = a.set.songs[1].clone();
        let (bar, pps) = (s.tempos[0].bar_secs(), crate::screen::ui::WAVE_PPS * s.ratio());
        drag(&mut h, &mut a, -(bar * 2.3 * pps) as f32);
        wait(&mut h, &mut a, 0.6);
        let k = a.peeked().unwrap();
        let want = bar * if snap { 2.0 } else { 2.3 };
        assert!(k.chosen && (k.to - want).abs() < 0.05 && k.view == k.to, "{k:?} for {want}");
        // it stays, however long the band takes to get there, and picking it again leaves the place alone
        wait(&mut h, &mut a, 20.0);
        card(&mut h, &mut a, "Slow River");
        wait(&mut h, &mut a, 8.0);
        assert_eq!(a.peeked().unwrap().to, k.to);
        assert!(a.playing() && a.cur == 0, "nothing has happened to the song that plays");
        // a tap on a section takes its start, and a second quick one the same
        let row = rect(&h, "peek").unwrap();
        let at = pos2(row.left() + 75.0 + ((s.section_start(2) + 1.0 - k.to) * pps) as f32, row.top() + 14.0);
        for _ in 0..2 {
            h.frame(&mut a, vec![egui::Event::PointerMoved(at), b(at, true)]);
            h.frame(&mut a, vec![b(at, false)]);
        }
        wait(&mut h, &mut a, 0.8);
        assert_eq!(a.peeked().unwrap().view, s.section_start(2));
        // the thin line reaches the whole song, but not its last bar
        let mini = rect(&h, "peek mini").unwrap();
        h.press_at(&mut a, mini.right_center() - vec2(1.0, 0.0));
        wait(&mut h, &mut a, 0.6);
        let k = a.peeked().unwrap();
        assert!(k.to <= s.map_len() - bar + 1e-6 && k.to > s.map_len() - bar * 2.6, "{k:?} of {}", s.map_len());
        // to the hook, and over to it
        let hook = s.sections.iter().position(|x| x.kind == Kind::Chorus).unwrap();
        let t = s.section_start(hook);
        h.press_at(&mut a, pos2(mini.left() + mini.width() * ((t + 2.0) / s.map_len()) as f32, mini.center().y));
        wait(&mut h, &mut a, 0.6);
        let row = rect(&h, "peek").unwrap();
        h.press_at(&mut a, pos2(row.left() + 80.0, row.top() + 14.0));
        wait(&mut h, &mut a, 0.6);
        assert_eq!(a.peeked().unwrap().to, t);
        h.press(&mut a, "Start here");
        let from = Instant::now();
        assert!(a.cur == 0 && a.going_to().is_some_and(|g| g.1.at == Some(t)));
        while a.cur == 0 || a.audio.sh.song.load(Relaxed) != s.id {
            h.frame(&mut a, vec![]);
            assert!(from.elapsed().as_secs() < 30);
        }
        // the player has it at its place from the first moment on
        assert!(a.playing() && a.cur == 1 && a.elem() == hook && a.now() >= t - 1e-3 && a.now() < t + 1.0, "{} for {t}", a.now());
        assert!(a.pending.is_none() && a.peeked().is_none());
        wait(&mut h, &mut a, 0.3);
        assert!(rect(&h, "wave").is_some());
        // back to the first song: it begins at its start, not at a place that was meant for another
        a.pick_song(0);
        a.act(Action::Select);
        until(&mut h, &mut a, "the first song", |a| a.cur == 0 && a.audio.sh.song.load(Relaxed) == a.set.songs[0].id);
        assert!(a.playing() && a.now() < 1.0, "{}", a.now());
    }
}
/// What the app gives the player when the picked song is told to come: that song, where it begins, and the bar that counts up to it.
#[test]
fn a_song_told_to_come_waits_with_its_place_and_its_count() {
    for put in [true, false] {
        let (mut h, mut a) = playing(vec2(1366.0, 900.0));
        card(&mut h, &mut a, "Slow River");
        wait(&mut h, &mut a, 0.3);
        if put {
            drag(&mut h, &mut a, -300.0);
            wait(&mut h, &mut a, 0.6);
        }
        let to = a.peeked().filter(|k| k.chosen).map(|k| k.to);
        assert_eq!(to.is_some(), put);
        let (tx, rx) = crossbeam_channel::bounded(256);
        a.audio.tx = tx;
        a.act(Action::Select);
        h.frame(&mut a, vec![]);
        use crate::sound::engine::Cmd;
        let (mut given, mut go) = (None, vec![]);
        for c in rx.try_iter() {
            match c {
                Cmd::Next(d) => given = d,
                Cmd::Go(rush) => go.push(rush),
                Cmd::Load(_) => panic!("nothing begins at once"),
                _ => {}
            }
        }
        let given = given.expect("the song is sent");
        assert_eq!((given.song.id, go), (a.set.songs[1].id, vec![false]));
        let (s, rate) = (&a.set.songs[1], a.audio.rate);
        let count = crate::sound::engine::entry(s, to.unwrap_or(0.0), rate);
        assert!(!put || count.len() >= s.tempos[0].num as usize);
        assert_eq!(given.asked_at(), Some((to.map_or(0, |t| s.frame(t, s.ratio() * rate as f64)), count.len())), "{put}");
        // it isn't sent over and over, and once more only that it is wanted sooner
        (0..5).for_each(|_| drop(h.frame(&mut a, vec![])));
        std::thread::sleep(Duration::from_millis(400));
        a.act(Action::Select);
        (0..5).for_each(|_| drop(h.frame(&mut a, vec![])));
        let l: Vec<Cmd> = rx.try_iter().filter(|c| matches!(c, Cmd::Next(_) | Cmd::Go(_) | Cmd::Load(_))).collect();
        assert!(matches!(l[..], [Cmd::Go(true)]), "{}", l.len());
    }
}
/// Pictures of a song that plays are taken on the computer's real sound device, so nobody may hear them being taken.
#[test]
fn a_picture_of_a_playing_song_is_not_heard() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    until(&mut h, &mut a, "ready", |a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
    // a new player's buses take one block to get to where they should be
    let peak = |a: &App| a.bounce_for(0, 8.0).0[512..].iter().fold(0f32, |m, v| m.max(v.abs()));
    let before = peak(&a);
    a.preview("play");
    let after = peak(&a);
    assert!(before > 0.2 && after < 0.02, "{before} before, {after} after");
}
#[test]
fn going_back_lets_the_picked_song_go() {
    let (mut h, mut a) = playing(vec2(1366.0, 900.0));
    for way in 0..3 {
        card(&mut h, &mut a, "Slow River");
        wait(&mut h, &mut a, 0.3);
        drag(&mut h, &mut a, -300.0);
        assert!(a.peeked().unwrap().chosen);
        match way {
            0 => h.press(&mut a, "Back to playing song"),
            1 => {
                let r = rect(&h, "strip").unwrap();
                h.press_at(&mut a, r.center());
            }
            _ => a.pick_song(0),
        }
        wait(&mut h, &mut a, 0.1);
        assert!(a.pending.is_none() && a.peeked().is_none() && a.playing() && a.cur == 0 && rect(&h, "wave").is_some());
        // and with it the place: next time it starts anew
        card(&mut h, &mut a, "Slow River");
        assert!(!a.peeked().unwrap().chosen);
        a.pick_song(0);
    }
    // another one takes its place, and brings its own
    card(&mut h, &mut a, "Slow River");
    wait(&mut h, &mut a, 0.3);
    drag(&mut h, &mut a, -300.0);
    card(&mut h, &mut a, "Open Road");
    let k = a.peeked().unwrap();
    assert!(k.id == a.set.songs[2].id && !k.chosen && k.to == 0.0);
}
/// With one song in sight already, another takes its place at once: nothing slides in anew.
#[test]
fn another_picked_song_is_there_at_once() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = playing(size);
        h.see(&mut a);
        // where the two rows are in the first picture after a song was picked
        let pick = |h: &mut Hand, a: &mut App, i: usize| {
            a.pick_song(i);
            let l = h.frame(a, vec![]);
            assert_eq!(a.peeked().unwrap().id, a.set.songs[i].id);
            (rect(h, "strip").unwrap(), rect(h, "peek").unwrap(), l.iter().any(|x| x.0 == "Start here"))
        };
        let first = pick(&mut h, &mut a, 1);
        wait(&mut h, &mut a, 0.5);
        let open = (rect(&h, "strip").unwrap(), rect(&h, "peek").unwrap(), true);
        assert!(first.0.height() > open.0.height() && !first.2, "the first one comes up from below");
        for i in [2, 1, 2] {
            assert_eq!(pick(&mut h, &mut a, i), open, "song {i} at {size:?}");
        }
        // with five seconds of its own, and also when the one before was just leaving
        wait(&mut h, &mut a, 4.6);
        assert!(a.peeked().is_some());
        wait(&mut h, &mut a, 0.6);
        assert!(a.peeked().is_some() && rect(&h, "strip").unwrap().height() > open.0.height(), "leaving");
        assert_eq!(pick(&mut h, &mut a, 1), open);
        // back to the one that plays, and the next one comes up again
        a.pick_song(0);
        wait(&mut h, &mut a, 0.1);
        assert_eq!(pick(&mut h, &mut a, 2), first);
    }
}
/// The keys that go from section to section are for the song that was just picked, not for the one the band is playing.
#[test]
fn arrow_keys_go_through_the_picked_song() {
    let (mut h, mut a) = playing(vec2(1366.0, 900.0));
    let key = |h: &mut Hand, a: &mut App, k: Key| {
        for pressed in [true, false] {
            h.frame(a, vec![egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
        std::thread::sleep(Duration::from_millis(60));
        h.frame(a, vec![]);
    };
    let live = |a: &App| (a.audio.sh.enq.load(Relaxed), a.audio.sh.looping.load(Relaxed), a.cur);
    card(&mut h, &mut a, "Slow River");
    let s = a.set.songs[1].clone();
    let n = s.sections.len();
    assert!(n > 4);
    // left at its start there is nowhere to go, and nothing was chosen
    key(&mut h, &mut a, Key::ArrowLeft);
    assert!(a.peeked().is_some_and(|k| !k.chosen && k.to == 0.0));
    for (k, to) in [(Key::ArrowRight, 1), (Key::ArrowRight, 2), (Key::ArrowRight, 3), (Key::ArrowLeft, 2)] {
        key(&mut h, &mut a, k);
        let p = a.peeked().unwrap();
        assert!(p.chosen && p.to == s.section_start(to), "{k:?} to {to}: {p:?}");
        assert_eq!(live(&a), (-1, 0, 0), "the song that plays goes on as it was");
    }
    // it slides there, and stays like any place that was chosen
    wait(&mut h, &mut a, 7.0);
    let p = a.peeked().unwrap();
    assert_eq!((p.view, p.to), (s.section_start(2), s.section_start(2)));
    // on from the middle of a section, and no further than the last one
    drag(&mut h, &mut a, -200.0);
    wait(&mut h, &mut a, 0.6);
    let at = a.peeked().unwrap().to;
    assert!(at > s.section_start(2) && at < s.section_start(3));
    key(&mut h, &mut a, Key::ArrowRight);
    assert_eq!(a.peeked().unwrap().to, s.section_start(3));
    (0..n + 2).for_each(|_| key(&mut h, &mut a, Key::ArrowRight));
    let end = a.peeked().unwrap().to;
    assert!(end > s.section_start(n - 2) && end <= s.map_len() - s.tempos[0].bar_secs() + 1e-6, "{end}");
    drag(&mut h, &mut a, 60.0);
    // back to the song that plays, and the keys are for that one again
    h.press(&mut a, "Back to playing song");
    key(&mut h, &mut a, Key::ArrowRight);
    assert_eq!(live(&a), (2, 0, 0));
    // and also once the picked one was left alone
    card(&mut h, &mut a, "Slow River");
    wait(&mut h, &mut a, 5.8);
    assert!(a.peeked().is_none() && a.pending == Some(1));
    key(&mut h, &mut a, Key::ArrowRight);
    assert_eq!(live(&a), (3, 0, 0));
    // over to a section that was found with the keys
    card(&mut h, &mut a, "Slow River");
    (0..3).for_each(|_| key(&mut h, &mut a, Key::ArrowRight));
    a.act(Action::Select);
    until(&mut h, &mut a, "the other song", |a| a.cur == 1 && a.audio.sh.song.load(Relaxed) == s.id);
    assert!(a.playing() && a.elem() == 3 && a.now() >= s.section_start(3) - 1e-3, "{}", a.now());
    healthy(&a);
}
#[test]
fn a_picked_song_waits_at_its_place_when_the_music_ends_first() {
    let (mut h, mut a) = playing(vec2(1366.0, 900.0));
    a.set.songs[0].transition = Transition::CueNextSong;
    a.go_on_stage();
    card(&mut h, &mut a, "Open Road");
    wait(&mut h, &mut a, 0.3);
    drag(&mut h, &mut a, -500.0);
    wait(&mut h, &mut a, 0.6);
    let k = a.peeked().unwrap();
    assert!(k.chosen && k.to > 5.0);
    let t = a.set.songs[0].map_len() - 0.3;
    a.seek(t);
    until(&mut h, &mut a, "ended", |a| a.cur == 2 && !a.playing() && a.audio.sh.song.load(Relaxed) == k.id);
    assert!((a.now() - k.to).abs() < 0.01 && a.pending.is_none(), "{} for {}", a.now(), k.to);
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "goes on from there", |a| a.playing() && a.now() > k.to + 0.05);
}
/// From the press to the other song: nothing changes until the section is over, and it can be taken back until then.
#[test]
fn a_song_told_to_come_waits_for_the_end_of_the_section() {
    let (mut h, mut a) = playing(vec2(1366.0, 900.0));
    let (one, two) = (a.set.songs[0].clone(), a.set.songs[1].clone());
    let hook = two.sections.iter().position(|x| x.kind == Kind::Chorus).unwrap();
    let ask = |h: &mut Hand, a: &mut App| {
        a.pick_song(1);
        for _ in 0..hook {
            a.peek_section(true);
        }
        a.act(Action::Select);
        until(h, a, "on its way", |a| a.ahead().over.is_some());
        assert!(a.peeked().is_none() && a.cur == 0 && a.going_to().is_some_and(|g| g.1.at == Some(two.section_start(hook)) && !g.1.rush));
    };
    let back = |a: &mut App| {
        let t = one.section_start(1);
        a.seek(t);
        a.tick();
    };
    let bars = (one.sections[1].len() / one.tempos[0].bar_secs()).round() as u32;
    back(&mut a);
    ask(&mut h, &mut a);
    let l = a.ahead();
    assert_eq!((l.next, l.next_kind, l.bars, l.to), (format!("{} · {}", two.sections[hook].title(), two.title), Some(Kind::Chorus), Some(bars), None));
    let l = h.see(&mut a);
    assert!(l.iter().any(|x| x.0 == "Comes after this section"), "its card says so");
    // everything that means something else takes it back, and the place stays with the song for the next time
    for x in [Action::Loop, Action::Infinite, Action::NextSection] {
        a.act(x);
        until(&mut h, &mut a, "taken back", |a| a.audio.sh.part.load(Relaxed) < 0);
        assert!(a.going_to().is_none() && a.pending == Some(1) && a.peeked().is_some_and(|k| k.chosen && k.to == two.section_start(hook)), "{x:?}");
        a.pick_song(0);
        a.audio.send(crate::sound::engine::Cmd::Loop(0));
        back(&mut a);
        ask(&mut h, &mut a);
    }
    a.pick_song(0);
    until(&mut h, &mut a, "taken back", |a| a.audio.sh.part.load(Relaxed) < 0);
    assert!(a.pending.is_none() && a.ahead().over.is_none());
    // looked at once more on its way, to begin somewhere else: that is what the next press is about
    back(&mut a);
    ask(&mut h, &mut a);
    std::thread::sleep(Duration::from_millis(400));
    a.pick_song(1);
    assert!(a.peeked().is_some_and(|k| k.chosen) && a.going_to().is_some());
    a.peek_section(false);
    a.act(Action::Select);
    assert!(a.going_to().is_some_and(|g| g.1.at == Some(two.section_start(hook - 1)) && !g.1.rush));
    // once more, and it comes at the end of the bar
    std::thread::sleep(Duration::from_millis(400));
    a.act(Action::Select);
    until(&mut h, &mut a, "hurried", |a| a.ahead().bars == Some(1));
    assert!(h.see(&mut a).iter().any(|x| x.0 == "Comes after this bar"));
    until(&mut h, &mut a, "the other song", |a| a.cur == 1);
    assert!(a.audio.sh.counting_in.load(Relaxed) && a.playing() && (a.now() - two.section_start(hook - 1)).abs() < 0.01, "counted in: {}", a.now());
    until(&mut h, &mut a, "begins", |a| !a.audio.sh.counting_in.load(Relaxed) && a.now() > two.section_start(hook - 1) + 0.05);
    assert!(a.pending.is_none() && a.going_to().is_none());
    healthy(&a);
}
/// Stopped before it came, it is only picked again, and still knows where it was to begin.
#[test]
fn a_stop_keeps_the_song_that_was_on_its_way() {
    let (mut h, mut a) = playing(vec2(1366.0, 900.0));
    a.pick_song(1);
    a.peek_section(true);
    let to = a.peeked().unwrap().to;
    a.act(Action::Select);
    until(&mut h, &mut a, "on its way", |a| a.ahead().over.is_some());
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "stopped", |a| !a.playing());
    h.frame(&mut a, vec![]);
    assert!(a.cur == 0 && a.pending == Some(1) && a.going_to().is_none() && a.peeked().is_some_and(|k| k.chosen && k.to == to), "{:?}", a.peek);
    // played on, the first song doesn't lead to it by itself
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "plays", |a| a.playing());
    (0..20).for_each(|_| { h.frame(&mut a, vec![]); std::thread::sleep(Duration::from_millis(5)) });
    assert!(a.going_to().is_none() && a.audio.sh.part.load(Relaxed) < 0);
    a.act(Action::PlayPause);
    until(&mut h, &mut a, "stopped", |a| !a.playing());
    // standing still, the key brings it up at its place
    a.act(Action::Select);
    until(&mut h, &mut a, "there", |a| a.cur == 1 && a.audio.sh.song.load(Relaxed) == a.set.songs[1].id && (a.now() - to).abs() < 0.01);
    assert!(!a.playing());
}
