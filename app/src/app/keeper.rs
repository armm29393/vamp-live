//! Keeps the show going from a thread of its own, whatever the window does. `tick` used to run once per picture: with the
//! window hanging, the song after next never came, and neither pedals nor phones were heard.
//!
//! The window holds the app while it draws, so hanging in the middle of that it holds on to it. After `PATIENCE` a
//! stand-in takes over: an app without a window, made from what was last seen of the real one and playing through the
//! same player. What it changed is given back as soon as the window answers again.
use super::*;
use parking_lot::{Mutex, MutexGuard};
use std::sync::atomic::AtomicBool;

/// How often everything is looked at while something plays, and while nothing does.
const STEP: Duration = Duration::from_millis(5);
const REST: Duration = Duration::from_millis(12);
/// A picture takes a few milliseconds, and opening a big window or reading a folder some more.
const PATIENCE: Duration = Duration::from_millis(400);

pub struct Keeper {
    app: Arc<Mutex<App>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Keeper {
    pub fn start(app: App) -> Keeper {
        let (app, stop) = (Arc::new(Mutex::new(app)), Arc::new(AtomicBool::new(false)));
        let (a, s) = (app.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("show".into()).spawn(move || keep(&a, &s)).ok();
        Keeper { app, stop, thread }
    }
    /// The app, for as long as the answer is held. Never wait for anything slow meanwhile.
    pub fn app(&self) -> MutexGuard<'_, App> {
        self.app.lock()
    }
}
impl Drop for Keeper {
    /// Whatever the last picture changed is saved when the app itself goes.
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let since = Instant::now();
        if let Some(t) = self.thread.take() {
            // stuck, it must not keep the window from closing
            while !t.is_finished() && since.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

/// With `LIVESTEMS_FAIL` set: every second who runs the show, and how it goes.
#[cfg(debug_assertions)]
fn report(a: &App, who: &str) {
    use std::sync::atomic::AtomicU32;
    static N: AtomicU32 = AtomicU32::new(0);
    static AT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    N.fetch_add(1, Relaxed);
    let mut at = AT.lock().unwrap();
    if std::env::var_os("LIVESTEMS_FAIL").is_some() && at.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
        *at = Some(Instant::now());
        let muted: Vec<_> = a.st.buses.iter().enumerate().filter(|b| b.1.mute).map(|b| BUSES[b.0].0).collect();
        println!("{who:<9} looks={:>3} playing={} song={} at={:.1} muted={muted:?} ready={}", N.swap(0, Relaxed), a.playing() as u8, a.cur + 1, a.now(), a.due().is_none());
    }
}
fn keep(app: &Mutex<App>, stop: &AtomicBool) {
    crate::system::prompt();
    let mut last: Option<Last> = None;
    let mut other: Option<(App, Instant)> = None;
    while !stop.load(Relaxed) {
        // the stand-in goes on at its own pace, and stops as soon as the app can be had
        let wait = if other.is_some() { STEP } else { PATIENCE };
        let Some(mut a) = app.try_lock_for(wait) else {
            let Some(l) = &last else { continue };
            let (b, _) = other.get_or_insert_with(|| (l.stand_in(), Instant::now()));
            step(b);
            crate::bench::looked();
            #[cfg(debug_assertions)]
            report(b, "stand-in");
            continue;
        };
        if let (Some((b, since)), Some(l)) = (other.take(), &last) {
            crate::system::notes::write(&format!("the window didn't answer for {:.1} s; the show went on without it", (since.elapsed() + PATIENCE).as_secs_f32()));
            a.take_back(b, l);
        }
        step(&mut a);
        crate::bench::looked();
        last = Some(Last::of(&a, last));
        #[cfg(debug_assertions)]
        report(&a, "app");
        let rest = if a.live_now() { STEP } else { REST };
        drop(a);
        std::thread::sleep(rest);
    }
}
/// A mistake in here must not end the show either: what broke down is left out, and everything else is tried again.
fn step(a: &mut App) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| a.tick()));
}

/// Sounds that are ready. Only copied when some have come or gone.
struct Ready {
    /// tells one from another
    sig: [usize; 8],
    pcms: HashMap<Want, Arc<Pcm>>,
    failed: HashMap<Want, Msg>,
    loading: HashSet<Want>,
    pads: HashMap<(usize, u8, u32), Arc<PadLoop>>,
    pads_asked: HashSet<(usize, u8, u32)>,
    pads_lost: HashSet<(usize, u8, u32)>,
    voices: Voices,
    voices_asked: (String, Vec<(Kind, u8)>, u32),
}
fn at<T>(x: &Option<Arc<T>>) -> usize {
    x.as_ref().map_or(0, |x| Arc::as_ptr(x) as usize)
}
/// What a stand-in needs to know, as it was after the last look at the app.
struct Last {
    set: Arc<Setlist>,
    st: Arc<Settings>,
    cur: usize,
    pending: Option<usize>,
    peek: Option<Peek>,
    going: Option<Going>,
    start_at: Option<(u64, f64)>,
    taken: Vec<Target>,
    slot: Option<Arc<Slot>>,
    next: Option<Arc<Slot>>,
    audio: Audio,
    midi: Midi,
    remote: Option<Remote>,
    devices: Arc<std::sync::Mutex<Devices>>,
    known: (Option<Vec<(String, u16)>>, Option<Vec<String>>),
    home: Option<String>,
    stray: bool,
    opened: (Option<String>, Instant),
    pulse: (u32, Instant),
    stage: bool,
    dark: bool,
    sure: Option<(Action, Instant)>,
    fader_grab: HashMap<Action, u8>,
    metro_win: bool,
    metro_all: bool,
    told: Option<metro::Told>,
    busy: Vec<&'static str>,
    touch: Sender<Vec<(Arc<Pcm>, i64, usize)>>,
    pool: Arc<rayon::ThreadPool>,
    ready: Arc<Ready>,
    cleared: Option<Arc<HashSet<Want>>>,
}
impl Last {
    fn of(a: &App, was: Option<Last>) -> Last {
        let sig = [a.pcms.len(), a.failed.len(), a.loading.len(), a.pads.len() + a.pads_asked.len() + a.pads_lost.len(), a.voices_ver as usize, a.audio.rate as usize, at(&a.slot), at(&a.next)];
        let ready = was.map(|w| w.ready).filter(|r| r.sig == sig).unwrap_or_else(|| {
            Arc::new(Ready {
                sig,
                pcms: a.pcms.clone(),
                failed: a.failed.clone(),
                loading: a.loading.clone(),
                pads: a.pads.clone(),
                pads_asked: a.pads_asked.clone(),
                pads_lost: a.pads_lost.clone(),
                voices: a.voices.clone(),
                voices_asked: a.voices_asked.clone(),
            })
        });
        Last {
            // both were copied for comparing at the end of the look that was just taken
            set: a.last_seen.clone(),
            st: a.sent_globals.clone().unwrap_or_else(|| Arc::new(a.st.clone())),
            cur: a.cur,
            pending: a.pending,
            peek: a.peek,
            going: a.going,
            start_at: a.start_at,
            taken: a.taken.clone(),
            slot: a.slot.clone(),
            next: a.next.clone(),
            audio: a.audio.clone(),
            midi: a.midi.share(),
            remote: a.remote.as_ref().map(Remote::share),
            devices: a.devices.clone(),
            known: a.known.clone(),
            home: a.home.clone(),
            stray: a.stray,
            opened: a.opened.clone(),
            pulse: a.pulse,
            stage: a.stage,
            dark: a.dark,
            sure: a.sure,
            fader_grab: a.fader_grab.clone(),
            metro_win: a.metro_win,
            metro_all: a.metro_all,
            told: a.told.clone(),
            busy: a.busy.clone(),
            touch: a.touch.clone(),
            pool: a.pool.clone(),
            ready,
            cleared: a.cleared.clone(),
        }
    }
    /// It is quiet: nothing is saved and no window opens. Work that was going on is left to the app that began it.
    fn stand_in(&self) -> App {
        let r = &self.ready;
        let mut a = App::of(true, Settings::clone(&self.st), Setlist::clone(&self.set), self.audio.clone(), self.midi.share(), self.devices.clone(), self.touch.clone(), self.pool.clone(), unbounded());
        a.cur = self.cur;
        a.pending = self.pending;
        a.peek = self.peek;
        a.going = self.going;
        a.start_at = self.start_at;
        a.taken = self.taken.clone();
        a.slot = self.slot.clone();
        a.next = self.next.clone();
        a.remote = self.remote.as_ref().map(Remote::share);
        a.known = self.known.clone();
        a.home = self.home.clone();
        a.stray = self.stray;
        a.opened = self.opened.clone();
        // however long the window took, the device was heard of a moment ago
        a.pulse = (self.pulse.0, Instant::now());
        a.stage = self.stage;
        a.dark = self.dark;
        a.sure = self.sure;
        a.fader_grab = self.fader_grab.clone();
        a.metro_win = self.metro_win;
        a.metro_all = self.metro_all;
        a.told = self.told.clone();
        a.busy = self.busy.clone();
        a.cleared = self.cleared.clone();
        a.pcms = r.pcms.clone();
        a.failed = r.failed.clone();
        a.loading = r.loading.clone();
        a.pads = r.pads.clone();
        a.pads_asked = r.pads_asked.clone();
        a.pads_lost = r.pads_lost.clone();
        a.voices = r.voices.clone();
        a.voices_ver = r.sig[4] as u64;
        a.voices_asked = r.voices_asked.clone();
        a
    }
}

/// What the stand-in changed counts; everything else stays as the window left it.
fn over<T: PartialEq + Clone>(mine: &mut T, theirs: &T, was: &T) {
    if theirs != was {
        *mine = theirs.clone();
    }
}
impl App {
    /// Goes on from where the stand-in is. Value by value, as the picture that hung may have changed something as well: what
    /// pedals and phones can change is listed here, and `monkey/keeper.rs` tries every one of them.
    fn take_back(&mut self, b: App, was: &Last) {
        let moved = !Arc::ptr_eq(&b.audio.sh, &was.audio.sh);
        if moved {
            // it had to go on with another sound device
            (self.audio, self.opened) = (b.audio.clone(), b.opened.clone());
            if self.audio.rate != was.audio.rate {
                self.pcms.clear();
                self.waves.clear();
            }
        }
        (self.pulse, self.known) = (b.pulse, b.known.clone());
        over(&mut self.home, &b.home, &was.home);
        over(&mut self.stray, &b.stray, &was.stray);
        over(&mut self.cleared, &b.cleared, &was.cleared);
        self.pcms.extend(b.pcms.iter().filter(|p| p.0.rate == self.audio.rate).map(|(w, p)| (w.clone(), p.clone())));
        self.pads.extend(b.pads.iter().map(|(k, p)| (*k, p.clone())));
        // sent once more, as nobody can say which of the two was heard last
        (self.sent_mix, self.sent_globals, self.told) = (None, None, b.told.clone());
        over(&mut self.sure, &b.sure, &was.sure);
        over(&mut self.fader_grab, &b.fader_grab, &was.fader_grab);
        over(&mut self.metro_win, &b.metro_win, &was.metro_win);
        self.toast = b.toast.clone().or(self.toast.take());
        self.confirm = b.confirm.clone().or(self.confirm.take());

        let (st, bt, wt) = (&mut self.st, &b.st, &was.st);
        over(&mut st.buses, &bt.buses, &wt.buses);
        over(&mut st.master, &bt.master, &wt.master);
        over(&mut st.midi_mute, &bt.midi_mute, &wt.midi_mute);
        over(&mut st.metro, &bt.metro, &wt.metro);
        for s in &mut self.set.songs {
            let find = |l: &'_ Setlist| l.songs.iter().position(|x| x.id == s.id);
            let (Some(i), Some(k)) = (find(&b.set), find(&was.set)) else { continue };
            let (bs, ws) = (&b.set.songs[i], &was.set.songs[k]);
            over(&mut s.buses, &bs.buses, &ws.buses);
            over(&mut s.master, &bs.master, &ws.master);
            over(&mut s.pad_key, &bs.pad_key, &ws.pad_key);
            over(&mut s.bpm, &bs.bpm, &ws.bpm);
            for t in &mut s.tracks {
                if let (Some(x), Some(y)) = (bs.tracks.iter().find(|x| x.id == t.id), ws.tracks.iter().find(|x| x.id == t.id)) {
                    over(&mut t.vol, &x.vol, &y.vol);
                    over(&mut t.mute, &x.mute, &y.mute);
                }
            }
        }

        if self.set.id != was.set.id {
            // the last deed of that picture was to open another setlist
            (self.slot, self.next) = (None, None);
            return self.settle();
        }
        // songs by what they are, as their places may have changed
        let place = |i: usize| b.set.songs.get(i).and_then(|s| self.set.songs.iter().position(|x| x.id == s.id));
        let (cur, pending) = (place(b.cur), b.pending.and_then(place));
        if b.cur != was.cur {
            self.cur = cur.unwrap_or(self.cur);
        }
        if b.pending != was.pending {
            self.pending = pending;
        }
        over(&mut self.peek, &b.peek, &was.peek);
        over(&mut self.going, &b.going, &was.going);
        over(&mut self.start_at, &b.start_at, &was.start_at);
        over(&mut self.taken, &b.taken, &was.taken);
        // what the player has is what was sent last
        if at(&b.slot) != at(&was.slot) || moved {
            self.slot = b.slot.clone();
        }
        if at(&b.next) != at(&was.next) || moved {
            self.next = b.next.clone();
        }
        self.settle();
    }
}

#[cfg(test)]
impl App {
    /// One go at the wheel for a stand-in, as if the window had hung just then.
    pub fn meanwhile(&mut self, f: impl FnOnce(&mut App)) -> App {
        let l = Last::of(self, None);
        let (mut b, mut c) = (l.stand_in(), l.stand_in());
        f(&mut b);
        // the same once more to look at afterwards
        (c.set, c.st, c.cur, c.pending, c.confirm) = (b.set.clone(), b.st.clone(), b.cur, b.pending, b.confirm.clone());
        self.take_back(b, &l);
        c
    }
}
