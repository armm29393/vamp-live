//! The mixer's faders, reached from their bus.
use super::*;

/// A practice song with three guitars and two kinds of drums.
fn grouped(a: &mut App) -> [u64; 3] {
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40);
    }
    a.preview("bustracks");
    (a.open_buses, a.bus_shown) = ([false; NBUS], None);
    let l: Vec<u64> = a.set.songs[0].tracks.iter().filter(|t| t.bus == EG).map(|t| t.id).collect();
    l.try_into().unwrap()
}
const EG: usize = 8;

#[test]
fn a_bus_opens_beside_itself() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        for stage in [false, true] {
            let (mut h, mut a) = Hand::new(size);
            let eg = grouped(&mut a);
            if stage {
                a.go_on_stage();
            }
            h.see(&mut a);
            let place = |h: &Hand, id: Id| h.ctx.read_response(id).filter(|r| r.interact_rect.width() > 40.0).map(|r| (r.rect, r.interact_rect));
            let bus = |b: usize| Id::new(("ch", Target::Bus(b)));
            let track = |id: u64| Id::new(("ch", Target::Track(id)));
            let arrow = |h: &Hand, b: usize| h.ctx.read_response(Id::new(("bus tab", b))).map(|r| r.interact_rect);
            assert!(eg.iter().all(|t| place(&h, track(*t)).is_none()), "closed at first");
            assert!(arrow(&h, B_DRUMS).is_some() && arrow(&h, 5).is_none(), "a bus with one track has nothing to open");
            // what stands before the bus stays where it is, unless its tracks need the room
            let was = place(&h, bus(B_DRUMS)).unwrap().0;
            let at = arrow(&h, EG).expect("on screen").center();
            h.press_at(&mut a, at);
            for _ in 0..2 {
                h.see(&mut a);
            }
            let l: Vec<(Rect, Rect)> = eg.iter().map(|t| place(&h, track(*t)).unwrap_or_else(|| panic!("open at {size:?}"))).collect();
            assert!(l.iter().all(|r| (r.0.width() - r.1.width()).abs() < 1.0), "all three in sight at {size:?}: {l:?}");
            assert!(l.windows(2).all(|w| w[0].0.right() < w[1].0.left()));
            assert!(place(&h, bus(EG)).is_some_and(|r| r.0.right() < l[0].0.left() && (r.0.width() - r.1.width()).abs() < 1.0), "right beside their bus at {size:?}");
            assert!(place(&h, bus(B_DRUMS)).is_none_or(|r| r.0.left() <= was.left() + 0.5));
            // each moves by itself
            let before = a.set.songs[0].clone();
            let from = l[1].0.center();
            let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            h.frame(&mut a, vec![egui::Event::PointerMoved(from)]);
            h.frame(&mut a, vec![b(from, true)]);
            (1..=5).for_each(|k| drop(h.frame(&mut a, vec![egui::Event::PointerMoved(from + vec2(0.0, k as f32 * 9.0))])));
            h.frame(&mut a, vec![b(from + vec2(0.0, 45.0), false)]);
            let mute = h.ctx.read_response(track(eg[2]).with("m")).unwrap().rect.center();
            h.press_at(&mut a, mute);
            let solo = h.ctx.read_response(track(eg[0]).with("s")).unwrap().rect.center();
            h.press_at(&mut a, solo);
            let s = &a.set.songs[0];
            for (t, o) in s.tracks.iter().zip(&before.tracks) {
                assert_eq!((t.id, t.pan), (o.id, o.pan));
                assert_eq!((t.vol != o.vol, t.mute, t.solo), (t.id == eg[1], t.id == eg[2], t.id == eg[0]), "{}", t.name);
            }
            // a hand on the name doesn't change the order from here
            let name = h.ctx.read_response(Id::new(("move", eg[0]))).unwrap().rect.center();
            h.frame(&mut a, vec![egui::Event::PointerMoved(name), b(name, true)]);
            (1..=5).for_each(|k| drop(h.frame(&mut a, vec![egui::Event::PointerMoved(name + vec2(k as f32 * 40.0, 0.0))])));
            h.frame(&mut a, vec![b(name + vec2(200.0, 0.0), false)]);
            h.see(&mut a);
            assert!(a.set.songs[0].tracks.iter().zip(&before.tracks).all(|(t, o)| t.id == o.id));
            // the same arrow puts them away; another song without such a bus shows none
            assert!(a.open_buses[EG]);
            let at = arrow(&h, EG).unwrap().center();
            h.press_at(&mut a, at);
            h.see(&mut a);
            h.see(&mut a);
            assert!(!a.open_buses[EG] && eg.iter().all(|t| place(&h, track(*t)).is_none()));
            a.open_buses = [true; NBUS];
            a.go_song(1);
            h.see(&mut a);
            assert!((0..NBUS).all(|b| arrow(&h, b).is_none()));
            assert_eq!(a.stage, stage);
            healthy(&a);
        }
    }
}

/// Drags something from one point to another, and lets it rest there first as a hand does.
fn drag(h: &mut Hand, a: &mut App, from: Pos2, to: Pos2) {
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for _ in 0..8 {
        h.frame(a, vec![egui::Event::PointerMoved(from)]);
    }
    h.frame(a, vec![b(from, true)]);
    (1..=5).for_each(|k| drop(h.frame(a, vec![egui::Event::PointerMoved(from.lerp(to, k as f32 / 5.0))])));
    h.frame(a, vec![b(to, false)]);
}

#[test]
fn the_scroll_bar_leaves_the_balance_alone() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        for buses in [false, true] {
            let (mut h, mut a) = Hand::new(size);
            let eg = grouped(&mut a);
            // more tracks than fit side by side
            let more: Vec<Track> = (1..4).flat_map(|n| a.set.songs[0].tracks.iter().map(move |t| Track { id: t.id + n * 1_000_000, ..t.clone() }).collect::<Vec<_>>()).collect();
            a.set.songs[0].tracks.extend(more);
            let id = if buses { eg[0] } else { a.set.songs[0].tracks[1].id };
            if buses {
                (a.mix, a.open_buses[EG], a.bus_shown) = (MixView::Buses, true, Some(EG));
            } else {
                a.mix = MixView::Tracks;
            }
            (0..3).for_each(|_| drop(h.see(&mut a)));
            let bar = |h: &Hand| h.ctx.read_response(Id::new(("pan", id))).expect("on screen").rect;
            let r = bar(&h);
            assert!(r.is_positive() && r.bottom() < size.y, "{r:?} at {size:?}");
            for y in [r.top() + 1.0, r.center().y, r.bottom() - 1.0] {
                a.set.songs[0].tracks.iter_mut().for_each(|t| t.pan = 0.0);
                h.see(&mut a);
                let from = pos2(r.center().x, y);
                drag(&mut h, &mut a, from, from + vec2(24.0, 0.0));
                let pan = a.set.songs[0].tracks.iter().find(|t| t.id == id).unwrap().pan;
                assert!(pan > 0.3, "{} px above its lower edge at {size:?}, buses {buses}: {pan}", r.bottom() - y);
                assert!((bar(&h).left() - r.left()).abs() < 0.5, "and the strip stays where it is");
            }
            // the bar itself still works, right below: pressed beside its handle, it comes to the hand
            let from = pos2(r.left().max(size.x * 0.25), r.bottom() + 6.0);
            drag(&mut h, &mut a, from, from + vec2(60.0, 0.0));
            h.see(&mut a);
            let now = h.ctx.read_response(Id::new(("pan", id))).filter(|x| x.rect.is_positive()).map(|x| x.rect.left());
            assert!(now.is_none_or(|x| (x - r.left()).abs() > 20.0), "scrolled at {size:?}, buses {buses}: {now:?} from {}", r.left());
        }
    }
}
