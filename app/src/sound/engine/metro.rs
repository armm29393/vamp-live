//! The metronome: a click without a song. It goes straight to the outputs it is given, past buses and solos, so where
//! it is heard doesn't depend on the song that happens to be open.
use super::*;

/// The sound and the volume of a beat by its weight: silent, soft, normal, accent. Then what falls between the beats.
pub const WEIGHTS: [(usize, f32); 4] = [(2, 0.0), (2, 0.6), (1, 0.8), (0, 1.0)];
pub const BETWEEN: f32 = 0.5;

pub struct RtMetro {
    pub meter: (u8, u8),
    /// clicks to a beat
    pub split: u8,
    /// frames from one click to the next
    pub step: f64,
    /// the clicks of one bar: which sound, and how loud
    pub bar: Vec<(usize, f32)>,
    pub clicks: [Voice; 4],
    /// how many times louder the click is made, before every volume
    pub boost: f32,
    pub gain: f32,
    /// the outputs it comes out of, a bit for each
    pub outs: u64,
}
impl RtMetro {
    pub fn new(m: &Metro, rate: u32, clicks: [Voice; 4], boost: f32, gain: f32, outs: u64) -> RtMetro {
        let t = Tempo { time: 0.0, bpm: m.bpm, num: m.num.max(1), den: m.den };
        let split = m.split.max(1);
        let bar = (0..t.num as usize)
            .flat_map(|b| (0..split).map(move |k| (b, k)))
            .map(|(b, k)| match k {
                0 => WEIGHTS[m.beats[b % m.beats.len()].min(3) as usize],
                // of four, the second and the last are sixteenths, and so is what comes between eighths
                _ => (if m.den == 8 || split == 4 && k % 2 == 1 { 3 } else { 2 }, BETWEEN),
            })
            .collect();
        RtMetro { meter: (t.num, t.den), split, step: t.beat_secs() / split as f64 * rate as f64, bar, clicks, boost, gain, outs }
    }
}
/// One click on its way out.
struct Tick {
    v: Voice,
    pos: usize,
    delay: usize,
    vol: f32,
}
/// The metronome while it runs, and until its last click has died away.
pub(super) struct Ticking {
    m: Arc<RtMetro>,
    pub on: bool,
    /// where in the count, in clicks, the tempo was last changed, and the frames since: counted, never added up, so it
    /// doesn't drift however long it runs
    base: f64,
    n: i64,
    /// the click that comes next
    next: i64,
    gain: f32,
    ring: [Option<Tick>; 8],
}
impl Ticking {
    pub fn new(m: Arc<RtMetro>) -> Ticking {
        let gain = m.gain;
        Ticking { m, on: true, base: 0.0, n: 0, next: 0, gain, ring: std::array::from_fn(|_| None) }
    }
    /// Goes on in time with other settings. Another meter begins with the next beat as its one.
    pub fn change(&mut self, m: Arc<RtMetro>) -> Arc<RtMetro> {
        let (was, is) = (self.m.split as i64, m.split as i64);
        let beats = (self.base + self.n as f64 / self.m.step) / was as f64;
        if m.meter == self.m.meter {
            // the first click later than the last one that was heard
            self.next = ((self.next - 1) * is).div_euclid(was) + 1;
            self.base = beats * is as f64;
            self.next = self.next.max((self.base - 0.5 / m.step - 1e-9).ceil() as i64);
        } else {
            // that beat still comes when it was due
            let due = (self.next + was - 1).div_euclid(was) as f64 - beats;
            self.base = -due * was as f64 * self.m.step / m.step;
            self.next = 0;
        }
        self.n = 0;
        std::mem::replace(&mut self.m, m)
    }
}

impl Engine {
    pub(super) fn metro_on(&mut self, m: Arc<RtMetro>) {
        // never into a running show
        if self.playing && !self.stopping {
            return self.bin(Trash::Metro(m));
        }
        if let Some(o) = self.metro.replace(Ticking::new(m)) {
            o.ring.into_iter().flatten().for_each(|x| self.bin(Trash::Voice(x.v)));
            self.bin(Trash::Metro(o.m));
        }
    }
    pub(super) fn metro_to(&mut self, m: Arc<RtMetro>) {
        let old = match &mut self.metro {
            Some(t) if t.on => t.change(m),
            _ => m,
        };
        self.bin(Trash::Metro(old));
    }
    pub(super) fn metro_off(&mut self) {
        if let Some(t) = &mut self.metro {
            t.on = false;
        }
    }
    pub(super) fn metronome(&mut self, out: &mut [f32], ch: usize, n: usize) {
        let Some(mut t) = self.metro.take() else { return };
        let m = t.m.clone();
        while t.on {
            let at = ((t.next as f64 - t.base) * m.step).round() as i64 - t.n;
            if at >= n as i64 {
                break;
            }
            let (l, vol) = m.bar[t.next.rem_euclid(m.bar.len() as i64) as usize];
            if t.next % m.split as i64 == 0 {
                self.sh.metro_beat.store((t.next / m.split as i64 % m.meter.0 as i64) as u32, Relaxed);
                self.sh.metro_tick.fetch_add(1, Relaxed);
            }
            if vol <= 0.0 {
                t.next += 1;
                continue;
            }
            let i = t.ring.iter().position(|x| x.is_none()).unwrap_or_else(|| (0..t.ring.len()).max_by_key(|i| t.ring[*i].as_ref().map(|x| x.pos)).unwrap_or(0));
            if let Some(o) = t.ring[i].replace(Tick { v: m.clicks[l].clone(), pos: 0, delay: at.max(0) as usize, vol }) {
                self.bin(Trash::Voice(o.v));
            }
            t.next += 1;
        }
        t.n += n as i64;
        let (g0, g1) = (t.gain, m.gain);
        t.gain = g1;
        let mut pk = 0.0f32;
        for k in 0..t.ring.len() {
            let Some(x) = t.ring[k].as_mut() else { continue };
            let skip = x.delay.min(n);
            x.delay -= skip;
            let len = (n - skip).min(x.v.len() - x.pos);
            for i in 0..len {
                let g = g0 + (g1 - g0) * (skip + i) as f32 / n as f32;
                let s = x.v[x.pos + i];
                let s = if m.boost > 1.0 { ceiling(s * m.boost) } else { s } * x.vol * g;
                pk = pk.max(s.abs());
                let f = &mut out[(skip + i) * ch..(skip + i + 1) * ch];
                f.iter_mut().take(64).enumerate().filter(|(c, _)| m.outs >> c & 1 == 1).for_each(|(_, o)| *o += s);
            }
            x.pos += len;
            if x.pos >= x.v.len() {
                if let Some(o) = t.ring[k].take() {
                    self.bin(Trash::Voice(o.v));
                }
            }
        }
        // it shows on the mixer's click as well
        raise(&self.sh.buses[B_CLICK], pk);
        if t.on || t.ring.iter().any(|x| x.is_some()) {
            self.metro = Some(t);
        } else {
            // this one first, or the last of them would be freed here
            drop(m);
            self.bin(Trash::Metro(t.m));
        }
    }
}
