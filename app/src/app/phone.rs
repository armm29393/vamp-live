//! The remote on a phone: what it is told, and what it may ask for. One page has two views, one that runs the songs and
//! one that mixes, and several phones may be open at once.
use super::*;
use serde_json::{json, Value};

/// How loud everything was since the last picture. Read from the player in one place, as reading empties it and both the
/// mixer on the screen and the phones show it.
pub struct Meters {
    pub tracks: Vec<f32>,
    pub buses: [f32; NBUS],
    pub master: [f32; 2],
    /// they were drawn: what comes next begins again from nothing
    pub shown: bool,
    /// the same for the phones, which look less often: it falls slowly enough to be seen by them
    slow: HashMap<(bool, usize), f32>,
    /// when that last fell, and when the phones were last told anything
    fell: Instant,
    told: Instant,
}
/// How much is left of it after a sixtieth of a second.
const FALL: f32 = 0.93;
/// The phones hear of everything this often. They ask less often than that.
const TELL: Duration = Duration::from_millis(30);
impl Meters {
    pub fn new() -> Self {
        Meters { tracks: vec![], buses: [0.0; NBUS], master: [0.0; 2], shown: false, slow: HashMap::new(), fell: Instant::now(), told: Instant::now() }
    }
}
/// 0 to 100 over 60 dB, as the meters on the screen.
fn percent(v: f32) -> u32 {
    ((1.0 + 20.0 * v.max(1e-6).log10() / 60.0).clamp(0.0, 1.0) * 100.0).round() as u32
}
fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

impl App {
    pub fn remote_on(&mut self, on: bool) {
        self.remote = None;
        if !on || self.quiet {
            return;
        }
        if self.st.remote_pin.len() != 6 {
            self.st.remote_pin = crate::system::remote::new_pin();
        }
        match Remote::start(self.st.remote_pin.clone(), crate::system::remote::PORT).or_else(|_| Remote::start(self.st.remote_pin.clone(), 0)) {
            Ok(r) => self.remote = Some(r),
            Err(e) => self.say(e.to_string()),
        }
    }
    pub fn read_meters(&mut self) {
        let sh = &self.audio.sh;
        let take = |v: &std::sync::atomic::AtomicU32| f32::from_bits(v.swap(0, Relaxed));
        let m = &mut self.meters;
        if std::mem::take(&mut m.shown) {
            m.tracks.iter_mut().chain(&mut m.buses).chain(&mut m.master).for_each(|v| *v = 0.0);
        }
        m.tracks.resize(sh.tracks.len(), 0.0);
        let new: Vec<f32> = sh.tracks.iter().chain(&sh.buses).chain(&sh.master).map(take).collect();
        m.tracks.iter_mut().chain(&mut m.buses).chain(&mut m.master).zip(&new).for_each(|(v, new)| *v = v.max(*new));
        if self.remote.is_some() {
            let left = FALL.powf(m.fell.elapsed().as_secs_f32() * 60.0);
            m.fell = Instant::now();
            // from what was just read: the values above wait for a picture, and with the window hanging none comes
            let (tracks, rest) = new.split_at(m.tracks.len());
            let (buses, master) = rest.split_at(NBUS);
            let all = tracks.iter().enumerate().map(|(i, v)| ((true, i), *v)).chain(buses.iter().enumerate().map(|(i, v)| ((false, i), *v)));
            for (k, v) in all.chain([((false, NBUS), master[0].max(master[1]))]) {
                let e = m.slow.entry(k).or_insert(0.0);
                *e = (*e * left).max(v);
            }
        }
    }
    pub(super) fn remote_step(&mut self) {
        let Some(r) = &self.remote else { return };
        let cmds: Vec<String> = r.cmds.try_iter().collect();
        cmds.iter().for_each(|c| self.remote_ask(c));
        if cmds.is_empty() && self.meters.told.elapsed() < TELL {
            return;
        }
        self.meters.told = Instant::now();
        let look = self.phone_look();
        let mut v = self.remote_state();
        v["look"] = look.into();
        let v = crate::screen::thai::plain(&v.to_string());
        if let Some(r) = &mut self.remote {
            r.speak(self.st.lang);
            *r.state.lock().unwrap() = v;
        }
    }
    /// One press on a phone. What it shows is a moment old, so a press says what it wants ("stop"), not "the other way
    /// round": a song that has just ended by itself isn't started again by a late press on pause.
    fn remote_ask(&mut self, c: &str) {
        let mut p = c.split(':');
        let mut next = || p.next().unwrap_or("");
        let (k, a, b, d) = (next(), next(), next(), next());
        let level = b.parse::<f32>().ok().filter(|v| v.is_finite());
        match k {
            "play" if a.is_empty() || (a == "1") != self.playing() => self.act(Action::PlayPause),
            "rtz" => self.act(Action::Rtz),
            "fade" if a.is_empty() || (a == "1") != self.audio.sh.fading.load(Relaxed) => self.act(Action::Fade),
            "pad" if a.is_empty() || (a == "1") != self.audio.sh.pad_on.load(Relaxed) => self.act(Action::Pad),
            "loop" if self.song().is_some_and(|s| s.endless()) => {}
            "loop" => match a.parse::<u8>() {
                Ok(m) if self.song().is_some() => self.repeat(m.min(2)),
                _ => self.act(Action::Loop),
            },
            "inf" => self.act(Action::Infinite),
            "prev" | "next" => {
                let to = if k == "next" { self.cur + 1 } else { self.cur.saturating_sub(1) };
                if to < self.set.songs.len() {
                    self.pick_song(to);
                }
            }
            // which one, when ("bar" or "end"), and of which song: another one may have begun since the phone last looked
            "sec" => {
                let Some(i) = a.parse::<usize>().ok().filter(|i| self.song().is_some_and(|s| *i < s.sections.len() && (d.is_empty() || d == s.id.to_string()))) else { return };
                match b {
                    "bar" => self.ask_section(i, true),
                    "end" => self.ask_section(i, false),
                    _ => self.pick_section(i),
                }
            }
            "song" => {
                // by its id, as the setlist may have changed since the phone last looked. While a song plays the phone
                // asks first; a press from before it knew only makes the song wait, like a press on the computer
                if let Some(i) = a.parse::<u64>().ok().and_then(|id| self.set.songs.iter().position(|s| s.id == id)) {
                    // when the section is over ("yes"), or the bar ("now"). The song that plays takes it back
                    let when = match b {
                        "yes" => Some(false),
                        "now" => Some(true),
                        _ => None,
                    };
                    if self.playing() && i != self.cur && when.is_some() {
                        self.pending = Some(i);
                        self.go_over(when);
                    } else {
                        self.pick_song(i);
                    }
                }
            }
            // buses, and -1 for the master
            "vol" => {
                if let (Ok(i), Some(v)) = (a.parse::<i32>(), level) {
                    self.set_value(if i < 0 { Target::Master } else { Target::Bus((i as usize).min(NBUS - 1)) }, v);
                }
            }
            "mute" => {
                if let Some(i) = a.parse::<usize>().ok().filter(|i| *i < NBUS) {
                    match level {
                        Some(v) => self.set_value(Target::BusMute(i), v),
                        None => self.act(Action::BusMute(i as u8)),
                    }
                }
            }
            // tracks of the current song, by their id. A click or guide among them goes by the bus
            "tvol" | "tmute" => {
                let id = a.parse::<u64>().ok().filter(|id| self.song().is_some_and(|s| s.tracks.iter().any(|t| t.id == *id && !t.for_band())));
                if let (Some(id), Some(v)) = (id, level) {
                    self.set_value(if k == "tvol" { Target::Track(id) } else { Target::TrackMute(id) }, v);
                }
            }
            _ => {}
        }
    }
    pub fn remote_state(&self) -> Value {
        let sh = &self.audio.sh;
        let s = self.song();
        let slow = |track: bool, i: usize| percent(self.meters.slow.get(&(track, i)).copied().unwrap_or(0.0));
        let round = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
        // one fader: its value, whether something in the song moves it, and how loud it is now
        let one = |vol: Target, base: f32, mute: Option<(Target, bool)>| {
            let (v, auto) = self.live(vol, base);
            let m = mute.is_some_and(|(t, m)| self.live(t, m as u8 as f32).0 > 0.5);
            (round(v), auto, m)
        };
        let (v, a, _) = one(Target::Master, self.master(), None);
        let mut mix = vec![json!({"i": -1, "n": "Master", "v": v, "a": a, "m": false, "l": slow(false, NBUS)})];
        mix.extend(self.used_buses().into_iter().map(|b| {
            let x = self.bus_mix(b);
            let (v, a, m) = one(Target::Bus(b), x.vol, Some((Target::BusMute(b), x.mute)));
            json!({"i": b, "n": self.st.bus_names[b], "v": v, "a": a, "m": m, "l": slow(false, b)})
        }));
        // ids as text: JavaScript would round the big ones
        let tracks: Vec<_> = s.map_or(&[][..], |s| &s.tracks).iter().enumerate().filter(|(_, t)| !t.for_band()).map(|(i, t)| {
            let (v, a, m) = one(Target::Track(t.id), t.vol, Some((Target::TrackMute(t.id), t.mute)));
            let c = crate::library::kit::look_of(t, &self.st.types, self.st.lang).color;
            json!({"i": t.id.to_string(), "n": t.name, "v": v, "a": a, "m": m, "l": slow(true, i), "c": hex([c.r(), c.g(), c.b()]),
                // silent whatever its own fader says
                "off": Some(t.bus.min(NBUS - 1)).filter(|b| self.live(Target::BusMute(*b), self.bus_mix(*b).mute as u8 as f32).0 > 0.5).map(|b| &self.st.bus_names[b])})
        }).collect();
        let songs: Vec<_> = self.set.songs.iter().map(|s| json!({"n": s.title, "id": s.id.to_string(), "r": self.prepared(s)})).collect();
        let h = self.ahead();
        // the song's name is on the key for it, and there isn't room for both
        let part = h.over.and_then(|o| self.set.songs.get(o.song)?.sections.get(o.part?)).map(|x| x.title());
        let then = part.unwrap_or(h.next);
        let color = |k: Option<Kind>| k.map(|k| hex(k.color()));
        let sections: Vec<_> = s.filter(|s| !s.unnamed()).map_or(&[][..], |s| &s.sections).iter().map(|x| json!({"n": x.title(), "c": hex(x.kind.color().map(|c| c / 2))})).collect();
        json!({
            "page": crate::system::remote::PAGE_ID, "lang": self.st.lang.code(), "words": if let Lang::More(p) = self.st.lang { p.id } else { 0 },
            "title": s.map(|s| s.title.clone()).unwrap_or_default(),
            "sub": s.map(|s| format!("{:.0} BPM · {} · {}", s.bpm, key_name(s.key, s.minor), clock(self.now() * s.ratio()))).unwrap_or_default(),
            "playing": self.playing(), "fading": sh.fading.load(Relaxed), "pad": sh.pad_on.load(Relaxed), "counting": sh.counting_in.load(Relaxed),
            "loop": sh.looping.load(Relaxed), "endless": s.is_some_and(|s| s.endless()), "elem": self.elem(), "enq": sh.enq.load(Relaxed), "hurry": sh.hurry.load(Relaxed), "song": self.cur,
            "pend": self.pending,
            // the picked song was told to come: 1 once the section is over, 2 at the end of the bar
            "going": self.going_to().map(|g| 1 + g.1.rush as u8),
            // songs that are still being prepared, 0 for the guide and the pads. Nothing can start before
            "wait": self.due().map(|d| d.songs),
            // they aren't being made yet: that begins with a press on play
            "idle": self.cleared.is_some(),
            "now": {"n": h.now, "c": color(h.kind)}, "then": {"n": then, "c": color(h.next_kind), "again": h.again}, "bars": h.bars, "left": h.bars.map(|n| self.tell(msg!("ห้องที่เหลือ", "bar left" | "bars left"; n = n as usize))), "part": round(h.part),
            "away": self.adrift(), "warn": self.adrift().or(self.again_text().map(String::from)),
            "sure": self.asked_again().filter(|a| *a != Action::Metronome).map(|a| if a == Action::Rtz { "rtz" } else { "play" }),
            "songs": songs, "sections": sections,
            "mix": mix, "tracks": tracks,
            "solo": s.is_some_and(|s| s.tracks.iter().any(|t| t.mix().2)) || (0..NBUS).any(|b| self.bus_mix(b).solo),
            // whether buses and master belong to the song alone
            "own": [self.st.song_buses, self.st.song_master],
        })
    }
}
