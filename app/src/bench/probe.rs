//! Takes the times while a test runs. Without one, every call here ends at the first line.
use super::Numbers;
use cpal::StreamInstant;
use crossbeam_channel::{bounded, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static ON: OnceLock<Probe> = OnceLock::new();

#[derive(Clone, Copy)]
pub struct Block {
    pub came: Instant,
    pub took: Duration,
    pub frames: usize,
    /// the most the device ever asked for
    pub room: usize,
    /// seconds since the first block, when its first frame is heard. None when the device can't tell
    pub heard: Option<f64>,
}
struct Probe {
    tx: Sender<Block>,
    got: Receiver<Block>,
    pics: Mutex<Vec<Instant>>,
    looks: Mutex<Vec<Instant>>,
    drag: f64,
}
/// `drag`: see `Plan`.
pub(super) fn begin(drag: f64) {
    let (tx, got) = bounded(1 << 15);
    let _ = ON.set(Probe { tx, got, pics: Mutex::new(Vec::with_capacity(1 << 16)), looks: Mutex::new(Vec::with_capacity(1 << 18)), drag });
}

/// Sits on the sound card's thread: nothing here waits or asks for memory.
pub struct Tap {
    tx: Sender<Block>,
    zero: Option<StreamInstant>,
    room: usize,
    drag: f64,
}
/// None unless a test runs.
pub fn tap() -> Option<Tap> {
    ON.get().map(|p| Tap { tx: p.tx.clone(), zero: None, room: 0, drag: p.drag })
}
impl Tap {
    pub fn block(&mut self, came: Instant, frames: usize, rate: u32, heard: Option<StreamInstant>) {
        while self.drag > 0.0 && came.elapsed().as_secs_f64() * 100.0 * (rate as f64) < self.drag * frames as f64 {
            std::hint::spin_loop();
        }
        let took = came.elapsed();
        let heard = heard.and_then(|h| h.duration_since(self.zero.get_or_insert(h))).map(|d| d.as_secs_f64());
        self.room = self.room.max(frames);
        let _ = self.tx.try_send(Block { came, took, frames, room: self.room, heard });
    }
}
/// A picture was drawn.
pub fn drawn() {
    if let Some(p) = ON.get() {
        p.pics.lock().unwrap_or_else(|e| e.into_inner()).push(Instant::now());
    }
}
/// Somebody looked after the show.
pub fn looked() {
    if let Some(p) = ON.get() {
        p.looks.lock().unwrap_or_else(|e| e.into_inner()).push(Instant::now());
    }
}
/// What was seen since `more` was asked last, and before that.
#[derive(Default)]
pub(super) struct Seen {
    pub blocks: Vec<Block>,
    pics: Vec<Instant>,
    looks: Vec<Instant>,
}
impl Seen {
    pub fn more(&mut self) {
        let Some(p) = ON.get() else { return };
        self.blocks.extend(p.got.try_iter());
        self.pics.append(&mut p.pics.lock().unwrap_or_else(|e| e.into_inner()));
        self.looks.append(&mut p.looks.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// How often the sound broke off. A Mac's device says when each block is heard: one that comes later than the one before
/// lasts leaves a hole. Windows doesn't say, but it asks for as much as there is room for, so its device is full after every
/// block. It has run dry when it asks for all of it, later than a full one lasts.
pub(super) fn gaps(l: &[Block], rate: u32, windows: bool) -> usize {
    let secs = |frames: usize| frames as f64 / rate as f64;
    if !windows {
        return l.windows(2).filter(|w| matches!((w[0].heard, w[1].heard), (Some(a), Some(b)) if b - a - secs(w[0].frames) > 0.001)).count();
    }
    let dry = |b: &Block| b.frames >= b.room;
    // one that always asks for the same has more than one such block in hand
    let hold = if l.iter().filter(|b| dry(b)).count() * 2 > l.len() { 2.5 } else { 1.0 };
    l.windows(2).filter(|w| dry(&w[1]) && (w[1].came + w[1].took - w[0].came).as_secs_f64() > hold * secs(w[1].room)).count()
}
/// Did making this block take longer than what the device still had to play? A Mac asks when there is one block left, Windows
/// says by how much it asks for.
fn late(b: &Block, rate: u32, windows: bool) -> bool {
    let left = if windows && b.room > b.frames { b.room - b.frames } else { b.frames };
    b.took.as_secs_f64() > left as f64 / rate as f64
}
/// The sizes of the blocks and how often each came, the most frequent first.
pub(super) fn sizes(l: &[Block]) -> String {
    let mut n = std::collections::BTreeMap::new();
    l.iter().for_each(|b| *n.entry(b.frames).or_insert(0usize) += 1);
    let mut n: Vec<_> = n.into_iter().collect();
    n.sort_by_key(|x| std::cmp::Reverse(x.1));
    n.iter().take(6).map(|(f, n)| format!("{n} of {f}")).collect::<Vec<_>>().join(", ")
}
fn at(v: &[f64], q: f64) -> f64 {
    v.get(((v.len() as f64 * q) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0)
}
fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v
}
/// The time from one to the next in ms, shortest first. The ends count too: nothing at all is one long wait.
fn waits(l: &[Instant], a: Instant, b: Instant) -> Vec<f64> {
    let l: Vec<Instant> = [a].into_iter().chain(l.iter().copied().filter(|t| *t > a && *t < b)).chain([b]).collect();
    sorted(l.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect())
}
/// Sums up what happened between two moments.
pub(super) fn sum(s: &Seen, rate: u32, a: Instant, b: Instant) -> Numbers {
    let l: Vec<Block> = s.blocks.iter().copied().filter(|x| x.came >= a && x.came < b).collect();
    let load = sorted(l.iter().map(|x| x.took.as_secs_f64() * rate as f64 / x.frames.max(1) as f64 * 100.0).collect());
    let (pics, looks) = (waits(&s.pics, a, b), waits(&s.looks, a, b));
    let secs = (b - a).as_secs_f64();
    Numbers {
        secs,
        blocks: l.len(),
        gaps: gaps(&l, rate, cfg!(windows)),
        over: l.iter().filter(|b| late(b, rate, cfg!(windows))).count(),
        load_mid: at(&load, 0.5),
        load_99: at(&load, 0.99),
        load_max: at(&load, 1.0),
        pics: (pics.len() - 1) as f64 / secs,
        pic_99: at(&pics, 0.99),
        pic_max: at(&pics, 1.0),
        look_max: at(&looks, 1.0),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(n: usize, f: impl Fn(usize) -> (f64, usize, f64)) -> Vec<Block> {
        let t = Instant::now();
        (0..n).map(|i| f(i)).map(|(came, frames, heard)| Block { came: t + Duration::from_secs_f64(came), took: Duration::from_millis(1), frames, room: frames, heard: Some(heard) }).collect()
    }
    #[test]
    fn holes_in_the_sound_are_counted() {
        let step = 512.0 / 48000.0;
        // called late now and then, but heard on time: nobody notices
        assert_eq!(gaps(&row(100, |i| (i as f64 * step + if i % 7 == 0 { 0.008 } else { 0.0 }, 512, i as f64 * step)), 48000, false), 0);
        // two blocks that came too late move everything after them
        let late = |i: usize| i as f64 * step + if i > 40 { step } else { 0.0 } + if i > 70 { step * 3.0 } else { 0.0 };
        assert_eq!(gaps(&row(100, |i| (late(i), 512, late(i))), 48000, false), 2);
    }
    #[test]
    fn holes_are_counted_where_the_device_says_nothing() {
        // as Windows does it: the system takes 480 frames every 10 ms and wakes the app, which is `late` by so many ms.
        // What the system missed, and what we make of it
        let play = |room: usize, late: &dyn Fn(usize) -> f64| {
            let (mut left, mut holes, mut dry, mut woken) = (room, 0, false, 0.0f64);
            let (t, mut l) = (Instant::now(), vec![Block { came: Instant::now(), took: Duration::ZERO, frames: room, room, heard: None }]);
            for i in 1..3000 {
                let now = i as f64 * 10.0;
                holes += (left < 480 && !dry) as usize;
                dry = left < 480;
                left = left.saturating_sub(480);
                // still busy with the time before
                if woken <= now {
                    woken = now + late(i);
                }
                if woken < now + 10.0 {
                    l.push(Block { came: t + Duration::from_secs_f64(woken / 1000.0), took: Duration::from_micros(300), frames: room - left, room, heard: None });
                    (left, woken) = (room, 0.0);
                }
            }
            (holes, gaps(&l, 48000, true))
        };
        for room in [960, 1056, 1440] {
            assert_eq!(play(room, &|_| 0.2), (0, 0));
            assert_eq!(play(room, &|i| (i * 7919 % 13) as f64 * 0.7), (0, 0), "a little late nearly every time");
            assert_eq!(play(room, &|i| if i % 150 == 70 { 9.5 } else { 0.1 }), (0, 0), "nearly a whole turn");
            assert_eq!(play(room, &|i| if i % 1000 == 500 { 47.0 } else { 0.1 }), (3, 3), "with room for {room}");
        }
        assert_eq!(play(1056, &|i| if i % 1000 == 500 { 14.0 } else { 0.1 }), (0, 0), "a turn missed, and made up for");
        // one that always asks for the same
        let same = |at: &dyn Fn(usize) -> f64| gaps(&row(100, |i| (at(i), 480, 0.0)), 48000, true);
        assert_eq!((same(&|i| i as f64 * 0.01), same(&|i| i as f64 * 0.01 + if i > 50 { 0.03 } else { 0.0 })), (0, 1));
    }
    #[test]
    fn a_slow_block_only_counts_when_nothing_is_left() {
        let b = |ms, frames, room| Block { came: Instant::now(), took: Duration::from_millis(ms), frames, room, heard: None };
        assert!(!late(&b(9, 480, 480), 48000, false) && late(&b(11, 480, 480), 48000, false));
        assert!(!late(&b(11, 480, 1056), 48000, true) && late(&b(13, 480, 1056), 48000, true), "576 frames were left");
        assert!(late(&b(3, 960, 1056), 48000, true), "next to nothing was");
    }
    #[test]
    fn nothing_at_all_is_one_long_wait() {
        let a = Instant::now();
        let at = |s: f64| a + Duration::from_secs_f64(s);
        assert_eq!(waits(&[], a, at(2.0)), vec![2000.0]);
        let w = waits(&[at(0.5), at(0.6), at(5.0)], a, at(2.0));
        assert_eq!(w.iter().map(|x| x.round()).collect::<Vec<_>>(), vec![100.0, 500.0, 1400.0]);
    }
}
