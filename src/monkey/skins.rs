//! The two newer skins: what the first one can do can be done in them.
use super::trim::ready;
use super::*;
use crate::screen::ui::SKINS;
use std::sync::atomic::Ordering::Relaxed;

const SIZES: [Vec2; 2] = [vec2(1366.0, 900.0), vec2(1060.0, 640.0)];

/// Each of them at both sizes, with the practice songs ready.
fn each(f: impl Fn(&mut Hand, &mut App) + Sync) {
    std::thread::scope(|t| {
        for (skin, size) in [1, 2].into_iter().flat_map(|k| SIZES.map(|s| (k, s))) {
            let f = &f;
            t.spawn(move || {
                let (mut h, mut a) = Hand::new(size);
                (a.st.skin, a.mix) = (skin, MixView::Buses);
                ready(&mut a);
                h.see(&mut a);
                f(&mut h, &mut a);
                healthy(&a);
            });
        }
    });
}
fn place(h: &Hand, id: Id) -> Option<Rect> {
    h.ctx.read_response(id).map(|r| r.interact_rect)
}
/// Presses what has this name for the app, wherever it is drawn.
fn tap(h: &mut Hand, a: &mut App, id: Id) {
    h.see(a);
    let r = place(h, id).unwrap_or_else(|| panic!("{id:?} in skin {} at {:?}", a.st.skin, h.size));
    assert!(Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(r.shrink(1.0)), "{id:?} is on the screen in skin {} at {:?}: {r}", a.st.skin, h.size);
    h.press_at(a, r.center());
    h.see(a);
}
fn drag(h: &mut Hand, a: &mut App, from: Pos2, to: Pos2) {
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(a, vec![egui::Event::PointerMoved(from)]);
    h.frame(a, vec![b(from, true)]);
    for k in 1..=6 {
        h.frame(a, vec![egui::Event::PointerMoved(from.lerp(to, k as f32 / 6.0))]);
    }
    h.frame(a, vec![]);
    h.frame(a, vec![b(to, false)]);
    h.see(a);
}
/// The playhead at the start of a section, and the player with it.
fn go(h: &mut Hand, a: &mut App, i: usize) {
    let t = a.song().unwrap().section_start(i);
    a.bring(t);
    let since = Instant::now();
    while a.elem() != i || a.scroll.is_some() {
        h.see(a);
        assert!(since.elapsed().as_secs() < 10);
    }
}
fn song(a: &App) -> &Song {
    &a.set.songs[0]
}

#[test]
fn a_skin_is_chosen_by_its_picture() {
    let (mut h, mut a) = Hand::new(SIZES[0]);
    ready(&mut a);
    assert_eq!((a.st.skin, a.mix), (0, MixView::Tracks));
    a.preview("look");
    h.see(&mut a);
    let seen = h.frame(&mut a, vec![]);
    let from = |name: &str| seen.iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("{name}")).1.left();
    assert!(from("Stage lights") < from("Whole song") && from("Whole song") < from("Mixing desk"), "the one a new computer begins with comes first");
    for k in [1, 2, 0] {
        h.press(&mut a, SKINS[k].1);
        h.see(&mut a);
        assert_eq!((a.st.skin, a.mix == MixView::Tracks), (k, k == 0));
        assert!(a.settings_win, "the window stays, to try the next one");
        // the theme is a choice of its own
        for t in ["Paper", "Charcoal"] {
            h.press(&mut a, t);
        }
        assert_eq!(a.st.skin, k);
        // the first one has this in its menu for the view
        let snap = "Snap to bar starts when dragging";
        assert_eq!(h.see(&mut a).iter().any(|x| x.0 == snap), k > 0);
        if k > 0 {
            let was = a.st.snap;
            h.press(&mut a, snap);
            assert_ne!(a.st.snap, was);
        }
    }
}
#[test]
fn everything_for_a_show_can_be_reached() {
    each(|h, a| {
        for id in ["rtz", "key play", "key loop", "key fade", "key tempo", "key metronome", "key check", "key edit", "key settings", "to stage", "master", "add song", "sound device", "key setlists"] {
            let r = place(h, Id::new(id)).unwrap_or_else(|| panic!("{id} in skin {}", a.st.skin));
            assert!(Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(r.shrink(8.0)), "{id} is on the screen in skin {} at {:?}: {r}", a.st.skin, h.size);
        }
        // every section has a key, and every group a fader with its mute and solo
        for s in &song(a).sections {
            assert!(place(h, Id::new(("part", s.id))).is_some(), "{}", s.title());
        }
        for b in a.used_buses().into_iter().filter(|b| *b != B_PAD) {
            let id = Id::new(("ch", Target::Bus(b)));
            for id in [id, id.with("m"), id.with("s")] {
                assert!(place(h, id).is_some(), "{} in skin {}", a.st.bus_names[b], a.st.skin);
            }
        }
        // on stage what plays, what comes and the mixer are still there, and what edits is gone
        a.go_on_stage();
        h.see(a);
        for id in ["key play", "rtz", "key loop", "key fade", "master", "unlock"] {
            assert!(place(h, Id::new(id)).is_some(), "{id} on stage in skin {}", a.st.skin);
        }
        for id in ["key edit", "key settings", "add song", "to stage", "key check"] {
            assert!(place(h, Id::new(id)).is_none(), "{id} on stage in skin {}", a.st.skin);
        }
    });
}
#[test]
fn songs_and_sections_go_as_in_the_first_skin() {
    each(|h, a| {
        let id = |a: &App, k: usize| Id::new(("tile", a.set.songs[k].id));
        // standing still, a press opens a song and a press on a section goes there
        tap(h, a, id(a, 1));
        assert_eq!(a.cur, 1);
        tap(h, a, id(a, 0));
        assert_eq!(a.cur, 0);
        let part = Id::new(("part", song(a).sections[3].id));
        tap(h, a, part);
        let since = Instant::now();
        while a.elem() != 3 {
            h.see(a);
            assert!(since.elapsed().as_secs() < 10);
        }
        // the large strip takes the playhead to a place in this section
        let r = place(h, Id::new("strip")).unwrap();
        h.press_at(a, pos2(r.left() + r.width() * 0.52, r.center().y));
        for _ in 0..20 {
            h.see(a);
            std::thread::sleep(Duration::from_millis(10));
        }
        let s = song(a).clone();
        let (from, len) = (s.section_start(3), s.sections[3].len());
        assert!((a.now() - from - len * 0.52).abs() < s.tempos[0].bar_secs(), "{} of {len} in skin {}", a.now() - from, a.st.skin);
        // while a song plays the next one only waits
        a.act(Action::PlayPause);
        let since = Instant::now();
        while !a.playing() {
            h.see(a);
            assert!(since.elapsed().as_secs() < 10);
        }
        tap(h, a, id(a, 1));
        assert_eq!((a.cur, a.pending), (0, Some(1)));
        // told to come it waits for the end of the section, told again for the end of the bar, and then there is nothing left to say
        let word = |h: &mut Hand, a: &mut App| { let l = h.see(a); a.go_words().map(|w| l.iter().any(|x| x.0 == w)) };
        assert_eq!(word(h, a), [true, false, false]);
        tap(h, a, Id::new("select"));
        assert!((a.cur, a.pending) == (0, Some(1)) && a.going_to().is_some_and(|g| !g.1.rush));
        assert_eq!(word(h, a), [false, true, false]);
        // two presses at once are one
        std::thread::sleep(Duration::from_millis(400));
        tap(h, a, Id::new("select"));
        assert!(a.going_to().is_some_and(|g| g.1.rush));
        assert_eq!(word(h, a), [false, false, true]);
        let since = Instant::now();
        while a.cur == 0 {
            h.see(a);
            assert!(since.elapsed().as_secs() < 5, "a bar is not longer");
        }
        assert_eq!((a.cur, a.pending), (1, None));
    });
}
#[test]
fn faders_of_all_tracks_end_in_one_line() {
    each(|h, a| {
        a.mix = MixView::Tracks;
        h.see(a);
        let track = song(a).tracks.iter().find(|t| !t.for_band()).unwrap().id;
        let [x, y] = [Target::Bus(B_CLICK), Target::Track(track)].map(|t| place(h, Id::new(("ch", t))).unwrap());
        assert_eq!(x.width(), y.width(), "skin {} at {:?}", a.st.skin, h.size);
    });
}
#[test]
fn a_fader_goes_with_the_hand() {
    each(|h, a| {
        let up = a.st.skin == 2;
        let t = Target::Bus(B_DRUMS);
        let id = Id::new(("ch", t));
        let vol = |a: &App| a.bus_mix(B_DRUMS).vol;
        a.set_value(t, 0.5);
        h.see(a);
        let r = place(h, id).unwrap();
        // a press alone changes nothing: that would jump in the middle of a show
        h.press_at(a, r.center() + if up { vec2(0.0, 12.0) } else { vec2(40.0, 0.0) });
        assert_eq!(vol(a), 0.5);
        std::thread::sleep(Duration::from_millis(5));
        (0..12).for_each(|_| drop(h.frame(a, vec![])));
        let by = if up { vec2(0.0, -r.height() * 0.25) } else { vec2(r.width() * 0.25, 0.0) };
        drag(h, a, r.center(), r.center() + by);
        assert!((0.66..=0.76).contains(&vol(a)), "{} in skin {}", vol(a), a.st.skin);
        tap(h, a, id.with("m"));
        assert!(a.bus_mix(B_DRUMS).mute);
        tap(h, a, id.with("s"));
        assert!(a.bus_mix(B_DRUMS).solo);
    });
}
#[test]
fn sections_are_changed_by_hand() {
    each(|h, a| {
        tap(h, a, Id::new("key edit"));
        assert_eq!(a.edit, Edit::Sections);
        let was = song(a).clone();
        let kinds = |a: &App| song(a).sections.iter().map(|x| x.title()).collect::<Vec<_>>();
        // how it comes in and how it goes out stand under each other
        let [x, y] = [false, true].map(|out| ["-", "+"].map(|k| place(h, Id::new(("fade", out)).with(k)).unwrap().x_range()));
        assert_eq!(x, y);
        // chosen in the line of the whole song, with the playhead at its start
        tap(h, a, Id::new(("part", was.sections[2].id)));
        assert_eq!(a.sel_sec, Some(was.sections[2].id));
        go(h, a, 2);
        // its end, by three beats
        let (x, y) = (place(h, Id::new(("trim", true))).unwrap(), place(h, Id::new(("trim", false))).unwrap());
        let beats = was.beats().iter().filter(|b| b.0 >= was.sections[2].start - 1e-3 && b.0 < was.sections[2].end - 1e-3).count() as f32;
        let beat = (y.center().x - x.center().x - 14.0) / beats;
        drag(h, a, y.center(), y.center() - vec2(beat * 3.1, 0.0));
        let b = was.tempos[0].beat_secs();
        assert!((song(a).sections[2].end - was.sections[2].end + b * 3.0).abs() < 1e-3, "{} beats", (was.sections[2].end - song(a).sections[2].end) / b);
        assert!(a.trim.is_none() && a.sel_sec == Some(was.sections[2].id));
        // the keys go on from there, and say what is gone
        let said = |h: &mut Hand, a: &mut App, t: &str| h.see(a).iter().any(|x| x.0 == t);
        assert!(said(h, a, "Cut 3 beats"), "skin {}", a.st.skin);
        tap(h, a, Id::new(("cut", false)).with("+"));
        assert!(said(h, a, "Cut 1 bar 3 beats"));
        a.undo(true);
        a.undo(true);
        h.see(a);
        assert_eq!(song(a).sections[2].end, was.sections[2].end, "one step for each");
        // another name, and a number
        tap(h, a, Id::new(("kind", KINDS.iter().position(|k| *k == Kind::Bridge).unwrap())));
        tap(h, a, Id::new("number").with("+"));
        assert_eq!(kinds(a)[2], "Bridge 2");
        // split at the playhead, which a press on the strip takes to its middle
        let r = place(h, Id::new("strip")).unwrap();
        h.press_at(a, r.center());
        for _ in 0..20 {
            h.see(a);
            std::thread::sleep(Duration::from_millis(10));
        }
        let n = song(a).sections.len();
        tap(h, a, Id::new("split"));
        assert_eq!((song(a).sections.len(), &kinds(a)[3]), (n + 1, &"Bridge 2".to_string()));
        assert_eq!(a.sel_sec, Some(song(a).sections[3].id), "the new part is chosen");
        // and joined again, from the first part
        tap(h, a, Id::new(("part", song(a).sections[2].id)));
        tap(h, a, Id::new("join"));
        assert_eq!((song(a).sections.len(), song(a).sections[2].end), (n, was.sections[2].end));
        tap(h, a, Id::new("twice"));
        assert_eq!((song(a).sections.len(), a.sel_sec), (n + 1, Some(song(a).sections[3].id)));
        tap(h, a, Id::new("drop section"));
        assert_eq!(song(a).sections.len(), n);
        healthy(a);
        // moved by a key, and by hand
        let ids = |a: &App| song(a).sections.iter().map(|x| x.id).collect::<Vec<_>>();
        tap(h, a, Id::new(("part", was.sections[4].id)));
        tap(h, a, Id::new("move left"));
        assert_eq!(ids(a)[3], was.sections[4].id);
        tap(h, a, Id::new("move right"));
        assert_eq!(ids(a)[4], was.sections[4].id);
        let before = ids(a);
        let at = |h: &Hand, id: u64| place(h, Id::new(("part", id))).unwrap();
        let (from, to) = (at(h, before[4]).center(), at(h, before[2]));
        drag(h, a, from, pos2(to.left() + 4.0, from.y));
        let mut want = before.clone();
        let x = want.remove(4);
        want.insert(2, x);
        assert_eq!(ids(a), want, "in skin {}", a.st.skin);
        // a press is not a drag, and dropped where it was nothing happens
        let from = at(h, want[2]).center();
        drag(h, a, from, from + vec2(12.0, 0.0));
        assert_eq!(ids(a), want);
        // fades say where they are, whichever section is chosen
        tap(h, a, Id::new(("fade", true)).with("+"));
        assert!(song(a).fade(true) > 0.0);
        tap(h, a, Id::new(("curve", false, 1usize)));
        assert!(song(a).fade(false) > 0.0 && song(a).fade_curves[0] == Curve::Smooth, "a shape without a fade makes one");
    });
}
#[test]
fn cues_are_made_and_changed() {
    each(|h, a| {
        a.edit = Edit::Sections;
        h.see(a);
        go(h, a, 3);
        // a MIDI cue at the playhead; the key says where that is
        tap(h, a, Id::new("tab midi"));
        let n = song(a).midi.len();
        assert!(h.see(a).iter().any(|x| x.0 == "Add at Chorus 1 1.1"), "{:?}", h.see(a).into_iter().map(|x| x.0).filter(|t| t.starts_with("Add")).collect::<Vec<_>>());
        tap(h, a, Id::new("add cue"));
        assert_eq!(song(a).midi.len(), n + 1);
        let c = |a: &App| song(a).midi.last().unwrap().clone();
        assert_eq!((a.sel_midi, c(a).section), (Some(c(a).id), song(a).sections[3].id));
        tap(h, a, Id::new(("bus", 3usize)));
        tap(h, a, Id::new(("midi", 3usize)));
        tap(h, a, Id::new("place").with("+"));
        tap(h, a, Id::new("midi a").with("+"));
        let b = song(a).tempos[0].beat_secs();
        assert_eq!((c(a).bus, c(a).kind, c(a).a), (3, MidiKind::Program, 61));
        assert!((c(a).offset - b).abs() < 1e-3);
        tap(h, a, Id::new("skip"));
        assert!(c(a).not_in_loop);
        tap(h, a, Id::new("drop cue"));
        assert_eq!((song(a).midi.len(), a.sel_midi), (n, None));
        // a word that is spoken
        tap(h, a, Id::new("tab voice"));
        let n = song(a).voice.len();
        tap(h, a, Id::new("add cue"));
        tap(h, a, Id::new(("word", 8usize)));
        assert_eq!((song(a).voice.len(), song(a).voice.last().unwrap().say.as_str()), (n + 1, CUE_WORDS[8].1));
        tap(h, a, Id::new("drop cue"));
        // what is moved while an automation cue is chosen is stored in it, and can be taken out again
        tap(h, a, Id::new("tab auto"));
        let n = song(a).autos.len();
        tap(h, a, Id::new("add cue"));
        assert_eq!(song(a).autos.len(), n + 1);
        let id = a.sel_auto.unwrap();
        let items = |a: &App| song(a).autos.iter().find(|c| c.id == id).unwrap().items.clone();
        let r = place(h, Id::new(("ch", Target::Bus(B_DRUMS)))).unwrap();
        drag(h, a, r.center(), r.center() + if a.st.skin == 2 { vec2(0.0, r.height() * 0.3) } else { vec2(-r.width() * 0.3, 0.0) });
        assert!(matches!(items(a)[..], [(Target::Bus(B_DRUMS), v)] if (0.6..0.8).contains(&v)), "{:?} in skin {}", items(a), a.st.skin);
        assert_eq!(a.bus_mix(B_DRUMS).vol, 1.0, "the mixer itself stays");
        tap(h, a, Id::new(("also", Target::PadOn, Some(0u8))));
        assert!(items(a).contains(&(Target::PadOn, 0.0)));
        tap(h, a, Id::new(("forget", Target::Bus(B_DRUMS))));
        assert_eq!(items(a), [(Target::PadOn, 0.0)]);
        tap(h, a, Id::new("drop cue"));
        assert_eq!(song(a).autos.len(), n);
    });
}
#[test]
fn songs_are_put_in_order_while_editing() {
    each(|h, a| {
        a.edit = Edit::Sections;
        h.see(a);
        let ids = |a: &App| a.set.songs.iter().map(|s| s.id).collect::<Vec<_>>();
        let was = ids(a);
        let at = |h: &Hand, id: u64| place(h, Id::new(("tile", id))).unwrap();
        let (from, to) = (at(h, was[2]), at(h, was[0]));
        let end = if a.st.skin == 1 { pos2(from.center().x, to.top() + 4.0) } else { pos2(to.left() + 4.0, from.center().y) };
        drag(h, a, from.center(), end);
        assert_eq!(ids(a), [was[2], was[0], was[1]], "in skin {}", a.st.skin);
        assert_eq!(a.set.songs[a.cur].id, was[0], "the same song is open");
        a.undo(true);
        assert_eq!(ids(a), was, "and back in one step");
        // the cross asks first
        tap(h, a, Id::new(("more", was[1])));
        assert_eq!(ids(a), was);
        assert!(matches!(a.confirm, Some((_, Confirm::RemoveSong(id))) if id == was[1]));
    });
}
/// Another song is picked while one plays: it is looked at below the one that plays, and begun where one wants.
#[test]
fn a_picked_song_is_shown_and_begun_where_one_wants() {
    each(|h, a| {
        let until = |h: &mut Hand, a: &mut App, what: &str, ok: &dyn Fn(&App) -> bool| {
            let since = Instant::now();
            while !ok(a) {
                h.frame(a, vec![]);
                std::thread::sleep(Duration::from_millis(3));
                assert!(since.elapsed().as_secs() < 40, "{what} in skin {}: song {} at {}, {:?}", a.st.skin, a.cur, a.now(), a.peek);
            }
        };
        let wait = |h: &mut Hand, a: &mut App, secs: f64| (0..(secs / 0.05).round() as usize).for_each(|_| drop(h.frame(a, vec![])));
        until(h, a, "ready", &|a| a.due().is_none());
        a.act(Action::PlayPause);
        until(h, a, "plays", &|a| a.playing());
        let (one, two) = (song(a).clone(), a.set.songs[1].clone());
        a.seek(one.section_start(1));
        until(h, a, "there", &|a| a.elem() == 1);
        h.see(a);
        // what is under a hand stays where it is
        let fixed = [Id::new("key play"), Id::new("strip"), Id::new(("ch", Target::Bus(B_DRUMS))), Id::new("master")];
        let was = fixed.map(|id| place(h, id));
        let tile = Id::new(("tile", two.id));
        let part = Id::new(("part", one.sections[3].id));
        assert!(was.iter().all(|r| r.is_some()) && place(h, part).is_some());
        tap(h, a, tile);
        assert!(a.pending == Some(1) && a.cur == 0 && a.peeked().is_some_and(|k| !k.chosen));
        let r = place(h, Id::new("peek")).expect("the picked song");
        assert!(place(h, part).is_none() && fixed.map(|id| place(h, id)) == was);
        assert!(r.height() >= 22.0 && fixed.iter().all(|id| !place(h, *id).unwrap().intersects(r.shrink(1.0))), "{r} in skin {}", a.st.skin);
        // left alone it makes way, and goes on waiting
        wait(h, a, 5.4);
        assert!(a.peeked().is_none() && a.pending == Some(1) && place(h, part).is_some());
        // a section begins at its start, a place in the hand at a bar, and never past the last one
        tap(h, a, tile);
        let x = |t: f64| r.left() + r.width() * (t / two.map_len()) as f32;
        let hook = two.sections.iter().position(|x| x.kind == Kind::Chorus).unwrap();
        let t = two.section_start(hook);
        h.press_at(a, pos2(x(t + 3.0), r.center().y));
        assert!(a.peeked().is_some_and(|k| k.chosen && k.to == t), "{:?} for {t}", a.peek);
        let bar = two.tempos[0].bar_secs();
        drag(h, a, pos2(x(t + 3.0), r.center().y), pos2(x(bar * 6.2), r.center().y));
        let k = a.peeked().unwrap();
        assert!((k.to - bar * 6.0).abs() < 0.02 || (k.to - two.bar_near(bar * 6.2, None)).abs() < 1e-6, "{k:?}, {bar} to a bar");
        drag(h, a, r.center(), r.right_center() + vec2(40.0, 0.0));
        let k = a.peeked().unwrap();
        assert!(k.to <= two.map_len() - bar + 1e-6 && k.to > two.map_len() - bar * 2.6, "{k:?} of {}", two.map_len());
        assert!(a.playing() && a.cur == 0 && a.audio.sh.enq.load(Relaxed) == -1, "nothing has happened to the song that plays");
        // it stays, and going back lets it go with its place
        wait(h, a, 8.0);
        assert!(a.peeked().is_some());
        tap(h, a, Id::new("back to playing"));
        assert!(a.pending.is_none() && a.peeked().is_none() && a.playing() && a.cur == 0 && place(h, part).is_some());
        // on stage as well, over to the hook
        a.go_on_stage();
        tap(h, a, tile);
        let r = place(h, Id::new("peek")).unwrap();
        h.press_at(a, pos2(r.left() + r.width() * ((t + 2.0) / two.map_len()) as f32, r.center().y));
        tap(h, a, Id::new("start here"));
        until(h, a, "on its way", &|a| a.ahead().over.is_some());
        assert!(a.cur == 0 && a.peeked().is_none() && a.ahead().next == format!("{} · {}", two.sections[hook].title(), two.title), "{:?}", a.ahead());
        h.see(a);
        assert!(place(h, Id::new("next section")).is_some(), "skin {}", a.st.skin);
        until(h, a, "the other song", &|a| a.cur == 1 && a.audio.sh.song.load(Relaxed) == two.id);
        assert!(a.playing() && a.cur == 1 && a.elem() == hook && a.now() >= t - 1e-3 && a.now() < t + 1.5, "{} for {t}", a.now());
        assert!(a.pending.is_none() && a.peeked().is_none());
        a.leave_stage();
        // editing is about the song that plays, so nothing covers it there
        a.pick_song(0);
        assert!(a.peeked().is_some());
        tap(h, a, Id::new("key edit"));
        assert!(a.edit != Edit::Off && a.peeked().is_none() && a.pending == Some(0));
    });
}
#[test]
fn a_click_that_came_with_the_song_goes_by_the_main_fader() {
    const OWN: [(u64, usize); 2] = [(901, B_CLICK), (902, B_GUIDE)];
    for stage in [false, true] {
        each(|h, a| {
            let s = &mut a.set.songs[0];
            let like = s.tracks[0].clone();
            s.tracks.extend(OWN.map(|(id, bus)| Track { id, name: format!("Own {bus}"), bus, vol: 0.0, ..like.clone() }));
            (s.click, s.voice_guide) = (false, false);
            if stage {
                a.go_on_stage();
            }
            for view in [MixView::Tracks, MixView::Buses] {
                a.mix = view;
                for (id, b) in OWN {
                    a.set.songs[0].tracks.iter_mut().find(|t| t.id == id).unwrap().vol = 0.0;
                    h.see(a);
                    assert!(place(h, Id::new(("ch", Target::Track(id)))).is_none(), "no fader of its own");
                    tap(h, a, Id::new(("missing", b)));
                    assert!(place(h, Id::new(("missing", b))).is_none() && place(h, Id::new(("ch", Target::Bus(b)))).is_some());
                    assert!(song(a).brought(b) == Some(true) && !song(a).click && !song(a).voice_guide, "the song's own, not the app's");
                }
            }
            if stage {
                a.leave_stage();
            }
        });
    }
}
/// A fader that lies on its side goes with two fingers that go along it, and up is louder there as well. An upright one leaves sideways
/// to the row of them, and rows that scroll are never moved instead.
#[test]
fn two_fingers_move_a_fader_that_lies_on_its_side() {
    each(|h, a| {
        assert!(a.st.swipe, "a new computer begins with it");
        a.st.swipe_speed = SWIPES.len() - 1;
        let swipe = |h: &mut Hand, a: &mut App, at: Pos2, by: Vec2| {
            (0..3).for_each(|_| drop(h.frame(a, vec![egui::Event::PointerMoved(at)])));
            for _ in 0..10 {
                h.frame(a, vec![egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: by / 10.0, modifiers: Modifiers::NONE }]);
            }
            // a pause ends the movement
            (0..8).for_each(|_| drop(h.frame(a, vec![])));
        };
        a.mix = MixView::Tracks;
        let (id, k) = song(a).tracks.iter().enumerate().find(|(_, t)| !t.for_band()).map(|(k, t)| (t.id, k)).unwrap();
        a.set.songs[0].tracks[k].vol = 0.5;
        h.see(a);
        let fader = Id::new(("ch", Target::Track(id)));
        let vol = |a: &App| song(a).tracks[k].vol;
        let near = |a: &App, v: f32, what: &str| assert!((vol(a) - v).abs() < 0.01, "{what}: {} in skin {} at {:?}", vol(a), a.st.skin, h_size(a));
        fn h_size(a: &App) -> usize {
            a.set.songs[0].tracks.len()
        }
        let at = place(h, fader).unwrap().center();
        swipe(h, a, at, vec2(44.0, 6.0));
        near(a, 0.7, "to the right");
        swipe(h, a, at, vec2(-88.0, 6.0));
        near(a, 0.3, "to the left");
        swipe(h, a, at, vec2(6.0, -44.0));
        near(a, 0.5, "up");
        swipe(h, a, at, vec2(0.0, 44.0));
        near(a, 0.3, "down");
        // the balance has the row while balances are shown
        a.pans = true;
        h.see(a);
        let at = h.ctx.read_response(Id::new(("pan", fader))).unwrap().rect.center();
        swipe(h, a, at, vec2(44.0, 0.0));
        near(a, 0.3, "the balance");
        assert_eq!(song(a).tracks[k].pan, 0.0);
        a.pans = false;
        // the groups stand upright in the last skin, and one of them may be out of sight to the right
        a.mix = MixView::Buses;
        h.see(a);
        let b = song(a).tracks[k].bus;
        let at = place(h, Id::new(("ch", Target::Bus(b)))).unwrap().center();
        let was = a.bus_mix(b).vol;
        swipe(h, a, at, vec2(-44.0, 0.0));
        assert_eq!(a.bus_mix(b).vol < was, a.st.skin == 1, "sideways moves only what lies on its side");
        swipe(h, a, at, vec2(0.0, 44.0));
        assert!(a.bus_mix(b).vol < was - 0.05, "{} of {was}", a.bus_mix(b).vol);
        // the volume of everything lies on its side in both
        let was = a.master();
        let at = place(h, Id::new("master")).unwrap().center();
        swipe(h, a, at, vec2(-44.0, 0.0));
        assert!((was - a.master() - 0.2).abs() < 0.01, "{} of {was}", a.master());
        // more tracks than there is room for: the rows scroll, and no fader goes along
        a.mix = MixView::Tracks;
        let t = song(a).tracks[k].clone();
        a.set.songs[0].tracks.extend((0..60).map(|i| Track { id: 9_000 + i, name: format!("More {i}"), ..t.clone() }));
        h.see(a);
        let was: Vec<f32> = song(a).tracks.iter().map(|t| t.vol).collect();
        let at = place(h, fader).unwrap().center();
        for by in [vec2(0.0, -90.0), vec2(90.0, 0.0), vec2(0.0, 90.0)] {
            swipe(h, a, at, by);
        }
        assert_eq!(was, song(a).tracks.iter().map(|t| t.vol).collect::<Vec<_>>(), "looking further down changes no level");
    });
}
/// The strip that a section is cut in goes with two fingers, as the waveform of the first skin does.
#[test]
fn two_fingers_move_and_draw_out_the_strip() {
    each(|h, a| {
        let wheel = |x: f32| egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(x, 0.0), modifiers: Modifiers::NONE };
        let settle = |h: &mut Hand, a: &mut App| (0..20).for_each(|_| drop(h.frame(a, vec![])));
        tap(h, a, Id::new("key edit"));
        let was = song(a).clone();
        let (sec, bar) = (was.sections[2].clone(), was.tempos[0].bar_secs());
        tap(h, a, Id::new(("part", sec.id)));
        go(h, a, 2);
        let r = place(h, Id::new("strip")).unwrap();
        let grips = |h: &Hand| [true, false].map(|f| place(h, Id::new(("trim", f))));
        let whole = grips(h);
        assert!(whole.iter().all(|g| g.is_some()) && a.cut_view.is_none());
        // moved, it goes with the fingers, also while a grip passes under the pointer
        h.frame(a, vec![egui::Event::PointerMoved(whole[0].unwrap().center() + vec2(-30.0, 0.0))]);
        for _ in 0..6 {
            h.frame(a, vec![wheel(-10.0)]);
        }
        settle(h, a);
        let now = grips(h);
        let by = now[1].unwrap().center().x - whole[1].unwrap().center().x;
        assert!((by + 60.0).abs() < 2.0, "{by} in skin {}", a.st.skin);
        // drawn out, what is under the pointer stays there
        let (_, from, to) = a.cut_view.unwrap();
        let m = pos2(r.left() + r.width() * 0.4, r.center().y);
        let under = |v: (u64, f64, f64)| v.1 + (v.2 - v.1) * 0.4;
        h.frame(a, vec![egui::Event::PointerMoved(m)]);
        h.frame(a, vec![egui::Event::Zoom(1.5)]);
        let v = a.cut_view.unwrap();
        assert!(((v.2 - v.1) * 1.5 - (to - from)).abs() < 1e-3 && (under(v) - under((0, from, to))).abs() < 0.02, "{v:?} from {from}..{to}");
        // no further than there is something to see, and never past the section or the recording
        for (zoom, x) in [(3.0, -4000.0), (3.0, 9000.0), (0.1, 500.0), (0.1, -500.0)] {
            for _ in 0..5 {
                h.frame(a, vec![egui::Event::Zoom(zoom), wheel(x)]);
            }
            settle(h, a);
            let v = a.cut_view.unwrap();
            assert!(v.1 < sec.end && v.2 > sec.start && v.2 - v.1 > 1.0 && v.2 - v.1 < was.duration + bar * 4.0, "{v:?} for {sec:?}");
            // a grip out of the picture isn't left lying on something else
            assert!(grips(h).into_iter().flatten().all(|g| r.expand(1.0).contains_rect(g)), "{:?}", grips(h));
        }
        assert_eq!(song(a), &was, "looking changes nothing");
        // chosen again, all of it is in sight again
        tap(h, a, Id::new(("part", sec.id)));
        assert!(a.cut_view.is_none() && grips(h) == whole);
        // its end is cut where it is seen, by the beat
        let end = whole[1].unwrap().center();
        h.frame(a, vec![egui::Event::PointerMoved(end)]);
        h.frame(a, vec![egui::Event::Zoom(1.4)]);
        h.see(a);
        let v = a.cut_view.unwrap();
        let beat = was.tempos[0].beat_secs();
        let y = grips(h)[1].unwrap().center();
        drag(h, a, y, y - vec2((beat * 2.1 / (v.2 - v.1)) as f32 * r.width(), 0.0));
        assert!((song(a).sections[2].end - sec.end + beat * 2.0).abs() < 1e-3, "{} in skin {}", song(a).sections[2].end - sec.end, a.st.skin);
        assert_eq!(a.cut_view, Some(v), "and the picture stays");
        // the playhead is brought back into sight when it is sent somewhere
        let last = song(a).section_start(3) - beat;
        for (t, x) in [(song(a).section_start(2), -4000.0), (last, 4000.0)] {
            h.frame(a, vec![egui::Event::PointerMoved(m)]);
            h.frame(a, vec![egui::Event::Zoom(3.0)]);
            a.bring(song(a).section_start(2) + beat * 5.0);
            settle(h, a);
            h.frame(a, vec![wheel(x)]);
            settle(h, a);
            a.bring(t);
            let since = Instant::now();
            while a.scroll.is_some() {
                h.see(a);
                assert!(since.elapsed().as_secs() < 10);
            }
            h.see(a);
            let (v, at) = (a.cut_view.unwrap(), sec.start + t - song(a).section_start(2));
            assert!(v.1 <= at + 1e-3 && v.2 >= at, "{at} in {v:?}, skin {}", a.st.skin);
        }
        // and with the editing the look at it ends
        tap(h, a, Id::new("key edit"));
        assert!(a.cut_view.is_none());
    });
}
