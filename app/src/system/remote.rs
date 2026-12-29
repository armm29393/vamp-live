//! Controlling the show from a phone's browser on the same network. Off until switched on.
use crate::model::Lang;
use crossbeam_channel::{bounded, Receiver, Sender};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PORT: u16 = 8787;
const PAGE: &str = include_str!("remote.html");
/// Changes with the page, so that one left open on a phone since before an update loads itself again.
pub const PAGE_ID: u32 = {
    let (mut h, mut i) = (0x811c_9dc5u32, 0);
    while i < PAGE.len() {
        h = (h ^ PAGE.as_bytes()[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
};
/// Wrong codes taken before nobody gets in any more until the remote is switched on again.
const TRIES: u32 = 30;

pub struct Remote {
    pub state: Arc<Mutex<String>>,
    /// what the page says in a language that isn't written in it, and which one that is
    words: Arc<Mutex<String>>,
    told: u32,
    pub cmds: Receiver<String>,
    pub port: u16,
    stop: Arc<AtomicBool>,
    door: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        // gone within a moment; waiting for it leaves the port free, so a new code keeps the old address
        if let Some(d) = self.door.take() {
            let _ = d.join();
        }
    }
}

/// This computer's address on the network. Nothing is sent to find it.
fn my_ip() -> Option<String> {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .ok()
        .filter(|a| !a.ip().is_loopback() && !a.ip().is_unspecified())
        .map(|a| a.ip().to_string())
}

pub fn new_pin() -> String {
    use std::hash::{BuildHasher, Hasher};
    let h = std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:06}", h % 1_000_000)
}

impl Remote {
    pub fn start(pin: String, port: u16) -> std::io::Result<Remote> {
        let l = TcpListener::bind(("0.0.0.0", port))?;
        let port = l.local_addr()?.port();
        l.set_nonblocking(true)?;
        let (tx, cmds) = bounded(256);
        let state = Arc::new(Mutex::new("{}".to_string()));
        let stop = Arc::new(AtomicBool::new(false));
        let words = Arc::new(Mutex::new("{}".to_string()));
        let (s, w, q) = (state.clone(), words.clone(), stop.clone());
        let wrong = Arc::new(AtomicU32::new(0));
        let active = Arc::new(AtomicU32::new(0));
        let door = std::thread::spawn(move || {
            while !q.load(Relaxed) {
                match l.accept() {
                    Ok((c, _)) if active.load(Relaxed) < 32 => {
                        let (pin, tx, s, w, wrong, active) = (pin.clone(), tx.clone(), s.clone(), w.clone(), wrong.clone(), active.clone());
                        active.fetch_add(1, Relaxed);
                        std::thread::spawn(move || {
                            let _ = serve(c, &pin, &tx, &s, &w, &wrong);
                            active.fetch_sub(1, Relaxed);
                        });
                    }
                    _ => std::thread::sleep(Duration::from_millis(15)),
                }
            }
        });
        Ok(Remote { state, words, told: 0, cmds, port, stop, door: Some(door) })
    }
    /// The same phones, for the stand-in. The page stays open when this copy goes.
    pub fn share(&self) -> Remote {
        Remote { state: self.state.clone(), words: self.words.clone(), told: self.told, cmds: self.cmds.clone(), port: self.port, stop: Default::default(), door: None }
    }
    /// Has the words of this language ready, before a phone hears of it.
    pub fn speak(&mut self, l: Lang) {
        let Lang::More(p) = l else { return };
        if self.told != p.id {
            self.told = p.id;
            *self.words.lock().unwrap() = serde_json::to_string(&p.for_page(PAGE)).unwrap_or_default();
        }
    }
    /// What to open on the phone, as it is right now: the address changes with the network. None without one.
    pub fn url(&self) -> Option<String> {
        my_ip().map(|ip| format!("http://{ip}:{}", self.port))
    }
}

fn serve(mut c: TcpStream, pin: &str, tx: &Sender<String>, state: &Mutex<String>, words: &Mutex<String>, wrong: &AtomicU32) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut b = vec![];
    let mut t = [0u8; 2048];
    while !b.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut t)?;
        if n == 0 || b.len() > 16384 {
            return Ok(());
        }
        b.extend_from_slice(&t[..n]);
    }
    let head = String::from_utf8_lossy(&b).to_string();
    let mut first = head.split_whitespace();
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    let given = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("x-pin:").map(|p| p.trim().to_string()));
    let (code, kind, body) = if method == "GET" && path == "/" {
        ("200 OK", "text/html; charset=utf-8", PAGE.into())
    } else if method == "GET" && path == "/icon.png" {
        ("200 OK", "image/png", super::icon::phone().to_vec())
    } else if wrong.load(Relaxed) > TRIES {
        ("429 Too Many Requests", "text/plain", "locked".into())
    } else if given.as_deref() != Some(pin) {
        if given.is_some_and(|g| !g.is_empty()) {
            // slows guessing down, and gives up on it altogether after thirty tries
            wrong.fetch_add(1, Relaxed);
            std::thread::sleep(Duration::from_millis(700));
        }
        ("403 Forbidden", "text/plain", "pin".into())
    } else if method == "GET" && path == "/state" {
        ("200 OK", "application/json", state.lock().unwrap().clone().into_bytes())
    } else if method == "GET" && path == "/words" {
        ("200 OK", "application/json", words.lock().unwrap().clone().into_bytes())
    } else if method == "POST" && path.starts_with("/do/") {
        let _ = tx.try_send(path[4..].to_string());
        ("200 OK", "text/plain", "ok".into())
    } else {
        ("404 Not Found", "text/plain", vec![])
    };
    write!(
        c,
        "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    c.write_all(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(port: &str, req: &str) -> String {
        let mut c = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        c.write_all(req.as_bytes()).unwrap();
        let mut s = String::new();
        c.read_to_string(&mut s).unwrap();
        s
    }
    #[test]
    fn needs_the_pin() {
        let r = Remote::start("123456".into(), 0).unwrap();
        let port = r.port.to_string();
        *r.state.lock().unwrap() = "{\"a\":1}".into();
        assert!(ask(&port, "GET / HTTP/1.1\r\n\r\n").contains("<html"));
        assert!(ask(&port, "GET /state HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(ask(&port, "POST /do/play HTTP/1.1\r\nX-Pin: 000000\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(r.cmds.try_recv().is_err());
        assert!(ask(&port, "GET /state HTTP/1.1\r\nX-Pin: 123456\r\n\r\n").ends_with("{\"a\":1}"));
        assert!(ask(&port, "GET /words HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        ask(&port, "POST /do/play HTTP/1.1\r\nx-pin: 123456\r\n\r\n");
        assert_eq!(r.cmds.recv_timeout(Duration::from_secs(1)).unwrap(), "play");
        assert!(r.url().is_none_or(|u| u.starts_with("http://") && u.matches("http").count() == 1 && u.ends_with(&format!(":{port}"))));
    }
    #[test]
    fn other_languages_reach_the_phone() {
        let mut r = Remote::start("123456".into(), 0).unwrap();
        let port = r.port.to_string();
        let mut words = || {
            r.speak(Lang::More(crate::model::Pack::long()));
            let a = ask(&port, "GET /words HTTP/1.1\r\nX-Pin: 123456\r\n\r\n");
            serde_json::from_str::<std::collections::HashMap<String, String>>(a.split("\r\n\r\n").nth(1).unwrap()).unwrap()
        };
        let w = words();
        assert_eq!((w["Setlist"].as_str(), w["Change to “{song}”?"].as_str()), ("[Séétlííst]", "[Cháángéé tóó “{song}”?]"));
        // every text of the page, and little else
        let own: Vec<&str> = PAGE.split("T('").skip(1).filter_map(|t| t.split_once("','")?.1.split_once('\'')).map(|t| t.0).collect();
        assert!(own.len() > 40 && own.iter().all(|t| w.contains_key(*t)), "{:?}", own.iter().find(|t| !w.contains_key(**t)));
        assert!(w.len() < own.len() * 3, "{} for {}", w.len(), own.len());
    }
    #[test]
    fn a_new_code_keeps_the_address() {
        let r = Remote::start("123456".into(), 0).unwrap();
        let port = r.port;
        drop(r);
        let r = Remote::start("222222".into(), port).expect("the port is free at once");
        assert!(ask(&port.to_string(), "GET /state HTTP/1.1\r\nX-Pin: 123456\r\n\r\n").starts_with("HTTP/1.1 403"), "the old code is out");
        assert!(ask(&port.to_string(), "GET /state HTTP/1.1\r\nX-Pin: 222222\r\n\r\n").starts_with("HTTP/1.1 200"));
        drop(r);
    }
}
