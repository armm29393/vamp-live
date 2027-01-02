//! Where things are saved, and reading and writing them.
use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Where the app's folder belongs, and where it was while the app was called LiveStems.
fn homes() -> (PathBuf, PathBuf) {
    if let Some(d) = std::env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows)).map(PathBuf::from) {
        return (d.join("Vamp Live"), d.join("LiveStems"));
    }
    let home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default());
    if cfg!(target_os = "macos") {
        let d = home.join("Library/Application Support");
        (d.join("Vamp Live"), d.join("LiveStems"))
    } else {
        (home.join(".vamplive"), home.join(".livestems"))
    }
}
/// ~/Library/Application Support/Vamp Live, or %LOCALAPPDATA%\Vamp Live on Windows.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LIVESTEMS_DATA") {
        return d.into();
    }
    // tests never come near the person's own songs, whichever of them asks first
    if cfg!(test) {
        return std::env::temp_dir().join("livestems-test");
    }
    // the same one for as long as the app runs, whatever another copy of it does meanwhile
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let (now, before) = homes();
        // still the old one when it couldn't be moved, or when only a picture is taken
        if !now.exists() && before.is_dir() { before } else { now }
    })
    .clone()
}
/// Moves the person's setlists, library and settings out of the folder they were in under the app's old name.
/// Comes before the first `data_dir`. When it can't be done, that folder simply stays in use.
pub fn move_in() {
    if std::env::var_os("LIVESTEMS_DATA").is_none() && !cfg!(test) {
        let (now, before) = homes();
        if let Err(e) = bring_along(&before, &now) {
            eprintln!("the folder keeps its old name: {e}");
        }
    }
}
fn bring_along(before: &Path, now: &Path) -> std::io::Result<()> {
    // what is a link was left by an earlier move
    if now.exists() || !before.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    std::fs::rename(before, now)?;
    // the old app, while it is still there, goes on with the same setlists
    #[cfg(unix)]
    std::os::unix::fs::symlink(now.file_name().unwrap_or_default(), before)?;
    Ok(())
}
/// What the app makes in its folder. A reset takes only these, as a folder named with LIVESTEMS_DATA may hold other things.
const OURS: [&str; 12] = ["setlists", "library", "cache", "last.json", "last.tmp", "practice songs", "voices", "covers", "ableton", "problems.txt", "machine-test", "machine-tests"];
/// Lies in the folder from the moment a reset is asked for until all of it is gone.
const RESET: &str = "reset";

pub fn ask_reset(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(RESET), "")
}
/// Deletes what the app has kept, if that was asked for. It is tried as the app closes, and once more as it opens:
/// Windows doesn't delete a file that is still in use.
pub fn finish_reset(dir: &Path) {
    if !dir.join(RESET).exists() {
        return;
    }
    let mut all = true;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // the settings, and any that were put aside as damaged
        if OURS.contains(&name.as_str()) || (name.starts_with("settings") && (name.ends_with(".json") || name.ends_with(".tmp"))) {
            let p = e.path();
            let r = if e.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
            all &= r.is_ok();
        }
    }
    if all {
        let _ = std::fs::remove_file(dir.join(RESET));
    }
}
fn led(p: PathBuf, from: &Path, to: &Path) -> PathBuf {
    match p.strip_prefix(from) {
        Ok(rest) => to.join(rest),
        Err(_) => p,
    }
}
/// Reads the place of a file. One inside the app's own folder may have been saved while that had its old name.
pub fn place<'a, D: Deserializer<'a>>(d: D) -> Result<PathBuf, D::Error> {
    let (p, (now, before)) = (PathBuf::deserialize(d)?, homes());
    Ok(if data_dir() == now { led(p, &before, &now) } else { p })
}
pub fn maybe_place<'a, D: Deserializer<'a>>(d: D) -> Result<Option<PathBuf>, D::Error> {
    #[derive(Deserialize)]
    struct At(#[serde(deserialize_with = "place")] PathBuf);
    Ok(Option::<At>::deserialize(d)?.map(|p| p.0))
}
/// The place of a file as it was before the app's folder got its new name. What is prepared from a file is kept under that,
/// so nothing had to be prepared again for the new name.
pub fn first_place(p: &Path) -> PathBuf {
    let (now, before) = homes();
    led(p.into(), &now, &before)
}
/// Writes to a side file first, so a crash can't leave half a setlist.
pub fn save_json<T: Serialize>(path: &Path, v: &T) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path)
}
/// What a saved file holds: nothing when there is no such file, an error when it is there but can't be read.
pub fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> std::io::Result<Option<T>> {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(std::io::Error::other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
pub fn load_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    read_json(path).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_reset_takes_what_the_app_made_and_nothing_else() {
        let d = std::env::temp_dir().join(format!("livestems-reset-{}", super::super::new_id()));
        for f in ["setlists/1.json", "library/7/a.wav", "cache/x.pcm", "settings.json", "settings (damaged).json", "last.json", "holiday/photo.jpg", "notes.txt"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "x").unwrap();
        }
        // nobody asked
        finish_reset(&d);
        assert!(d.join("settings.json").exists());
        ask_reset(&d).unwrap();
        finish_reset(&d);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["holiday", "notes.txt"]);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn everything_comes_along_to_the_new_name() {
        let d = std::env::temp_dir().join(format!("livestems-move-{}", super::super::new_id()));
        let (now, before) = (d.join("Vamp Live"), d.join("LiveStems"));
        // nothing to bring on a new computer
        std::fs::create_dir_all(&d).unwrap();
        bring_along(&before, &now).unwrap();
        assert!(!now.exists() && before.symlink_metadata().is_err());
        std::fs::create_dir_all(before.join("library/7")).unwrap();
        std::fs::write(before.join("library/7/a.wav"), "sound").unwrap();
        bring_along(&before, &now).unwrap();
        assert_eq!(std::fs::read(now.join("library/7/a.wav")).unwrap(), b"sound");
        // the old app finds it as well, and what it saves is not lost
        #[cfg(unix)]
        {
            std::fs::write(before.join("last.json"), "1").unwrap();
            assert_eq!(std::fs::read(now.join("last.json")).unwrap(), b"1");
        }
        // once is enough, and a folder that is in use already is never covered
        bring_along(&before, &now).unwrap();
        #[cfg(unix)]
        std::fs::remove_file(&before).unwrap();
        std::fs::create_dir_all(&before).unwrap();
        std::fs::write(before.join("last.json"), "2").unwrap();
        bring_along(&before, &now).unwrap();
        assert!(before.join("last.json").exists() && now.join("library/7/a.wav").exists());
        // songs saved with the old name in their paths are led to the new one, all others stay
        assert_eq!(led(before.join("library/7/a.wav"), &before, &now), now.join("library/7/a.wav"));
        for p in [d.join("LiveStems 2/a.wav"), "a.wav".into(), PathBuf::new()] {
            assert_eq!(led(p.clone(), &before, &now), p);
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
