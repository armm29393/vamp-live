//! The picture of a song without a recording: its click and its pad, drawn from the sounds the player uses.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Frames to a point of this picture. Finer than that of a recording, as a click is over in a moment.
pub const FINE: usize = 256;
/// How high the pad stands under a click, and by itself. Drawn as loud as it is it would hide the softer clicks.
const PAD: (f32, f32) = (0.22, 0.55);

/// The sounds a picture is made of, each by the loudest of every `FINE` frames.
#[derive(Default)]
pub struct Tops {
    clicks: HashMap<(usize, u32), Arc<[Vec<f32>; 4]>>,
    pads: HashMap<(usize, u8, u32), Arc<Vec<f32>>>,
}
fn tops(l: &[f32]) -> Vec<f32> {
    l.chunks(FINE).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect()
}

impl App {
    /// Each click where the player has it and as high as its fader stands, the pad as a band behind them.
    pub(super) fn drawn(&mut self, i: usize) -> Arc<Vec<u8>> {
        let Some(s) = self.set.songs.get(i) else { return Default::default() };
        let rate = self.audio.rate;
        let sound = s.click_sound.unwrap_or(self.st.click_sound);
        let pad = Some(self.pad_id(s)).filter(|id| s.pad_on && self.pads.contains_key(id));
        let vols = s.click_levels();
        let mut h = DefaultHasher::new();
        (s.click, sound, rate, pad, s.bpm.to_bits(), s.duration.to_bits()).hash(&mut h);
        vols.iter().flatten().for_each(|v| v.to_bits().hash(&mut h));
        s.tempos.iter().for_each(|t| (t.time.to_bits(), t.bpm.to_bits(), t.num, t.den).hash(&mut h));
        s.sections.iter().for_each(|x| (x.start.to_bits(), x.end.to_bits()).hash(&mut h));
        let sig = h.finish() as usize;
        if let Some((_, v)) = self.waves.get(&s.id).filter(|w| w.0 == sig) {
            return v.clone();
        }
        let mut out = vec![0.0f32; (s.duration * s.ratio() * rate as f64).max(0.0) as usize / FINE + 1];
        if let Some(id) = pad {
            let l = &self.pads[&id].l;
            let t = self.tops.pads.entry(id).or_insert_with(|| {
                let t = tops(l);
                // a low note takes longer than one point to swing up and down
                Arc::new((0..t.len()).map(|k| t[k.saturating_sub(2)..(k + 3).min(t.len())].iter().fold(0.0f32, |m, v| m.max(*v))).collect())
            });
            let top = t.iter().fold(1e-6f32, |m, v| m.max(*v));
            let high = if s.click { PAD.0 } else { PAD.1 } / top;
            // it goes round by itself, however long the song is
            out.iter_mut().enumerate().for_each(|(n, o)| *o = t[n * FINE % l.len() / FINE] * high);
        }
        if s.click {
            let c = match self.tops.clicks.get(&(sound, rate)) {
                Some(c) => c.clone(),
                None => {
                    // an accent may be the quieter recording of the two. Its height tells which click it is, so each kind is as
                    // high as its volume and only the shape is that of the sound
                    let c = Arc::new(self.clicks(sound).map(|v| {
                        let t = tops(&v);
                        let top = t.iter().fold(1e-6f32, |m, v| m.max(*v));
                        t.into_iter().map(|v| v / top).collect()
                    }));
                    self.tops.clicks.insert((sound, rate), c.clone());
                    c
                }
            };
            let s = &self.set.songs[i];
            for (at, level) in compile(s, &[], rate, &self.voices, None).elems.iter().flat_map(|e| &e.clicks) {
                let (meter, l) = click_for(*level, &vols);
                let from = (*at).max(0) as usize / FINE;
                out.iter_mut().skip(from).zip(&c[l]).for_each(|(o, v)| *o = o.max(v * vols[meter][l]));
            }
        }
        let v = Arc::new(out.into_iter().map(|v| (v * 255.0) as u8).collect::<Vec<_>>());
        self.waves.insert(self.set.songs[i].id, (sig, v.clone()));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The picture of a click shows what comes out of the player: a stroke for every click, where it is heard, as high as its
    /// fader stands.
    #[test]
    fn a_click_looks_as_it_sounds() {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), ..Default::default() }));
        // where something begins after a silence, and how high it gets
        let strokes = |l: &[f32]| {
            let mut out: Vec<(usize, f32)> = vec![];
            let mut quiet = 9;
            for (n, v) in l.iter().enumerate() {
                if *v < 0.01 {
                    quiet += 1;
                    continue;
                }
                if quiet > 3 {
                    out.push((n, 0.0));
                }
                quiet = 0;
                let o = out.last_mut().unwrap();
                o.1 = o.1.max(*v);
            }
            out
        };
        let none = [false; 4];
        // each with what a bar looks like
        for (num, den, bpm, vols, off, bar) in [
            (4, 4, 120.0, [1.0, 0.8, 0.0, 0.0], none, vec![1.0, 0.8, 0.8, 0.8]),
            (2, 4, 97.0, [0.9, 0.7, 0.5, 0.3], none, vec![0.9, 0.3, 0.5, 0.3, 0.7, 0.3, 0.5, 0.3]),
            (6, 8, 75.0, [1.0, 0.8, 0.6, 0.0], none, vec![1.0, 0.6, 0.6, 0.8, 0.6, 0.6]),
            (3, 4, 138.0, [1.0, 0.8, 0.6, 0.0], [false, true, false, false], vec![1.0, 0.6, 0.6, 0.6]),
            (4, 4, 138.0, [1.0, 0.8, 0.0, 0.0], [true, false, false, false], vec![0.8; 4]),
        ] {
            let mut s = Song { pad_on: false, voice_guide: false, bpm, click_sound: Some(8), ..Song::click_pad() };
            s.id = new_id();
            (s.tempos[0].bpm, s.tempos[0].num, s.tempos[0].den) = (bpm, num, den);
            (s.click_vols, s.click_vols_8, s.click_off, s.click_off_8) = (vols, vols, off, off);
            s.fit_bare();
            let len = s.duration;
            a.set = Setlist { songs: vec![s], ..Default::default() };
            a.tick();
            let seen: Vec<f32> = a.drawn(0).iter().map(|v| *v as f32 / 255.0).collect();
            assert!((seen.len() as f64 * FINE as f64 / a.audio.rate as f64 - len).abs() < 0.02);
            let (x, _) = a.bounce_for(0, len);
            let heard = strokes(&x.chunks(FINE * 2).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect::<Vec<_>>());
            let seen = strokes(&seen);
            assert_eq!((seen.len(), heard.len()), (bar.len() * 4, bar.len() * 4), "{num}/{den}");
            for (n, (s, h)) in seen.iter().zip(&heard).enumerate() {
                assert!(s.0.abs_diff(h.0) <= 1 && (s.1 - bar[n % bar.len()]).abs() < 0.01, "{num}/{den}, click {n}: {s:?} seen, {h:?} heard");
            }
        }
        // a pad is a band of its own, under the clicks and by itself
        a.set.songs[0].pad_on = true;
        let t = Instant::now();
        while a.song_pad().is_none() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 20);
        }
        let v = a.drawn(0);
        assert!(v.iter().all(|v| *v > 10) && v.iter().any(|v| *v > 150));
        a.set.songs[0].click = false;
        let v = a.drawn(0);
        assert_eq!(v.iter().max(), Some(&((PAD.1 * 255.0) as u8)));
        // it swells and fades where the pad does, compared over tenths of a second
        let l = &a.song_pad().unwrap().l;
        let per = a.audio.rate as usize / FINE / 10;
        let top = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        for (n, (seen, heard)) in v.chunks(per).zip(l.chunks(per * FINE)).enumerate() {
            let (seen, heard) = (*seen.iter().max().unwrap() as f32 / 255.0 / PAD.1, heard.iter().fold(0.0f32, |m, v| m.max(v.abs())) / top);
            assert!((seen - heard).abs() < 0.12, "{n}: {seen} seen, {heard} heard");
        }
        a.set.songs[0].pad_on = false;
        assert!(a.drawn(0).iter().all(|v| *v == 0), "nothing to hear, nothing to see");
    }
}
