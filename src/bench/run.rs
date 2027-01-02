//! Runs a test, in the app that was started for it.
use super::computer::{Computer, State};
use super::{probe, songs, End, Numbers, Plan, Report};
use crate::app::{keeper::Keeper, App};
use crate::model::*;
use crate::screen::look::*;
use crate::sound::{cache, pcm::Want};
use eframe::egui::*;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Songs,
    Ready,
    Calm,
    Busy,
    Hot,
}
/// What the window shows: the part, how much of it is done where that is known, and when it all ends.
static NOW: Mutex<Option<(Part, f32, Option<Instant>)>> = Mutex::new(None);
fn show(p: Part, done: f32, end: Option<Instant>) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = Some((p, done, end));
}

/// Goes through it all and ends the app.
pub fn drive(k: Arc<Keeper>, dir: PathBuf, plan: Plan) {
    show(Part::Songs, 0.0, None);
    let go = move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&k, &dir, &plan))).unwrap_or_else(|_| Err("the test itself broke down".into()));
        let mut r = r.unwrap_or_else(|why| Report { end: End::Failed(why), ..Default::default() });
        (r.at, r.app, r.long, r.tracks, r.computer) = (super::now(), super::version(), plan.long, plan.tracks, Computer::here());
        r.notes = std::fs::read_to_string(dir.join("problems.txt")).unwrap_or_default();
        let ok = save_json(&dir.join("report.json"), &r).is_ok();
        // nothing here is worth saving, and the window may be hanging
        std::process::exit(if ok { 0 } else { 1 });
    };
    std::thread::Builder::new().name("bench".into()).spawn(go).expect("thread");
}

/// What happened second by second, for whoever looks into it later. Written at once, so that it is there after a crash too.
struct Trace {
    to: Option<std::fs::File>,
    since: Instant,
}
impl Trace {
    fn new(dir: &Path) -> Trace {
        Trace { to: std::fs::File::create(dir.join(super::TRACE)).ok(), since: Instant::now() }
    }
    fn line(&mut self, what: &str) {
        if let Some(f) = &mut self.to {
            let _ = writeln!(f, "{:6.1} {what}", self.since.elapsed().as_secs_f64());
        }
    }
}
struct Watch<'a> {
    k: &'a Keeper,
    rate: u32,
    trace: Trace,
    seen: probe::Seen,
    /// the song that is up, and since when
    song: (u64, Instant),
    /// the one before, while its files are still in memory
    over: Option<u64>,
    copies: HashMap<u64, Vec<PathBuf>>,
    /// the worst so far, and how it is now
    state: State,
    last: State,
    asked: Instant,
}
fn run(k: &Keeper, dir: &Path, plan: &Plan) -> Result<Report, String> {
    // on Windows this counts for the thread that asks, so it is asked here
    let _awake = crate::system::awake::Awake::hold();
    let mut trace = Trace::new(dir);
    let made = songs::make(&dir.join("songs"), plan.tracks).map_err(|e| e.to_string())?;
    trace.line("the songs are made");
    // two as they were recorded, then the one in another key and tempo
    let all = songs::row(&made, (plan.plays() / songs::LONG * 1.2) as usize + 4);
    let sound = plan.tracks as f64 * songs::LONG;
    let first = ready(k, songs::row(&made[..songs::SONGS - 1], songs::SONGS - 1), 0.0)?;
    trace.line("two are ready, as they were recorded");
    let second = ready(k, all.clone(), 0.5)?;
    trace.line("the one in another key and tempo is ready");
    let (rate, copies) = {
        let a = k.app();
        let of = |s: &Song| Want::of(s, a.audio.rate).iter().filter_map(|w| cache::file(&cache::dir(), w).ok()).collect();
        (a.audio.rate, all.iter().map(|s| (s.id, of(s))).collect::<HashMap<u64, Vec<PathBuf>>>())
    };
    // at a show nothing of the songs is in memory yet either
    copies.values().flatten().for_each(|f| cool(f));
    let mut w = Watch { k, rate, trace, seen: Default::default(), song: (0, Instant::now()), over: None, copies, state: State::now(), last: State::default(), asked: Instant::now() };
    let since = Instant::now();
    loop {
        {
            let mut a = k.app();
            if a.playing() {
                break;
            }
            if a.due().is_none() && since.elapsed().as_millis() % 1000 < 60 {
                a.act(Action::PlayPause);
            }
        }
        if since.elapsed().as_secs() > 20 {
            return Err("the song doesn't start".into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    // without a sound card the app keeps time by itself, which says nothing about this computer
    if k.app().audio.silent() {
        return Err("there is no sound device".into());
    }
    let end = Instant::now() + Duration::from_secs_f64(plan.plays() - 10.0);
    // the first seconds of a song are not what this is about
    w.go(3.0, Part::Calm, end);
    let calm = w.go(plan.part, Part::Calm, end);
    w.trace.line("the computer is kept busy from here on");
    let load = Load::new(dir);
    let busy = w.go(if plan.long { plan.part * 19.0 } else { plan.part }, Part::Busy, end);
    drop(load);
    w.trace.line("and no longer");
    let hot = plan.long.then(|| {
        // still hot, but no longer busy
        w.go(3.0, Part::Hot, end);
        w.go(plan.part, Part::Hot, end)
    });
    let a = k.app();
    if a.audio.silent() {
        return Err("the sound device went away".into());
    }
    let block = w.seen.blocks.first().map_or(0, |b| b.frames);
    Ok(Report {
        device: a.audio.name.clone(),
        rate,
        channels: a.audio.ch,
        block,
        prep: sound * (songs::SONGS - 1) as f64 / first,
        prep_moved: sound / second,
        calm,
        busy,
        hot,
        state: w.state,
        ..Default::default()
    })
}
/// Gives the app these songs and waits until they can be played. The seconds it took.
fn ready(k: &Keeper, l: Vec<Song>, from: f32) -> Result<f64, String> {
    let since = Instant::now();
    k.app().set.songs = l;
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let a = k.app();
        if let Some(why) = a.failed.values().next() {
            return Err(crate::screen::thai::plain(&a.tell(why.clone())).to_string());
        }
        if a.set.songs.iter().all(|s| a.prepared(s)) {
            return Ok(since.elapsed().as_secs_f64());
        }
        show(Part::Ready, from + a.due().map_or(0.0, |d| d.part) * 0.5, None);
        if since.elapsed().as_secs() > 480 {
            return Err("the songs don't get ready".into());
        }
    }
}
impl Watch<'_> {
    /// Lets it play for so many seconds and sums up what happened.
    fn go(&mut self, secs: f64, part: Part, end: Instant) -> Numbers {
        let a = Instant::now();
        // what came before doesn't count
        self.seen.more();
        self.seen = Default::default();
        let (mut songs, mut stuck, mut still, mut told, mut before) = (0, false, None, a, 0);
        self.trace.line("song           load%   max gaps  pics  wait  look heat mem");
        while a.elapsed().as_secs_f64() < secs {
            show(part, (a.elapsed().as_secs_f64() / secs) as f32, Some(end));
            std::thread::sleep(Duration::from_millis(50));
            self.seen.more();
            let (song, playing) = {
                let sh = self.k.app().audio.sh.clone();
                (sh.song.load(Relaxed), sh.playing.load(Relaxed))
            };
            if song != self.song.0 {
                (self.over, self.song) = (Some(self.song.0), (song, Instant::now()));
                songs += 1;
                self.trace.line("another song");
            }
            // the one before comes again later, and then from the disk as at a show. It is heard for a while yet: its files taken
            // away too early made the sound break off
            if self.song.1.elapsed().as_secs() >= 12 {
                self.over.take().and_then(|id| self.copies.get(&id)).into_iter().flatten().for_each(|f| cool(f));
            }
            still = if playing { None } else { still.or(Some(Instant::now())) };
            stuck |= still.is_some_and(|t: Instant| t.elapsed().as_secs_f64() > 1.0) || self.song.1.elapsed().as_secs_f64() > songs::LONG + 5.0;
            if told.elapsed().as_secs() >= 1 {
                let now = Instant::now();
                let n = probe::sum(&self.seen, self.rate, told, now);
                told = now;
                let holes = probe::gaps(&self.seen.blocks, self.rate, cfg!(windows)).max(before);
                let new = holes - std::mem::replace(&mut before, holes);
                let at = self.k.app().now();
                self.trace.line(&format!("{at:8.1} s {:9.1} {:5.1} {:4} {:5.0} {:5.0} {:5.0} {:4} {:3}", n.load_mid, n.load_max, new.max(n.over), n.pics, n.pic_max, n.look_max, self.last.heat, self.last.memory));
            }
            if self.asked.elapsed().as_secs() >= 5 {
                self.asked = Instant::now();
                let now = State::now();
                // what is kept from the app later on is our own doing
                self.state.worst(State { memory: if part == Part::Calm { now.memory } else { 0 }, ..now.clone() });
                self.last = now;
            }
        }
        self.trace.line(&format!("blocks: {}, room for {}", probe::sizes(&self.seen.blocks), self.seen.blocks.last().map_or(0, |b| b.room)));
        Numbers { songs, stuck, ..probe::sum(&self.seen, self.rate, a, Instant::now()) }
    }
}

/// Has the system forget what it remembers of a file, so that it is read from the disk again. Windows can't be asked to.
#[cfg(target_os = "macos")]
fn cool(f: &Path) {
    use std::ffi::{c_int, c_void};
    extern "C" {
        fn msync(at: *mut c_void, len: usize, how: c_int) -> c_int;
    }
    const INVALIDATE: c_int = 2;
    let Some(m) = std::fs::File::open(f).ok().and_then(|f| unsafe { memmap2::Mmap::map(&f) }.ok()) else { return };
    // SAFETY: the pages belong to the mapping, which is only read. Whoever else reads them gets them from the disk
    unsafe { msync(m.as_ptr() as *mut c_void, m.len(), INVALIDATE) };
}
#[cfg(not(target_os = "macos"))]
fn cool(_: &Path) {}

/// Other apps that want the computer for themselves: every core busy, a good part of the memory taken, the disk read.
struct Load {
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}
impl Load {
    fn new(dir: &Path) -> Load {
        let stop = Arc::new(AtomicBool::new(false));
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        // a quarter of what there is, as a browser with many pages takes, and never more than 4 GB
        let room = (Computer::here().ram_gb.max(4.0) / 4.0).min(4.0) * (1u64 << 30) as f64 / 4.0 / cores as f64;
        let mut threads: Vec<_> = (0..cores)
            .map(|i| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut v = Vec::with_capacity(room as usize);
                    let mut x = i as u32 + 1;
                    while !stop.load(Relaxed) && v.len() < room as usize {
                        // nothing that could be packed smaller
                        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        v.push((x >> 8) as f32);
                    }
                    while !stop.load(Relaxed) {
                        for c in v.chunks_mut(1 << 14) {
                            c.iter_mut().for_each(|x| *x = (*x * 1.0001 + 0.5).sqrt() * 1000.0);
                            if stop.load(Relaxed) {
                                break;
                            }
                        }
                    }
                    std::hint::black_box(v.last());
                })
            })
            .collect();
        let (s, dir) = (stop.clone(), dir.join("songs"));
        threads.push(std::thread::spawn(move || {
            while !s.load(Relaxed) {
                for f in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()) {
                    if s.load(Relaxed) {
                        return;
                    }
                    cool(&f);
                    std::hint::black_box(std::fs::read(&f).map_or(0, |b| b.len()));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }));
        Load { stop, threads }
    }
}
impl Drop for Load {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        self.threads.drain(..).for_each(|t| drop(t.join()));
    }
}

/// Is this the app that runs a test?
pub fn going() -> bool {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}
/// Lies over the app's usual screen, which goes on being drawn below, as that is part of the test, but can't be pressed.
pub fn overlay(ctx: &Context, a: &App) {
    let Some((part, done, end)) = *NOW.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let frame = Frame::new().fill(Color32::BLACK).stroke(Stroke::new(1.0_f32, ORANGE)).corner_radius(14.0).inner_margin(Margin::same(24));
    Modal::new(Id::new("bench runs")).backdrop_color(Color32::from_black_alpha(90)).frame(frame).show(ctx, |ui| {
        ui.set_width(420.0);
        let line = |ui: &mut Ui, s: &str, size: f32, c: Color32| ui.label(RichText::new(crate::screen::thai::shape(s)).font(bold(size)).color(c));
        line(ui, a.t("กำลังทดสอบเครื่อง", "Testing this computer"), 24.0, Color32::WHITE);
        let what = match part {
            Part::Songs => a.t("กำลังสร้างเพลงจำลอง", "Making the songs to test with"),
            Part::Ready => a.t("กำลังเตรียมเสียง และจับเวลาไปด้วย", "Getting the sounds ready, and timing it"),
            Part::Calm => a.t("เล่นเพลงหนัก ๆ โดยไม่มีอะไรรบกวน", "Playing heavy songs with nothing in the way"),
            Part::Busy => a.t("เล่นต่อ โดยแกล้งให้เครื่องทำงานหนักไปด้วย", "Playing on while the computer is kept busy on purpose"),
            Part::Hot => a.t("เล่นต่อตอนเครื่องยังร้อน", "Playing on while the computer is still hot"),
        };
        line(ui, what, 15.0, ORANGE);
        ui.add_space(6.0);
        ui.add(ProgressBar::new(done).desired_height(8.0).fill(ORANGE));
        let left = end.map(|t| t.saturating_duration_since(Instant::now()).as_secs_f64());
        let left = left.map_or(String::new(), |s| a.tell(msg!("เหลืออีกราว {time} นาที", "About {time} min to go", time = crate::app::clock(s))));
        line(ui, &left, 15.0, Color32::GRAY);
        ui.add_space(6.0);
        line(ui, a.t("ไม่มีเสียงออก อย่าเพิ่งใช้เครื่องจนกว่าหน้าต่างนี้จะปิดเอง", "Nothing is heard. Leave the computer alone until this window closes by itself"), 13.0, Color32::GRAY);
        ui.add_space(8.0);
        if ui.button(crate::screen::thai::shape(a.t("ยกเลิกการทดสอบ", "Stop the test"))).clicked() {
            // without a report: the app that started it knows what that means
            std::process::exit(0);
        }
    });
}
