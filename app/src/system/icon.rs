//! The app's icon: the two it can have, and changing it while the app runs. Pictures come from `assets/icon/draw.swift`.
use crate::model::Words;
use eframe::egui::{ColorImage, Context, IconData, ViewportCommand};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

/// Its name, the picture, and the one for a phone's home screen.
type Pictures = (Words, &'static [u8], &'static [u8]);
/// Saved by index, so don't reorder. The first is the one the app is packed with, which the computer shows while the
/// app is closed.
pub const ICONS: [Pictures; 2] = [
    (Words("หลากสี", "Colours"), include_bytes!("../../assets/icon/icon.png"), include_bytes!("../../assets/icon/phone.png")),
    (Words("ส้ม", "Orange"), include_bytes!("../../assets/icon/orange.png"), include_bytes!("../../assets/icon/orange-phone.png")),
];
static WORN: AtomicUsize = AtomicUsize::new(0);

/// For the app's windows.
pub fn data(k: usize) -> Arc<IconData> {
    static MADE: [OnceLock<Arc<IconData>>; ICONS.len()] = [const { OnceLock::new() }; ICONS.len()];
    let k = k.min(ICONS.len() - 1);
    MADE[k].get_or_init(|| Arc::new(eframe::icon_data::from_png_bytes(ICONS[k].1).unwrap_or_default())).clone()
}
/// To draw on the screen.
pub fn picture(k: usize) -> Arc<ColorImage> {
    static MADE: [OnceLock<Arc<ColorImage>>; ICONS.len()] = [const { OnceLock::new() }; ICONS.len()];
    let k = k.min(ICONS.len() - 1);
    MADE[k].get_or_init(|| { let i = data(k); Arc::new(ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba)) }).clone()
}
/// For the phone's home screen, asked for by the remote's own thread.
pub fn phone() -> &'static [u8] {
    ICONS[WORN.load(Relaxed)].2
}
/// Gives the running app this icon.
pub fn wear(ctx: &Context, k: usize) {
    WORN.store(k.min(ICONS.len() - 1), Relaxed);
    ctx.send_viewport_cmd(ViewportCommand::Icon(Some(data(k))));
    #[cfg(target_os = "macos")]
    dock(&data(k));
}
/// Windows have no icon on a Mac: it is the Dock that shows one.
#[cfg(target_os = "macos")]
fn dock(i: &IconData) {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
    let Some(main) = MainThreadMarker::new() else { return };
    let (w, h) = (i.width as isize, i.height as isize);
    // from the bare pixels, as eframe does: reading a PNG here can load a library of the wrong version and crash
    // SAFETY: given no pixels, it makes room for them itself: h rows of w * 4 bytes, or none, which is checked
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), w, h, 8, 4, true, false, NSDeviceRGBColorSpace, w * 4, 32,
        )
    };
    let Some(rep) = rep else { return };
    let to = rep.bitmapData();
    if to.is_null() || i.rgba.len() != (w * h * 4) as usize {
        return;
    }
    // it wants every colour already weakened by how clear its pixel is
    let px: Vec<u8> = i.rgba.chunks_exact(4).flat_map(|p| { let f = |c: u8| (c as u16 * p[3] as u16 / 255) as u8; [f(p[0]), f(p[1]), f(p[2]), p[3]] }).collect();
    // SAFETY: both hold w * h * 4 bytes, and the new picture is nobody else's yet
    unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), to, px.len()) };
    let image = NSImage::initWithSize(NSImage::alloc(), objc2_foundation::NSSize::new(w as f64, h as f64));
    image.addRepresentation(&rep);
    // SAFETY: on the main thread, with a whole picture
    unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(Some(&image)) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_icons_are_whole() {
        let mut seen = vec![];
        for k in 0..ICONS.len() {
            let i = data(k);
            assert_eq!((i.width, i.height, i.rgba.len()), (256, 256, 256 * 256 * 4));
            // clear corners, a solid middle, and none like another
            let at = |x: usize, y: usize| i.rgba[(y * 256 + x) * 4 + 3];
            assert_eq!((at(0, 0), at(255, 255), at(128, 128)), (0, 0, 255));
            assert_eq!(picture(k).size, [256, 256]);
            let phone = image::load_from_memory(ICONS[k].2).unwrap().to_rgba8();
            assert!(phone.dimensions() == (180, 180) && phone.pixels().all(|p| p.0[3] == 255), "a phone cuts the corners itself");
            assert!(!seen.contains(&i.rgba));
            seen.push(i.rgba.clone());
        }
        // a number from a newer app is no reason to fall over
        assert_eq!(data(99).width, 256);
    }
}
