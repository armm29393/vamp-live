//! Stage mode: the show can be run, but nothing about the songs can be changed by a stray press.
use super::*;

/// How long the unlock key is held.
pub const HOLD: f64 = 0.8;
/// A second press within this time stops a song that is playing.
pub const AGAIN: Duration = Duration::from_secs(2);
/// A pedal or key that bounces sends two presses closer together than a person means them.
const BOUNCE: Duration = Duration::from_millis(120);

/// What the big line on top says.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Ahead {
    pub now: String,
    pub kind: Option<Kind>,
    /// bars left, the one being played included; None where nobody can tell
    pub bars: Option<u32>,
    /// how much of the section is over, 0 to 1
    pub part: f32,
    pub next: String,
    pub next_kind: Option<Kind>,
    /// the section comes round again
    pub again: bool,
    /// the section that comes next, which may be the same one
    pub to: Option<usize>,
    /// another song was asked for and comes instead
    pub over: Option<Over>,
}
/// Which song that is, where it begins and with which section when that isn't its start, and where in the recording this one is left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Over {
    pub song: usize,
    pub at: f64,
    pub part: Option<usize>,
    pub cut: f64,
}

impl App {
    /// Locks the songs. Not while files are being brought in, as that ends in a question.
    pub fn go_on_stage(&mut self) {
        if self.intake.is_some() || self.reading.is_some() || self.saving.is_some() || self.busy.contains(&"import") {
            let m = self.t("นำเข้าเพลงให้เสร็จก่อน", "Finish importing first");
            return self.say(m);
        }
        self.stage = true;
        self.confirm = None;
        self.sure = None;
        self.held = None;
        self.metro_all = false;
        self.keep_locked();
        let m = self.t("เข้าโหมดขึ้นเวทีแล้ว การแก้ไขถูกล็อกไว้", "Stage mode: editing is locked");
        self.say(m);
    }
    pub fn leave_stage(&mut self) {
        (self.stage, self.sure, self.held) = (false, None, None);
        let m = self.t("ปลดล็อกแล้ว แก้ไขได้ตามปกติ", "Unlocked. Everything can be changed again");
        self.say(m);
    }
    /// Closes everything that edits.
    pub fn keep_locked(&mut self) {
        self.edit = Edit::Off;
        self.learn = Learn::Off;
        (self.sel_sec, self.sel_auto, self.sel_midi, self.sel_voice, self.trim) = (None, None, None, None, None);
        self.fade_drag = None;
        (self.song_win, self.bare, self.form, self.about, self.theirs, self.new_list) = (None, None, None, None, None, None);
        (self.set_win, self.settings_win, self.lib_win, self.check_win, self.tempo_open, self.hello) = (false, false, false, false, false, false);
        (self.bench.win, self.bench.run) = (false, None);
    }
    /// Would this press end something the band is playing to? A song that starts ends the metronome.
    fn ends_it(&self, a: Action) -> bool {
        match a {
            // while songs are still getting ready it starts nothing, so the metronome goes on
            Action::PlayPause => self.playing() || (self.metro_on() && self.due().is_none()),
            Action::Rtz => self.playing(),
            Action::Metronome => self.metro_on(),
            _ => false,
        }
    }
    /// On stage that takes a second press, wherever the presses come from.
    pub(super) fn meant(&mut self, a: Action) -> bool {
        if !self.stage || !self.ends_it(a) {
            return true;
        }
        match self.sure {
            Some((b, t)) if a == b && t.elapsed() < BOUNCE => false,
            Some((b, t)) if a == b && t.elapsed() < AGAIN => {
                self.sure = None;
                true
            }
            _ => {
                self.sure = Some((a, Instant::now()));
                false
            }
        }
    }
    /// The press that waits for a second one.
    pub fn asked_again(&self) -> Option<Action> {
        self.sure.filter(|s| s.1.elapsed() < AGAIN && self.ends_it(s.0)).map(|s| s.0)
    }
    pub fn again_text(&self) -> Option<&'static str> {
        Some(match self.asked_again()? {
            Action::Rtz => self.t("กดอีกครั้งเพื่อกลับต้นเพลง", "Press again to go back to the start"),
            Action::Metronome => self.t("กดอีกครั้งเพื่อหยุดเมโทรนอม", "Press again to stop the metronome"),
            _ if self.metro_on() => self.t("กดอีกครั้งเพื่อเล่นเพลง เมโทรนอมจะหยุด", "Press again to play the song. The metronome will stop"),
            _ => self.t("กดอีกครั้งเพื่อหยุดเพลง", "Press again to stop the song"),
        })
    }
    /// The song that comes after this one by itself or at the next press.
    pub fn next_song(&self) -> Option<usize> {
        let n = self.set.songs.len();
        self.pending.or(match self.song()?.transition {
            Transition::StayInSong => None,
            Transition::CueFirstSong => Some(0),
            _ => Some(self.cur + 1),
        })
        .filter(|i| *i < n && *i != self.cur)
    }
    /// When the picked song comes, once it was told to.
    pub fn going_text(&self) -> Option<&'static str> {
        self.going_to().map(|(_, g)| if g.rush { self.t("ไปเมื่อจบห้องนี้", "Comes after this bar") } else { self.t("ไปเมื่อจบท่อนนี้", "Comes after this section") })
    }
    /// What the key for the picked song does next. The last of them is no key any more.
    pub fn go_words(&self) -> [&'static str; 3] {
        [self.t("ไปเลย", "Go||to the song that was picked"), self.t("จบห้องนี้", "This bar||go to the picked song when this bar is over"), self.t("กำลังไป", "Going||to the picked song")]
    }
    pub fn go_stage(&self) -> usize {
        self.going_to().map_or(0, |g| 1 + g.1.rush as usize)
    }
    pub fn ahead(&self) -> Ahead {
        self.ahead_at(self.elem(), self.now())
    }
    /// The same from any place in the song: a hand may be moving the playhead while the player still waits for it.
    pub fn ahead_at(&self, e: usize, t: f64) -> Ahead {
        let Some(s) = self.song() else { return Ahead::default() };
        let Some(x) = s.sections.get(e) else { return Ahead::default() };
        let sh = &self.audio.sh;
        let (looping, enq) = (sh.looping.load(Relaxed), sh.enq.load(Relaxed));
        let at = x.start + (t - s.section_start(e)).clamp(0.0, x.len());
        // a song nobody has split into sections goes by its own name
        let whole = s.sections.len() < 2;
        let name = |i: usize| s.sections[i].title();
        let over = s.section_start(e) + x.len() >= s.end_point.unwrap_or(f64::INFINITY) - 1e-3;
        let (mut next, mut next_kind, mut again, mut to) = (String::new(), None, false, None);
        if let Some(i) = usize::try_from(enq).ok().filter(|i| *i < s.sections.len()) {
            (next, next_kind, to) = (name(i), Some(s.sections[i].kind), Some(i));
        } else if looping > 0 || x.infinite {
            (next, next_kind, again, to) = (if whole { s.title.clone() } else { name(e) }, Some(x.kind), true, Some(e));
        } else if e + 1 < s.sections.len() && !over {
            (next, next_kind, to) = (name(e + 1), Some(s.sections[e + 1].kind), Some(e + 1));
        }
        let going = self.going_to().zip(u32::try_from(sh.part.load(Relaxed)).ok()).map(|((i, g), cut)| {
            let n = &self.set.songs[i];
            let from = n.start_point.unwrap_or(0.0);
            let at = g.at.unwrap_or(from);
            // from its start it goes by its own name
            let k = n.locate(at + 1e-6).0;
            let (sec, some) = (&n.sections[k], n.sections.len() > 1);
            let part = (some && at > from + 1e-3 && sec.kind != Kind::Blank).then_some(k);
            next = part.map_or(n.title.clone(), |_| format!("{} · {}", sec.title(), n.title));
            (again, to) = (false, None);
            (Over { song: i, at, part, cut: x.start + cut as f64 / self.unit() - s.section_start(e) }, some.then_some(sec.kind))
        });
        let over = going.map(|g| g.0);
        let endless = over.is_none() && enq < 0 && (looping == 2 || x.infinite);
        // the bar being played counts, also what is left of one after a cut, but not the bit of a recording that comes before its first beat
        let mut ones: Vec<f64> = s.beats().iter().filter(|b| b.1 == 0 && b.0 > x.start - 0.05 && b.0 < x.end - 0.05).map(|b| b.0).collect();
        if x.start > 0.05 && ones.first().is_none_or(|b| *b > x.start + 0.05) {
            ones.insert(0, x.start);
        }
        let (gone, left) = ones.split_at(ones.partition_point(|b| *b <= at + 1e-3));
        let left = &left[..over.map_or(left.len(), |o| left.partition_point(|b| *b < o.cut - 0.05))];
        let bars = if over.is_none() && enq >= 0 && sh.hurry.load(Relaxed) { 1 } else { (left.len() as u32 + !gone.is_empty() as u32).max(1) };
        Ahead {
            now: if whole { s.title.clone() } else { name(e) },
            kind: (!whole).then_some(x.kind),
            bars: (!endless).then_some(bars),
            part: ((at - x.start) / x.len().max(0.01)) as f32,
            next,
            next_kind: going.map_or(next_kind.filter(|_| !whole), |g| g.1),
            again,
            to,
            over,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), lang: Lang::En, ..Default::default() }));
        until(&mut a, "ready", |a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
        a
    }
    fn until(a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(2));
            assert!(t.elapsed().as_secs() < 40, "{what}: at {}, {:?}", a.now(), a.ahead());
        }
    }
    #[test]
    fn a_playing_song_stops_at_the_second_press() {
        let mut a = app();
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        a.go_on_stage();
        for stop in [Action::PlayPause, Action::Rtz] {
            a.act(stop);
            // a pedal that bounces is one press
            a.act(stop);
            (0..30).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
            assert!(a.playing() && a.asked_again() == Some(stop) && a.again_text().is_some());
        }
        // the other key in between begins anew, and so does waiting too long
        a.act(Action::PlayPause);
        std::thread::sleep(BOUNCE);
        a.sure = a.sure.map(|s| (s.0, s.1 - AGAIN));
        assert!(a.asked_again().is_none());
        a.act(Action::PlayPause);
        assert!(a.asked_again().is_some());
        std::thread::sleep(BOUNCE + Duration::from_millis(20));
        a.act(Action::PlayPause);
        until(&mut a, "stops", |a| !a.playing());
        // starting takes one press, and so does stopping once unlocked
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        a.leave_stage();
        a.act(Action::PlayPause);
        until(&mut a, "stops", |a| !a.playing());
    }
    #[test]
    fn tapping_the_tempo_is_locked() {
        let mut a = app();
        a.go_on_stage();
        a.act(Action::TapTempo);
        assert!(a.taps.is_empty());
        a.leave_stage();
        a.act(Action::TapTempo);
        assert_eq!(a.taps.len(), 1);
    }
    #[test]
    fn says_what_comes_next_and_when() {
        let mut a = app();
        let s = a.set.songs[0].clone();
        let bar = s.tempos[0].bar_secs();
        let go = |a: &mut App, t: f64| {
            a.seek(t);
            until(a, &format!("at {t}"), |a| (a.now() - t).abs() < 0.01);
        };
        let (t, bars) = (s.section_start(2), (s.sections[2].len() / bar).round() as u32);
        go(&mut a, t);
        let h = a.ahead();
        assert_eq!((h.now, h.bars, h.next, h.again), (s.sections[2].title(), Some(bars), s.sections[3].title(), false));
        // the last bar counts as one until it is over
        go(&mut a, t + bar * (bars as f64 - 0.5));
        assert_eq!(a.ahead().bars, Some(1));
        go(&mut a, t + bar * 1.5);
        assert_eq!(a.ahead().bars, Some(bars - 1));
        assert!((a.ahead().part - 1.5 / bars as f32).abs() < 0.01);
        // a repeat, one without an end, and a section that was asked for
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        a.act(Action::Loop);
        until(&mut a, "loops", |a| a.ahead().again);
        assert!(a.ahead().next == s.sections[2].title() && a.ahead().bars.is_some());
        a.act(Action::Infinite);
        until(&mut a, "endless", |a| a.ahead().bars.is_none());
        a.pick_section(5);
        until(&mut a, "asked for", |a| !a.ahead().again);
        assert!(a.ahead().next == s.sections[5].title() && a.ahead().bars.is_some());
        a.act(Action::PlayPause);
        until(&mut a, "stops", |a| !a.playing());
        // the end of the song, and what follows it. The stop fades out first, and near the end that still leads on
        (0..150).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        go(&mut a, s.map_len() - 0.5);
        assert_eq!(a.ahead().next, "");
        assert_eq!(a.next_song(), Some(1));
        a.set.songs[0].transition = Transition::StayInSong;
        assert_eq!(a.next_song(), None);
        a.set.songs[0].transition = Transition::CueNextSong;
        a.set.songs.truncate(1);
        assert_eq!(a.next_song(), None);
        // a recording that begins a little before its first beat has no bar more for that
        let mut early = s.clone();
        early.id = new_id();
        early.sections = vec![Section::new(Kind::Intro, 0, 0.0, 0.4 + bar * 4.0), Section::new(Kind::Verse, 1, 0.4 + bar * 4.0, 0.4 + bar * 8.0)];
        early.tempos[0].time = 0.4;
        (early.autos, early.midi, early.voice) = (vec![], vec![], vec![]);
        a.set.songs.push(early);
        a.go_song(1);
        until(&mut a, "loaded", |a| a.audio.sh.song.load(Relaxed) == a.set.songs[1].id && a.now() == 0.0);
        for (t, n) in [(0.0, 4), (0.4, 4), (0.4 + bar * 0.9, 4), (0.4 + bar, 3), (0.4 + bar * 3.5, 1), (0.4 + bar * 4.0, 4)] {
            go(&mut a, t);
            assert_eq!(a.ahead().bars, Some(n), "at {t}");
        }
        a.go_song(0);
        a.set.songs.truncate(1);
        // only a click
        a.set.songs.push(Song { title: "Free".into(), ..Song::click_pad() });
        a.go_song(1);
        until(&mut a, "loaded", |a| a.audio.sh.song.load(Relaxed) == a.set.songs[1].id);
        let h = a.ahead();
        assert_eq!((h.now.as_str(), h.kind), ("Free", None));
    }
}
