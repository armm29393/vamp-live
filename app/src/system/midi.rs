//! MIDI in and out. One thread sends cues and clock at the moment the player asked for.
use crate::sound::engine::{MidiMsg, MidiOut};
use crate::model::*;
use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender};
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The port other apps on this computer can listen to. Windows has no way to make one.
pub const VIRTUAL: &str = "Vamp Live";
pub const HAS_VIRTUAL: bool = cfg!(unix);

#[derive(Clone, Default)]
pub struct Conf {
    pub on: bool,
    pub buses: Vec<(String, u8, bool)>,
    pub clock: Option<String>,
}
#[derive(Default, Clone)]
pub struct Ports {
    pub outs: Vec<String>,
    pub ins: Vec<String>,
    /// the devices plugged in, one name for all the ports of each; nothing before the first look
    pub gear: Option<Vec<String>>,
}
/// Do these ports, or this port and this sound device, sit in one box? Their names begin with the same word.
pub fn same_box(a: &str, b: &str) -> bool {
    let first = |s: &str| s.split([' ', '-', '_', ':']).find(|w| !w.is_empty()).unwrap_or_default().to_lowercase();
    let w = first(a);
    a == b || (w.chars().count() > 2 && !["usb", "midi", "external"].contains(&w.as_str()) && w == first(b))
}
/// The devices behind these ports.
fn gear(ports: &[String]) -> Vec<String> {
    let mut l: Vec<String> = vec![];
    for n in ports {
        // Windows calls the second port of a device "MIDIIN2 (its name)"
        let n = n.strip_prefix("MIDIIN").and_then(|s| s.split_once('(')).map_or(n.as_str(), |s| s.1.trim_end_matches(')'));
        match l.iter_mut().find(|o| same_box(o, n)) {
            Some(o) => *o = o.split(' ').zip(n.split(' ')).take_while(|(a, b)| a == b).map(|x| x.0).collect::<Vec<_>>().join(" "),
            None => l.push(n.to_string()),
        }
    }
    l
}
/// Is there a device behind this port, and not another app?
#[cfg(target_os = "macos")]
fn hardware(id: &str) -> bool {
    #[link(name = "CoreMIDI", kind = "framework")]
    extern "C" {
        fn MIDIObjectFindByUniqueID(id: i32, object: *mut u32, kind: *mut i32) -> i32;
        fn MIDIEndpointGetEntity(port: u32, entity: *mut u32) -> i32;
    }
    let Ok(id) = id.parse::<u32>() else { return true };
    let (mut port, mut kind, mut entity) = (0, 0, 0);
    // SAFETY: both only write to the numbers they are given, which live until they return.
    unsafe { MIDIObjectFindByUniqueID(id as i32, &mut port, &mut kind) != 0 || (MIDIEndpointGetEntity(port, &mut entity) == 0 && entity != 0) }
}
#[cfg(not(target_os = "macos"))]
fn hardware(_: &str) -> bool {
    true
}
pub struct Midi {
    /// The first one made hears of what is plugged in later, and on macOS only where a run loop turns: on the main thread.
    _ears: Option<MidiInput>,
    pub tx: Sender<MidiOut>,
    /// (what was moved, its value)
    pub input: Receiver<(MidiTrig, u8)>,
    pub conf: Arc<Mutex<Conf>>,
    pub ports: Arc<Mutex<Ports>>,
}

impl Midi {
    pub fn start() -> Midi {
        let ears = MidiInput::new("Vamp Live").ok();
        let (tx, rx) = bounded(4096);
        let (itx, input) = bounded(1024);
        let conf = Arc::new(Mutex::new(Conf::default()));
        let ports = Arc::new(Mutex::new(Ports::default()));
        let (c, p) = (conf.clone(), ports.clone());
        std::thread::Builder::new().name("midi out".into()).spawn(move || sender(rx, c)).ok();
        std::thread::Builder::new().name("midi in".into()).spawn(move || listener(itx, p)).ok();
        Midi { _ears: ears, tx, input, conf, ports }
    }
    /// The same devices, for the stand-in.
    pub fn share(&self) -> Midi {
        Midi { _ears: None, tx: self.tx.clone(), input: self.input.clone(), conf: self.conf.clone(), ports: self.ports.clone() }
    }
}

pub fn bytes(m: MidiMsg, ch: u8) -> Vec<u8> {
    let ch = ch & 15;
    match m.kind {
        MidiKind::Note => vec![0x90 | ch, m.a & 127, m.b & 127],
        MidiKind::NoteOff => vec![0x80 | ch, m.a & 127, m.b & 127],
        MidiKind::Cc => vec![0xB0 | ch, m.a & 127, m.b & 127],
        MidiKind::Program => vec![0xC0 | ch, m.a & 127],
    }
}

fn connect(name: &str) -> Option<MidiOutputConnection> {
    let out = MidiOutput::new("Vamp Live").ok()?;
    #[cfg(unix)]
    if name == VIRTUAL {
        use midir::os::unix::VirtualOutput;
        return out.create_virtual(VIRTUAL).ok();
    }
    let port = out.ports().into_iter().find(|p| out.port_name(p).is_ok_and(|n| n == name))?;
    out.connect(&port, "Vamp Live").ok()
}

fn sender(rx: Receiver<MidiOut>, conf: Arc<Mutex<Conf>>) {
    let mut open: HashMap<String, MidiOutputConnection> = HashMap::new();
    let mut failed: HashMap<String, Instant> = HashMap::new();
    let mut queue: Vec<(Instant, String, Vec<u8>)> = vec![];
    loop {
        let now = Instant::now();
        let wait = queue.iter().map(|q| q.0.saturating_duration_since(now)).min().unwrap_or(Duration::from_millis(500));
        match rx.recv_timeout(wait) {
            Ok(m) => {
                let c = conf.lock().unwrap().clone();
                let clock = c.clock.clone().filter(|_| c.on);
                match m {
                    MidiOut::Cue(m, at) if c.on => {
                        if let Some((port, ch, true)) = c.buses.get(m.bus) {
                            let port = if port.is_empty() { VIRTUAL.to_string() } else { port.clone() };
                            queue.push((at, port.clone(), bytes(m, *ch)));
                            if m.kind == MidiKind::Note && m.b > 0 {
                                let off = MidiMsg { kind: MidiKind::NoteOff, b: 0, ..m };
                                queue.push((at + Duration::from_millis(120), port, bytes(off, *ch)));
                            }
                        }
                    }
                    MidiOut::Tick(at) => queue.extend(clock.map(|p| (at, p, vec![0xF8]))),
                    MidiOut::Start(at) => queue.extend(clock.map(|p| (at, p, vec![0xFA]))),
                    MidiOut::Stop(at) => queue.extend(clock.map(|p| (at, p, vec![0xFC]))),
                    _ => {}
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        queue.sort_by_key(|q| q.0);
        let due = queue.partition_point(|q| q.0 <= now + Duration::from_micros(300));
        for (_, port, b) in queue.drain(..due) {
            if !open.contains_key(&port) && failed.get(&port).is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
                match connect(&port) {
                    Some(c) => {
                        open.insert(port.clone(), c);
                    }
                    None => {
                        failed.insert(port.clone(), now);
                    }
                }
            }
            if open.get_mut(&port).is_some_and(|c| c.send(&b).is_err()) {
                open.remove(&port);
            }
        }
    }
}

fn listener(tx: Sender<(MidiTrig, u8)>, ports: Arc<Mutex<Ports>>) {
    let mut open: HashMap<String, MidiInputConnection<()>> = HashMap::new();
    loop {
        let mut p = Ports::default();
        if let Ok(o) = MidiOutput::new("Vamp Live list") {
            p.outs = o.ports().iter().filter_map(|x| o.port_name(x).ok()).collect();
        }
        if let Ok(i) = MidiInput::new("Vamp Live list") {
            let l: Vec<_> = i.ports().iter().filter_map(|x| Some((i.port_name(x).ok()?, x.id()))).filter(|x| !x.0.contains(VIRTUAL)).collect();
            p.gear = Some(gear(&l.iter().filter(|x| hardware(&x.1)).map(|x| x.0.clone()).collect::<Vec<_>>()));
            p.ins = l.into_iter().map(|x| x.0).collect();
        }
        open.retain(|n, _| p.ins.contains(n));
        for n in &p.ins {
            if open.contains_key(n) {
                continue;
            }
            let Ok(i) = MidiInput::new("Vamp Live") else { continue };
            let Some(port) = i.ports().into_iter().find(|x| i.port_name(x).is_ok_and(|m| m == *n)) else { continue };
            let tx = tx.clone();
            let got = i.connect(
                &port,
                "Vamp Live in",
                move |_, b, _| {
                    let Some(&s) = b.first() else { return };
                    let (k, ch) = (s >> 4, s & 15);
                    let t = match (k, b.len()) {
                        (9, 3..) => ((9, ch, b[1]), b[2]),
                        (0xB, 3..) => ((0xB, ch, b[1]), b[2]),
                        (0xC, 2..) => ((0xC, ch, b[1]), 127),
                        _ => return,
                    };
                    let _ = tx.try_send(t);
                },
                (),
            );
            if let Ok(c) = got {
                open.insert(n.clone(), c);
            }
        }
        *ports.lock().unwrap() = p;
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages() {
        let m = MidiMsg { bus: 0, kind: MidiKind::Cc, a: 7, b: 100 };
        assert_eq!(bytes(m, 2), [0xB2, 7, 100]);
        assert_eq!(bytes(MidiMsg { kind: MidiKind::Program, ..m }, 0), [0xC0, 7]);
    }
    #[test]
    fn a_device_with_many_ports_is_one() {
        let l = |s: &[&str]| gear(&s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(l(&["Launchkey Mini MK3 MIDI Port", "Foot Controller", "Launchkey Mini MK3 DAW Port"]), ["Launchkey Mini MK3", "Foot Controller"]);
        assert_eq!(l(&["Launchkey Mini MK3", "MIDIIN2 (Launchkey Mini MK3)"]), ["Launchkey Mini MK3"]);
        assert_eq!(l(&["USB MIDI Interface", "USB Pedal"]), ["USB MIDI Interface", "USB Pedal"], "every other one is called USB");
        assert!(same_box("Scarlett 18i8 USB", "Scarlett 18i8 USB Port 1") && !same_box("Scarlett 18i8 USB", "Foot Controller"));
    }
}
