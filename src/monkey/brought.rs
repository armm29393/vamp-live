//! Songs that bring a click and a guide of their own: the app's Click and Guide faders are for those too.
use super::*;

const CLICK: u64 = 901;
const GUIDE: u64 = 902;
/// The first practice song with a click and a guide among its stems, set in ways nobody could see any more.
fn theirs(size: Vec2) -> (Hand, App) {
    let (mut h, mut a) = Hand::new(size);
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40, "ready");
    }
    let s = &mut a.set.songs[0];
    let like = s.tracks[0].clone();
    s.tracks.insert(0, Track { id: CLICK, name: "Click Track".into(), bus: B_CLICK, vol: 0.3, solo: true, ..like.clone() });
    s.tracks.insert(3, Track { id: GUIDE, name: "Cues".into(), bus: B_GUIDE, vol: 0.4, ..like });
    (s.click, s.voice_guide, s.pad_on) = (false, false, false);
    a.st.auto_pan = true;
    h.see(&mut a);
    (h, a)
}
fn at(a: &mut App, id: u64) -> &mut Track {
    a.set.songs[0].tracks.iter_mut().find(|t| t.id == id).unwrap()
}
/// How loud click and guide are on the left, and the music on the right.
fn loud(a: &App) -> [f32; 2] {
    let o = a.bounce_for(0, 6.0).0;
    [0, 1].map(|c| o[1024..].chunks_exact(2).map(|f| f[c].abs()).fold(0.0, f32::max))
}
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() <= b.max(0.01) * 0.02
}
#[test]
fn stems_for_the_band_have_no_faders_of_their_own() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = theirs(size);
        for view in [MixView::Tracks, MixView::Buses] {
            a.mix = view;
            let l = h.see(&mut a);
            assert!([CLICK, GUIDE].iter().all(|id| h.ctx.read_response(Id::new(("ch", Target::Track(*id)))).is_none()), "{view:?}");
            assert!(!l.iter().any(|x| x.0 == "Click Track" || x.0 == "Cues"), "{view:?}");
            assert!([B_CLICK, B_GUIDE].iter().all(|b| h.ctx.read_response(Id::new(("ch", Target::Bus(*b)))).is_some()));
        }
        // the strips that are left can still be put in another order, past the ones out of sight
        a.mix = MixView::Tracks;
        h.see(&mut a);
        let ids = |a: &App| a.set.songs[0].tracks.iter().map(|t| t.id).filter(|t| ![CLICK, GUIDE].contains(t)).collect::<Vec<_>>();
        let before = ids(&a);
        let place = |h: &Hand, id: u64| h.ctx.read_response(Id::new(("move", id))).unwrap().rect.center();
        for (from, to) in [(0, 3), (3, 1)] {
            let was = ids(&a);
            let (p, q) = (place(&h, was[from]), place(&h, was[to]));
            let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            h.frame(&mut a, vec![egui::Event::PointerMoved(p)]);
            h.frame(&mut a, vec![b(p, true)]);
            for k in 1..=6 {
                h.frame(&mut a, vec![egui::Event::PointerMoved(p + (q - p) * k as f32 / 6.0)]);
            }
            h.frame(&mut a, vec![b(q, false)]);
            h.see(&mut a);
            let mut want = was.clone();
            let t = want.remove(from);
            want.insert(to, t);
            assert_eq!(ids(&a), want, "{from} to {to}, from {before:?}");
        }
        assert_eq!(a.set.songs[0].tracks.iter().filter(|t| [CLICK, GUIDE].contains(&t.id)).count(), 2);
        healthy(&a);
    }
}
#[test]
fn stems_for_the_band_go_by_the_main_faders() {
    let (_, mut a) = theirs(vec2(1366.0, 900.0));
    let got = loud(&a);
    assert!(got[1] > 0.05, "a solo nobody can see silences nothing: {got:?}");
    for id in [CLICK, GUIDE] {
        (at(&mut a, id).vol, at(&mut a, id).solo) = (1.0, false);
    }
    let whole = loud(&a);
    assert!(same(got[0], whole[0]) && same(got[1], whole[1]), "nor does a volume nobody can see make it softer: {got:?}, {whole:?}");
    // the band keeps them when something else is alone, as it keeps the app's own click
    a.set.songs[0].tracks.iter_mut().find(|t| t.bus == B_DRUMS).unwrap().solo = true;
    assert!(same(loud(&a)[0], whole[0]));
    a.set.songs[0].tracks.iter_mut().for_each(|t| t.solo = false);
    a.set_value(Target::Master, 0.0);
    let o = loud(&a);
    assert!(same(o[0], whole[0]) && o[1] == 0.0, "{o:?}");
    a.set_value(Target::Master, 1.0);
    // the main faders and their mutes
    a.act(Action::MuteGuide);
    let click = loud(&a)[0];
    a.set_value(Target::Bus(B_CLICK), 0.5);
    let half = loud(&a)[0];
    assert!(click > 0.05 && same(half, click * 0.5), "{half} of {click}");
    a.act(Action::MuteClick);
    assert_eq!(loud(&a)[0], 0.0);
    a.act(Action::MuteClick);
    // one that was off stays off, also when it was off by its fader
    at(&mut a, CLICK).mute = true;
    assert_eq!(loud(&a)[0], 0.0);
    (at(&mut a, CLICK).mute, at(&mut a, CLICK).vol) = (false, 0.0);
    assert_eq!(loud(&a)[0], 0.0);
}
#[test]
fn stems_for_the_band_can_be_let_in_again() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        for stage in [false, true] {
            let (mut h, mut a) = theirs(size);
            (at(&mut a, CLICK).mute, at(&mut a, GUIDE).vol) = (true, 0.0);
            if stage {
                a.go_on_stage();
            }
            // right on the main faders, click first
            let n = |h: &mut Hand, a: &mut App| h.see(a).iter().filter(|x| x.0 == "Turn on").count();
            assert_eq!(n(&mut h, &mut a), 2, "{size:?} {stage}");
            for left in [1, 0] {
                h.press(&mut a, "Turn on");
                assert_eq!(n(&mut h, &mut a), left);
            }
            let s = &a.set.songs[0];
            assert!(!s.click && !s.voice_guide && s.tracks.iter().all(|t| !t.mute && t.vol > 0.0), "the song's own, not the app's");
        }
        // in the song's window: one click or the other, never both
        let (mut h, mut a) = theirs(size);
        a.song_win = Some(a.set.songs[0].id);
        a.show_clicks = true;
        (0..20).for_each(|_| drop(h.frame(&mut a, vec![])));
        let now = |a: &mut App| (a.set.songs[0].click, at(a, CLICK).mute);
        h.press(&mut a, "Built-in click");
        assert_eq!(now(&mut a), (true, true));
        h.press(&mut a, "The song's own click");
        assert_eq!(now(&mut a), (false, false));
        h.press(&mut a, "The song's own click");
        assert_eq!(now(&mut a), (false, true));
        h.press(&mut a, "The song's own guide");
        assert!(at(&mut a, GUIDE).mute && !a.set.songs[0].voice_guide);
        healthy(&a);
    }
}
#[test]
fn the_check_knows_stems_for_the_band() {
    let (_, mut a) = theirs(vec2(1366.0, 900.0));
    let has = |a: &App, w: &str| a.findings().into_iter().find(|f| f.text.contains(w));
    assert!(has(&a, "Solo").is_none() && has(&a, "The click is off").is_none());
    (at(&mut a, CLICK).mute, at(&mut a, GUIDE).vol) = (true, 0.0);
    a.act(Action::MuteClick);
    assert!(has(&a, "Muted").unwrap().more.contains("Cues"));
    // the main one first, then the song's own
    for left in [true, false] {
        a.mend(has(&a, "The click is off").unwrap().mend.unwrap());
        assert_eq!(has(&a, "The click is off").is_some(), left);
    }
    assert!(!a.bus_mix(B_CLICK).mute && !at(&mut a, CLICK).mute && !a.set.songs[0].click);
}
