//! The sound card: opening it, changing it and noticing when it goes away.
use crate::sound::engine::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use crossbeam_channel::{bounded, Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default, PartialEq)]
pub struct Devices {
    /// (name, outputs)
    pub list: Vec<(String, u16)>,
    pub default: Option<String>,
    /// false until it has been looked for the first time
    pub read: bool,
}
/// Keeps an eye on which sound cards are plugged in.
pub fn watch() -> Arc<Mutex<Devices>> {
    let d = Arc::new(Mutex::new(Devices::default()));
    let o = d.clone();
    std::thread::spawn(move || loop {
        let host = cpal::default_host();
        if let Ok(l) = host.output_devices() {
            let old = o.lock().unwrap().list.clone();
            let mut n = Devices { default: host.default_output_device().and_then(|d| d.name().ok()), list: vec![], read: true };
            for x in l {
                let Ok(name) = x.name() else { continue };
                // one that doesn't answer for a moment is still plugged in
                let c = x.default_output_config().ok().map(|c| c.channels()).or(old.iter().find(|o| o.0 == name).map(|o| o.1));
                n.list.extend(c.map(|c| (name, c)));
            }
            *o.lock().unwrap() = n;
        }
        if Arc::strong_count(&o) == 1 {
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    });
    d
}

/// A player and the device it sounds from. Every copy is the same one, and the device closes with the last of them.
#[derive(Clone)]
pub struct Audio {
    _open: Arc<Open>,
    silent: bool,
    pub failed: Arc<AtomicBool>,
    pub tx: Sender<Cmd>,
    pub ev: Receiver<Event>,
    pub sh: Arc<Shared>,
    pub rate: u32,
    pub ch: u16,
    pub name: String,
}
/// The thread that keeps the device open. The sound library's stream has to stay on the thread that made it, and the
/// player is run from another one than the window's.
struct Open {
    quit: Arc<AtomicBool>,
    keeps: Option<std::thread::Thread>,
}
impl Drop for Open {
    fn drop(&mut self) {
        self.quit.store(true, Relaxed);
        if let Some(t) = &self.keeps {
            t.unpark();
        }
    }
}
/// What there is to know of a device once it sounds.
struct Card {
    sh: Arc<Shared>,
    rate: u32,
    ch: u16,
    name: String,
}

/// Stands for "no sound device at all".
pub const NONE: &str = "-";
fn find(name: &Option<String>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    let named = |n: &String| host.output_devices().ok()?.find(|d| d.name().is_ok_and(|x| x == *n));
    name.as_ref().and_then(named).or_else(|| {
        // The system's default is opened by its name as well. Opened as "the default", macOS moves a playing song to
        // the computer's speakers when this one is unplugged, or to a screen that is plugged in, and tells nobody.
        let d = host.default_output_device()?;
        // two boxes of one name can't be told apart, and the first may be the wrong one
        let n = d.name().ok().filter(|n| host.output_devices().is_ok_and(|l| l.filter(|x| x.name().is_ok_and(|x| x == *n)).count() == 1));
        n.and_then(|n| named(&n)).or(Some(d))
    })
}

fn build<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, c: &cpal::StreamConfig, mut e: Engine, bad: Arc<AtomicBool>) -> Option<cpal::Stream> {
    let ch = c.channels as usize;
    let mut tmp = vec![0.0f32; 16384 * ch];
    // the sound library means to do this on Windows, but asks for it the wrong way (cpal 0.16)
    #[cfg(windows)]
    let mut first = true;
    let (mut tap, rate) = (crate::bench::tap(), c.sample_rate);
    dev.build_output_stream(
        c,
        move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
            let came = Instant::now();
            #[cfg(windows)]
            if std::mem::take(&mut first) {
                crate::system::win::first_in_line();
            }
            for o in out.chunks_mut(tmp.len()) {
                let t = &mut tmp[..o.len()];
                e.render(t, ch);
                o.iter_mut().zip(t.iter()).for_each(|(a, b)| *a = T::from_sample(*b));
            }
            if let Some(t) = &mut tap {
                t.block(came, out.len() / ch, rate.0, Some(info.timestamp().playback));
                // a test isn't heard
                out.fill(T::EQUILIBRIUM);
            }
        },
        move |_| bad.store(true, Relaxed),
        None,
    )
    .ok()
}

impl Audio {
    pub fn open(name: &Option<String>, g: Arc<Globals>, midi: Sender<MidiOut>) -> Audio {
        let (tx, rx) = bounded(1024);
        let (es, ev) = bounded(256);
        let (ts, tr) = bounded::<Trash>(4096);
        std::thread::spawn(move || tr.iter().for_each(drop));
        let quit = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        if name.as_deref() != Some(NONE) {
            let (back, made) = bounded(1);
            let (name, g, rx, es, midi, ts, bad, q) = (name.clone(), g.clone(), rx.clone(), es.clone(), midi.clone(), ts.clone(), failed.clone(), quit.clone());
            let t = std::thread::Builder::new().name("sound device".into()).spawn(move || {
                let open = || {
                    let d = find(&name)?;
                    let c = d.default_output_config().ok()?;
                    let (rate, cfg) = (c.sample_rate().0, c.config());
                    let e = Engine::new(rate, g, rx, es, midi, ts);
                    let sh = e.sh.clone();
                    let s = match c.sample_format() {
                        cpal::SampleFormat::F32 => build::<f32>(&d, &cfg, e, bad),
                        cpal::SampleFormat::I16 => build::<i16>(&d, &cfg, e, bad),
                        cpal::SampleFormat::I32 => build::<i32>(&d, &cfg, e, bad),
                        _ => None,
                    }?;
                    s.play().ok()?;
                    Some((s, Card { sh, rate, ch: cfg.channels, name: d.name().unwrap_or_default() }))
                };
                let Some((stream, card)) = open() else { return };
                let _ = back.send(card);
                while !q.load(Relaxed) {
                    std::thread::park();
                }
                drop(stream);
            });
            // nothing comes back when there is no such device, or when opening it broke down
            if let (Ok(t), Ok(Card { sh, rate, ch, name })) = (t, made.recv()) {
                return Audio { _open: Arc::new(Open { quit, keeps: Some(t.thread().clone()) }), silent: false, failed, tx, ev, sh, rate, ch, name };
            }
        }
        // no sound card: keep time anyway, so everything else still works
        let mut e = Engine::new(48000, g, rx, es, midi, ts);
        let sh = e.sh.clone();
        let q = quit.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0.0; 480 * 2];
            let mut next = Instant::now();
            let mut tap = crate::bench::tap();
            while !q.load(Relaxed) {
                let came = Instant::now();
                e.render(&mut buf, 2);
                if let Some(t) = &mut tap {
                    t.block(came, 480, 48000, None);
                }
                next += Duration::from_millis(10);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Audio { _open: Arc::new(Open { quit, keeps: None }), silent: true, failed, tx, ev, sh, rate: 48000, ch: 2, name: String::new() }
    }
    pub fn silent(&self) -> bool {
        self.silent
    }
    /// For a picture: as if there were a sound card of this name.
    pub fn pose(&mut self, name: &str) {
        (self.silent, self.name, self.ch) = (false, name.into(), 2);
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send_timeout(c, Duration::from_millis(200));
    }
}
