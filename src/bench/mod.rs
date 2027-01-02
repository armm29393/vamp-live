//! Finds out whether a computer is up to a show, for the time until the app has been tried on every computer it is taken to.
//!
//! The app starts itself once more, in a folder of its own, and plays made-up songs heavier than real ones: first alone,
//! then with the computer kept busy. Every block of sound, every picture and every look at the show is timed. Nothing is
//! heard, and the person's own songs and settings are never touched.
//!
//! To take it out again: this folder, `screen/panels/bench.rs`, `monkey/bench.rs`, and what `grep -rn bench src` finds elsewhere.
pub mod computer;
pub mod judge;
pub mod probe;
mod run;
mod songs;

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

pub use probe::{drawn, looked, tap};
pub use run::{drive, going, overlay};

/// Tracks of every made-up song. The heaviest real one so far has 22.
pub const TRACKS: usize = 32;
/// Names the folder a test runs in, for the app that is started to run it.
const JOB: &str = "LIVESTEMS_BENCH";
/// Where a test writes down what happened, second by second.
const TRACE: &str = "trace.txt";

/// What to do, for the app that does it.
#[derive(Serialize, Deserialize, Clone)]
pub struct Plan {
    /// also with the computer grown hot
    pub long: bool,
    pub tracks: usize,
    /// seconds of each part; shorter in tests
    pub part: f64,
    /// how much slower the sound is made on purpose, in percent of the time a block lasts: to see that a test notices
    #[serde(default)]
    pub drag: f64,
    /// the person's own, so that the same device and outputs are used
    pub st: Settings,
}
/// How a part of the test went.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Numbers {
    pub secs: f64,
    pub blocks: usize,
    /// times the sound broke off, by the device's own account
    pub gaps: usize,
    /// blocks that took longer to make than the device could wait
    pub over: usize,
    /// how long making a block took, in percent of how long it lasts
    pub load_mid: f64,
    pub load_99: f64,
    pub load_max: f64,
    /// pictures per second, and the time from one to the next in ms
    pub pics: f64,
    pub pic_99: f64,
    pub pic_max: f64,
    /// the longest nobody looked after the show, in ms
    pub look_max: f64,
    pub songs: usize,
    /// a song stopped, or the next one didn't come
    pub stuck: bool,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub enum End {
    #[default]
    Done,
    /// something it couldn't do, in its own words
    Failed(String),
    /// the app was gone before the end
    Crashed(String),
    /// it never came to an end
    Hung,
}
/// All there is to know about a test. What it means is worked out when it is shown (`judge.rs`).
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Report {
    pub end: End,
    /// seconds since 1970
    pub at: u64,
    pub app: String,
    pub long: bool,
    pub tracks: usize,
    pub computer: computer::Computer,
    pub device: String,
    pub rate: u32,
    pub channels: u16,
    /// frames the device asks for at a time
    pub block: usize,
    /// seconds of sound per second, prepared as it is and in another key and tempo
    pub prep: f64,
    pub prep_moved: f64,
    pub calm: Numbers,
    pub busy: Numbers,
    pub hot: Option<Numbers>,
    /// the worst that was seen meanwhile
    pub state: computer::State,
    /// what the app wrote down about mistakes
    pub notes: String,
    /// second by second; only in the file that is kept
    #[serde(skip)]
    pub trace: String,
}

/// The test that is running, and the last one.
#[derive(Default)]
pub struct Bench {
    pub win: bool,
    pub run: Option<Run>,
    pub last: Option<Report>,
    /// whether the last one was looked for on disk
    pub read: bool,
}
pub struct Run {
    child: Child,
    dir: PathBuf,
    pub since: Instant,
    pub plan: Plan,
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        clear(&self.dir);
    }
}
/// On the same disk as the person's songs, as that one is tested too.
fn place() -> PathBuf {
    data_dir().join("machine-test")
}
/// A test that was cut short may have left its songs behind.
pub fn tidy() {
    clear(&place());
}
/// It holds nothing but what a test made.
fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}
/// Reports are kept here, as text to send to somebody and as they are.
pub fn kept() -> PathBuf {
    data_dir().join("machine-tests")
}
pub fn last() -> Option<Report> {
    load_json(&kept().join("last.json"))
}

impl Bench {
    /// Either here in another window, or this is the app that does it.
    pub fn testing(&self) -> bool {
        self.run.is_some() || going()
    }
}
impl Report {
    /// The file it is kept in, named after the computer, as several are compared.
    pub fn file(&self) -> String {
        let model: String = self.computer.model.chars().map(|c| if c.is_alphanumeric() || " ,.-_".contains(c) { c } else { '-' }).collect();
        format!("{model} {} UTC.txt", crate::system::notes::clock(self.at).replace(':', ""))
    }
    /// Made up, to look at the window: one that went well, one with things to mind, one that failed.
    pub fn sample(w: &str) -> Report {
        let n = Numbers { secs: 40.0, blocks: 3750, load_mid: 4.0, load_99: 9.0, load_max: 14.0, pics: 60.0, pic_99: 18.0, pic_max: 40.0, look_max: 20.0, songs: 1, ..Default::default() };
        let computer = computer::Computer { model: "MacBook".into(), chip: "Apple".into(), cores: "2+4".into(), ram_gb: 8.0, system: "macOS 27".into() };
        let r = Report { tracks: TRACKS, computer, device: "USB Audio".into(), rate: 48_000, channels: 4, block: 512, prep: 900.0, prep_moved: 200.0, calm: n.clone(), busy: n.clone(), ..Default::default() };
        match w {
            "benched-look" => Report { busy: Numbers { gaps: 3, ..n.clone() }, calm: Numbers { pics: 31.0, pic_max: 900.0, ..n }, state: computer::State { heat: 2, saving: true, battery: Some(true), memory: 1 }, ..r },
            "benched-bad" => Report { calm: Numbers { gaps: 12, load_99: 96.0, ..n }, busy: Numbers { gaps: 80, ..Default::default() }, ..r },
            _ => r,
        }
    }
}
impl Plan {
    pub fn new(long: bool, st: &Settings) -> Plan {
        let mut st = st.clone();
        // no lights, no phones and no pedals: this is not a show
        (st.midi_out, st.midi_clock, st.midi_map, st.smpte_rate, st.sine_ch) = (false, None, vec![], None, None);
        st.remote_at_start = false;
        // it would draw few pictures on purpose
        (st.song_buses, st.song_master, st.master, st.power_saver) = (false, false, 1.0, false);
        st.buses.iter_mut().for_each(|b| (b.vol, b.mute, b.solo) = (0.8, false, false));
        Plan { long, tracks: TRACKS, part: 40.0, drag: 0.0, st }
    }
    /// How long it may play altogether, in seconds.
    pub fn plays(&self) -> f64 {
        self.part * if self.long { 21.0 } else { 2.0 } + 20.0
    }
}
impl Run {
    pub fn start(plan: Plan) -> std::io::Result<Run> {
        Run::with(&std::env::current_exe()?, plan)
    }
    /// `app` is another program only in tests, which are not the app themselves.
    pub fn with(app: &Path, plan: Plan) -> std::io::Result<Run> {
        let dir = place();
        clear(&dir);
        Run::begin(app, dir.clone(), plan).inspect_err(|_| clear(&dir))
    }
    fn begin(app: &Path, dir: PathBuf, plan: Plan) -> std::io::Result<Run> {
        save_json(&dir.join("plan.json"), &plan)?;
        // an empty setlist to begin with, or it would make the practice songs
        save_json(&dir.join("setlists/1.json"), &Setlist { id: 1, title: "Test".into(), ..Default::default() })?;
        save_json(&dir.join("last.json"), &1u64)?;
        let child = std::process::Command::new(app).env("LIVESTEMS_DATA", &dir).env(JOB, &dir).env_remove("LIVESTEMS_VIEW").stdin(std::process::Stdio::piped()).spawn()?;
        Ok(Run { child, dir, since: Instant::now(), plan })
    }
    /// What came of it, once it is over. Some(None): the person stopped it.
    pub fn look(&mut self) -> Option<Option<Report>> {
        let res = self.dir.join("report.json");
        let bare = |end| Report { end, at: now(), app: version(), long: self.plan.long, tracks: self.plan.tracks, computer: computer::Computer::here(), notes: std::fs::read_to_string(self.dir.join("problems.txt")).unwrap_or_default(), ..Default::default() };
        // the songs may take a slow computer minutes to make
        let most = Duration::from_secs_f64(self.plan.plays() + 600.0);
        let r = match self.child.try_wait() {
            Ok(None) if self.since.elapsed() < most => return None,
            Ok(None) => Some(bare(End::Hung)),
            Ok(Some(code)) => match load_json::<Report>(&res) {
                Some(r) => Some(r),
                None if code.success() => None,
                None => Some(bare(End::Crashed(code.to_string()))),
            },
            Err(e) => Some(bare(End::Failed(e.to_string()))),
        };
        let trace = std::fs::read_to_string(self.dir.join(TRACE)).unwrap_or_default();
        Some(r.map(|r| Report { trace, ..r }))
    }
}
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}
fn version() -> String {
    format!("{} ({})", env!("CARGO_PKG_VERSION"), option_env!("LIVESTEMS_BUILD").unwrap_or("-"))
}

/// Set when this is the app that runs a test.
pub fn job() -> Option<(PathBuf, Plan)> {
    let dir = PathBuf::from(std::env::var_os(JOB)?);
    let Some(plan) = load_json::<Plan>(&dir.join("plan.json")) else {
        // never the usual app instead: nobody would know what it is there for
        eprintln!("no plan for the test");
        std::process::exit(2);
    };
    probe::begin(plan.drag);
    crate::system::notes::begin(dir.join("problems.txt"));
    let own = dir.clone();
    // the pipe closes when the app that waits for the answer is gone, however it went
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        clear(&own);
        std::process::exit(0);
    });
    Some((dir, plan))
}
