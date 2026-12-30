//! What Windows needs done its own way: timing, thread priority, staying awake, shutting down and its voices.
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use windows::core::{w, HSTRING};
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Power::{GetSystemPowerStatus, SetThreadExecutionState, SYSTEM_POWER_STATUS, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::System::Threading::{AvSetMmThreadCharacteristicsW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::WindowsAndMessaging::{CallWindowProcW, SetWindowLongPtrW, GWLP_WNDPROC, WM_QUERYENDSESSION, WNDPROC};

/// Waits are normally rounded up to 16 ms here, too coarse for MIDI clock and cues.
pub fn fine_timing() {
    // SAFETY: takes a number and touches nothing of ours; it ends with the app
    unsafe { timeBeginPeriod(1) };
}
/// Puts the calling thread ahead of everything else, as Windows offers for live sound.
pub fn first_in_line() {
    let mut task = 0;
    // SAFETY: both only affect the calling thread
    unsafe {
        if AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task).is_err() {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        }
    }
}
/// See `system::prompt`.
pub fn prompt() {
    // SAFETY: only affects the calling thread
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}
pub fn stay_awake(on: bool) {
    // SAFETY: sets flags for the calling thread
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
}

/// (running on the battery, percent left); 255 stands for unknown.
pub fn battery() -> Option<(bool, u8)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills in the struct it is given
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    (s.BatteryLifePercent <= 100 && s.ACLineStatus <= 1).then_some((s.ACLineStatus == 0, s.BatteryLifePercent))
}

/// See `system::today`.
pub fn today() -> i64 {
    // SAFETY: takes nothing and returns the time as the clock of this computer shows it
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    crate::model::day::day(&format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)).unwrap_or(0)
}
/// See `system::locale`.
pub fn locale() -> (Vec<String>, String) {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetGeoInfoW, GetUserGeoID, GetUserPreferredUILanguages, GEOCLASS_NATION, GEO_ISO2, MUI_LANGUAGE_NAME};
    let (mut read, mut at, mut n) = ([0u16; 512], [0u16; 8], 0);
    let mut len = read.len() as u32;
    // SAFETY: the first writes at most `len` characters into `read`, names with a zero after each, and the second no more than
    // `at` holds. What they can't tell stays empty.
    unsafe {
        let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, PWSTR(read.as_mut_ptr()), &mut len);
        GetGeoInfoW(GetUserGeoID(GEOCLASS_NATION), GEO_ISO2, Some(&mut at), 0);
    }
    let names = |b: &[u16]| String::from_utf16_lossy(b).split('\0').filter(|n| !n.is_empty()).map(String::from).collect::<Vec<_>>();
    (names(&read), names(&at).concat())
}
/// Is Windows saving the battery?
pub fn saver() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills in the struct it is given
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1
}
/// How much memory there is, in bytes, and how full it is in percent.
pub fn memory() -> (u64, u32) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: fills in the struct, which says how long it is
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullTotalPhys, m.dwMemoryLoad)
}
/// A text Windows has noted about this computer. Empty when it hasn't.
pub fn noted(place: &str, name: &str) -> String {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut b = [0u16; 256];
    let mut len = std::mem::size_of_val(&b) as u32;
    // SAFETY: writes at most `len` bytes into `b`, with a zero at the end
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(place), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut len)) };
    if r.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&b).trim_end_matches('\0').trim().to_string()
}

static BEFORE: AtomicIsize = AtomicIsize::new(0);
/// Lets the app refuse when Windows wants to shut down, restart or log out.
/// `window` is the app's own window; call on its thread, once.
pub fn guard(window: isize) {
    // SAFETY: the window is alive and belongs to this thread, and `asked` passes everything on to what was there before.
    // `BEFORE` is set before this thread handles another message.
    unsafe { BEFORE.store(SetWindowLongPtrW(HWND(window), GWLP_WNDPROC, asked as *const () as isize), Relaxed) };
}
unsafe extern "system" fn asked(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_QUERYENDSESSION && !crate::system::quit::allowed() {
        return LRESULT(0);
    }
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(BEFORE.load(Relaxed)), h, msg, w, l)
}

/// The id of a voice for a language written like "th_TH", if one is installed.
pub fn voice_for(lang: &str) -> Option<String> {
    let want = lang.replace('_', "-");
    let voices = SpeechSynthesizer::AllVoices().ok()?;
    let v = voices.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string().eq_ignore_ascii_case(&want)))?;
    Some(v.Id().ok()?.to_string())
}
/// Speaks into a WAV file. `rate` 1 is the voice's normal speed.
pub fn speak(voice: &str, text: &str, rate: f64, to: &Path) -> bool {
    let wav = || -> windows::core::Result<Vec<u8>> {
        let s = SpeechSynthesizer::new()?;
        if let Some(v) = SpeechSynthesizer::AllVoices()?.into_iter().find(|v| v.Id().is_ok_and(|i| i == voice)) {
            s.SetVoice(&v)?;
        }
        // older versions of Windows can't change the speed
        let _ = s.Options().and_then(|o| o.SetSpeakingRate(rate));
        let out = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
        let n = out.Size()? as u32;
        let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.get()?;
        let mut b = vec![0; n as usize];
        r.ReadBytes(&mut b)?;
        Ok(b)
    };
    wav().is_ok_and(|b| std::fs::write(to, b).is_ok())
}
