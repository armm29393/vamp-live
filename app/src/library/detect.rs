//! Listens to stems and works out tempo, beat and key. Answers are estimates, and the screen says so.
use std::f32::consts::TAU;

/// Everything is looked at at about this rate.
const LOW: f64 = 11025.0;
const HOP: usize = 110;
const WIN: usize = 512;
const TONE: usize = 8192;

/// Radix-2 transform, in place; the length is a power of two.
fn fft(re: &mut [f32], im: &mut [f32], tw: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1;
        while j & b != 0 {
            j ^= b;
            b >>= 1;
        }
        j |= b;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (h, step) = (len / 2, n / len);
        for s in (0..n).step_by(len) {
            for k in 0..h {
                let (c, d) = tw[k * step];
                let (a, b) = (s + k, s + k + h);
                let (x, y) = (re[b] * c - im[b] * d, re[b] * d + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
}
fn twiddle(n: usize) -> Vec<(f32, f32)> {
    (0..n / 2).map(|k| (-TAU * k as f32 / n as f32).sin_cos()).map(|(s, c)| (c, s)).collect()
}
fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect()
}

/// What one file adds to the answers.
#[derive(Clone, Default, Debug)]
pub struct Traits {
    /// how much new sound starts in every hop
    pub flux: Vec<f32>,
    /// strength of the twelve notes
    pub chroma: [f32; 12],
    /// the same for the last few seconds with sound, and when that is
    pub close: [f32; 12],
    pub end: f64,
    /// hops per second
    pub fps: f64,
}
pub fn traits(x: &[f32], ch: usize, rate: u32) -> Traits {
    // mono, thinned out behind a triangular filter
    let k = ((rate as f64 / LOW).round() as usize).max(1);
    let mono: Vec<f32> = x.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    let mut y = Vec::with_capacity(mono.len() / k + 1);
    for c in (0..mono.len()).step_by(k) {
        let mut s = 0.0;
        for d in 0..2 * k - 1 {
            if let Some(v) = (c + d).checked_sub(k - 1).and_then(|i| mono.get(i)) {
                s += v * (k as f32 - (d as f32 - (k - 1) as f32).abs());
            }
        }
        y.push(s / (k * k) as f32);
    }
    let low = rate as f64 / k as f64;
    // onsets
    let (tw, w) = (twiddle(WIN), hann(WIN));
    let mut flux = Vec::with_capacity(y.len() / HOP + 1);
    let mut last = vec![0.0f32; WIN / 2];
    let (mut re, mut im) = (vec![0.0f32; WIN], vec![0.0f32; WIN]);
    for at in (0..y.len()).step_by(HOP) {
        for i in 0..WIN {
            re[i] = y.get(at + i).copied().unwrap_or(0.0) * w[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im, &tw);
        let mut f = 0.0;
        for b in 1..WIN / 2 {
            let m = (1.0 + 20.0 * (re[b] * re[b] + im[b] * im[b]).sqrt()).ln();
            f += (m - last[b]).max(0.0);
            last[b] = m;
        }
        flux.push(f);
    }
    // notes
    let (tw, w) = (twiddle(TONE), hann(TONE));
    let mut chroma = [0.0f32; 12];
    let mut each: Vec<[f32; 12]> = vec![];
    let mut end = 0.0;
    let (mut re, mut im) = (vec![0.0f32; TONE], vec![0.0f32; TONE]);
    let (lo, hi) = ((60.0 / low * TONE as f64) as usize, ((2000.0 / low * TONE as f64) as usize).min(TONE / 2 - 2));
    for at in (0..y.len().saturating_sub(TONE / 2)).step_by(TONE / 2) {
        for i in 0..TONE {
            re[i] = y.get(at + i).copied().unwrap_or(0.0) * w[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im, &tw);
        let m: Vec<f32> = (0..=hi + 1).map(|b| (re[b] * re[b] + im[b] * im[b]).sqrt()).collect();
        let top = m[lo..hi].iter().cloned().fold(0.0, f32::max);
        if top < 1.0 {
            continue;
        }
        let mut now = [0.0f32; 12];
        for b in lo..hi {
            if m[b] > m[b - 1] && m[b] >= m[b + 1] && m[b] > top * 0.03 {
                let d = (m[b + 1] - m[b - 1]) / (2.0 * (2.0 * m[b] - m[b - 1] - m[b + 1]).max(1e-6));
                let f = (b as f32 + d.clamp(-0.5, 0.5)) as f64 * low / TONE as f64;
                let note = 69.0 + 12.0 * (f / 440.0).log2();
                now[(note.round() as i64).rem_euclid(12) as usize] += m[b].sqrt();
            }
        }
        (0..12).for_each(|i| chroma[i] += now[i]);
        each.push(now);
        end = at as f64 / low;
    }
    let mut close = [0.0f32; 12];
    each.iter().rev().take(8).for_each(|n| (0..12).for_each(|i| close[i] += n[i]));
    Traits { flux, chroma, close, end, fps: low / HOP as f64 }
}

/// Major and minor key shapes (Krumhansl and Kessler's listening tests).
const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
fn like(a: &[f32; 12], shape: &[f32; 12], root: usize) -> f32 {
    let (ma, ms) = (a.iter().sum::<f32>() / 12.0, shape.iter().sum::<f32>() / 12.0);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        let (x, y) = (a[(i + root) % 12] - ma, shape[i] - ms);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    ab / (aa * bb).sqrt().max(1e-9)
}
/// (key, minor), when the notes point to one. `close` is what sounds at the very end.
pub fn key(chroma: &[f32; 12], close: &[f32; 12]) -> Option<(u8, bool)> {
    let mut l: Vec<(f32, u8, bool)> = (0..12).flat_map(|r| [(like(chroma, &MAJOR, r), r as u8, false), (like(chroma, &MINOR, r), r as u8, true)]).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    // a minor key and its major share all their notes; songs mostly end at home, which tells them apart
    let (k, minor) = (l[0].1, l[0].2);
    let rel = if minor { (k + 3) % 12 } else { (k + 9) % 12 };
    if let Some(o) = l.iter().find(|x| x.1 == rel && x.2 != minor && l[0].0 - x.0 < 0.2).copied() {
        if close[rel as usize] > close[k as usize] * 1.1 {
            l[0] = o;
        }
    }
    (l[0].0 > 0.5).then_some((l[0].1, l[0].2))
}

/// (bpm, seconds of a beat), when there is a steady pulse. `known` fixes the tempo and finds only the beat.
pub fn pulse(flux: &[f32], fps: f64, known: Option<f64>) -> Option<(f64, f64)> {
    let n = flux.len();
    if n < (fps * 8.0) as usize {
        return None;
    }
    // only what stands out from its surroundings counts
    let half = (fps * 0.4) as usize;
    let mut sum = 0.0f64;
    let mut run = vec![0.0f64; n + 1];
    for i in 0..n {
        sum += flux[i] as f64;
        run[i + 1] = sum;
    }
    let e: Vec<f32> = (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half).min(n));
            (flux[i] as f64 - (run[b] - run[a]) / (b - a) as f64).max(0.0) as f32
        })
        .collect();
    // around zero, so that plain noise doesn't look like a pulse
    let mean = e.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let e: Vec<f32> = e.into_iter().map(|v| v - mean as f32).collect();
    let power = e.iter().map(|v| (v * v) as f64).sum::<f64>() / n as f64;
    if power < 1e-6 {
        return None;
    }
    let r = |lag: usize| -> f64 {
        if lag + 50 >= n {
            return 0.0;
        }
        e[..n - lag].iter().zip(&e[lag..]).map(|(a, b)| (a * b) as f64).sum::<f64>() / (n - lag) as f64 / power
    };
    let bpm = match known {
        Some(b) => b,
        None => {
            let table: Vec<f64> = (0..=(fps * 60.0 / 52.0 * 4.0) as usize + 2).map(r).collect();
            let get = |x: f64| {
                let i = x as usize;
                match table.get(i + 1) {
                    Some(b) => table[i] + (b - table[i]) * x.fract(),
                    None => 0.0,
                }
            };
            let mut best = (0.0, 0.0);
            for i in 0..=1160 {
                let b = 55.0 + i as f64 * 0.125;
                let p = 60.0 / b * fps;
                let s = get(p) + 0.8 * get(2.0 * p) + 0.9 * get(4.0 * p) + 0.5 * get(3.0 * p);
                let s = s * (-0.5 * ((b / 112.0).log2() / 0.75).powi(2)).exp();
                if s > best.0 {
                    best = (s, b);
                }
            }
            if best.0 < 0.3 {
                return None;
            }
            // the same pulse many beats later tells the tempo far more exactly
            let mut p = 60.0 / best.1 * fps;
            let mut m = 4.0;
            while m * p < n as f64 * 0.6 && m <= 256.0 {
                let c = (m * p).round() as i64;
                let (mut top, mut at) = (0.0, c);
                for l in c - 4..=c + 4 {
                    let v = r(l.max(1) as usize);
                    if v > top {
                        (top, at) = (v, l);
                    }
                }
                // a band without a click drifts: what holds over a few bars is enough then
                if top < 0.12 || (at - c).abs() == 4 {
                    break;
                }
                let (a, b) = (r(at as usize - 1), r(at as usize + 1));
                let d = (b - a) / (2.0 * (2.0 * top - a - b).max(1e-9));
                p = (at as f64 + d.clamp(-0.5, 0.5)) / m;
                m *= 2.0;
            }
            let b = 60.0 * fps / p;
            let near = (b * 2.0).round() / 2.0;
            if (b - b.round()).abs() < 0.06 {
                b.round()
            } else if (b - near).abs() < 0.03 {
                near
            } else {
                (b * 100.0).round() / 100.0
            }
        }
    };
    let p = 60.0 / bpm * fps;
    let steps = 96;
    let mut fold = vec![0.0f64; steps];
    for (i, v) in e.iter().enumerate() {
        fold[((i as f64 / p).fract() * steps as f64) as usize % steps] += *v as f64;
    }
    let smooth = |i: usize| (0..5).map(|d| fold[(i + steps + d - 2) % steps] * [1.0, 2.0, 3.0, 2.0, 1.0][d]).sum::<f64>();
    let i = (0..steps).max_by(|a, b| smooth(*a).total_cmp(&smooth(*b)))?;
    // a hit shows up once it is well inside the window
    let secs = (i as f64 + 0.5) / steps as f64 * p / fps + LATE;
    let beat = 60.0 / bpm;
    Some((bpm, secs.rem_euclid(beat)))
}
const LATE: f64 = 0.034;

/// Tempo and key written in a file or folder name: "Song - 134bpm - F#m".
pub fn written(name: &str) -> (Option<f64>, Option<(u8, bool)>) {
    let l: Vec<&str> = name.split(|c: char| c.is_whitespace() || "-_()[],–|".contains(c)).filter(|w| !w.is_empty()).collect();
    let num = |s: &str| s.parse::<f64>().ok().filter(|b| (40.0..=260.0).contains(b));
    let mut bpm = None;
    for (i, w) in l.iter().enumerate() {
        let w = w.to_lowercase();
        if let Some(k) = w.find("bpm") {
            let (a, b) = (&w[..k], &w[k + 3..]);
            bpm = num(a).or_else(|| num(b)).or_else(|| if a.is_empty() && i > 0 { num(l[i - 1]) } else { None }).or_else(|| l.get(i + 1).and_then(|x| num(x)));
        }
    }
    let mut key = None;
    for (i, w) in l.iter().enumerate() {
        let said = i > 0 && l[i - 1].eq_ignore_ascii_case("key");
        // a lone letter is only a key when the name clearly lists song facts
        if let Some(k) = parse_key(w, l.get(i + 1).copied()).filter(|_| said || bpm.is_some()) {
            key = Some(k);
            if said {
                break;
            }
        }
    }
    (bpm, key)
}
fn parse_key(w: &str, next: Option<&str>) -> Option<(u8, bool)> {
    let mut c = w.chars();
    let base = match c.next()? {
        'C' => 0i32,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = c.collect();
    let (k, rest) = if let Some(r) = rest.strip_prefix(['#', '♯']) {
        (base + 1, r)
    } else if let Some(r) = rest.strip_prefix(['b', '♭']) {
        (base - 1, r)
    } else {
        (base, rest.as_str())
    };
    let minor = match rest {
        "" => next.is_some_and(|n| ["minor", "min"].contains(&n.to_lowercase().as_str())),
        "m" | "min" | "minor" => true,
        "maj" | "major" | "M" => false,
        _ => return None,
    };
    Some((k.rem_euclid(12) as u8, minor))
}
/// The same name without those facts.
pub fn clean_title(name: &str) -> String {
    let (bpm, key) = written(name);
    if bpm.is_none() && key.is_none() {
        return name.trim().replace('_', " ");
    }
    let name = name.replace('_', " - ");
    let is_fact = |w: &str| {
        let w = w.trim_matches(|c: char| "()[],".contains(c));
        let l = w.to_lowercase();
        l.contains("bpm") || l == "key" || (bpm.is_some() && w.parse::<f64>().ok() == bpm) || (key.is_some() && parse_key(w, None).map(|k| k.0) == key.map(|k| k.0)) || (key.is_some() && ["minor", "major", "min", "maj"].contains(&l.as_str()))
    };
    let parts: Vec<String> = name
        .split(" - ")
        .filter_map(|p| {
            let w: Vec<&str> = p.split_whitespace().collect();
            // a part made of facts goes, and so do facts at the end of the title itself
            let keep = w.iter().rposition(|x| !is_fact(x) && *x != "-").map_or(0, |i| i + 1);
            (keep > 0).then(|| w[..keep].join(" "))
        })
        .collect();
    if parts.is_empty() {
        name
    } else {
        parts.join(" - ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transform_finds_a_tone() {
        let n = 512;
        let mut re: Vec<f32> = (0..n).map(|i| (TAU * 37.0 * i as f32 / n as f32 + 0.6).cos()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im, &twiddle(n));
        let m: Vec<f32> = (0..n / 2).map(|b| re[b].hypot(im[b])).collect();
        assert!((m[37] - 256.0).abs() < 0.1 && m.iter().enumerate().all(|(b, v)| b == 37 || *v < 0.1));
    }
    #[test]
    fn facts_in_names() {
        assert_eq!(written("My Song - 134bpm - F#m"), (Some(134.0), Some((6, true))));
        assert_eq!(written("My Song_72.5 BPM_Bb"), (Some(72.5), Some((10, false))));
        assert_eq!(written("Song Key A minor"), (None, Some((9, true))));
        assert_eq!(written("A Day In Bangkok"), (None, None));
        assert_eq!(written("Track 120"), (None, None));
        assert_eq!(clean_title("My Song - 134bpm - F#m"), "My Song");
        assert_eq!(clean_title("My Song - Some Band - 134 BPM - F"), "My Song - Some Band");
        assert_eq!(clean_title("เพลงรัก_120bpm_C"), "เพลงรัก");
        assert_eq!(clean_title("เพลงรัก 120bpm"), "เพลงรัก");
        assert_eq!(clean_title("A Day In Bangkok"), "A Day In Bangkok");
    }
    /// The practice songs are made by this app, so their tempo, beat and key are known.
    #[test]
    fn hears_the_practice_songs() {
        use rayon::prelude::*;
        let dir = std::env::temp_dir().join("livestems-detect");
        for s in crate::sound::synth::demo_setlist(&dir).unwrap().songs {
            let t: Vec<(usize, Traits)> = s.tracks.par_iter().map(|t| { let (x, c, r) = crate::sound::pcm::decode(&t.path).unwrap(); (t.bus, traits(&x, c, r)) }).collect();
            let f = crate::library::stems::listen(&t.iter().map(|(b, t)| (*b, t)).collect::<Vec<_>>(), None);
            println!("{}: {} BPM {}/{} key {} {} -> {f:?}", s.title, s.bpm, s.tempos[0].num, s.tempos[0].den, s.key, s.minor);
            let (bpm, at) = f.0.expect("a pulse");
            let beat = s.tempos[0].beat_secs();
            // 6/8 is felt in dotted quarters or eighths; doubled or halved is one press away on screen
            let q = bpm / (60.0 / beat);
            assert!([0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0, 1.5, 2.0, 3.0].iter().any(|k| (q - k).abs() < 0.004), "{q}");
            let off = (at / beat - (at / beat).round()) * beat;
            assert!(off.abs() < 0.012, "beat is {off} s off");
            let k = f.1.expect("a key");
            assert!(k == (s.key, s.minor), "{k:?}");
        }
    }
    #[test]
    fn silence_and_noise_have_no_tempo() {
        assert_eq!(pulse(&vec![0.0; 5000], 100.0, None), None);
        let mut s = 1u32;
        let noise: Vec<f32> = (0..6000)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 16) as f32 / 65536.0
            })
            .collect();
        assert_eq!(pulse(&noise, 100.0, None), None);
    }
}
