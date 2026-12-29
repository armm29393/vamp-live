//! SMPTE / LTC timecode as sound (80-bit frames, biphase mark).
use crate::model::SMPTE_RATES;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tc {
    pub h: u32,
    pub m: u32,
    pub s: u32,
    pub f: u32,
}

/// Frame number since midnight to a clock reading, skipping numbers for drop-frame.
pub fn timecode(mut n: u64, count: u32, drop: bool) -> Tc {
    let c = count as u64;
    if drop {
        let d = c / 15; // 2 for 30, 4 for 60
        let per10 = c * 600 - 9 * d;
        let per1 = c * 60 - d;
        let (t, r) = (n / per10, n % per10);
        n += 9 * d * t + if r >= c * 60 { d * ((r - c * 60) / per1 + 1) } else { 0 };
    }
    let s = n / c;
    Tc { h: (s / 3600 % 24) as u32, m: (s / 60 % 60) as u32, s: (s % 60) as u32, f: (n % c) as u32 }
}

fn bits(tc: Tc, count: u32, drop: bool) -> [bool; 80] {
    let mut b = [false; 80];
    // above 30 fps the frame digits count pairs and a flag tells the halves apart
    let (f, half) = if count > 30 { (tc.f / 2, tc.f % 2 == 1) } else { (tc.f, false) };
    let mut put = |at: usize, len: usize, v: u32| (0..len).for_each(|i| b[at + i] = v >> i & 1 == 1);
    put(0, 4, f % 10);
    put(8, 2, f / 10);
    put(16, 4, tc.s % 10);
    put(24, 3, tc.s / 10);
    put(32, 4, tc.m % 10);
    put(40, 3, tc.m / 10);
    put(48, 4, tc.h % 10);
    put(56, 2, tc.h / 10);
    b[10] = drop;
    if count > 30 {
        b[27] = half;
    }
    for (i, v) in "0011111111111101".chars().enumerate() {
        b[64 + i] = v == '1';
    }
    // keeps every frame at an even number of zeros, so the wave starts the same way up
    if count <= 30 && b.iter().filter(|x| !**x).count() % 2 == 1 {
        b[if count == 25 { 59 } else { 27 }] = true;
    }
    b
}

pub struct Ltc {
    rate: f64,
    frame: u64,
    cur: [bool; 80],
    level: f32,
    last_half: i64,
}
impl Ltc {
    pub fn new(rate: u32) -> Self {
        Ltc { rate: rate as f64, frame: u64::MAX, cur: [false; 80], level: 1.0, last_half: -1 }
    }
    /// Adds timecode for a stretch of time that begins `start` seconds after midnight.
    pub fn render(&mut self, out: &mut [f32], start: f64, which: usize) {
        let (_, fps, count, drop) = SMPTE_RATES[which % SMPTE_RATES.len()];
        for (i, o) in out.iter_mut().enumerate() {
            let x = (start + i as f64 / self.rate) * fps;
            let n = x.floor().max(0.0) as u64;
            if n != self.frame {
                self.frame = n;
                self.cur = bits(timecode(n, count, drop), count, drop);
                self.last_half = -1;
            }
            // every bit starts with a flip; a one flips again in its middle
            let half = ((x - x.floor()) * 160.0) as i64;
            if half != self.last_half {
                let bit = (half / 2).clamp(0, 79) as usize;
                if half % 2 == 0 || self.cur[bit] {
                    self.level = -self.level;
                }
                self.last_half = half;
            }
            *o += self.level * 0.4;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_frame_skips_the_right_numbers() {
        assert_eq!(timecode(1799, 30, true), Tc { h: 0, m: 0, s: 59, f: 29 });
        assert_eq!(timecode(1800, 30, true), Tc { h: 0, m: 1, s: 0, f: 2 });
        assert_eq!(timecode(17982, 30, true), Tc { h: 0, m: 10, s: 0, f: 0 });
        assert_eq!(timecode(90000, 25, false), Tc { h: 1, m: 0, s: 0, f: 0 });
    }
    /// Reads the sound back the way a receiver does.
    #[test]
    fn a_receiver_can_read_it() {
        let rate = 48000;
        let mut l = Ltc::new(rate);
        let mut x = vec![0.0; 48000];
        for (i, c) in x.chunks_mut(256).enumerate() {
            l.render(c, 3661.0 + (i * 256) as f64 / rate as f64, 2);
        }
        let bit = rate as f64 / 25.0 / 80.0;
        let mut b = vec![];
        let (mut last, mut short) = (0usize, false);
        for i in 1..x.len() {
            if (x[i] > 0.0) != (x[i - 1] > 0.0) {
                let d = (i - last) as f64;
                last = i;
                if d > bit * 0.75 {
                    b.push(0u32);
                    short = false;
                } else if short {
                    b.push(1);
                    short = false;
                } else {
                    short = true;
                }
            }
        }
        let sync = [0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1];
        let at: Vec<usize> = (64..b.len() - 16).filter(|i| b[*i..i + 16] == sync).collect();
        assert!(at.len() >= 22, "{}", at.len());
        let f = &b[at[3] - 64..];
        let v = |a: usize, n: usize| (0..n).map(|i| f[a + i] << i).sum::<u32>();
        assert_eq!((v(48, 4), v(32, 4), v(16, 4)), (1, 1, 1));
        let g = &b[at[4] - 64..];
        let fr = |f: &[u32]| (0..4).map(|i| f[i] << i).sum::<u32>() + 10 * (f[8] + 2 * f[9]);
        assert_eq!(fr(g), fr(f) + 1);
    }
}
