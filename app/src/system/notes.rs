//! What went wrong, written down for whoever mends it: `problems.txt` beside the settings. It never leaves this computer
//! by itself.
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

static FILE: OnceLock<PathBuf> = OnceLock::new();
/// A mistake in the picture comes back with every picture: once a minute is enough.
const AGAIN: Duration = Duration::from_secs(60);
/// It begins anew when it gets longer than this.
const LONG: u64 = 200_000;

/// From now on mistakes anywhere in the app are written down. Not in tests and pictures.
pub fn begin(file: PathBuf) {
    if FILE.set(file).is_err() {
        return;
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        usual(i);
        write(&format!("[{}] {i}", std::thread::current().name().unwrap_or("a worker")));
    }));
}
pub fn write(what: &str) {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let Some(f) = FILE.get() else { return };
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if l.as_ref().is_some_and(|l| l.0 == what && l.1.elapsed() < AGAIN) {
        return;
    }
    *l = Some((what.into(), Instant::now()));
    let long = f.metadata().is_ok_and(|m| m.len() > LONG);
    let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    let to = std::fs::OpenOptions::new().create(true).write(true).append(!long).truncate(long).open(f);
    // nobody is left to tell when this fails too
    let _ = to.and_then(|mut f| writeln!(f, "{} UTC, version {} ({})\n{what}\n", clock(at), env!("CARGO_PKG_VERSION"), option_env!("LIVESTEMS_BUILD").unwrap_or("-")));
}
/// Seconds since 1970 as a date and time.
pub fn clock(t: u64) -> String {
    let (d, s) = ((t / 86400) as i64, t % 86400);
    // days since 1 March of the year 0, so that a leap day comes last
    let d = d + 719_468;
    let (era, doe) = (d.div_euclid(146_097), d.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let m = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    format!("{}-{month:02}-{day:02} {:02}:{:02}:{:02}", yoe + era * 400 + (month < 3) as i64, s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_when() {
        assert_eq!(clock(0), "1970-01-01 00:00:00");
        assert_eq!(clock(951_827_696), "2000-02-29 12:34:56");
        assert_eq!(clock(1_798_502_400), "2026-12-29 00:00:00");
    }
}
