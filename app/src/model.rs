//! Everything that gets saved: setlists, songs, sections, cues and settings.
mod cues;
pub mod day;
mod files;
mod lang;
mod section;
mod settings;
mod song;

pub use cues::*;
pub use files::*;
pub use lang::*;
pub use section::*;
pub use settings::*;
pub use song::*;
use std::sync::atomic::{AtomicU64, Ordering};

pub fn new_id() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(1);
    // stays below 2^53, so it survives JSON in the phone remote too
    (t % (1 << 42)) * 1024 + N.fetch_add(1, Ordering::Relaxed) % 1024
}

// ---------- buses ----------
/// Order of the mixer's buses.
pub const BUSES: [(&str, &str); 19] = [
    ("Click", "CLK"),
    ("Guide", "GDE"),
    ("Drums", "DRM"),
    ("Percussion", "PRC"),
    ("Loops", "LPS"),
    ("Bass", "BASS"),
    ("Piano", "PNO"),
    ("Keys", "KEYS"),
    ("Electric Guitars", "EG"),
    ("Acoustic Guitars", "AG"),
    ("Strings", "STR"),
    ("Horns", "HRN"),
    ("Vocals", "VOX"),
    ("FX", "FX"),
    ("Aux 1", "AUX1"),
    ("Aux 2", "AUX2"),
    ("Pad Player", "PAD"),
    ("Reference", "REF"),
    ("Other", "OTH"),
];
pub const NBUS: usize = BUSES.len();
pub const B_CLICK: usize = 0;
pub const B_GUIDE: usize = 1;
pub const B_DRUMS: usize = 2;
pub const B_PERC: usize = 3;
pub const B_LOOPS: usize = 4;
pub const B_PAD: usize = 16;
pub const B_REF: usize = 17;
pub const B_OTHER: usize = 18;

/// Works out the bus from a file's name.
#[cfg(test)]
pub fn guess_bus(name: &str) -> usize {
    crate::library::kit::part(crate::library::kit::guess(name)).bus
}

/// These never change pitch when the key changes.
pub fn is_unpitched(bus: usize) -> bool {
    matches!(bus, B_CLICK | B_GUIDE | B_DRUMS | B_PERC)
}

// ---------- keys ----------
pub const KEYS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

pub fn key_name(k: u8, minor: bool) -> String {
    format!("{}{}", KEYS[(k % 12) as usize], if minor { "m" } else { "" })
}
/// Shortest move between two keys, -5..=6 semitones.
pub fn semitones(from: u8, to: u8) -> i32 {
    let d = (to as i32 - from as i32).rem_euclid(12);
    if d > 6 {
        d - 12
    } else {
        d
    }
}

#[cfg(test)]
mod tests;
