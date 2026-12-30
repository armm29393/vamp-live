//! Keeps the player up to date: what changed is compared with what was sent last, and sound files are prepared ahead.
use super::*;

fn structural(s: &Song) -> Song {
    let mut s = s.clone();
    for t in &mut s.tracks {
        t.vol = 0.0;
        t.mute = false;
        t.solo = false;
        t.pan = 0.0;
        t.name.clear();
        t.kind.clear();
    }
    s.title.clear();
    s.artist.clear();
    s.color = 0;
    s.lib = 0;
    s.cover = None;
    s.master = 0.0;
    s.buses.clear();
    (s.click_vols, s.click_vols_8) = ([0.0; 4], [0.0; 4]);
    (s.click_off, s.click_off_8) = ([false; 4], [false; 4]);
    s.arrangements.clear();
    s.default_sections.clear();
    s
}
pub(super) fn blank_globals(st: &Settings) -> Globals {
    let q: crate::sound::guide::Voice = Arc::new(vec![]);
    Globals {
        routes: st.routes.clone(),
        auto_pan: st.auto_pan,
        count_each: st.count_each,
        preroll: st.preroll,
        clicks: std::array::from_fn(|_| q.clone()),
        counts: vec![],
        stop: None,
        smpte: st.smpte_rate.map(|r| (r, st.smpte_ch)),
        sine: st.sine_ch,
        midi_mute: st.midi_mute,
        clock: st.midi_clock.is_some() && st.midi_out,
        pad_fade: st.pad_fade,
        pad_linked: st.pad_linked,
        reference: st.reference,
    }
}

impl App {
    fn deck(&self, i: usize) -> (Box<Deck>, Slot) {
        let s = &self.set.songs[i];
        let p: Vec<_> = self.wants(s).iter().map(|w| self.pcms.get(w).cloned()).collect();
        let pad = self.pads.get(&self.pad_id(s)).cloned();
        let slot = Slot {
            song: structural(s),
            have: p.iter().map(|x| x.is_some()).collect(),
            pad: pad.is_some(),
            voices: self.voices_ver,
            rate: self.audio.rate,
            trans_next: s.transition.runs_on(),
            to: None,
        };
        let mut rt = compile(s, &p, self.audio.rate, &self.voices, pad);
        rt.clicks = s.click_sound.map(|k| self.clicks(k));
        (Deck::new(Arc::new(rt), self.mix_of(s, &[])), slot)
    }
    /// A whole song as the player would play it, without a sound device.
    #[cfg(test)]
    pub fn bounce(&self, i: usize) -> (Vec<f32>, u32) {
        let s = &self.set.songs[i];
        let lead = if s.counts_in() { s.tempos[0].bar_secs() * s.lead_bars as f64 } else { 0.0 };
        self.bounce_for(i, s.duration + lead)
    }
    #[cfg(test)]
    pub fn bounce_for(&self, i: usize, secs: f64) -> (Vec<f32>, u32) {
        use crossbeam_channel::bounded;
        let rate = self.audio.rate;
        let (tx, rx) = bounded(8);
        let (ev, _a) = bounded(4096);
        let (midi, _b) = bounded(65536);
        let (trash, _c) = bounded(4096);
        let g = Globals { counts: self.voices.counts.clone(), ..self.globals() };
        let mut e = crate::sound::engine::Engine::new(rate, Arc::new(g), rx, ev, midi, trash);
        tx.send(Cmd::Load(self.deck(i).0)).unwrap();
        tx.send(Cmd::Play).unwrap();
        let mut out = vec![0.0; (secs * rate as f64) as usize * 2];
        out.chunks_mut(1024).for_each(|c| e.render(c, 2));
        (out, rate)
    }
    /// One song from a place in it on, left for a place in another one: music, click and guide on two outputs each.
    #[cfg(test)]
    pub fn bounce_over(&self, (i, from): (usize, f64), (j, at): (usize, Option<f64>), rush: bool, secs: f64) -> (Vec<f32>, u32) {
        use crossbeam_channel::bounded;
        let rate = self.audio.rate;
        let ((tx, rx), (ev, _a), (midi, _b), (trash, _c)) = (bounded(8), bounded(4096), bounded(65536), bounded(4096));
        let mut g = Globals { counts: self.voices.counts.clone(), ..self.globals() };
        for (b, ch) in [(B_CLICK, 2), (B_GUIDE, 4)] {
            g.routes[b] = Route { ch, stereo: true };
        }
        g.routes.iter_mut().enumerate().filter(|r| ![B_CLICK, B_GUIDE].contains(&r.0)).for_each(|r| *r.1 = Route { ch: 0, stereo: true });
        let mut e = crate::sound::engine::Engine::new(rate, Arc::new(g), rx, ev, midi, trash);
        let frame = |i: usize, t: f64| { let s = &self.set.songs[i]; s.frame(t, s.ratio() * rate as f64) };
        tx.send(Cmd::Load(self.deck(i).0)).unwrap();
        tx.send(Cmd::Play).unwrap();
        tx.send(Cmd::Seek(frame(i, from))).unwrap();
        let mut d = self.deck(j).0;
        let s = &self.set.songs[j];
        d.ask(at.map(|t| frame(j, t)), crate::sound::engine::entry(s, at.or(s.start_point).unwrap_or(0.0), rate));
        tx.send(Cmd::Next(Some(d))).unwrap();
        tx.send(Cmd::Go(rush)).unwrap();
        let mut out = vec![0.0; (secs * rate as f64) as usize * 6];
        out.chunks_mut(512 * 6).for_each(|c| e.render(c, 6));
        (out, rate)
    }
    fn stale(&self, slot: &Slot, i: usize) -> bool {
        let s = &self.set.songs[i];
        slot.voices != self.voices_ver
            || slot.rate != self.audio.rate
            || slot.pad != self.pads.contains_key(&self.pad_id(s))
            || slot.trans_next != s.transition.runs_on()
            || slot.song != structural(s)
            || slot.have != self.wants(s).iter().map(|w| self.pcms.contains_key(w)).collect::<Vec<_>>()
    }
    fn mix_of(&self, s: &Song, taken: &[Target]) -> Arc<Mix> {
        let bus = if self.st.song_buses { &s.buses } else { &self.st.buses };
        let mut bus = bus.clone();
        bus.resize(NBUS, BusMix::default());
        Arc::new(Mix {
            tracks: s.tracks.iter().take(64).map(Track::mix).collect(),
            bus,
            master: if self.st.song_master { s.master } else { self.st.master },
            click_vols: s.click_levels(),
            click_boost: 10f32.powf(self.st.click_gain / 20.0),
            taken: taken.to_vec(),
        })
    }
    /// Sends whatever changed since last time.
    pub fn sync(&mut self) {
        if self.sent_globals.as_deref() != Some(&self.st) {
            let g = Globals { counts: self.voices.counts.clone(), ..self.globals() };
            self.audio.send(Cmd::Globals(Arc::new(g)));
            *self.midi.conf.lock().unwrap() =
                crate::system::midi::Conf { on: self.st.midi_out, buses: self.st.midi_buses.clone(), clock: self.st.midi_clock.clone() };
            self.sent_globals = Some(Arc::new(self.st.clone()));
        }
        self.sync_metro();
        if self.cur >= self.set.songs.len() {
            self.cur = self.set.songs.len().saturating_sub(1);
        }
        if self.set.songs.is_empty() {
            if self.slot.take().is_some() {
                self.audio.send(Cmd::Stop);
            }
            return;
        }
        let same = self.slot.as_ref().is_some_and(|x| x.song.id == self.set.songs[self.cur].id);
        if !same {
            let (mut d, s) = self.deck(self.cur);
            // it is put at its place before the player gets it: a moment later its first click would have been heard
            if let Some((_, t)) = self.start_at.take().filter(|b| b.0 == s.song.id) {
                d.begin_at(self.frame(t));
            }
            // whatever put it there, the music never goes over into a song that isn't ready
            if !self.prepared(&self.set.songs[self.cur]) {
                self.audio.send(Cmd::Stop);
            }
            self.audio.send(Cmd::Load(d));
            self.slot = Some(Arc::new(s));
            if self.next.take().is_some() {
                self.audio.send(Cmd::Next(None));
            }
            self.warm(true);
        } else if self.stale(self.slot.as_ref().unwrap(), self.cur) {
            let (d, s) = self.deck(self.cur);
            self.audio.send(Cmd::Update(d));
            self.slot = Some(Arc::new(s));
            self.sent_mix = None;
        }
        // the song after this one, when it starts by itself, or the one that was asked for. One that isn't ready doesn't: the music
        // ends before it, or goes on until it is
        let going = self.going_to();
        let n = going.map_or(self.cur + 1, |g| g.0);
        let want = (going.is_some() || self.song().is_some_and(|s| s.transition.runs_on())) && self.set.songs.get(n).is_some_and(|s| self.prepared(s));
        if want {
            let to = going.map(|g| g.1.at);
            let ok = self.next.as_ref().is_some_and(|x| x.song.id == self.set.songs[n].id && x.to == to && !self.stale(x, n));
            if !ok {
                let (mut d, mut s) = self.deck(n);
                if let Some(at) = to {
                    let (x, rate) = (&self.set.songs[n], self.audio.rate);
                    let lead = crate::sound::engine::entry(x, at.or(x.start_point).unwrap_or(0.0), rate);
                    d.ask(at.map(|t| x.frame(t, x.ratio() * rate as f64)), lead);
                    s.to = to;
                }
                self.audio.send(Cmd::Next(Some(d)));
                self.gone = self.next.replace(Arc::new(s));
            }
            if let Some(g) = self.going.as_mut().filter(|g| !ok || g.sent != Some(g.rush)) {
                g.sent = Some(g.rush);
                self.audio.send(Cmd::Go(g.rush));
            }
        } else if let Some(was) = self.next.take() {
            self.gone = Some(was);
            self.audio.send(Cmd::Next(None));
        }
        // volumes
        let s = self.set.songs[self.cur].clone();
        let sig = (s.id, s, self.st.clone(), self.taken.clone());
        if self.sent_mix.as_ref() != Some(&sig) {
            self.audio.send(Cmd::Mix(sig.0, self.mix_of(&sig.1, &self.taken)));
            if let Some(nx) = self.set.songs.get(n).filter(|_| self.next.is_some()) {
                self.audio.send(Cmd::Mix(nx.id, self.mix_of(nx, &[])));
            }
            self.sent_mix = Some(sig);
        }
    }
    pub(super) fn globals(&self) -> Globals {
        let mut g = blank_globals(&self.st);
        g.clicks = self.clicks(self.st.click_sound);
        g.stop = self.voices.cues.get("Break").cloned();
        g
    }
    pub(super) fn clicks(&self, sound: usize) -> [crate::sound::guide::Voice; 4] {
        std::array::from_fn(|l| Arc::new(crate::sound::synth::click(sound.min(CLICK_SOUNDS.len() - 1), l, self.audio.rate)))
    }
    /// Has the disk read ahead: all of the current song first, then what comes next and what was picked.
    pub(super) fn warm(&mut self, all: bool) {
        self.touched = Instant::now();
        let mut l = vec![];
        let picked = self.pending.filter(|p| *p != self.cur + 1);
        for i in [self.cur, self.cur + 1].into_iter().chain(picked) {
            let Some(s) = self.set.songs.get(i) else { continue };
            let from = if i == self.cur { Some(self.now()) } else if picked == Some(i) || self.pending == Some(i) { Some(self.chosen().map_or(s.start_point.unwrap_or(0.0), |c| c.1)) } else { None };
            for (w, track) in self.wants(s).into_iter().zip(&s.tracks) {
                if let Some(p) = self.pcms.get(&w) {
                    if all {
                        l.push((p.clone(), 0, p.frames));
                    } else {
                        // the next ten seconds, and the start of every section
                        let k = s.ratio() * self.audio.rate as f64;
                        if let Some(t) = from {
                            let (e, off) = s.locate(t);
                            let at = s.sections.get(e).map(|x| x.start + off).unwrap_or(0.0);
                            // the bar before leads into it when it takes over from another song
                            let at = (at - s.tempo_at(at).bar_secs()).max(0.0);
                            l.push((p.clone(), (at * k) as i64, self.audio.rate as usize * 14));
                        }
                        // a guide is also read in the bar before a section, when that one follows out of turn
                        let bar = |x: &Section| if track.bus == B_GUIDE { s.tempo_at(x.start - 1e-3).bar_secs() + 0.1 } else { 0.0 };
                        l.extend(s.sections.iter().map(|x| (p.clone(), ((x.start - bar(x)) * k) as i64, ((1.0 + bar(x)) * self.audio.rate as f64) as usize)));
                    }
                }
            }
        }
        if self.touch.len() < 4 {
            let _ = self.touch.send(l);
        }
    }
    /// Reads a section of the current song ahead that is about to start: as much as is kept ready of what plays now.
    pub(super) fn warm_section(&self, i: usize) {
        self.warm_at(self.cur, self.song().map_or(0.0, |s| s.section_start(i)));
    }
    /// The same for a place in any song.
    pub fn warm_at(&self, song: usize, t: f64) {
        let Some(s) = self.set.songs.get(song) else { return };
        let (e, off) = s.locate(t + 1e-6);
        let Some(x) = s.sections.get(e) else { return };
        let k = s.ratio() * self.audio.rate as f64;
        let at = (x.start + off - s.tempo_at(x.start + off).bar_secs()).max(0.0);
        let l: Vec<_> = self.wants(s).iter().filter_map(|w| self.pcms.get(w)).map(|p| (p.clone(), (at * k) as i64, self.audio.rate as usize * 14)).collect();
        let _ = self.touch.send(l);
    }
    pub(super) fn ask_files(&mut self) {
        let n = self.set.songs.len();
        if n == 0 {
            return;
        }
        let (mut keep, rests) = (HashSet::new(), self.resting());
        // current song first, then the rest in playing order
        for i in (self.cur..n).chain(0..self.cur) {
            for w in self.wants(&self.set.songs[i]) {
                keep.insert(w.clone());
                if rests || self.pcms.contains_key(&w) || self.failed.contains_key(&w) || self.loading.contains(&w) || self.loading.len() >= 8 {
                    continue;
                }
                self.loading.insert(w.clone());
                let tx = self.tx.clone();
                self.pool.spawn(move || {
                    let r = std::panic::catch_unwind(|| crate::sound::pcm::prepare(&w)).unwrap_or_else(|_| Err(msg!("อ่านไฟล์ไม่ได้", "This file can't be read")));
                    let _ = tx.send(Done::Pcm(w, r));
                });
            }
        }
        self.pcms.retain(|w, _| keep.contains(w));
        self.failed.retain(|w, _| keep.contains(w));
    }
    pub(super) fn ask_voices(&mut self) {
        let mut l: Vec<(Kind, u8)> = self.set.songs.iter().flat_map(|s| s.sections.iter().map(|x| (x.kind, x.num))).collect();
        l.sort_by_key(|x| (x.0.title(), x.1));
        l.dedup();
        let ask = (self.st.guide_lang.clone(), l, self.audio.rate);
        if ask == self.voices_asked || self.busy.contains(&"voices") {
            return;
        }
        self.voices_asked = ask.clone();
        self.busy.push("voices");
        let ver = self.voices_ver + 1;
        self.work("voices", 0, move || Done::Voices(ver, crate::sound::guide::build(&ask.0, &ask.1, ask.2)));
    }
}
