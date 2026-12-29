//! The way in and the way out of a song, dragged on the waveform and stepped with the keys.
use super::trim::{grip, ready};
use super::*;

fn tab(h: &Hand, out: bool) -> Option<Rect> {
    h.ctx.read_response(Id::new(("fade", out))).map(|r| r.interact_rect)
}
fn pull(h: &mut Hand, a: &mut App, out: bool, by: f32, on_way: impl Fn(&App, &[(String, Rect, Rect)])) {
    let from = tab(h, out).expect("a grip").center();
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(a, vec![egui::Event::PointerMoved(from)]);
    h.frame(a, vec![b(from, true)]);
    for k in 1..=5 {
        h.frame(a, vec![egui::Event::PointerMoved(from + vec2(by * k as f32 / 5.0, 0.0))]);
    }
    let l = h.frame(a, vec![]);
    on_way(a, &l);
    h.frame(a, vec![b(from + vec2(by, 0.0), false)]);
    h.see(a);
}
fn to(h: &mut Hand, a: &mut App, i: usize) {
    let t = a.set.songs[0].section_start(i);
    a.seek(t);
    let t = Instant::now();
    while a.elem() != i {
        h.see(a);
        assert!(t.elapsed().as_secs() < 10);
    }
    h.see(a);
}
#[test]
fn a_song_fades_in_and_out_by_hand() {
    for size in [vec2(1366.0, 900.0), vec2(1060.0, 640.0)] {
        let (mut h, mut a) = Hand::new(size);
        ready(&mut a);
        h.see(&mut a);
        assert!(tab(&h, false).is_none(), "only while sections are edited");
        a.edit = Edit::Sections;
        h.see(&mut a);
        let s = a.set.songs[0].clone();
        let (beat, last) = (s.tempos[0].beat_secs(), s.sections.len() - 1);
        let px = (crate::screen::ui::WAVE_PPS * a.zoom as f64 * s.ratio() * beat) as f32;
        assert_eq!((s.fade(false), s.fade(true), s.fade_room(false).map(|r| r.0)), (0.0, 0.0, Some(1)), "the count before it has no music");
        let fades = |a: &App| [false, true].map(|o| (a.set.songs[0].fade(o) / beat * 1000.0).round() / 1000.0);
        // in by three beats: the nearest one is taken, and the song changes when it is let go
        to(&mut h, &mut a, 1);
        pull(&mut h, &mut a, false, px * 3.3, |a, l| {
            assert_eq!(fades(a), [0.0, 0.0]);
            assert!(a.fade_drag.is_some_and(|d| !d.out && (d.secs - beat * 3.0).abs() < 1e-6), "{:?}", a.fade_drag);
            assert!(l.iter().any(|x| x.0 == "Fade in 3 beats"), "{:?}", l.iter().map(|x| &x.0).collect::<Vec<_>>());
        });
        assert_eq!((fades(&a), a.fade_drag.is_none()), ([3.0, 0.0], true));
        a.undo(true);
        h.see(&mut a);
        assert_eq!(fades(&a), [0.0, 0.0], "one step back");
        // far past the end of the section it fills it, and its grip stays clear of the ones for trimming
        a.sel_sec = Some(s.sections[1].id);
        h.see(&mut a);
        pull(&mut h, &mut a, false, 3000.0, |_, _| {});
        assert!((a.set.songs[0].fade(false) - s.sections[1].len()).abs() < 1e-6);
        for t in [false, true].into_iter().filter_map(|f| grip(&h, f)) {
            assert!(!t.shrink(0.5).intersects(tab(&h, false).unwrap()), "{t} under {:?}", tab(&h, false));
        }
        pull(&mut h, &mut a, false, -3000.0, |_, _| {});
        assert_eq!(fades(&a), [0.0, 0.0]);
        // out, over the last bar; two fingers still move the song under the grip
        to(&mut h, &mut a, last);
        a.sel_sec = Some(s.sections[last].id);
        h.see(&mut a);
        pull(&mut h, &mut a, true, -px * 4.2, |_, l| assert!(l.iter().any(|x| x.0 == "Fade out 1 bar")));
        assert_eq!(fades(&a), [0.0, 4.0]);
        // the keys: a bar more, then beats
        let key = |h: &mut Hand, a: &mut App, plus: bool| {
            let l = h.see(a);
            let y = l.iter().find(|x| x.0 == "Fade out").expect("its keys").1;
            let at = l.iter().filter(|x| x.0 == if plus { " + " } else { " – " } && (x.1.center().y - y.center().y).abs() < 6.0 && x.1.left() > y.right()).map(|x| (x.1, x.2)).min_by(|a, b| a.0.left().total_cmp(&b.0.left())).unwrap();
            assert!(at.1.contains_rect(at.0) && at.1.contains_rect(y), "can be seen at {size:?}");
            h.press_at(a, at.0.center());
            h.see(a);
        };
        h.press(&mut a, "Bar");
        key(&mut h, &mut a, true);
        assert_eq!(fades(&a), [0.0, 8.0]);
        key(&mut h, &mut a, true);
        assert_eq!(fades(&a), [0.0, 8.0], "no longer than its section");
        h.press(&mut a, "Beat");
        key(&mut h, &mut a, false);
        assert_eq!(fades(&a), [0.0, 7.0]);
        // its shape is picked from a menu of pictures; the way in keeps its own
        assert_eq!(a.set.songs[0].fade_curves, [Curve::Straight; 2]);
        let y = h.see(&mut a).iter().find(|x| x.0 == "Fade out").unwrap().1;
        let plus = h.see(&mut a).iter().filter(|x| x.0 == " + " && x.1.left() > y.right() && (x.1.center().y - y.center().y).abs() < 6.0).map(|x| x.1).min_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
        for c in [Curve::Quiet, Curve::Smooth] {
            h.press_at(&mut a, plus.right_center() + vec2(45.0, 0.0));
            h.press(&mut a, c.words().1);
            h.see(&mut a);
            assert_eq!(a.set.songs[0].fade_curves, [Curve::Straight, c]);
            assert!(!h.see(&mut a).iter().any(|x| x.0 == "Loud for longer"), "the menu closes");
        }
        a.undo(true);
        h.see(&mut a);
        assert_eq!((a.set.songs[0].fade_curves, fades(&a)), ([Curve::Straight, Curve::Quiet], [0.0, 7.0]), "one step back is one shape back");
        // the five seconds from the song window are the same thing: a hand on the grip takes over
        (a.set.songs[0].end_fade, a.set.songs[0].fade_out) = (true, 0.0);
        h.see(&mut a);
        assert!((a.set.songs[0].fade(true) * s.ratio() - s.sections[last].len().min(5.0)).abs() < 0.01 || a.set.songs[0].fade(true) * s.ratio() > 3.0);
        pull(&mut h, &mut a, true, 3000.0, |_, _| {});
        assert!(!a.set.songs[0].end_fade && fades(&a) == [0.0, 0.0]);
        // a section that isn't at an end has none
        a.sel_sec = Some(s.sections[2].id);
        assert!(!h.see(&mut a).iter().any(|x| x.0 == "Fade in" || x.0 == "Fade out"));
        healthy(&a);
        a.go_on_stage();
        h.see(&mut a);
        assert!(tab(&h, false).is_none() && tab(&h, true).is_none(), "nothing to take hold of on stage");
    }
}
