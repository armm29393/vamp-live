//! Presses everything at random, at several window sizes, and checks that nothing breaks.
mod bench;
mod beside;
mod brought;
mod clicks;
mod controls;
mod fades;
mod first;
mod keeper;
mod langs;
mod lists;
mod mixer;
mod plugged;
mod on_request;
mod peek;
mod phone;
mod skins;
mod stage;
#[cfg(target_os = "macos")]
mod theirs;
mod trim;
mod waveform;

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, *};
use std::time::{Duration, Instant};

struct Rng(u64);
impl Rng {
    fn n(&mut self, max: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % max.max(1)
    }
}
fn healthy(a: &App) {
    let n = a.set.songs.len();
    assert!(a.set.id != 0, "what is open gets saved, wherever undo led");
    assert!(a.cur < n.max(1), "current song exists");
    assert!(a.pending.is_none_or(|p| p < n), "waiting song exists");
    if let Some(k) = a.peeked() {
        let s = &a.set.songs[a.pending.unwrap()];
        assert!(a.pending != Some(a.cur) && !(k.chosen && k.to > s.map_len()) && k.view >= 0.0 && k.to >= 0.0, "a picked song begins inside itself: {k:?}");
    }
    if let Some((i, g)) = a.going_to() {
        assert!(i != a.cur && a.pending == Some(i) && g.at.is_none_or(|t| (0.0..a.set.songs[i].map_len()).contains(&t)), "only a picked song is on its way, to a place inside itself: {g:?}");
    }
    for s in &a.set.songs {
        assert!(!s.sections.is_empty(), "{} has a map", s.title);
        assert!(s.sections.iter().all(|x| x.end > x.start && x.start >= -1e-6 && x.end <= s.duration + 1e-3), "sections stay inside {}", s.title);
        assert!(s.sections.iter().all(|x| s.sections.iter().filter(|y| y.id == x.id).count() == 1), "section ids are unique");
        assert!(s.midi.iter().map(|c| c.section).chain(s.autos.iter().map(|c| c.section)).chain(s.voice.iter().map(|c| c.section)).all(|id| s.sections.iter().any(|x| x.id == id)), "every cue has its section");
        assert!(s.midi.iter().map(|c| c.offset).chain(s.autos.iter().map(|c| c.offset)).chain(s.voice.iter().map(|c| c.offset)).all(|o| o >= -1e-3), "cues inside their section");
        assert!(s.tracks.iter().all(|t| (0.0..=1.0).contains(&t.vol) && (-1.0..=1.0).contains(&t.pan)));
        assert!(s.tracks.iter().all(|t| t.bus < NBUS));
        assert!((20.0..=300.0).contains(&s.bpm), "tempo {}", s.bpm);
        assert!(s.click_sound.is_none_or(|k| k < CLICK_SOUNDS.len()));
        assert!(!s.tempos.is_empty() && !s.beats().is_empty());
        assert!(s.fade_in >= 0.0 && s.fade_out >= 0.0);
        for out in [false, true] {
            assert!(s.fade_room(out).is_none_or(|(i, a, b)| i < s.sections.len() && s.fade(out) >= 0.0 && s.fade(out) <= b - a + 1e-9), "a fade stays in its section");
        }
    }
    assert_eq!((a.st.buses.len(), a.st.routes.len()), (NBUS, NBUS));
    assert!((0.0..=CLICK_GAIN).contains(&a.st.click_gain));
    let m = a.st.metro;
    assert!((METRO_BPM.0..=METRO_BPM.1).contains(&m.bpm) && METERS.contains(&(m.num, m.den)) && (1..=4).contains(&m.split) && m.beats.iter().all(|b| *b < 4) && (0.0..=1.0).contains(&m.vol), "{m:?}");
    assert!(a.st.metros.iter().all(|m| !m.0.is_empty() && a.st.metros.iter().filter(|n| n.0 == m.0).count() == 1), "every preset has a name of its own");
    assert!(a.st.metro_sound.is_some_and(|k| k < CLICK_SOUNDS.len()));
    assert!(!a.stage || !a.metro_for_all(), "on stage only the band hears the metronome");
    if let Some(p) = &a.plugged {
        assert!((1..=crate::app::plugged::MOST).contains(&p.list.len()) && p.list.iter().all(|n| p.list.iter().filter(|m| m.name == n.name).count() == 1), "each new device is told about once");
    }
    assert!(!a.stage || (a.intake.is_none() && a.reading.is_none() && a.theirs.is_none() && !a.hello), "nothing is brought in on stage");
    assert!(crate::screen::theme::THEMES[a.st.theme_light].light() && !crate::screen::theme::THEMES[a.st.theme].light(), "a theme for each tone");
}
fn run(seed: u64, size: Vec2, skin: usize) {
    // LIVESTEMS_SEED tries other orders
    let seed = seed ^ std::env::var("LIVESTEMS_SEED").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let ctx = Context::default();
    crate::style(&ctx);
    // no sound device, no file panels, nothing saved
    let lang = if size.x == 1366.0 { Lang::Th } else { Lang::En };
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), snap: size.x != 1366.0, lang, skin, ..Default::default() }));
    let start = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed().as_secs() < 40, "practice songs load");
    }
    // two tracks in one bus, which gives it an arrow
    a.set.songs[0].tracks.iter_mut().filter(|t| t.bus == B_LOOPS).for_each(|t| t.bus = B_DRUMS);
    // something in the library to press on, without copies of any files
    if crate::library::stems::library().len() < 3 {
        for s in &a.set.songs {
            let _ = crate::library::stems::keep(&mut Song { lib: 0, ..s.clone() }, false, None, &Default::default());
        }
    }
    let mut r = Rng(seed);
    let mut at = pos2(100.0, 100.0);
    let mut time = 0.0;
    let mut frame = |a: &mut App, ev: Vec<egui::Event>| {
        time += 0.05;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(time), events: ev, focused: true, ..Default::default() };
        let out = ctx.run(raw, |ctx| {
            a.tick();
            a.screen(ctx);
        });
        let shapes = ctx.tessellate(out.shapes, 1.0);
        assert!(!shapes.is_empty());
    };
    let keys = [Key::Space, Key::Enter, Key::Home, Key::F, Key::P, Key::L, Key::I, Key::T, Key::M, Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Num2, Key::Escape, Key::Tab, Key::Backspace];
    let start = Instant::now();
    let (mut n, mut picked) = (0, 0);
    while start.elapsed().as_secs() < 14 && n < 9000 {
        n += 1;
        picked += a.peeked().is_some() as usize;
        let m = Modifiers::NONE;
        let b = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: m };
        match r.n(12) {
            0 => {
                let key = keys[r.n(keys.len())];
                frame(&mut a, vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m }]);
            }
            1 => {
                let modifiers = if r.n(3) == 0 { Modifiers::COMMAND | Modifiers::SHIFT } else { Modifiers::COMMAND };
                frame(&mut a, vec![egui::Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers }]);
            }
            2 => {
                let to = at + vec2(r.n(300) as f32 - 150.0, r.n(200) as f32 - 100.0);
                frame(&mut a, vec![egui::Event::PointerMoved(at), b(at, true)]);
                frame(&mut a, vec![egui::Event::PointerMoved(at.lerp(to, 0.5))]);
                frame(&mut a, vec![egui::Event::PointerMoved(to)]);
                frame(&mut a, vec![b(to, false)]);
            }
            3 => frame(&mut a, vec![egui::Event::Text("ก่7".into())]),
            // these open what is locked on stage
            4 | 5 if a.stage => {
                if r.n(6) == 0 {
                    a.leave_stage();
                }
            }
            // now and then another skin, whatever is open
            4 if skin > 0 && r.n(5) == 0 => a.st.skin = r.n(3),
            4 => a.edit = [Edit::Off, Edit::Setlist, Edit::Sections, Edit::Midi, Edit::Auto, Edit::Voice][r.n(6)],
            5 => {
                let v = ["first", "tour", "tour:4", "tour:7", "light", "daylight", "pick", "song", "settings", "outputs", "mapping", "buses", "pad", "en", "import", "import", "library", "newtype", "addto", "six", "clicks", "bare", "clicksong", "fades", "nocount", "clickpad", "clickadd", "check", "about", "metro", "metroon", "metroall", "plugged", "stage", "bench", "benched-look", "lists", "newlist"][r.n(32)];
                let whole = a.set.songs.first().is_some_and(|s| s.sections.len() > 3 && !s.autos.is_empty() && !s.midi.is_empty());
                if v != "pick" || whole {
                    a.preview(v);
                }
            }
            6 if r.n(6) == 0 => {
                a.song_win = None;
                a.settings_win = false;
                a.set_win = false;
                a.new_list = None;
                a.check_win = false;
                a.about = None;
                a.lib_win = false;
                a.form = None;
                a.bare = None;
            }
            7 if r.n(4) == 0 => a.act(Action::all()[r.n(Action::all().len())]),
            _ => {
                at = pos2(r.n(size.x as usize) as f32, r.n(size.y as usize) as f32);
                frame(&mut a, vec![egui::Event::PointerMoved(at)]);
                frame(&mut a, vec![b(at, true)]);
                frame(&mut a, vec![b(at, false)]);
            }
        }
        if a.set.songs.is_empty() && !a.busy.contains(&"demo") {
            a.make_demo();
        }
        healthy(&a);
        a.quit_ok = false;
    }
    assert!(n > 300, "enough was tried: {n}");
    println!("{n} random actions at {size:?}, {picked} of them with a picked song in sight");
}
#[test]
fn wide() {
    run(0x9e3779b97f4a7c15, vec2(1366.0, 900.0), 0);
}
#[test]
fn small() {
    run(0xd1b54a32d192ed03, vec2(1060.0, 640.0), 0);
}
#[test]
fn huge() {
    run(0x2545f4914f6cdd1d, vec2(2560.0, 1440.0), 0);
}
#[test]
fn whole_song() {
    run(0x9e6c63d0876a9a47, vec2(1366.0, 900.0), 1);
}
#[test]
fn whole_song_small() {
    run(0xc2b2ae3d27d4eb4f, vec2(1060.0, 640.0), 1);
}
#[test]
fn stage_lights() {
    run(0x165667b19e3779f9, vec2(1366.0, 900.0), 2);
}
#[test]
fn stage_lights_small() {
    run(0x27d4eb2f165667c5, vec2(1060.0, 640.0), 2);
}

/// Finds things on screen by their text, and presses them.
struct Hand {
    ctx: Context,
    size: Vec2,
    time: f64,
    /// what was last put on the clipboard
    copied: String,
}
impl Hand {
    /// For an app that is made elsewhere.
    fn of(size: Vec2) -> Hand {
        let ctx = Context::default();
        crate::style(&ctx);
        Hand { ctx, size, time: 0.0, copied: String::new() }
    }
    fn new(size: Vec2) -> (Hand, App) {
        (Hand::of(size), App::new(true, Some(Settings { device: Some("-".into()), lang: Lang::En, skin: 0, ..Default::default() })))
    }
    fn frame(&mut self, a: &mut App, events: Vec<egui::Event>) -> Vec<(String, Rect, Rect)> {
        self.time += 0.05;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, focused: true, ..Default::default() };
        let out = self.ctx.run(raw, |ctx| {
            a.tick();
            a.screen(ctx);
        });
        for c in &out.platform_output.commands {
            if let OutputCommand::CopyText(t) = c {
                self.copied = t.clone();
            }
        }
        out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect(), s.clip_rect)) } else { None }).collect()
    }
    fn press_at(&mut self, a: &mut App, pos: Pos2) {
        // comes to rest first: a press in full flight throws a scrolling page along
        for _ in 0..4 {
            self.frame(a, vec![egui::Event::PointerMoved(pos)]);
        }
        for pressed in [true, false] {
            self.frame(a, vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
    }
    fn see(&mut self, a: &mut App) -> Vec<(String, Rect, Rect)> {
        for _ in 0..6 {
            self.frame(a, vec![]);
        }
        self.frame(a, vec![])
    }
    fn press(&mut self, a: &mut App, what: &str) {
        let size = self.size;
        let (_, r, clip) = self.see(a).into_iter().rev().find(|x| x.0 == what).unwrap_or_else(|| panic!("{what} at {size:?}"));
        assert!(clip.contains_rect(r) && Rect::from_min_size(Pos2::ZERO, size).contains_rect(r), "{what} can be seen at {size:?}");
        self.press_at(a, r.center());
    }
    /// Chooses from a menu, which shows what is chosen now while it is shut.
    fn choose(&mut self, a: &mut App, now: &str, what: &str) {
        self.press(a, now);
        self.press(a, what);
    }
}
