//! Keeps the computer and its screen awake while this value exists.
#[cfg(target_os = "macos")]
pub struct Awake(std::process::Child);
#[cfg(target_os = "macos")]
impl Awake {
    pub fn hold() -> Option<Awake> {
        std::process::Command::new("caffeinate").args(["-di", "-w", &std::process::id().to_string()]).spawn().ok().map(Awake)
    }
}
#[cfg(target_os = "macos")]
impl Drop for Awake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows ties this to the thread that asked, so hold and let go on the same one: the one that keeps the show going (`app/keeper.rs`).
#[cfg(windows)]
pub struct Awake(());
#[cfg(windows)]
impl Awake {
    pub fn hold() -> Option<Awake> {
        crate::system::win::stay_awake(true);
        Some(Awake(()))
    }
}
#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        crate::system::win::stay_awake(false);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub struct Awake(());
#[cfg(not(any(target_os = "macos", windows)))]
impl Awake {
    pub fn hold() -> Option<Awake> {
        None
    }
}
