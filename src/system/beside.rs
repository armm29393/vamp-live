//! A small window beside the app's own, also when that fills the screen: macOS would otherwise show it on another desktop.

/// Lets the window with this title stand in front of one that fills the screen.
#[cfg(target_os = "macos")]
pub fn full_screen(title: &str) {
    use std::ffi::{c_char, c_void, CStr, CString};
    type P = *mut c_void;
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> P;
        fn sel_registerName(name: *const c_char) -> P;
        fn objc_msgSend();
    }
    /// NSWindowCollectionBehaviorFullScreenAuxiliary
    const BESIDE: usize = 1 << 8;
    let Ok(title) = CString::new(title) else { return };
    // SAFETY: called on the main thread once the app object exists. Every message has the signature AppKit gives it, one
    // sent to nothing does nothing, and the list and its windows live until this returns.
    unsafe {
        let send = objc_msgSend as *const ();
        let ask: extern "C" fn(P, P) -> P = std::mem::transmute(send);
        let count: extern "C" fn(P, P) -> usize = std::mem::transmute(send);
        let at: extern "C" fn(P, P, usize) -> P = std::mem::transmute(send);
        let text: extern "C" fn(P, P, *const c_char) -> P = std::mem::transmute(send);
        let same: extern "C" fn(P, P, P) -> bool = std::mem::transmute(send);
        let give: extern "C" fn(P, P, usize) = std::mem::transmute(send);
        let sel = |n: &CStr| sel_registerName(n.as_ptr());
        let name = text(objc_getClass(c"NSString".as_ptr()), sel(c"stringWithUTF8String:"), title.as_ptr());
        let l = ask(ask(objc_getClass(c"NSApplication".as_ptr()), sel(c"sharedApplication")), sel(c"windows"));
        if name.is_null() || l.is_null() {
            return;
        }
        for i in 0..count(l, sel(c"count")) {
            let w = at(l, sel(c"objectAtIndex:"), i);
            if same(ask(w, sel(c"title")), sel(c"isEqualToString:"), name) {
                give(w, sel(c"setCollectionBehavior:"), count(w, sel(c"collectionBehavior")) | BESIDE);
            }
        }
    }
}
#[cfg(not(target_os = "macos"))]
pub fn full_screen(_: &str) {}
