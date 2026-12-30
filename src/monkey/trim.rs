//! The ends of a section, dragged by the beat.
use super::*;

pub(super) fn ready(a: &mut App) {
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40);
    }
}
pub(super) fn grip(h: &Hand, front: bool) -> Option<Rect> {
    h.ctx.read_response(Id::new(("trim", front))).map(|r| r.interact_rect)
}
/// Takes a grip by so many points; `on_way` looks at the app while it is held.
fn pull(h: &mut Hand, a: &mut App, front: bool, by: f32, on_way: impl Fn(&App)) {
    let from = grip(h, front).expect("a grip").center();
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(a, vec![egui::Event::PointerMoved(from)]);
    h.frame(a, vec![b(from, true)]);
    for k in 1..=5 {
        h.frame(a, vec![egui::Event::PointerMoved(from + vec2(by * k as f32 / 5.0, 0.0))]);
    }
    h.frame(a, vec![]);
    on_way(a);
    h.frame(a, vec![b(from + vec2(by, 0.0), false)]);
    h.see(a);
}
#[test]
fn a_section_is_trimmed_by_hand() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        ready(&mut a);
        h.see(&mut a);
        a.edit = Edit::Sections;
        h.see(&mut a);
        assert!(grip(&h, true).is_none(), "nothing chosen, nothing to take hold of");
        // chosen by a tap, it has a grip on each side
        let wave = h.ctx.read_response(Id::new("wave")).unwrap().rect;
        let s = a.set.songs[0].clone();
        let pps = (crate::screen::ui::WAVE_PPS * a.zoom as f64 * s.ratio()) as f32;
        a.seek(s.section_start(2));
        let t = Instant::now();
        while a.elem() != 2 {
            h.see(&mut a);
            assert!(t.elapsed().as_secs() < 10);
        }
        h.press_at(&mut a, pos2(wave.left() + 75.0 + 90.0, wave.top() + 32.0));
        h.see(&mut a);
        assert_eq!(a.sel_sec, Some(s.sections[2].id));
        let ends = |a: &App| a.set.songs[0].sections.iter().map(|x| (x.start, x.end)).collect::<Vec<_>>();
        let was = ends(&a);
        let beat = s.tempos[0].beat_secs();
        let px = beat as f32 * pps;
        let (x, y) = (grip(&h, true).unwrap(), grip(&h, false).unwrap());
        assert!((y.left() - x.right() - (s.sections[2].len() as f32 * pps)).abs() < 8.0, "outside the section, so the whole of it can be seen");
        // the start by three beats; a hand that isn't quite on the beat snaps to it. Nothing changes before it lets go
        pull(&mut h, &mut a, true, px * 3.3, |a| {
            assert_eq!(ends(a), was);
            assert!(a.trim.is_some_and(|t| t.front && (t.to - was[2].0 - beat * 3.0).abs() < 1e-6), "{:?}", a.trim);
        });
        let mut want = was.clone();
        want[2].0 += beat * 3.0;
        let same = |a: &App, want: &[(f64, f64)]| ends(a).iter().zip(want).all(|(a, b)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        assert!(same(&a, &want) && a.trim.is_none(), "{:?}", ends(&a));
        assert_eq!(a.sel_sec, Some(s.sections[2].id), "still chosen");
        // the bar it begins in counts among the bars left: 8 less three beats
        a.seek(a.set.songs[0].section_start(2));
        h.see(&mut a);
        std::thread::sleep(Duration::from_millis(60));
        h.see(&mut a);
        assert_eq!(a.ahead().bars, Some(8));
        // one step back
        a.undo(true);
        h.see(&mut a);
        assert_eq!(ends(&a), was);
        // the end by two bars and a beat, with the cue that was there; then given back, and more than was there at first
        a.zoom = 0.6;
        let px = px * 0.6;
        a.seek(s.section_start(2));
        h.see(&mut a);
        std::thread::sleep(Duration::from_millis(60));
        h.see(&mut a);
        assert!(a.set.songs[0].voice.iter().any(|c| c.section == s.sections[2].id));
        pull(&mut h, &mut a, false, -px * 9.0, |_| {});
        want = was.clone();
        want[2].1 -= beat * 9.0;
        assert!(same(&a, &want), "{:?}", ends(&a));
        assert!(!a.set.songs[0].voice.iter().any(|c| c.section == s.sections[2].id) && a.toast.is_some(), "it says that a cue is gone");
        pull(&mut h, &mut a, false, px * 11.0, |_| {});
        want[2].1 = was[2].1 + beat * 2.0;
        assert!(same(&a, &want), "{:?}", ends(&a));
        // far past the other end, one beat stays
        pull(&mut h, &mut a, false, -2000.0, |_| {});
        assert!((a.set.songs[0].sections[2].len() - beat).abs() < 1e-6);
        // only held: nothing
        let now = ends(&a);
        pull(&mut h, &mut a, false, 0.0, |_| {});
        pull(&mut h, &mut a, true, px * 0.2, |_| {});
        assert_eq!(ends(&a), now);
        healthy(&a);
        // the keys, by the beat and by the bar
        for (unit, n) in [("Beat", 1.0), ("Bar", 4.0)] {
            a.undo(true);
            h.see(&mut a);
            h.press(&mut a, unit);
            let was = ends(&a);
            let plus: Vec<Pos2> = h.see(&mut a).into_iter().filter(|x| x.0 == " + ").map(|x| x.1.center()).collect();
            h.press_at(&mut a, plus[1]);
            h.see(&mut a);
            assert!((was[2].1 - ends(&a)[2].1 - beat * n).abs() < 1e-6, "{unit} at {size:?}: {was:?} {:?}", ends(&a));
        }
        // on stage there is nothing to take hold of
        a.go_on_stage();
        h.see(&mut a);
        assert!(a.trim.is_none() && grip(&h, true).is_none() && grip(&h, false).is_none());
    }
}
/// Any end pulled anywhere, at any zoom: at least a beat stays, and every cut is on a beat.
#[test]
fn trimming_at_random_stays_on_the_beat() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    ready(&mut a);
    a.edit = Edit::Sections;
    let mut r = Rng(77);
    let mut pulled = 0;
    for _ in 0..60 {
        a.cur = r.n(a.set.songs.len());
        let (i, start) = {
            let s = &a.set.songs[a.cur];
            let i = r.n(s.sections.len());
            (i, s.section_start(i))
        };
        a.sel_sec = Some(a.set.songs[a.cur].sections[i].id);
        a.zoom = [0.3, 0.6, 1.0, 2.5][r.n(4)];
        h.see(&mut a);
        a.seek(start);
        std::thread::sleep(Duration::from_millis(10));
        h.see(&mut a);
        let front = r.n(2) == 0;
        if grip(&h, front).is_some() {
            pull(&mut h, &mut a, front, r.n(900) as f32 - 450.0, |_| {});
            pulled += 1;
        }
        if r.n(6) == 0 {
            a.undo(r.n(4) != 0);
        }
        healthy(&a);
        for s in &a.set.songs {
            let cuts = s.cuts();
            for x in &s.sections {
                assert!(x.len() > s.tempo_at(x.start + 1e-4).beat_secs() * 0.94, "{} {x:?}", s.title);
                assert!([x.start, x.end].iter().all(|t| cuts.iter().any(|c| (c - t).abs() < 2e-3)), "{} {x:?}", s.title);
            }
        }
    }
    assert!(pulled > 25, "{pulled}");
}
/// Two fingers move the song wherever the pointer is on it, also while a grip or a key on top of it passes under.
#[test]
fn a_grip_does_not_stop_the_scrolling() {
    let (mut h, mut a) = Hand::new(vec2(1366.0, 900.0));
    ready(&mut a);
    a.st.snap = false;
    a.edit = Edit::Sections;
    let s = a.set.songs[0].clone();
    a.sel_sec = Some(s.sections[1].id);
    a.seek(s.section_start(1));
    for _ in 0..20 {
        h.see(&mut a);
        std::thread::sleep(Duration::from_millis(5));
    }
    let wheel = |x: f32| egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(x, 0.0), modifiers: Modifiers::NONE };
    let pps = crate::screen::ui::WAVE_PPS * a.zoom as f64 * s.ratio();
    let mut on_grip = 0;
    // the end of the section comes from the right, passes under the pointer and goes on
    let at = grip(&h, false).expect("a grip").center() - vec2(60.0, 0.0);
    h.frame(&mut a, vec![egui::Event::PointerMoved(at)]);
    let mut was = a.scroll.unwrap_or(a.now());
    for by in [-1.0f32, 1.0] {
        for n in 0..30 {
            h.frame(&mut a, vec![wheel(by * 4.0)]);
            (0..14).for_each(|_| drop(h.frame(&mut a, vec![])));
            let now = a.scroll.unwrap_or(a.now());
            assert!(((now - was) * pps + by as f64 * 4.0).abs() < 1.5, "step {n} by {by}: moved {} px", (now - was) * pps);
            was = now;
            on_grip += grip(&h, false).is_some_and(|g| g.contains(at)) as u32;
        }
    }
    assert!(on_grip > 5, "the pointer was on the grip {on_grip} times");
    healthy(&a);
}
