//! The menu bar on a Mac: its "About" opens the app's own page instead of the small panel macOS keeps for it.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ASKED: AtomicBool = AtomicBool::new(false);

/// Was the page asked for since the last time this was read?
pub fn about() -> bool {
    ASKED.swap(false, Relaxed)
}

/// The window library makes the menu before the app starts, so its first entry is only pointed somewhere else.
#[cfg(target_os = "macos")]
pub fn install() {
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
    // nobody reads what it returns: a menu entry's action has no answer
    extern "C" fn open(_: P, _: P, _: P) -> usize {
        ASKED.store(true, Relaxed);
        0
    }
    // SAFETY: called on the main thread once the app object, its delegate and the menu exist. Every message has the
    // signature AppKit gives it, one sent to nothing does nothing, and the delegate lives as long as the app.
    unsafe {
        let send = objc_msgSend as *const ();
        let ask: extern "C" fn(P, P) -> P = std::mem::transmute(send);
        let at: extern "C" fn(P, P, isize) -> P = std::mem::transmute(send);
        let find: extern "C" fn(P, P, P, P) -> isize = std::mem::transmute(send);
        let text: extern "C" fn(P, P, *const c_char) -> P = std::mem::transmute(send);
        let give: extern "C" fn(P, P, P) = std::mem::transmute(send);
        let sel = |n: &CStr| sel_registerName(n.as_ptr());
        let app = ask(objc_getClass(c"NSApplication".as_ptr()), sel(c"sharedApplication"));
        let (delegate, bar) = (ask(app, sel(c"delegate")), ask(app, sel(c"mainMenu")));
        if delegate.is_null() || bar.is_null() || ask(bar, sel(c"numberOfItems")).is_null() {
            return;
        }
        let menu = ask(at(bar, sel(c"itemAtIndex:"), 0), sel(c"submenu"));
        if menu.is_null() {
            return;
        }
        let entry = |action: &CStr| {
            let i = find(menu, sel(c"indexOfItemWithTarget:andAction:"), std::ptr::null_mut(), sel(action));
            if i < 0 { std::ptr::null_mut() } else { at(menu, sel(c"itemAtIndex:"), i) }
        };
        let about = entry(c"orderFrontStandardAboutPanel:");
        // the menu goes by the name of the program's file, which is all small letters
        for (item, name) in [(about, c"About Vamp Live"), (entry(c"hide:"), c"Hide Vamp Live"), (entry(c"terminate:"), c"Quit Vamp Live")] {
            give(item, sel(c"setTitle:"), text(objc_getClass(c"NSString".as_ptr()), sel(c"stringWithUTF8String:"), name.as_ptr()));
        }
        let ours = sel(c"aboutVampLive:");
        if class_addMethod(object_getClass(delegate), ours, open, c"v@:@".as_ptr()) {
            give(about, sel(c"setTarget:"), delegate);
            give(about, sel(c"setAction:"), ours);
        }
    }
}
#[cfg(not(target_os = "macos"))]
pub fn install() {}
