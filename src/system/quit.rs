//! Keeps ⌘Q, Quit in the menu bar or the Dock, and logging out from stopping the music.
//! macOS ends the app for all of these without closing its window, so the window's own check never hears of it.
//! Windows does the same when it shuts down, restarts or logs out.
use crate::sound::engine::Shared;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

static PLAYER: Mutex<Option<Arc<Shared>>> = Mutex::new(None);
static REFUSED: AtomicBool = AtomicBool::new(false);
static UNSAVED: AtomicBool = AtomicBool::new(false);

/// Tells which player to look at; another sound device brings another one.
pub fn watch(sh: &Arc<Shared>) {
    let mut p = PLAYER.lock().unwrap_or_else(|e| e.into_inner());
    if !p.as_ref().is_some_and(|p| Arc::ptr_eq(p, sh)) {
        *p = Some(sh.clone());
    }
}
/// Tells whether quitting would lose something that couldn't be saved, so the person is asked first.
pub fn unsaved(yes: bool) {
    UNSAVED.store(yes, Relaxed);
}
/// Was the app asked to quit, and stayed, since the last time this was read?
pub fn refused() -> bool {
    REFUSED.swap(false, Relaxed)
}
pub fn allowed() -> bool {
    let on = PLAYER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| p.playing.load(Relaxed) || p.metro.load(Relaxed));
    let stay = on || UNSAVED.load(Relaxed);
    if stay {
        REFUSED.store(true, Relaxed);
    }
    !stay
}

/// The window library's application delegate has no say in quitting, so it is given one.
#[cfg(target_os = "macos")]
pub fn install(_: &eframe::CreationContext) {
    use std::ffi::{c_char, c_void, CStr};
    type P = *mut c_void;
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> P;
        fn object_getClass(o: P) -> P;
        fn sel_registerName(name: *const c_char) -> P;
        fn class_addMethod(class: P, sel: P, f: extern "C" fn(P, P, P) -> usize, types: *const c_char) -> bool;
        fn objc_msgSend();
    }
    // 0: stay, 1: quit now
    extern "C" fn should_terminate(_: P, _: P, _: P) -> usize {
        allowed() as usize
    }
    // SAFETY: called on the main thread once the app object and its delegate exist. Both messages take nothing and
    // return an object, and the method added has the signature AppKit gives `applicationShouldTerminate:`.
    unsafe {
        let ask: extern "C" fn(P, P) -> P = std::mem::transmute(objc_msgSend as *const ());
        let sel = |n: &CStr| sel_registerName(n.as_ptr());
        let app = ask(objc_getClass(c"NSApplication".as_ptr()), sel(c"sharedApplication"));
        if app.is_null() {
            return;
        }
        let delegate = ask(app, sel(c"delegate"));
        if !delegate.is_null() {
            class_addMethod(object_getClass(delegate), sel(c"applicationShouldTerminate:"), should_terminate, c"Q@:@".as_ptr());
        }
    }
}
#[cfg(windows)]
pub fn install(cc: &eframe::CreationContext) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
        crate::system::win::guard(h.hwnd.get());
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn install(_: &eframe::CreationContext) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quits_only_when_nothing_plays() {
        assert!(allowed() && !refused());
        let (a, b) = (Arc::new(Shared::new()), Arc::new(Shared::new()));
        a.playing.store(true, Relaxed);
        watch(&a);
        assert!(!allowed() && refused() && !refused(), "stays, and says so once");
        // another sound device: the old player doesn't count any more
        watch(&b);
        assert!(allowed() && !refused());
        b.playing.store(true, Relaxed);
        assert!(!allowed() && refused());
        b.playing.store(false, Relaxed);
        assert!(allowed());
        // the band plays to the metronome just the same
        b.metro.store(true, Relaxed);
        assert!(!allowed() && refused());
        b.metro.store(false, Relaxed);
        assert!(allowed());
        // changes that couldn't be saved are asked about as well
        unsaved(true);
        assert!(!allowed() && refused());
        unsaved(false);
        assert!(allowed() && !refused());
        #[cfg(windows)]
        shutting_down(&b);
    }
    /// Windows asks a real window, which stays only while something plays.
    #[cfg(windows)]
    fn shutting_down(p: &Shared) {
        use windows::core::w;
        use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::*};
        // SAFETY: a hidden window of this thread's own, closed at the end
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("test"), Default::default(), 0, 0, 9, 9, None, None, None, None);
            crate::system::win::guard(h.0);
            let ask = || SendMessageW(h, WM_QUERYENDSESSION, WPARAM(0), LPARAM(0)).0;
            assert_eq!((ask(), refused()), (1, false));
            p.playing.store(true, Relaxed);
            assert_eq!((ask(), refused()), (0, true));
            p.playing.store(false, Relaxed);
            assert_eq!(ask(), 1);
            DestroyWindow(h).unwrap();
        }
    }
}
