//! The player without a sound card: what comes out, frame by frame.
use super::*;
use crossbeam_channel::bounded;

const R: u32 = 48000;
fn ramp_file(name: &str, secs: f64, level: f32) -> Arc<Pcm> {
    let d = data_dir();
    std::fs::create_dir_all(&d).unwrap();
    // other test runs may be writing here too
    let p = d.join(format!("{}-{name}", std::process::id()));
    crate::sound::pcm::write_wav(&p, &vec![level; (secs * R as f64) as usize], 1, R).unwrap();
    crate::sound::pcm::prepare(&crate::sound::pcm::Want { path: p, rate: R, ratio_ppm: 1_000_000, semis: 0 }).unwrap()
}
struct Rig {
    e: Engine,
    tx: Sender<Cmd>,
    ev: Receiver<Event>,
    midi: Receiver<MidiOut>,
    _t: Receiver<Trash>,
}
fn globals() -> Globals {
    let q: Voice = Arc::new(vec![0.0; 10]);
    Globals {
        routes: vec![Route { ch: 0, stereo: true }; NBUS],
        auto_pan: false,
        count_each: true,
        preroll: false,
        clicks: std::array::from_fn(|_| q.clone()),
        counts: vec![q; 13],
        smpte: None,
        sine: None,
        midi_mute: false,
        clock: false,
        pad_fade: 1.0,
        pad_linked: true,
        reference: false,
        stop: None,
    }
}
fn rig(g: Globals) -> Rig {
    let (tx, rx) = bounded(64);
    let (es, ev) = bounded(64);
    let (ms, midi) = bounded(4096);
    let (ts, t) = bounded(256);
    Rig { e: Engine::new(R, Arc::new(g), rx, es, ms, ts), tx, ev, midi, _t: t }
}
/// A song of 2-second bars (120 bpm); each section is one bar long.
fn song(sections: usize, name: &str, level: f32) -> (Song, Vec<Option<Arc<Pcm>>>) {
    let dur = sections as f64 * 2.0;
    let mut s = Song { duration: dur, ..Default::default() };
    s.sections = (0..sections).map(|i| Section::new(Kind::Verse, i as u8 + 1, i as f64 * 2.0, i as f64 * 2.0 + 2.0)).collect();
    s.tracks = vec![Track { id: 7, name: "x".into(), path: name.into(), bus: 5, ..Default::default() }];
    (s, vec![Some(ramp_file(name, dur, level))])
}
fn mix(s: &Song) -> Arc<Mix> {
    Arc::new(Mix {
        tracks: s.tracks.iter().map(Track::mix).collect(),
        bus: s.buses.clone(),
        master: s.master,
        click_vols: s.click_levels(),
        click_boost: 1.0,
        taken: vec![],
    })
}
/// Loudness of the click on every slot of the first two bars, as it leaves the player.
fn heard_clicks(num: u8, den: u8, slots: usize, change: impl Fn(&mut Song)) -> Vec<Vec<f32>> {
    let t = Tempo { time: 0.0, bpm: 120.0, num, den };
    let bar = t.bar_secs();
    let mut s = Song { duration: bar * 2.0, tempos: vec![t], bpm: 120.0, click: true, ..Default::default() };
    s.sections = vec![Section::new(Kind::Verse, 1, 0.0, bar * 2.0)];
    // a song saved before eighth-note meters had their own volumes
    let mut old = serde_json::to_value(&s).unwrap();
    old.as_object_mut().unwrap().remove("click_vols_8");
    let mut s: Song = serde_json::from_value(old).unwrap();
    change(&mut s);
    let mut g = globals();
    // half as loud as can be, clear of the ceiling that rounds off peaks
    g.clicks = std::array::from_fn(|_| Arc::new(vec![0.5; 10]));
    let mut r = rig(g);
    r.tx.send(Cmd::Load(deck(&s, &[]))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, bar * 2.0, 2);
    let n = bar * R as f64 / slots as f64;
    (0..2)
        .map(|b| {
            (0..slots)
                .map(|k| {
                    let a = ((b * slots + k) as f64 * n) as usize;
                    o[a * 2..((a + (n * 0.9) as usize) * 2).min(o.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()))
                })
                .collect()
        })
        .collect()
}
#[test]
fn six_eight_counts_to_six() {
    let same = |a: &[f32], b: &[f32]| {
        let k = a[0];
        assert!(k > 0.1 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x / k - y).abs() < 0.02), "{a:?} is not {b:?}");
    };
    let none = |_: &mut Song| {};
    let six = heard_clicks(6, 8, 12, none);
    same(&six[1], &[1.0, 0.0, 0.6, 0.0, 0.6, 0.0, 0.8, 0.0, 0.6, 0.0, 0.6, 0.0]);
    assert_eq!(six[0], six[1], "both bars alike");
    same(&heard_clicks(12, 8, 12, none)[1], &[1.0, 0.6, 0.6, 0.8, 0.6, 0.6, 0.8, 0.6, 0.6, 0.8, 0.6, 0.6]);
    same(&heard_clicks(7, 8, 7, none)[1], &[1.0, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6]);
    // 4/4 is as it was
    same(&heard_clicks(4, 4, 8, none)[1], &[1.0, 0.0, 0.8, 0.0, 0.8, 0.0, 0.8, 0.0]);
    // and it can be changed
    same(&heard_clicks(6, 8, 6, |s| s.click_vols_8 = [1.0, 0.5, 0.0, 0.0])[1], &[1.0, 0.0, 0.0, 0.5, 0.0, 0.0]);
    // without an accent the one is a beat like the others, and as loud
    let all = |v: Vec<Vec<f32>>, want: &[f32]| {
        assert_eq!(v[0], v[1]);
        assert!(v[1].iter().zip(want).all(|(x, y)| (x / 0.5 - y).abs() < 0.02), "{v:?} is not {want:?}");
    };
    let full = heard_clicks(4, 4, 8, none)[1][0];
    let k = full / 0.5;
    let w = |l: &[f32]| l.iter().map(|x| x * k).collect::<Vec<f32>>();
    for off in [0.0, 0.01] {
        all(heard_clicks(4, 4, 8, |s| s.click_vols[0] = off), &w(&[0.8, 0.0, 0.8, 0.0, 0.8, 0.0, 0.8, 0.0]));
        all(heard_clicks(6, 8, 6, |s| s.click_vols_8[0] = off), &w(&[0.8, 0.6, 0.6, 0.8, 0.6, 0.6]));
        all(heard_clicks(7, 8, 7, |s| s.click_vols_8[0] = off), &w(&[0.6; 7]));
    }
    // muted is the same as all the way down, for each kind
    all(heard_clicks(4, 4, 8, |s| s.click_off[0] = true), &w(&[0.8, 0.0, 0.8, 0.0, 0.8, 0.0, 0.8, 0.0]));
    same(&heard_clicks(4, 4, 8, |s| s.click_off[1] = true)[1], &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    same(&heard_clicks(6, 8, 6, |s| s.click_off_8[2] = true)[1], &[1.0, 0.0, 0.0, 0.8, 0.0, 0.0]);
    let v = [[0.0, 0.8, 0.0, 0.0], [1.0, 0.8, 0.6, 0.0]];
    assert_eq!([0, 1, 4, 8].map(|l| click_for(l, &v)), [(0, 1), (0, 1), (1, 0), (1, 0)], "with their sound, not only their volume");
    // a quiet accent stays an accent, and only the off-beats can still be asked for
    all(heard_clicks(4, 4, 4, |s| s.click_vols[0] = 0.3), &w(&[0.3, 0.8, 0.8, 0.8]));
    all(heard_clicks(4, 4, 8, |s| s.click_vols = [0.0, 0.0, 0.6, 0.0]), &w(&[0.0, 0.6, 0.0, 0.6, 0.0, 0.6, 0.0, 0.6]));
    same(&heard_clicks(6, 8, 12, |s| s.click_vols_8[3] = 0.4)[1], &[1.0, 0.4, 0.6, 0.4, 0.6, 0.4, 0.8, 0.4, 0.6, 0.4, 0.6, 0.4]);
}
fn deck(s: &Song, p: &[Option<Arc<Pcm>>]) -> Box<Deck> {
    Deck::new(Arc::new(compile(s, p, R, &Voices::default(), None)), mix(s))
}
fn go(r: &mut Rig, secs: f64, ch: usize) -> Vec<f32> {
    let mut out = vec![0.0; (secs * R as f64) as usize * ch];
    // odd sizes on purpose: sound cards ask for all kinds
    out.chunks_mut(441 * ch).for_each(|c| r.e.render(c, ch));
    out
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The click's gain lifts the app's click and a recorded one, leaves the rest alone, and never cracks.
#[test]
fn click_gain_lifts_only_the_click() {
    let play = |db: f32, own: bool, tone: f32, bus: usize| {
        let (mut s, p) = song(1, "gain.wav", 0.1);
        s.tracks[0].bus = bus;
        (s.click, s.lead_bars) = (own, 0);
        s.click_vols = [1.0, 0.5, 0.0, 0.0];
        let mut g = globals();
        g.clicks = std::array::from_fn(|_| Arc::new(vec![tone; 4800]));
        let mut m = Mix::clone(&mix(&s));
        m.click_boost = 10f32.powf(db / 20.0);
        let mut r = rig(g);
        r.tx.send(Cmd::Load(Deck::new(Arc::new(compile(&s, &p, R, &Voices::default(), None)), Arc::new(m)))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 1.9, 2);
        // inside the accent, inside beat 2, and between two beats
        [0.05, 0.55, 0.75].map(|t| o[(t * R as f64) as usize * 2])
    };
    let is = |a: [f32; 3], b: [f32; 3]| assert!(a.iter().zip(b).all(|(x, y)| near(*x, y)), "{a:?} is not {b:?}");
    // the app's click over music at 0.1
    is(play(0.0, true, 0.1, 5), [0.2, 0.15, 0.1]);
    is(play(12.0, true, 0.1, 5), [0.498, 0.299, 0.1]);
    // far past the ceiling: as loud as can be, and beat 2 still at half the accent
    let top = play(24.0, true, 0.5, 5);
    assert!(top[0] > 0.97 && top[0] <= 1.0 && near(top[1], 0.6) && near(top[2], 0.1), "{top:?}");
    // a recorded click
    is(play(12.0, false, 0.0, B_CLICK), [0.398; 3]);
    is(play(12.0, false, 0.0, 5), [0.1; 3]);
    assert!(play(24.0, false, 0.0, B_CLICK).iter().all(|x| *x > 0.95 && *x <= 1.0));
}
/// How much louder the click sounds with the gain up (20 ms energy), printed for the notes.
#[test]
#[ignore]
fn click_gain_in_numbers() {
    for (k, n) in CLICK_SOUNDS.iter().enumerate() {
        let mut v = crate::sound::synth::click(k, 1, R);
        v.resize(v.len().max(4800), 0.0);
        let e = |db: f32| {
            let y: Vec<f32> = v.iter().map(|x| ceiling(x * 10f32.powf(db / 20.0))).collect();
            y.windows(960).step_by(48).map(|w| w.iter().map(|x| x * x).sum::<f32>() / 960.0).fold(1e-9, f32::max).log10() * 10.0
        };
        let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        println!("{n:12} peak {peak:.2}  +6: {:.1}  +12: {:.1}  +18: {:.1}  +24: {:.1}", e(6.0) - e(0.0), e(12.0) - e(0.0), e(18.0) - e(0.0), e(24.0) - e(0.0));
    }
}
#[test]
fn plays_to_the_end_and_rewinds() {
    let mut r = rig(globals());
    let (s, p) = song(2, "a.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 5.0, 2);
    assert!(near(o[2 * 48000], 0.5) && near(o[2 * 191_000], 0.5));
    assert_eq!(o[2 * 193_000], 0.0);
    assert_eq!(r.ev.try_recv(), Ok(Event::Ended(s.id)));
    assert_eq!(r.e.sh.t.load(Relaxed), 0);
}
#[test]
fn loops_queues_and_jumps() {
    let mut r = rig(globals());
    let (s, p) = song(4, "b.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    r.tx.send(Cmd::Loop(1)).unwrap();
    go(&mut r, 3.0, 2);
    assert_eq!((r.e.sh.elem.load(Relaxed), r.e.sh.looping.load(Relaxed)), (0, 0), "played again once");
    go(&mut r, 2.0, 2);
    assert_eq!(r.e.sh.elem.load(Relaxed), 1);
    r.tx.send(Cmd::Loop(2)).unwrap();
    go(&mut r, 6.0, 2);
    assert_eq!(r.e.sh.elem.load(Relaxed), 1, "keeps repeating");
    r.tx.send(Cmd::Enqueue(Some(3))).unwrap();
    let o = go(&mut r, 1.5, 2);
    assert_eq!(r.e.sh.elem.load(Relaxed), 3, "queued section follows the loop");
    assert!(o.iter().all(|x| *x > 0.45), "no gap at the join");
}
/// However early or late it is asked for, a section starts exactly where the current one ends.
#[test]
fn queued_section_waits_for_the_end() {
    for wait in [0.1, 1.0, 1.98] {
        let mut r = rig(globals());
        let (s, p) = song(4, "q.wav", 0.5);
        r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        let place = |r: &Rig| (r.e.sh.elem.load(Relaxed), r.e.sh.enq.load(Relaxed));
        go(&mut r, wait, 2);
        r.tx.send(Cmd::Enqueue(Some(2))).unwrap();
        go(&mut r, 1.99 - wait, 2);
        assert_eq!(place(&r), (0, 2), "still waiting after {wait} s");
        let o = go(&mut r, 0.02, 2);
        assert_eq!(place(&r), (2, -1), "asked for after {wait} s");
        assert!(o.iter().all(|x| *x > 0.45), "no gap");
    }
}
/// Asked for in a hurry, a section comes in on the next bar line, to the frame, however early or late in the bar that was.
#[test]
fn hurried_section_waits_for_the_bar_only() {
    // four bars of two seconds in each section; every bar has a level of its own
    let make = || {
        let r = rig(globals());
        let mut s = Song { duration: 24.0, ..Default::default() };
        s.sections = (0..3).map(|i| Section::new(Kind::Verse, i + 1, i as f64 * 8.0, i as f64 * 8.0 + 8.0)).collect();
        s.tracks = vec![Track { id: 7, name: "h".into(), path: "h".into(), bus: 5, ..Default::default() }];
        let d = data_dir();
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(format!("{}-h{:?}.wav", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        let l: Vec<f32> = (0..24 * R as usize).map(|i| 0.3 + (i / (2 * R as usize)) as f32 * 0.05).collect();
        crate::sound::pcm::write_wav(&p, &l, 1, R).unwrap();
        let p = crate::sound::pcm::prepare(&crate::sound::pcm::Want { path: p, rate: R, ratio_ppm: 1_000_000, semis: 0 }).unwrap();
        r.tx.send(Cmd::Load(deck(&s, &[Some(p)]))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        r
    };
    let place = |r: &Rig| (r.e.sh.elem.load(Relaxed), r.e.sh.enq.load(Relaxed), r.e.sh.hurry.load(Relaxed));
    let bar = |n: usize| 0.3 + n as f32 * 0.05;
    // (asked for at, comes in at): in the last bar that is the end of the section
    for (at, line) in [(0.1, 2.0), (1.98, 2.0), (2.02, 4.0), (5.0, 6.0), (7.5, 8.0)] {
        let mut r = make();
        go(&mut r, at, 2);
        r.tx.send(Cmd::Hurry(2)).unwrap();
        let o = go(&mut r, line - at + 1.0, 2);
        assert_eq!(place(&r), (2, -1, false), "asked for at {at}");
        let k = ((line - at) * R as f64).round() as usize;
        assert!(near(o[2 * (k - 2)], bar(line as usize / 2 - 1)), "at {at} the bar is played to its end: {}", o[2 * (k - 2)]);
        // they cross over in 480 frames and whatever is left of a block
        let (first, then) = (o[2 * (k + 60)] - bar(line as usize / 2 - 1), o[2 * (k + SEAM as usize + BLOCK)]);
        assert!(first > 0.01 && near(then, bar(8)), "at {at} the new section starts on the line: {first} {then}");
        assert!(o.iter().all(|x| *x > 0.25), "no gap, asked for at {at}");
    }
    // out of a repeat as well
    let mut r = make();
    r.tx.send(Cmd::Loop(2)).unwrap();
    r.tx.send(Cmd::Hurry(1)).unwrap();
    go(&mut r, 2.1, 2);
    assert_eq!((place(&r), r.e.sh.looping.load(Relaxed)), ((1, -1, false), 0));
    // taken back, the song goes on past the line; told to wait after all, it waits
    let mut r = make();
    r.tx.send(Cmd::Hurry(2)).unwrap();
    go(&mut r, 1.0, 2);
    assert_eq!(place(&r), (0, 2, true));
    r.tx.send(Cmd::Enqueue(None)).unwrap();
    go(&mut r, 2.0, 2);
    assert_eq!(place(&r), (0, -1, false));
    r.tx.send(Cmd::Hurry(2)).unwrap();
    r.tx.send(Cmd::Enqueue(Some(2))).unwrap();
    go(&mut r, 4.9, 2);
    assert_eq!(place(&r), (0, 2, false), "nothing is left of the hurry");
    go(&mut r, 0.2, 2);
    assert_eq!(place(&r), (2, -1, false));
    // nor when the place is changed by hand, or the section doesn't exist
    let mut r = make();
    r.tx.send(Cmd::Hurry(2)).unwrap();
    r.tx.send(Cmd::Seek(0)).unwrap();
    r.tx.send(Cmd::Hurry(9)).unwrap();
    go(&mut r, 3.0, 2);
    assert_eq!(place(&r), (0, -1, false));
}
/// The band hears where it goes: the name on the next beat, or at once when the bar has none left, then what is left of the count.
#[test]
fn hurried_section_is_announced() {
    // asked for at, and then (when, what) in the bar that is left; the name is 0.3 loud, the count of beat n is n / 100
    for (at, want) in [(0.1, vec![(0.5, 0.3), (1.0, 0.03), (1.5, 0.04)]), (1.2, vec![(1.5, 0.3)]), (1.7, vec![(1.7, 0.3)]), (6.7, vec![(7.0, 0.3), (7.5, 0.04)])] {
        let mut g = globals();
        g.counts = (0..13).map(|k| Arc::new(vec![(k + 1) as f32 / 100.0; 10]) as Voice).collect();
        let mut r = rig(g);
        let mut s = Song { duration: 24.0, voice_guide: true, click: false, ..Default::default() };
        s.sections = (0..3).map(|i| Section::new(Kind::Verse, i + 1, i as f64 * 8.0, i as f64 * 8.0 + 8.0)).collect();
        s.sections.iter_mut().for_each(|x| (x.guide, x.count_in) = (true, true));
        let mut v = Voices::default();
        v.sections.insert((Kind::Verse, 2), Arc::new(vec![0.2; 10]));
        v.sections.insert((Kind::Verse, 3), Arc::new(vec![0.3; 10]));
        r.tx.send(Cmd::Load(Deck::new(Arc::new(compile(&s, &[], R, &v, None)), mix(&s)))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        go(&mut r, at, 2);
        r.tx.send(Cmd::Hurry(2)).unwrap();
        let line = (at / 2.0f64).floor() * 2.0 + 2.0;
        let heard: Vec<(f64, f32)> = starts(&go(&mut r, line - at - 0.001, 2)).into_iter().map(|(f, l)| (((at + f as f64 / R as f64) * 100.0).round() / 100.0, (l * 100.0).round() / 100.0)).collect();
        assert_eq!(heard, want, "asked for at {at}");
    }
}
/// What is counted in the last bar before a section, 120 quarters to the minute, when its name can be heard for `long` seconds.
/// With `ask` it is asked for in a hurry, that long after the bar before that one begins.
fn after_a_name(num: u8, den: u8, long: f64, ask: Option<f64>) -> Vec<usize> {
    let mut g = globals();
    g.counts = (1..14).map(|k| Arc::new(vec![k as f32 / 100.0; 500]) as Voice).collect();
    let t = Tempo { time: 0.0, bpm: 120.0, num, den };
    let (bar, beat) = (t.bar_secs(), t.beat_secs());
    let mut s = Song { duration: bar * 6.0, bpm: 120.0, tempos: vec![t], voice_guide: true, click: false, ..Default::default() };
    s.sections = (0..3).map(|i| Section::new(Kind::Verse, i + 1, i as f64 * bar * 2.0, (i + 1) as f64 * bar * 2.0)).collect();
    s.sections.iter_mut().for_each(|x| (x.guide, x.count_in) = (true, true));
    // the recording goes on after the word is over, as good as silent
    let name: Vec<f32> = [vec![0.3; (long * R as f64) as usize], vec![0.001; 9000]].concat();
    let v = Voices { sections: (2..4).map(|n| ((Kind::Verse, n), Arc::new(name.clone()) as Voice)).collect(), ..Default::default() };
    let mut r = rig(g);
    r.tx.send(Cmd::Load(Deck::new(Arc::new(compile(&s, &[], R, &v, None)), mix(&s)))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = match ask {
        Some(t) => {
            let o = go(&mut r, t, 2);
            r.tx.send(Cmd::Hurry(2)).unwrap();
            [o, go(&mut r, bar - t, 2)].concat()
        }
        None => go(&mut r, bar * 2.0, 2).split_off((bar * R as f64) as usize * 2),
    };
    // a little into every beat: a number is what lies over the name, or stands alone
    (0..num as usize).filter_map(|k| Some((o[2 * ((k as f64 * beat + 0.005) * R as f64) as usize] * 100.0).round() as usize % 30).filter(|n| *n > 0)).collect()
}
/// In eighth-note meters a name lasts longer than a beat. The numbers wait until it is over, and where three eighths belong together
/// they go on with all three, after every name with the same ones.
#[test]
fn numbers_wait_for_a_name_in_eighth_notes() {
    let none: [usize; 0] = [];
    // the last one is as good as over by then
    for long in [0.2, 0.3, 0.4, 0.5, 0.7, 0.8] {
        assert_eq!(after_a_name(6, 8, long, None), [4, 5, 6], "{long}");
    }
    assert_eq!(after_a_name(6, 8, 0.9, None), none, "five and six alone would be half a group");
    assert_eq!(after_a_name(12, 8, 0.9, None), [7, 8, 9, 10, 11, 12]);
    assert_eq!(after_a_name(9, 8, 0.4, None), [4, 5, 6, 7, 8, 9]);
    // no groups here
    assert_eq!(after_a_name(7, 8, 0.2, None), [2, 3, 4, 5, 6, 7]);
    assert_eq!(after_a_name(7, 8, 0.5, None), [3, 4, 5, 6, 7]);
    // quarters are long enough, and stay as they were
    assert_eq!(after_a_name(4, 4, 0.9, None), [2, 3, 4]);
    assert_eq!(after_a_name(3, 4, 0.6, None), [2, 3]);
    // asked for in a hurry the name comes on the second eighth, and whatever is left after it is counted
    assert_eq!(after_a_name(6, 8, 0.6, Some(0.1)), [5, 6]);
    assert_eq!(after_a_name(4, 4, 0.6, Some(0.1)), [3, 4]);
}
#[test]
fn queueing_lets_a_repeat_go() {
    let mut r = rig(globals());
    let (s, p) = song(4, "l.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    r.tx.send(Cmd::Loop(2)).unwrap();
    r.tx.send(Cmd::Enqueue(Some(3))).unwrap();
    r.tx.send(Cmd::Enqueue(None)).unwrap();
    go(&mut r, 2.5, 2);
    assert_eq!((r.e.sh.elem.load(Relaxed), r.e.sh.looping.load(Relaxed)), (1, 0), "taken back, the song just goes on");
}
#[test]
fn autolink_has_no_gap() {
    let mut r = rig(globals());
    let (mut a, pa) = song(1, "c.wav", 0.5);
    a.transition = Transition::AutoLink;
    let (b, pb) = song(1, "d.wav", 0.25);
    r.tx.send(Cmd::Load(deck(&a, &pa))).unwrap();
    r.tx.send(Cmd::Next(Some(deck(&b, &pb)))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 3.0, 2);
    assert!(near(o[2 * 95_999], 0.5));
    assert!(near(o[2 * 97_000], 0.25), "{}", o[2 * 97_000]);
    assert!(o[2 * 96_300] > 0.2);
    assert_eq!(r.ev.try_recv(), Ok(Event::SongChanged(b.id)));
}
#[test]
fn overlap_starts_early_by_the_count_off_and_a_bar() {
    let mut r = rig(globals());
    let (mut a, pa) = song(4, "e.wav", 0.5);
    a.transition = Transition::Overlap;
    let (mut b, pb) = song(4, "f.wav", 0.25);
    b.sections[0].kind = Kind::CountOff;
    let d = deck(&b, &pb);
    assert_eq!(d.song.lead_in, 4 * R as i64);
    r.tx.send(Cmd::Load(deck(&a, &pa))).unwrap();
    r.tx.send(Cmd::Next(Some(d))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 9.0, 2);
    // the last section is a bar long, so that is as early as it goes
    assert!(near(o[2 * (6 * 48000 - 100)], 0.5));
    assert!(near(o[2 * (7 * 48000)], 0.75));
    assert!(near(o[2 * (8 * 48000 + 1000)], 0.25));
}
#[test]
fn crossfade_and_live_crossfade_keep_going() {
    let mut r = rig(globals());
    let (mut a, pa) = song(4, "g.wav", 0.4);
    a.sections = vec![Section::new(Kind::Verse, 0, 0.0, 8.0)];
    a.transition = Transition::Crossfade;
    let (b, pb) = song(4, "h.wav", 0.4);
    r.tx.send(Cmd::Load(deck(&a, &pa))).unwrap();
    r.tx.send(Cmd::Next(Some(deck(&b, &pb)))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 9.0, 2);
    assert!(near(o[2 * 3 * 48000], 0.4) && near(o[2 * 8 * 48000 + 400], 0.4));
    assert!(near(o[2 * 6 * 48000], 0.4 * std::f32::consts::SQRT_2), "equal power in the middle");
    r.tx.send(Cmd::Load(deck(&a, &pa))).unwrap();
    go(&mut r, 0.1, 2);
    assert_eq!(r.ev.try_iter().last(), Some(Event::SongChanged(a.id)));
    assert!(r.e.sh.playing.load(Relaxed));
}
/// Music, a recorded click and a recorded guide, all of one level each, so that what comes out is how far each is let through.
fn band(sections: usize, name: &str) -> (Song, Vec<Option<Arc<Pcm>>>) {
    let (mut s, mut p) = song(sections, name, 0.5);
    for (id, bus, level) in [(8, B_CLICK, 0.3), (9, B_GUIDE, 0.2)] {
        let n = format!("{id}{name}");
        s.tracks.push(Track { id, name: n.clone(), path: n.clone().into(), bus, ..Default::default() });
        p.push(Some(ramp_file(&n, sections as f64 * 2.0, level)));
    }
    (s, p)
}
/// Music on the first pair, click on the second and guide on the third.
fn apart() -> Globals {
    let mut g = globals();
    g.routes[B_CLICK] = Route { ch: 2, stereo: true };
    g.routes[B_GUIDE] = Route { ch: 4, stereo: true };
    g
}
/// How far music, click and guide are let through, so many seconds into what was played.
fn let_in(o: &[f32], secs: f64) -> [f32; 3] {
    let f = (secs * R as f64) as usize * 6;
    [o[f] / 0.5, o[f + 2] / 0.3, o[f + 4] / 0.2]
}
fn alike(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02)
}
#[test]
fn the_pad_goes_past_the_master() {
    let mut r = rig(apart());
    let (mut s, p) = band(4, "mc.wav");
    s.master = 0.0;
    let id = s.sections[0].id;
    s.autos.push(AutoCue { id: 1, section: id, offset: 1.0, name: String::new(), beats: 0, items: vec![(Target::Master, 0.5)] });
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Pad(Some(Arc::new(crate::sound::synth::PadLoop { l: vec![0.1; 1000], r: vec![0.1; 1000] })))).unwrap();
    // it fades in over a second, and its own bus is what turns it down
    let o = go(&mut r, 1.5, 6);
    assert!((o[(1.4 * R as f64) as usize * 6] - 0.1).abs() < 1e-3, "{}", o[(1.4 * R as f64) as usize * 6]);
    s.buses[B_PAD].vol = 0.5;
    r.tx.send(Cmd::Mix(s.id, mix(&s))).unwrap();
    let o = go(&mut r, 0.5, 6);
    assert!((o[(0.4 * R as f64) as usize * 6] - 0.05).abs() < 1e-3);
}
#[test]
fn click_and_guide_go_past_the_master() {
    let mut r = rig(apart());
    let (mut s, p) = band(4, "ma.wav");
    s.master = 0.25;
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 1.0, 6);
    assert!(alike(let_in(&o, 0.5), [0.25, 1.0, 1.0]), "{:?}", let_in(&o, 0.5));
    // all the way down, and led there by a cue
    s.master = 1.0;
    let id = s.sections[1].id;
    s.autos.push(AutoCue { id: 1, section: id, offset: 0.0, name: String::new(), beats: 0, items: vec![(Target::Master, 0.0)] });
    r.tx.send(Cmd::Update(deck(&s, &p))).unwrap();
    let o = go(&mut r, 2.0, 6);
    assert!(alike(let_in(&o, 1.5), [0.0, 1.0, 1.0]), "{:?}", let_in(&o, 1.5));
    // the app's own click, the numbers of a count-in and a word tried out
    let whole = heard_clicks(4, 4, 4, |_| {});
    assert!(whole[1][0] > 0.1);
    assert_eq!(heard_clicks(4, 4, 4, |s| s.master = 0.0), whole);
    let mut g = apart();
    g.preroll = true;
    g.clicks = std::array::from_fn(|_| Arc::new(vec![0.5; 10]));
    g.counts = vec![Arc::new(vec![0.5; 10]); 13];
    let mut r = rig(g);
    let (mut s, p) = song(2, "mb.wav", 0.5);
    (s.master, s.click, s.voice_guide) = (0.0, true, true);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 1.0, 6);
    let loudest = |o: &[f32], c: usize| o.chunks_exact(6).map(|f| f[c].abs()).fold(0.0, f32::max);
    assert!(r.e.sh.counting_in.load(Relaxed), "still counting");
    assert!(loudest(&o, 2) > 0.3 && loudest(&o, 4) > 0.3, "{} {}", loudest(&o, 2), loudest(&o, 4));
    r.tx.send(Cmd::Stop).unwrap();
    go(&mut r, 0.1, 6);
    r.tx.send(Cmd::Say(Arc::new(vec![0.5; 100]))).unwrap();
    assert!(loudest(&go(&mut r, 0.1, 6), 4) > 0.3);
}
#[test]
fn click_and_guide_are_whole_while_the_music_goes_over() {
    // gone over to by hand, and by itself at the end of a song
    for by_hand in [true, false] {
        let mut r = rig(apart());
        let (mut a, pa) = band(4, "mc.wav");
        a.sections = vec![Section::new(Kind::Verse, 0, 0.0, 8.0)];
        a.transition = Transition::Crossfade;
        let (b, pb) = band(4, "md.wav");
        r.tx.send(Cmd::Load(deck(&a, &pa))).unwrap();
        if !by_hand {
            r.tx.send(Cmd::Next(Some(deck(&b, &pb)))).unwrap();
        }
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 4.0, 6);
        assert!(alike(let_in(&o, 3.9), [1.0; 3]));
        if by_hand {
            r.tx.send(Cmd::Load(deck(&b, &pb))).unwrap();
        }
        let o = go(&mut r, 5.0, 6);
        // the old ones are gone after a moment, or the band would hear two clicks at once
        for t in [0.03, 1.0, 2.0, 3.9, 4.5] {
            let [m, c, g] = let_in(&o, t);
            let want = if t > 4.0 { 1.0 } else { ((t / 4.0 * std::f64::consts::FRAC_PI_2).sin() + (t / 4.0 * std::f64::consts::FRAC_PI_2).cos()) as f32 };
            assert!(alike([m, c, g], [want, 1.0, 1.0]), "{by_hand} {t}: {m} {c} {g}");
        }
        assert!(o.chunks_exact(6).all(|f| f[2] / 0.3 > 0.6 && f[4] / 0.2 > 0.6), "no hole where one takes over from the other");
    }
}
#[test]
fn the_fade_button_leaves_click_and_guide_alone() {
    let mut r = rig(apart());
    let (s, p) = band(8, "me.wav");
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    go(&mut r, 1.0, 6);
    r.tx.send(Cmd::Fade).unwrap();
    let o = go(&mut r, 2.5, 6);
    assert!(alike(let_in(&o, 2.49), [0.5, 1.0, 1.0]), "{:?}", let_in(&o, 2.49));
    // back again, and then all the way
    r.tx.send(Cmd::Fade).unwrap();
    let o = go(&mut r, 2.6, 6);
    assert!(alike(let_in(&o, 1.0), [0.7, 1.0, 1.0]) && alike(let_in(&o, 2.59), [1.0; 3]));
    r.tx.send(Cmd::Fade).unwrap();
    let o = go(&mut r, 5.5, 6);
    assert!(alike(let_in(&o, 4.9), [0.02, 1.0, 1.0]), "{:?}", let_in(&o, 4.9));
    assert!(!r.e.sh.playing.load(Relaxed) && r.e.sh.t.load(Relaxed) == 0);
    assert!(alike(let_in(&o, 5.1), [0.0; 3]));
    // it ends without a crack
    let step = (0..o.len() / 6 - 1).map(|i| (o[(i + 1) * 6 + 2] - o[i * 6 + 2]).abs()).fold(0.0, f32::max);
    assert!(step < 0.01, "{step}");
}
#[test]
fn a_song_begun_at_a_place_comes_in_within_a_beat() {
    let mut r = rig(apart());
    let (a, pa) = band(4, "mf.wav");
    let (b, pb) = band(4, "mg.wav");
    let whole = |o: &[f32], t: f64| (o[(t * R as f64) as usize * 6] / 0.5, o[(t * R as f64) as usize * 6 + 2] / 0.3);
    // from silence, to hear the new one by itself
    let (quiet, pq) = song(4, "mh.wav", 0.0);
    for (from, pf) in [(&quiet, &pq), (&a, &pa)] {
        r.tx.send(Cmd::Load(deck(from, pf))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        go(&mut r, 1.0, 6);
        let mut d = deck(&b, &pb);
        d.begin_at(3 * R as i64);
        r.tx.send(Cmd::Load(d)).unwrap();
        let o = go(&mut r, 1.0, 6);
        assert_eq!(r.e.sh.t.load(Relaxed), 4 * R as i64);
        // 120 bpm: a beat is half a second. The first beat is there from the start, a little softer than the rest
        let (m, c) = whole(&o, 0.007);
        if from.id == quiet.id {
            assert!((0.68..0.76).contains(&m), "neither a blow nor a whisper: {m}");
            assert!((whole(&o, 0.25).0 - (0.75 * std::f32::consts::FRAC_PI_2).sin()).abs() < 0.02);
        }
        assert!(c > 0.98, "{c}");
        assert!((whole(&o, 0.51).0 - 1.0).abs() < 0.01 && (whole(&o, 0.99).0 - 1.0).abs() < 0.01, "and the old one is gone");
        let step = (0..o.len() / 6 - 1).map(|i| (o[(i + 1) * 6] - o[i * 6]).abs()).fold(0.0, f32::max);
        assert!(step < 0.01, "no crack: {step}");
        r.tx.send(Cmd::Stop).unwrap();
        go(&mut r, 0.1, 6);
    }
    // slow and fast songs stay within what still is short
    for (bpm, want) in [(40.0, 0.75), (100.0, 0.6), (300.0, 0.25)] {
        let (mut s, p) = band(4, "mi.wav");
        s.tempos[0].bpm = bpm;
        s.bpm = bpm;
        let mut d = deck(&s, &p);
        d.begin_at(R as i64);
        assert!((r.e.way_in(&d) / R as f64 - want).abs() < 0.001, "{bpm}: {}", r.e.way_in(&d));
    }
}
#[test]
fn fade_takes_five_seconds_then_stops() {
    let mut r = rig(globals());
    let (s, p) = song(8, "i.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    go(&mut r, 1.0, 2);
    r.tx.send(Cmd::Fade).unwrap();
    let o = go(&mut r, 5.5, 2);
    assert!(near(o[2 * 120_000], 0.25), "{}", o[2 * 120_000]);
    assert!(!r.e.sh.playing.load(Relaxed));
    assert_eq!(r.e.sh.t.load(Relaxed), 0);
}
#[test]
fn automation_arrives_on_the_beat() {
    let (mut s, p) = song(4, "j.wav", 0.8);
    let id = s.sections[1].id;
    s.autos.push(AutoCue { id: 1, section: id, offset: 0.0, name: String::new(), beats: 2, items: vec![(Target::Track(7), 0.5)] });
    let mut r = rig(globals());
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 3.0, 2);
    assert!(near(o[2 * 47_000], 0.8), "waits until two beats before");
    assert!((o[2 * 72_000] - 0.6).abs() < 0.02, "half way: {}", o[2 * 72_000]);
    assert!(near(o[2 * 97_000], 0.4));
}
#[test]
fn routes_pan_mute_and_solo() {
    let mut g = globals();
    g.routes[5] = Route { ch: 3, stereo: false };
    let mut r = rig(g);
    let (mut s, p) = song(4, "k.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 1.0, 4);
    let f = &o[4 * 40_000..4 * 40_000 + 4];
    assert!(f[0] == 0.0 && f[2] == 0.0 && near(f[3], 0.5));
    let mut g = globals();
    g.auto_pan = true;
    r.tx.send(Cmd::Globals(Arc::new(g))).unwrap();
    let o = go(&mut r, 0.5, 2);
    let f = &o[2 * 20_000..2 * 20_000 + 2];
    assert!(f[0] == 0.0 && near(f[1], 0.5), "tracks on the right");
    s.buses[6].solo = true;
    r.tx.send(Cmd::Mix(s.id, mix(&s))).unwrap();
    assert_eq!(go(&mut r, 0.5, 2)[2 * 20_000 + 1], 0.0);
    // a track's own balance, on a stereo output
    s.buses[6].solo = false;
    s.tracks[0].pan = -0.5;
    r.tx.send(Cmd::Globals(Arc::new(globals()))).unwrap();
    r.tx.send(Cmd::Mix(s.id, mix(&s))).unwrap();
    let o = go(&mut r, 0.5, 2);
    let f = &o[2 * 20_000..2 * 20_000 + 2];
    assert!(near(f[0], 0.5) && near(f[1], 0.25), "{f:?}");
}
#[test]
fn trying_a_file_never_joins_a_show() {
    let mut r = rig(globals());
    let (mut s, p) = song(2, "h2.wav", 0.5);
    s.buses.iter_mut().for_each(|b| b.mute = true);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Hear(Some(Arc::new(vec![0.3; 480_000])))).unwrap();
    let o = go(&mut r, 0.5, 2);
    assert!(near(o[2 * 20_000], 0.3) && near(o[2 * 20_000 + 1], 0.3), "heard past every mute");
    assert!(r.e.sh.heard.load(Relaxed) > 20_000);
    r.tx.send(Cmd::Play).unwrap();
    assert_eq!(go(&mut r, 0.5, 2)[2 * 20_000], 0.0, "gone as soon as the show runs");
    assert_eq!(r.e.sh.heard.load(Relaxed), -1);
    r.tx.send(Cmd::Hear(Some(Arc::new(vec![0.3; 480_000])))).unwrap();
    assert_eq!(go(&mut r, 0.5, 2)[2 * 20_000], 0.0, "and it can't start during one");
}
#[test]
fn midi_cues_and_clock() {
    let mut g = globals();
    g.clock = true;
    let mut r = rig(g);
    let (mut s, p) = song(2, "l2.wav", 0.5);
    let id = s.sections[1].id;
    s.midi.push(MidiCue { id: 1, section: id, offset: 1.0, bus: 2, kind: MidiKind::Note, a: 60, b: 99, text: String::new(), not_in_loop: false });
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    go(&mut r, 5.0, 2);
    let m: Vec<_> = r.midi.try_iter().collect();
    assert_eq!(m.iter().filter(|x| matches!(x, MidiOut::Cue(..))).count(), 1);
    // 4 seconds at 120 bpm is 8 quarters of 24 ticks
    assert_eq!(m.iter().filter(|x| matches!(x, MidiOut::Tick(_))).count(), 192);
}
#[test]
fn words_wait_for_names_and_silence_counts() {
    let mut g = globals();
    // counts are 0.1, the section names 0.2 (half a second), the word 0.4 (three quarters)
    g.counts = vec![Arc::new(vec![0.1; 4800]); 13];
    let mut r = rig(g);
    let (mut s, p) = song(4, "words.wav", 0.0);
    s.voice_guide = true;
    s.sections[2].infinite = false;
    let mut v = Voices { cues: [("Build", Arc::new(vec![0.4f32; 36_000]))].into(), ..Default::default() };
    v.sections = s.sections.iter().map(|x| ((x.kind, x.num), Arc::new(vec![0.2f32; 24_000]))).collect();
    // on the beat where "Verse 2" is spoken, and on the third beat of the second bar
    for (k, off) in [(0, 0.0), (1, 1.0)] {
        s.voice.push(VoiceCue { id: k as u64, section: s.sections[k].id, offset: off, say: "Build".into(), not_in_loop: false });
    }
    let d = Deck::new(Arc::new(compile(&s, &p, R, &v, None)), mix(&s));
    r.tx.send(Cmd::Load(d)).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 4.0, 2);
    let at = |t: f64| o[2 * (t * R as f64) as usize];
    assert!(near(at(0.25), 0.2), "name first: {}", at(0.25));
    assert!(near(at(0.52), 0.4) && near(at(1.05), 0.4), "then the word, alone: {} {}", at(0.52), at(1.05));
    assert!(near(at(1.52), 0.1), "counting goes on: {}", at(1.52));
    assert!(near(at(3.05), 0.4) && near(at(3.55), 0.4), "{} {}", at(3.05), at(3.55));
    // stopping cuts the word, and it can be tried out while nothing plays
    r.tx.send(Cmd::Stop).unwrap();
    go(&mut r, 0.2, 2);
    r.tx.send(Cmd::Say(v.cues["Build"].clone())).unwrap();
    let o = go(&mut r, 1.0, 2);
    assert!(near(o[2 * 20_000], 0.4) && o[2 * 40_000] == 0.0);
}
/// Where the click and the guide begin to sound, in frames, with their loudness.
fn starts(o: &[f32]) -> Vec<(usize, f32)> {
    let x: Vec<f32> = o.chunks(2).map(|f| f[0]).collect();
    (0..x.len()).filter(|i| x[*i] > 0.01 && (*i == 0 || x[*i - 1] < 0.01)).map(|i| (i, x[i])).collect()
}
/// Counts into a silent song whose first downbeat lies `first` seconds into the file.
/// Clicks are heard as 0.3 when `guide` is false; otherwise "one" as 0.02, "two" as 0.04 and so on, and the name as 0.2.
fn counted(first: f64, bars: u8, num: u8, den: u8, guide: bool, change: impl Fn(&mut Song, &mut Globals)) -> Vec<(usize, f32)> {
    let mut g = globals();
    g.counts = (1..14).map(|k| Arc::new(vec![k as f32 * 0.02; 500])).collect();
    let q = |v: f32| -> Voice { Arc::new(vec![v; 500]) };
    g.clicks = std::array::from_fn(|_| q(if guide { 0.0 } else { 0.3 }));
    let (mut s, p) = song(4, "lead.wav", 0.0);
    s.tempos = vec![Tempo { time: first, bpm: 126.0, num, den }];
    s.bpm = 126.0;
    (s.click, s.voice_guide, s.lead_bars) = (true, true, bars);
    s.sections.iter_mut().for_each(|x| x.count_in = false);
    (s.click_vols, s.click_vols_8) = ([1.0, 1.0, 0.0, 0.0], [1.0; 4]);
    s.click_vols_8[3] = 0.0;
    change(&mut s, &mut g);
    let mut v = Voices::default();
    v.sections.insert((Kind::Verse, 1), q(0.2));
    if !guide {
        s.voice_guide = false;
    }
    let mut r = rig(g);
    r.tx.send(Cmd::Load(Deck::new(Arc::new(compile(&s, &p, R, &v, None)), mix(&s)))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    starts(&go(&mut r, 6.0, 2))
}
#[test]
fn song_counts_in_to_its_first_downbeat() {
    let none = |_: &mut Song, _: &mut Globals| {};
    let beat = 60.0 / 126.0 * R as f64;
    let even = |l: &[(usize, f32)], beat: f64| {
        assert!(l.len() > 10 && l[0].0 < 2, "{l:?}");
        for (k, x) in l.iter().enumerate() {
            assert!((x.0 as f64 - k as f64 * beat).abs() < 3.0, "beat {k} at {} not {}", x.0, k as f64 * beat);
        }
    };
    // (beat, number)
    let says = |l: &[(usize, f32)], beat: f64, want: &[(usize, usize)]| {
        assert_eq!(l.len(), want.len(), "{l:?}");
        for (x, w) in l.iter().zip(want) {
            assert!((x.0 as f64 - w.0 as f64 * beat).abs() < 3.0 && (x.1 - w.1 as f32 * 0.02).abs() < 0.003, "{x:?}, not {w:?} in {l:?}");
        }
    };
    // whether the file starts on its downbeat, just before it, or with a pickup of a beat and a half
    for first in [0.0, 0.215, 0.7] {
        for bars in [1, 2] {
            even(&counted(first, bars, 4, 4, false, none), beat);
            // one, two, then one two three four
            let want: &[(usize, usize)] = if bars == 2 { &[(0, 1), (2, 2), (4, 1), (5, 2), (6, 3), (7, 4)] } else { &[(0, 1), (1, 2), (2, 3), (3, 4)] };
            says(&counted(first, bars, 4, 4, true, none), beat, want);
        }
    }
    even(&counted(0.1, 2, 6, 8, false, none), beat / 2.0);
    says(&counted(0.1, 2, 6, 8, true, none), beat / 2.0, &[(0, 1), (3, 2), (6, 1), (7, 2), (8, 3), (9, 4), (10, 5), (11, 6)]);
    // three can't be halved
    says(&counted(0.1, 2, 3, 4, true, none), beat, &[(0, 1), (1, 2), (2, 3), (3, 1), (4, 2), (5, 3)]);
    // off when it is switched off, when the song has a Count Off, and when starting elsewhere
    let late = |l: Vec<(usize, f32)>| assert!((l[0].0 as f64 - 0.215 * R as f64).abs() < 3.0, "{:?}", l[0]);
    late(counted(0.215, 0, 4, 4, false, none));
    late(counted(0.215, 2, 4, 4, false, |s, _| s.sections[0].kind = Kind::CountOff));
    // the setting for every section doesn't add another bar on top
    even(&counted(0.215, 2, 4, 4, false, |_, g| g.preroll = true), beat);
    assert_eq!(counted(0.215, 2, 4, 4, true, |_, g| g.preroll = true).len(), 6);
    even(&counted(0.215, 0, 4, 4, false, |_, g| g.preroll = true), beat);
}
#[test]
fn count_in_starts_over_and_music_follows_at_once() {
    let mut r = rig(globals());
    let (mut s, p) = song(3, "over.wav", 0.5);
    s.click = true;
    // two bars of two seconds before the music
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    assert!(go(&mut r, 3.0, 2).iter().all(|x| *x == 0.0) && r.e.sh.counting_in.load(Relaxed));
    // stopped while counting: the whole count comes again
    r.tx.send(Cmd::Stop).unwrap();
    go(&mut r, 0.1, 2);
    assert!(!r.e.sh.playing.load(Relaxed));
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 4.5, 2);
    assert!(o[2 * 191_990] == 0.0 && near(o[2 * 193_000], 0.5), "{} {}", o[2 * 191_990], o[2 * 193_000]);
    // stopped in the middle: goes on from there, without a count
    r.tx.send(Cmd::Stop).unwrap();
    go(&mut r, 0.1, 2);
    r.tx.send(Cmd::Play).unwrap();
    assert!(near(go(&mut r, 0.1, 2)[2 * 1000], 0.5));
    // switched off while it counts, the music starts right away
    r.tx.send(Cmd::Stop).unwrap();
    r.tx.send(Cmd::Rtz).unwrap();
    go(&mut r, 0.1, 2);
    r.tx.send(Cmd::Play).unwrap();
    go(&mut r, 1.0, 2);
    s.lead_bars = 0;
    r.tx.send(Cmd::Update(deck(&s, &p))).unwrap();
    assert!(near(go(&mut r, 0.1, 2)[2 * 1000], 0.5));
}
/// Stopped on beat 3, a song with only a click begins again on beat 1; one with files goes on where it was.
#[test]
fn click_song_starts_over_after_a_stop() {
    let accents = |files: bool, wait: f64| {
        let (mut s, p) = song(3, "again.wav", 0.0);
        if !files {
            s.tracks.clear();
        }
        (s.click, s.lead_bars, s.click_vols) = (true, 0, [1.0, 0.5, 0.0, 0.0]);
        let mut g = globals();
        g.clicks = std::array::from_fn(|_| Arc::new(vec![0.5; 480]));
        let mut r = rig(g);
        r.tx.send(Cmd::Load(deck(&s, if files { &p } else { &[] }))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        // into beat 3 of the second bar
        go(&mut r, 3.2, 2);
        r.tx.send(Cmd::Stop).unwrap();
        go(&mut r, wait, 2);
        let t = r.e.sh.t.load(Relaxed);
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 1.9, 2);
        // where clicks begin, and which are accents
        let on = |i: usize| o.get(i * 2).is_some_and(|x| *x > 0.1);
        let hits: Vec<(usize, bool)> = (0..o.len() / 2).filter(|i| on(*i) && (*i == 0 || !on(i - 1))).map(|i| (i, o[(i + 300) * 2] > 0.4)).collect();
        (t, hits)
    };
    for wait in [0.2, 0.005] {
        let (t, hits) = accents(false, wait);
        assert!(wait < 0.1 || t == 0, "shown at the start as well");
        assert_eq!(hits.iter().map(|h| h.1).collect::<Vec<_>>(), [true, false, false, false], "{hits:?}");
        // the first is held back only by the few ms it takes to open
        assert!(hits.iter().enumerate().all(|(k, h)| (h.0 as i64 - k as i64 * 24_000).abs() < 200), "{hits:?}");
    }
    let (t, hits) = accents(true, 0.2);
    assert!(t > 150_000 && !hits[0].1 && hits[1].1, "{t} {hits:?}");
}
#[test]
fn preroll_counts_one_bar_first() {
    let mut g = globals();
    g.preroll = true;
    let mut r = rig(g);
    let (s, p) = song(2, "m.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 3.0, 2);
    assert_eq!(o[2 * 95_000], 0.0);
    assert!(near(o[2 * 97_000], 0.5));
}
#[test]
fn editing_the_map_keeps_the_place() {
    let mut r = rig(globals());
    let (mut s, p) = song(4, "n.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    go(&mut r, 5.0, 2);
    s.sections.swap(0, 2);
    r.tx.send(Cmd::Update(deck(&s, &p))).unwrap();
    go(&mut r, 0.1, 2);
    assert_eq!(r.e.sh.elem.load(Relaxed), 0);
    assert!((r.e.sh.t.load(Relaxed) - 48_000 - 4800).abs() < 500);
}
/// Started from any bar, the player gives that bar's own click, and any section starts in itself: at awkward tempos, with
/// the sections in another order and the song faster or slower than its recording.
#[test]
fn a_song_starts_on_the_bar_it_was_put_on() {
    let mut bars = 0;
    for (n, (bpm, play, rate)) in [(73.0, 73.0, 44100), (128.0, 131.0, 48000), (67.37, 71.5, 44100), (141.0, 138.0, 48000), (92.6, 92.6, 48000)].into_iter().enumerate() {
        let bar = 240.0 / bpm;
        let first = 0.137 * n as f64;
        let mut s = Song { duration: first + bar * 40.0, bpm: play, tempos: vec![Tempo { time: first, bpm, num: 4, den: 4 }], click: true, ..Default::default() };
        let at = |b: usize| if b == 0 { 0.0 } else { first + bar * b as f64 };
        s.sections = [(17, 25), (0, 3), (25, 40), (3, 8), (8, 17), (3, 8)].iter().map(|(a, b)| Section::new(Kind::Verse, 0, at(*a), at(*b))).collect();
        let rt = compile(&s, &[], rate, &Voices::default(), None);
        let k = s.ratio() * rate as f64;
        for (i, (x, e)) in s.sections.iter().zip(&rt.elems).enumerate() {
            assert_eq!(s.frame(s.section_start(i), k), e.tl0, "section {i} at {bpm}");
            for b in s.beats().iter().filter(|b| b.1 == 0 && b.0 > x.start - 1e-4 && b.0 < x.end - 1e-3) {
                let t = s.section_start(i) + b.0 - x.start;
                let late = s.frame(t, k) - (e.tl0 + (b.0 * k).round() as i64 - e.start);
                assert!((-1..=0).contains(&late), "bar at {t} of {bpm}: {late}");
                bars += 1;
            }
        }
    }
    assert_eq!(bars, 5 * 45);
    // and it is heard: whichever bar it is, the very first thing is the accent
    let (mut s, p) = song(6, "onbar.wav", 0.0);
    (s.click, s.bpm, s.tempos[0].bpm, s.duration) = (true, 131.0, 128.0, 12.0);
    s.sections = vec![Section::new(Kind::Verse, 0, 5.625, 11.25), Section::new(Kind::Verse, 0, 0.0, 5.625)];
    for b in 0..6 {
        let mut g = globals();
        (g.count_each, g.clicks) = (false, std::array::from_fn(|k| Arc::new(vec![if k == 0 { 0.5 } else { 0.1 }; 4])));
        let mut r = rig(g);
        r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
        r.tx.send(Cmd::Seek(s.frame(1.875 * b as f64, s.ratio() * R as f64))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 0.2, 1);
        let first = o.iter().position(|x| x.abs() > 0.01);
        assert!(first.is_some_and(|f| f <= 1) && o[first.unwrap()].abs() > 0.2, "bar {b}: {first:?}");
    }
}

fn metro(bpm: f64, meter: (u8, u8), split: u8) -> crate::model::Metro {
    let mut m = crate::model::Metro { bpm, split, ..Default::default() };
    m.meter(meter.0, meter.1);
    m
}
/// The metronome with clicks of one frame, so that every click is one number.
fn ticks(m: crate::model::Metro, outs: u64) -> Arc<RtMetro> {
    Arc::new(RtMetro::new(&m, R, [0.4, 0.3, 0.2, 0.1].map(|v| Arc::new(vec![v])), 1.0, 1.0, outs))
}
#[test]
fn the_metronome_keeps_time_without_a_song() {
    for (bpm, meter, split) in [(120.0, (4, 4), 1), (97.3, (3, 4), 3), (71.5, (6, 8), 2), (300.0, (5, 4), 4), (20.0, (2, 4), 1)] {
        let mut r = rig(globals());
        r.tx.send(Cmd::Metro(ticks(metro(bpm, meter, split), 1))).unwrap();
        let l = starts(&go(&mut r, 61.0, 2));
        let step = 60.0 / bpm / (meter.1 as f64 / 4.0) / split as f64 * R as f64;
        assert_eq!(l.len(), (61.0 * R as f64 / step).ceil() as usize, "{bpm} {meter:?}");
        // the last one is where the first says it is: nothing drifts
        for (i, x) in l.iter().enumerate() {
            assert!((x.0 as f64 - i as f64 * step).abs() <= 1.0, "{bpm} {meter:?}: click {i} at {} for {}", x.0, i as f64 * step);
        }
        let bar = meter.0 as usize * split as usize;
        assert!(l.iter().enumerate().all(|(i, x)| near(x.1, 0.4) == (i % bar == 0)), "the one stands out, and only that");
        assert!(r.e.sh.metro.load(Relaxed) && !r.e.sh.playing.load(Relaxed));
    }
}
#[test]
fn the_metronome_changes_in_time() {
    let clicks = |r: &mut Rig, secs: f64| starts(&go(r, secs, 2));
    let mut r = rig(globals());
    r.tx.send(Cmd::Metro(ticks(metro(120.0, (4, 4), 1), 1))).unwrap();
    assert_eq!(clicks(&mut r, 1.25).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 24_000, 48_000]);
    // half way to beat 4; at half the speed the other half takes twice as long, and the count goes on
    r.tx.send(Cmd::MetroTo(ticks(metro(60.0, (4, 4), 1), 1))).unwrap();
    let l = clicks(&mut r, 2.0);
    assert!(l.len() == 2 && l[0].0.abs_diff(24_000) < 2 && l[1].0.abs_diff(72_000) < 2, "{l:?}");
    assert!(near(l[0].1, 0.24) && near(l[1].1, 0.4), "beat 4, then the one: {l:?}");
    // eighths come in between, without a second click where one was just heard
    r.tx.send(Cmd::MetroTo(ticks(metro(60.0, (4, 4), 2), 1))).unwrap();
    let l = clicks(&mut r, 1.0);
    assert!(l.len() == 2 && l[0].0.abs_diff(0) < 2 && l[1].0.abs_diff(24_000) < 2, "{l:?}");
    // another meter: the next beat comes when it was due and is the one
    r.tx.send(Cmd::MetroTo(ticks(metro(60.0, (6, 8), 1), 1))).unwrap();
    let l = clicks(&mut r, 4.0);
    assert!(l[0].0.abs_diff(24_000) < 2 && near(l[0].1, 0.4) && l[1].0 - l[0].0 == 24_000 && near(l[6].1, 0.4), "{l:?}");
    // many changes one after another, as when the tempo is dragged, neither double a click nor lose the count
    let mut r = rig(globals());
    r.tx.send(Cmd::Metro(ticks(metro(100.0, (4, 4), 1), 1))).unwrap();
    let mut all = vec![];
    for i in 0..400 {
        r.tx.send(Cmd::MetroTo(ticks(metro(100.0 + (i % 40) as f64, (4, 4), 1), 1))).unwrap();
        let o = go(&mut r, 0.05, 2);
        all.extend(o);
    }
    let l = starts(&all);
    assert!(l.windows(2).all(|w| (R as f64 * 60.0 / 141.0..R as f64 * 60.0 / 99.0).contains(&((w[1].0 - w[0].0) as f64))), "{l:?}");
    assert!(l.iter().enumerate().all(|(i, x)| near(x.1, 0.4) == (i % 4 == 0)));
}
#[test]
fn every_beat_has_its_own_weight() {
    let mut m = metro(120.0, (4, 4), 2);
    m.beats[..4].copy_from_slice(&[3, 0, 1, 2]);
    let mut r = rig(globals());
    r.tx.send(Cmd::Metro(ticks(m, 1))).unwrap();
    let l = starts(&go(&mut r, 2.0, 2));
    // the silent beat is left out, and what comes after it is where it always was
    let want = [(0, 0.4), (12_000, 0.1), (36_000, 0.1), (48_000, 0.12), (60_000, 0.1), (72_000, 0.24), (84_000, 0.1)];
    assert!(l.len() == want.len() && l.iter().zip(want).all(|(a, b)| a.0 == b.0 && near(a.1, b.1)), "{l:?}");
    // 6/8 as it comes: one, and four a little stronger than the rest
    let mut r = rig(globals());
    r.tx.send(Cmd::Metro(ticks(metro(120.0, (6, 8), 1), 1))).unwrap();
    let l: Vec<f32> = starts(&go(&mut r, 1.5, 2)).iter().map(|x| x.1).collect();
    assert!(l.len() == 6 && l.iter().zip([0.4, 0.12, 0.12, 0.24, 0.12, 0.12]).all(|(a, b)| near(*a, b)), "{l:?}");
}
#[test]
fn the_metronome_stays_out_of_the_other_outputs() {
    // solo and mute of a song, and the outputs of its buses, have no say in it
    let mut r = rig(globals());
    let (mut s, p) = song(1, "m1.wav", 0.5);
    (s.buses[5].solo, s.buses[B_CLICK].mute) = (true, true);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    for (outs, heard) in [(0b0001, [true, false, false, false]), (0b1100, [false, false, true, true]), (0b0101, [true, false, true, false])] {
        r.tx.send(Cmd::Metro(ticks(metro(120.0, (4, 4), 1), outs))).unwrap();
        let o = go(&mut r, 1.0, 4);
        assert_eq!(std::array::from_fn(|c| o.iter().skip(c).step_by(4).any(|x| *x != 0.0)), heard, "{outs:b}");
    }
    // more outputs than there are
    r.tx.send(Cmd::Metro(ticks(metro(120.0, (4, 4), 1), u64::MAX))).unwrap();
    assert!(go(&mut r, 0.1, 1).iter().any(|x| *x != 0.0));
}
#[test]
fn a_song_ends_the_metronome() {
    let mut r = rig(globals());
    let (s, p) = song(2, "m2.wav", 0.5);
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Metro(ticks(metro(240.0, (4, 4), 1), 1))).unwrap();
    go(&mut r, 0.3, 2);
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 1.0, 2);
    assert!(!r.e.sh.metro.load(Relaxed) && r.e.sh.playing.load(Relaxed));
    assert!(o.chunks(2).skip(9600).all(|f| near(f[0], f[1])), "nothing but the song");
    // and none gets into a song
    for c in [Cmd::Metro(ticks(metro(240.0, (4, 4), 1), 1)), Cmd::MetroTo(ticks(metro(240.0, (4, 4), 1), 1))] {
        r.tx.send(c).unwrap();
        assert!(go(&mut r, 0.3, 2).chunks(2).all(|f| near(f[0], f[1])) && !r.e.sh.metro.load(Relaxed));
    }
    // off by hand
    let mut r = rig(globals());
    r.tx.send(Cmd::Metro(ticks(metro(240.0, (4, 4), 1), 1))).unwrap();
    go(&mut r, 0.3, 2);
    r.tx.send(Cmd::MetroOff).unwrap();
    assert!(go(&mut r, 1.0, 2).iter().all(|x| *x == 0.0) && !r.e.sh.metro.load(Relaxed) && r.e.metro.is_none());
}
/// Sections cut inside a bar, one of them a single beat: the click goes on without a hiccup and accents what the recording
/// has there, the name comes four beats before the next section, and a cut made while it plays doesn't move the music.
#[test]
fn sections_cut_inside_a_bar_keep_time() {
    let (mut s, p) = song(1, "beats.wav", 0.0);
    (s.click, s.lead_bars, s.duration) = (true, 0, 40.0);
    s.sections = [(0.0, 7.0), (8.5, 12.0), (16.0, 16.5), (20.0, 24.0), (1.0, 3.0)].iter().map(|(a, b)| Section::new(Kind::Verse, 0, *a, *b)).collect();
    // one frame for each click, by its kind; only accents and quarters
    let clicks = || {
        let mut g = globals();
        (g.count_each, g.clicks) = (false, [0.5, 0.2, 0.0, 0.0].map(|v| Arc::new(vec![v])));
        g
    };
    let heard = |o: &[f32]| o.iter().enumerate().filter(|x| x.1.abs() > 0.05).map(|x| (x.0, x.1.abs() > 0.3)).collect::<Vec<_>>();
    let mut r = rig(clicks());
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let l = heard(&go(&mut r, s.map_len(), 1));
    let want: Vec<bool> = s.sections.iter().flat_map(|x| (0..(x.len() * 2.0) as usize).map(|k| ((x.start * 2.0) as usize + k) % 4 == 0)).collect();
    assert_eq!(l.iter().map(|x| x.1).collect::<Vec<_>>(), want);
    assert!(l.iter().enumerate().all(|(k, x)| x.0.abs_diff(k * R as usize / 2) <= 1), "{l:?}");
    let rt = compile(&s, &p, R, &Voices::default(), None);
    let at = |i: usize| rt.elems[i].last_bar.iter().map(|f| *f as f64 / R as f64).collect::<Vec<_>>();
    assert_eq!((at(0), at(1), at(2)), (vec![5.0, 5.5, 6.0, 6.5], vec![10.0, 10.5, 11.0, 11.5], vec![16.0]));
    // started from the section that begins on the second beat, it counts to where the bar is
    assert_eq!(rt.elems[1].lead.iter().filter(|x| x.count.is_some()).map(|x| x.at as f64 / R as f64).collect::<Vec<_>>(), [8.0, 8.5, 9.0, 9.5]);

    // three beats into the second section its start is cut by two, given back by three, and its end is cut
    let mut r = rig(clicks());
    let mut s = Song { sections: vec![Section::new(Kind::Verse, 0, 0.0, 4.0), Section::new(Kind::Chorus, 0, 4.0, 12.0), Section::new(Kind::Tag, 0, 12.0, 16.0)], ..s };
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let mut o = go(&mut r, 5.7, 1);
    for (front, back) in [(2, 0), (-3, 0), (0, 5)] {
        s.trim_section(1, front, back).unwrap();
        r.tx.send(Cmd::Update(deck(&s, &p))).unwrap();
        o.extend(go(&mut r, 0.61, 1));
    }
    assert_eq!((s.sections[1].start, s.sections[1].end), (3.5, 9.5));
    o.extend(go(&mut r, 5.0, 1));
    let l = heard(&o);
    assert!(l.windows(2).all(|w| (w[1].0 - w[0].0).abs_diff(R as usize / 2) <= 1), "{l:?}");
    // the bars of the recording up to its new end after 9.5 seconds, then the next section
    assert_eq!(l.iter().filter(|x| x.1).map(|x| (x.0 as f64 / R as f64 * 2.0).round() as usize).collect::<Vec<_>>(), [0, 4, 8, 12, 16, 19, 23]);
}
/// The first click of a song is as loud as the others, whether a count leads to it or not and whatever the sound card asks for.
#[test]
fn the_first_click_is_a_whole_one() {
    let (mut s, p) = song(2, "first.wav", 0.0);
    s.click = true;
    for lead in [0, 1, 2] {
        for block in [32, 100, 128, 441, 512] {
            s.lead_bars = lead;
            let mut g = globals();
            (g.count_each, g.clicks) = (false, [0.5, 0.0, 0.0, 0.0].map(|v| Arc::new(vec![v])));
            let mut r = rig(g);
            r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
            r.tx.send(Cmd::Play).unwrap();
            let mut o = vec![0.0; (lead as usize * 2 + 3) * R as usize];
            o.chunks_mut(block).for_each(|c| r.e.render(c, 1));
            let l: Vec<f32> = o.into_iter().filter(|x| x.abs() > 0.01).collect();
            assert!(l.len() == lead as usize + 2 && l.iter().all(|x| near(*x, 0.5)), "{lead} bars, blocks of {block}: {l:?}");
        }
    }
}
/// The music comes in at the start of the song and goes out at its end; the band's click and guide stay as they are.
#[test]
fn the_ends_of_a_song_fade() {
    let at = |o: &[f32], t: f64| o[(t * R as f64) as usize * 2];
    // nothing may crack: from one frame to the next the sound changes by next to nothing
    let smooth = |o: &[f32]| assert!(o.chunks_exact(2).collect::<Vec<_>>().windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.002));
    let play = |s: &Song, p: &[Option<Arc<Pcm>>]| {
        let r = rig(globals());
        r.tx.send(Cmd::Load(deck(s, p))).unwrap();
        r
    };
    // the file goes on after the song, so that a repeat of the last section has something to cross over from
    let (mut s, p) = (song(4, "fades-a.wav", 0.5).0, vec![Some(ramp_file("fades.wav", 9.0, 0.5))]);
    s.set_fade(false, 1.0);
    s.set_fade(true, 1.5);
    let mut r = play(&s, &p);
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 8.5, 2);
    for (t, v) in [(0.25, 0.125), (0.5, 0.25), (0.75, 0.375), (1.01, 0.5), (4.0, 0.5), (6.49, 0.5), (7.25, 0.25), (7.7, 0.1), (7.99, 0.003), (8.1, 0.0)] {
        assert!(near(at(&o, t), v), "at {t}: {} is not {v}", at(&o, t));
    }
    smooth(&o);
    // what the band keeps time by is whole from the first frame to the last
    for bus in [B_CLICK, B_GUIDE] {
        let mut s = s.clone();
        s.tracks[0].bus = bus;
        let mut r = play(&s, &p);
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 7.9, 2);
        assert!([0.05, 0.5, 4.0, 7.5, 7.85].iter().all(|t| near(at(&o, *t), 0.5)), "bus {bus}");
    }
    // once more from the top: it has begun already. And while the last section repeats, the song isn't ending
    let mut r = play(&s, &p);
    r.tx.send(Cmd::Play).unwrap();
    r.tx.send(Cmd::Loop(1)).unwrap();
    let o = go(&mut r, 4.0, 2);
    assert!(near(at(&o, 0.5), 0.25) && near(at(&o, 2.1), 0.5) && near(at(&o, 2.5), 0.5), "{} {}", at(&o, 2.1), at(&o, 2.5));
    smooth(&o);
    r.tx.send(Cmd::Enqueue(Some(0))).unwrap();
    let o = go(&mut r, 2.5, 2);
    assert!(r.e.sh.elem.load(Relaxed) == 0 && near(at(&o, 2.1), 0.5), "back from further on");
    smooth(&o);
    r.tx.send(Cmd::Enqueue(Some(3))).unwrap();
    go(&mut r, 1.6, 2);
    assert_eq!(r.e.sh.elem.load(Relaxed), 3);
    r.tx.send(Cmd::Loop(2)).unwrap();
    let o = go(&mut r, 5.0, 2);
    assert!(o.iter().all(|x| near(*x, 0.5)), "a last section that repeats doesn't go out");
    // let go in the middle of the way out: it goes there quickly, but not at once
    let left = (R as i64 * 8 - r.e.sh.t.load(Relaxed)) as f64 / R as f64;
    go(&mut r, left + if left < 0.8 { 1.2 } else { -0.8 }, 2);
    r.tx.send(Cmd::Loop(0)).unwrap();
    let o = go(&mut r, 0.9, 2);
    assert!(near(at(&o, 0.0), 0.5) && near(at(&o, 0.05), 0.25) && near(at(&o, 0.85), 0.0), "{} {}", at(&o, 0.0), at(&o, 0.05));
    smooth(&o);
    // started in the middle of the way in, and a fade that is drawn while the song plays
    let mut r = play(&s, &p);
    r.tx.send(Cmd::Seek(R as i64 / 2)).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let o = go(&mut r, 0.2, 2);
    assert!(near(at(&o, 0.1), 0.3), "{}", at(&o, 0.1));
    let mut long = s.clone();
    long.set_fade(false, 2.0);
    r.tx.send(Cmd::Update(deck(&long, &p))).unwrap();
    let o = go(&mut r, 1.0, 2);
    assert!(near(at(&o, 0.1), 0.2) && near(at(&o, 0.8), 0.375), "{} {}", at(&o, 0.1), at(&o, 0.8));
    smooth(&o);
}
/// Each shape is heard as it is drawn, at both ends, and can be changed while it plays.
#[test]
fn fades_have_shapes() {
    let at = |o: &[f32], t: f64| o[(t * R as f64) as usize * 2];
    let smooth = |o: &[f32]| assert!(o.chunks_exact(2).collect::<Vec<_>>().windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.002));
    let (mut s, p) = song(2, "shapes.wav", 0.5);
    s.set_fade(false, 1.6);
    s.set_fade(true, 1.2);
    for (k, c) in CURVES.into_iter().enumerate() {
        // not the same one at both ends
        let d = CURVES[(k + 1) % 4];
        s.fade_curves = [c, d];
        let mut r = rig(globals());
        r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
        r.tx.send(Cmd::Play).unwrap();
        let o = go(&mut r, 3.99, 2);
        for x in [0.1f64, 0.25, 0.5, 0.75, 0.9] {
            let (a, b) = (at(&o, 1.6 * x), at(&o, 4.0 - 1.2 * x));
            assert!(near(a, 0.5 * c.at(x as f32)) && near(b, 0.5 * d.at(x as f32)), "{c:?} {d:?} at {x}: {a} {b}");
        }
        smooth(&o);
    }
    s.fade_curves = [Curve::Quiet; 2];
    let mut r = rig(globals());
    r.tx.send(Cmd::Load(deck(&s, &p))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let mut o = go(&mut r, 0.8, 2);
    s.fade_curves = [Curve::Loud; 2];
    r.tx.send(Cmd::Update(deck(&s, &p))).unwrap();
    o.extend(go(&mut r, 0.6, 2));
    assert!(near(at(&o, 0.79), 0.5 * Curve::Quiet.at(0.79 / 1.6)) && near(at(&o, 0.9), 0.5 * Curve::Loud.at(0.9 / 1.6)));
    smooth(&o);
}
/// Opening another setlist stops the song and brings a new one. That one used to undo the stop and play by itself.
#[test]
fn a_song_that_was_told_to_stop_is_not_carried_on_by_the_next_one() {
    let mut r = rig(globals());
    let ((a, fa), (b, fb)) = (song(2, "stopped.wav", 0.5), song(2, "loaded.wav", 0.5));
    r.tx.send(Cmd::Load(deck(&a, &fa))).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let was = go(&mut r, 0.5, 2);
    r.tx.send(Cmd::Stop).unwrap();
    r.tx.send(Cmd::Load(deck(&b, &fb))).unwrap();
    let out = go(&mut r, 1.0, 2);
    assert!(!r.e.sh.playing.load(Relaxed) && r.e.sh.song.load(Relaxed) == b.id);
    // what played goes out softly, and then there is nothing
    let left: Vec<f32> = was[was.len() - 2..].iter().chain(&out).step_by(2).copied().collect();
    let jump = left.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.01, "a jump of {jump}");
    assert!(left[(R as f64 * 0.03) as usize..].iter().all(|x| x.abs() < 1e-6));
    r.tx.send(Cmd::Play).unwrap();
    assert!(go(&mut r, 0.5, 2).iter().any(|x| x.abs() > 0.1), "and it plays when it is asked to");
}
/// A song that brings its own guide: sections of two 2-second bars, each named in the bar before it for 0.3 s, the first one
/// (0) by nobody, the second as 0.1, the third as 0.2 and so on. On the second beat of each such bar stands a word, 0.05.
/// `mute` leaves some names out. The app's own guide says 0.6 and one more hundredth for every section, 20 ms long.
fn told(sections: usize, name: &str, mute: &[usize]) -> (Song, Vec<Option<Arc<Pcm>>>, Voices) {
    let secs = sections as f64 * 4.0;
    let mut x = vec![0.0f32; (secs * R as f64) as usize];
    let mut put = |at: f64, long: f64, v: f32| x[(at * R as f64) as usize..((at + long) * R as f64) as usize].fill(v);
    for k in (1..sections).filter(|k| !mute.contains(k)) {
        put(k as f64 * 4.0 - 2.0, 0.3, k as f32 / 10.0);
        put(k as f64 * 4.0 - 1.5, 0.1, 0.05);
    }
    let p = data_dir().join(format!("{}-{name}", std::process::id()));
    std::fs::create_dir_all(data_dir()).unwrap();
    crate::sound::pcm::write_wav(&p, &x, 1, R).unwrap();
    let pcm = crate::sound::pcm::prepare(&crate::sound::pcm::Want { path: p, rate: R, ratio_ppm: 1_000_000, semis: 0 }).unwrap();
    let mut s = Song { duration: secs, voice_guide: false, click: false, ..Default::default() };
    s.sections = (0..sections).map(|i| Section::new(Kind::Verse, i as u8 + 1, i as f64 * 4.0, i as f64 * 4.0 + 4.0)).collect();
    s.tracks = vec![Track { id: 9, name: "Cues".into(), bus: B_GUIDE, ..Default::default() }];
    let mut v = Voices::default();
    (0..sections).for_each(|i| _ = v.sections.insert((Kind::Verse, i as u8 + 1), Arc::new(vec![0.6 + i as f32 / 100.0; 960])));
    (s, vec![Some(pcm)], v)
}
/// Plays it with a press at some moments, and tells what is heard: when it begins, in seconds, and how loud it is, in
/// hundredths, as it would be with the app's guide at its full level.
fn follow(s: &Song, p: &[Option<Arc<Pcm>>], v: &Voices, secs: f64, presses: Vec<(f64, Cmd)>) -> Vec<(f64, i32)> {
    let mut g = globals();
    g.count_each = false;
    let mut r = rig(g);
    let d = Deck::new(Arc::new(compile(s, p, R, v, None)), mix(s));
    let top = d.song.guide_top;
    r.tx.send(Cmd::Load(d)).unwrap();
    r.tx.send(Cmd::Play).unwrap();
    let (mut o, mut at) = (vec![], 0.0);
    for (t, c) in presses {
        o.extend(go(&mut r, t - at, 2));
        r.tx.send(c).unwrap();
        at = t;
    }
    o.extend(go(&mut r, secs - at, 2));
    let x: Vec<f32> = o.chunks(2).map(|f| f[0]).collect();
    let quiet = |i: usize| x[i.saturating_sub(200)..i].iter().all(|v| *v < 0.01);
    // 12 ms in: past the way in
    (0..x.len()).filter(|i| x[*i] > 0.01 && quiet(*i)).map(|i| {
        let l = x[(i + 576).min(x.len() - 1)];
        let l = if l > 0.05 && ((l * 100.0).round() - l * 100.0).abs() > 0.02 { l / top } else { l };
        ((i as f64 / R as f64 * 100.0).round() / 100.0, (l * 100.0).round() as i32)
    }).collect()
}
#[test]
fn the_songs_own_guide_names_what_really_follows() {
    let (s, p, v) = told(5, "told.wav", &[]);
    // left alone it is the recording itself, to the last bit
    let plain = follow(&s, &p, &v, 19.9, vec![]);
    assert_eq!(plain, [(2.0, 10), (2.5, 5), (6.0, 20), (6.5, 5), (10.0, 30), (10.5, 5), (14.0, 40), (14.5, 5)]);
    // a repeat says its own name each time, with what else is said there, and the next one's when it is let go
    let l = follow(&s, &p, &v, 16.0, vec![(4.5, Cmd::Loop(2)), (13.0, Cmd::Loop(0))]);
    assert_eq!(l, [(2.0, 10), (2.5, 5), (6.0, 10), (6.5, 5), (10.0, 10), (10.5, 5), (14.0, 20), (14.5, 5)]);
    // once more, asked for by the key
    let l = follow(&s, &p, &v, 12.0, vec![(4.5, Cmd::Loop(1))]);
    assert_eq!(l, [(2.0, 10), (2.5, 5), (6.0, 10), (6.5, 5), (10.0, 20), (10.5, 5)]);
    // from the intro to the bridge, and back again
    let l = follow(&s, &p, &v, 11.9, vec![(1.0, Cmd::Enqueue(Some(3))), (5.0, Cmd::Enqueue(Some(1)))]);
    assert_eq!(l, [(2.0, 30), (2.5, 5), (6.0, 10), (6.5, 5), (10.0, 20), (10.5, 5)]);
    // taken back in time
    let l = follow(&s, &p, &v, 3.9, vec![(1.0, Cmd::Enqueue(Some(3))), (1.5, Cmd::Enqueue(None))]);
    assert_eq!(l, plain[..2]);
    // sections put in another order
    let mut moved = s.clone();
    let x = moved.sections.remove(3);
    moved.sections.insert(1, x);
    let l = follow(&moved, &p, &v, 15.9, vec![]);
    assert_eq!(l.iter().filter(|x| x.1 != 5).copied().collect::<Vec<_>>(), [(2.0, 30), (6.0, 10), (10.0, 20), (14.0, 40)]);
}
#[test]
fn the_apps_guide_stands_in_for_a_recorded_one() {
    let (s, p, v) = told(5, "stands.wav", &[2]);
    // nobody names the first section, and somebody forgot the third
    let l = follow(&s, &p, &v, 7.9, vec![(0.5, Cmd::Loop(2)), (5.0, Cmd::Enqueue(Some(2)))]);
    assert_eq!(l, [(2.0, 60), (6.0, 62)]);
    // a count off counts and needn't name what follows it; going elsewhere from there, the numbers are the app's too
    let mut off = s.clone();
    off.sections[0].kind = Kind::CountOff;
    assert_eq!(follow(&off, &p, &v, 11.9, vec![(4.5, Cmd::Loop(2))]), [(2.0, 10), (2.5, 5), (6.0, 61), (10.0, 61)]);
    assert_eq!(follow(&off, &p, &v, 3.9, vec![(0.5, Cmd::Enqueue(Some(3)))]), [(2.0, 63)]);
    // too late for the recording: the name comes on the next beat, once, and the rest of the bar's words don't
    for (at, when) in [(2.35, 2.5), (2.6, 3.0), (3.7, 3.7)] {
        let l = follow(&s, &p, &v, 5.9, vec![(at, Cmd::Enqueue(Some(3)))]);
        let mut want = vec![(2.0, 10), (when, 63)];
        if at > 2.5 {
            want.insert(1, (2.5, 5));
        }
        assert_eq!(l, want, "asked for at {at}");
    }
    // the same with the app's own guide
    let own = Song { voice_guide: true, tracks: vec![], ..s.clone() };
    assert_eq!(follow(&own, &[], &v, 5.9, vec![(2.6, Cmd::Enqueue(Some(3)))]), [(2.0, 61), (3.0, 63)]);
    // at the end of the bar, from the phone
    let l = follow(&s, &p, &v, 3.9, vec![(0.2, Cmd::Hurry(3))]);
    assert_eq!(l, [(0.5, 63)]);
    // a bar of another length doesn't fit, and one that begins between the beats doesn't either
    let mut other = s.clone();
    other.tempos = vec![Tempo { time: 0.0, bpm: 120.0, num: 4, den: 4 }, Tempo { time: 8.0, bpm: 60.0, num: 4, den: 4 }];
    assert_eq!(follow(&other, &p, &v, 3.9, vec![(0.5, Cmd::Enqueue(Some(4)))]), [(2.0, 64)]);
    let mut cut = s.clone();
    (cut.sections[2].end, cut.sections[3].start) = (12.25, 12.25);
    assert_eq!(follow(&cut, &p, &v, 3.9, vec![(0.5, Cmd::Enqueue(Some(3)))]), [(2.0, 63)]);
    // one that is muted has nobody standing in for it, and neither has a section that isn't to be named
    let mut mute = s.clone();
    mute.tracks[0].mute = true;
    assert_eq!(follow(&mute, &p, &v, 7.9, vec![(0.5, Cmd::Loop(2))]), []);
    let mut not = s.clone();
    not.sections[0].guide = false;
    assert_eq!(follow(&not, &p, &v, 3.9, vec![(0.5, Cmd::Loop(2))]), []);
}
/// Sections that are moved while the bar plays in which the next one is named.
#[test]
fn a_song_changed_in_its_last_bar_says_so() {
    let (s, p, v) = told(5, "late.wav", &[]);
    let new = |s: &Song| Deck::new(Arc::new(compile(s, &p, R, &v, None)), mix(s));
    let mut moved = s.clone();
    let x = moved.sections.remove(3);
    moved.sections.insert(1, x);
    assert_eq!(follow(&s, &p, &v, 5.9, vec![(2.35, Cmd::Update(new(&moved)))]), [(2.0, 10), (2.5, 63)]);
    // nothing that matters to the guide: it isn't said again, not even where it is read somewhere else
    let mut same = s.clone();
    same.pad_on = !same.pad_on;
    assert_eq!(follow(&s, &p, &v, 5.9, vec![(2.35, Cmd::Update(new(&same)))]), [(2.0, 10), (2.5, 5)]);
    let l = follow(&moved, &p, &v, 3.9, vec![(2.35, Cmd::Update(new(&Song { pad_on: !moved.pad_on, ..moved.clone() })))]);
    assert_eq!(l, [(2.0, 30), (2.5, 5)]);
}
mod over;
