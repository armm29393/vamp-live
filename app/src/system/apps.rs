//! Is another app installed on this computer?

/// Asks macOS by the app's identifier, so it doesn't matter where the app lies or what it is called. The first question
/// takes a few milliseconds, the next ones next to nothing.
#[cfg(target_os = "macos")]
pub fn here(id: &str) -> bool {
    use objc2::{runtime::NSObjectProtocol, sel};
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    let (w, id) = (NSWorkspace::sharedWorkspace(), NSString::from_str(id));
    // macOS 11 names one copy only. Later ones name them all, and the first may be the one that was thrown away
    let l = if w.respondsToSelector(sel!(URLsForApplicationsWithBundleIdentifier:)) { w.URLsForApplicationsWithBundleIdentifier(&id).to_vec() } else { w.URLForApplicationWithBundleIdentifier(&id).into_iter().collect() };
    l.iter().filter_map(|u| u.path()).any(|p| kept(std::path::Path::new(&p.to_string())))
}
#[cfg(not(target_os = "macos"))]
pub fn here(_: &str) -> bool {
    false
}
/// macOS counts apps in the Trash, and for some seconds one that is gone. A place we may not look into counts as there.
#[cfg(target_os = "macos")]
fn kept(p: &std::path::Path) -> bool {
    !p.components().any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes") && p.try_exists().unwrap_or(true)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn knows_which_apps_are_installed() {
        assert!(here("com.apple.finder"));
        assert!(!here("com.example.nobody-made-this"));
        let dir = std::env::temp_dir().join(format!("vamp-apps-{}", std::process::id()));
        let (there, thrown) = (dir.join("One.app"), dir.join(".Trash/One.app"));
        std::fs::create_dir_all(&there).unwrap();
        std::fs::create_dir_all(&thrown).unwrap();
        assert!(kept(&there));
        assert!(!kept(&thrown), "in the Trash");
        assert!(!kept(&dir.join("Two.app")), "gone, though macOS still names it");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
