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
