//! Which computer this is, and how it is doing.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Computer {
    pub model: String,
    pub chip: String,
    /// fast and saving ones, "8+2", or how many there are
    pub cores: String,
    pub ram_gb: f64,
    pub system: String,
}
/// What slows a computer down, the worst that was seen.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct State {
    /// 0 cool, 1 warm, 2 slowed down, 3 about to stop. Windows doesn't say
    pub heat: u8,
    /// low power mode
    pub saving: bool,
    /// running on its battery. None without one
    pub battery: Option<bool>,
    /// 0 enough, 1 tight, 2 full
    pub memory: u8,
}
impl State {
    pub fn now() -> State {
        State { battery: crate::system::power::battery().map(|b| b.0), ..sys::state() }
    }
    pub fn worst(&mut self, o: State) {
        *self = State { heat: self.heat.max(o.heat), saving: self.saving | o.saving, battery: o.battery.max(self.battery), memory: self.memory.max(o.memory) };
    }
}
impl Computer {
    pub fn here() -> Computer {
        let mut c = sys::computer();
        if c.cores.is_empty() {
            c.cores = std::thread::available_parallelism().map(|n| n.to_string()).unwrap_or_default();
        }
        c
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use super::*;
    use objc2::{runtime::NSObjectProtocol, sel};
    use std::ffi::{c_char, c_int, c_void, CString};
    extern "C" {
        fn sysctlbyname(name: *const c_char, old: *mut c_void, len: *mut usize, new: *mut c_void, new_len: usize) -> c_int;
    }
    fn ask(name: &str) -> Option<Vec<u8>> {
        let n = CString::new(name).ok()?;
        let mut b = vec![0u8; 256];
        let mut len = b.len();
        // SAFETY: writes at most `len` bytes into `b` and says how many
        let r = unsafe { sysctlbyname(n.as_ptr(), b.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
        b.truncate(len);
        (r == 0).then_some(b)
    }
    fn text(name: &str) -> String {
        ask(name).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').trim().to_string()).unwrap_or_default()
    }
    fn number(name: &str) -> Option<u64> {
        let b = ask(name)?;
        Some(b.iter().rev().fold(0, |n, x| n << 8 | *x as u64))
    }
    pub fn computer() -> Computer {
        let cores = match (number("hw.perflevel0.physicalcpu"), number("hw.perflevel1.physicalcpu")) {
            (Some(a), Some(b)) => format!("{a}+{b}"),
            _ => String::new(),
        };
        Computer { model: text("hw.model"), chip: text("machdep.cpu.brand_string"), cores, ram_gb: number("hw.memsize").unwrap_or(0) as f64 / (1u64 << 30) as f64, system: format!("macOS {}", text("kern.osproductversion")) }
    }
    pub fn state() -> State {
        let p = objc2_foundation::NSProcessInfo::processInfo();
        // macOS 11 has no such mode
        let saving = p.respondsToSelector(sel!(isLowPowerModeEnabled)) && p.isLowPowerModeEnabled();
        let memory = match number("kern.memorystatus_vm_pressure_level") {
            Some(4) => 2,
            Some(2) => 1,
            _ => 0,
        };
        State { heat: p.thermalState().0.clamp(0, 3) as u8, saving, battery: None, memory }
    }
}
#[cfg(windows)]
mod sys {
    use super::*;
    pub fn computer() -> Computer {
        use crate::system::win::noted;
        let bios = |v| noted("HARDWARE\\DESCRIPTION\\System\\BIOS", v);
        Computer {
            model: format!("{} {}", bios("SystemManufacturer"), bios("SystemProductName")).trim().into(),
            chip: noted("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString"),
            cores: String::new(),
            ram_gb: crate::system::win::memory().0 as f64 / (1u64 << 30) as f64,
            system: format!("Windows, build {}", noted("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentBuildNumber")),
        }
    }
    pub fn state() -> State {
        let full = crate::system::win::memory().1;
        State { heat: 0, saving: crate::system::win::saver(), battery: None, memory: (full >= 90) as u8 + (full >= 97) as u8 }
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
mod sys {
    use super::*;
    pub fn computer() -> Computer {
        Computer::default()
    }
    pub fn state() -> State {
        State::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_this_computer() {
        let c = Computer::here();
        println!("{c:?} {:?}", State::now());
        assert!(!c.cores.is_empty());
        if cfg!(any(target_os = "macos", windows)) {
            assert!(!c.chip.is_empty() && c.ram_gb > 1.0 && c.ram_gb < 4096.0, "{c:?}");
        }
    }
    #[test]
    fn the_worst_stays() {
        let mut s = State { heat: 1, saving: false, battery: Some(false), memory: 0 };
        s.worst(State { heat: 0, saving: true, battery: Some(true), memory: 1 });
        s.worst(State { battery: Some(false), ..Default::default() });
        assert_eq!(s, State { heat: 1, saving: true, battery: Some(true), memory: 1 });
    }
}
