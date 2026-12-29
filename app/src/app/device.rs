//! The sound device: what happens when it goes away in the middle of a show, and when it comes back.
use super::*;
use crate::sound::audio::NONE;

/// A device that hasn't asked for sound this long has gone, even when nobody said so.
const STILL: Duration = Duration::from_secs(2);
/// The first time takes some longer: wireless ones have to wake up.
const WAKE: Duration = Duration::from_secs(8);
/// The list of devices is made anew every 2 s. Trying another one sooner would go by what was plugged in before.
const AGAIN: Duration = Duration::from_millis(2500);

/// Where the sound belongs, out of what is plugged in: the device the show is on, the chosen one, or the system's own.
fn belongs(home: &Option<String>, chosen: &Option<String>, d: &Devices) -> Option<String> {
    let there = |n: &&String| d.list.iter().any(|x| x.0 == **n);
    home.iter().chain(chosen).find(there).cloned().or(d.default.clone())
}

impl App {
    /// The device the show belongs on, while the sound would come out somewhere else.
    pub fn away(&self) -> Option<&str> {
        self.home.as_deref().filter(|h| *h != self.audio.name)
    }
    pub(super) fn device_check(&mut self) {
        if self.st.device.as_deref() == Some(NONE) {
            return;
        }
        let n = self.audio.sh.pulse.load(Relaxed);
        if n != self.pulse.0 {
            self.pulse = (n, Instant::now());
        }
        let lost = self.audio.failed.load(Relaxed) || self.pulse.1.elapsed() > if n == 0 { WAKE } else { STILL };
        // another one picked in the settings: the show moves there for good
        let chosen = self.opened.0 != self.st.device;
        if chosen {
            (self.home, self.stray) = (None, false);
        }
        let want = belongs(&self.home, &self.st.device, &self.devices.lock().unwrap());
        let other = self.may_move() && want.as_ref().is_some_and(|w| *w != self.audio.name);
        if (lost || other) && (chosen || self.opened.1.elapsed() > AGAIN) {
            let g = Globals { counts: self.voices.counts.clone(), ..self.globals() };
            let a = Audio::open(&want, Arc::new(g), self.midi.tx.clone());
            self.move_to(a, lost && !chosen);
        }
    }
    /// A new default is only followed when nothing sounds, and never on stage.
    fn may_move(&self) -> bool {
        let chosen = self.opened.0 != self.st.device;
        !self.live_now() && (!self.stage || self.away().is_some()) && (chosen || self.home.is_some() || !self.audio.sh.pad_on.load(Relaxed))
    }
    /// Is the sound about to move to this device by itself?
    pub(super) fn goes_to(&self, name: &str) -> bool {
        self.st.device.as_deref() != Some(NONE) && self.may_move() && belongs(&self.home, &self.st.device, &self.devices.lock().unwrap()).as_deref() == Some(name)
    }
    /// Goes on with another device. The song keeps its place; one that was cut off waits at the start of that bar,
    /// so that play pressed on a one is in time. It never starts by itself: by then the band is somewhere else.
    pub(super) fn move_to(&mut self, a: Audio, lost: bool) {
        let (on, now) = (self.playing(), self.now());
        // a song that is only a click or a pad always begins again on beat 1
        let at = self.song().filter(|s| !s.tracks.is_empty() && now > 0.0).map(|s| (s.id, if on { s.bar_before(now) } else { now }));
        // headphones taken out while nothing sounds are nothing to worry about, except on stage
        let matters = on || self.metro_on() || self.stage || self.audio.sh.pad_on.load(Relaxed);
        if lost && matters && !self.audio.name.is_empty() && self.home.is_none() {
            self.home = Some(self.audio.name.clone());
        }
        if on {
            let _ = self.midi.tx.try_send(MidiOut::Stop(Instant::now()));
        }
        let was = self.audio.rate;
        self.audio = a;
        self.opened = (self.st.device.clone(), Instant::now());
        self.pulse = (0, Instant::now());
        self.slot = None;
        self.next = None;
        self.sent_mix = None;
        self.sent_globals = None;
        if self.audio.rate != was {
            self.pcms.clear();
            self.waves.clear();
        }
        self.start_at = at.filter(|a| a.1 > 0.0);
        if self.home.is_none() && lost {
            let m = self.t("อุปกรณ์เสียงหลุด เปลี่ยนไปใช้ตัวอื่นแล้ว", "The sound device is gone. Using another one now");
            self.say(m);
        }
        if self.home.is_none() || self.away().is_some() {
            return;
        }
        // back where it belongs
        self.stray = false;
        let m = match (self.start_at.map(|b| self.spot(b.1)), lost) {
            (Some(at), true) => msg!("เสียงหลุดไปชั่วขณะ กดเล่นต่อได้ จาก {at}", "The sound dropped out for a moment. Press play to go on from {at}", at),
            (Some(at), false) => msg!("อุปกรณ์เสียงกลับมาแล้ว กดเล่นต่อได้ จาก {at}", "The sound device is back. Press play to go on from {at}", at),
            (None, true) => msg!("เสียงหลุดไปชั่วขณะ กดเล่นต่อได้", "The sound dropped out for a moment. Press play to go on"),
            (None, false) => msg!("อุปกรณ์เสียงกลับมาแล้ว กดเล่นต่อได้", "The sound device is back. Press play to go on"),
        };
        self.say(self.tell(m));
        self.home = None;
    }
    /// What to ask before playing while the show's device is away: the click would come out of the computer's speakers.
    pub(super) fn elsewhere(&self) -> Option<String> {
        let home = self.away().filter(|_| !self.stray)?;
        let now = &self.audio.name;
        Some(self.tell(if now.is_empty() {
            msg!("“{home}” หลุดอยู่ และไม่มีอุปกรณ์เสียงอื่น เล่นแบบไม่มีเสียงไหม?", "“{home}” is gone, and there is no other sound device. Play without sound?", home)
        } else {
            msg!("“{home}” หลุดอยู่ ถ้าเล่นตอนนี้ เสียงจะออกที่ “{now}” เล่นเลยไหม?", "“{home}” is gone. The sound would come out of “{now}”. Play anyway?", home, now)
        }))
    }
    /// Stays on screen until the device is back or the person goes on without it.
    pub fn adrift(&self) -> Option<String> {
        let home = self.away().filter(|_| !self.stray)?;
        let at = Some(self.now()).filter(|t| *t > 0.0).map(|t| self.spot(t));
        Some(self.tell(match at {
            Some(at) => msg!("“{home}” หลุด เพลงรออยู่ที่ {at} เสียบกลับแล้วกดเล่นต่อได้", "“{home}” is gone. The song waits at {at}: plug it in and press play", home, at),
            None => msg!("“{home}” หลุด เสียบกลับแล้วใช้ต่อได้เลย", "“{home}” is gone. Plug it in to go on", home),
        }))
    }
    /// The name of the section at a point of the current song, or of the song when it has none.
    pub fn spot(&self, t: f64) -> String {
        let Some(s) = self.song() else { return String::new() };
        match s.sections.get(s.locate(t + 1e-3).0) {
            Some(x) if !s.unnamed() => x.title(),
            _ => s.title.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_show_stays_on_its_device() {
        let d = Devices { list: vec![("Speakers".into(), 2), ("Box".into(), 8), ("TV".into(), 2)], default: Some("TV".into()), read: true };
        let n = |s: &str| Some(s.to_string());
        assert_eq!(belongs(&None, &None, &d), n("TV"));
        assert_eq!(belongs(&None, &n("Box"), &d), n("Box"));
        assert_eq!(belongs(&n("Speakers"), &None, &d), n("Speakers"), "a screen that was just plugged in doesn't take it over");
        assert_eq!(belongs(&n("gone"), &n("Box"), &d), n("Box"));
        assert_eq!(belongs(&n("gone"), &n("gone too"), &d), n("TV"));
        assert_eq!(belongs(&None, &None, &Devices::default()), None);
    }
    fn until(a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(2));
            assert!(t.elapsed().as_secs() < 40, "{what}");
        }
    }
    /// A device without sound that goes by a name.
    fn device(a: &App, name: &str, rate: u32) -> Audio {
        let mut x = Audio::open(&Some(NONE.into()), Arc::new(blank_globals(&a.st)), a.midi.tx.clone());
        (x.name, x.rate) = (name.into(), rate);
        x
    }
    #[test]
    fn a_lost_device_leaves_the_song_where_it_was() {
        let mut a = App::new(true, Some(Settings { device: Some(NONE.into()), lang: Lang::En, ..Default::default() }));
        let ready = |a: &App| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none();
        until(&mut a, "ready", ready);
        a.audio.name = "Box".into();
        a.pending = None;
        // the middle of a bar in the third section
        let s = a.set.songs[0].clone();
        let (bar, start) = (s.tempos[0].bar_secs(), s.section_start(2));
        a.seek(start + bar * 1.4);
        until(&mut a, "there", |a| a.now() > start + bar * 1.3);
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing() && a.now() > start + bar * 1.5);

        // it goes, and only the computer's own speakers are left, at another sample rate
        let to = device(&a, "Speakers", 44100);
        a.move_to(to, true);
        until(&mut a, "prepared again", ready);
        until(&mut a, "in its place", |a| a.now() > 0.0);
        let near = |a: &App| (a.now() - start - bar).abs() < 0.01;
        assert!(near(&a) && !a.playing(), "waits at the bar it was in: {} not {}", a.now(), start + bar);
        assert_eq!((a.away(), a.spot(a.now())), (Some("Box"), s.sections[2].title()));

        // play asks first, instead of sending the click out of the speakers
        a.act(Action::PlayPause);
        (0..20).for_each(|_| { a.tick(); std::thread::sleep(Duration::from_millis(2)) });
        assert!(!a.playing() && a.confirm.as_ref().is_some_and(|c| c.1 == Confirm::PlayHere && c.0.contains("Box") && c.0.contains("Speakers")));
        assert!(a.adrift().is_some_and(|t| t.contains("Box") && t.contains(&s.sections[2].title())));
        a.confirm = None;

        // plugged in again: the song goes on from there without a question
        let to = device(&a, "Box", 48000);
        a.move_to(to, false);
        until(&mut a, "prepared again", ready);
        assert!(a.away().is_none() && a.adrift().is_none() && a.home.is_none() && a.toast.as_ref().is_some_and(|t| t.0.contains(&s.sections[2].title())));
        until(&mut a, "in its place", |a| a.now() > 0.0);
        assert!(near(&a) && !a.playing());
        a.act(Action::PlayPause);
        until(&mut a, "goes on", |a| a.playing() && a.now() > start + bar * 1.1);
        assert!(a.confirm.is_none());

        // or the person says yes to the speakers
        let to = device(&a, "Speakers", 48000);
        a.move_to(to, true);
        until(&mut a, "in its place", |a| a.now() > 0.0);
        a.act(Action::PlayPause);
        let c = a.confirm.take().unwrap().1;
        a.confirmed(c);
        until(&mut a, "plays there", |a| a.playing());
        assert!(a.away() == Some("Box") && a.adrift().is_none(), "and still goes back between songs");
        a.act(Action::PlayPause);
        until(&mut a, "stops", |a| !a.playing());

        // taken out while nothing sounds: only on stage is that anything to stop for
        for stage in [false, true] {
            (a.home, a.stray, a.stage) = (None, false, stage);
            a.audio.name = "Box".into();
            let to = device(&a, "Speakers", 48000);
            a.move_to(to, true);
            assert_eq!((a.away().is_some(), a.adrift().is_some()), (stage, stage));
        }
    }
}
