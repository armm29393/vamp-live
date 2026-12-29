//! The card about a device that was just plugged in: seen whole, out of the way, and gone again.
use super::*;
use crate::app::plugged::New;

const BOX: &str = "Stage Box 18i8 USB";
fn new(name: &str, outs: u16) -> New {
    New { name: name.into(), outs }
}
fn card(h: &Hand) -> Rect {
    h.ctx.memory(|m| m.area_rect(Id::new("plugged"))).unwrap()
}
/// An app that hears only of what it is told.
fn hand(size: Vec2) -> (Hand, App) {
    let (h, mut a) = Hand::new(size);
    a.devices = Default::default();
    a.midi.ports = Default::default();
    a.devices.lock().unwrap().default = Some("Speakers".into());
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 40);
    }
    (h, a)
}
#[test]
fn a_new_device_is_shown() {
    for (size, stage, th) in [(vec2(1366.0, 900.0), false, false), (vec2(1060.0, 640.0), false, true), (vec2(1366.0, 900.0), true, true), (vec2(1060.0, 640.0), true, false)] {
        let (mut h, mut a) = hand(size);
        if th {
            a.st.lang = Lang::Th;
        }
        if stage {
            a.go_on_stage();
            a.toast = None;
        }
        let keys: Vec<Rect> = h.see(&mut a).into_iter().filter(|x| ["124", "PAD", "แพด", "Hold to unlock", "ค้างไว้เพื่อปลดล็อก", "Next", "ต่อไป", "Master", "รวม", "bar left", "ห้องที่เหลือ"].iter().any(|w| x.0 == crate::screen::thai::shape(w))).map(|x| x.1).collect();
        assert!(keys.len() >= if stage { 5 } else { 2 });
        a.plugged_in(vec![new("Foot Controller", 0), new("A device with a name that is much too long for the card 24c", 24), new(BOX, 8)]);
        let l = h.see(&mut a);
        let c = card(&h);
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(c), "{c} at {size:?}");
        // on stage the first two are told about, each in a line
        let new = if th { "พบอุปกรณ์ใหม่" } else { "New device" };
        let new = if stage { format!("{new} · 8 {}", if th { "ช่อง" } else { "out" }) } else { new.to_string() };
        for w in [BOX, new.as_str()].into_iter().chain([["Foot Controller", "MIDI", if th { "พร้อมใช้" } else { "Ready" }], [if th { "เสียงยังออกที่เดิม" } else { "Sound not moved" }; 3]][stage as usize]) {
            let shaped = crate::screen::thai::shape(w);
            let (_, r, clip) = l.iter().rev().find(|x| x.0 == shaped).unwrap_or_else(|| panic!("{w} at {size:?}"));
            assert!(c.contains_rect(*r) && clip.contains_rect(*r), "{w} is whole at {size:?}: {r} in {c}");
        }
        assert!(l.iter().all(|x| !x.0.contains("much too long for the card 24c") || c.contains_rect(x.1)), "a long name stays inside");
        assert!(keys.iter().all(|k| !c.intersects(*k)), "it covers nothing that a song is played with, at {size:?}");
        if stage {
            let solo = l.iter().filter(|x| x.0 == "S").map(|x| x.1.top()).fold(f32::MAX, f32::min);
            assert!(c.bottom() < solo, "nor the mixer: {c}, {solo} at {size:?}");
        }
        // offered only where a song may be moved by it
        assert_eq!(l.iter().any(|x| x.0 == "Use this" || x.0 == crate::screen::thai::shape("ใช้ตัวนี้")), !stage);
        // a press beside its keys changes nothing under it
        let (cur, pending, at) = (a.cur, a.pending, a.now());
        h.press_at(&mut a, c.left_center() + vec2(8.0, 0.0));
        assert_eq!((a.cur, a.pending, a.now() == at, a.plugged.is_some()), (cur, pending, true, true));
        // closed by hand
        h.press_at(&mut a, c.right_top() + vec2(-20.0, 21.0));
        assert!(a.plugged.is_none());
        healthy(&a);
    }
}
/// In the newer skins there is room for it beside the large words, and on stage only in the bar on top.
#[test]
fn it_stays_off_the_song_in_every_skin() {
    for (skin, size, stage) in [1, 2].into_iter().flat_map(|k| [vec2(1366.0, 900.0), vec2(1060.0, 640.0)].map(|s| (k, s))).flat_map(|(k, s)| [(k, s, false), (k, s, true)]) {
        let (mut h, mut a) = hand(size);
        (a.st.skin, a.mix) = (skin, MixView::Buses);
        if stage {
            a.go_on_stage();
            a.toast = None;
        }
        h.see(&mut a);
        a.plugged_in(vec![new("Foot Controller", 0), new(BOX, 8)]);
        let l = h.see(&mut a);
        let c = card(&h);
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(c), "{c} at {size:?}");
        let (_, r, _) = l.iter().rev().find(|x| x.0 == BOX).unwrap();
        assert!(c.contains_rect(*r));
        let id = |k: &str| h.ctx.read_response(Id::new(k)).unwrap().rect;
        let mut free = vec![id("key play"), id("rtz"), id("key loop"), id("key fade"), id("master")];
        if stage {
            free.extend([id("unlock"), id("strip"), id("next section"), id(if skin == 2 { "strip" } else { "key tempo" })]);
        }
        assert!(free.iter().all(|k| !c.intersects(*k)), "skin {skin}, stage {stage}, {size:?}: {c} {free:?}");
        let away = c.right_top() + vec2(-20.0, if stage { 17.0 } else { 21.0 });
        h.press_at(&mut a, away);
        if stage {
            assert!(h.see(&mut a).iter().any(|x| x.0 == "Foot Controller"), "then the other one");
            h.press_at(&mut a, away);
        }
        assert!(a.plugged.is_none());
        healthy(&a);
    }
}
#[test]
fn the_sound_goes_there_when_asked() {
    let (mut h, mut a) = hand(vec2(1366.0, 900.0));
    // while a song plays it is told and nothing else
    h.frame(&mut a, vec![]);
    a.act(Action::PlayPause);
    let t = Instant::now();
    while !a.playing() {
        h.see(&mut a);
        assert!(t.elapsed().as_secs() < 10);
    }
    a.plugged_in(vec![new(BOX, 8)]);
    let l = h.see(&mut a);
    assert!(a.playing() && l.iter().any(|x| x.0 == "Playing: the sound stays where it is") && !l.iter().any(|x| x.0 == "Use this"));
    a.act(Action::PlayPause);
    while a.playing() {
        h.see(&mut a);
        assert!(t.elapsed().as_secs() < 20);
    }
    // a question comes before it
    a.confirm = Some(("?".into(), crate::app::Confirm::ClearCache));
    assert!(!h.see(&mut a).iter().any(|x| x.0 == BOX));
    a.confirm = None;
    // in use: there are outputs to be set
    let was = std::mem::replace(&mut a.audio.name, BOX.into());
    assert!(h.see(&mut a).iter().any(|x| x.0 == "The sound is here"));
    h.press(&mut a, "Outputs…");
    assert!(a.settings_win && a.tab == Tab::Outputs && a.plugged.is_none());
    (a.settings_win, a.audio.name) = (false, was);
    // chosen on the card, as if in the settings
    a.plugged_in(vec![new(BOX, 8)]);
    let at = h.see(&mut a).into_iter().find(|x| x.0 == "Use this").unwrap().1.center();
    let b = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(&mut a, vec![egui::Event::PointerMoved(at)]);
    h.frame(&mut a, vec![egui::Event::PointerMoved(at), b(true)]);
    h.frame(&mut a, vec![b(false)]);
    assert_eq!(a.st.device.as_deref(), Some(BOX));
    // no real device is opened here
    a.st.device = Some("-".into());
    healthy(&a);
}
