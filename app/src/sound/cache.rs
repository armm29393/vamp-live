//! The prepared copies on disk: which of them the setlists still need, and letting go of the others.
//! A song in another key or tempo, or on a device with another rate, has copies of its own, and the ones before stay behind.
use super::pcm::Want;
use crate::model::{data_dir, first_place, read_json, Setlist, Song};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The rates sound devices run at. What was prepared for the desk in the hall is needed there, also when somebody
/// clears up at home, where the sound comes out of the computer.
const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
/// Copies nobody needs go by themselves when they weren't used for this long.
pub const STALE: Duration = Duration::from_secs(30 * 24 * 3600);
/// What is newer than this may have been made just now, for a change that came after the setlists were gone through.
pub const FRESH: Duration = Duration::from_secs(60);
/// A file still being written is newer than this; an older one was left by a crash.
const WRITING: Duration = Duration::from_secs(3600);

/// How much there is, in bytes.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Kept {
    pub used: u64,
    pub spare: u64,
    /// tracks whose file is gone and setlists that can't be read: their copies can't be told from those nobody needs
    pub unknown: usize,
}

pub fn dir() -> PathBuf {
    data_dir().join("cache")
}
/// Where the copy of a file is kept, or would be. Another file in its place gets another copy.
pub fn file(dir: &Path, w: &Want) -> std::io::Result<PathBuf> {
    let meta = std::fs::metadata(&w.path)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    Want { path: first_place(&w.path), ..w.clone() }.hash(&mut h);
    meta.len().hash(&mut h);
    meta.modified().ok().hash(&mut h);
    Ok(dir.join(format!("{:016x}.pcm", h.finish())))
}
/// Remembers that a copy is in use, once a day.
pub fn mark(file: &Path) {
    if age(file).is_some_and(|a| a > Duration::from_secs(24 * 3600)) {
        let _ = std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(SystemTime::now()));
    }
}
fn age(file: &Path) -> Option<Duration> {
    // a time that is still to come counts as now
    Some(SystemTime::now().duration_since(file.metadata().ok()?.modified().ok()?).unwrap_or_default())
}

/// The songs of all setlists, with `open` as it is now instead of as it was saved, and how many setlists can't be read.
pub fn all_songs(lists: &Path, open: Setlist) -> (Vec<Song>, usize) {
    let (mut l, mut bad, now) = (vec![], 0, format!("{}.json", open.id));
    for p in std::fs::read_dir(lists).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.extension().is_some_and(|e| e == "json") && p.file_name().is_some_and(|n| *n != *now) {
            match read_json::<Setlist>(&p) {
                Ok(s) => l.extend(s.into_iter().flat_map(|s| s.songs)),
                Err(_) => bad += 1,
            }
        }
    }
    l.extend(open.songs);
    (l, bad)
}
/// The copies these songs play from, on any device, and how many tracks have no file to go by.
pub fn needed(dir: &Path, songs: &[Song], rate: u32) -> (HashSet<PathBuf>, usize) {
    let (mut l, mut lost) = (HashSet::new(), 0);
    for s in songs {
        for w in Want::of(s, rate) {
            match file(dir, &w) {
                Ok(f) => {
                    l.insert(f);
                    l.extend(RATES.iter().filter_map(|r| file(dir, &Want { rate: *r, ..w.clone() }).ok()));
                }
                Err(_) => lost += 1,
            }
        }
    }
    (l, lost)
}
/// The copies not needed and not used for `rest`, with their sizes. Anything else in the folder isn't ours to touch.
fn spare(dir: &Path, needed: &HashSet<PathBuf>, rest: Duration) -> Vec<(PathBuf, u64)> {
    let old = |p: &Path, than: Duration| age(p).is_some_and(|a| a >= than);
    let mut l: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    l.retain(|p| match p.extension().and_then(|e| e.to_str()) {
        Some("pcm") => !needed.contains(p) && old(p, rest),
        Some("tmp") => old(p, WRITING.max(rest)),
        _ => false,
    });
    l.into_iter().filter_map(|p| p.metadata().ok().map(|m| m.len()).map(|n| (p, n))).collect()
}
pub fn look(dir: &Path, needed: &HashSet<PathBuf>) -> Kept {
    let all: u64 = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
    let spare = spare(dir, needed, FRESH).iter().map(|f| f.1).sum();
    Kept { used: all.saturating_sub(spare), spare, unknown: 0 }
}
/// Deletes what `spare` finds. The answer is how much room that gave; Windows keeps what is still being played from.
pub fn sweep(dir: &Path, needed: &HashSet<PathBuf>, rest: Duration) -> u64 {
    spare(dir, needed, rest).into_iter().filter(|(p, _)| std::fs::remove_file(p).is_ok()).map(|f| f.1).sum()
}

/// Deletes every copy, the needed ones as well. Windows keeps a file somebody still plays from, and it takes the player a moment to
/// let go of all of them.
pub fn empty(dir: &Path) -> u64 {
    let (mut l, mut freed) = (spare(dir, &HashSet::new(), Duration::ZERO), 0);
    for _ in 0..30 {
        l.retain(|(p, n)| {
            let gone = std::fs::remove_file(p).is_ok();
            freed += if gone { *n } else { 0 };
            !gone && p.exists()
        });
        if l.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    fn aged(p: &Path, days: u64) {
        let t = SystemTime::now() - Duration::from_secs(days * 24 * 3600 + 600);
        std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }
    fn song(path: &Path) -> Song {
        let t = Track { id: new_id(), path: path.into(), bus: 8, ..Default::default() };
        Song { id: new_id(), tracks: vec![t], ..Song::click_pad() }
    }
    /// A folder with an audio file, a cache and setlists, and a copy in it for each of `l`.
    fn place(l: &[(&Song, u32)]) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("livestems-cache-{}", new_id()));
        let c = d.join("cache");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::create_dir_all(d.join("setlists")).unwrap();
        for (s, r) in l {
            copy(&c, s, *r);
        }
        (d, c)
    }
    fn copy(c: &Path, s: &Song, rate: u32) -> PathBuf {
        let f = file(c, &Want::of(s, rate)[0]).unwrap();
        std::fs::write(&f, [0; 100]).unwrap();
        aged(&f, 1);
        f
    }
    fn wav() -> PathBuf {
        let p = std::env::temp_dir().join(format!("livestems-cache-{}.wav", new_id()));
        std::fs::write(&p, "sound").unwrap();
        p
    }
    /// What is worked out here is the very file the player gets its sound from.
    #[test]
    fn names_are_those_of_the_player() {
        let p = std::env::temp_dir().join(format!("livestems-cache-{}.wav", new_id()));
        crate::sound::pcm::write_wav(&p, &[0.5; 4800], 1, 48_000).unwrap();
        let w = &Want::of(&song(&p), 48_000)[0];
        let f = file(&dir(), w).unwrap();
        crate::sound::pcm::prepare(w).unwrap();
        assert!(f.exists());
        // used again after a while: that keeps it
        aged(&f, 40);
        crate::sound::pcm::prepare(w).unwrap();
        assert!(age(&f).unwrap() < FRESH);
        std::fs::remove_file(f).unwrap();
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn only_what_no_setlist_needs_goes() {
        let p = wav();
        // one song in the open setlist, one in another, and the first as it was in another key
        let (open, other) = (song(&p), Song { bpm: 90.0, ..song(&p) });
        let before = Song { bpm: open.bpm * 1.1, ..open.clone() };
        let (d, c) = place(&[(&open, 48_000), (&open, 44_100), (&other, 44_100)]);
        let old = copy(&c, &before, 48_000);
        std::fs::write(c.join("notes.txt"), "mine").unwrap();
        aged(&c.join("notes.txt"), 99);
        let set = |s: &Song| Setlist { id: new_id(), songs: vec![s.clone()], ..Default::default() };
        let (now, l) = (set(&open), d.join("setlists"));
        save_json(&l.join("1.json"), &set(&other)).unwrap();
        // the open one was saved before the change
        save_json(&l.join(format!("{}.json", now.id)), &Setlist { songs: vec![before], ..now.clone() }).unwrap();
        let (songs, bad) = all_songs(&l, now.clone());
        assert_eq!((songs.len(), bad), (2, 0));
        let (need, lost) = needed(&c, &songs, 48_000);
        assert_eq!((lost, look(&c, &need).spare, look(&c, &need).used), (0, 100, 304));
        // by itself only after a long time, by hand at once
        assert_eq!(sweep(&c, &need, STALE), 0);
        assert_eq!(sweep(&c, &need, FRESH), 100);
        assert!(!old.exists() && std::fs::read_dir(&c).unwrap().count() == 4);
        // the other setlist is gone: its copies are kept for a month
        std::fs::remove_file(l.join("1.json")).unwrap();
        let need = needed(&c, &all_songs(&l, now).0, 48_000).0;
        assert_eq!(sweep(&c, &need, STALE), 0);
        aged(&file(&c, &Want::of(&other, 44_100)[0]).unwrap(), 31);
        aged(&file(&c, &Want::of(&open, 44_100)[0]).unwrap(), 31);
        assert_eq!(sweep(&c, &need, STALE), 100, "what is needed stays however old it is");
        std::fs::remove_dir_all(d).unwrap();
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn what_is_being_made_is_left_alone() {
        let (d, c) = place(&[]);
        let none = HashSet::new();
        let (new, half, left) = (c.join("a.pcm"), c.join("b-1.tmp"), c.join("c-2.tmp"));
        for f in [&new, &half, &left] {
            std::fs::write(f, [0; 10]).unwrap();
        }
        aged(&left, 1);
        assert_eq!(sweep(&c, &none, FRESH), 10);
        assert!(new.exists() && half.exists() && !left.exists());
        // everything, by hand: still not what another thread is writing
        assert_eq!(sweep(&c, &none, Duration::ZERO), 10);
        assert!(!new.exists() && half.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn everything_goes_when_asked() {
        let p = wav();
        let s = song(&p);
        let (d, c) = place(&[(&s, 48_000), (&s, 44_100)]);
        std::fs::write(c.join("d.pcm"), [0; 10]).unwrap();
        std::fs::write(c.join("notes.txt"), "mine").unwrap();
        std::fs::write(c.join("e-1.tmp"), "half").unwrap();
        assert_eq!(empty(&c), 210, "the needed ones and the newest too");
        assert_eq!(std::fs::read_dir(&c).unwrap().count(), 2, "nothing that isn't a copy");
        assert_eq!((empty(&c), empty(&d.join("none"))), (0, 0));
        std::fs::remove_dir_all(d).unwrap();
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn says_what_it_can_not_tell() {
        let p = wav();
        let (d, c) = place(&[]);
        std::fs::write(d.join("setlists/2.json"), "{ half").unwrap();
        let (songs, bad) = all_songs(&d.join("setlists"), Setlist { id: 1, songs: vec![song(&p), song(&d.join("gone.wav"))], ..Default::default() });
        assert_eq!((songs.len(), bad, needed(&c, &songs, 48_000).1), (2, 1, 1));
        // no folder at all is nothing to worry about
        assert_eq!(look(&d.join("none"), &HashSet::new()), Kept::default());
        std::fs::remove_dir_all(d).unwrap();
        std::fs::remove_file(p).unwrap();
    }
}
