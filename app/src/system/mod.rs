//! The world around the app: MIDI, the phone remote, and the operating system.
pub mod apps;
pub mod awake;
pub mod beside;
pub mod icon;
pub mod menu;
pub mod midi;
pub mod notes;
pub mod power;
pub mod quit;
pub mod remote;
pub mod sqlite;
#[cfg(windows)]
pub mod win;

/// Today where this computer is, as the days since 1 January 1970.
#[cfg(target_os = "macos")]
pub fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    (now + objc2_foundation::NSTimeZone::localTimeZone().secondsFromGMT() as i64).div_euclid(86400)
}
#[cfg(windows)]
pub use win::today;
#[cfg(not(any(target_os = "macos", windows)))]
pub fn today() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86400)
}
/// The languages the person at this computer reads, best first and written like "th-TH", and the country it is in, like "TH".
#[cfg(target_os = "macos")]
pub fn locale() -> (Vec<String>, String) {
    use objc2_foundation::NSLocale;
    let read = NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect();
    (read, country(&NSLocale::currentLocale().localeIdentifier().to_string()))
}
#[cfg(windows)]
pub use win::locale;
#[cfg(not(any(target_os = "macos", windows)))]
pub fn locale() -> (Vec<String>, String) {
    let l = std::env::var("LANG").unwrap_or_default();
    (vec![l.split('.').next().unwrap_or_default().replace('_', "-")], country(&l))
}
/// The country in a name like "th_TH.UTF-8" or "en_US@rg=thzzzz", which is American English in Thailand.
#[cfg(any(test, not(windows)))]
fn country(l: &str) -> String {
    let (name, more) = l.split_once(['@', '.']).unwrap_or((l, ""));
    let own = more.split(['@', ';']).find_map(|m| m.strip_prefix("rg=")).and_then(|c| c.get(..2));
    own.or_else(|| name.split(['_', '-']).skip(1).find(|p| p.len() == 2)).unwrap_or_default().to_uppercase()
}
/// Is this computer dark or light? None where nobody can say.
#[cfg(target_os = "macos")]
pub fn dark(_: &eframe::egui::Context) -> Option<bool> {
    // a window that was told to be dark or light hears nothing more of the computer's own choice, so the app as a whole is asked
    let main = objc2::MainThreadMarker::new()?;
    let look = objc2_app_kit::NSApplication::sharedApplication(main).effectiveAppearance();
    Some(look.name().to_string().contains("Dark"))
}
#[cfg(not(target_os = "macos"))]
pub fn dark(ctx: &eframe::egui::Context) -> Option<bool> {
    ctx.system_theme().map(|t| t == eframe::egui::Theme::Dark)
}
/// Opens a folder in Finder or Explorer.
pub fn show_folder(d: &std::path::Path) {
    let app = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    let _ = std::process::Command::new(app).arg(d).spawn();
}
/// Has the system wake this thread on time, as somebody waits for what it does. Not for the sound thread, which has its own.
#[cfg(target_os = "macos")]
pub fn prompt() {
    const USER_INTERACTIVE: u32 = 0x21;
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    // SAFETY: only says something about the thread that calls it
    unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
}
#[cfg(windows)]
pub use win::prompt;
#[cfg(not(any(target_os = "macos", windows)))]
pub fn prompt() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_out_of_every_kind_of_name() {
        let l = ["en_TH", "th_TH", "en_US@rg=thzzzz", "th_TH@calendar=gregorian", "en_US@calendar=buddhist;rg=thzzzz", "zh-Hans_TH", "th_TH.UTF-8"];
        assert_eq!(l.map(country), ["TH"; 7]);
        assert_eq!(["es_419", "en", "C.UTF-8", "", "en_US@rg=t"].map(country), ["", "", "", "", "US"]);
        // whatever this computer is set to
        let (read, at) = locale();
        assert!(cfg!(not(target_os = "macos")) || !read.is_empty(), "a Mac always says what its person reads");
        assert!(at.is_empty() || at.len() == 2, "{at}");
    }
}
