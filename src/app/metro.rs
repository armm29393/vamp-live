//! The metronome: a click at once, without a song. It is heard where the click of a song is, so in the band's ears only,
//! and for a rehearsal without those, on the music's outputs as well.
use super::*;
use crate::app::check::comes_out;

/// What the player was last told: a metronome that runs follows every change.
#[derive(Clone, PartialEq)]
pub struct Told {
    set: Metro,
    sound: usize,
    rate: u32,
    boost: f32,
    gain: f32,
    outs: u64,
}
/// More taps than this and the first ones no longer count, so a new tempo is found soon.
const TAPS: usize = 8;

fn bits(r: std::ops::Range<u16>) -> u64 {
    r.filter(|c| *c < 64).fold(0, |a, c| a | 1 << c)
}

impl App {
    pub fn metro_on(&self) -> bool {
        self.audio.sh.metro.load(Relaxed)
    }
    /// Something the band plays to is running, a song or the metronome.
    pub fn live_now(&self) -> bool {
        self.playing() || self.metro_on()
    }
    /// Whether quitting would cut off something that is heard: what `live_now` counts, and a pad that sounds.
    pub fn heard_now(&self) -> bool {
        self.live_now() || self.audio.sh.pad_on.load(Relaxed)
    }
    /// Starts it, or stops it. Never into a song that plays.
    pub(super) fn metronome(&mut self) {
        if self.metro_on() {
            return self.audio.send(Cmd::MetroOff);
        }
        if self.playing() {
            let m = self.t("เพลงกำลังเล่นอยู่ หยุดเพลงก่อนจึงจะเปิดเมโทรนอมได้", "A song is playing. Stop it to start the metronome");
            return self.say(m);
        }
        if let Some(m) = self.elsewhere() {
            self.confirm = Some((m, Confirm::MetroHere));
            // the question is asked in the metronome's window when that is open
            self.metro_front = self.metro_win;
            return;
        }
        self.metro_win = true;
        let t = self.metro_told();
        let m = self.rt_metro(&t);
        self.told = Some(t);
        self.audio.send(Cmd::Metro(m));
    }
    /// Closes its window. It never goes on unseen, and on stage it takes the same second press to stop it.
    pub fn close_metro(&mut self) {
        if self.metro_on() {
            self.act(Action::Metronome);
        }
        self.metro_win = self.asked_again() == Some(Action::Metronome);
    }
    pub fn metro_tap(&mut self) {
        let Some(gap) = tapped(&mut self.metro_taps) else { return };
        if self.metro_taps.len() > TAPS {
            self.metro_taps.remove(0);
        }
        // in eighth-note time every tap is an eighth
        let quarter = if self.st.metro.den == 8 { gap * 2.0 } else { gap };
        self.st.metro.bpm = (60.0 / quarter).round();
        self.st.metro.tidy();
    }
    /// The outputs a song's click comes out of.
    pub fn click_outs(&self) -> std::ops::Range<u16> {
        if self.splits() { 0..1 } else { comes_out(self.st.routes[B_CLICK], self.audio.ch) }
    }
    /// The outputs the audience hears: those of every bus with music in this setlist, or of all of them without songs.
    fn music_outs(&self) -> u64 {
        if self.splits() {
            return 1 << 1;
        }
        let used = self.music_buses();
        let any = used.iter().any(|u| *u);
        (0..NBUS).filter(|b| if any { used[*b] } else { !matches!(*b, B_CLICK | B_GUIDE | B_REF) }).fold(0, |a, b| a | bits(comes_out(self.st.routes[b], self.audio.ch)))
    }
    /// The click has no output of its own, so whoever hears the music hears it too.
    pub fn click_leaks(&self) -> bool {
        bits(self.click_outs()) & self.music_outs() != 0
    }
    /// For everyone, where that was asked for. On stage it is always the band alone.
    pub fn metro_for_all(&self) -> bool {
        self.metro_all && !self.stage
    }
    /// Its own click sound, whatever the songs have.
    pub fn metro_sound(&self) -> usize {
        self.st.metro_sound.unwrap_or(self.st.click_sound)
    }
    fn metro_told(&self) -> Told {
        let b = self.bus_mix(B_CLICK);
        Told {
            set: self.st.metro,
            sound: self.metro_sound(),
            rate: self.audio.rate,
            boost: 10f32.powf(self.st.click_gain / 20.0),
            // as loud as the click of a song would be, which goes past the master
            gain: if b.mute { 0.0 } else { self.st.metro.vol * b.vol },
            outs: bits(self.click_outs()) | if self.metro_for_all() { self.music_outs() } else { 0 },
        }
    }
    fn rt_metro(&mut self, t: &Told) -> Arc<RtMetro> {
        if self.metro_clicks.as_ref().is_none_or(|c| c.0 != (t.sound, t.rate)) {
            self.metro_clicks = Some(((t.sound, t.rate), self.clicks(t.sound)));
        }
        let c = self.metro_clicks.as_ref().map(|c| c.1.clone()).unwrap_or_default();
        Arc::new(RtMetro::new(&t.set, t.rate, c, t.boost, t.gain, t.outs))
    }
    pub(super) fn sync_metro(&mut self) {
        if !self.metro_on() {
            return;
        }
        let t = self.metro_told();
        if self.told.as_ref() != Some(&t) {
            let m = self.rt_metro(&t);
            self.audio.send(Cmd::MetroTo(m));
            self.told = Some(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(ch: u16) -> App {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), lang: Lang::En, ..Default::default() }));
        a.audio.ch = ch;
        until(&mut a, "ready", |a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
        a
    }
    fn until(a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(2));
            assert!(t.elapsed().as_secs() < 40, "{what}");
        }
    }
    /// Chosen in its window it is the metronome's alone, and the other way round.
    #[test]
    fn its_sound_is_its_own() {
        let mut a = app(2);
        a.metronome();
        until(&mut a, "runs", |a| a.metro_on());
        let heard = |a: &App| a.metro_clicks.as_ref().map(|c| c.0 .0);
        assert_eq!(heard(&a), Some(METRONOME));
        a.st.metro_sound = Some(2);
        a.tick();
        assert_eq!((heard(&a), a.st.click_sound), (Some(2), METRONOME));
        a.st.click_sound = CLASSIC;
        a.tick();
        assert_eq!(heard(&a), Some(2), "the songs' sound is not its business");
        // a preset is a tempo and a bar
        a.save_metro();
        a.st.metro_sound = Some(5);
        a.st.metro = a.st.metros[0].1;
        a.tick();
        assert_eq!(heard(&a), Some(5));
        // settings from before: it sounds as it did, and is on its own from then on
        let mut j = serde_json::to_value(&a.st).unwrap();
        assert_eq!(tidy(serde_json::from_value(j.clone()).unwrap()).metro_sound, Some(5));
        j["metro_sound"] = 99.into();
        assert_eq!(tidy(serde_json::from_value(j.clone()).unwrap()).metro_sound, Some(CLASSIC));
        j.as_object_mut().unwrap().remove("metro_sound");
        assert_eq!(tidy(serde_json::from_value(j).unwrap()).metro_sound, Some(CLASSIC));
        assert!(Settings::default().metro_sound.is_some(), "without a file as well");
    }
    fn outs(a: &App) -> u64 {
        a.metro_told().outs
    }
    #[test]
    fn only_the_band_hears_the_metronome() {
        let mut a = app(2);
        a.st.auto_pan = true;
        assert!(outs(&a) == 0b01 && !a.click_leaks(), "left alone, like the click");
        let loud = a.metro_told().gain;
        a.set_value(Target::Master, 0.0);
        assert!(loud > 0.0 && a.metro_told().gain == loud, "the master is for the audience");
        a.set_value(Target::Master, 1.0);
        a.metro_all = true;
        assert_eq!(outs(&a), 0b11);
        a.go_on_stage();
        assert!(outs(&a) == 0b01 && !a.metro_all, "a rehearsal's choice doesn't reach the stage");
        a.leave_stage();
        assert_eq!(outs(&a), 0b01);
        // sharing its output with the music is said, not hidden
        a.st.auto_pan = false;
        assert!(outs(&a) == 0b11 && a.click_leaks());
        // a bigger interface: the click on 3-4, or on 3 alone
        a.audio.ch = 8;
        a.st.routes[B_CLICK] = Route { ch: 2, stereo: true };
        assert!(outs(&a) == 0b1100 && !a.click_leaks());
        a.st.routes[B_CLICK] = Route { ch: 2, stereo: false };
        a.metro_all = true;
        assert_eq!(outs(&a), 0b0111);
        // no songs at all
        a.set.songs.clear();
        assert!(outs(&a) == 0b0111 && !a.click_leaks());
    }
    #[test]
    fn the_metronome_and_a_song_take_turns() {
        let mut a = app(2);
        a.act(Action::Metronome);
        until(&mut a, "runs", |a| a.metro_on());
        assert!(a.metro_win && a.live_now() && !a.playing());
        // what is changed while it runs is heard
        (a.st.metro.bpm, a.st.metro.num) = (91.0, 3);
        a.tick();
        assert!(a.told.as_ref().is_some_and(|t| t.set.bpm == 91.0 && t.set.num == 3));
        a.act(Action::PlayPause);
        until(&mut a, "the song took over", |a| a.playing() && !a.metro_on());
        a.act(Action::Metronome);
        (0..30).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        assert!(!a.metro_on() && a.playing() && a.toast.is_some(), "never into a song");
        a.act(Action::PlayPause);
        until(&mut a, "stops", |a| !a.playing());
        // without a setlist as well
        a.set.songs.clear();
        a.act(Action::Metronome);
        until(&mut a, "runs alone", |a| a.metro_on());
        a.st.metro.bpm = 140.0;
        a.tick();
        assert!(a.told.as_ref().is_some_and(|t| t.set.bpm == 140.0));
        a.close_metro();
        until(&mut a, "ends with its window", |a| !a.metro_on() && !a.metro_win);
    }
    #[test]
    fn on_stage_the_metronome_ends_at_the_second_press() {
        let mut a = app(2);
        a.go_on_stage();
        a.act(Action::Metronome);
        until(&mut a, "runs", |a| a.metro_on());
        a.close_metro();
        (0..30).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        assert!(a.metro_on() && a.metro_win && a.again_text().is_some());
        std::thread::sleep(Duration::from_millis(500));
        a.close_metro();
        until(&mut a, "ends", |a| !a.metro_on());
        assert!(!a.metro_win);
        // a song as well takes the second press while it runs
        a.act(Action::Metronome);
        until(&mut a, "runs again", |a| a.metro_on());
        a.act(Action::PlayPause);
        (0..30).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        assert!(a.metro_on() && !a.playing());
        std::thread::sleep(Duration::from_millis(500));
        a.act(Action::PlayPause);
        until(&mut a, "the song plays", |a| a.playing() && !a.metro_on());
    }
    #[test]
    fn a_lost_device_ends_the_metronome_for_good() {
        let mut a = app(2);
        a.audio.name = "Interface".into();
        a.act(Action::Metronome);
        until(&mut a, "runs", |a| a.metro_on());
        let mut other = Audio::open(&Some("-".into()), Arc::new(a.globals()), a.midi.tx.clone());
        other.name = "Computer".into();
        a.move_to(other, true);
        (0..30).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        assert!(!a.metro_on() && a.home.as_deref() == Some("Interface"));
        a.act(Action::Metronome);
        assert!(matches!(a.confirm, Some((_, Confirm::MetroHere))), "it asks before it comes out of the computer");
    }
    #[test]
    fn tapping_sets_the_metronome() {
        let mut a = app(2);
        a.metro_win = true;
        let tap = |a: &mut App, gap: f64, n: usize| {
            for _ in 0..n {
                a.metro_taps.iter_mut().for_each(|t| *t -= Duration::from_secs_f64(gap));
                a.act(Action::TapTempo);
            }
        };
        tap(&mut a, 0.6, 5);
        assert!((a.st.metro.bpm - 100.0).abs() <= 1.0 && a.taps.is_empty(), "{}", a.st.metro.bpm);
        // a new speed takes over within a few taps, and nobody taps outside of what it can play
        tap(&mut a, 0.4, 9);
        assert!((a.st.metro.bpm - 150.0).abs() <= 1.0, "{}", a.st.metro.bpm);
        tap(&mut a, 0.05, 9);
        assert_eq!(a.st.metro.bpm, METRO_BPM.1);
        (a.st.metro.num, a.st.metro.den) = (6, 8);
        a.metro_taps.clear();
        tap(&mut a, 0.25, 5);
        assert!((a.st.metro.bpm - 120.0).abs() <= 1.0, "every tap is an eighth: {}", a.st.metro.bpm);
    }
}
