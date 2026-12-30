//! Click sounds, click volumes, and songs that are only a click or a pad.
use super::*;

/// The metronome's click can be seen and picked in the list, also in the smallest window.
#[test]
fn metronome_click_can_be_picked() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        a.settings_win = true;
        // it is what the app begins with, so another one comes first
        for (now, to) in [(METRONOME, CLASSIC), (CLASSIC, METRONOME)] {
            h.press(&mut a, CLICK_SOUNDS[now]);
            h.press(&mut a, CLICK_SOUNDS[to]);
            assert_eq!(a.st.click_sound, to);
        }
    }
}
/// A song's own click sound is heard whatever the settings say; without one it follows them.
#[test]
fn song_has_its_own_click_sound() {
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    let mut s = Song::click_pad();
    s.pad_on = false;
    s.name_bare();
    a.set = Setlist { songs: vec![s], ..Default::default() };
    let mut hear = |own: Option<usize>, all: usize| {
        a.set.songs[0].click_sound = own;
        a.st.click_sound = all;
        a.tick();
        a.bounce_for(0, 2.0).0
    };
    let (classic, bell) = (hear(None, CLASSIC), hear(None, 2));
    assert!(classic != bell && classic.iter().any(|x| x.abs() > 0.05));
    assert!(hear(Some(2), CLASSIC) == bell && hear(Some(2), METRONOME) == bell && hear(Some(CLASSIC), 2) == classic);
    // saved with the song; songs from before there was a choice follow the settings
    let mut j = serde_json::to_value(&a.set.songs[0]).unwrap();
    assert_eq!(serde_json::from_value::<Song>(j.clone()).unwrap().click_sound, Some(CLASSIC));
    j.as_object_mut().unwrap().remove("click_sound");
    assert_eq!(serde_json::from_value::<Song>(j).unwrap().click_sound, None);
}
/// It can be picked in the song's window, under the tempo and on the click and pad page, in the smallest window too.
#[test]
fn own_click_sound_can_be_picked() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        let app = format!("App default ({})", CLICK_SOUNDS[a.st.click_sound]);
        // under the tempo, or scrolled to in the song's window
        for window in [false, true] {
            a.song_win = window.then(|| a.set.songs[0].id);
            a.set.songs[0].click = true;
            a.show_clicks = true;
            // the window scrolls there first
            (0..4).for_each(|_| drop(h.see(&mut a)));
            h.press(&mut a, &app);
            h.press(&mut a, "Cowbell");
            assert_eq!((a.set.songs[0].click_sound, a.set.songs[1].click_sound), (Some(2), None));
            h.press(&mut a, "Cowbell");
            h.press(&mut a, &app);
            assert_eq!(a.set.songs[0].click_sound, None);
            if !window {
                // all of the menu is in sight, from the gain to its last row
                let seen: Vec<String> = h.see(&mut a).into_iter().filter(|x| x.2.contains_rect(x.1)).map(|x| x.0).collect();
                assert!(["Click volume", "Click gain", "Sixteenths"].iter().all(|n| seen.iter().any(|x| x == n)), "{size:?}: {seen:?}");
                // the key can be picked from its list as well, and a press elsewhere closes the menu
                h.press(&mut a, "D");
                h.press(&mut a, "E");
                assert_eq!((a.set.songs[0].key, a.tempo_open), (4, true));
                h.press_at(&mut a, pos2(size.x - 8.0, size.y - 8.0));
                h.see(&mut a);
                assert!(!a.tempo_open);
            }
        }
        let (mut h, mut a) = Hand::new(size);
        a.bare = Some(Song::click_pad());
        h.press(&mut a, &app);
        h.press(&mut a, CLICK_SOUNDS[METRONOME]);
        h.press(&mut a, "Add to setlist");
        assert_eq!(a.set.songs.last().unwrap().click_sound, Some(METRONOME));
        healthy(&a);
    }
}
/// A click and pad song is made on one page: two presses from the setlist when nothing needs changing.
#[test]
fn click_and_pad_song_is_quick_to_make() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        // the practice songs come in by themselves at first
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        a.open_list(a.blank_list());
        let open = |h: &mut Hand, a: &mut App| {
            h.see(a);
            let add = h.ctx.read_response(Id::new("add song")).expect("on screen").rect.center();
            h.press_at(a, add);
            h.press(a, "Click / Pad… (no files needed)");
        };
        open(&mut h, &mut a);
        assert!(a.set.songs.is_empty(), "nothing is added before the button");
        h.press(&mut a, "Add to setlist");
        let s = a.set.songs[0].clone();
        assert_eq!((s.title.as_str(), s.click, s.pad_on, s.bpm, s.key), ("Click + Pad", true, true, 120.0, 0));
        assert!(a.bare.is_none() && a.song_win.is_none() && s.sections[0].infinite);
        // it is no part of a song: no name is shown anywhere
        assert!(s.unnamed() && !h.see(&mut a).iter().any(|x| x.0.contains("Vamp") || x.0.contains("Blank")));
        // only a pad, in another key
        open(&mut h, &mut a);
        h.press(&mut a, "Click");
        h.press(&mut a, "C");
        h.press(&mut a, "D");
        h.press(&mut a, "Add to setlist");
        let s = a.set.songs[1].clone();
        assert_eq!((s.title.as_str(), s.click, s.pad_on, s.key, s.key_orig, s.sections[0].kind), ("Pad", false, true, 2, 2, Kind::Blank));
        // only a click that ends by itself, a little faster
        open(&mut h, &mut a);
        h.press(&mut a, "Pad");
        h.press(&mut a, " + ");
        h.press(&mut a, "4/4");
        h.press(&mut a, "3/4");
        h.press(&mut a, "Keep going until stopped");
        h.press(&mut a, "Add to setlist");
        let s = a.set.songs[2].clone();
        assert_eq!((s.title.as_str(), s.click, s.pad_on, s.bpm, s.click_bars), ("Click", true, false, 121.0, 300));
        assert!((s.duration - 900.0 * 60.0 / 121.0).abs() < 1e-6 && !s.sections[0].infinite && s.unnamed());
        healthy(&a);
        // the same page changes it later
        a.song_win = Some(s.id);
        h.press(&mut a, " + ");
        assert_eq!((a.set.songs[2].bpm, a.set.songs[2].tempos[0].bpm), (122.0, 122.0));
        h.press(&mut a, "All options");
        assert!(h.see(&mut a).iter().any(|x| x.0 == "Key and tempo"));
        healthy(&a);
        // nothing at all can't be added
        a.song_win = None;
        open(&mut h, &mut a);
        h.press(&mut a, "Click");
        h.press(&mut a, "Pad");
        h.press(&mut a, "Add to setlist");
        assert_eq!(a.set.songs.len(), 3);
    }
}
/// Click songs saved with a section called Vamp lose that name when they are opened; a name chosen by hand stays.
#[test]
fn old_click_song_loses_its_section_name() {
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    let mut s = Song::click_pad();
    (s.sections[0].kind, s.sections[0].guide, s.sections[0].count_in) = (Kind::Vamp, true, true);
    let named = s.clone();
    s.default_sections = s.sections.clone();
    let mut stems = s.clone();
    stems.sections.push(Section::new(Kind::Verse, 1, s.duration, s.duration + 1.0));
    a.open_list(Setlist { songs: vec![s, named, stems], ..Default::default() });
    let l = &a.set.songs;
    assert!(l[0].unnamed() && !l[0].sections[0].guide && !l[0].sections[0].count_in && l[0].sections[0].infinite);
    assert!(l[1].sections[0].kind == Kind::Vamp && l[2].sections[0].kind == Kind::Vamp);
}
/// It clicks evenly for as long as it runs, also over the join, and says nothing.
#[test]
fn click_and_pad_song_keeps_going() {
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    let mut s = Song::click_pad();
    s.pad_on = false;
    s.name_bare();
    a.set = Setlist { songs: vec![s], ..Default::default() };
    a.tick();
    let (x, rate) = a.bounce_for(0, 21.0);
    let loud = |t: f64, n: f64| x[(t * rate as f64) as usize * 2..((t + n) * rate as f64) as usize * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    for k in 0..42 {
        let t = k as f64 * 0.5;
        assert!(loud(t, 0.04) > 0.05, "beat {k}");
        assert!(loud(t + 0.36, 0.1) < 0.01, "quiet after beat {k}");
    }
}
/// A tap on the click's fader opens a fader for each kind of click, and another tap puts them away.
#[test]
fn click_fader_opens_into_four() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        while !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        let place = |h: &Hand, id: Id| h.ctx.read_response(id).filter(|r| r.interact_rect.width() > 40.0).map(|r| r.rect);
        let main = Id::new(("ch", Target::Bus(B_CLICK)));
        let kind = |k: usize| Id::new(("click kind", k));
        let drag = |h: &mut Hand, a: &mut App, id: Id, by: f32| {
            h.see(a);
            let from = place(h, id).expect("on screen").center();
            let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            h.frame(a, vec![egui::Event::PointerMoved(from)]);
            h.frame(a, vec![b(from, true)]);
            for k in 1..=5 {
                h.frame(a, vec![egui::Event::PointerMoved(from + vec2(0.0, by * k as f32 / 5.0))]);
            }
            h.frame(a, vec![b(from + vec2(0.0, by), false)]);
            h.see(a);
        };
        h.see(&mut a);
        assert!((0..4).all(|k| place(&h, kind(k)).is_none()), "closed at first");
        // moving the click's own fader opens nothing
        drag(&mut h, &mut a, main, 40.0);
        assert!(!a.click_open && a.bus_mix(B_CLICK).vol < 0.95);
        let vol = a.bus_mix(B_CLICK).vol;
        let at = place(&h, main).unwrap().center();
        h.press_at(&mut a, at);
        let seen: Vec<String> = h.see(&mut a).into_iter().filter(|x| x.2.contains_rect(x.1)).map(|x| x.0).collect();
        assert!(a.click_open && a.bus_mix(B_CLICK).vol == vol, "a tap leaves the volume alone");
        assert!(["Accent", "1/4", "1/8", "1/16"].iter().all(|n| seen.iter().any(|x| x == n)), "all names can be read at {size:?}");
        let l: Vec<Rect> = (0..4).map(|k| place(&h, kind(k)).expect("open")).collect();
        let guide = place(&h, Id::new(("ch", Target::Bus(B_GUIDE)))).unwrap();
        assert!(l[0].left() > at.x && l.windows(2).all(|w| w[0].right() < w[1].left()) && l[3].right() < guide.left(), "side by side, before the guide");
        // two quick taps close and open it, and don't turn the click up
        let b = |pressed| vec![egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        for _ in 0..2 {
            h.frame(&mut a, b(true));
            h.frame(&mut a, b(false));
        }
        h.see(&mut a);
        assert!(a.click_open && a.bus_mix(B_CLICK).vol == vol);
        // the gain stands first; it moves alone, and two quick taps take it away instead of turning it all the way up
        let gain = Id::new("click gain");
        assert!(place(&h, gain).is_some_and(|r| r.left() > at.x && r.right() < l[0].left()));
        drag(&mut h, &mut a, gain, -60.0);
        assert!(a.st.click_gain > 2.0 && a.bus_mix(B_CLICK).vol == vol);
        let at = place(&h, gain).unwrap().center();
        for pressed in [true, false, true, false] {
            h.frame(&mut a, vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        h.see(&mut a);
        assert_eq!(a.st.click_gain, 0.0);
        // each moves its own kind, in the meter that is up
        let was = (a.set.songs[0].click_vols, a.set.songs[0].click_vols_8);
        drag(&mut h, &mut a, kind(2), -40.0);
        let now = a.set.songs[0].click_vols;
        assert!(now[2] > 0.05 && [now[0], now[1], now[3]] == [was.0[0], was.0[1], was.0[3]] && a.set.songs[0].click_vols_8 == was.1);
        let six = a.set.songs.iter().position(|s| s.tempos[0].den == 8).unwrap();
        a.go_song(six);
        let was = a.set.songs[six].click_vols;
        drag(&mut h, &mut a, kind(3), -40.0);
        assert!(a.set.songs[six].click_vols_8[3] > 0.05 && a.set.songs[six].click_vols == was);
        healthy(&a);
        // the arrow puts them away; so does a song without the app's click
        a.set.songs[six].click = false;
        h.see(&mut a);
        assert!(place(&h, kind(0)).is_none());
        a.set.songs[six].click = true;
        h.see(&mut a);
        assert!(place(&h, kind(0)).is_some());
        let arrow = h.ctx.read_response(Id::new("click faders")).unwrap().rect.center();
        h.press_at(&mut a, arrow);
        h.see(&mut a);
        assert!(!a.click_open && place(&h, kind(0)).is_none());
    }
}
/// With the click's faders open, a press on a name mutes that kind of click and gives it back as loud as it was.
#[test]
fn the_name_of_a_click_mutes_it() {
    for (size, stage) in [(vec2(1366.0, 900.0), false), (vec2(1060.0, 640.0), false), (vec2(1060.0, 640.0), true)] {
        let (mut h, mut a) = Hand::new(size);
        while a.set.songs.is_empty() || !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        if stage {
            a.go_on_stage();
        }
        a.click_open = true;
        a.set.songs[0].click_vols = [1.0, 0.55, 0.0, 0.0];
        // it slides open first
        (0..3).for_each(|_| drop(h.see(&mut a)));
        let now = |a: &App| (a.set.songs[0].click_levels()[0], a.set.songs[0].click_vols);
        let (loud, eighths) = (a.bounce_for(0, 8.0).0, a.set.songs[0].click_levels()[1]);
        h.press(&mut a, "1/4");
        assert_eq!(now(&a), ([1.0, 0.0, 0.0, 0.0], [1.0, 0.55, 0.0, 0.0]), "silent, with its volume kept");
        assert!(a.bounce_for(0, 8.0).0 != loud);
        h.press(&mut a, "Accent");
        assert_eq!(now(&a).0, [0.0; 4]);
        h.press(&mut a, "1/4");
        h.press(&mut a, "Accent");
        assert_eq!(now(&a), ([1.0, 0.55, 0.0, 0.0], [1.0, 0.55, 0.0, 0.0]));
        assert!(a.bounce_for(0, 8.0).0 == loud, "as it was");
        // one that was all the way down has nothing to go back to
        h.press(&mut a, "1/8");
        assert_eq!(now(&a).0, [1.0, 0.55, 0.6, 0.0]);
        h.press(&mut a, "1/8");
        assert!(a.set.songs[0].click_off == [false, false, true, false] && a.click_open);
        assert_eq!(a.set.songs[0].click_levels()[1], eighths, "the other meters are left alone");
        // songs from before have none muted
        let mut j = serde_json::to_value(&a.set.songs[0]).unwrap();
        assert_eq!(serde_json::from_value::<Song>(j.clone()).unwrap().click_off, a.set.songs[0].click_off);
        j.as_object_mut().unwrap().remove("click_off");
        assert_eq!(serde_json::from_value::<Song>(j).unwrap().click_off, [false; 4]);
        healthy(&a);
    }
}
