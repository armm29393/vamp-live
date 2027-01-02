//! The metronome in a window of its own: two windows, each with its own keyboard, as the system gives them.
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Other {
    /// what happens to the metronome's window at the next picture
    events: Vec<egui::Event>,
    close: bool,
    focused: bool,
    /// what was seen in it, how often it was drawn, and how it was asked for
    seen: Vec<(String, Rect, Rect)>,
    drawn: u32,
    builder: Option<egui::ViewportBuilder>,
    asked: Vec<egui::ViewportCommand>,
}
pub struct Two {
    pub h: Hand,
    o: Rc<RefCell<Other>>,
}
impl Two {
    pub fn new() -> (Two, App) {
        let (h, mut a) = Hand::new(vec2(1366.0, 900.0));
        let o: Rc<RefCell<Other>> = Default::default();
        let to = o.clone();
        h.ctx.set_embed_viewports(false);
        Context::set_immediate_viewport_renderer(move |ctx, v| {
            let id = v.ids.this;
            let mut draw = v.viewport_ui_cb;
            let size = v.builder.inner_size.unwrap();
            let raw = {
                let mut o = to.borrow_mut();
                o.builder = Some(v.builder);
                let events = if std::mem::take(&mut o.close) { vec![egui::ViewportEvent::Close] } else { vec![] };
                let info = egui::ViewportInfo { events, focused: Some(o.focused), outer_rect: Some(Rect::from_min_size(pos2(333.0, 222.0), size)), ..Default::default() };
                RawInput { viewport_id: id, viewports: [(id, info)].into_iter().collect(), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time)), events: std::mem::take(&mut o.events), focused: o.focused, ..Default::default() }
            };
            let out = ctx.run(raw, |ctx| draw(ctx));
            let mut o = to.borrow_mut();
            o.drawn += 1;
            o.seen = out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect(), s.clip_rect)) } else { None }).collect();
            o.asked.extend(out.viewport_output.get(&id).map(|v| v.commands.clone()).unwrap_or_default());
        });
        let t = Instant::now();
        while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 40);
        }
        (Two { h, o }, a)
    }
    /// A key in the window that has the keyboard.
    fn key(&mut self, a: &mut App, key: Key, modifiers: Modifiers) {
        let e = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        for pressed in [true, false] {
            if self.o.borrow().focused {
                self.o.borrow_mut().events.push(e(pressed));
                self.h.frame(a, vec![]);
            } else {
                self.h.frame(a, vec![e(pressed)]);
            }
        }
        self.settle(a);
    }
    /// The player answers from its own thread.
    pub fn drawn(&self) -> u32 {
        self.o.borrow().drawn
    }
    pub fn settle(&mut self, a: &mut App) {
        for _ in 0..12 {
            self.h.frame(a, vec![]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn press(&mut self, a: &mut App, what: &str) {
        self.settle(a);
        let pos = self.o.borrow().seen.iter().rev().find(|x| x.0 == what).unwrap_or_else(|| panic!("{what} in the window")).1.center();
        for e in [vec![egui::Event::PointerMoved(pos)], vec![b(pos, true)], vec![b(pos, false)]] {
            self.o.borrow_mut().events = e;
            self.h.frame(a, vec![]);
        }
        self.settle(a);
    }
    pub fn reads(&self, what: &str) -> bool {
        self.o.borrow().seen.iter().any(|x| x.0.contains(what))
    }
}
fn b(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}
const NO: Modifiers = Modifiers::NONE;

#[test]
fn space_belongs_to_the_window_in_front() {
    let (mut t, mut a) = Two::new();
    t.h.press(&mut a, "Metronome");
    t.settle(&mut a);
    assert!(a.metro_win && t.o.borrow().drawn > 5 && t.reads("Tap tempo"));
    assert!(!t.h.see(&mut a).iter().any(|x| x.0 == "Tap tempo"), "not inside the app any more");
    // it comes up in front, by itself, and everything in it can be seen
    t.o.borrow_mut().focused = true;
    assert!(t.o.borrow().asked.is_empty(), "no window takes the keyboard while tests run");
    for w in ["Space: start/stop", "On top", "Presets", "120", "6/8", "Volume"] {
        let o = t.o.borrow();
        let (_, r, clip) = o.seen.iter().find(|x| x.0 == w).unwrap_or_else(|| panic!("{w}"));
        assert!(clip.contains_rect(*r) && Rect::from_min_size(Pos2::ZERO, o.builder.as_ref().unwrap().inner_size.unwrap()).contains_rect(*r), "{w} is whole");
    }
    // Space there is the metronome's, over and over, and the song behind stays silent
    for on in [true, false, true] {
        t.key(&mut a, Key::Space, NO);
        assert_eq!((a.metro_on(), a.playing()), (on, false));
    }
    // so are its other keys; the setlist's do nothing
    let (cur, pending, bpm) = (a.cur, a.pending, a.st.metro.bpm);
    t.key(&mut a, Key::ArrowUp, NO);
    t.key(&mut a, Key::ArrowRight, NO);
    t.key(&mut a, Key::ArrowDown, NO);
    for k in [Key::Enter, Key::F, Key::P, Key::L, Key::Home, Key::Num2] {
        t.key(&mut a, k, NO);
    }
    assert_eq!((a.st.metro.bpm, a.cur, a.pending, a.edit == Edit::Off), (bpm + 1.0, cur, pending, true));
    assert!(a.metro_on() && !a.playing());
    // typing a tempo is typing
    t.press(&mut a, "121");
    t.o.borrow_mut().events.push(egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    t.o.borrow_mut().events.push(egui::Event::Text("90".into()));
    t.settle(&mut a);
    t.key(&mut a, Key::Space, NO);
    assert!(a.metro_on(), "a space among the digits stops nothing");
    t.key(&mut a, Key::Enter, NO);
    assert_eq!(a.st.metro.bpm, 90.0);
    // back in the app Space plays the song, which ends the metronome
    t.o.borrow_mut().focused = false;
    t.key(&mut a, Key::Space, NO);
    t.settle(&mut a);
    assert!(a.playing() && !a.metro_on());
    // its window goes with it, and the app's key for it can't be pressed until the song stops
    assert!(!a.metro_win);
    t.h.press(&mut a, "Metronome");
    t.settle(&mut a);
    assert!(!a.metro_win && a.playing());
    // its shortcut says why, in the app's window
    t.key(&mut a, Key::M, NO);
    assert!(a.playing() && !a.metro_on() && !a.metro_win);
    t.key(&mut a, Key::Space, NO);
    assert!(!a.playing());
    // the key of the app's window brings it to the front and doesn't close it
    t.h.press(&mut a, "Metronome");
    assert!(a.metro_win);
    // kept in front, if so wished
    let level = |t: &Two| t.o.borrow().builder.as_ref().unwrap().window_level;
    assert_eq!(level(&t), Some(egui::WindowLevel::Normal));
    t.press(&mut a, "On top");
    assert!(a.st.metro_top && level(&t) == Some(egui::WindowLevel::AlwaysOnTop));
    healthy(&a);
}
#[test]
fn closing_its_window_ends_the_metronome() {
    let (mut t, mut a) = Two::new();
    let close = |t: &mut Two, a: &mut App, by_key: bool| {
        t.o.borrow_mut().focused = true;
        if by_key {
            t.key(a, Key::W, Modifiers::COMMAND);
        } else {
            t.o.borrow_mut().close = true;
            t.settle(a);
        }
    };
    for by_key in [false, true] {
        t.key(&mut a, Key::M, NO);
        assert!(a.metro_win && a.metro_on(), "its key opens it as well");
        close(&mut t, &mut a, by_key);
        let n = t.o.borrow().drawn;
        t.settle(&mut a);
        assert!(!a.metro_win && !a.metro_on() && t.o.borrow().drawn == n, "gone, and silent");
        t.o.borrow_mut().focused = false;
    }
    // opened again where it was
    t.h.press(&mut a, "Metronome");
    t.settle(&mut a);
    assert_eq!(t.o.borrow().builder.as_ref().unwrap().position, Some(pos2(333.0, 222.0)));
    // on stage it takes a second press, and says so where it was pressed
    a.go_on_stage();
    t.o.borrow_mut().focused = true;
    t.key(&mut a, Key::Space, NO);
    assert!(a.metro_on());
    std::thread::sleep(Duration::from_millis(500));
    close(&mut t, &mut a, false);
    assert!(a.metro_on() && a.metro_win && t.reads("Press again to stop the metronome"));
    std::thread::sleep(Duration::from_millis(500));
    close(&mut t, &mut a, false);
    assert!(!a.metro_on() && !a.metro_win);
    healthy(&a);
}
/// Its click sound is picked in its window and is no other's: not the app's, not a song's. On stage as well.
#[test]
fn it_has_a_sound_of_its_own() {
    for stage in [false, true] {
        let (mut t, mut a) = Two::new();
        if stage {
            a.go_on_stage();
        }
        t.h.press(&mut a, "Metronome");
        t.o.borrow_mut().focused = true;
        t.key(&mut a, Key::Space, NO);
        let songs = a.set.songs.clone();
        let old = a.st.click_sound;
        t.press(&mut a, CLICK_SOUNDS[METRONOME]);
        // every one of them can be seen in that small window
        let size = t.o.borrow().builder.as_ref().unwrap().inner_size.unwrap();
        for n in CLICK_SOUNDS {
            assert!(t.o.borrow().seen.iter().any(|x| x.0 == n && x.2.contains_rect(x.1) && Rect::from_min_size(Pos2::ZERO, size).contains_rect(x.1)), "{n}");
        }
        t.press(&mut a, "Woodblock");
        assert_eq!(a.st.metro_sound, Some(10));
        assert!(!t.reads("Cowbell"), "the list goes away");
        // one after the other, by name, and round again
        let names: Vec<String> = (0..CLICK_SOUNDS.len()).map(|_| {
            let at = { let o = t.o.borrow(); let r = o.seen.iter().find(|x| x.0 == CLICK_SOUNDS[a.metro_sound()]).unwrap().1; pos2(size.x - 18.0 - 17.0, r.center().y) };
            for v in [vec![egui::Event::PointerMoved(at)], vec![b(at, true)], vec![b(at, false)]] {
                t.o.borrow_mut().events = v;
                t.h.frame(&mut a, vec![]);
            }
            t.settle(&mut a);
            CLICK_SOUNDS[a.metro_sound()].to_string()
        }).collect();
        let mut sorted = CLICK_SOUNDS.map(String::from).to_vec();
        sorted.sort();
        assert_eq!((names.first().unwrap().as_str(), names.last().unwrap().as_str()), ("Blip", "Woodblock"));
        assert_eq!(names, sorted);
        assert!(a.metro_on() && !a.playing() && a.st.click_sound == old && a.set.songs == songs);
        healthy(&a);
    }
}
/// A preset's name becomes a text box, where typing is typing.
#[test]
fn a_preset_gets_another_name() {
    let (mut t, mut a) = Two::new();
    let slow = Metro { bpm: 60.0, ..a.st.metro };
    a.st.metros = vec![("Slow".into(), slow), ("Now".into(), a.st.metro)];
    t.h.press(&mut a, "Metronome");
    t.o.borrow_mut().focused = true;
    let names = |a: &App| a.st.metros.iter().map(|m| m.0.clone()).collect::<Vec<_>>();
    let write = |t: &mut Two, a: &mut App, s: &str| {
        t.o.borrow_mut().events.push(egui::Event::Text(s.into()));
        t.settle(a);
    };
    // the pen stands in the row, left of the cross; the name comes after the number of its key
    let pen = |t: &mut Two, a: &mut App, name: &str| {
        t.settle(a);
        let (y, x) = { let o = t.o.borrow(); let f = |w: &str| o.seen.iter().rev().find(|x| x.0 == w).unwrap().1; (f(name).center().y, f(name).left() - 28.0 + 300.0 - 45.0) };
        for e in [vec![egui::Event::PointerMoved(pos2(x, y))], vec![b(pos2(x, y), true)], vec![b(pos2(x, y), false)]] {
            t.o.borrow_mut().events = e;
            t.h.frame(a, vec![]);
        }
        t.settle(a);
    };
    t.press(&mut a, "Presets");
    pen(&mut t, &mut a, "Slow");
    assert_eq!(a.metro_rename.as_ref().map(|r| (r.0, r.1.as_str())), Some((0, "Slow")));
    // all of it is marked: what is typed takes its place, and a space starts nothing
    write(&mut t, &mut a, "เพลงช้า");
    t.key(&mut a, Key::Space, NO);
    write(&mut t, &mut a, " 1");
    assert!(!a.metro_on() && !a.playing());
    assert_eq!(names(&a), ["Slow", "Now"], "not before it is finished");
    t.key(&mut a, Key::Enter, NO);
    assert_eq!(names(&a), ["เพลงช้า 1", "Now"]);
    assert!(a.metro_rename.is_none() && a.st.metros[0].1 == slow && a.st.metro.bpm == 120.0 && t.reads("Save"), "the list stays, the tempo as well");
    // pressing the name of the one in use does the same; Escape leaves it, and the list
    t.press(&mut a, "Now");
    assert_eq!(a.metro_rename.as_ref().map(|r| r.0), Some(1));
    write(&mut t, &mut a, "x");
    t.key(&mut a, Key::Escape, NO);
    assert!(a.metro_rename.is_none() && names(&a)[1] == "Now" && t.reads("Save"));
    // nothing to read, or a name that is taken: it keeps the old one
    for (s, said) in [("  ", false), ("เพลงช้า 1", true)] {
        a.toast = None;
        t.press(&mut a, "Now");
        write(&mut t, &mut a, s);
        t.key(&mut a, Key::Enter, NO);
        assert_eq!((names(&a)[1].as_str(), a.toast.is_some()), ("Now", said));
    }
    // pressing elsewhere finishes it, and so does closing the window
    t.press(&mut a, "Now");
    write(&mut t, &mut a, "Then");
    t.press(&mut a, "Volume");
    assert!(!t.reads("Save"), "the list goes away");
    assert_eq!((names(&a)[1].as_str(), a.metro_rename.is_none()), ("Then", true));
    t.press(&mut a, "Presets");
    t.press(&mut a, "Then");
    write(&mut t, &mut a, "Again");
    t.key(&mut a, Key::W, Modifiers::COMMAND);
    assert_eq!((names(&a)[1].as_str(), a.metro_win), ("Again", false));
    // any other press on another one uses it
    t.h.press(&mut a, "Metronome");
    t.press(&mut a, "Presets");
    let shaped = crate::screen::thai::shape("เพลงช้า 1");
    t.press(&mut a, &shaped);
    assert!(a.st.metro.bpm == 60.0 && a.metro_rename.is_none());
    healthy(&a);
}
/// Two presets may hold the same tempo and bar: the one that was chosen is in use, never both.
#[test]
fn one_preset_is_in_use() {
    let (mut t, mut a) = Two::new();
    let (six, four) = (Metro { bpm: 75.0, ..a.st.metro }, Metro { bpm: 138.0, ..a.st.metro });
    a.st.metros = vec![("One".into(), six), ("Two".into(), six), ("Fast".into(), four)];
    assert_eq!(a.metro_here(), None);
    t.h.press(&mut a, "Metronome");
    t.o.borrow_mut().focused = true;
    // the second of the pair can be chosen while the first is in use: that isn't a press to rename it
    for (name, i) in [("One", 0), ("Two", 1), ("One", 0), ("Fast", 2), ("Two", 1)] {
        t.press(&mut a, "Presets");
        t.press(&mut a, name);
        assert_eq!((a.metro_here(), a.metro_rename.is_none(), a.st.metro.bpm), (Some(i), true, a.st.metros[i].1.bpm), "{name}");
        assert!(!t.reads("Save"), "chosen, so the list goes");
    }
    // it is still that one after a start of the app, and under another name
    let j = serde_json::to_value(&a.st).unwrap();
    assert_eq!(serde_json::from_value::<Settings>(j).unwrap().metro_pick, "Two");
    a.metro_rename = Some((1, "Second".into(), false));
    a.metro_named();
    assert_eq!((a.metro_here(), a.st.metros[1].0.as_str()), (Some(1), "Second"));
    // a tempo changed by hand is nobody's, or that of the preset it now equals
    a.st.metro.bpm = 76.0;
    assert_eq!(a.metro_here(), None);
    a.st.metro.bpm = 138.0;
    assert_eq!(a.metro_here(), Some(2));
    a.st.metro.bpm = 75.0;
    assert_eq!(a.metro_here(), Some(1));
    // how loud it is doesn't count; what was just saved is the one in use, and without it another that is the same
    a.st.metro.vol = 0.4;
    assert_eq!(a.metro_here(), Some(1));
    a.metro_name = "Third".into();
    a.save_metro();
    assert_eq!(a.metro_here(), Some(3));
    a.st.metros.pop();
    assert_eq!(a.metro_here(), Some(0));
    healthy(&a);
}
/// In the metronome's window the key of a song calls up the preset with its number.
#[test]
fn numbers_choose_presets() {
    let (mut t, mut a) = Two::new();
    let m = |bpm, num, den| { let mut m = Metro { bpm, vol: 0.5, ..Default::default() }; m.meter(num, den); m };
    a.st.metros = vec![("One".into(), m(75.0, 6, 8)), ("Two".into(), m(75.0, 6, 8)), ("Fast".into(), m(138.0, 4, 4))];
    let (cur, pending) = (a.cur, a.pending);
    t.h.press(&mut a, "Metronome");
    t.o.borrow_mut().focused = true;
    for running in [false, true] {
        if running {
            t.key(&mut a, Key::Space, NO);
        }
        for (k, i) in [(Key::Num3, 2), (Key::Num2, 1), (Key::Num1, 0), (Key::Num3, 2)] {
            t.key(&mut a, k, NO);
            assert_eq!((a.metro_here(), a.st.metro.bpm, a.st.metro.num), (Some(i), a.st.metros[i].1.bpm, a.st.metros[i].1.num));
            assert_eq!((a.metro_on(), a.st.metro.vol), (running, 1.0), "it goes on, as loud as it was");
        }
        // there is no fourth
        t.key(&mut a, Key::Num4, NO);
        assert_eq!(a.metro_here(), Some(2));
    }
    assert_eq!((a.cur, a.pending), (cur, pending), "no song was chosen");
    // the list says which key it is, and it works while that is open; a name being typed may have numbers in it
    t.press(&mut a, "Presets");
    assert!(["1", "2", "3"].iter().all(|n| t.o.borrow().seen.iter().any(|x| x.0 == *n)));
    t.key(&mut a, Key::Num1, NO);
    assert!(a.metro_here() == Some(0) && t.reads("Save"));
    t.press(&mut a, "One");
    t.o.borrow_mut().events.push(egui::Event::Text("3".into()));
    t.key(&mut a, Key::Num3, NO);
    t.key(&mut a, Key::Enter, NO);
    assert_eq!((a.metro_here(), a.st.metros[0].0.as_str()), (Some(0), "3"));
    // on stage as well, and with the key a person gave the song
    a.go_on_stage();
    a.st.key_map.retain(|m| m.1 != Action::Song(1));
    a.st.key_map.push(("Slash".into(), Action::Song(1)));
    t.key(&mut a, Key::Num2, NO);
    assert_eq!(a.metro_here(), Some(0));
    t.key(&mut a, Key::Slash, NO);
    assert_eq!(a.metro_here(), Some(1));
    // with the app in front the numbers are the songs' again
    t.o.borrow_mut().focused = false;
    t.key(&mut a, Key::Num3, NO);
    assert_eq!(a.metro_here(), Some(1));
    healthy(&a);
}
/// The sound would come out of the computer: it asks first, in the window that was used.
#[test]
fn the_metronome_asks_in_its_own_window() {
    let (mut t, mut a) = Two::new();
    t.h.press(&mut a, "Metronome");
    t.o.borrow_mut().focused = true;
    a.home = Some("Interface".into());
    a.audio.name = "Computer".into();
    t.key(&mut a, Key::Space, NO);
    assert!(a.confirm.is_some() && t.reads("Yes") && !a.metro_on());
    assert!(!t.h.see(&mut a).iter().any(|x| x.0 == "Yes"), "asked once, not in both");
    t.key(&mut a, Key::Space, NO);
    assert!(a.confirm.is_some() && !a.metro_on(), "Space answers nothing");
    t.press(&mut a, "Yes");
    assert!(a.confirm.is_none() && a.metro_on());
}
