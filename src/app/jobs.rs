//! Slow work on other threads, and what happens with its results.
use super::*;

/// Runs a job, and says so when it breaks down.
fn guarded(what: &'static str, ver: u64, job: impl FnOnce() -> Done) -> Done {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or(Done::Broke(what, ver))
}

impl App {
    /// Does slow work on a thread of its own. Should it break down, the screen hears of that too
    /// (`Done::Broke`), instead of waiting for it for ever.
    pub fn work(&self, what: &'static str, ver: u64, job: impl FnOnce() -> Done + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(guarded(what, ver, job));
        });
    }
    pub(super) fn free(&mut self, what: &str) {
        self.busy.retain(|b| *b != what);
    }
    pub(super) fn done(&mut self, d: Done) {
        match d {
            Done::Pcm(w, r) => {
                self.loading.remove(&w);
                match r {
                    Ok(p) if self.cleared.is_some() => self.too_late(w, p),
                    Ok(p) => {
                        self.pcms.insert(w, p);
                    }
                    Err(e) => {
                        self.say(self.tell(e.clone()));
                        self.failed.insert(w, e);
                    }
                }
            }
            Done::Voices(ver, v) => {
                self.free("voices");
                self.voices = v;
                self.voices_ver = ver;
                self.sent_globals = None;
            }
            Done::Pad(s, k, r, p) => {
                if let Some(p) = p {
                    self.pads.insert((s, k, r), p);
                } else {
                    self.pads_lost.insert((s, k, r));
                    let m = self.t("เตรียมเสียงแพดไม่สำเร็จ", "The pad couldn't be made");
                    self.say(m);
                }
            }
            Done::Demo(id, r) => {
                self.free("demo");
                match r {
                    // another one was opened meanwhile, and nobody wants them in there
                    Ok(_) if self.set.id != id => {}
                    Ok(s) => {
                        // what was changed just now is a step of its own, not part of what arrives
                        self.history();
                        if self.is_blank() {
                            // nobody has named it yet, so it becomes the setlist for practising
                            self.set = Setlist { id: self.set.id, ..s };
                        } else {
                            self.set.songs.extend(s.songs);
                        }
                        self.last_seen = Arc::new(self.set.clone());
                    }
                    Err(e) => self.say(e.to_string()),
                }
            }
            Done::Read(ver, r) => {
                let Some((v, _, what)) = &self.reading else { return };
                if *v != ver {
                    return;
                }
                let what = *what;
                self.free("import");
                self.reading = None;
                if let Some((d, other)) = r {
                    self.got(d, other, what);
                }
            }
            Done::Songs(s, add, err) => {
                self.free("import");
                self.saving = None;
                let n = s.len();
                if add {
                    for x in s {
                        self.put(x);
                    }
                }
                self.load_library();
                let m = match err {
                    Some(e) => e,
                    None if add => self.tell(msg!("นำเข้าและเพิ่มในเซ็ตลิสต์แล้ว {n} เพลง", "{n} song imported and added to the setlist" | "{n} songs imported and added to the setlist"; n)),
                    None => self.tell(msg!("นำเข้าคลังเพลงแล้ว {n} เพลง", "{n} song imported to your library" | "{n} songs imported to your library"; n)),
                };
                self.say(m);
            }
            Done::Tracks(id, t, dur) => {
                self.free("import");
                self.saving = None;
                let n = t.len();
                if let Some(s) = self.set.songs.iter_mut().find(|s| s.id == id) {
                    // an order the person made stays; the usual one is kept up
                    let usual = s.tracks.windows(2).all(|w| w[0].bus <= w[1].bus);
                    s.tracks.extend(t);
                    if usual {
                        s.tracks.sort_by_key(|t| t.bus);
                    }
                    stems::grow(s, dur);
                    let m = self.tell(msg!("เพิ่ม stem แล้ว {n}", "{n} stem added" | "{n} stems added"; n));
                    self.say(m);
                }
                self.load_library();
            }
            Done::Swap(song, track, r) => {
                self.free("import");
                match r {
                    Ok((p, secs)) => {
                        if let Some(s) = self.set.songs.iter_mut().find(|s| s.id == song) {
                            if let Some(t) = s.tracks.iter_mut().find(|t| t.id == track) {
                                t.path = p;
                            }
                            stems::grow(s, secs);
                        }
                        let m = self.t("เปลี่ยนไฟล์แล้ว", "File replaced");
                        self.say(m);
                    }
                    Err(e) => self.say(e),
                }
            }
            Done::Heard(ver, r) => self.heard(ver, r),
            Done::Cover(song, pic) => self.got_cover(song, pic),
            Done::Library(l) => self.lib = l,
            Done::Theirs(ver, r) => self.got_theirs(ver, r),
            Done::Click(id, r) => {
                self.free("click");
                match r {
                    Some((bpm, first)) => {
                        if let Some(s) = self.set.songs.iter_mut().find(|s| s.id == id) {
                            let speed = s.bpm / s.tempos[0].bpm;
                            let t = s.tempos[0];
                            s.tempos = vec![Tempo { time: first, bpm, ..t }];
                            s.bpm = if (speed - 1.0).abs() < 1e-6 { bpm } else { bpm * speed };
                        }
                        let m = self.tell(msg!("จับจังหวะได้ {bpm} BPM", "Found the tempo: {bpm} BPM", bpm = format!("{bpm:.2}")));
                        self.say(m);
                    }
                    None => {
                        let m = self.t("ไม่พบจังหวะที่ชัดเจนในแทร็กคลิก", "No clear beat in the click track");
                        self.say(m);
                    }
                }
            }
            Done::Files(p, f) => {
                self.free("dialog");
                if !f.is_empty() {
                    self.picked(p, f);
                }
            }
            Done::Note(s) => {
                self.free("export");
                self.say(s);
            }
            Done::Opened(r) => match r {
                Ok(s) => self.open_list(s),
                Err(e) => self.say(self.tell(e)),
            },
            Done::Received(l) => {
                self.free("receive");
                self.received(l);
            }
            Done::Cache(k, freed) => self.got_cache(k, freed),
            Done::Power(p) => self.power.0 = p,
            Done::Broke(what, ver) => self.broke(what, ver),
        }
    }
    /// A job broke down: nothing may go on waiting for it.
    fn broke(&mut self, what: &'static str, ver: u64) {
        match what {
            // one that was called off, or replaced, is nobody's business any more
            "read" if self.reading.as_ref().is_none_or(|r| r.0 != ver) => return,
            "hear" if self.hear.is_none_or(|h| h.ver != ver) => return,
            "theirs" => {
                self.theirs = None;
                self.free("theirs");
            }
            "read" => {
                self.reading = None;
                self.free("import");
            }
            "save" => {
                self.saving = None;
                self.free("import");
                self.load_library();
            }
            "swap" => self.free("import"),
            // the check does without it
            "power" => return,
            "hear" => self.hear = None,
            _ => self.free(what),
        }
        let m = match what {
            "read" => self.t("อ่านไฟล์ไม่สำเร็จ ลองนำเข้าทีละไฟล์", "Reading the files failed. Try one at a time"),
            "save" => self.t("นำเข้าไม่สำเร็จ ลองนำเข้าใหม่อีกครั้ง", "The import failed. Try it again"),
            "voices" => self.t("เตรียมเสียงไกด์ไม่สำเร็จ ลองเลือกเสียงไกด์แบบอื่น", "The guide voice couldn't be made. Try another one"),
            _ => self.t("ทำไม่สำเร็จ ลองใหม่อีกครั้ง", "That didn't work. Try again"),
        };
        self.say(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Practice songs that arrive right after a change don't hide it from undo.
    #[test]
    fn a_change_can_be_undone_when_songs_arrive() {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), ..Default::default() }));
        let from = Instant::now();
        while a.set.songs.is_empty() || !a.busy.is_empty() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(from.elapsed().as_secs() < 40, "practice songs load");
        }
        let (was, more) = (a.set.clone(), a.set.clone());
        a.new_step();
        a.set.title = "Sunday".into();
        a.done(Done::Demo(a.set.id, Ok(more)));
        assert_eq!((a.set.title.as_str(), a.set.songs.len()), ("Sunday", 6));
        a.undo(true);
        assert!(a.set == was, "back to {} with {} songs", a.set.title, a.set.songs.len());
    }
    #[test]
    fn nothing_waits_for_a_job_that_broke_down() {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), ..Default::default() }));
        let what = crate::screen::intake::What::New(None);
        let wait = |a: &mut App, ok: &dyn Fn(&App) -> bool| {
            let t = Instant::now();
            while !ok(a) {
                while let Ok(d) = a.rx.try_recv() {
                    a.done(d);
                }
                std::thread::sleep(Duration::from_millis(5));
                assert!(t.elapsed().as_secs() < 40);
            }
        };
        wait(&mut a, &|a| a.busy.is_empty());
        a.busy.push("import");
        a.saving = Some(Default::default());
        a.work("save", 0, || panic!("on purpose"));
        wait(&mut a, &|a| a.saving.is_none() && a.busy.is_empty() && a.toast.is_some());
        a.busy.push("voices");
        a.work("voices", 0, || panic!("on purpose"));
        wait(&mut a, &|a| a.busy.is_empty());
        // a reading that was called off can't end the one that came after it
        a.busy.push("import");
        a.reading = Some((2, Default::default(), what));
        a.toast = None;
        a.done(guarded("read", 1, || panic!("on purpose")));
        assert!(a.reading.is_some() && a.busy == ["import"] && a.toast.is_none());
        a.done(guarded("read", 2, || panic!("on purpose")));
        assert!(a.reading.is_none() && a.busy.is_empty() && a.toast.is_some());
    }
}
