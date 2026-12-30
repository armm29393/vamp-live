//! Songs from the Playback app: chosen, checked and brought in on the real screen.
use super::*;
use crate::library::playback::{look, tests::sample};
use crate::screen::playback::Theirs;

#[test]
fn songs_are_chosen_and_come_over() {
    let home = sample("screen");
    for (size, th) in [(vec2(1366.0, 900.0), false), (vec2(1060.0, 640.0), true)] {
        let (mut h, mut a) = Hand::new(size);
        let settle = |a: &mut App| {
            let t = Instant::now();
            while a.set.songs.is_empty() || !a.busy.is_empty() {
                a.tick();
                std::thread::sleep(Duration::from_millis(5));
                assert!(t.elapsed().as_secs() < 40);
            }
        };
        settle(&mut a);
        a.st.lang = if th { Lang::Th } else { Lang::En };
        let say = |t: &str, e: &str| if th { crate::screen::thai::shape(t) } else { e.into() };
        assert!(!a.has_theirs(), "tests stay out of the person's own songs");
        let n = a.set.songs.len();
        a.theirs = Some(Theirs { ver: 1, list: None, on: vec![] });
        h.see(&mut a);
        a.got_theirs(2, Ok(vec![]));
        assert!(a.theirs.as_ref().unwrap().list.is_none(), "an answer to an older question is dropped");
        a.got_theirs(1, look(&home));
        let l = h.see(&mut a);
        let whole = h.ctx.memory(|m| m.area_rect(Id::new("theirs"))).unwrap();
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(whole), "{whole:?} fits");
        assert!(l.iter().any(|x| x.0 == "Lent – Band"), "what can't come along is shown as well");
        // a song on loan can't be ticked
        h.press(&mut a, "Lent – Band");
        assert!(a.theirs.as_ref().unwrap().on.is_empty());
        h.press(&mut a, &say("เลือกทั้งหมด", "Choose all"));
        assert_eq!(a.theirs.as_ref().unwrap().on.len(), 2);
        h.press(&mut a, &say("ไม่เลือกเลย", "Choose none"));
        h.press(&mut a, "Styles (Rock) – Band");
        assert_eq!(a.theirs.as_ref().unwrap().on.len(), 1);
        h.press(&mut a, &say("เลือกทั้งหมด", "Choose all"));
        h.press(&mut a, &say("นำเข้า 2 เพลง", "Import 2 songs"));
        assert!(a.theirs.is_none() && a.reading.is_some());
        settle(&mut a);
        assert_eq!(a.set.songs.len(), n, "nothing is added before the person says yes");
        h.see(&mut a);
        h.press(&mut a, &say("นำเข้า 2 เพลง", "Import 2 songs"));
        settle(&mut a);
        h.see(&mut a);
        healthy(&a);
        assert_eq!(a.set.songs[n..].iter().map(|s| (s.title.as_str(), s.sections.len(), s.click)).collect::<Vec<_>>(), [("Styles (Rock)", 2, true), ("Mine", 3, false)]);
        // a song that plays the app's own click has it on the bar the music starts on
        assert!((a.set.songs[n].tempos[0].time - a.set.songs[n].sections[0].start).abs() < 1e-9);
        a.theirs = Some(Theirs { ver: 3, list: Some(look(&home)), on: vec![] });
        a.go_on_stage();
        assert!(a.theirs.is_none());
        h.see(&mut a);
    }
    std::fs::remove_dir_all(home).unwrap();
}
