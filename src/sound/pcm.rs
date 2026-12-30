//! Turning audio files into ready-to-play sound: decoding, sample rate, key and tempo.
//! Results are kept on disk and mapped into memory, so long setlists don't fill it.
use super::cache;
use crate::model::{is_unpitched, msg, Msg, Song};
use memmap2::Mmap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SymErr, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};

const MAGIC: u32 = 0x4c53_5432;
const HEAD: usize = 32;
/// Frames summed up into one point of the waveform picture.
pub const PEAK: usize = 1024;

pub struct Pcm {
    map: Mmap,
    pub ch: usize,
    pub frames: usize,
    pub peaks: Vec<u8>,
}
impl Pcm {
    #[inline]
    fn samples(&self) -> &[i16] {
        let b = &self.map[HEAD..HEAD + self.frames * self.ch * 2];
        // the mapping is page aligned and the header is 32 bytes, so this is aligned
        unsafe { std::slice::from_raw_parts(b.as_ptr() as *const i16, b.len() / 2) }
    }
    /// Adds `n` frames from `pos` into `l`/`r`, with the gain moving from g0 to g1 and `side` as
    /// the balance. Returns the peak.
    #[inline]
    pub fn mix(&self, pos: i64, l: &mut [f32], r: &mut [f32], g0: f32, g1: f32, side: (f32, f32)) -> f32 {
        let n = l.len();
        if (g0 == 0.0 && g1 == 0.0) || n == 0 || pos >= self.frames as i64 {
            return 0.0;
        }
        let skip = (-pos).max(0) as usize;
        if skip >= n {
            return 0.0;
        }
        let p = (pos + skip as i64) as usize;
        let m = (n - skip).min(self.frames - p);
        let s = &self.samples()[p * self.ch..(p + m) * self.ch];
        let step = (g1 - g0) / n as f32;
        let mut peak = 0.0f32;
        const K: f32 = 1.0 / 32768.0;
        for i in 0..m {
            let g = (g0 + step * (i + skip) as f32) * K;
            let (a, b) = if self.ch == 1 { (s[i] as f32, s[i] as f32) } else { (s[2 * i] as f32, s[2 * i + 1] as f32) };
            let (a, b) = (a * g * side.0, b * g * side.1);
            l[i + skip] += a;
            r[i + skip] += b;
            peak = peak.max(a.abs()).max(b.abs());
        }
        peak
    }
    /// Reads pages in ahead of time, so the sound thread never waits for the disk.
    pub fn touch(&self, from: i64, frames: usize) {
        let a = HEAD + from.clamp(0, self.frames as i64) as usize * self.ch * 2;
        let b = (a + frames * self.ch * 2).min(self.map.len());
        let mut x = 0u8;
        for i in (a..b).step_by(4096) {
            x ^= self.map[i];
        }
        std::hint::black_box(x);
    }
    fn open(path: &Path) -> Option<Pcm> {
        let f = std::fs::File::open(path).ok()?;
        // cache files are written once under another name and never changed afterwards
        let map = unsafe { Mmap::map(&f).ok()? };
        if map.len() < HEAD {
            return None;
        }
        let u = |i: usize| u32::from_le_bytes(map[i..i + 4].try_into().unwrap());
        if u(0) != MAGIC {
            return None;
        }
        let (ch, frames) = (u(4) as usize, u(8) as usize);
        let np = frames.div_ceil(PEAK);
        let at = HEAD + frames * ch * 2;
        if !(1..=2).contains(&ch) || map.len() != at + np {
            return None;
        }
        let peaks = map[at..].to_vec();
        Some(Pcm { map, ch, frames, peaks })
    }
}

/// Which prepared version of a file is wanted.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Want {
    pub path: PathBuf,
    pub rate: u32,
    /// new length / old length, in millionths
    pub ratio_ppm: u32,
    pub semis: i32,
}
impl Want {
    /// What a song plays from, one for each track, on a device with this rate.
    pub fn of(s: &Song, rate: u32) -> Vec<Want> {
        let (ratio_ppm, shift) = ((s.ratio() * 1e6).round() as u32, s.shift());
        s.tracks.iter().map(|t| Want { path: t.path.clone(), rate, ratio_ppm, semis: if is_unpitched(t.bus) { 0 } else { shift } }).collect()
    }
}

pub fn prepare(w: &Want) -> Result<Arc<Pcm>, Msg> {
    let dir = cache::dir();
    let file = cache::file(&dir, w).map_err(|e| format!("{}: {e}", w.path.display()))?;
    if let Some(p) = Pcm::open(&file) {
        cache::mark(&file);
        return Ok(Arc::new(p));
    }
    let (mut data, mut ch, rate) = decode(&w.path)?;
    if ch == 2 && data.chunks_exact(2).all(|f| (f[0] - f[1]).abs() < 1e-4) {
        data = data.chunks_exact(2).map(|f| f[0]).collect();
        ch = 1;
    }
    if rate != w.rate {
        data = resample(&data, ch, rate, w.rate);
    }
    if w.ratio_ppm != 1_000_000 || w.semis != 0 {
        data = stretch(&data, ch, w.rate, w.ratio_ppm as f64 / 1e6, w.semis);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = file.with_extension(format!("{}.tmp", crate::model::new_id()));
    write_cache(&tmp, &data, ch).map_err(|e| msg!("เก็บไฟล์เสียงที่เตรียมไว้ไม่ได้ ดูว่าดิสก์เต็มหรือไม่ ({why})", "The prepared audio couldn't be kept. Is the disk full? ({why})", why = e))?;
    if let Err(e) = std::fs::rename(&tmp, &file) {
        // Windows won't replace a file in use: another worker may have made the very same one meanwhile
        let _ = std::fs::remove_file(&tmp);
        return Pcm::open(&file).map(Arc::new).ok_or_else(|| Msg::raw(e));
    }
    Pcm::open(&file).map(Arc::new).ok_or_else(|| Msg::raw("cache"))
}

fn write_cache(path: &Path, data: &[f32], ch: usize) -> std::io::Result<()> {
    let frames = data.len() / ch;
    let mut head = [0u8; HEAD];
    head[..4].copy_from_slice(&MAGIC.to_le_bytes());
    head[4..8].copy_from_slice(&(ch as u32).to_le_bytes());
    head[8..12].copy_from_slice(&(frames as u32).to_le_bytes());
    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    f.write_all(&head)?;
    let mut buf = Vec::with_capacity(1 << 17);
    for c in data.chunks(1 << 16) {
        buf.clear();
        for s in c {
            buf.extend_from_slice(&((s * 32767.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
        }
        f.write_all(&buf)?;
    }
    let peaks: Vec<u8> =
        data.chunks(PEAK * ch).map(|c| (c.iter().fold(0.0f32, |m, s| m.max(s.abs())) * 255.0).min(255.0) as u8).collect();
    f.write_all(&peaks)?;
    f.flush()
}

/// Whole file as interleaved mono or stereo.
pub fn decode(path: &Path) -> Result<(Vec<f32>, usize, u32), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let err = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let f = std::fs::File::open(path).map_err(|e| err(&e))?;
    let mss = MediaSourceStream::new(Box::new(f), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe().format(&hint, mss, &opts, &MetadataOptions::default()).map_err(|e| err(&e))?;
    let mut fmt = probed.format;
    let track = fmt.default_track().ok_or_else(|| err(&"no audio"))?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| err(&e))?;
    let (mut out, mut ch, mut rate) = (Vec::new(), 0usize, 0u32);
    let mut sb: Option<SampleBuffer<f32>> = None;
    loop {
        let pkt = match fmt.next_packet() {
            Ok(p) => p,
            Err(SymErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymErr::ResetRequired) => break,
            Err(e) => return Err(err(&e)),
        };
        if pkt.track_id() != id {
            continue;
        }
        match dec.decode(&pkt) {
            Ok(b) => {
                let spec = *b.spec();
                let n = spec.channels.count();
                if n == 0 {
                    continue;
                }
                if rate == 0 {
                    rate = spec.rate;
                    ch = n.min(2);
                }
                let need = b.capacity() * n;
                if sb.as_ref().is_none_or(|s| s.capacity() < need) {
                    sb = Some(SampleBuffer::new(b.capacity() as u64, spec));
                }
                let s = sb.as_mut().unwrap();
                s.copy_interleaved_ref(b);
                for fr in s.samples().chunks_exact(n) {
                    out.push(fr[0]);
                    if ch == 2 {
                        out.push(fr[1.min(n - 1)]);
                    }
                }
            }
            // one damaged packet shouldn't lose the song
            Err(SymErr::DecodeError(_)) => {}
            Err(e) => return Err(err(&e)),
        }
    }
    if out.is_empty() {
        return Err(err(&"no audio"));
    }
    Ok((out, ch, rate))
}

/// Silence an AAC encoder put in front of the music, in frames. `decode` leaves it in.
pub fn lead(p: &Path) -> u32 {
    if !p.extension().is_some_and(|e| ["m4a", "mp4"].contains(&e.to_string_lossy().to_lowercase().as_str())) {
        return 0;
    }
    const PART: u64 = 2 << 20;
    let Ok(mut f) = std::fs::File::open(p) else { return 0 };
    let len = f.metadata().map_or(0, |m| m.len());
    // the note about it stands with the index, before or after the sound
    for from in [0, len.saturating_sub(PART)] {
        let mut b = vec![];
        if f.seek(SeekFrom::Start(from)).is_err() || (&mut f).take(PART).read_to_end(&mut b).is_err() {
            return 0;
        }
        let find = |b: &[u8], w: &[u8]| b.windows(w.len()).position(|x| x == w);
        let hex = find(&b, b"iTunSMPB").and_then(|i| find(&b[i..], b" 00000000 ").map(|k| i + k + 10)).and_then(|i| std::str::from_utf8(b.get(i..i + 8)?).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
        if let Some(n) = hex {
            return n;
        }
    }
    0
}

/// Windowed-sinc sample rate change.
pub fn resample(x: &[f32], ch: usize, from: u32, to: u32) -> Vec<f32> {
    const HALF: i64 = 24;
    const PH: usize = 512;
    let step = from as f64 / to as f64;
    let cut = (1.0 / step).min(1.0) * 0.96;
    let taps = (2 * HALF) as usize;
    let mut table = vec![0.0f32; (PH + 1) * taps];
    for p in 0..=PH {
        let mut sum = 0.0;
        for k in 0..taps {
            let d = k as f64 - (HALF as f64 - 1.0) - p as f64 / PH as f64;
            let w = (std::f64::consts::PI * d / HALF as f64).cos() * 0.5 + 0.5;
            let w = if d.abs() >= HALF as f64 { 0.0 } else { w };
            let a = std::f64::consts::PI * d * cut;
            let v = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a } * w;
            table[p * taps + k] = v as f32;
            sum += v;
        }
        for k in 0..taps {
            table[p * taps + k] /= sum as f32;
        }
    }
    let n = (x.len() / ch) as i64;
    let m = (n as f64 / step).round() as usize;
    let mut out = vec![0.0; m * ch];
    for i in 0..m {
        let pos = i as f64 * step;
        let base = pos.floor() as i64;
        let ph = (pos - base as f64) * PH as f64;
        let (p, fr) = (ph as usize, ph.fract() as f32);
        for c in 0..ch {
            let mut acc = 0.0f32;
            for k in 0..taps {
                let j = base + k as i64 - (HALF - 1);
                if j >= 0 && j < n {
                    let w = table[p * taps + k] * (1.0 - fr) + table[(p + 1) * taps + k] * fr;
                    acc += x[j as usize * ch + c] * w;
                }
            }
            out[i * ch + c] = acc;
        }
    }
    out
}

fn stretch(x: &[f32], ch: usize, rate: u32, ratio: f64, semis: i32) -> Vec<f32> {
    let n = x.len() / ch;
    let want = (n as f64 * ratio).round() as usize;
    let mut out = vec![0.0f32; want * ch];
    let mut s = signalsmith_stretch::Stretch::preset_default(ch as u32, rate);
    s.set_transpose_factor_semitones(semis as f32, Some(8000.0 / rate as f32));
    if !s.exact(x, &mut out) {
        // too short to stretch: leave it as it is, padded to length
        let m = out.len().min(x.len());
        out[..m].copy_from_slice(&x[..m]);
    }
    out
}

/// Writes a 16-bit WAV.
pub fn write_wav(path: &Path, data: &[f32], ch: u16, rate: u32) -> std::io::Result<()> {
    let bytes = data.len() as u32 * 2;
    let mut v = Vec::with_capacity(44 + bytes as usize);
    v.extend(b"RIFF");
    v.extend((36 + bytes).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(ch.to_le_bytes());
    v.extend(rate.to_le_bytes());
    v.extend((rate * ch as u32 * 2).to_le_bytes());
    v.extend((ch * 2).to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(bytes.to_le_bytes());
    for s in data {
        v.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, v)
}

/// Finds the speed and first beat of a click file: (bpm, seconds of the first click).
pub fn detect_click(x: &[f32], ch: usize, rate: u32) -> Option<(f64, f64)> {
    let hop = (rate / 1000).max(1) as usize;
    let env: Vec<f32> = x.chunks(hop * ch).map(|c| c.iter().fold(0.0f32, |m, s| m.max(s.abs()))).collect();
    let top = env.iter().cloned().fold(0.0, f32::max);
    if top < 0.01 {
        return None;
    }
    let mut on = vec![];
    let mut quiet = 100;
    for (i, e) in env.iter().enumerate() {
        if *e > top * 0.25 {
            if quiet > 60 {
                on.push(i as f64 / 1000.0 * (hop as f64 * 1000.0 / rate as f64));
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    if on.len() < 8 {
        return None;
    }
    let mut d: Vec<f64> = on.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_by(f64::total_cmp);
    let med = d[d.len() / 2];
    // refine with a straight-line fit through all clicks that sit on the grid
    let (mut n, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut beat = 0.0;
    let mut prev = on[0];
    for (i, t) in on.iter().enumerate() {
        if i > 0 {
            let k = ((t - prev) / med).round();
            if ((t - prev) - k * med).abs() > med * 0.2 || k < 1.0 {
                continue;
            }
            beat += k;
            prev = *t;
        }
        n += 1.0;
        sx += beat;
        sy += t;
        sxx += beat * beat;
        sxy += beat * t;
    }
    if n < 6.0 {
        return None;
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    let mut bpm = 60.0 / slope;
    while bpm > 200.0 {
        bpm /= 2.0;
    }
    while bpm < 50.0 {
        bpm *= 2.0;
    }
    if (bpm - bpm.round()).abs() < 0.06 {
        bpm = bpm.round();
    } else {
        bpm = (bpm * 100.0).round() / 100.0;
    }
    Some((bpm, on[0]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(f: f64, rate: u32, secs: f64) -> Vec<f32> {
        (0..(rate as f64 * secs) as usize).map(|i| ((i as f64 * f * std::f64::consts::TAU / rate as f64).sin() * 0.5) as f32).collect()
    }
    fn freq(x: &[f32], rate: u32) -> f64 {
        let m = &x[x.len() / 4..x.len() * 3 / 4];
        let z = m.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        z as f64 / (m.len() as f64 / rate as f64)
    }
    #[test]
    fn rate_change_keeps_pitch_and_level() {
        let y = resample(&sine(1000.0, 48000, 1.0), 1, 48000, 44100);
        assert_eq!(y.len(), 44100);
        assert!((freq(&y, 44100) - 1000.0).abs() < 4.0);
        let p = y[2000..42000].iter().cloned().fold(0.0, f32::max);
        assert!((p - 0.5).abs() < 0.01, "{p}");
    }
    #[test]
    fn key_and_tempo_are_independent() {
        let x = sine(440.0, 44100, 3.0);
        let slow = stretch(&x, 1, 44100, 1.25, 0);
        assert_eq!(slow.len(), (x.len() as f64 * 1.25).round() as usize);
        assert!((freq(&slow, 44100) - 440.0).abs() < 6.0, "{}", freq(&slow, 44100));
        let up = stretch(&x, 1, 44100, 1.0, 12);
        assert_eq!(up.len(), x.len());
        assert!((freq(&up, 44100) - 880.0).abs() < 10.0, "{}", freq(&up, 44100));
    }
    #[test]
    fn finds_click_speed() {
        let rate = 44100;
        for bpm in [72.0, 98.0, 143.5] {
            let mut x = vec![0.0f32; rate * 40];
            let mut t = 0.31;
            while t < 39.0 {
                let at = (t * rate as f64) as usize;
                for i in 0..900 {
                    x[at + i] = ((i as f32) * 0.2).sin() * (1.0 - i as f32 / 900.0);
                }
                t += 60.0 / bpm;
            }
            let (b, o) = detect_click(&x, 1, rate as u32).unwrap();
            assert!((b - bpm).abs() < 0.05, "{b} vs {bpm}");
            assert!((o - 0.31).abs() < 0.004);
        }
    }
}
