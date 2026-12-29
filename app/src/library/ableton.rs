//! Opening an Ableton Live project: the arrangement's audio is laid out in files of its own, cuts,
//! fades and volume moves included, and its locators become the song's sections. The project and
//! its samples are only read.
use crate::library::kit;
use crate::model::*;
use crate::library::stems::{self, Progress, Stem};
use rayon::prelude::*;
use roxmltree::Node;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

/// What a project says about the song, next to its audio.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub tempos: Vec<Tempo>,
    pub sections: Vec<Section>,
    pub autos: Vec<AutoCue>,
    pub secs: f64,
    /// the key, whether the music fades at the end, and the song's own level, where that is known
    pub key: Option<(u8, bool)>,
    pub end_fade: bool,
    pub master: Option<f32>,
    /// things worth knowing before importing, in Thai and English
    pub notes: Vec<Msg>,
    /// where the laid-out audio waits until it is imported
    pub dir: PathBuf,
}

impl Plan {
    /// From the Playback app, which needs no files made for it, rather than from an Ableton project.
    pub fn theirs(&self) -> bool {
        self.dir.as_os_str().is_empty()
    }
}

/// Audio made here lives in this folder until a song takes it over.
pub fn made_dir() -> PathBuf {
    data_dir().join("ableton")
}
pub fn is_project(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("als")) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}
/// The newest project lying in a folder. Live's own backups are one level down.
pub fn in_folder(dir: &Path) -> Option<PathBuf> {
    let l = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| is_project(p));
    l.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

// ---------- reading the project ----------
fn at<'a, 'i>(n: Node<'a, 'i>, path: &str) -> Option<Node<'a, 'i>> {
    path.split('/').try_fold(n, |n, t| n.children().find(|c| c.has_tag_name(t)))
}
fn text<'a>(n: Node<'a, '_>, path: &str) -> Option<&'a str> {
    at(n, path)?.attribute("Value")
}
fn num(n: Node, path: &str) -> Option<f64> {
    text(n, path)?.parse().ok().filter(|v: &f64| v.is_finite())
}
fn truth(n: Node, path: &str, or: bool) -> bool {
    text(n, path).map_or(or, |v| v == "true")
}
pub type Points = Vec<(f64, f64)>;
/// Every automated control of a track: its number and its (beat, value) points.
fn moves(track: Node) -> HashMap<String, Points> {
    let Some(l) = at(track, "AutomationEnvelopes/Envelopes") else { return HashMap::new() };
    l.children()
        .filter_map(|e| {
            let id = text(e, "EnvelopeTarget/PointeeId")?.to_string();
            let p: Points = at(e, "Automation/Events")?
                .children()
                .filter_map(|x| {
                    let v = match x.attribute("Value")? {
                        "true" => 1.0,
                        "false" => 0.0,
                        v => v.parse().ok()?,
                    };
                    Some((x.attribute("Time")?.parse().ok()?, v))
                })
                .collect();
            Some((id, p))
        })
        .collect()
}
/// Straight lines between points.
fn value(p: &[(f64, f64)], x: f64) -> f64 {
    let i = p.partition_point(|q| q.0 <= x);
    match (i.checked_sub(1).map(|i| p[i]), p.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-9),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        _ => 1.0,
    }
}
/// Turns beats into seconds, through every tempo change.
pub struct Clock(pub Points);
impl Clock {
    pub fn secs(&self, beat: f64) -> f64 {
        let part = |a: f64, b: f64| {
            // the speed moves in a straight line over the beats
            let (v, w) = (value(&self.0, a + 1e-9), value(&self.0, b - 1e-9));
            if (v - w).abs() < 1e-6 { (b - a) * 60.0 / v } else { (b - a) * 60.0 * (w / v).ln() / (w - v) }
        };
        let end = beat.abs();
        let mut l: Vec<f64> = self.0.iter().map(|p| p.0).filter(|t| *t > 0.0 && *t < end).collect();
        l.push(end);
        let mut from = 0.0;
        let mut s = 0.0;
        for t in l {
            if t > from {
                s += part(from, t);
                from = t;
            }
        }
        s * beat.signum()
    }
}

/// Tempo and meter, a bar at a time, and where every bar starts. Meters are (beat, beats in a bar, unit).
pub fn bars(clock: &Clock, meters: &[(f64, u8, u8)], secs: f64) -> (Vec<Tempo>, Vec<f64>) {
    let (mut tempos, mut lines): (Vec<Tempo>, _) = (vec![], vec![]);
    let (mut beat, mut n) = (0.0, 0);
    while clock.secs(beat) < secs && n < 20_000 {
        let (num, den) = meters.iter().rfind(|m| m.0 <= beat + 1e-6).or(meters.first()).map_or((4, 4), |m| (m.1, m.2));
        let bar = num as f64 * 4.0 / den as f64;
        let (a, b) = (clock.secs(beat), clock.secs(beat + bar));
        let bpm = bar * 60.0 / (b - a);
        let bpm = if (bpm - bpm.round()).abs() < 1e-6 { bpm.round() } else { bpm };
        if tempos.last().is_none_or(|t| (t.num, t.den) != (num, den) || (t.bpm - bpm).abs() > 0.01) {
            tempos.push(Tempo { time: a, bpm, num, den });
        }
        lines.push(a);
        beat += bar;
        n += 1;
    }
    (tempos, lines)
}

/// One stretch of a file on the timeline, in seconds. `turns` are (song, file) times; the file
/// runs in straight lines between them.
#[derive(Debug, Clone)]
struct Piece {
    file: Option<PathBuf>,
    name: String,
    turns: Points,
    gain: f64,
    fade: (f64, f64),
}
#[derive(Debug)]
struct Lane {
    name: String,
    on: bool,
    vol: f32,
    pan: f32,
    /// volume and on/off moves: (beat, gain)
    ride: Vec<Points>,
    pieces: Vec<Piece>,
    /// why it can't be laid out
    bad: Option<Msg>,
}

fn find(als: &Path, r: Node) -> (Option<PathBuf>, String) {
    let (full, near) = (text(r, "Path").unwrap_or(""), text(r, "RelativePath").unwrap_or(""));
    let dir = als.parent().unwrap_or(Path::new("."));
    let name = [full, near].iter().filter_map(|p| p.rsplit(['/', '\\']).next()).find(|n| !n.is_empty()).unwrap_or("?").to_string();
    let l = [PathBuf::from(full), dir.join(near), dir.join("Samples/Imported").join(&name), dir.join("Samples/Recorded").join(&name), dir.join(&name)];
    (l.into_iter().find(|p| p.is_file()), name)
}
fn piece(als: &Path, c: Node, clock: &Clock) -> Result<Option<Piece>, Msg> {
    if truth(c, "Disabled", false) {
        return Ok(None);
    }
    let (Some(b0), Some(b1), Some(l0)) = (num(c, "CurrentStart"), num(c, "CurrentEnd"), num(c, "Loop/LoopStart")) else { return Ok(None) };
    // nothing plays before the start of the arrangement
    let cut = (-b0).max(0.0);
    if b1 - b0 - cut < 1e-6 {
        return Ok(None);
    }
    let Some(f) = at(c, "SampleRef/FileRef") else { return Ok(None) };
    let (file, name) = find(als, f);
    let l1 = num(c, "Loop/LoopEnd").unwrap_or(f64::MAX);
    let from = l0 + num(c, "Loop/StartRelative").unwrap_or(0.0);
    let pitch = num(c, "PitchCoarse").unwrap_or(0.0) + num(c, "PitchFine").unwrap_or(0.0) / 100.0;
    let start = clock.secs(b0 + cut);
    let mut turns = vec![];
    if truth(c, "IsWarped", false) {
        let mut m: Points = at(c, "WarpMarkers").into_iter().flat_map(|w| w.children()).filter_map(|w| Some((w.attribute("BeatTime")?.parse().ok()?, w.attribute("SecTime")?.parse().ok()?))).collect();
        m.sort_by(|a, b| a.0.total_cmp(&b.0));
        if m.len() < 2 {
            return Ok(None);
        }
        let file_at = |b: f64| {
            let i = m.partition_point(|q| q.0 <= b).clamp(1, m.len() - 1);
            let (p, q) = (m[i - 1], m[i]);
            p.1 + (b - p.0) * (q.1 - p.1) / (q.0 - p.0).max(1e-9)
        };
        // where the content jumps back to the start of its loop, a new line begins
        let round = truth(c, "Loop/LoopOn", false) && l1 - l0 > 1e-3;
        let mut stops: Vec<f64> = (0..=((b1 - b0) as usize)).map(|k| k as f64).chain([cut, b1 - b0]).filter(|b| *b >= cut).collect();
        stops.extend(m.iter().map(|q| q.0 - from).filter(|b| *b > cut && *b < b1 - b0));
        if round {
            let mut b = l1 - from;
            while b < b1 - b0 && stops.len() < 100_000 {
                stops.push(b);
                b += l1 - l0;
            }
        }
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let lap = |b: f64| if round && from + b > l1 { l0 + (from + b - l0).rem_euclid(l1 - l0) } else { from + b };
        let mut stretched = pitch != 0.0;
        for w in stops.windows(2) {
            let (a, len) = (lap(w[0] + 1e-7) - 1e-7, w[1] - w[0]);
            let (s0, s1, f0, f1) = (clock.secs(b0 + w[0]), clock.secs(b0 + w[1]), file_at(a), file_at(a + len));
            stretched |= s1 - s0 > 0.05 && ((f1 - f0) / (s1 - s0) - 1.0).abs() > 0.003;
            turns.extend([(s0, f0), (s1, f1)]);
        }
        if stretched {
            return Err(msg!("มีคลิปที่ Ableton ยืดเสียงไว้ (Warp) ให้ส่งออกแทร็กนี้จาก Ableton", "Ableton stretches a clip here (Warp); export this track from Ableton"));
        }
    } else {
        let end = clock.secs(b1);
        let speed = 2f64.powf(pitch / 12.0);
        let skip = (start - clock.secs(b0)) * speed;
        turns = vec![(start, from + skip), (end, from + skip + (end - start) * speed)];
    }
    let fade = |k: &str| if truth(c, "Fade", true) { num(c, k).unwrap_or(0.0).max(0.0) } else { 0.0 };
    Ok(Some(Piece { file, name, turns, gain: num(c, "SampleVolume").unwrap_or(1.0), fade: (if cut > 0.0 { 0.0 } else { fade("Fades/FadeInLength") }, fade("Fades/FadeOutLength")) }))
}

/// "Pre-Chorus 2" and "Pre-Chirus" to a section kind and number.
pub fn section_kind(name: &str) -> Option<(Kind, u8)> {
    let low = name.to_lowercase();
    let n: String = low.chars().skip_while(|c| !c.is_alphabetic()).collect();
    let digits: String = n.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    let word: String = n.chars().take_while(|c| !c.is_ascii_digit()).filter(|c| !c.is_ascii() || c.is_alphabetic()).collect();
    let word = word.trim().to_string();
    if word.is_empty() {
        return None;
    }
    let number = digits.parse().unwrap_or(0);
    const MORE: [(&str, Kind); 24] = [
        ("count", Kind::CountOff), ("countin", Kind::CountOff), ("countdown", Kind::CountOff), ("v", Kind::Verse), ("vs", Kind::Verse), ("pre", Kind::PreChorus), ("pc", Kind::PreChorus),
        ("c", Kind::Chorus), ("ch", Kind::Chorus), ("hook", Kind::Chorus), ("post", Kind::PostChorus), ("b", Kind::Bridge), ("br", Kind::Bridge), ("inst", Kind::Instrumental), ("music", Kind::Instrumental),
        ("break", Kind::Breakdown), ("turn", Kind::Turnaround), ("end", Kind::Ending), ("coda", Kind::Ending), ("prehook", Kind::PreChorus), ("พรีคอรัส", Kind::PreChorus), ("คอรัส", Kind::Chorus), ("ร้อง", Kind::Verse), ("จบ", Kind::Ending),
    ];
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || !c.is_ascii()).filter(|c| *c != ' ').collect::<String>();
    let all: Vec<(String, Kind)> = KINDS.iter().filter(|k| **k != Kind::Blank).flat_map(|k| [(plain(k.title()), *k), (plain(k.thai()), *k)]).chain(MORE.iter().map(|m| (m.0.to_string(), m.1))).collect();
    if let Some(k) = all.iter().find(|a| a.0 == word) {
        return Some((k.1, number));
    }
    // a slip of the finger in a long enough word
    let best = all.iter().filter(|a| a.0.chars().count() >= 4).map(|a| (apart(&a.0, &word), a)).min_by_key(|x| x.0)?;
    if best.0 <= 1 + (word.chars().count() >= 9) as usize && word.chars().count() >= 4 {
        return Some((best.1 .1, number));
    }
    // "Chorus Big", "Verse A"
    let first = plain(n.split(|c: char| !c.is_alphanumeric()).next().unwrap_or(""));
    all.iter().find(|a| a.0.chars().count() >= 3 && a.0 == first).map(|k| (k.1, number))
}
/// How many letters have to change to get from one word to the other.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let v = (last + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], v);
        }
    }
    row[b.len()]
}
/// Locators that sit where the spoken cue starts, while all others sit where it ends, were put
/// one cue too early. Returns the names of those it moved.
fn follow_cues(marks: &mut [(f64, String)], cues: &[(f64, f64)]) -> Vec<String> {
    let near = |a: f64, b: f64| (a - b).abs() < 0.02;
    let good = |m: f64| cues.iter().any(|c| near(c.1, m));
    let fine = marks.iter().filter(|m| good(m.0)).count();
    let mut out = vec![];
    let taken: Vec<f64> = marks.iter().map(|m| m.0).collect();
    for m in marks.iter_mut().skip(1) {
        let to = cues.iter().find(|c| near(c.0, m.0) && c.1 - c.0 <= 8.0).map(|c| c.1);
        if let Some(to) = to.filter(|t| !good(m.0) && fine >= 2 && !taken.iter().any(|x| near(*x, *t))) {
            m.0 = to;
            out.push(m.1.trim().to_string());
        }
    }
    out
}

fn parse(als: &Path) -> Option<(Vec<Lane>, Clock, Plan)> {
    let raw = std::fs::read(als).ok()?;
    let mut xml = String::new();
    // far beyond any real project, so a broken file can't fill the memory
    flate2::read::GzDecoder::new(&raw[..]).take(1 << 30).read_to_string(&mut xml).ok()?;
    let doc = roxmltree::Document::parse(&xml).ok()?;
    let set = at(doc.root_element(), "LiveSet")?;
    let main = at(set, "MainTrack").or(at(set, "MasterTrack"))?;
    let mix = at(main, "DeviceChain/Mixer")?;
    let ride = moves(main);
    let moved = |what: &str| at(mix, what).and_then(|n| at(n, "AutomationTarget")).and_then(|t| ride.get(t.attribute("Id")?)).filter(|p| !p.is_empty()).cloned();
    let mut speed = moved("Tempo").or(num(mix, "Tempo/Manual").map(|b| vec![(0.0, b)]))?;
    speed.iter_mut().for_each(|p| p.1 = p.1.clamp(20.0, 999.0));
    let clock = Clock(speed);
    let meters = moved("TimeSignature").or(num(mix, "TimeSignature/Manual").map(|b| vec![(0.0, b)])).unwrap_or(vec![(0.0, 201.0)]);

    // groups pass their volume and switch on to what is in them
    let tracks: Vec<Node> = at(set, "Tracks")?.children().filter(|n| n.is_element()).collect();
    let own = |t: Node| (truth(t, "DeviceChain/Mixer/Speaker/Manual", true), num(t, "DeviceChain/Mixer/Volume/Manual").unwrap_or(1.0), text(t, "TrackGroupId").unwrap_or("-1").to_string());
    let groups: HashMap<&str, _> = tracks.iter().filter(|t| t.has_tag_name("GroupTrack")).filter_map(|t| Some((t.attribute("Id")?, own(*t)))).collect();
    let (mut lanes, mut marks, mut plan) = (vec![], vec![], Plan::default());
    let (mut cues, mut clicks, mut lost, mut dry) = (vec![], vec![], vec![], vec![]);
    for t in &tracks {
        let name = text(*t, "Name/EffectiveName").or(text(*t, "Name/UserName")).unwrap_or("").to_string();
        let clips: Vec<Node> = at(*t, "DeviceChain/MainSequencer")
            .and_then(|m| at(m, "Sample/ArrangerAutomation/Events").or(at(m, "ClipTimeable/ArrangerAutomation/Events")))
            .into_iter()
            .flat_map(|e| e.children())
            .filter(|n| n.is_element())
            .collect();
        if clips.is_empty() || !(t.has_tag_name("AudioTrack") || t.has_tag_name("MidiTrack")) {
            continue;
        }
        let (mut on, mut vol, mut up) = own(*t);
        for _ in 0..16 {
            let Some(g) = groups.get(up.as_str()) else { break };
            (on, vol, up) = (on && g.0, vol * g.1, g.2.clone());
        }
        if t.has_tag_name("MidiTrack") {
            let l = clips.iter().filter(|c| !truth(**c, "Disabled", false)).filter_map(|c| Some((num(*c, "CurrentStart")?, num(*c, "CurrentEnd")?)));
            match kit::guess(&name) {
                "guide" => cues.extend(l),
                "click" => clicks.extend(l),
                _ if on => lost.push(name),
                _ => {}
            }
            continue;
        }
        let ride = moves(*t);
        let line = |what: &str| at(*t, &format!("DeviceChain/Mixer/{what}/AutomationTarget")).and_then(|n| ride.get(n.attribute("Id")?)).filter(|p| p.len() > 1).cloned();
        let mut l = Lane { name, on, vol: 1.0, pan: num(*t, "DeviceChain/Mixer/Pan/Manual").unwrap_or(0.0).clamp(-1.0, 1.0) as f32, ride: vec![], pieces: vec![], bad: None };
        if let Some(mut p) = line("Volume") {
            // the fader stands at the loudest point; the moves below it are in the audio
            let top = p.iter().map(|q| q.1).fold(1e-6, f64::max);
            p.iter_mut().for_each(|q| q.1 /= top);
            vol = vol / num(*t, "DeviceChain/Mixer/Volume/Manual").unwrap_or(1.0).max(1e-6) * top;
            l.ride.push(p);
        }
        l.vol = vol.clamp(0.0, 1.0) as f32;
        l.ride.extend(line("Speaker"));
        if at(*t, "DeviceChain/DeviceChain/Devices").is_some_and(|d| d.children().any(|c| c.is_element())) {
            dry.push(l.name.clone());
        }
        for c in clips.iter().filter(|c| c.has_tag_name("AudioClip")) {
            match piece(als, *c, &clock) {
                Ok(p) => l.pieces.extend(p),
                Err(e) => l.bad = Some(e),
            }
        }
        if let Some(p) = l.pieces.iter().find(|p| p.file.is_none()) {
            l.bad = Some(msg!("ไม่พบไฟล์ {name}", "Can't find {name}", name = p.name));
        }
        if !l.pieces.is_empty() || l.bad.is_some() {
            lanes.push(l);
        }
    }
    if lanes.is_empty() {
        return None;
    }
    plan.secs = lanes.iter().flat_map(|l| &l.pieces).filter_map(|p| p.turns.last()).map(|t| t.0).fold(0.0, f64::max);
    if plan.secs < 0.1 {
        return None;
    }

    let meters: Vec<_> = meters.iter().map(|m| (m.0, m.1 as u32)).map(|(b, m)| (b, (m % 99 + 1) as u8, 1u8 << (m / 99).min(4))).collect();
    plan.tempos = bars(&clock, &meters, plan.secs).0;

    // locators
    for l in at(set, "Locators/Locators").into_iter().flat_map(|l| l.children()).filter(|n| n.is_element()) {
        if let (Some(b), Some(n)) = (num(l, "Time"), text(l, "Name")) {
            marks.push((b.max(0.0), n.to_string()));
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let moved = follow_cues(&mut marks, &cues);
    let mut strange = vec![];
    let mut starts: Vec<(f64, Kind, u8)> = vec![];
    for (b, n) in &marks {
        let s = clock.secs(*b);
        if s > plan.secs - 0.05 || starts.last().is_some_and(|l| s - l.0 < 0.05) {
            continue;
        }
        let (k, num) = section_kind(n).unwrap_or_else(|| {
            strange.push(n.trim().to_string());
            (Kind::Blank, 0)
        });
        starts.push((s, k, num));
    }
    if let Some(f) = starts.first().filter(|f| f.0 > 0.05) {
        // what comes before the first locator: a count when nothing plays there yet
        let sound = lanes.iter().filter(|l| l.on).flat_map(|l| &l.pieces).map(|p| p.turns[0].0).fold(f64::MAX, f64::min);
        let k = if sound > f.0 - 0.6 { Kind::CountOff } else { Kind::Intro };
        starts.insert(0, (0.0, k, 0));
    }
    let ends: Vec<f64> = starts.iter().skip(1).map(|s| s.0).chain([plan.secs]).collect();
    plan.sections = starts.iter().zip(ends).map(|(s, e)| Section { guide: s.1 != Kind::Blank, ..Section::new(s.1, s.2, s.0, e) }).collect();

    // the click stops where the project's click stops, a moment early so that beat stays quiet
    if let (Some(t), Some(end)) = (plan.tempos.last(), clicks.iter().map(|c| c.1).reduce(f64::max).map(|b| clock.secs(b) - 0.02)) {
        if let Some(s) = plan.sections.iter().find(|s| end >= s.start && end < s.end).filter(|_| end > 1.0 && end < plan.secs - t.bar_secs()) {
            plan.autos.push(AutoCue { id: new_id(), section: s.id, offset: end - s.start, name: "Click off".into(), beats: 0, items: vec![(Target::BusMute(B_CLICK), 1.0)] });
        }
    }
    let list = |l: &[String]| l.join(", ");
    let mut note = |m: Msg| plan.notes.push(m);
    if marks.is_empty() {
        note(msg!("ไม่มี Locator ในโปรเจกต์ จึงยังไม่ได้แบ่งท่อน", "The project has no locators, so there are no sections"));
    }
    if !moved.is_empty() {
        note(msg!("ย้ายจุดเริ่ม {sections} ให้ตรงกับเสียงคิว (Locator วางไว้เร็วไป)", "Moved the start of {sections} to match its spoken cue (the locator was early)", sections = list(&moved)));
    }
    if !strange.is_empty() {
        note(msg!("ไม่รู้จักชื่อท่อน {names} ใส่ชื่อเองได้ภายหลัง", "Unknown section names: {names}. You can name them later", names = list(&strange)));
    }
    if !lost.is_empty() {
        note(msg!("แทร็กเครื่องดนตรี MIDI ไม่ได้ติดมา: {tracks}", "MIDI instruments are left out: {tracks}", tracks = list(&lost)));
    }
    if !dry.is_empty() {
        note(msg!("ไม่มีเอฟเฟกต์ของ Ableton ในแทร็ก: {tracks}", "Without Ableton's effects: {tracks}", tracks = list(&dry)));
    }
    Some((lanes, clock, plan))
}

// ---------- laying out the audio ----------
/// A cut that isn't faded in the project gets this long to change over.
const SEAM: f64 = 0.003;

fn lay_out(l: &Lane, clock: &Clock) -> Result<(Vec<f32>, u32), String> {
    let mut files: HashMap<&Path, Vec<f32>> = HashMap::new();
    let mut rate = 0;
    for p in &l.pieces {
        let f = p.file.as_deref().ok_or("?")?;
        if files.contains_key(f) {
            continue;
        }
        let (mut x, ch, r) = crate::sound::pcm::decode(f)?;
        // Live counts from where the music begins, without the silence an encoder put before it
        x.drain(..(crate::sound::pcm::lead(f) as usize * ch).min(x.len()));
        rate = if rate == 0 { r } else { rate };
        let x = if ch == 1 { x.iter().flat_map(|v| [*v, *v]).collect() } else { x };
        files.insert(f, if r == rate { x } else { crate::sound::pcm::resample(&x, 2, r, rate) });
    }
    let sr = rate as f64;
    let end = l.pieces.iter().filter_map(|p| p.turns.last()).map(|t| t.0).fold(0.0, f64::max);
    let frames = (end * sr).round() as usize;
    let mut out = vec![0.0f32; frames * 2];
    // does the file simply run on from one piece into the next?
    let runs_on = |a: &Piece, b: &Piece| {
        let (x, y) = (a.turns[a.turns.len() - 1], b.turns[0]);
        a.file == b.file && a.gain == b.gain && a.fade.1 == 0.0 && b.fade.0 == 0.0 && (x.0 - y.0).abs() < 1.5 / sr && (x.1 - y.1).abs() < 1.5 / sr
    };
    for (i, p) in l.pieces.iter().enumerate() {
        let x = &files[p.file.as_deref().unwrap()];
        let n = (x.len() / 2) as i64;
        let joined = (i > 0 && runs_on(&l.pieces[i - 1], p), l.pieces.get(i + 1).is_some_and(|q| runs_on(p, q)));
        let lines: Vec<_> = p.turns.chunks_exact(2).map(|w| (w[0], w[1])).collect();
        let (s0, s1) = (p.turns[0].0, p.turns[p.turns.len() - 1].0);
        for (k, (a, b)) in lines.iter().enumerate() {
            let last = k + 1 == lines.len();
            let speed = (b.1 - a.1) / (b.0 - a.0).max(1e-9);
            let plain = (speed - 1.0).abs() < 1e-7;
            let from = (a.0 * sr).round() as usize;
            let to = ((b.0 + if last && !joined.1 && p.fade.1 == 0.0 { SEAM } else { 0.0 }) * sr).round() as usize;
            let first = (a.1 * sr).round() as i64;
            for t in from..to.min(frames) {
                let s = t as f64 / sr;
                let mut g = p.gain;
                let fade = if p.fade.0 > 0.0 { p.fade.0 } else if joined.0 || s0 < 1e-6 { 0.0 } else { SEAM };
                if s - s0 < fade {
                    g *= ((s - s0) / fade).max(0.0);
                }
                if p.fade.1 > 0.0 {
                    g *= ((s1 - s) / p.fade.1).clamp(0.0, 1.0);
                } else if s > s1 && !joined.1 {
                    g *= (1.0 - (s - s1) / SEAM).max(0.0);
                }
                for c in 0..2 {
                    let at = |i: i64| if i >= 0 && i < n { x[i as usize * 2 + c] as f64 } else { 0.0 };
                    let v = if plain {
                        at(first + (t - from) as i64)
                    } else {
                        // a smooth curve through the four nearest points
                        let q = (a.1 + (s - a.0) * speed) * sr;
                        let (i, f) = (q.floor() as i64, q - q.floor());
                        let (w, x0, x1, y) = (at(i - 1), at(i), at(i + 1), at(i + 2));
                        x0 + 0.5 * f * (x1 - w + f * (2.0 * w - 5.0 * x0 + 4.0 * x1 - y + f * (3.0 * (x0 - x1) + y - w)))
                    };
                    out[t * 2 + c] += (v * g) as f32;
                }
            }
        }
    }
    if !l.ride.is_empty() {
        // volume moves, worked out every 64 frames and joined by straight lines
        let mut pts = vec![];
        let (mut beat, step) = (0.0, 64.0 / sr);
        for t in 0..=frames / 64 + 1 {
            pts.push(l.ride.iter().map(|r| value(r, beat)).product::<f64>() as f32);
            // beats run at the speed of the moment
            beat += step * value(&clock.0, beat) / 60.0;
            if t % 4096 == 0 {
                beat = beat_at(clock, (t + 1) as f64 * step);
            }
        }
        for (t, f) in out.chunks_exact_mut(2).enumerate() {
            let (i, q) = (t / 64, (t % 64) as f32 / 64.0);
            let g = pts[i] + (pts[i + 1] - pts[i]) * q;
            f[0] *= g;
            f[1] *= g;
        }
    }
    Ok((out, rate))
}
pub fn beat_at(clock: &Clock, secs: f64) -> f64 {
    let (mut a, mut b) = (0.0, secs * 999.0 / 60.0 + 1.0);
    for _ in 0..60 {
        let m = (a + b) / 2.0;
        if clock.secs(m) < secs { a = m } else { b = m }
    }
    (a + b) / 2.0
}

/// Reads a project and makes one file for every audio track in it.
pub fn open(als: &Path, pr: &Progress) -> Option<(Vec<Stem>, Plan)> {
    let (lanes, clock, mut plan) = parse(als)?;
    pr.all.fetch_add(lanes.len(), Relaxed);
    plan.dir = made_dir().join(format!("{:x}", new_id()));
    std::fs::create_dir_all(&plan.dir).ok()?;
    let names = stems::short_names(&lanes.iter().map(|l| l.name.clone()).collect::<Vec<_>>());
    // whole songs are in memory meanwhile, so only a few at a time
    let pool = rayon::ThreadPoolBuilder::new().num_threads(std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4)).build().ok()?;
    let l: Vec<Stem> = pool.install(|| {
        lanes
            .par_iter()
            .zip(names)
            .enumerate()
            .filter(|_| !pr.stop.load(Relaxed))
            .map(|(k, (l, name))| {
                let to = plan.dir.join(format!("{k:02}.wav"));
                let made = match &l.bad {
                    Some(e) => Err(e.clone()),
                    None => lay_out(l, &clock).and_then(|(x, r)| crate::sound::pcm::write_wav(&to, &x, 2, r).map_err(|e| e.to_string())).map_err(Msg::raw),
                };
                let mut s = match made {
                    Ok(()) => stems::read_stem(&to, name),
                    Err(e) => Stem { bad: Some(e), ..stems::unread(&to, name) },
                };
                s.on &= s.bad.is_none();
                (s.vol, s.pan, s.mute) = (Some(l.vol), l.pan, !l.on);
                pr.done.fetch_add(1, Relaxed);
                s
            })
            .collect()
    });
    if pr.stop.load(Relaxed) {
        clear(&plan);
        return None;
    }
    Some((l, plan))
}
/// Removes the files made for a project that wasn't imported, or that a song has taken over.
pub fn clear(p: &Plan) {
    if p.dir.parent() == Some(&made_dir()) {
        let _ = std::fs::remove_dir_all(&p.dir);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;

    fn auto(id: u32, p: &[(f64, f64)]) -> String {
        let e: String = p.iter().map(|p| format!(r#"<FloatEvent Time="{}" Value="{}"/>"#, p.0, p.1)).collect();
        format!(r#"<AutomationEnvelope><EnvelopeTarget><PointeeId Value="{id}"/></EnvelopeTarget><Automation><Events>{e}</Events></Automation></AutomationEnvelope>"#)
    }
    fn clip(beats: (f64, f64), file: (f64, f64), path: &Path, more: &str) -> String {
        format!(
            r#"<AudioClip Time="{0}"><CurrentStart Value="{0}"/><CurrentEnd Value="{1}"/><Loop><LoopStart Value="{2}"/><LoopEnd Value="{3}"/><StartRelative Value="0"/><LoopOn Value="false"/></Loop><SampleRef><FileRef><RelativePath Value=""/><Path Value="{4}"/></FileRef></SampleRef><SampleVolume Value="1"/>{more}</AudioClip>"#,
            beats.0, beats.1, file.0, file.1, path.display()
        )
    }
    fn track(tag: &str, name: &str, on: bool, vol: f64, seq: &str, env: &str) -> String {
        format!(
            r#"<{tag} Id="9"><Name><EffectiveName Value="{name}"/></Name><TrackGroupId Value="-1"/><AutomationEnvelopes><Envelopes>{env}</Envelopes></AutomationEnvelopes><DeviceChain><Mixer><Speaker><Manual Value="{on}"/></Speaker><Volume><Manual Value="{vol}"/><AutomationTarget Id="77"/></Volume><Pan><Manual Value="0"/></Pan></Mixer><MainSequencer>{seq}</MainSequencer></DeviceChain></{tag}>"#
        )
    }
    fn audio(clips: &str) -> String {
        format!("<Sample><ArrangerAutomation><Events>{clips}</Events></ArrangerAutomation></Sample>")
    }
    fn midi(l: &[(f64, f64)]) -> String {
        let c: String = l.iter().map(|c| format!(r#"<MidiClip><CurrentStart Value="{}"/><CurrentEnd Value="{}"/></MidiClip>"#, c.0, c.1)).collect();
        format!("<ClipTimeable><ArrangerAutomation><Events>{c}</Events></ArrangerAutomation></ClipTimeable>")
    }
    pub fn project(path: &Path, tracks: &str, tempo: &[(f64, f64)], marks: &[(f64, &str)]) {
        let m: String = marks.iter().map(|m| format!(r#"<Locator><Time Value="{}"/><Name Value="{}"/></Locator>"#, m.0, m.1)).collect();
        let x = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Ableton><LiveSet><Tracks>{tracks}</Tracks><MainTrack><AutomationEnvelopes><Envelopes>{}</Envelopes></AutomationEnvelopes><DeviceChain><Mixer><Tempo><Manual Value="120"/><AutomationTarget Id="5"/></Tempo><TimeSignature><Manual Value="201"/><AutomationTarget Id="6"/></TimeSignature></Mixer></DeviceChain></MainTrack><Locators><Locators>{m}</Locators></Locators></LiveSet></Ableton>"#,
            auto(5, tempo)
        );
        let mut z = flate2::write::GzEncoder::new(std::fs::File::create(path).unwrap(), flate2::Compression::fast());
        z.write_all(x.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("livestems-als-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// A file whose loudness says which second of it is playing: 0.1, 0.2, …
    fn steps(p: &Path, secs: usize) {
        let x: Vec<f32> = (0..secs * 8000).map(|i| (i / 8000 + 1) as f32 * 0.1).collect();
        crate::sound::pcm::write_wav(p, &x, 1, 8000).unwrap();
    }

    #[test]
    fn cuts_fades_and_moves_are_laid_out() {
        let d = dir("cuts");
        let w = d.join("a & b.wav");
        steps(&w, 6);
        let xml_path = PathBuf::from(w.to_string_lossy().replace('&', "&amp;"));
        // 120 BPM: two beats a second. One second of silence, file seconds 0-2, then second 1 again, faded out
        let clips = clip((2.0, 6.0), (0.0, 2.0), &xml_path, "") + &clip((6.0, 8.0), (1.0, 2.0), &xml_path, r#"<Fades><FadeOutLength Value="0.5"/></Fades>"#);
        let ride = auto(77, &[(-1000.0, 0.5), (4.0, 0.5), (4.0, 0.25)]);
        let warped = |bpm: f64| r#"<IsWarped Value="true"/><WarpMarkers>"#.to_string() + &format!(r#"<WarpMarker SecTime="0" BeatTime="0"/><WarpMarker SecTime="{}" BeatTime="4"/></WarpMarkers>"#, 240.0 / bpm);
        let l = track("AudioTrack", "1-Bass", true, 0.5, &audio(&clips), &ride)
            + &track("AudioTrack", "2-Vocal", false, 2.0, &audio(&clip((0.0, 4.0), (2.0, 4.0), &xml_path, &warped(120.0).replace("IsWarped Value=\"true\"", "IsWarped Value=\"false\""))), "")
            + &track("AudioTrack", "Keys", true, 1.0, &audio(&clip((0.0, 8.0), (2.0, 10.0), &xml_path, &warped(120.0))), "")
            + &track("AudioTrack", "Loop", true, 1.0, &audio(&clip((0.0, 8.0), (2.0, 10.0), &xml_path, &warped(100.0))), "")
            + &track("AudioTrack", "Gone", true, 1.0, &audio(&clip((0.0, 8.0), (0.0, 4.0), Path::new("/no/such/file.wav"), "")), "");
        let als = d.join("song.als");
        project(&als, &l, &[(-63072000.0, 120.0)], &[]);
        let (s, plan) = open(&als, &Progress::default()).unwrap();
        assert_eq!(s.iter().map(|s| (s.name.as_str(), s.mute, s.vol, s.bad.is_some())).collect::<Vec<_>>(), [
            ("Bass", false, Some(0.5), false),
            ("Vocal", true, Some(1.0), false),
            ("Keys", false, Some(1.0), false),
            ("Loop", false, Some(1.0), true),
            ("Gone", false, Some(1.0), true)
        ]);
        assert!((plan.secs - 4.0).abs() < 1e-9);
        let hear = |s: &Stem, t: f64| {
            let (x, ch, r) = crate::sound::pcm::decode(&s.path).unwrap();
            assert_eq!((ch, r), (2, 8000));
            x[(t * r as f64) as usize * 2]
        };
        for (t, v) in [(0.5, 0.0), (1.5, 0.1), (2.5, 0.1), (3.2, 0.1), (3.75, 0.05)] {
            let h = hear(&s[0], t);
            assert!((h - v).abs() < 0.002, "bass at {t}: {h} not {v}");
        }
        assert!((hear(&s[1], 0.5) - 0.3).abs() < 0.002 && (hear(&s[1], 1.5) - 0.4).abs() < 0.002);
        // a warped clip at the project's own speed: its loop start is in beats
        assert!((hear(&s[2], 0.5) - 0.2).abs() < 0.002 && (hear(&s[2], 2.5) - 0.4).abs() < 0.002);
        assert!(w.exists() && s[0].path.starts_with(made_dir()));
        clear(&plan);
        assert!(!s[0].path.exists() && w.exists(), "only what was made here is removed");
    }
    /// Encoders put silence before the music in an .m4a, which Live doesn't play.
    #[test]
    #[cfg(target_os = "macos")]
    fn packed_files_start_on_time() {
        let d = dir("packed");
        let (w, m) = (d.join("x.wav"), d.join("x.m4a"));
        // a tick on every second
        let r = 44100;
        let mut x = vec![0.0f32; r * 6];
        (0..6).for_each(|s| (0..600).for_each(|i| x[s * r + i] = (i as f32 * 0.2).sin() * 0.7 * (1.0 - i as f32 / 600.0)));
        crate::sound::pcm::write_wav(&w, &x, 1, r as u32).unwrap();
        let o = std::process::Command::new("afconvert").args(["-f", "m4af", "-d", "aac"]).args([&w, &m]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(crate::sound::pcm::lead(&m) > 1000 && crate::sound::pcm::lead(&w) == 0);
        // at 120 BPM: from its start, and later from its third second on
        let l = track("AudioTrack", "Bass", true, 1.0, &audio(&(clip((0.0, 4.0), (0.0, 2.0), &m, "") + &clip((6.0, 10.0), (3.0, 5.0), &m, ""))), "")
            + &track("AudioTrack", "Keys", true, 1.0, &audio(&clip((0.0, 10.0), (0.0, 5.0), &w, "")), "");
        let als = d.join("song.als");
        project(&als, &l, &[(-63072000.0, 120.0)], &[]);
        let (s, plan) = open(&als, &Progress::default()).unwrap();
        for (s, on) in s.iter().zip([&[0.0, 1.0, 3.0, 4.0][..], &[0.0, 1.0, 2.0, 3.0, 4.0]]) {
            let (x, _, r) = crate::sound::pcm::decode(&s.path).unwrap();
            let loud = |t: f64, len: f64| x[(t.max(0.0) * r as f64) as usize * 2..][..(len * r as f64) as usize * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            for t in on {
                assert!(loud(*t, 0.004) > 0.3 && (*t == 0.0 || loud(t - 0.02, 0.016) < 0.05), "{}: a tick at {t}", s.name);
            }
        }
        clear(&plan);
    }
    #[test]
    fn sections_follow_locators_and_cues() {
        let d = dir("map");
        let w = d.join("x.wav");
        steps(&w, 9);
        let cues = [(0.0, 4.0), (4.0, 8.0), (12.0, 16.0), (16.0, 20.0), (24.0, 28.0)];
        let l = track("MidiTrack", "Guide Cues", true, 1.0, &midi(&cues), "")
            + &track("MidiTrack", "Click", true, 1.0, &midi(&[(0.0, 2.0), (2.0, 30.0)]), "")
            + &track("MidiTrack", "Strings", true, 1.0, &midi(&[(0.0, 4.0)]), "")
            + &track("AudioTrack", "Bass", true, 1.0, &audio(&clip((4.0, 40.0), (0.0, 9.0), &w, "")), "");
        let als = d.join("song.als");
        // twice as fast from beat 32 on
        project(&als, &l, &[(-63072000.0, 120.0), (32.0, 120.0), (32.0, 240.0)], &[(28.0, "Big Thing"), (0.0, "Count Off"), (8.0, "Pre-Chirus"), (16.0, "Verse 2")]);
        let (_, plan) = open(&als, &Progress::default()).unwrap();
        assert_eq!(plan.sections.iter().map(|s| (s.kind, s.num, s.start)).collect::<Vec<_>>(), [(Kind::CountOff, 0, 0.0), (Kind::PreChorus, 0, 4.0), (Kind::Verse, 2, 8.0), (Kind::Blank, 0, 14.0)]);
        assert!((plan.secs - 18.0).abs() < 1e-6 && plan.sections[3].end == plan.secs, "{}", plan.secs);
        assert_eq!(plan.tempos.iter().map(|t| (t.time, t.bpm, t.num, t.den)).collect::<Vec<_>>(), [(0.0, 120.0, 4, 4), (16.0, 240.0, 4, 4)]);
        // the click ends at beat 30
        assert_eq!((plan.autos.len(), plan.autos[0].section), (1, plan.sections[3].id));
        assert!((plan.autos[0].offset - 0.98).abs() < 1e-6);
        // an unknown name and the instrument that stays behind
        assert_eq!(plan.notes.len(), 2, "{:?}", plan.notes);
        clear(&plan);

        // a locator at the start of its cue moves to the end of it
        let mut m = vec![(0.0, "Count Off".to_string()), (8.0, "Intro".into()), (12.0, "Verse".into()), (20.0, "Chorus".into())];
        assert_eq!(follow_cues(&mut m, &cues), ["Verse"]);
        assert_eq!(m.iter().map(|m| m.0).collect::<Vec<_>>(), [0.0, 8.0, 16.0, 20.0]);
        assert!(follow_cues(&mut m, &cues).is_empty());
    }
    #[test]
    fn names_of_sections() {
        for (n, k) in [("Verse", (Kind::Verse, 0)), ("  verse 2 ", (Kind::Verse, 2)), ("V1", (Kind::Verse, 1)), ("Pre-Chirus", (Kind::PreChorus, 0)), ("PRE CHORUS 1", (Kind::PreChorus, 1)), ("Intrumental", (Kind::Instrumental, 0)), ("3. Bridge", (Kind::Bridge, 0)), ("Chorus Big", (Kind::Chorus, 0)), ("ฮุก 2", (Kind::Chorus, 2)), ("Outro", (Kind::Outro, 0)), ("Intro", (Kind::Intro, 0)), ("Tag", (Kind::Tag, 0))] {
            assert_eq!(section_kind(n), Some(k), "{n}");
        }
        for n in ["", "12", "Lights", "Big Thing", "Key"] {
            assert_eq!(section_kind(n), None, "{n}");
        }
    }
    #[test]
    fn tempo_ramps_take_the_right_time() {
        // from 60 to 120 over 60 beats: 60 * ln 2 seconds
        let c = Clock(vec![(0.0, 60.0), (60.0, 120.0)]);
        assert!((c.secs(60.0) - 60.0 * 2f64.ln()).abs() < 1e-3 && (c.secs(62.0) - c.secs(60.0) - 1.0).abs() < 1e-6);
        assert!((beat_at(&c, c.secs(33.0)) - 33.0).abs() < 1e-6);
    }
    #[test]
    fn nonsense_is_turned_down() {
        let d = dir("bad");
        for (n, b) in [("empty.als", &b""[..]), ("text.als", b"hello"), ("cut.als", &[0x1f, 0x8b, 8, 0, 0, 0])] {
            std::fs::write(d.join(n), b).unwrap();
            assert!(open(&d.join(n), &Progress::default()).is_none(), "{n}");
        }
    }
}
