//! Splitting, moving and naming, checked on small songs.
use super::*;
fn song() -> Song {
    let mut s = Song { duration: 32.0, ..Default::default() };
    s.make_whole_map();
    s
}
#[test]
fn beats_and_bars() {
    let s = song();
    let b = s.beats();
    assert_eq!(b.len(), 64);
    assert_eq!(b.iter().filter(|x| x.1 == 0).count(), 16);
    // 6/8 at 120: an eighth lasts a quarter of a second
    let t = Tempo { time: 0.0, bpm: 120.0, num: 6, den: 8 };
    assert!((t.beat_secs() - 0.25).abs() < 1e-9 && (t.bar_secs() - 1.5).abs() < 1e-9);
}
#[test]
fn split_duplicate_trim_combine_reset() {
    let mut s = song();
    s.add_section_at(8.1, Kind::Verse, 1).unwrap();
    s.add_section_at(16.0, Kind::Chorus, 0).unwrap();
    assert_eq!(s.sections.iter().map(|x| x.start).collect::<Vec<_>>(), [0.0, 8.0, 16.0]);
    assert!(s.add_section_at(8.9, Kind::Tag, 0).is_ok(), "snaps onto the verse's start and renames it");
    s.sections[1].kind = Kind::Verse;
    s.duplicate_section(1);
    assert_eq!(s.map_len(), 40.0);
    assert!(!s.map_is_default());
    assert_eq!(s.trim_section(1, 4, 4), Some(0));
    assert_eq!((s.sections[1].start, s.sections[1].end), (10.0, 14.0));
    assert_eq!(s.trim_section(1, 4, 4), None, "something always stays");
    assert!(s.combine_with_next(2));
    assert_eq!(s.sections[2].end, 32.0);
    s.reset_map();
    assert_eq!(s.sections.len(), 3);
    assert!(s.map_is_default());
}
#[test]
fn a_section_is_cut_down_to_a_beat() {
    let mut s = song();
    s.add_section_at(8.0, Kind::Verse, 1).unwrap();
    let ends = |s: &Song| (s.sections[1].start, s.sections[1].end);
    s.trim_section(1, 1, 2).unwrap();
    assert_eq!((ends(&s), s.map_len()), ((8.5, 31.0), 30.5));
    assert_eq!(s.bars_in(8.5, 31.0), (11, 1));
    // given back, and further than it was at first, but not past the recording
    s.trim_section(1, -3, -9).unwrap();
    assert_eq!(ends(&s), (7.0, 32.0));
    assert_eq!(s.trim_section(1, 0, -1), None);
    s.trim_section(1, 0, 49).unwrap();
    assert_eq!(ends(&s), (7.0, 7.5));
    assert_eq!((s.trim_section(1, 1, 0), s.trim_section(1, 0, 1)), (None, None), "one beat stays");
    // a recording that starts before its first beat, with a new tempo on the way
    let mut s = Song { duration: 20.1, tempos: vec![Tempo { time: 0.3, bpm: 120.0, num: 4, den: 4 }, Tempo { time: 8.3, bpm: 60.0, num: 3, den: 4 }], ..Default::default() };
    s.make_whole_map();
    s.trim_section(0, 1, 1).unwrap();
    assert!((s.sections[0].start - 0.3).abs() < 1e-9 && (s.sections[0].end - 19.3).abs() < 1e-9, "{:?}", s.sections);
    s.trim_section(0, 18, 0).unwrap();
    assert!((s.sections[0].start - 10.3).abs() < 1e-9);
    s.trim_section(0, -99, -99).unwrap();
    assert_eq!((s.sections[0].start, s.sections[0].end), (0.0, 20.1));
    assert_eq!(s.trim_to(3, 0.0, 1.0), None);
}
#[test]
fn a_cut_keeps_cues_on_their_beat() {
    let mut s = song();
    let id = s.sections[0].id;
    for (n, at) in [0.0, 1.0, 4.0, 31.0].into_iter().enumerate() {
        s.voice.push(VoiceCue { id: n as u64, section: id, offset: at, say: "Build".into(), not_in_loop: false });
    }
    assert_eq!(s.trim_section(0, 2, 2), Some(2), "one before the new start, one on the new end");
    assert_eq!(s.voice.iter().map(|c| c.offset).collect::<Vec<_>>(), [0.0, 3.0]);
}
#[test]
fn moving_a_section_keeps_the_others_in_order() {
    let mut s = song();
    s.add_section_at(8.0, Kind::Verse, 1).unwrap();
    s.add_section_at(16.0, Kind::Chorus, 0).unwrap();
    s.add_section_at(24.0, Kind::Tag, 0).unwrap();
    let order = |s: &Song| s.sections.iter().map(|x| x.start).collect::<Vec<_>>();
    s.move_section(0, 2);
    assert_eq!(order(&s), [8.0, 16.0, 0.0, 24.0]);
    s.move_section(3, 0);
    assert_eq!(order(&s), [24.0, 8.0, 16.0, 0.0]);
    s.move_section(0, 9);
    assert_eq!((order(&s), s.map_len()), (vec![24.0, 8.0, 16.0, 0.0], 32.0));
}
#[test]
fn cues_follow_their_section() {
    let mut s = song();
    let id = s.sections[0].id;
    s.midi.push(MidiCue { id: 1, section: id, offset: 10.0, bus: 0, kind: MidiKind::Note, a: 1, b: 2, text: String::new(), not_in_loop: false });
    s.voice.push(VoiceCue { id: 1, section: id, offset: 10.0, say: "Build".into(), not_in_loop: false });
    s.add_section_at(8.0, Kind::Verse, 1).unwrap();
    assert_eq!((s.midi[0].section, s.midi[0].offset), (s.sections[1].id, 2.0));
    s.duplicate_section(1);
    assert_eq!(s.midi.len(), 2);
    assert!(s.voice.iter().zip(&s.midi).all(|(v, m)| (v.section, v.offset) == (m.section, m.offset)) && s.voice.len() == 2);
}
#[test]
fn names_find_their_bus() {
    for (n, b) in [("Click Track", 0), ("Guide", 1), ("Kick In", 2), ("Synth Bass", 5), ("EG 1", 8), ("Acoustic", 9), ("BGV", 12), ("Mystery", 18)] {
        assert_eq!(guess_bus(n), b, "{n}");
    }
    assert_eq!(semitones(0, 11), -1);
    assert_eq!(semitones(9, 2), 5);
}
/// Sections moved about, one cut in the middle of a bar, and a recording that starts before its first beat.
#[test]
fn a_hand_finds_the_nearest_bar() {
    let mut s = song();
    s.tempos[0].time = 0.5;
    s.sections = vec![Section::new(Kind::Chorus, 0, 8.5, 15.5), Section::new(Kind::Intro, 0, 0.0, 8.5), Section::new(Kind::Outro, 0, 15.5, 32.0)];
    // bars last two seconds: the chorus has them at 0 2 4 6, the intro at 7 and 7.5 9.5 11.5 13.5, the outro at 15.5 and 16.5 …
    for (t, bar) in [(0.0, 0.0), (0.9, 0.0), (1.1, 2.0), (6.4, 6.0), (6.6, 7.0), (7.2, 7.0), (7.3, 7.5), (13.6, 13.5), (15.2, 15.5), (16.1, 16.5), (31.9, 30.5), (99.0, 30.5)] {
        assert!((s.bar_near(t, None) - bar).abs() < 1e-9, "{t} to {}, not {bar}", s.bar_near(t, None));
    }
    // pushed a little way, it goes on to the next one; at either end there is none
    for (t, from, bar) in [(2.6, 2.0, 4.0), (3.4, 4.0, 2.0), (2.6, 2.2, 4.0), (5.8, 2.0, 6.0), (31.0, 30.5, 30.5), (0.0, 0.0, 0.0)] {
        assert!((s.bar_near(t, Some(from)) - bar).abs() < 1e-9, "{t} from {from} to {}, not {bar}", s.bar_near(t, Some(from)));
    }
    assert_eq!(Song::default().bar_near(3.0, None), 0.0);
}
#[test]
fn fades_stay_in_the_first_and_last_section() {
    let file = || Track { path: "x".into(), ..Default::default() };
    let mut s = song();
    s.set_fade(false, 3.0);
    assert_eq!((s.fade_room(false), s.fade(false)), (None, 0.0), "a click or pad has no music");
    s.tracks = vec![file()];
    // a single section shares itself out: the way in first
    s.set_fade(false, 20.0);
    s.set_fade(true, 20.0);
    assert_eq!((s.fade(false), s.fade(true), s.fade_most(true), s.fade_most(false)), (20.0, 12.0, 12.0, 20.0));
    // two sections of 16 seconds: each keeps its own, and they are cut to size without being forgotten
    s.add_section_at(16.0, Kind::Verse, 1).unwrap();
    assert_eq!((s.fade_room(false), s.fade_room(true)), (Some((0, 0.0, 16.0)), Some((1, 16.0, 32.0))));
    assert_eq!((s.fade(false), s.fade(true)), (16.0, 16.0));
    s.trim_to(0, 0.0, 8.0).unwrap();
    assert_eq!(s.fade(false), 8.0);
    s.trim_to(0, 0.0, 16.0).unwrap();
    assert_eq!(s.fade(false), 16.0);
    // whichever section is moved to the front is the one that comes in
    s.move_section(1, 0);
    assert_eq!(s.fade_room(false), Some((0, 16.0, 32.0)));
    s.move_section(1, 0);
    // a count before the song is not music, and a start or an end point cuts the song
    s.sections[0].kind = Kind::CountOff;
    assert_eq!((s.fade_room(false).map(|r| r.0), s.fade(false)), (Some(1), 16.0));
    s.sections[0].kind = Kind::Intro;
    (s.start_point, s.end_point) = (Some(4.0), Some(28.0));
    assert_eq!((s.fade_room(false), s.fade_room(true)), (Some((0, 4.0, 16.0)), Some((1, 16.0, 28.0))));
    (s.start_point, s.end_point) = (Some(18.0), None);
    assert_eq!(s.fade_room(false), Some((1, 18.0, 32.0)));
    s.start_point = None;
    // by beats, from none to all of it and back
    s.set_fade(false, 0.0);
    for (by, want) in [(-1, 0.0), (3, 1.5), (4, 3.5), (-1, 3.0), (100, 16.0), (-4, 14.0), (-100, 0.0)] {
        s.step_fade(false, by);
        assert!((s.fade(false) - want).abs() < 1e-9, "{by}: {} is not {want}", s.fade(false));
    }
    s.set_fade(true, 0.0);
    s.step_fade(true, 4);
    assert!((s.fade(true) - 2.0).abs() < 1e-9);
    // five seconds are five seconds at any speed, and a length set by hand takes their place
    s.end_fade = true;
    s.bpm = s.tempos[0].bpm * 2.0;
    assert!((s.fade(true) * s.ratio() - 5.0).abs() < 1e-9);
    s.step_fade(true, -1);
    assert!(!s.end_fade && s.fade(true) > 0.0);
    // songs from before, and numbers no file should hold
    let mut old = serde_json::to_value(song()).unwrap();
    ["fade_in", "fade_out"].iter().for_each(|k| drop(old.as_object_mut().unwrap().remove(*k)));
    let mut s: Song = serde_json::from_value(old).unwrap();
    assert_eq!((s.fade_in, s.fade_out), (0.0, 0.0));
    (s.fade_in, s.fade_out) = (f64::NAN, -4.0);
    s.tame();
    assert_eq!((s.fade_in, s.fade_out), (0.0, 0.0));
}
#[test]
fn a_saved_version_brings_everything_back() {
    let mut s = song();
    s.tracks = vec![Track { id: 5, path: "x".into(), vol: 0.5, ..Default::default() }];
    s.add_section_at(16.0, Kind::Verse, 1).unwrap();
    s.set_fade(false, 2.0);
    s.end_fade = true;
    s.fade_curves = [Curve::Smooth, Curve::Loud];
    let was = s.clone();
    s.arrangements.push(s.version("a".into()));
    s.remove_section(0);
    s.set_fade(false, 0.0);
    s.set_fade(true, 1.0);
    s.fade_curves = [Curve::Quiet; 2];
    (s.key, s.bpm, s.tracks[0].vol, s.tracks[0].mute) = (3, 90.0, 0.1, true);
    let now = s.clone();
    s.use_version(0);
    s.arrangements.clear();
    assert_eq!(s, was);
    // one from before says nothing about fades, so they stay
    s = now;
    let mut old = serde_json::to_value(&s).unwrap();
    ["fades", "fade_curves"].iter().for_each(|k| drop(old["arrangements"][0].as_object_mut().unwrap().remove(*k)));
    let mut s: Song = serde_json::from_value(old).unwrap();
    s.use_version(0);
    assert_eq!((s.sections.len(), s.fade_in, s.fade_out, s.end_fade), (2, 0.0, 1.0, false));
    assert_eq!(s.fade_curves, [Curve::Quiet; 2]);
}
#[test]
fn every_shape_of_a_fade_goes_all_the_way() {
    for c in CURVES {
        let l: Vec<f32> = (0..=100).map(|k| c.at(k as f32 / 100.0)).collect();
        assert!(l[0] == 0.0 && l[100] == 1.0 && l.windows(2).all(|w| w[1] > w[0] && w[1] - w[0] < 0.021), "{c:?}: {l:?}");
        assert_eq!((c.at(-3.0), c.at(7.0)), (0.0, 1.0));
    }
    let mid = CURVES.map(|c| c.at(0.25));
    assert!(mid[2] < mid[1] && mid[1] < mid[0] && mid[0] < mid[3], "{mid:?}");
    // a song from before has straight ones
    let mut old = serde_json::to_value(song()).unwrap();
    old.as_object_mut().unwrap().remove("fade_curves").unwrap();
    assert_eq!(serde_json::from_value::<Song>(old).unwrap().fade_curves, [Curve::Straight; 2]);
}
