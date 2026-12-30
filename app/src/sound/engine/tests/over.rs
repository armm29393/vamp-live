//! Going over to another song by hand: when the first one is left, what the band hears then, and where the other one begins.
use super::*;

const STOP: i32 = 50;
/// A song in 4/4 whose sections have so many bars, with the app's click and guide. Its first section is named by 20, the next by 21.
fn piece(name: &str, bpm: f64, sections: usize, bars: usize, level: f32) -> (Song, Vec<Option<Arc<Pcm>>>) {
    // tests run side by side, and none may write a file that another one reads
    static N: AtomicU32 = AtomicU32::new(0);
    let name = &format!("{}{name}", N.fetch_add(1, Relaxed));
    let long = 240.0 / bpm * bars as f64;
    let dur = long * sections as f64;
    let mut s = Song { duration: dur, bpm, tempos: vec![Tempo { time: 0.0, bpm, num: 4, den: 4 }], click: true, voice_guide: true, ..Default::default() };
    s.sections = (0..sections).map(|i| Section::new(Kind::Verse, i as u8 + 1, i as f64 * long, (i + 1) as f64 * long)).collect();
    s.sections.iter_mut().for_each(|x| x.count_in = false);
    s.tracks = vec![Track { id: 7, name: "x".into(), path: name.into(), bus: 5, ..Default::default() }];
    (s.click_vols, s.lead_bars) = ([1.0, 1.0, 0.0, 0.0], 1);
    (s, vec![Some(ramp_file(name, dur, level))])
}
fn made(s: &Song, p: &[Option<Arc<Pcm>>]) -> Box<Deck> {
    let mut v = Voices::default();
    (0..8).for_each(|i| _ = v.sections.insert((Kind::Verse, i as u8 + 1), Arc::new(vec![0.2 + i as f32 / 100.0; 500])));
    Deck::new(Arc::new(compile(s, p, R, &v, None)), mix(s))
}
/// It waits to begin at a place on its arranged timeline, or where it always does.
fn asked(s: &Song, p: &[Option<Arc<Pcm>>], at: Option<f64>) -> Cmd {
    let mut d = made(s, p);
    d.ask(at.map(|t| s.frame(t, s.ratio() * R as f64)), entry(s, at.unwrap_or(0.0), R));
    Cmd::Next(Some(d))
}
/// What came out: the music, and when each click and each word begins, in thousandths of a second. "One" is 2, "two" 4 and so on.
struct Take {
    o: Vec<f32>,
    ev: Vec<Event>,
    rig: Rig,
}
impl Take {
    fn music(&self, t: f64) -> f32 {
        self.o[(t * R as f64).round() as usize * 6]
    }
    fn starts(&self, ch: usize) -> Vec<(i64, i32)> {
        let x: Vec<f32> = self.o.chunks_exact(6).map(|f| f[ch]).collect();
        let quiet = |i: usize| x[i.saturating_sub(100)..i].iter().all(|v| *v < 0.005);
        (0..x.len()).filter(|i| x[*i] > 0.01 && quiet(*i)).map(|i| ((i as f64 / R as f64 * 1000.0).round() as i64, (x[(i + 250).min(x.len() - 1)] * 100.0).round() as i32)).collect()
    }
    fn clicks(&self) -> Vec<i64> {
        self.starts(2).iter().map(|x| x.0).collect()
    }
    fn words(&self) -> Vec<(i64, i32)> {
        self.starts(4)
    }
    fn went(&self, id: u64) -> bool {
        self.ev.iter().any(|e| matches!(e, Event::SongChanged(x) if *x == id))
    }
}
fn take(first: Box<Deck>, secs: f64, presses: Vec<(f64, Vec<Cmd>)>) -> Take {
    let mut g = apart();
    g.counts = (1..14).map(|k| Arc::new(vec![k as f32 * 0.02; 500])).collect();
    g.count_each = false;
    g.clicks = std::array::from_fn(|_| Arc::new(vec![0.3; 500]));
    g.stop = Some(Arc::new(vec![STOP as f32 / 100.0; 500]));
    let mut rig = rig(g);
    rig.tx.send(Cmd::Load(first)).unwrap();
    rig.tx.send(Cmd::Play).unwrap();
    let (mut o, mut at) = (vec![], 0.0);
    for (t, l) in presses {
        o.extend(go(&mut rig, t - at, 6));
        l.into_iter().for_each(|c| rig.tx.send(c).unwrap());
        at = t;
    }
    o.extend(go(&mut rig, secs - at, 6));
    let ev = rig.ev.try_iter().collect();
    Take { o, ev, rig }
}
fn every(from: i64, step: f64, n: usize) -> Vec<i64> {
    (0..n).map(|k| from + (step * k as f64).round() as i64).collect()
}
/// 120 to the minute: a bar takes two seconds, a section of two bars four.
fn first() -> (Song, Vec<Option<Arc<Pcm>>>) {
    let (mut s, p) = piece("oa.wav", 120.0, 3, 2, 0.5);
    s.lead_bars = 0;
    (s, p)
}

#[test]
fn another_song_comes_at_the_end_of_the_section_after_a_bar_at_its_own_speed() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    let third = 2.0 * b.sections[0].len();
    let t = take(made(&a, &pa), 9.0, vec![(1.0, vec![asked(&b, &pb, Some(third)), Cmd::Go(false)])]);
    // told to stop in the last bar and counted in once it is over; the first song's own guide would have named its second section
    assert_eq!(t.words(), [(2000, STOP), (4000, 22), (4667, 4), (5333, 6), (6000, 8)]);
    // one click after the other: the last of the old speed, and then the new one
    assert_eq!(t.clicks(), [every(0, 500.0, 8), every(4000, 666.667, 8)].concat());
    // the old music is whole to the last moment and dies away under the whole count, soon out of the way of it. The bar that leads
    // into the new one comes up meanwhile, and that is whole from its very first beat
    assert!(near(t.music(3.999), 0.5));
    for k in [0.25, 0.5, 0.75, 0.99] {
        let (is, want) = (t.music(4.0 + k as f64 * 240.0 / 90.0), 0.5 * (1.0 - k) * (1.0 - k) + 0.25 * k * k);
        assert!((is - want).abs() < 0.003, "{k}: {is} is not {want}");
    }
    assert!(near(t.music(6.6667 + 0.01), 0.25), "{}", t.music(6.6767));
    assert!(t.went(b.id));
    assert_eq!(t.rig.e.sh.t.load(Relaxed), b.frame(third, R as f64) + ((9.0 - 4.0 - 240.0 / 90.0) * R as f64).round() as i64);
    let step = t.o.chunks_exact(6).zip(t.o.chunks_exact(6).skip(1)).map(|(x, y)| (y[0] - x[0]).abs()).fold(0.0, f32::max);
    assert!(step < 0.01, "no crack: {step}");
    // the same at its very beginning
    let t = take(made(&a, &pa), 7.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    assert_eq!(t.words()[1], (4000, 20));
    assert!(t.music(6.66) < 0.001 && near(t.music(6.68), 0.25));
}
#[test]
fn asked_again_it_comes_at_the_end_of_the_bar() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    for presses in [
        vec![(0.7, vec![asked(&b, &pb, None), Cmd::Go(false)]), (0.9, vec![Cmd::Go(true)])],
        vec![(0.9, vec![asked(&b, &pb, None), Cmd::Go(true)])],
        // sent once more with another version of that song
        vec![(0.9, vec![asked(&b, &pb, None), Cmd::Go(true)]), (1.2, vec![asked(&b, &pb, None), Cmd::Go(true)])],
    ] {
        let t = take(made(&a, &pa), 5.0, presses);
        // the word finds the next beat
        assert_eq!(t.words(), [(1000, STOP), (2000, 20), (2667, 4), (3333, 6), (4000, 8)]);
        assert!(near(t.music(4.68), 0.25) && t.music(4.65) < 0.001);
    }
    // too late for a word
    let t = take(made(&a, &pa), 4.0, vec![(1.6, vec![asked(&b, &pb, None), Cmd::Go(true)])]);
    assert_eq!(t.words(), [(2000, 20), (2667, 4), (3333, 6)]);
    // pressed in the last bar of the section, both are the same
    let t = take(made(&a, &pa), 5.0, vec![(2.6, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    assert_eq!(t.words()[t.words().len() - 3..], [(3000, STOP), (4000, 20), (4667, 4)]);
}
#[test]
fn at_the_same_speed_the_count_lies_over_the_song_that_plays() {
    let ((mut a, pa), (b, pb)) = (piece("oc.wav", 120.0, 2, 4, 0.5), piece("od.wav", 120.0, 3, 2, 0.25));
    a.lead_bars = 0;
    let t = take(made(&a, &pa), 12.0, vec![(1.0, vec![asked(&b, &pb, Some(4.0)), Cmd::Go(false)])]);
    let own = |t: &Take| t.words().into_iter().take_while(|w| w.0 < 8000).collect::<Vec<_>>();
    assert_eq!(own(&t), [(4000, 2), (5000, 4), (6000, 21), (6500, 4), (7000, 6), (7500, 8)]);
    assert_eq!(t.clicks(), every(0, 500.0, 24), "not one click is late");
    // the hook stands there at once, and there is never a hole
    assert!((7.0..11.9).step(0.01).all(|x| t.music(x) > 0.2) && near(t.music(7.99), 0.5) && near(t.music(8.6), 0.25));
    // only one whole bar is left
    let t = take(made(&a, &pa), 12.0, vec![(5.0, vec![asked(&b, &pb, Some(4.0)), Cmd::Go(false)])]);
    assert_eq!(own(&t), [(6000, 21), (6500, 4), (7000, 6), (7500, 8)]);
    assert_eq!(t.clicks(), every(0, 500.0, 24));
    // none is: it is counted afterwards like any other
    let t = take(made(&a, &pa), 12.0, vec![(6.7, vec![asked(&b, &pb, Some(4.0)), Cmd::Go(false)])]);
    assert_eq!(t.words().iter().filter(|w| w.0 >= 6700).take(5).copied().collect::<Vec<_>>(), [(7000, STOP), (8000, 2), (9000, 4), (10000, 21), (10500, 4)]);
    // in a hurry: over the next bar
    let t = take(made(&a, &pa), 6.0, vec![(1.0, vec![asked(&b, &pb, Some(4.0)), Cmd::Go(true)])]);
    assert_eq!(t.words()[..4], [(2000, 21), (2500, 4), (3000, 6), (3500, 8)]);
    assert!(near(t.music(3.99), 0.5) && near(t.music(4.6), 0.25));
    // another meter, or a speed that is a little different, is not the same
    let mut waltz = b.clone();
    waltz.tempos[0].num = 3;
    let mut near_ = b.clone();
    (near_.tempos[0].bpm, near_.bpm) = (121.0, 121.0);
    for x in [waltz, near_] {
        let t = take(made(&a, &pa), 9.0, vec![(1.0, vec![asked(&x, &pb, None), Cmd::Go(false)])]);
        assert_eq!(t.words()[0], (6000, STOP));
    }
}
trait Steps {
    fn step(self, by: f64) -> std::vec::IntoIter<f64>;
}
impl Steps for std::ops::Range<f64> {
    fn step(self, by: f64) -> std::vec::IntoIter<f64> {
        (0..((self.end - self.start) / by) as usize).map(|k| self.start + k as f64 * by).collect::<Vec<_>>().into_iter()
    }
}
#[test]
fn it_can_be_taken_back_until_it_begins() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    let ask = |t: f64| (t, vec![asked(&b, &pb, None), Cmd::Go(false)]);
    let plain = take(made(&a, &pa), 7.0, vec![]);
    for (what, cmd) in [("no other song", Cmd::Next(None)), ("the usual one", Cmd::Next(Some(made(&b, &pb))))] {
        let t = take(made(&a, &pa), 7.0, vec![ask(0.6), (1.7, vec![cmd])]);
        assert!(t.words() == plain.words() && t.clicks() == plain.clicks() && !t.went(b.id), "{what}: {:?}", t.words());
    }
    // told to fade away and stop: it doesn't bring the other one in
    let t = take(made(&a, &pa), 7.0, vec![ask(0.6), (1.2, vec![Cmd::Fade])]);
    assert!(!t.went(b.id) && !t.rig.e.sh.playing.load(Relaxed));
    let t = take(made(&a, &pa), 7.0, vec![ask(0.6), (1.2, vec![Cmd::Stop])]);
    assert!(!t.went(b.id) && t.rig.e.sh.part.load(Relaxed) == -1);
    // but asked for while it fades, it comes, at the latest when the music is gone
    let (mut long, pl) = piece("oe.wav", 120.0, 1, 8, 0.5);
    long.lead_bars = 0;
    long.sections = vec![Section::new(Kind::Verse, 1, 0.0, 10.0), Section::new(Kind::Verse, 2, 10.0, 16.0)];
    let t = take(made(&long, &pl), 12.0, vec![(0.5, vec![Cmd::Fade]), ask(1.0)]);
    assert!(t.went(b.id) && near(t.music(11.0), 0.25), "{:?}", t.words());
    assert!((5400..5700).contains(&t.words()[0].0), "{:?}", t.words());
}
#[test]
fn a_loop_lets_go_and_a_song_in_one_piece_ends_with_its_bar() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    let t = take(made(&a, &pa), 14.0, vec![(1.0, vec![Cmd::Loop(2)]), (5.0, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    assert_eq!(t.words().iter().skip_while(|w| w.0 < 5000).take(2).copied().collect::<Vec<_>>(), [(6000, STOP), (8000, 20)]);
    let mut endless = a.clone();
    endless.sections[0].infinite = true;
    let t = take(made(&endless, &pa), 5.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    assert_eq!(t.words()[..2], [(2000, STOP), (4000, 20)]);
    let mut one = a.clone();
    one.sections = vec![Section::new(Kind::Verse, 1, 0.0, 12.0)];
    let t = take(made(&one, &pa), 5.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    assert_eq!(t.words()[..2], [(1000, STOP), (2000, 20)]);
    // it hadn't begun: nothing is left to wait for
    let mut counted = a.clone();
    counted.lead_bars = 2;
    let t = take(made(&counted, &pa), 5.0, vec![(1.2, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    let w: Vec<_> = t.words().into_iter().filter(|w| w.0 >= 1200).collect();
    assert_eq!(w[..2], [(1200, 20), (1867, 4)]);
    let heard: Vec<_> = (0.0..4.9).step(0.1).map(|x| (x, t.music(x))).filter(|x| x.1 > 0.0).collect();
    assert!((3.86..4.0).contains(&heard[0].0) && near(heard[1].1, 0.25), "{heard:?}");
    // the last section leads to the other song like any other, whatever was to follow it
    let mut last = a.clone();
    last.transition = Transition::Crossfade;
    last.sections.truncate(1);
    last.sections.push(Section::new(Kind::Verse, 2, 4.0, 8.0));
    let t = take(made(&last, &pa), 11.0, vec![(4.5, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    let w: Vec<_> = t.words().into_iter().filter(|w| w.0 >= 4500).collect();
    assert_eq!(w[..2], [(6000, STOP), (8000, 20)]);
    assert!(near(t.music(7.99), 0.5));
}
#[test]
fn a_song_that_counts_by_itself_is_not_counted_in_twice() {
    let ((a, pa), (mut b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    b.sections[0].kind = Kind::CountOff;
    let beats = |s: &Song, i: usize| entry(s, s.section_start(i), R).iter().filter(|l| l.count.is_some()).count();
    assert_eq!((beats(&b, 0), beats(&b, 1)), (0, 4));
    let t = take(made(&a, &pa), 7.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)])]);
    // it goes on right after the first one, whose music dies away under the bar it counts
    for (k, left) in [(0.5, 0.25), (0.75, 0.0625), (1.01, 0.0)] {
        assert!((t.music(4.0 + k * 240.0 / 90.0) - 0.25 - 0.5 * left).abs() < 0.003, "{k}: {}", t.music(4.0 + k * 240.0 / 90.0));
    }
    // a song that nobody wants counted in from its start is still counted in to its hook
    (b.sections[0].kind, b.lead_bars) = (Kind::Verse, 0);
    assert_eq!((beats(&b, 0), beats(&b, 1)), (0, 4));
    // and nothing is played in a song without tracks that a count could lead to
    assert_eq!(beats(&Song { tracks: vec![], ..b.clone() }, 1), 0);
}
/// The usual songs come with a click and a guide of their own.
#[test]
fn recorded_click_and_guide_stop_with_their_song_and_the_app_counts() {
    let (mut a, pa, _) = told(3, "ov.wav", &[]);
    a.click = false;
    let mut b = piece("ob.wav", 90.0, 3, 2, 0.25);
    (b.0.click, b.0.voice_guide) = (false, false);
    let third = 2.0 * b.0.sections[0].len();
    let d = made(&a, &pa);
    // as loud as the guide that came with the song
    let word = (STOP as f32 * d.song.guide_top).round() as i32;
    assert!(word > 5 && word < STOP, "{word}");
    let t = take(d, 8.0, vec![(0.5, vec![asked(&b.0, &b.1, Some(third)), Cmd::Go(false)])]);
    // the recording would have named the next section at two seconds, and counted
    assert_eq!(t.words(), [(2000, word), (4000, 22), (4667, 4), (5333, 6), (6000, 8)]);
    assert_eq!(t.clicks(), every(4000, 666.667, 4), "the app's click only counts; the rest is the song's own");
}
#[test]
fn songs_that_are_changed_meanwhile_keep_the_plan() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    let ask = (1.0, vec![asked(&b, &pb, None), Cmd::Go(false)]);
    let want = [(2000, STOP), (4000, 20), (4667, 4), (5333, 6), (6000, 8)];
    let words = |t: &Take| t.words().into_iter().take(5).collect::<Vec<_>>();
    let mut same = a.clone();
    same.pad_on = !same.pad_on;
    // while it waits, in the middle of the last bar, and while the other one is counted in
    for at in [1.5, 2.3] {
        let t = take(made(&a, &pa), 8.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)]), (at, vec![Cmd::Update(made(&same, &pa)), Cmd::Mix(a.id, mix(&a))])]);
        assert_eq!(words(&t), want, "{at}");
    }
    let mut nb = b.clone();
    nb.pad_on = !nb.pad_on;
    let t = take(made(&a, &pa), 8.0, vec![ask, (5.0, vec![Cmd::Update(made(&nb, &pb))])]);
    assert_eq!(words(&t), want);
    assert!(t.music(6.66) < 0.001 && near(t.music(6.68), 0.25));
    // a section that was made longer is waited for
    let mut long = a.clone();
    (long.sections[0].end, long.sections[1].start) = (6.0, 6.0);
    let t = take(made(&a, &pa), 8.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)]), (1.5, vec![Cmd::Update(made(&long, &pa))])]);
    assert_eq!(words(&t)[..2], [(4000, STOP), (6000, 20)]);
}
#[test]
fn two_bars_are_counted_when_they_are_quick() {
    let ((a, pa), (b, pb)) = (first(), piece("oq.wav", 150.0, 3, 2, 0.25));
    let t = take(made(&a, &pa), 9.0, vec![(1.0, vec![asked(&b, &pb, Some(3.2)), Cmd::Go(false)])]);
    assert_eq!(t.words()[..7], [(2000, STOP), (4000, 2), (4800, 4), (5600, 21), (6000, 4), (6400, 6), (6800, 8)]);
    assert_eq!(t.clicks(), [every(0, 500.0, 8), every(4000, 400.0, 13)].concat());
    // the old one dies away under both, and the new one comes up under the second
    for (at, want) in [(4.8, 0.5 * 0.5625), (5.6, 0.125), (6.4, 0.5 * 0.0625 + 0.25 * 0.25), (7.21, 0.25)] {
        assert!((t.music(at) - want).abs() < 0.003, "{at}: {} is not {want}", t.music(at));
    }
    // it goes by the speed it is played at
    let bars = |s: &Song| entry(s, 0.0, R).iter().filter(|l| l.count == Some(0)).count();
    let at = |bpm: f64, own: f64| { let (mut s, _) = piece("or.wav", own, 1, 1, 0.1); s.bpm = bpm; bars(&s) };
    assert_eq!([at(100.0, 100.0), at(101.0, 101.0), at(130.0, 90.0), at(80.0, 130.0)], [1, 2, 2, 1]);
}
/// In 6/8 a name is longer than an eighth. Nobody counts over it, whether the count stands by itself or lies over the old song.
#[test]
fn in_six_eight_the_count_waits_for_the_name() {
    // three bars of 4/4 are four of 6/8
    let six = |bpm: f64, level: f32| {
        let (mut s, p) = piece("six.wav", bpm, 3, 3, level);
        (s.tempos[0].num, s.tempos[0].den) = (6, 8);
        (s, p)
    };
    let mut v = Voices::default();
    (1..4).for_each(|i| _ = v.sections.insert((Kind::Verse, i), Arc::new(vec![0.3; 24_000])));
    let made = |s: &Song, p: &[Option<Arc<Pcm>>]| Deck::new(Arc::new(compile(s, p, R, &v, None)), mix(s));
    // the old song has 120 quarters to the minute; its first section ends after 6 seconds
    let (mut a, pa) = six(120.0, 0.5);
    a.lead_bars = 0;
    for (bpm, one) in [(120.0, 4.5), (100.0, 6.0 + 1.8)] {
        let (b, pb) = six(bpm, 0.25);
        let mut d = made(&b, &pb);
        d.ask(None, entry(&b, 0.0, R));
        let t = take(made(&a, &pa), 10.0, vec![(1.0, vec![Cmd::Next(Some(d)), Cmd::Go(false)])]);
        let eighth = 30.0 / bpm;
        let says = |k: i32| (t.o[((one + k as f64 * eighth + 0.005) * R as f64) as usize * 6 + 4] * 100.0).round() as i32;
        // the bar before the name says one and two, half a bar apart
        assert_eq!([-6, -5, -4, -3, -2, -1].map(says), [2, 0, 0, 4, 0, 0], "{bpm}");
        assert_eq!([0, 1, 2, 3, 4, 5].map(says), [30, 30, 0, 8, 10, 12], "{bpm}");
    }
}
#[test]
fn only_the_music_leads_into_a_song() {
    let ((mut a, pa), (mut b, pb, _)) = (piece("oa.wav", 90.0, 3, 2, 0.5), told(3, "ow.wav", &[]));
    (a.lead_bars, b.click, b.voice_guide) = (0, false, false);
    let t = take(made(&a, &pa), 12.0, vec![(1.0, vec![asked(&b, &pb, Some(4.0)), Cmd::Go(false)])]);
    let loud = |from: f64, to: f64| t.o.chunks_exact(6).skip((from * R as f64) as usize).take(((to - from) * R as f64) as usize).fold(0.0, |m: f32, f| m.max(f[4]));
    // two bars of two seconds are counted from 5.33 on. The recording has a name on the second one, a tenth loud, and one more a bar
    // after its own first beat
    let (under, after) = (loud(5.4, 9.33), loud(9.34, 11.9));
    assert!(under > 0.01 && under < 0.05 && near(after, 0.2), "{under} {after}");
}
#[test]
fn there_is_only_so_much_to_lead_into_a_song_as_was_recorded_before() {
    let (b, pb) = piece("ob.wav", 90.0, 3, 2, 0.25);
    let bar = (R as f64 * 240.0 / 90.0) as i64;
    let up = |s: &Song, t: f64| {
        let mut d = made(s, &pb);
        d.ask(Some(s.frame(t, R as f64)), entry(s, t, R));
        d.count = Counting::Entry;
        d.preroll = d.count_len();
        d.way_up()
    };
    let len = b.sections[0].len();
    assert_eq!([up(&b, 0.0), up(&b, len), up(&b, 2.0 * len)], [0, bar, bar]);
    // in the middle of a section, and close to the start of the song
    assert!(up(&b, len * 1.5) == bar && (up(&b, 1.0) - R as i64).abs() < 2, "{}", up(&b, 1.0));
    // what was cut away before it stays away
    let mut cut = b.clone();
    cut.sections[0].end -= 1.0;
    assert_eq!(up(&cut, len - 1.0), 0);
    // moved to the front, it is still led into by what was recorded before it
    let mut moved = b.clone();
    moved.sections.swap(0, 1);
    assert_eq!(up(&moved, 0.0), bar);
    // and where the person has drawn a way in, that one counts
    moved.fade_in = 1.0;
    assert_eq!(up(&moved, 0.0), 0);
}
/// What is pressed while the new music comes up under the count, and what is changed then.
#[test]
fn music_on_its_way_up_takes_every_turn() {
    let ((a, pa), (b, pb), (c, pc)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25), piece("oz.wav", 80.0, 3, 2, 0.4));
    let third = 2.0 * b.sections[0].len();
    let crack = |t: &Take| t.o.chunks_exact(6).zip(t.o.chunks_exact(6).skip(1)).map(|(x, y)| (y[0] - x[0]).abs()).fold(0.0, f32::max);
    let ask = || (1.0, vec![asked(&b, &pb, Some(third)), Cmd::Go(false)]);
    // yet another song: from there it dies away again under the count for that one, and nobody counts for it any more
    let t = take(made(&a, &pa), 10.0, vec![ask(), (6.0, vec![asked(&c, &pc, None), Cmd::Go(false)])]);
    assert!(t.went(b.id) && t.went(c.id) && crack(&t) < 0.01, "{}", crack(&t));
    assert!((0.13..0.2).contains(&t.music(5.99)) && t.music(6.1) > 0.1 && t.music(8.9) < 0.002 && near(t.music(9.05), 0.4));
    assert_eq!(t.clicks().into_iter().filter(|x| *x >= 6000).collect::<Vec<_>>(), every(6000, 750.0, 6));
    assert_eq!(t.words().into_iter().filter(|x| x.0 >= 6000).collect::<Vec<_>>(), [(6000, 20), (6750, 4), (7500, 6), (8250, 8)]);
    // the playhead is moved: it is there at once
    let t = take(made(&a, &pa), 7.0, vec![ask(), (6.0, vec![Cmd::Seek(0)])]);
    assert!(t.music(6.02) > 0.24 && near(t.music(6.7), 0.25) && crack(&t) < 0.01, "{} {}", t.music(6.02), crack(&t));
    // stopped
    let t = take(made(&a, &pa), 7.0, vec![ask(), (6.0, vec![Cmd::Stop])]);
    assert!(t.music(6.05) == 0.0 && t.music(6.9) == 0.0 && crack(&t) < 0.01 && !t.rig.e.sh.playing.load(Relaxed));
    // and played again, nothing is under the count that isn't meant to be there
    let t = take(made(&a, &pa), 8.0, vec![ask(), (6.0, vec![Cmd::Stop]), (6.5, vec![Cmd::Play])]);
    assert!(t.music(6.52) > 0.24, "it goes on from its place");
    // changed in the middle of it
    let mut nb = b.clone();
    nb.pad_on = !nb.pad_on;
    let was = take(made(&a, &pa), 8.0, vec![ask()]);
    let t = take(made(&a, &pa), 8.0, vec![ask(), (6.0, vec![Cmd::Update(made(&nb, &pb)), Cmd::Mix(b.id, mix(&b))])]);
    assert!(crack(&t) < 0.01 && [5.9, 6.1, 6.4, 6.66, 6.7, 7.5].iter().all(|x| near(t.music(*x), was.music(*x))));
    assert_eq!(t.words(), was.words());
}
/// What is pressed while the old music still dies away under the count.
#[test]
fn the_old_music_is_never_brought_back_and_never_cracks() {
    let ((a, pa), (b, pb)) = (first(), piece("ob.wav", 90.0, 3, 2, 0.25));
    let ask = (1.0, vec![asked(&b, &pb, None), Cmd::Go(false)]);
    let crack = |t: &Take| t.o.chunks_exact(6).zip(t.o.chunks_exact(6).skip(1)).map(|(x, y)| (y[0] - x[0]).abs()).fold(0.0, f32::max);
    // the Fade button takes five seconds: what is gone sooner stays on its way
    let t = take(made(&a, &pa), 6.6, vec![ask, (4.8, vec![Cmd::Fade])]);
    assert!((t.music(5.3333) - 0.125).abs() < 0.003 && t.music(6.55) < 0.002 && crack(&t) < 0.01, "{} {}", t.music(5.3333), crack(&t));
    // stopped, all of it goes at once
    let t = take(made(&a, &pa), 6.0, vec![(1.0, vec![asked(&b, &pb, None), Cmd::Go(false)]), (4.8, vec![Cmd::Stop])]);
    assert!(t.music(4.79) > 0.2 && t.music(4.85) == 0.0 && t.music(5.9) == 0.0 && crack(&t) < 0.01, "{}", crack(&t));
    // another way out that begins on the way goes on from as loud as it is
    for (from, to) in [(Shape::Power, Shape::Line), (Shape::Line, Shape::Square), (Shape::Square, Shape::Power)] {
        let mut g = Gate { v: 0.4, ..Gate::open(100.0, from) };
        let was = g.shape.at(g.v);
        g.go(0.0, 100.0, to);
        assert!(near(g.shape.at(g.v), was), "{from:?} {to:?}");
    }
}
