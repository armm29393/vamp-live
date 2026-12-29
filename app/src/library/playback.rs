//! Songs that lie in the Playback app on this computer, with their sections, tempo, key and mix. Its own files are only
//! read: the database is copied first, and the copy is thrown away. Songs on loan stay where they are.
use crate::library::ableton::{bars, beat_at, section_kind, Clock, Plan, Points};
use crate::library::kit;
use crate::library::stems::{self, Draft, Progress};
use crate::model::*;
use crate::sound::pcm::lead;
use crate::system::sqlite::{Cell, Db};
use eframe::egui::ColorImage;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// What macOS knows the app by, wherever it is installed.
const APP: &str = "com.multitracks.custommixplayer";
/// Where the app keeps its things, from the person's own folder.
const FOLDER: &str = "Library/Containers/com.multitracks.custommixplayer/Data";
const BASE: &str = "Library/Application Support/com.multitracks.playback/AppData.storedata";
/// Tracks up to this number are made by the app itself while it plays: the click and its parts, a silent file.
const OWN: i64 = 9;
/// What the app calls the parts of a pad.
const PADS: [i64; 2] = [1206, 1258];
/// A section that starts this close to a bar line starts on it; most times there are rounded to a thousandth.
const CLOSE: f64 = 0.01;

/// Both languages.

/// Why a song can't come along.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    /// on loan, or no longer the person's
    Lent,
    /// its files aren't here, or not all
    Absent,
    /// nothing but the app's own click
    Bare,
}
#[derive(Clone, PartialEq, Debug)]
struct Part {
    file: PathBuf,
    name: String,
    kind: &'static str,
    on: bool,
    vol: f32,
    mute: bool,
}
/// A song there, in one of its styles.
#[derive(Clone)]
pub struct Found {
    pub id: (i64, i64),
    pub title: String,
    pub artist: String,
    /// the setlist it is in
    pub list: String,
    pub cover: Option<Arc<ColorImage>>,
    pub bytes: u64,
    pub why: Option<Why>,
    pub plan: Plan,
    parts: Vec<Part>,
    click: bool,
    guide: bool,
}
impl Found {
    pub fn stems(&self) -> usize {
        self.parts.len()
    }
}

/// The app's folder on this computer, as long as the app is installed. `LIVESTEMS_PLAYBACK` names another one, for tests
/// and pictures.
pub fn home() -> Option<PathBuf> {
    match std::env::var_os("LIVESTEMS_PLAYBACK") {
        Some(p) => Some(p.into()),
        None => real().filter(|p| in_use(p, APP)),
    }
}
/// The folder stays behind when an app is thrown away, so the app itself has to be there too.
fn in_use(p: &Path, app: &str) -> bool {
    p.exists() && crate::system::apps::here(app)
}
fn real() -> Option<PathBuf> {
    if cfg!(target_os = "macos") { std::env::var_os("HOME").map(|h| PathBuf::from(h).join(FOLDER)) } else { None }
}
pub fn is_theirs(p: &Path) -> bool {
    real().is_some_and(|r| p.starts_with(r))
}

// ---------- the database ----------
struct Row(HashMap<&'static str, Cell>);
impl Row {
    fn has(&self, k: &str) -> bool {
        self.0.get(k).is_some_and(|c| *c != Cell::Null)
    }
    fn num(&self, k: &str) -> f64 {
        match self.0.get(k) {
            Some(Cell::Num(v)) if v.is_finite() => *v,
            Some(Cell::Int(v)) => *v as f64,
            _ => 0.0,
        }
    }
    fn int(&self, k: &str) -> i64 {
        self.num(k) as i64
    }
    fn or(&self, k: &str, or: f64) -> f64 {
        if self.has(k) { self.num(k) } else { or }
    }
    fn text(&self, k: &str) -> String {
        if let Some(Cell::Text(s)) = self.0.get(k) { s.trim().into() } else { String::new() }
    }
    fn blob(&self, k: &str) -> &[u8] {
        match self.0.get(k) {
            Some(Cell::Blob(b)) => b,
            Some(Cell::Text(s)) => s.as_bytes(),
            _ => &[],
        }
    }
}
/// The wanted columns of a table, as far as this version of the app has them.
fn table(db: &Db, name: &str, want: &[&'static str]) -> Result<Vec<Row>, String> {
    let there: Vec<Cell> = db.ask(&format!("select name from pragma_table_info('{name}')"))?.into_iter().flatten().collect();
    let cols: Vec<&'static str> = want.iter().filter(|w| there.contains(&Cell::Text(w.to_string()))).copied().collect();
    if cols.is_empty() {
        return Ok(vec![]);
    }
    Ok(db.ask(&format!("select {} from {name}", cols.join(",")))?.into_iter().map(|r| Row(cols.iter().copied().zip(r).collect())).collect())
}
/// Removes the copy, however reading it ends.
struct Copy(PathBuf);
impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// A copy of the database with what was written last, taken while nothing changed in it.
fn copy(home: &Path) -> std::io::Result<(Copy, PathBuf)> {
    let to = Copy(std::env::temp_dir().join(format!("vamplive-{:x}", new_id())));
    std::fs::create_dir_all(&to.0)?;
    let (from, base) = (home.join(BASE), to.0.join("base"));
    let log = PathBuf::from(format!("{}-wal", from.display()));
    let state = || [&from, &log].map(|p| std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok())));
    for _ in 0..8 {
        let was = state();
        std::fs::copy(&from, &base)?;
        let l = to.0.join("base-wal");
        if log.exists() {
            std::fs::copy(&log, &l)?;
        } else {
            let _ = std::fs::remove_file(&l);
        }
        if was == state() {
            return Ok((to, base));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err(std::io::Error::other("busy"))
}

// ---------- what is in it ----------
/// Everything in the app's setlists. The errors are for the person to read.
pub fn look(home: &Path) -> Result<Vec<Found>, Msg> {
    let (_gone, base) = copy(home).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => msg!(
            "macOS ยังไม่ให้ Vamp Live อ่านข้อมูลของ Playback ลองอีกครั้งแล้วกดอนุญาตเมื่อระบบถาม หรือเปิด Full Disk Access ให้ Vamp Live ในการตั้งค่าระบบ > ความเป็นส่วนตัวและความปลอดภัย",
            "macOS doesn't let Vamp Live read Playback's data yet. Try again and allow it when asked, or turn on Full Disk Access for Vamp Live in System Settings > Privacy & Security"
        ),
        std::io::ErrorKind::NotFound => msg!("ไม่พบเพลงของ Playback ในเครื่องนี้ เปิด Playback แล้วโหลดเพลงก่อน", "No songs of Playback on this computer. Open Playback and download some first"),
        _ => msg!("อ่านข้อมูลของ Playback ไม่ได้ ปิด Playback แล้วลองอีกครั้ง ({why})", "Couldn't read Playback's data. Close Playback and try again ({why})", why = e),
    })?;
    let strange = |e: String| msg!("Playback รุ่นนี้เก็บข้อมูลแบบที่ Vamp Live ยังไม่รู้จัก ({why})", "This version of Playback keeps its data in a way Vamp Live doesn't know yet ({why})", why = e);
    read(&Db::open(&base).map_err(strange)?, &home.join("Documents/Songs")).map_err(strange)
}
/// Is this only on loan? Everything that has an end counts.
fn lent(r: &Row) -> bool {
    ["ZRENTALID", "ZRENTALPREVIEWID", "ZFREERENTAL", "ZUNOWNED", "ZISUNOWNED"].iter().any(|k| r.num(k) != 0.0) || ["ZEXPIRATION", "ZITEMEXPIRATIONDATE", "ZRENTALEXPIRATIONDATE", "ZRENTALPREVIEWEXPIRATIONDATE"].iter().any(|k| r.has(k))
}
fn read(db: &Db, dir: &Path) -> Result<Vec<Found>, String> {
    let songs = table(
        db,
        "ZSONG",
        &[
            "Z_PK", "ZTITLE", "ZCUSTOMNAME", "ZARTISTNAME", "ZKEYID", "ZKEYIDFORSHIFT", "ZBPM", "ZBPMFORSHIFT", "ZBPMORIGINAL", "ZRENTALID", "ZRENTALPREVIEWID", "ZFREERENTAL", "ZUNOWNED", "ZEXPIRATION", "ZRENTALEXPIRATIONDATE",
            "ZRENTALPREVIEWEXPIRATIONDATE", "ZWORKINGCOPYARRANGEMENTID", "ZLASTSAVEDARRANGEMENTID", "ZTIMESIGNATURESDATA", "ZSTOREDTIMESIGNATUREIDORIGINAL", "ZARTWORKDATA", "ZSETLIST", "Z_FOK_SETLIST",
        ],
    )?;
    // without these nobody can tell what is on loan
    if let Some(k) = songs.first().and_then(|s| ["ZRENTALID", "ZRENTALEXPIRATIONDATE", "ZUNOWNED", "ZWORKINGCOPYARRANGEMENTID"].into_iter().find(|k| !s.0.contains_key(k))) {
        return Err(k.into());
    }
    let lists = table(db, "ZSETLIST", &["Z_PK", "ZTITLE"])?;
    let plans = table(db, "ZSONGARRANGEMENT", &["Z_PK", "ZID", "ZSONG", "ZENDFADE", "ZMASTERVOLUMELEVEL"])?;
    let mut tracks = table(db, "ZSONGTRACK", &["ZARRANGEMENT", "ZGENREID", "ZINCLUDED", "ZISCLICKORGUIDE", "ZISMUTED", "ZKEYID", "ZORDERBY", "ZPARTID", "ZSTEMID", "ZVOLUME", "ZFILENAME", "ZTITLE"])?;
    tracks.sort_by(|a, b| a.num("ZORDERBY").total_cmp(&b.num("ZORDERBY")));
    let mut sections = table(
        db,
        "ZSONGSECTION",
        &["ZARRANGEMENT", "Z_FOK_ARRANGEMENT", "ZSTARTTIMEORIGINAL", "ZENDTIMEORIGINAL", "ZSTOREDSTARTTIMETRIMOFFSET", "ZSTOREDENDTIMETRIMOFFSET", "ZSTOREDSECTIONTYPE", "ZEDITEDSECTIONTYPEID", "ZPRESETINFINITELOOP", "ZSTOREDPLAYCOUNTIN", "ZSTOREDPLAYGUIDECUE"],
    )?;
    sections.sort_by(|a, b| (a.int("Z_FOK_ARRANGEMENT")).cmp(&b.int("Z_FOK_ARRANGEMENT")).then(a.num("ZSTARTTIMEORIGINAL").total_cmp(&b.num("ZSTARTTIMEORIGINAL"))));
    let mut tempos = table(db, "ZSONGTEMPO", &["ZSONG", "ZSTOREDBPM", "ZSTOREDTIMECODE", "ZSTOREDTEMPOID"])?;
    tempos.sort_by(|a, b| a.num("ZSTOREDTIMECODE").total_cmp(&b.num("ZSTOREDTIMECODE")).then(a.int("ZSTOREDTEMPOID").cmp(&b.int("ZSTOREDTEMPOID"))));
    let buses = table(db, "ZSONGBUS", &["ZARRANGEMENT", "ZID", "ZMUTED", "ZVOLUME"])?;
    let styles = table(db, "ZSONGGENRE", &["ZSONG", "ZGENREID", "ZTITLE", "ZISUNOWNED", "ZRENTALID", "ZRENTALPREVIEWID", "ZFREERENTAL", "ZITEMEXPIRATIONDATE", "ZRENTALEXPIRATIONDATE", "ZRENTALPREVIEWEXPIRATIONDATE"])?;
    let names: HashMap<i64, String> = table(db, "ZMETADATASECTION", &["ZPARTID", "ZTITLE", "ZLOCALE"])?.iter().filter(|r| r.text("ZLOCALE") == "en").map(|r| (r.int("ZPARTID"), r.text("ZTITLE"))).collect();
    let keys: HashMap<i64, (u8, bool)> = table(db, "ZMETADATAKEY", &["ZID", "ZTITLE"])?.iter().filter_map(|r| Some((r.int("ZID"), key_of(&r.text("ZTITLE"))?))).collect();
    let meters: HashMap<i64, (u8, u8)> = table(db, "ZMETADATATIMESIGNATURE", &["ZSTOREDID", "ZBEATSPERBAR", "ZBEATUNIT"])?.iter().filter_map(|r| Some((r.int("ZSTOREDID"), meter(r.num("ZBEATSPERBAR"), r.num("ZBEATUNIT"))?))).collect();
    let homes: HashMap<i64, i64> = table(db, "ZMETADATATRACK", &["ZPARTID", "ZBUSIDORIGINAL"])?.iter().map(|r| (r.int("ZPARTID"), r.int("ZBUSIDORIGINAL"))).collect();
    // the files are named by their number, whichever folder they are in
    let files: HashMap<String, PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| std::fs::read_dir(d.path()).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| stems::is_audio(p))
        .map(|p| (p.file_name().unwrap_or_default().to_string_lossy().to_string(), p))
        .collect();

    let mut order: Vec<&Row> = songs.iter().collect();
    order.sort_by_key(|s| (s.int("ZSETLIST"), s.int("Z_FOK_SETLIST")));
    let mut out: Vec<Found> = vec![];
    for s in order {
        let pk = s.int("Z_PK");
        let mine: Vec<&Row> = plans.iter().filter(|a| a.int("ZSONG") == pk).collect();
        let by = |k: &str| mine.iter().find(|a| s.num(k) != 0.0 && a.int("ZID") == s.int(k));
        let Some(a) = by("ZWORKINGCOPYARRANGEMENTID").or(by("ZLASTSAVEDARRANGEMENTID")).or(mine.iter().find(|a| a.int("ZID") == 0)).or(mine.first()) else { continue };
        let of = |r: &&Row| r.int("ZARRANGEMENT") == a.int("Z_PK");
        let all: Vec<&Row> = tracks.iter().filter(of).collect();
        let mix: HashMap<i64, (f64, bool)> = buses.iter().filter(of).map(|b| (b.int("ZID"), (b.or("ZVOLUME", 1.0), b.num("ZMUTED") != 0.0))).collect();
        let cover = stems::picture(s.blob("ZARTWORKDATA")).map(Arc::new);
        let list = lists.iter().find(|l| l.int("Z_PK") == s.int("ZSETLIST")).map(|l| l.text("ZTITLE")).unwrap_or_default();
        // some songs come in several styles at once; each is a song of its own here
        let mut kinds: BTreeSet<i64> = all.iter().map(|t| t.int("ZGENREID")).filter(|g| *g != 0).collect();
        let several = kinds.len() > 1;
        if !several {
            kinds = [0].into();
        }
        for g in kinds {
            let style = styles.iter().find(|r| several && r.int("ZSONG") == pk && r.int("ZGENREID") == g);
            let l: Vec<&&Row> = all.iter().filter(|t| !several || [0, g].contains(&t.int("ZGENREID"))).collect();
            let file = |t: &Row| files.get(&t.text("ZFILENAME")).cloned();
            let (mut parts, mut absent) = (vec![], false);
            for t in &l {
                let Some(f) = file(t) else {
                    absent |= t.int("ZSTEMID") > OWN;
                    continue;
                };
                let home = homes.get(&t.int("ZPARTID")).copied().unwrap_or(0);
                let (up, off) = mix.get(&home).copied().unwrap_or((1.0, false));
                let name = t.text("ZTITLE");
                parts.push(Part { file: f, kind: if PADS.contains(&t.int("ZPARTID")) { "pad" } else { kind_of(&name, home, t.num("ZISCLICKORGUIDE") != 0.0) }, on: t.or("ZINCLUDED", 1.0) != 0.0, vol: (t.or("ZVOLUME", 1.0) * up).clamp(0.0, 1.0) as f32, mute: t.num("ZISMUTED") != 0.0 || off, name });
            }
            // a click or guide the app makes itself is made here as well
            let made = |what: &str| l.iter().any(|t| t.num("ZISCLICKORGUIDE") != 0.0 && t.int("ZSTEMID") == 0 && kind_of(&t.text("ZTITLE"), 0, true) == what && t.or("ZINCLUDED", 1.0) != 0.0 && t.num("ZISMUTED") == 0.0) && !parts.iter().any(|p| p.kind == what && p.on);
            let (click, guide) = (made("click"), made("guide"));
            let why = if lent(s) || style.is_some_and(lent) {
                Some(Why::Lent)
            } else if absent {
                Some(Why::Absent)
            } else if parts.is_empty() {
                Some(Why::Bare)
            } else {
                None
            };
            let cut: Vec<&Row> = sections.iter().filter(of).collect();
            let speed: Vec<(f64, f64)> = tempos.iter().filter(|t| t.int("ZSONG") == pk).map(|t| (t.num("ZSTOREDTIMECODE"), t.num("ZSTOREDBPM"))).chain([(0.0, s.num("ZBPMORIGINAL")), (0.0, s.num("ZBPM"))]).filter(|t| t.1 > 0.0).collect();
            // the song's own tempo only counts when there is no list of them
            let n = tempos.iter().filter(|t| t.int("ZSONG") == pk && t.num("ZSTOREDBPM") > 0.0).count().max(1);
            let first = meters.get(&s.int("ZSTOREDTIMESIGNATUREIDORIGINAL")).copied().unwrap_or((4, 4));
            let mut plan = lay(&cut, &names, &speed[..n.min(speed.len())], &meter_list(s.blob("ZTIMESIGNATURESDATA"), first));
            let file_key = l.iter().filter(|t| file(t).is_some()).map(|t| t.int("ZKEYID")).find(|k| *k != 0).unwrap_or(s.int("ZKEYID"));
            plan.key = keys.get(&file_key).copied();
            plan.end_fade = a.num("ZENDFADE") != 0.0;
            plan.master = Some(a.or("ZMASTERVOLUMELEVEL", 1.0).clamp(0.0, 1.0) as f32);
            plan.notes.extend(played(s, &plan, &keys));
            let mut title = [s.text("ZCUSTOMNAME"), s.text("ZTITLE")].into_iter().find(|t| !t.is_empty()).unwrap_or("Untitled".into());
            if let Some(n) = style.map(|r| r.text("ZTITLE")).filter(|n| !n.is_empty()) {
                title = format!("{title} ({n})");
            }
            let bytes = parts.iter().filter_map(|p| p.file.metadata().ok()).map(|m| m.len()).sum();
            let f = Found { id: (pk, g), title, artist: s.text("ZARTISTNAME"), list: list.clone(), cover: cover.clone(), bytes, why, plan, parts, click, guide };
            // the same song can be there twice; the one that may come along is worth more
            let shape = |f: &Found| f.plan.sections.iter().map(|s| (s.kind, s.num, s.start, s.end)).collect::<Vec<_>>();
            match out.iter_mut().find(|o| o.title == f.title && o.list == f.list && o.parts == f.parts && shape(o) == shape(&f)) {
                Some(o) if o.why.is_some() && f.why.is_none() => *o = f,
                Some(_) => {}
                None => out.push(f),
            }
        }
    }
    Ok(out)
}
/// What plays on a track. Its name says most; the bus it belongs to in the app says the rest.
fn kind_of(name: &str, home: i64, leads: bool) -> &'static str {
    let k = kit::guess(name);
    if leads {
        return if k == "click" { "click" } else { "guide" };
    }
    if !["click", "guide", "other"].contains(&k) {
        return k;
    }
    match home {
        2 => "drums",
        3 => "loop",
        4 => "bass",
        5 => "piano",
        6 => "keys",
        7 => "eg",
        8 => "ag",
        9 => "bgv",
        13 => "strings",
        14 => "brass",
        15 => "fx",
        18 => "perc",
        _ => "other",
    }
}
/// "C#m" and "Bb".
fn key_of(s: &str) -> Option<(u8, bool)> {
    let mut c = s.chars();
    let at = [9, 11, 0, 2, 4, 5, 7][(c.next()?.to_ascii_uppercase() as usize).checked_sub('A' as usize).filter(|i| *i < 7)?];
    let rest = c.as_str();
    let by = if rest.starts_with('#') { 1 } else if rest.starts_with('b') { 11 } else { 0 };
    Some(((at + by) % 12, rest.ends_with('m')))
}
fn meter(num: f64, den: f64) -> Option<(u8, u8)> {
    ((1.0..=32.0).contains(&num) && [1.0, 2.0, 4.0, 8.0, 16.0].contains(&den)).then_some((num as u8, den as u8))
}
/// Where the meter changes, in seconds.
fn meter_list(raw: &[u8], first: (u8, u8)) -> Vec<(f64, u8, u8)> {
    let l: Vec<serde_json::Value> = serde_json::from_slice(raw).unwrap_or_default();
    let mut l: Vec<(f64, u8, u8)> = l
        .iter()
        .filter_map(|v| {
            // minutes, seconds and thousandths
            let t: Vec<f64> = v["timeCode"].as_str()?.split(':').map(|p| p.parse()).collect::<Result<_, _>>().ok()?;
            let m = meter(v["beatsPerBar"].as_f64()?, v["beatUnit"].as_f64()?)?;
            (t.len() == 3).then(|| (t[0] * 60.0 + t[1] + t[2] / 1000.0, m.0, m.1))
        })
        .collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    if l.first().is_none_or(|m| m.0 > 0.0) {
        l.insert(0, (0.0, first.0, first.1));
    }
    l
}
/// Tempo changes from (second, BPM) to a clock that counts beats. Between two points the speed moves in a straight line,
/// unless it is said to `step`.
fn clock_of(l: &[(f64, f64)], step: bool) -> Clock {
    let mut out: Points = vec![(0.0, l.first().map_or(120.0, |p| p.1))];
    let mut beat = 0.0;
    for w in l.windows(2) {
        let ((t, a), (u, b)) = (w[0], w[1]);
        let e = if step { a } else { b };
        let n = (u - t).max(0.0) * if (a - e).abs() < 1e-6 { a / 60.0 } else { (e - a) / (e / a).ln() / 60.0 };
        // changes fall on beats, or halves and quarters of them; the times are rounded
        let q = ((beat + n) * 4.0).round() / 4.0;
        beat = if (q - beat - n).abs() < 0.02 { q } else { beat + n };
        if step {
            out.push((beat, a));
        }
        out.push((beat, b));
    }
    Clock(out)
}
/// Sections on their bars, with the tempo that fits them best.
fn lay(cut: &[&Row], names: &HashMap<i64, String>, speed: &[(f64, f64)], meters: &[(f64, u8, u8)]) -> Plan {
    let mut l: Vec<(f64, f64, Kind, u8, &Row)> = vec![];
    for r in cut {
        // a trim only ever takes something away, whichever way it is counted
        let (a, b) = (r.num("ZSTARTTIMEORIGINAL") + r.num("ZSTOREDSTARTTIMETRIMOFFSET").abs(), r.num("ZENDTIMEORIGINAL") - r.num("ZSTOREDENDTIMETRIMOFFSET").abs());
        let t = if r.num("ZEDITEDSECTIONTYPEID") != 0.0 { "ZEDITEDSECTIONTYPEID" } else { "ZSTOREDSECTIONTYPE" };
        let name = names.get(&r.int(t)).map(String::as_str).unwrap_or("");
        // the number in "Vamp on 4" is a chord
        let (k, n) = section_kind(name).map_or((Kind::Blank, 0), |(k, n)| (k, if k == Kind::Vamp { 0 } else { n }));
        if a >= 0.0 && b - a > 0.05 {
            l.push((a, b, k, n, r));
        }
    }
    let mut p = Plan { secs: l.iter().map(|s| s.1).fold(0.0, f64::max), ..Default::default() };
    // In 6/8 a tempo may count quarters, dotted quarters or eighths, and a change may be a jump or a slide. Sections
    // start on bars, so the right reading is the one that puts them there.
    let ways: &[f64] = if meters.iter().any(|m| m.2 == 8) { &[1.0, 1.5, 0.5] } else { &[1.0] };
    let mut best: Option<(f64, Vec<Tempo>, Vec<f64>)> = None;
    for (k, step) in ways.iter().flat_map(|k| [(*k, false), (*k, true)]) {
        let c = clock_of(&speed.iter().map(|s| (s.0, (s.1 * k).clamp(20.0, 999.0))).collect::<Vec<_>>(), step);
        let m: Vec<_> = meters.iter().map(|m| { let b = beat_at(&c, m.0); (if (b - b.round()).abs() < 0.1 { b.round() } else { b }, m.1, m.2) }).collect();
        let (tempos, lines) = bars(&c, &m, p.secs);
        let off = l.iter().map(|s| near(&lines, s.0).1.min(0.25)).sum::<f64>() / l.len().max(1) as f64;
        if best.as_ref().is_none_or(|b| off < b.0 - 1e-3) {
            best = Some((off, tempos, lines));
        }
    }
    let (off, tempos, lines) = best.unwrap_or_default();
    p.tempos = tempos;
    let on = |t: f64| match near(&lines, t) {
        (b, d) if d < CLOSE => b,
        _ => t,
    };
    p.sections = l.iter().map(|(a, b, k, n, r)| Section { guide: *k != Kind::Blank && r.or("ZSTOREDPLAYGUIDECUE", 1.0) != 0.0, count_in: r.or("ZSTOREDPLAYCOUNTIN", 1.0) != 0.0, infinite: r.num("ZPRESETINFINITELOOP") != 0.0, ..Section::new(*k, *n, on(*a), on(*b)) }).collect();
    if off > 0.03 {
        p.notes.push(msg!("ท่อนกับเส้นห้องไม่ตรงกันบางจุด ลองฟังเทียบคลิกก่อนใช้จริง", "Some sections don't sit on a bar line; check the song against a click first"));
    }
    p
}
/// The closest of some rising numbers, and how far it is.
fn near(l: &[f64], t: f64) -> (f64, f64) {
    let i = l.partition_point(|x| *x < t);
    [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|i| l.get(i)).map(|x| (*x, (x - t).abs())).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((t, f64::MAX))
}
/// Says so when the song is set to another speed or key there; the files are as they were recorded.
fn played(s: &Row, p: &Plan, keys: &HashMap<i64, (u8, bool)>) -> Option<Msg> {
    let own = s.or("ZBPMORIGINAL", 0.0);
    let bpm = [s.num("ZBPMFORSHIFT"), s.num("ZBPM")].into_iter().find(|b| *b > 0.0).filter(|b| own > 0.0 && (b - own).abs() > 0.01);
    let key = ["ZKEYIDFORSHIFT", "ZKEYID"].iter().find_map(|k| keys.get(&s.int(k))).filter(|k| p.key.is_some_and(|o| o != **k));
    let l: Vec<String> = bpm.map(|b| format!("{b} BPM")).into_iter().chain(key.map(|k| key_name(k.0, k.1))).collect();
    (!l.is_empty()).then(|| msg!("ใน Playback ตั้งไว้ที่ {there} ตรงนี้นำเข้าตามต้นฉบับ ปรับเองได้หลังนำเข้า", "Set to {there} in Playback. It comes in as recorded; change it afterwards", there = l.join(", ")))
}

// ---------- bringing them over ----------
/// Reads the chosen songs; `None` when it was called off.
pub fn open(l: &[Found], pr: &Progress) -> Option<(Vec<Draft>, Vec<String>)> {
    pr.all.store(l.iter().map(|f| f.parts.len()).sum(), Relaxed);
    let mut out = vec![];
    for f in l.iter().filter(|f| f.why.is_none()) {
        let files: Vec<(PathBuf, String)> = f.parts.iter().map(|p| (p.file.clone(), p.name.clone())).collect();
        let mut stems = stems::read_named(&files, pr);
        if pr.stop.load(Relaxed) || stems.len() != f.parts.len() {
            return None;
        }
        for (s, p) in stems.iter_mut().zip(&f.parts) {
            (s.kind, s.bus, s.vol, s.mute) = (p.kind.into(), kit::part(p.kind).bus, Some(p.vol), p.mute);
            s.on &= p.on;
        }
        let mut plan = f.plan.clone();
        let late: Vec<f64> = stems.iter().filter(|s| s.bad.is_none()).map(|s| lead(&s.path) as f64 / s.rate.max(1) as f64).collect();
        let by = late.first().copied().unwrap_or(0.0);
        if late.iter().any(|t| (t - by).abs() > 0.002) {
            plan.notes.push(msg!("บาง stem เริ่มไม่พร้อมกัน ลองฟังก่อนใช้จริง", "Some stems don't start together; listen before using them"));
        }
        // sections and bars move to where the music is in the files
        plan.secs += by;
        plan.sections.iter_mut().for_each(|s| (s.start, s.end) = (s.start + by, s.end + by));
        plan.tempos.iter_mut().for_each(|t| t.time += by);
        let mut d = Draft::planned("", stems, plan);
        (d.title, d.artist, d.click, d.guide) = (f.title.clone(), f.artist.clone(), f.click, f.guide);
        d.cover = f.cover.clone().or(d.cover);
        out.push(d);
    }
    Some((out, vec![]))
}

#[cfg(all(test, target_os = "macos"))]
pub mod tests {
    use super::*;
    use std::process::Command;

    fn run(what: &str, args: &[&str]) {
        let o = Command::new(what).args(args).output().unwrap();
        assert!(o.status.success(), "{what}: {}", String::from_utf8_lossy(&o.stderr));
    }
    /// A small folder like the app's: a song of the person's own that was edited, one in two styles, one on loan, one that
    /// isn't all there, and a click.
    pub fn sample(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("livestems-playback-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let songs = home.join("Documents/Songs/32-1-10");
        std::fs::create_dir_all(&songs).unwrap();
        std::fs::create_dir_all(home.join(BASE).parent().unwrap()).unwrap();
        // 120 BPM; every bar begins with a tick
        let r = 44100;
        let ticks = |every: f64, f: f32| {
            let mut x = vec![0.0f32; r * 17];
            for b in 0..(16.5 / every) as usize {
                let at = (b as f64 * every * r as f64) as usize;
                (0..600).for_each(|i| x[at + i] = (i as f32 * f).sin() * 0.7 * (1.0 - i as f32 / 600.0));
            }
            x
        };
        let wav = home.join("x.wav");
        for (n, x) in [(101, ticks(0.5, 0.3)), (102, ticks(2.0, 0.2)), (103, ticks(1.0, 0.05)), (104, ticks(2.0, 0.1)), (105, ticks(2.0, 0.15))] {
            crate::sound::pcm::write_wav(&wav, &x, 1, r as u32).unwrap();
            run("/usr/bin/afconvert", &["-f", "m4af", "-d", "aac", &wav.to_string_lossy(), &songs.join(format!("{n}.m4a")).to_string_lossy()]);
        }
        let track = |a: u32, stem: u32, part: u32, style: u32, name: &str, more: &str| {
            let file = if stem > 9 { format!("{stem}.m4a") } else { "silence.m4a".into() };
            format!("insert into ZSONGTRACK values({a},{style},1,{},{},10,{stem},{part},{stem},{},'{file}','{name}');", (part == 44 || part == 51) as u8, more.contains("mute") as u8, if more.contains("half") { 0.5 } else { 0.8 })
        };
        let cut = |a: u32, k: u32, from: f64, to: f64, kind: u32, trim: f64| format!("insert into ZSONGSECTION values({a},{k},{from},{to},0,{trim},{kind},{},{},null,null);", if k == 3 { 17 } else { 0 }, (k == 2) as u8);
        let song = |pk: u32, name: &str, work: i32, rent: &str| format!("insert into ZSONG values({pk},'{name}',null,'Band',10,null,120.0,null,120.0,{rent},{work},0,'[{{\"timeCode\":\"00:00:000\",\"beatsPerBar\":4,\"beatUnit\":4,\"time\":0}},{{\"timeCode\":\"00:08:000\",\"beatsPerBar\":2,\"beatUnit\":4,\"time\":16}},{{\"timeCode\":\"00:09:000\",\"beatsPerBar\":4,\"beatUnit\":4,\"time\":18}}]',3,null,1,{});", 100 - pk);
        let own = "0,0,0,0,null,null,null";
        let sql = [
            "create table ZSONG(Z_PK,ZTITLE,ZCUSTOMNAME,ZARTISTNAME,ZKEYID,ZKEYIDFORSHIFT,ZBPM,ZBPMFORSHIFT,ZBPMORIGINAL,ZRENTALID,ZRENTALPREVIEWID,ZFREERENTAL,ZUNOWNED,ZEXPIRATION,ZRENTALEXPIRATIONDATE,ZRENTALPREVIEWEXPIRATIONDATE,ZWORKINGCOPYARRANGEMENTID,ZLASTSAVEDARRANGEMENTID,ZTIMESIGNATURESDATA,ZSTOREDTIMESIGNATUREIDORIGINAL,ZARTWORKDATA,ZSETLIST,Z_FOK_SETLIST);
             create table ZSETLIST(Z_PK,ZTITLE); insert into ZSETLIST values(1,'Sunday');
             create table ZSONGARRANGEMENT(Z_PK,ZID,ZSONG,ZENDFADE,ZMASTERVOLUMELEVEL);
             insert into ZSONGARRANGEMENT values(1,0,1,0,1.0),(2,-77,1,1,0.9),(3,0,2,0,1.0),(4,0,3,0,1.0),(5,0,4,0,1.0),(6,0,5,0,1.0),(7,0,6,0,1.0);
             create table ZSONGTRACK(ZARRANGEMENT,ZGENREID,ZINCLUDED,ZISCLICKORGUIDE,ZISMUTED,ZKEYID,ZORDERBY,ZPARTID,ZSTEMID,ZVOLUME,ZFILENAME,ZTITLE);
             create table ZSONGSECTION(ZARRANGEMENT,Z_FOK_ARRANGEMENT,ZSTARTTIMEORIGINAL,ZENDTIMEORIGINAL,ZSTOREDSTARTTIMETRIMOFFSET,ZSTOREDENDTIMETRIMOFFSET,ZSTOREDSECTIONTYPE,ZEDITEDSECTIONTYPEID,ZPRESETINFINITELOOP,ZSTOREDPLAYCOUNTIN,ZSTOREDPLAYGUIDECUE);
             create table ZSONGTEMPO(ZSONG,ZSTOREDBPM,ZSTOREDTIMECODE,ZSTOREDTEMPOID); insert into ZSONGTEMPO values(1,120.0,0.0,1);
             create table ZSONGBUS(ZARRANGEMENT,ZID,ZMUTED,ZVOLUME); insert into ZSONGBUS values(2,4,0,0.5),(2,10,1,1.0);
             create table ZSONGGENRE(ZSONG,ZGENREID,ZTITLE,ZISUNOWNED,ZRENTALID,ZITEMEXPIRATIONDATE); insert into ZSONGGENRE values(2,0,'Click/Guide',0,0,null),(2,1,'Rock',0,0,null),(2,2,'Gospel',0,0,5.0);
             create table ZMETADATASECTION(ZPARTID,ZTITLE,ZLOCALE); insert into ZMETADATASECTION values(7,'Count Off','en'),(18,'Verse','en'),(18,'Verso','es'),(64,'Chorus 1','en'),(17,'Vamp','en');
             create table ZMETADATAKEY(ZID,ZTITLE); insert into ZMETADATAKEY values(10,'C#m');
             create table ZMETADATATIMESIGNATURE(ZSTOREDID,ZBEATSPERBAR,ZBEATUNIT); insert into ZMETADATATIMESIGNATURE values(3,4,4);
             create table ZMETADATATRACK(ZPARTID,ZBUSIDORIGINAL); insert into ZMETADATATRACK values(44,1),(51,16),(7,4),(24,6),(1203,10);".to_string(),
            song(1, "Mine", -77, own) + &song(2, "Styles", 0, own) + &song(3, "Lent", 0, "9,0,0,0,null,8.0,null") + &song(4, "Not here", 0, own) + &song(5, "Click", 0, own) + &song(6, "Not mine", 0, "0,0,0,1,null,null,null"),
            track(1, 101, 44, 0, "Click Track", "") + &track(2, 101, 44, 0, "Click Track", "") + &track(2, 1, 1252, 0, "1/4", "") + &track(2, 102, 7, 0, "Bass", "half") + &track(2, 103, 1203, 0, "Original Song", "") + &track(2, 104, 24, 0, "Theremin", "mute"),
            track(3, 0, 44, 0, "Click", "") + &track(3, 104, 24, 1, "Keys", "") + &track(3, 105, 1206, 2, "Deep", ""),
            track(4, 102, 7, 0, "Bass", "") + &track(5, 102, 7, 0, "Bass", "") + &track(5, 999, 24, 0, "Keys", "") + &track(6, 0, 44, 0, "Click", "") + &track(7, 102, 7, 0, "Bass", ""),
            // the working copy: a chorus moved to the front, cut short, and times rounded to a thousandth
            cut(1, 1, 0.0, 2.0, 7, 0.0) + &cut(2, 1, 9.0, 13.0, 64, 0.0) + &cut(2, 2, 2.001, 8.0, 18, 0.5) + &cut(2, 3, 13.0, 15.0, 18, 0.0),
            (3..8).map(|a| cut(a, 1, 0.0, 2.0, 7, 0.0) + &cut(a, 4, 2.0, 16.0, 18, 0.0)).collect(),
        ]
        .concat();
        run("/usr/bin/sqlite3", &[&home.join(BASE).to_string_lossy(), &sql]);
        home
    }
    #[test]
    fn a_folder_left_behind_is_not_offered() {
        let home = std::env::temp_dir();
        assert!(in_use(&home, "com.apple.finder"));
        assert!(!in_use(&home, "com.example.nobody-made-this"), "the app is gone, its folder isn't");
        assert!(!in_use(&home.join("never-made"), "com.apple.finder"), "the app was never opened");
    }
    #[test]
    fn a_song_comes_over_as_it_was_set_up() {
        let home = sample("over");
        let l = look(&home).unwrap();
        assert_eq!(l.iter().map(|f| (f.title.as_str(), f.why)).collect::<Vec<_>>(), [("Not mine", Some(Why::Lent)), ("Click", Some(Why::Bare)), ("Not here", Some(Why::Absent)), ("Lent", Some(Why::Lent)), ("Styles (Rock)", None), ("Styles (Gospel)", Some(Why::Lent)), ("Mine", None)]);
        let pr = Progress::default();
        let (d, _) = open(&l, &pr).unwrap();
        assert_eq!(d.iter().map(|d| (d.title.as_str(), d.stems.len(), d.click)).collect::<Vec<_>>(), [("Styles (Rock)", 1, true), ("Mine", 4, false)], "nothing on loan is read");
        let s = d[1].song(1.0);
        assert_eq!((s.artist.as_str(), s.key, s.minor, s.bpm, s.end_fade, s.master), ("Band", 1, true, 120.0, true, 0.9));
        assert_eq!(s.tracks.iter().map(|t| (t.name.as_str(), t.bus, t.vol, t.mute)).collect::<Vec<_>>(), [("Click Track", B_CLICK, 0.8, false), ("Bass", 5, 0.25, false), ("Theremin", 7, 0.8, true), ("Original Song", B_REF, 0.8, true)]);
        assert_eq!(s.sections.iter().map(|x| (x.kind, x.num, x.infinite)).collect::<Vec<_>>(), [(Kind::Chorus, 1, false), (Kind::Verse, 0, true), (Kind::Vamp, 0, false)]);
        assert_eq!(s.tempos.iter().map(|t| (t.num, t.den, t.bpm)).collect::<Vec<_>>(), [(4, 4, 120.0), (2, 4, 120.0), (4, 4, 120.0)]);
        // every bar begins with a tick, in the file as our decoder reads it
        let (x, ch, r) = crate::sound::pcm::decode(&s.tracks[1].path).unwrap();
        let loud = |t: f64| x[(t * r as f64) as usize * ch..][..(0.012 * r as f64) as usize * ch].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let by = s.tempos[0].time;
        assert!(by > 0.02, "the encoder's silence is known: {by}");
        assert!((s.sections[1].start - by - 2.0).abs() < 1e-9 && (s.sections[1].len() - 5.5).abs() < 1e-9, "on the bar, and cut short");
        for t in [by, s.sections[1].start] {
            assert!(loud(t) > 0.4 && loud(t - 0.014) < 0.05, "the music starts at {t}: {} {}", loud(t - 0.014), loud(t));
        }
        assert!(home.join("Documents/Songs/32-1-10/102.m4a").exists());
        std::fs::remove_dir_all(&home).unwrap();
        assert!(look(&home).is_err_and(|e| crate::screen::thai::plain(&Lang::Th.tell(&e)).contains("ไม่พบ")));
    }
    #[test]
    fn tempo_changes_fit_the_sections() {
        let none = HashMap::new();
        let row = |a: f64, b: f64| Row([("ZSTARTTIMEORIGINAL", Cell::Num(a)), ("ZENDTIMEORIGINAL", Cell::Num(b))].into());
        // four bars at 120, then 60: said once, or twice for a jump
        let l = [row(0.0, 8.0), row(8.0, 16.0), row(16.0, 24.0)];
        let l: Vec<&Row> = l.iter().collect();
        for t in [&[(0.0, 120.0), (8.0, 60.0)][..], &[(0.0, 120.0), (8.0, 120.0), (8.0, 60.0)]] {
            let p = lay(&l, &none, t, &[(0.0, 4, 4)]);
            assert_eq!(p.tempos.iter().map(|t| (t.time, t.bpm)).collect::<Vec<_>>(), [(0.0, 120.0), (8.0, 60.0)]);
            assert!(p.notes.is_empty());
        }
        // 6/8 where the tempo counts dotted quarters: a bar of two of them
        let l = [row(0.0, 8.0), row(8.0, 18.0), row(18.0, 24.0)];
        let l: Vec<&Row> = l.iter().collect();
        let p = lay(&l, &none, &[(0.0, 60.0)], &[(0.0, 6, 8)]);
        assert!((p.tempos[0].bar_secs() - 2.0).abs() < 1e-9, "{:?}", p.tempos);
        assert_eq!([key_of("C"), key_of("Bbm"), key_of("F#"), key_of("Ab"), key_of("?")], [Some((0, false)), Some((10, true)), Some((6, false)), Some((8, false)), None]);
    }
}
