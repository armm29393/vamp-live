//! Spoken cues ("Verse 1", "2", "3", "4"): recordings for English, the computer's own voices for other languages. A copy of
//! the app without recordings (`samples.rs`) has the computer speak English too.
use crate::model::*;
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::process::Command;
use std::sync::Arc;

pub type Voice = Arc<Vec<f32>>;

#[derive(Default, Clone)]
pub struct Voices {
    pub counts: Vec<Voice>,
    pub sections: HashMap<(Kind, u8), Voice>,
    /// words placed in a song by hand, always in English
    pub cues: HashMap<&'static str, Voice>,
}

/// One of the app's own recordings (mono, 16 bit, plain 44-byte header) at the player's rate.
pub fn recording(wav: &[u8], gain: f32, rate: u32) -> Vec<f32> {
    let from = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
    let x: Vec<f32> = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0 * gain).collect();
    let mut y = if from == rate { x } else { crate::sound::pcm::resample(&x, 1, from, rate) };
    y.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
    y
}
/// Where the loudest of what is said peaks.
pub const VOICE_TOP: f32 = 0.85;
/// Are there recordings in this copy of the app?
pub fn has_recordings() -> bool {
    !crate::sound::samples::VOICE.is_empty()
}
fn said(what: &str, rate: u32) -> Option<Voice> {
    // the recordings peak near 0.5; this brings them level with the computer voices
    crate::sound::samples::VOICE.iter().find(|v| v.0 == what).map(|v| Arc::new(recording(v.1, 1.7, rate)))
}
/// Numbers and names nobody recorded: a short tone for a count, the bare name for "Verse 7".
fn recorded(wanted: &[(Kind, u8)], rate: u32) -> Voices {
    let name = |k: Kind, n: u8| said(&format!("{} {n}", k.title()), rate).filter(|_| n > 0).or_else(|| said(k.title(), rate));
    Voices {
        counts: (1..=13).map(|n| said(&n.to_string(), rate).unwrap_or_else(|| tone(n, rate))).collect(),
        sections: wanted.iter().filter_map(|(k, n)| Some(((*k, *n), name(*k, *n)?))).collect(),
        cues: HashMap::new(),
    }
}

#[cfg(not(windows))]
const PREF: [&str; 9] = ["Samantha", "Kanya", "Mónica", "Thomas", "Jacques", "Luciana", "Damayanti", "Yuna", "Kathy"];

#[cfg(windows)]
use crate::system::win::voice_for;
#[cfg(not(windows))]
fn voice_for(lang: &str) -> Option<String> {
    // asking takes a second, so what was found is remembered; a language without a voice may get one while the app runs
    static FOUND: parking_lot::Mutex<Vec<(String, String)>> = parking_lot::Mutex::new(vec![]);
    if let Some(f) = FOUND.lock().iter().find(|f| f.0 == lang) {
        return Some(f.1.clone());
    }
    let out = Command::new("say").args(["-v", "?"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let names: Vec<String> =
        text.lines().filter_map(|l| l.split('#').next()?.trim_end().strip_suffix(lang).map(|n| n.trim().to_string())).collect();
    let voice = PREF.iter().find(|p| names.iter().any(|n| n == *p)).map(|p| p.to_string()).or_else(|| names.into_iter().next())?;
    FOUND.lock().push((lang.into(), voice.clone()));
    Some(voice)
}

fn word(lang: &str, k: Kind) -> &'static str {
    use Kind::*;
    let t = match lang {
        "th_TH" => return k.thai(),
        "es_ES" => match k {
            Verse => "Verso",
            Chorus => "Coro",
            PreChorus => "Pre coro",
            PostChorus => "Post coro",
            Bridge => "Puente",
            Ending => "Final",
            Interlude => "Interludio",
            _ => "",
        },
        "fr_FR" => match k {
            Verse => "Couplet",
            Chorus => "Refrain",
            PreChorus => "Pré refrain",
            Bridge => "Pont",
            Ending => "Fin",
            Interlude => "Interlude",
            _ => "",
        },
        "pt_BR" => match k {
            Verse => "Verso",
            Chorus => "Refrão",
            PreChorus => "Pré refrão",
            Bridge => "Ponte",
            Ending => "Final",
            Interlude => "Interlúdio",
            _ => "",
        },
        "id_ID" => match k {
            Verse => "Bait",
            Chorus => "Reff",
            Bridge => "Bridge",
            Ending => "Akhir",
            _ => "",
        },
        "ko_KR" => match k {
            Verse => "벌스",
            Chorus => "코러스",
            PreChorus => "프리코러스",
            Bridge => "브릿지",
            Intro => "인트로",
            Outro => "아웃트로",
            Ending => "엔딩",
            Interlude => "간주",
            _ => "",
        },
        _ => "",
    };
    if t.is_empty() {
        k.title()
    } else {
        t
    }
}
fn number(lang: &str, n: usize) -> String {
    let l: [&str; 13] = match lang {
        "th_TH" => ["หนึ่ง", "สอง", "สาม", "สี่", "ห้า", "หก", "เจ็ด", "แปด", "เก้า", "สิบ", "สิบเอ็ด", "สิบสอง", "สิบสาม"],
        _ => ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13"],
    };
    l[(n - 1).min(12)].into()
}

/// Has the computer say it into a WAV file. `speed` is in words a minute.
#[cfg(not(windows))]
fn say(voice: &str, text: &str, speed: u32, to: &std::path::Path) -> bool {
    Command::new("say")
        .args(["-v", voice, "-r", &speed.to_string(), "--file-format=WAVE", "--data-format=LEI16@22050", "-o"])
        .arg(to)
        .arg(text)
        .status()
        .is_ok_and(|s| s.success())
}
#[cfg(windows)]
fn say(voice: &str, text: &str, speed: u32, to: &std::path::Path) -> bool {
    // an unhurried voice says about 180 words a minute
    crate::system::win::speak(voice, text, speed as f64 / 180.0, to)
}
/// The file a word is kept in once this voice has said it.
fn kept(voice: &str, text: &str, speed: u32) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (voice, text, speed).hash(&mut h);
    let dir = data_dir().join("voices");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("{:016x}.wav", h.finish())))
}
fn passing(f: &std::path::Path) -> PathBuf {
    f.with_extension(format!("{}.wav", new_id()))
}
/// The middle of every silence between two words.
#[cfg(not(windows))]
fn pauses(x: &[f32], rate: u32) -> Vec<usize> {
    let quiet = x.iter().fold(0.0f32, |m, s| m.max(s.abs())) * 0.02;
    let mut last = None;
    let loud = x.iter().enumerate().filter(|s| s.1.abs() > quiet).map(|s| s.0);
    loud.filter_map(|i| last.replace(i).filter(|l| i - l > rate as usize * 2 / 5).map(|l| (l + i) / 2)).collect()
}
/// Has the Mac say many words in one go and parts them, as starting to speak takes longer than the word. What is still
/// missing after this is said by itself in `speak`.
#[cfg(not(windows))]
fn ahead(voice: &str, words: &[String], speed: u32) -> Option<()> {
    let new: Vec<(&str, PathBuf)> = words.iter().filter_map(|w| Some((w.as_str(), kept(voice, w, speed)?))).filter(|w| !w.1.exists()).collect();
    let all = passing(&new.first()?.1);
    let text = new.iter().map(|w| w.0).collect::<Vec<_>>().join("\n[[slnc 700]]\n");
    let heard = say(voice, &text, speed, &all).then(|| crate::sound::pcm::decode(&all).ok()).flatten();
    let _ = std::fs::remove_file(&all);
    let (x, ch, r) = heard?;
    let x: Vec<f32> = x.chunks_exact(ch).map(|c| c[0]).collect();
    let cuts: Vec<usize> = [0].into_iter().chain(pauses(&x, r)).chain([x.len()]).collect();
    // as many as there should be, or nobody knows which is which
    for ((_, f), c) in new.iter().zip(cuts.windows(2)).filter(|_| cuts.len() == new.len() + 1) {
        let tmp = passing(f);
        crate::sound::pcm::write_wav(&tmp, &x[c[0]..c[1]], 1, r).and_then(|_| std::fs::rename(&tmp, f)).ok()?;
    }
    Some(())
}
/// On Windows a word takes no time to speak of.
#[cfg(windows)]
fn ahead(_: &str, _: &[String], _: u32) -> Option<()> {
    None
}
fn speak(voice: &str, text: &str, speed: u32, rate: u32) -> Option<Voice> {
    let f = kept(voice, text, speed)?;
    if !f.exists() {
        let tmp = passing(&f);
        if !say(voice, text, speed, &tmp) {
            return None;
        }
        std::fs::rename(tmp, &f).ok()?;
    }
    let (x, ch, r) = crate::sound::pcm::decode(&f).ok()?;
    let mono: Vec<f32> = x.chunks_exact(ch).map(|c| c[0]).collect();
    let top = mono.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if top < 0.01 {
        return None;
    }
    // the word has to land on the beat, so the silence before it goes
    let a = mono.iter().position(|s| s.abs() > top * 0.06)?.saturating_sub(60);
    let b = mono.iter().rposition(|s| s.abs() > top * 0.02)? + 1;
    let mut y = crate::sound::pcm::resample(&mono[a..b], 1, r, rate);
    y.iter_mut().for_each(|s| *s *= 0.85 / top);
    Some(Arc::new(y))
}

/// Falls back to short tones where the computer has no voice for the language.
fn tone(n: usize, rate: u32) -> Voice {
    let f = if n == 1 { 1175.0 } else { 880.0 };
    let len = rate as usize / 8;
    Arc::new(
        (0..len)
            .map(|i| (i as f32 * f * std::f32::consts::TAU / rate as f32).sin() * 0.5 * (1.0 - i as f32 / len as f32))
            .collect(),
    )
}

/// How fast the computer counts, and says names.
const PACE: [u32; 2] = [260, 230];
/// Everything the given section names need. Runs on a worker thread.
pub fn build(lang: &str, wanted: &[(Kind, u8)], rate: u32) -> Voices {
    // the computer speaks to one at a time: whoever comes next finds the words already said
    static SPEAKING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _turn = (lang != RECORDED || !has_recordings()).then(|| SPEAKING.lock());
    let v = match lang {
        RECORDED if has_recordings() => recorded(wanted, rate),
        RECORDED => spoken(ENGLISH, wanted, rate),
        _ => spoken(lang, wanted, rate),
    };
    Voices { cues: cues(rate), ..v }
}
/// Any English voice this computer has, the American one first.
fn english() -> Option<String> {
    [ENGLISH, "en_GB", "en_AU", "en_CA", "en_IN"].into_iter().find_map(voice_for)
}
fn cues(rate: u32) -> HashMap<&'static str, Voice> {
    use rayon::prelude::*;
    if has_recordings() {
        return CUE_WORDS.iter().filter_map(|w| Some((w.1, said(w.1, rate)?))).collect();
    }
    let Some(voice) = english() else { return HashMap::new() };
    ahead(&voice, &CUE_WORDS.map(|w| w.1.to_string()), PACE[1]);
    CUE_WORDS.par_iter().filter_map(|w| Some((w.1, speak(&voice, w.1, PACE[1], rate)?))).collect()
}
fn spoken(lang: &str, wanted: &[(Kind, u8)], rate: u32) -> Voices {
    use rayon::prelude::*;
    // no voice for this language on this computer: English is better than an English voice reading Thai
    let (lang, voice) = match voice_for(lang) {
        Some(v) => (lang, v),
        None if has_recordings() => return recorded(wanted, rate),
        None => match english() {
            Some(v) => (ENGLISH, v),
            // not even that one: tones for the counts, and no names
            None => return recorded(wanted, rate),
        },
    };
    let counts: Vec<String> = (1..=13).map(|n| number(lang, n)).collect();
    let said = wanted.iter().filter(|(k, _)| *k != Kind::Blank && *k != Kind::CountOff);
    let (which, names): (Vec<(Kind, u8)>, Vec<String>) = said
        .map(|(k, n)| ((*k, *n), if *n > 0 { format!("{} {}", word(lang, *k), number(lang, *n as usize)) } else { word(lang, *k).into() }))
        .unzip();
    rayon::join(|| ahead(&voice, &counts, PACE[0]), || ahead(&voice, &names, PACE[1]));
    Voices {
        counts: counts.par_iter().enumerate().map(|(i, t)| speak(&voice, t, PACE[0], rate).unwrap_or_else(|| tone(i + 1, rate))).collect(),
        sections: which.par_iter().zip(&names).filter_map(|(w, t)| Some((*w, speak(&voice, t, PACE[1], rate)?))).collect(),
        cues: HashMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(windows))]
    #[test]
    fn words_are_parted_where_it_is_silent() {
        let word = |n: usize| (0..n).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect::<Vec<f32>>();
        // a breath inside a name is no end of it, and neither is the noise a voice may leave behind
        let l = [vec![0.0; 300], word(100), vec![0.001; 300], word(80), vec![0.004; 600], word(50), vec![0.0; 500], word(20)].concat();
        assert_eq!(pauses(&l, 1000), [1079, 1679]);
        assert!(pauses(&[0.0; 900], 1000).is_empty() && pauses(&[], 1000).is_empty());
    }
    /// By the recordings, or by the computer's own voice in a copy of the app without them.
    #[test]
    fn every_word_can_be_said() {
        let all: Vec<(Kind, u8)> = KINDS.iter().flat_map(|k| [(*k, 0), (*k, 1), (*k, 9)]).collect();
        // the computer takes its time over every word, and says it the same at every rate
        for rate in if has_recordings() { vec![44100, 48000, 96000] } else { vec![48000] } {
            let v = build(RECORDED, &all, rate);
            assert_eq!((v.cues.len(), v.counts.len()), (CUE_WORDS.len(), 13));
            for (k, n) in &all {
                assert_eq!(v.sections.contains_key(&(*k, *n)), !matches!(k, Kind::Blank | Kind::CountOff), "{k:?}");
            }
            // starts at once, lasts a sensible time, is loud but clean
            for x in v.cues.values().chain(v.sections.values()).chain(&v.counts[..7]) {
                let top = x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let first = x.iter().position(|s| s.abs() > top * 0.05).unwrap();
                assert!((0.5..0.96).contains(&top) && first < rate as usize / 200, "{top} {first}");
                let secs = x.len() as f32 / rate as f32;
                assert!((if has_recordings() { 0.25..1.3 } else { 0.15..1.6 }).contains(&secs), "{secs}");
            }
            // "Verse 9" was never recorded, so it is just "Verse"
            assert_eq!(v.sections[&(Kind::Verse, 9)] == v.sections[&(Kind::Verse, 0)], has_recordings());
            assert_ne!(v.sections[&(Kind::Verse, 1)], v.sections[&(Kind::Verse, 0)]);
        }
    }
}
