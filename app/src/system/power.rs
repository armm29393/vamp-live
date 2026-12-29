//! Is the computer plugged in, and how full is its battery?

/// (running on the battery, percent left). None without a battery, or when nobody can tell. Takes a moment.
#[cfg(target_os = "macos")]
pub fn battery() -> Option<(bool, u8)> {
    let o = std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().ok()?;
    read(&String::from_utf8_lossy(&o.stdout))
}
#[cfg(windows)]
pub fn battery() -> Option<(bool, u8)> {
    crate::system::win::battery()
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn battery() -> Option<(bool, u8)> {
    None
}
#[cfg(any(target_os = "macos", test))]
fn read(s: &str) -> Option<(bool, u8)> {
    let digits = s.split('%').next().filter(|_| s.contains('%'))?.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    Some((s.contains("'Battery Power'"), digits.parse().ok().filter(|n| *n <= 100)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_battery() {
        let on = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=123)\t41%; discharging; 2:10 remaining present: true\n";
        assert_eq!(read(on), Some((true, 41)));
        assert_eq!(read(&on.replace("Battery Power", "AC Power").replace("41%", "100%")), Some((false, 100)));
        assert_eq!(read("Now drawing from 'AC Power'\n"), None, "a computer without a battery");
    }
}
