//! Two fingers dragged over a trackpad move the fader under the pointer. Computers report that as scrolling, so this
//! tells a finger's own movement from the rest: which way it went, and where it left the pad and the picture only
//! glides on, which must not move a fader.
use eframe::egui::{self, *};

/// One report from the trackpad or wheel. `by` is where the fingers went, in points; down is positive.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub by: Vec2,
    /// fingers were just put down
    pub start: bool,
    /// it is known when fingers come and go
    pub phased: bool,
    /// no finger on the pad any more
    pub glide: bool,
}
/// The movement under way. It belongs to the fader it began on, and goes one way from its first points to its last.
#[derive(Clone, Default)]
struct Swipe {
    sum: Vec2,
    upright: Option<bool>,
    on: Option<Id>,
    /// not for any fader until the fingers come down again
    lost: bool,
    /// how far the fingers went that way; down and to the right are positive
    by: f32,
    last: f64,
    glide: bool,
}
/// Far enough to tell up and down from sideways, in points.
const SURE: f32 = 4.0;
/// Without word of the fingers, a pause this long (seconds) ends a movement.
const PAUSE: f64 = 0.3;
/// A step of a mouse wheel, in points.
const STEP: f32 = 10.0;
/// How long the fader's value stays in sight, in seconds.
const SHOWN: f64 = 0.7;

impl Swipe {
    fn feed(&mut self, turns: &[Turn], now: f64) {
        // it went somewhere, and no fader was there to take it
        self.lost |= self.upright.is_some() && self.on.is_none();
        self.by = 0.0;
        for t in turns {
            if (t.start && !t.glide) || (!t.phased && now - self.last > PAUSE) {
                *self = Swipe::default();
            }
            (self.last, self.glide) = (now, t.glide);
            if t.glide {
                continue;
            }
            self.sum += t.by;
            let along = |v: Vec2, up: bool| if up { v.y } else { v.x };
            if let Some(up) = self.upright {
                self.by += along(t.by, up);
            } else if self.sum.length() >= SURE {
                let up = self.sum.y.abs() > self.sum.x.abs();
                self.upright = Some(up);
                self.by = along(self.sum, up);
            }
        }
    }
}
fn key() -> Id {
    Id::new("two fingers")
}
/// Once per picture, before anything is drawn. `speed` is how far a fader goes for each point the fingers went.
pub fn begin(ctx: &Context, on: bool, flip: bool, speed: f32) {
    let told = told();
    if !on {
        return ctx.data_mut(|d| d.remove::<Swipe>(key()));
    }
    let (seen, busy, now) = ctx.input(|i| {
        let seen: Vec<Turn> = i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { unit, delta, .. } = e { Some((*unit, *delta)) } else { None })
            .map(|(unit, d)| Turn { by: d * if unit == MouseWheelUnit::Point { 1.0 } else { STEP } * if flip { -1.0 } else { 1.0 }, start: false, phased: false, glide: false })
            .collect();
        (seen, i.pointer.any_down() || i.modifiers.command, i.time)
    });
    // what was told belongs to another window (a file dialog) when nothing arrived here
    let turns = match told {
        Some(t) if !seen.is_empty() => t,
        _ => seen,
    };
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<Swipe>(key());
        s.feed(&turns, now);
        s.by *= speed;
        s.lost |= busy;
    });
}
/// How far two fingers opened this fader since the last picture, in points; None when they aren't on it. Up opens every fader, and
/// one that lies on its side (`flat`) is opened to the right as well: that is the way it goes.
pub fn drag(ui: &Ui, r: &Response, flat: bool) -> Option<f32> {
    let hovered = r.hovered();
    let now = ui.input(|i| i.time);
    let (by, shown) = ui.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<Swipe>(key());
        let up = s.upright.filter(|up| (*up || flat) && !s.lost)?;
        if s.on.is_none() && hovered {
            s.on = Some(r.id);
        }
        (s.on == Some(r.id)).then(|| (std::mem::take(&mut s.by) * if up { -1.0 } else { 1.0 }, now - s.last < SHOWN))
    })?;
    // the row of faders stays where it is meanwhile
    ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    if shown {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    shown.then_some(by)
}

/// macOS knows more than the window library passes on: when the fingers leave the pad, and whether the person has
/// scrolling the other way round.
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase};
    use std::ptr::NonNull;
    use std::sync::{Mutex, OnceLock};

    static TOLD: OnceLock<Mutex<Vec<Turn>>> = OnceLock::new();

    pub fn install() {
        let f = block2::RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit passes a living event, and gets the same one back
            let v = unsafe { e.as_ref() };
            let (phase, glide) = (v.phase(), v.momentumPhase());
            let way = if v.isDirectionInvertedFromDevice() { 1.0 } else { -1.0 } * if v.hasPreciseScrollingDeltas() { 1.0 } else { STEP };
            let t = Turn {
                by: vec2(v.scrollingDeltaX() as f32, v.scrollingDeltaY() as f32) * way,
                start: phase.intersects(NSEventPhase::Began | NSEventPhase::MayBegin),
                phased: !(phase.is_empty() && glide.is_empty()),
                glide: !glide.is_empty(),
            };
            if let Some(m) = TOLD.get() {
                let mut l = m.lock().unwrap_or_else(|e| e.into_inner());
                if l.len() < 512 {
                    l.push(t);
                }
            }
            e.as_ptr()
        });
        // SAFETY: called once on the main thread; the block returns the event it was given. The watcher stays for good.
        let watcher = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &f) };
        if let Some(w) = watcher {
            let _ = TOLD.set(Mutex::new(vec![]));
            std::mem::forget(w);
        }
    }
    pub fn told() -> Option<Vec<Turn>> {
        TOLD.get().map(|m| std::mem::take(&mut *m.lock().unwrap_or_else(|e| e.into_inner())))
    }
}
#[cfg(target_os = "macos")]
pub use mac::install;
#[cfg(target_os = "macos")]
use mac::told;
#[cfg(not(target_os = "macos"))]
pub fn install() {}
#[cfg(not(target_os = "macos"))]
fn told() -> Option<Vec<Turn>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(x: f32, y: f32) -> Turn {
        Turn { by: vec2(x, y), start: false, phased: true, glide: false }
    }
    #[test]
    fn only_fingers_on_the_pad_count() {
        let mut s = Swipe::default();
        let down = Turn { start: true, ..t(0.0, 0.0) };
        // too little to tell, then all of it at once
        s.feed(&[down, t(0.0, -3.0)], 1.0);
        assert_eq!((s.upright, s.by), (None, 0.0));
        s.feed(&[t(1.0, -3.0)], 1.1);
        assert_eq!((s.upright, s.by), (Some(true), -6.0));
        s.on = Some(Id::new(1));
        // fingers that rest and go on are the same movement
        s.feed(&[t(9.0, -2.0), t(0.0, -1.0)], 5.0);
        assert_eq!((s.by, s.on), (-3.0, Some(Id::new(1))));
        // let go: the glide moves nothing, however it starts
        s.feed(&[Turn { start: true, glide: true, ..t(0.0, -50.0) }, Turn { glide: true, ..t(0.0, -40.0) }], 5.1);
        assert_eq!((s.by, s.glide), (0.0, true));
        // sideways stays sideways
        s.feed(&[down, t(6.0, 2.0), t(0.0, 30.0)], 5.2);
        assert_eq!((s.upright, s.by, s.on), (Some(false), 6.0, None));
        // begun away from every fader, it takes none on its way
        for (x, y) in [(0.0, 9.0), (9.0, 0.0)] {
            s.feed(&[down, t(x, y)], 6.0);
            assert!(!s.lost);
            s.feed(&[t(x, y)], 6.1);
            assert!(s.lost);
        }
        // a wheel says nothing of fingers: a pause ends it
        let w = Turn { phased: false, ..t(0.0, 10.0) };
        s.feed(&[w], 7.0);
        assert!(!s.lost && s.by == 10.0);
    }
}
