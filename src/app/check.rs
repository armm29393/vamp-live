//! What to look at before a show: files, sound device, outputs, levels, MIDI and power.
use super::*;
use crate::sound::audio::NONE;

/// How bad something is, worst first. `Bad` and `Look` show on the key of the main screen until they are dealt with.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Weight {
    /// the show goes wrong with it
    Bad,
    /// likely not meant that way
    Look,
    /// fine if it was meant
    Note,
    Good,
}
/// A way out that is one press away.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mend {
    Split,
    Outputs,
    Midi,
    MidiOn,
    NoSolo,
    ClickOn,
    /// the click that came with a song
    OwnClick,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub weight: Weight,
    pub text: String,
    /// names and reasons, in smaller type
    pub more: String,
    pub mend: Option<Mend>,
}
/// The channels of the device a route really comes out of, by the player's own rule.
pub(super) fn comes_out(r: Route, ch: u16) -> std::ops::Range<u16> {
    let c = if r.ch < ch { r.ch } else { 0 };
    c..c + if r.stereo && c + 1 < ch { 2 } else { 1 }
}
fn names<'a>(l: impl Iterator<Item = &'a str>) -> String {
    let l: Vec<_> = l.collect();
    let more = if l.len() > 4 { format!(" +{}", l.len() - 4) } else { String::new() };
    l[..l.len().min(4)].join(", ") + &more
}

impl App {
    /// Everything worth knowing before the first song, worst first.
    pub fn findings(&self) -> Vec<Found> {
        let mut l = vec![];
        let mut add = |weight, text: String, more: String, mend| l.push(Found { weight, text, more, mend });
        self.check_songs(&mut add);
        self.check_sound(&mut add);
        self.check_levels(&mut add);
        self.check_rest(&mut add);
        l.sort_by_key(|f| f.weight);
        l
    }
    /// Keeps `found` fresh for the key on the main screen and the window behind it, so that both say the same.
    pub(super) fn look_over(&mut self) {
        // neither is there on stage
        if self.stage || self.found.1.is_some_and(|t| t.elapsed() < Duration::from_millis(if self.check_win { 50 } else { 500 })) {
            return;
        }
        self.found = (self.findings(), Some(Instant::now()));
    }
    /// The worst of what was found. What is fine if it was meant doesn't count.
    pub fn verdict(&self) -> Weight {
        self.found.0.iter().map(|f| f.weight).min().filter(|w| *w < Weight::Note).unwrap_or(Weight::Good)
    }
    fn check_songs(&self, add: &mut impl FnMut(Weight, String, String, Option<Mend>)) {
        let songs = &self.set.songs;
        if songs.is_empty() {
            return add(Weight::Bad, self.t("เซ็ตลิสต์นี้ยังไม่มีเพลง", "This setlist has no songs").into(), String::new(), None);
        }
        let mut waits = vec![];
        let mut fine = true;
        for s in songs {
            let (have, of, _) = self.load_state(s);
            let bad: Vec<_> = s.tracks.iter().zip(self.wants(s)).filter(|(_, w)| self.failed.contains_key(w)).map(|(t, _)| t.name.as_str()).collect();
            if !bad.is_empty() {
                fine = false;
                add(Weight::Bad, self.tell(msg!("“{song}” มีไฟล์ที่เปิดไม่ได้ {n}", "“{song}” has {n} file that won't open" | "“{song}” has {n} files that won't open"; n = bad.len(), song = s.title)), names(bad.into_iter()), None);
            } else if have < of {
                waits.push(s.title.as_str());
            }
        }
        if !waits.is_empty() {
            add(Weight::Look, self.t("ยังเตรียมเสียงไม่เสร็จ รอสักครู่", "Some songs are still getting ready").into(), names(waits.into_iter()), None);
        } else if self.due().is_some() {
            add(Weight::Look, self.t("กำลังเตรียมเสียงไกด์และแพด รอสักครู่", "The guide and the pads are still getting ready").into(), String::new(), None);
        } else if fine {
            add(Weight::Good, self.tell(msg!("ไฟล์เสียงพร้อมครบ {n} เพลง", "All audio is ready: {n} song" | "All audio is ready: {n} songs"; n = songs.len())), String::new(), None);
        }
        let quiet: Vec<_> = songs.iter().filter(|s| !s.has_click()).map(|s| s.title.as_str()).collect();
        if !quiet.is_empty() {
            add(Weight::Look, self.t("เพลงที่ไม่มีคลิก", "Songs without a click").into(), names(quiet.into_iter()), None);
        }
    }
    fn check_sound(&self, add: &mut impl FnMut(Weight, String, String, Option<Mend>)) {
        let (ch, name) = (self.audio.ch, &self.audio.name);
        if name.is_empty() {
            return add(Weight::Bad, self.t("ไม่มีอุปกรณ์เสียง จะไม่มีเสียงออกเลย", "No sound device: nothing will be heard").into(), String::new(), Some(Mend::Outputs));
        }
        let what = format!("{} · {} Hz", self.tell(msg!("{n} ช่อง", "{n} output" | "{n} outputs"; n = ch as usize)), self.audio.rate);
        let wanted = self.away().or(self.st.device.as_deref().filter(|d| d != name && *d != NONE));
        // the computer's own speakers, going by the names macOS gives them
        let own = ["MacBook", "iMac", "Mac mini", "Mac Studio", "Built-in"].iter().any(|n| name.contains(n));
        if let Some(w) = wanted {
            add(Weight::Bad, self.tell(msg!("ไม่พบ “{wanted}” ตอนนี้เสียงออกที่ “{name}”", "“{wanted}” is missing. The sound comes out of “{name}”", wanted = w, name)), what, Some(Mend::Outputs));
        } else if own {
            add(Weight::Look, self.tell(msg!("เสียงออกที่ลำโพงของเครื่อง “{name}”", "The sound comes out of the computer: “{name}”", name)), self.t("ถ้าจะต่อเข้ามิกเซอร์ ให้เสียบสายก่อน แล้วดูว่าชื่อตรงนี้เปลี่ยน", "Plug in the cable to the desk and see this name change").into(), Some(Mend::Outputs));
        } else {
            add(Weight::Good, self.tell(msg!("เสียงออกที่ “{name}”", "The sound comes out of “{name}”", name)), what, None);
        }

        // who shares an output with the click
        let split = self.splits();
        let songs = &self.set.songs;
        let click = songs.iter().any(|s| s.has_click());
        let guide = songs.iter().any(|s| s.voice_guide || !s.voice.is_empty() || s.tracks.iter().any(|t| t.bus == B_GUIDE));
        let music = self.music_buses();
        let gone: Vec<_> = (0..NBUS).filter(|b| (music[*b] || (*b == B_CLICK && click) || (*b == B_GUIDE && guide)) && self.st.routes[*b].ch >= ch && !split).collect();
        if !gone.is_empty() {
            let m = self.tell(msg!("อุปกรณ์นี้มีแค่ {n} ช่อง บัสที่ตั้งไว้เกินนั้นจะไปออกช่อง 1-2", "This device has only {n} output. Buses set beyond that come out of 1-2" | "This device has only {n} outputs. Buses set beyond that come out of 1-2"; n = ch as usize));
            add(Weight::Bad, m, names(gone.iter().map(|b| self.st.bus_names[*b].as_str())), Some(Mend::Outputs));
        }
        if !click && !guide {
            return;
        }
        let out = |b: usize| comes_out(self.st.routes[b], ch);
        let meets = |b: usize| (0..NBUS).any(|m| music[m] && out(m).start < out(b).end && out(b).start < out(m).end);
        if split {
            add(Weight::Good, self.t("คลิกกับไกด์ออกซ้าย ดนตรีออกขวา", "Click and guide go left, music goes right").into(), String::new(), None);
        } else if let Some(b) = [(B_CLICK, click), (B_GUIDE, guide)].iter().find(|b| b.1 && meets(b.0)).map(|b| b.0) {
            let o = out(b);
            let o = if o.len() == 2 { format!("{}-{}", o.start + 1, o.end) } else { format!("{}", o.start + 1) };
            let m = self.tell(if b == B_CLICK { msg!("คลิกออกช่องเดียวกับดนตรี (ช่อง {out})", "The click shares output {out} with the music", out = o) } else { msg!("เสียงไกด์ออกช่องเดียวกับดนตรี (ช่อง {out})", "The voice guide shares output {out} with the music", out = o) });
            let why = self.t("ถ้าช่องนี้ต่อเข้าลำโพงใหญ่ คนดูจะได้ยินคลิกด้วย", "If this goes to the main speakers, the audience hears it too");
            add(Weight::Look, m, why.into(), Some(if ch == 2 { Mend::Split } else { Mend::Outputs }));
        } else {
            add(Weight::Good, self.t("คลิกกับไกด์แยกช่องกับดนตรีแล้ว", "Click and guide have outputs of their own").into(), String::new(), None);
        }
    }
    /// Click and guide on the left, music on the right: only with two outputs.
    pub(super) fn splits(&self) -> bool {
        self.st.auto_pan && self.audio.ch == 2
    }
    /// The buses the songs of this setlist send music to.
    pub(super) fn music_buses(&self) -> [bool; NBUS] {
        let mut music = [false; NBUS];
        for s in &self.set.songs {
            s.tracks.iter().for_each(|t| music[t.bus.min(NBUS - 1)] = true);
            music[B_PAD] |= s.pad_on;
        }
        (music[B_CLICK], music[B_GUIDE]) = (false, false);
        music
    }
    fn check_levels(&self, add: &mut impl FnMut(Weight, String, String, Option<Mend>)) {
        let songs = &self.set.songs;
        // the master and the buses are kept either per song or for all of them
        let down = if self.st.song_master { songs.iter().filter(|s| s.master < 0.01).map(|s| s.title.as_str()).collect() } else if self.st.master < 0.01 { vec![""] } else { vec![] };
        if !down.is_empty() {
            add(Weight::Bad, self.t("เฟดเดอร์รวมอยู่ที่ 0 จะไม่ได้ยินดนตรี", "The master fader is at 0: the music won't be heard").into(), names(down.into_iter().filter(|n| !n.is_empty())), None);
        }
        let (mut solo, mut mute, mut click, mut own) = (vec![], vec![], vec![], false);
        let shared = [("", &self.st.buses)];
        let per: Vec<(&str, &Vec<BusMix>)> = if self.st.song_buses { songs.iter().map(|s| (s.title.as_str(), &s.buses)).collect() } else { shared.to_vec() };
        let at = |song: &str, n: &str| if song.is_empty() { n.to_string() } else { format!("{song}: {n}") };
        for (song, buses) in per {
            for (b, m) in buses.iter().enumerate().take(NBUS) {
                let used = songs.iter().filter(|s| song.is_empty() || s.title == song).any(|s| match b {
                    B_CLICK => s.has_click(),
                    B_GUIDE => s.voice_guide || !s.voice.is_empty() || s.tracks.iter().any(|t| t.bus == b),
                    B_PAD => s.pad_on,
                    _ => s.tracks.iter().any(|t| t.bus == b),
                });
                // it is out of sight while the mixer shows tracks
                let n = at(song, &self.tell(msg!("{name} (บัส)", "{name} (bus)", name = self.st.bus_names[b])));
                if m.solo {
                    solo.push(n.clone());
                }
                if used && (m.mute || m.vol < 0.01) {
                    if b == B_CLICK { click.push(n) } else { mute.push(n) }
                }
            }
        }
        for s in songs {
            solo.extend(s.tracks.iter().filter(|t| t.mix().2).map(|t| at(&s.title, &t.name)));
            mute.extend(s.tracks.iter().filter(|t| t.mix().1 && t.bus != B_CLICK).map(|t| at(&s.title, &t.name)));
            // a recorded click that is off is fine as long as the app's own takes its place, and that has a beat left to be heard
            if s.has_click() && !(s.click && !s.click_silent()) && s.brought(B_CLICK) != Some(true) {
                click.push(at(&s.title, "Click"));
                own |= s.brought(B_CLICK).is_some();
            }
        }
        let list = |l: &[String]| names(l.iter().map(|x| x.as_str()));
        if !solo.is_empty() {
            add(Weight::Bad, self.t("เปิดโซโล่ค้างไว้ แทร็กอื่นจะเงียบ", "Solo is still on: everything else is silent").into(), list(&solo), Some(Mend::NoSolo));
        }
        if !click.is_empty() {
            let bus = self.bus_mix(B_CLICK);
            add(Weight::Bad, self.t("คลิกถูกปิดเสียงอยู่", "The click is off").into(), list(&click), if bus.mute && bus.vol >= 0.01 { Some(Mend::ClickOn) } else { own.then_some(Mend::OwnClick) });
        }
        if !mute.is_empty() {
            add(Weight::Note, self.t("แทร็กที่ปิดเสียงไว้ ถ้าตั้งใจก็ไม่ต้องทำอะไร", "Muted tracks. Nothing to do if that was meant").into(), list(&mute), None);
        }
    }
    fn check_rest(&self, add: &mut impl FnMut(Weight, String, String, Option<Mend>)) {
        let cues: Vec<_> = self.set.songs.iter().flat_map(|s| s.midi.iter().map(|c| c.bus)).collect();
        if !cues.is_empty() {
            let there = self.midi.ports.lock().unwrap().outs.clone();
            let gone: Vec<_> = self.st.midi_buses.iter().enumerate().filter(|(i, b)| b.2 && cues.contains(i) && !b.0.is_empty() && !there.contains(&b.0)).map(|(_, b)| b.0.clone()).collect();
            if !self.st.midi_out {
                add(Weight::Look, self.t("เพลงมีคิว MIDI แต่ปิดการส่ง MIDI ไว้", "There are MIDI cues, but sending MIDI is switched off").into(), String::new(), Some(Mend::Midi));
            } else if self.st.midi_mute {
                add(Weight::Look, self.t("เพลงมีคิว MIDI แต่กด “ปิด MIDI” ค้างไว้", "There are MIDI cues, but MIDI is muted").into(), String::new(), Some(Mend::MidiOn));
            } else if !gone.is_empty() {
                add(Weight::Bad, self.t("ไม่พบอุปกรณ์ MIDI ที่ตั้งไว้", "A MIDI device is missing").into(), names(gone.iter().map(|x| x.as_str())), Some(Mend::Midi));
            } else {
                add(Weight::Good, self.t("MIDI พร้อมส่ง", "MIDI is ready").into(), String::new(), None);
            }
        }
        if self.unsaved() {
            add(Weight::Look, self.t("สิ่งที่แก้ล่าสุดยังบันทึกไม่ได้ ดูว่าดิสก์เต็มหรือไม่", "The latest changes couldn't be saved. Is the disk full?").into(), String::new(), None);
        }
        match self.power.0 {
            Some((true, n)) => add(Weight::Look, self.tell(msg!("ใช้แบตเตอรี่อยู่ เหลือ {n}%", "Running on the battery: {n}%", n)), self.t("เสียบสายชาร์จไว้ตลอดงาน", "Keep the charger plugged in for the show").into(), None),
            Some((false, n)) => add(Weight::Good, self.tell(msg!("เสียบสายชาร์จแล้ว แบต {n}%", "Plugged in, battery {n}%", n)), String::new(), None),
            None => {}
        }
    }
    pub fn mend(&mut self, m: Mend) {
        match m {
            Mend::Split => self.st.auto_pan = true,
            Mend::Outputs | Mend::Midi => (self.settings_win, self.tab, self.check_win) = (true, if m == Mend::Midi { Tab::Midi } else { Tab::Outputs }, false),
            Mend::MidiOn => self.st.midi_mute = false,
            Mend::ClickOn => {
                if let Some(b) = self.bus_mix_mut(B_CLICK) {
                    b.mute = false;
                }
            }
            Mend::OwnClick => self.set.songs.iter_mut().filter(|s| !s.click || s.click_silent()).for_each(|s| s.let_in(B_CLICK, true)),
            Mend::NoSolo => {
                self.st.buses.iter_mut().for_each(|b| b.solo = false);
                for s in &mut self.set.songs {
                    s.buses.iter_mut().for_each(|b| b.solo = false);
                    s.tracks.iter_mut().for_each(|t| t.solo = false);
                }
            }
        }
    }
    /// Asks now and then how the battery is, more often while the check is on screen.
    pub(super) fn ask_power(&mut self) {
        let every = Duration::from_secs(if self.check_win { 5 } else { 15 });
        if self.quiet || self.stage || self.power.1.is_some_and(|t| t.elapsed() < every) {
            return;
        }
        self.power.1 = Some(Instant::now());
        self.work("power", 0, || Done::Power(crate::system::power::battery()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), lang: Lang::En, ..Default::default() }));
        let t = Instant::now();
        while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 40);
        }
        (a.audio.name, a.audio.ch, a.st.device) = ("Box".into(), 2, None);
        a
    }
    fn has(a: &App, w: Weight, what: &str) -> Option<Found> {
        a.findings().into_iter().find(|f| f.weight == w && f.text.contains(what))
    }
    #[test]
    fn finds_what_would_go_wrong_and_mends_it() {
        let mut a = app();
        assert!(a.findings().iter().all(|f| f.weight != Weight::Bad), "{:?}", a.findings());
        assert!(has(&a, Weight::Good, "All audio is ready: 3").is_some() && has(&a, Weight::Good, "Box").is_some());

        // click and music on the same pair, then on ears of their own
        let f = has(&a, Weight::Look, "The click shares output 1-2").unwrap();
        a.mend(f.mend.unwrap());
        assert!(a.st.auto_pan && has(&a, Weight::Look, "shares").is_none() && has(&a, Weight::Good, "go left").is_some());
        a.st.auto_pan = false;
        a.audio.ch = 4;
        for b in [B_CLICK, B_GUIDE] {
            a.st.routes[b] = Route { ch: 2, stereo: true };
        }
        assert!(has(&a, Weight::Good, "outputs of their own").is_some());
        // the guide alone in the way
        a.st.routes[B_GUIDE] = Route { ch: 1, stereo: false };
        assert_eq!(has(&a, Weight::Look, "The voice guide shares output 2 ").unwrap().mend, Some(Mend::Outputs));
        // another device with fewer outputs sends the click to where the music is
        a.audio.ch = 2;
        assert!(has(&a, Weight::Bad, "only 2 outputs").unwrap().more.contains("Click"));
        a.st.routes = Settings::default().routes;

        // a solo that was forgotten, in a song that isn't open
        a.set.songs[2].tracks[1].solo = true;
        let f = has(&a, Weight::Bad, "Solo").unwrap();
        assert!(f.more.contains(&a.set.songs[2].title) && a.findings()[0].weight == Weight::Bad, "worst first");
        a.mend(f.mend.unwrap());
        assert!(has(&a, Weight::Bad, "Solo").is_none());

        a.act(Action::MuteClick);
        let f = has(&a, Weight::Bad, "The click is off").unwrap();
        a.mend(f.mend.unwrap());
        assert!(has(&a, Weight::Bad, "The click").is_none());
        // kind by kind: one that is left is enough, in the song's own meter
        let i = 0;
        assert!(a.set.songs[i].tempos[0].den == 4 && a.set.songs[i].click);
        a.set.songs[i].click_off = [true, false, false, false];
        assert!(has(&a, Weight::Bad, "The click").is_none());
        a.set.songs[i].click_off[1] = true;
        assert!(has(&a, Weight::Bad, "The click is off").is_some_and(|f| f.more.contains(&a.set.songs[i].title) && f.mend.is_none()));
        a.set.songs[i].click_off = [false; 4];
        a.set.songs[i].click_off_8 = [true; 4];
        assert!(has(&a, Weight::Bad, "The click").is_none(), "no part of it is in such a meter");
        a.set.songs[i].click_off_8 = [false; 4];
        a.set.songs[0].tracks[0].mute = true;
        assert!(has(&a, Weight::Note, "Muted").unwrap().more.contains(&a.set.songs[0].tracks[0].name));
        a.act(Action::BusMute(a.set.songs[0].tracks[0].bus as u8));
        assert!(has(&a, Weight::Note, "Muted").unwrap().more.contains("(bus)"));
        a.set_value(Target::Master, 0.0);
        assert!(has(&a, Weight::Bad, "master").is_some());
        a.set_value(Target::Master, 1.0);

        // files, device, MIDI, power
        let w = a.wants(&a.set.songs[1])[0].clone();
        a.failed.insert(w, Msg::raw("gone"));
        assert!(has(&a, Weight::Bad, "1 file that won't open").is_some_and(|f| f.text.contains(&a.set.songs[1].title)));
        a.failed.clear();
        a.st.device = Some("Other".into());
        assert!(has(&a, Weight::Bad, "“Other” is missing").is_some());
        a.st.device = None;
        a.audio.name = "MacBook Pro Speakers".into();
        assert!(has(&a, Weight::Look, "comes out of the computer").is_some());
        a.st.midi_mute = true;
        a.mend(has(&a, Weight::Look, "MIDI is muted").unwrap().mend.unwrap());
        assert!(!a.st.midi_mute);
        a.st.midi_buses[a.set.songs.iter().flat_map(|s| &s.midi).next().unwrap().bus].0 = "Lights that aren't there".into();
        assert!(has(&a, Weight::Bad, "MIDI device is missing").is_some());
        a.power.0 = Some((true, 41));
        assert!(has(&a, Weight::Look, "41%").is_some());
        a.set.songs.clear();
        assert_eq!(a.findings()[0].text, "This setlist has no songs");
    }
}
