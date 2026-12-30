//! Long ways through the whole app. They need a data folder of their own, or real equipment, so they only run when asked.
use super::*;

/// Needs a data folder of its own, so it only runs when asked:
/// LIVESTEMS_DATA=<empty folder> cargo test -- --ignored
#[test]
#[ignore]
fn import_save_and_come_back() {
    let dir = data_dir();
    let quiet = Settings { device: Some("-".into()), skin: 0, ..Default::default() };
    let wait = |a: &mut App, ok: &dyn Fn(&App) -> bool, what: &str| {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 40, "{what}");
        }
    };
    // a song folder as a band would have it: stems and a click at 100 BPM
    let song = dir.join("in/My Song");
    std::fs::create_dir_all(&song).unwrap();
    let r = 44100;
    let tone = |f: f32| (0..r * 20).map(|i| (i as f32 * f * std::f32::consts::TAU / r as f32).sin() * 0.3).collect::<Vec<f32>>();
    let mut click = vec![0.0f32; r * 20];
    for b in 0..33 {
        let at = (b as f64 * 0.6 * r as f64) as usize;
        for i in 0..400 {
            click[at + i] = ((i as f32) * 0.3).sin() * (1.0 - i as f32 / 400.0) * 0.8;
        }
    }
    for (n, x) in [("My Song - Bass", tone(80.0)), ("My Song - Drums", tone(200.0)), ("My Song - Click", click)] {
        crate::sound::pcm::write_wav(&song.join(format!("{n}.wav")), &x, 1, r as u32).unwrap();
    }
    std::fs::write(song.join("notes.txt"), "not audio").unwrap();
    std::fs::write(song.join("My Song - Broken.wav"), "not really audio").unwrap();

    let mut a = App::new(false, Some(quiet.clone()));
    a.make_demo();
    wait(&mut a, &|a| a.set.songs.len() == 3 && a.busy.is_empty(), "practice songs");
    a.import(vec![dir.join("in")]);
    wait(&mut a, &|a| a.intake.is_some(), "read");
    let d = &a.intake.as_ref().unwrap().drafts[0];
    assert_eq!(d.tempo_from.map(|t| (t.0, t.1)), Some((crate::library::stems::How::Click, 100.0)));
    assert_eq!((d.used().count(), d.stems.iter().filter(|s| s.bad.is_some()).count()), (3, 1), "the broken file is shown, not used");
    assert_eq!(a.set.songs.len(), 3, "nothing is added before the person says yes");
    a.take_in();
    wait(&mut a, &|a| a.set.songs.len() == 4 && a.lib.len() == 1, "import");
    let kept = crate::library::stems::library_dir();
    assert!(a.set.songs[3].tracks.iter().all(|t| t.path.starts_with(&kept) && t.path.exists()), "the app has its own copies");
    std::fs::rename(dir.join("in"), dir.join("moved")).unwrap();
    let s = a.set.songs[3].clone();
    assert_eq!(s.title, "My Song");
    assert_eq!(s.tracks.iter().map(|t| (t.name.as_str(), t.bus)).collect::<Vec<_>>(), [("Click", B_CLICK), ("Drums", B_DRUMS), ("Bass", 5)]);
    assert!((s.bpm - 100.0).abs() < 0.2 && (s.duration - 20.0).abs() < 0.01, "{} {}", s.bpm, s.duration);
    // new key and tempo, then play it
    a.set.songs[3].key = 2;
    a.set.songs[3].bpm = 110.0;
    a.go_song(3);
    wait(&mut a, &|a| a.load_state(&a.set.songs[3]).0 == 3 && a.due().is_none(), "prepared again");
    assert!(a.load_state(&a.set.songs[3]).2.is_none());
    a.tick();
    a.act(Action::PlayPause);
    wait(&mut a, &|a| a.now() > 1.0, "plays");
    let lv = f32::from_bits(a.audio.sh.tracks[1].load(std::sync::atomic::Ordering::Relaxed));
    assert!(lv > 0.2, "the drums are heard: {lv}");
    a.act(Action::PlayPause);
    // one more stem, for this setlist and for the library
    let pad = dir.join("Pad.wav");
    crate::sound::pcm::write_wav(&pad, &tone(300.0), 1, r as u32).unwrap();
    a.read(vec![pad.clone()], crate::screen::intake::What::New(Some(a.set.songs[3].id)));
    wait(&mut a, &|a| a.intake.is_some(), "read one more");
    a.take_in();
    wait(&mut a, &|a| a.set.songs[3].tracks.len() == 4 && a.lib[0].song.tracks.len() == 4, "one more stem");
    let bass = a.set.songs[3].tracks.iter().find(|t| t.name == "Bass").unwrap().clone();
    a.swap(a.set.songs[3].id, bass.id, pad);
    wait(&mut a, &|a| a.busy.is_empty(), "another file");
    let now = a.set.songs[3].tracks.iter().find(|t| t.id == bass.id).unwrap();
    assert!(now.path != bass.path && now.path.starts_with(&kept) && now.path.exists());
    // the same song from the library, in the setlist a second time
    let (lib, e) = (a.lib[0].song.lib, a.lib[0].song.clone());
    a.put(e);
    assert!(a.set.songs[4].id != a.set.songs[3].id && a.set.songs[4].lib == lib);
    assert_eq!(crate::library::stems::users(lib, &a.set).len(), 1, "still in use, so it can't be deleted");
    a.set.songs.pop();
    // a cue picture and an own type survive as well
    a.st.types.push(MyType { id: 5, name: "แตรวง".into(), art: 12, color: [1, 2, 3], bus: 11 });
    a.set.songs[3].tracks[1].pan = -0.4;
    a.set.title = "วันอาทิตย์".into();
    a.st.click_sound = 5;
    let st = a.st.clone();
    // the disk takes nothing for a while: folders stand where the side files go
    let ways = [App::list_path(a.set.id).with_extension("tmp"), dir.join("settings.tmp")];
    a.autosave(true);
    a.set.title = "วันอาทิตย์ รอบเช้า".into();
    a.st.click_sound = 6;
    ways.iter().for_each(|p| std::fs::create_dir(p).unwrap());
    a.autosave(true);
    assert!(a.unsaved() && a.toast.is_some());
    let (set, open) = (a.set.clone(), a.set.id);
    a.open_list(Setlist { id: new_id(), ..Default::default() });
    assert!(a.set.id == open && matches!(a.confirm.take(), Some((_, Confirm::OpenList(_)))), "asks before the changes are lost");
    ways.iter().for_each(|p| std::fs::remove_dir(p).unwrap());
    a.toast = None;
    wait(&mut a, &|a| !a.unsaved(), "saved by itself once it can be");
    assert!(a.toast.is_some());
    let on_disk: Setlist = load_json(&App::list_path(open)).unwrap();
    assert_eq!(on_disk, set);
    a.st.click_sound = 5;
    a.autosave(true);
    // a setlist that can't be read is counted, not passed over
    let bad = App::list_path(1);
    std::fs::write(&bad, "{ half").unwrap();
    a.refresh_lists();
    assert_eq!((a.lists.len(), a.bad_lists), (1, 1));
    std::fs::remove_file(bad).unwrap();
    let set = a.set.clone();
    drop(a);
    let b = App::new(false, None);
    assert_eq!(b.set, set, "everything is still there");
    assert_eq!(b.st, st);
    // out to one file and back in, the way the buttons and a dropped file do it
    let mut b = b;
    let mine = b.set.songs[3].clone();
    b.parcel = Some(mine.clone());
    b.pack_song(dir.join("sent"));
    wait(&mut b, &|b| b.busy.is_empty() && dir.join("sent.vamplive").exists(), "exported");
    assert!(b.toast.as_ref().unwrap().0.contains("sent.vamplive"));
    b.receive(vec![dir.join("sent.vamplive"), dir.join("moved/My Song/My Song - Bass.wav")]);
    wait(&mut b, &|b| b.busy.is_empty() && b.set.songs.len() == set.songs.len() + 1 && b.lib.len() == 2, "received");
    let got = b.set.songs.pop().unwrap();
    assert!(got.lib != lib && got.lib != 0 && got.id != mine.id);
    assert_eq!((&got.title, &got.sections, got.key, got.bpm, got.tracks.len(), got.tracks[1].pan), (&mine.title, &mine.sections, mine.key, mine.bpm, 4, -0.4));
    crate::library::stems::forget(got.lib).unwrap();
    // deleting takes the copies and nothing else
    crate::library::stems::forget(lib).unwrap();
    assert!(crate::library::stems::library().is_empty() && !kept.join(lib.to_string()).exists());
    assert!(dir.join("moved/My Song/My Song - Bass.wav").exists(), "the person's own files are still there");
    // the voice guide really speaks: no two names sound the same length and none is empty
    let v = crate::sound::guide::build("th_TH", &[(Kind::Verse, 1), (Kind::Chorus, 0)], 48000);
    let l: Vec<usize> = v.sections.values().chain(&v.counts).map(|x| x.len()).collect();
    println!("guide lengths {l:?}");
    assert!(l.iter().all(|n| *n > 4800) && l.len() >= 10);
}
/// Not a sound comes out: the click goes past the master, so every bus is off.
fn hushed() -> Settings {
    Settings { master: 0.0, buses: vec![BusMix { mute: true, ..Default::default() }; NBUS], ..Default::default() }
}
/// Fifteen seconds through this computer's real sound device, with the volume all the way down.
/// LIVESTEMS_DATA=<empty dir> cargo test real_device -- --ignored --nocapture
#[test]
#[ignore]
fn real_device_keeps_time() {
    let mut a = App::new(true, Some(hushed()));
    let t = Instant::now();
    while a.set.songs.is_empty() || !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 60, "prepared");
    }
    a.tick();
    assert!(!a.audio.silent(), "a sound device");
    println!("{} at {} Hz, {} outputs, ready after {:.1?}", a.audio.name, a.audio.rate, a.audio.ch, t.elapsed());
    a.act(Action::PlayPause);
    let wait = Instant::now();
    while a.now() <= 0.0 {
        a.tick();
        std::thread::sleep(Duration::from_millis(1));
        assert!(wait.elapsed().as_secs() < 5, "starts");
    }
    let (from, start) = (a.now(), Instant::now());
    let (mut last, mut moved, mut stall, mut step) = (from, start, Duration::ZERO, 0.0f64);
    while start.elapsed().as_secs() < 15 {
        a.tick();
        if a.now() != last {
            step = step.max(a.now() - last);
            stall = stall.max(moved.elapsed());
            (last, moved) = (a.now(), Instant::now());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let off = (last - from) - (moved - start).as_secs_f64();
    println!("off by {:.1} ms after 15 s; longest wait for sound {stall:.1?}, biggest step {:.1} ms", off * 1000.0, step * 1000.0);
    assert!(!a.audio.failed.load(std::sync::atomic::Ordering::Relaxed) && a.playing());
    assert!(off.abs() < 0.06 && stall.as_millis() < 100, "no gaps");
}
/// Plays without a sound on a real device, which is then unplugged in the middle of the song and plugged in again.
/// LIVESTEMS_DATA=<empty dir> LIVESTEMS_DEVICE=<its name> cargo test unplugged -- --ignored --nocapture
#[test]
#[ignore]
fn unplugged_device_keeps_the_place() {
    let name = std::env::var("LIVESTEMS_DEVICE").expect("LIVESTEMS_DEVICE");
    let mut a = App::new(true, Some(Settings { device: Some(name.clone()), lang: Lang::En, ..hushed() }));
    let until = |a: &mut App, what: &str, secs: u64, ok: &dyn Fn(&App) -> bool| {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < secs, "{what}");
        }
        println!("{what} after {:.1?}: {} at {:.2} s, {}", t.elapsed(), a.audio.name, a.now(), a.adrift().or(a.toast.clone().map(|t| t.0)).unwrap_or_default());
    };
    until(&mut a, "ready", 60, &|a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
    assert_eq!(a.audio.name, name);
    let s = a.set.songs[0].clone();
    let bar = s.tempos[0].bar_secs();
    a.seek(s.section_start(2));
    a.act(Action::PlayPause);
    until(&mut a, "plays: unplug it now", 5, &|a| a.playing() && a.now() > s.section_start(2) + 1.0);
    until(&mut a, "gone", 60, &|a| a.away().is_some());
    until(&mut a, "waits", 10, &|a| a.now() > 0.0);
    let at = a.now();
    assert!(!a.playing() && ((at - s.section_start(2)) / bar).fract().min(1.0 - ((at - s.section_start(2)) / bar).fract()) < 0.01, "on a bar line: {at}");
    a.act(Action::PlayPause);
    assert!(a.confirm.take().is_some_and(|c| c.1 == Confirm::PlayHere) && !a.playing());
    until(&mut a, "plug it in again", 60, &|a| a.away().is_none());
    until(&mut a, "in its place", 20, &|a| (a.now() - at).abs() < 0.01 && a.load_state(&a.set.songs[0]).0 == s.tracks.len() && a.due().is_none());
    a.act(Action::PlayPause);
    until(&mut a, "goes on", 5, &|a| a.playing() && a.now() > at + 1.0);
    assert_eq!(a.audio.name, name);
}
/// A saved song that has no Count Off, played from the start: the count and the drums as they leave the player.
/// LIVESTEMS_DATA=<copy of a data folder> LIVESTEMS_SONG=<title> cargo test saved_song -- --ignored --nocapture
#[test]
#[ignore]
fn saved_song_counts_in() {
    let title = std::env::var("LIVESTEMS_SONG").expect("LIVESTEMS_SONG");
    let list = std::fs::read_dir(data_dir().join("setlists")).unwrap().find_map(|f| {
        let l: Setlist = serde_json::from_str(&std::fs::read_to_string(f.ok()?.path()).ok()?).ok()?;
        l.songs.iter().any(|s| s.title == title).then_some(l)
    });
    // quiet: nothing is saved
    let mut a = App::new(true, Some(Settings { device: Some("-".into()), song_buses: true, ..Default::default() }));
    a.set = list.expect("a setlist with this song");
    a.set.songs.retain(|s| s.title == title);
    a.cur = 0;
    let t = Instant::now();
    while { let l = a.load_state(&a.set.songs[0]); l.0 < l.1 } || !a.busy.is_empty() || a.voices.sections.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 120, "prepared");
    }
    let s = a.set.songs[0].clone();
    assert!(s.counts_in(), "a song saved before counts in as well");
    // the real song goes to another computer and sounds the same there
    let f = data_dir().join(crate::library::share::file_name(&s.title));
    let from = Instant::now();
    crate::library::share::pack(&s, &a.st.types, &f).unwrap();
    let packed = from.elapsed();
    let (got, _) = crate::library::share::unpack(&f).unwrap();
    println!("one file of {}: packed in {packed:.1?}, both ways in {:.1?}", crate::screen::intake::size(f.metadata().unwrap().len()), from.elapsed());
    assert_eq!((&got.sections, &got.tempos, &got.autos, &got.voice, got.bpm, got.key), (&s.sections, &s.tempos, &s.autos, &s.voice, s.bpm, s.key));
    assert_eq!(got.tracks.len(), s.tracks.len());
    // the practice songs may stand in between
    a.set.songs.push(got);
    let k = a.set.songs.len() - 1;
    while { let l = a.load_state(&a.set.songs[k]); l.0 < l.1 } || !a.busy.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 240, "prepared");
    }
    assert!(a.set.songs[k].title == s.title && a.bounce_for(0, 60.0) == a.bounce_for(k, 60.0), "sounds the same");
    a.set.songs.pop();
    // the first 20 seconds of one kind of sound; the soft ceiling and the levels don't matter here
    let only = |a: &mut App, bus: Option<usize>, track: &str| {
        let x = &mut a.set.songs[0];
        *x = s.clone();
        x.duration = 20.0;
        // whichever clicks the person has turned up, only the beats are measured
        x.click_vols[2..].fill(0.0);
        x.tracks.iter_mut().for_each(|t| t.mute = t.name != track);
        for b in [B_CLICK, B_GUIDE] {
            x.buses[b].mute = Some(b) != bus;
        }
        let (o, rate) = a.bounce(0);
        let o: Vec<f32> = o.chunks(2).map(|f| f[0].abs().max(f[1].abs())).collect();
        // moments where it gets loud after being quiet
        let step = rate as usize / 1000;
        let e: Vec<f32> = o.chunks(step).map(|c| c.iter().fold(0.0f32, |m, v| m.max(*v))).collect();
        let top = e.iter().fold(0.0f32, |m, v| m.max(*v));
        let mut on: Vec<f64> = vec![];
        for i in 0..e.len() {
            let before = e[i.saturating_sub(12)..i.saturating_sub(2)].iter().fold(0.0f32, |m, v| m.max(*v));
            let at = (i * step) as f64 / rate as f64;
            if e[i] > top * 0.15 && e[i] > before * 3.0 && on.last().is_none_or(|l| at - l > 0.15) {
                on.push(at);
            }
        }
        (on, e)
    };
    let beat = s.tempos[0].beat_secs() * s.ratio();
    let (click, _) = only(&mut a, Some(B_CLICK), "");
    println!("clicks: {:.3?}", &click[..14]);
    let far = click.iter().enumerate().map(|(k, x)| (x - click[0] - k as f64 * beat).abs()).fold(0.0, f64::max);
    println!("{} clicks, each within {:.1} ms of an even beat from the first count into the song", click.len(), far * 1000.0);
    assert!(far < 0.003);
    let n = s.lead_bars as usize * s.tempos[0].num as usize;
    for name in ["kick", "snare"] {
        let (mut hits, _) = only(&mut a, None, name);
        // the muted click fades away over the first moments of this test player
        hits.retain(|h| *h > 0.1);
        let off: Vec<f64> = hits.iter().map(|h| { let b = (h - click[0]) / beat * 2.0; (b - b.round()) * beat / 2.0 * 1000.0 }).collect();
        let first = (hits[0] - click[0]) / beat;
        assert!(first > n as f64 - 0.1 && off.iter().all(|o| o.abs() < 15.0), "{name} {first} {off:?}");
        println!("{name}: first hit on beat {first:.2} after the count began; hits are {:.1?} ms from the click", &off[..off.len().min(12)]);
    }
    let (_, e) = only(&mut a, Some(B_GUIDE), "");
    let loud = |k: usize| e[((k as f64 * beat) * 1000.0) as usize..(((k + 1) as f64 * beat) * 1000.0) as usize].iter().fold(0.0f32, |m, v| m.max(*v));
    println!("guide on each beat of the count: {:.2?}, then {:.2?}", (0..n).map(loud).collect::<Vec<_>>(), (n..n + 3).map(loud).collect::<Vec<_>>());
    // 1 - 2 - 1 2 3 4: nothing is said on the second and fourth beat of two bars
    assert!((0..n).all(|k| (loud(k) > 0.02) != (n == 8 && (k == 1 || k == 3))));
}
/// A real Ableton project from opening to playing. Only when asked:
/// LIVESTEMS_DATA=<empty folder> LIVESTEMS_PROJECT=<.als> cargo test real_project -- --ignored --nocapture
#[test]
#[ignore]
fn real_project_plays() {
    let als = std::path::PathBuf::from(std::env::var_os("LIVESTEMS_PROJECT").expect("LIVESTEMS_PROJECT"));
    let mut a = App::new(false, Some(Settings { device: Some("-".into()), skin: 0, ..Default::default() }));
    a.make_demo();
    let wait = |a: &mut App, ok: &dyn Fn(&App) -> bool, what: &str| {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 90, "{what}");
        }
    };
    wait(&mut a, &|a| a.set.songs.len() == 3 && a.busy.is_empty(), "practice songs");
    a.import(vec![als]);
    wait(&mut a, &|a| a.intake.is_some(), "read");
    a.take_in();
    wait(&mut a, &|a| a.set.songs.len() == 4, "import");
    let s = a.set.songs[3].clone();
    let kept = crate::library::stems::library_dir();
    assert!(s.tracks.iter().all(|t| t.path.starts_with(&kept) && t.path.exists()));
    assert_eq!(std::fs::read_dir(crate::library::ableton::made_dir()).unwrap().count(), 0, "nothing is left behind");
    for x in &s.sections {
        println!("{:>7.2}  beat {:>5.1}  {}", x.start, x.start * s.bpm / 60.0, x.title());
    }
    println!("{:?}", s.tracks.iter().map(|t| (&t.name, t.vol, t.mute)).collect::<Vec<_>>());
    a.go_song(3);
    wait(&mut a, &|a| a.due().is_none() && a.busy.is_empty() && !a.voices.sections.is_empty(), "prepared");
    a.st.song_buses = true;
    let (all, rate) = a.bounce(3);
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
    println!("whole mix: rms {:.3}, peak {:.3}", rms(&all), all.iter().fold(0.0f32, |m, v| m.max(v.abs())));
    let only = |a: &mut App, bus: usize| {
        a.set.songs[3] = s.clone();
        a.set.songs[3].tracks.iter_mut().for_each(|t| t.mute = true);
        a.set.songs[3].buses[if bus == B_CLICK { B_GUIDE } else { B_CLICK }].mute = true;
        a.bounce(3).0
    };
    let beat = 60.0 / s.bpm;
    let part = |x: &[f32], from: f64, len: f64| rms(&x[((from * rate as f64) as usize * 2).min(x.len())..(((from + len) * rate as f64) as usize * 2).min(x.len())]);
    let click = only(&mut a, B_CLICK);
    let n = (s.duration / beat) as usize;
    // just before a beat it is quiet, on it there is a click
    let on: Vec<bool> = (0..n).map(|k| part(&click, k as f64 * beat, 0.03) > 0.01).collect();
    let early = (1..n).filter(|k| part(&click, *k as f64 * beat - 0.03, 0.028) > 0.01).count();
    println!("clicks on {} of {n} beats, the last on beat {}; {early} early", on.iter().filter(|b| **b).count(), on.iter().rposition(|b| *b).unwrap());
    let guide = only(&mut a, B_GUIDE);
    for w in s.sections.windows(2) {
        let t = w[1].start - 4.0 * beat;
        let l: Vec<String> = (0..4).map(|k| format!("{:.3}", part(&guide, t + k as f64 * beat, beat * 0.8))).collect();
        println!("before {:<13} name and counts: {}", w[1].title(), l.join(" "));
        assert!(part(&guide, t, beat) > 0.005, "{} is announced", w[1].title());
    }
    // on every beat until the project's own click stops, however long the recording goes on after that
    let stop = (s.section_start(s.sections.len() - 1) / beat + s.autos[0].offset / beat) as usize;
    assert!(stop > 100 && on[..=stop].iter().all(|b| *b) && early == 0);
    assert_eq!(on.iter().rposition(|b| *b), Some(stop));
}
/// Runs the app with its remote on, for trying the page in a real browser. The port goes into LIVESTEMS_PORT_FILE.
/// LIVESTEMS_VIEW=long shows the page in another language. Write a new code into <that file>.pin to change it while it runs, and remove the port file to end.
#[test]
#[ignore]
fn remote_for_a_browser() {
    let file = std::path::PathBuf::from(std::env::var_os("LIVESTEMS_PORT_FILE").expect("LIVESTEMS_PORT_FILE"));
    let new = std::path::PathBuf::from(format!("{}.pin", file.display()));
    let (_, mut a) = Hand::new(vec2(1366.0, 900.0));
    let t = Instant::now();
    while !a.busy.is_empty() || a.due().is_some() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    a.preview("remote");
    // another language, for one
    std::env::var("LIVESTEMS_VIEW").iter().flat_map(|v| v.split(',')).for_each(|v| a.preview(v));
    let port = a.remote.as_ref().unwrap().port;
    std::fs::write(&file, port.to_string()).unwrap();
    while file.exists() && t.elapsed().as_secs() < 60 {
        a.tick();
        if let Ok(p) = std::fs::read_to_string(&new) {
            std::fs::remove_file(&new).unwrap();
            a.remote = None;
            a.remote = Some(crate::system::remote::Remote::start(p.trim().into(), port).expect("the same address"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
/// Every song of the Playback app that may come along (`ONLY` picks some by title). The beats have to fall on the ticks of
/// the song's own click, and nothing may change over there.
#[test]
#[ignore]
fn playback_songs() {
    let dir = std::path::PathBuf::from(std::env::var("LIVESTEMS_DATA").expect("LIVESTEMS_DATA has to be an empty folder"));
    let home = crate::library::playback::home().expect("Playback's folder");
    let all = |d: &std::path::Path| -> Vec<(std::path::PathBuf, u64, std::time::SystemTime)> {
        let mut l: Vec<_> = std::fs::read_dir(d).unwrap().flatten().flat_map(|e| if e.path().is_dir() { std::fs::read_dir(e.path()).unwrap().flatten().collect() } else { vec![e] }).map(|e| (e.path(), e.metadata().unwrap())).map(|(p, m)| (p, m.len(), m.modified().unwrap())).collect();
        l.sort();
        l
    };
    let wait = |a: &mut App, ok: &dyn Fn(&App) -> bool, what: &str| {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 40, "{what}");
        }
    };
    let was = all(&home.join("Documents/Songs"));
    let mut a = App::new(false, Some(Settings { device: Some("-".into()), keep_copies: false, ..Default::default() }));
    a.make_demo();
    wait(&mut a, &|a| a.set.songs.len() == 3 && a.busy.is_empty(), "practice songs");
    a.open_theirs();
    wait(&mut a, &|a| a.busy.is_empty(), "looked");
    let t = a.theirs.as_mut().unwrap();
    let l = t.list.as_ref().unwrap().as_ref().unwrap().clone();
    let only = std::env::var("ONLY").unwrap_or_default();
    t.on = l.iter().filter(|f| f.title.contains(&only)).map(|f| f.id).collect();
    let n = l.iter().filter(|f| f.why.is_none() && f.title.contains(&only)).count();
    let from = Instant::now();
    a.take_theirs();
    while a.intake.is_none() {
        a.tick();
        std::thread::sleep(Duration::from_millis(20));
        assert!(from.elapsed().as_secs() < 300, "reading");
    }
    println!("{n} songs read in {:.1?}", from.elapsed());
    for d in &a.intake.as_ref().unwrap().drafts {
        assert!(d.stems.iter().all(|s| s.bad.is_none()));
        println!("{}: {:?}", d.title, d.plan.as_ref().unwrap().notes);
    }
    a.take_in();
    wait(&mut a, &|a| a.set.songs.len() == 3 + n && a.busy.is_empty(), "import");
    healthy(&a);
    for s in &a.set.songs[3..] {
        assert!(s.tracks.iter().all(|t| t.path.starts_with(&dir) && t.path.exists()), "copied, though copies are off");
        println!("{} {} {:.2} BPM, {:?}", s.title, key_name(s.key, s.minor), s.bpm, s.sections.iter().map(|x| format!("{} {:.3}", x.abbr(), x.start)).collect::<Vec<_>>());
        println!("   {:?}", s.tracks.iter().map(|t| format!("{}={} b{} {}{}", t.name, t.kind, t.bus, t.vol, if t.mute { " M" } else { "" })).collect::<Vec<_>>());
        let Some(c) = s.tracks.iter().find(|t| t.bus == B_CLICK) else { continue };
        let (x, ch, r) = crate::sound::pcm::decode(&c.path).unwrap();
        let top = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let end = s.sections.iter().map(|x| x.end).fold(0.0, f64::max);
        let (mut seen, mut worst) = (0, 0.0f64);
        for b in s.beats().iter().filter(|b| b.0 < end - 0.1) {
            // the first loud place from a little before the beat
            let i = ((b.0 - 0.03).max(0.0) * r as f64) as usize;
            if let Some(k) = (i..(i + r as usize / 10).min(x.len() / ch)).find(|k| x[k * ch].abs() > top * 0.1) {
                seen += 1;
                worst = worst.max((k as f64 / r as f64 - b.0).abs());
            }
        }
        println!("   {seen} of {} beats have a tick, {:.1} ms away at most", s.beats().iter().filter(|b| b.0 < end - 0.1).count(), worst * 1000.0);
        assert!(seen > 20 && worst < 0.012, "{}", s.title);
    }
    assert!(was == all(&home.join("Documents/Songs")), "nothing changed in Playback's folder");
}
/// How it sounds to go over from each song of a setlist to the hook of another: written into the folder `OUT`, music, click and guide
/// on two channels each, with the moments they should fall on.
#[test]
#[ignore]
fn going_over_by_ear() {
    let out = std::path::PathBuf::from(std::env::var("OUT").expect("OUT is a folder for the recordings"));
    let (_, mut a) = Hand::new(vec2(1366.0, 900.0));
    let t = Instant::now();
    while !a.busy.is_empty() || a.due().is_some() || a.set.songs.is_empty() {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 300, "ready");
    }
    a.st.buses.iter_mut().for_each(|b| *b = BusMix::default());
    let hook = |s: &Song| s.sections.iter().position(|x| x.kind == Kind::Chorus);
    let l: Vec<usize> = (0..a.set.songs.len()).filter(|i| hook(&a.set.songs[*i]).is_some()).collect();
    for i in &l {
        for j in l.iter().filter(|j| *j != i) {
            let (s, to) = (&a.set.songs[*i], &a.set.songs[*j]);
            let k = hook(s).unwrap();
            let (bar, next) = (s.tempos[0].bar_secs(), to.tempos[0].bar_secs());
            // three bars before its first chorus is over
            let from = s.section_start(k + 1) - 3.0 * bar;
            let at = to.section_start(hook(to).unwrap());
            let bars = crate::sound::engine::entry(to, at, a.audio.rate).iter().filter(|l| l.count == Some(0)).count() as f64;
            let (left, count) = (3.0 * bar * s.ratio(), bars * next * to.ratio());
            let (x, rate) = a.bounce_over((*i, from), (*j, Some(at)), false, left + count + 8.0);
            let name = format!("{i}to{j}");
            crate::sound::pcm::write_wav(&out.join(format!("{name}.wav")), &x, 6, rate).unwrap();
            println!("{name} bar {:.4} cut {left:.4} begins {:.4} count {} in {}/{}", bar * s.ratio(), left + count, to.tempos[0].num, to.tempos[0].num, to.tempos[0].den);
        }
    }
}

/// The recorded guide on its own with the click, as the player says it: how it counts in, and how it names what follows, in the meter
/// `METER` at `BPM` quarters a minute. Written to the file `OUT`; it needs no data folder.
#[test]
#[ignore]
fn guide_by_ear() {
    use Kind::*;
    let ask = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n} is missing"));
    let (m, bpm) = (ask("METER"), ask("BPM").parse().unwrap());
    let (num, den) = m.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap();
    let t = Tempo { time: 0.0, bpm, num, den };
    let map = [(Intro, 0), (Verse, 1), (PreChorus, 0), (Chorus, 1), (Verse, 2), (Chorus, 2), (Bridge, 0), (Breakdown, 0), (Interlude, 0), (Ending, 0)];
    let long = t.bar_secs() * 2.0;
    let sections = map.iter().enumerate().map(|(i, (k, n))| Section::new(*k, *n, i as f64 * long, (i + 1) as f64 * long)).collect();
    let (_, mut a) = Hand::new(vec2(1366.0, 900.0));
    a.st.guide_lang = RECORDED.into();
    // nothing leads into a song without music, so it has some that can't be heard
    let (duration, path) = (long * map.len() as f64, data_dir().join(format!("{}-by-ear.wav", std::process::id())));
    crate::sound::pcm::write_wav(&path, &vec![0.0; (duration * 48000.0) as usize], 1, 48000).unwrap();
    let tracks = vec![Track { id: 1, name: "Silence".into(), path: path.clone(), bus: 5, ..Default::default() }];
    let mut s = Song { title: "Guide".into(), duration, bpm, tempos: vec![t], sections, tracks, click: true, voice_guide: true, lead_bars: 2, ..Default::default() };
    // the words are what one listens to
    [&mut s.click_vols, &mut s.click_vols_8].into_iter().flatten().for_each(|v| *v *= 0.4);
    a.set.songs = vec![s];
    a.go_song(0);
    let t = Instant::now();
    while !a.busy.is_empty() || a.due().is_some() || t.elapsed().as_millis() < 500 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs() < 60, "ready");
    }
    let (x, rate) = a.bounce(0);
    crate::sound::pcm::write_wav(std::path::Path::new(&ask("OUT")), &x, 2, rate).unwrap();
    let _ = std::fs::remove_file(path);
}

/// All of the cache goes and stays gone, with the setlist open: LIVESTEMS_DATA=<empty folder>, as it is the folder that is emptied.
#[test]
#[ignore]
fn clearing_everything_gives_the_room_back() {
    let dir = crate::sound::cache::dir();
    let size = || std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>();
    assert_eq!(size(), 0, "a folder of its own");
    let mut a = App::new(false, Some(Settings { device: Some("-".into()), ..Default::default() }));
    let wait = |a: &mut App, ok: &dyn Fn(&App) -> bool, what: &str| {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 40, "{what}");
        }
    };
    let ready = |a: &App| a.set.songs.len() == 3 && a.busy.is_empty() && a.due().is_none();
    a.make_demo();
    wait(&mut a, &ready, "practice songs");
    let full = size();
    assert!(full > 1_000_000, "{full}");
    a.confirmed(crate::app::Confirm::ClearCache);
    wait(&mut a, &|_| size() == 0, "all of it goes");
    let t = Instant::now();
    while t.elapsed().as_secs() < 3 {
        a.tick();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(size(), 0, "and it doesn't come back by itself, {:?} later", t.elapsed());
    }
    // whoever wants to play gets everything again, and nothing starts before that
    a.act(Action::PlayPause);
    wait(&mut a, &ready, "made again");
    assert!(!a.playing() && size() == full, "{} of {full}", size());
    a.act(Action::PlayPause);
    wait(&mut a, &|a| a.playing(), "plays");
}
