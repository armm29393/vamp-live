//! Setlists and settings on the disk, and undo.
use super::files::open_shared;
use super::*;
use crate::screen::thai::plain;
use crate::screen::theme::THEMES;

pub(super) fn tidy(mut s: Settings) -> Settings {
    s.buses.resize(NBUS, BusMix::default());
    s.routes.resize(NBUS, Route { ch: 0, stereo: true });
    s.midi_buses.resize(MIDI_BUSES.len(), (String::new(), 0, true));
    for i in s.bus_names.len()..NBUS {
        s.bus_names.push(BUSES[i].0.into());
    }
    if s.sounds == 0 {
        // the recorded click and guide take over once; later choices are kept
        (s.sounds, s.click_sound, s.guide_lang) = (1, CLASSIC, RECORDED.into());
    }
    if s.keys == 0 {
        // the metronome gets its key once, unless the person uses that one already
        s.keys = 1;
        if !s.key_map.iter().any(|m| m.0 == "M" || m.1 == Action::Metronome) {
            s.key_map.push(("M".into(), Action::Metronome));
        }
    }
    s.skin = s.skin.min(crate::screen::ui::SKINS.len() - 1);
    let light = |k: usize| THEMES.get(k).map(|t| t.light());
    if light(s.theme) == Some(true) {
        // there was one theme, before there was one for dark and one for light
        (s.theme_light, s.theme, s.tone) = (s.theme, 0, Tone::Light);
    }
    s.theme = Some(s.theme).filter(|k| light(*k) == Some(false)).unwrap_or(0);
    s.theme_light = Some(s.theme_light).filter(|k| light(*k) == Some(true)).unwrap_or(Settings::default().theme_light);
    s.icon = s.icon.min(crate::system::icon::ICONS.len() - 1);
    s.swipe_speed = s.swipe_speed.min(SWIPES.len() - 1);
    s.metro.tidy();
    s.metros.iter_mut().for_each(|m| m.1.tidy());
    s.wave_size = s.wave_size.min(2);
    if !s.wave_zoom.is_finite() || s.wave_zoom <= 0.0 {
        // small, medium and large were how close it was before they were how tall: what was on screen stays as wide
        s.wave_zoom = [14.0, 32.0, 72.0][s.wave_size as usize] / 32.0;
    }
    s.wave_zoom = s.wave_zoom.clamp(crate::screen::ui::ZOOM.0, crate::screen::ui::ZOOM.1);
    s.click_sound = s.click_sound.min(CLICK_SOUNDS.len() - 1);
    // the metronome begins with the sound it had, and goes its own way from there
    s.metro_sound = Some(s.metro_sound.filter(|k| *k < CLICK_SOUNDS.len()).unwrap_or(s.click_sound));
    s.click_gain = if s.click_gain.is_finite() { s.click_gain.clamp(0.0, CLICK_GAIN) } else { 0.0 };
    s.pad_sound = s.pad_sound.min(PAD_SOUNDS.len() - 1);
    s
}
/// How long to wait before saving is tried again.
const SAVE_AGAIN: Duration = Duration::from_secs(5);
/// Writes what changed. Only what really reached the disk counts as saved.
fn store<T: Clone>(now: &T, saved: &mut T, write: impl FnOnce(&T) -> std::io::Result<()>) -> std::io::Result<()> {
    write(now)?;
    *saved = now.clone();
    Ok(())
}
/// The saved settings, or what a new computer begins with, in its own language. A file that can't be read is put aside, since
/// the next change would write over it; its new name comes back too. Quiet mode leaves it, and is the same on every computer.
pub(super) fn saved_settings(path: &Path, quiet: bool) -> (Settings, Option<String>) {
    let new = || Settings { lang: if quiet { Lang::En } else { Lang::of_computer() }, ..Default::default() };
    match read_json(path) {
        Ok(s) => (s.map_or_else(new, tidy), None),
        Err(_) if quiet => (new(), None),
        Err(_) => {
            let name = |n: usize| if n < 2 { "settings (damaged).json".to_string() } else { format!("settings (damaged {n}).json") };
            let free = (1..).map(name).find(|n| !path.with_file_name(n).exists());
            (new(), free.filter(|n| std::fs::rename(path, path.with_file_name(n)).is_ok()))
        }
    }
}
/// The setlist that was open last: none on a new computer, an error when it can't be read.
pub(super) fn last_list() -> std::io::Result<Option<Setlist>> {
    let Some(id) = read_json::<u64>(&data_dir().join("last.json"))? else { return Ok(None) };
    let mut l: Option<Setlist> = read_json(&App::list_path(id))?;
    l.iter_mut().flat_map(|l| &mut l.songs).for_each(Song::mend_bare);
    Ok(l)
}

impl App {
    pub fn list_path(id: u64) -> PathBuf {
        data_dir().join("setlists").join(format!("{id}.json"))
    }
    pub fn refresh_lists(&mut self) {
        self.autosave(true);
        let (mut l, mut bad) = (vec![], 0);
        for p in std::fs::read_dir(data_dir().join("setlists")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            match read_json::<Setlist>(&p) {
                Ok(Some(s)) => l.push((p, s.title, s.date, s.songs.len())),
                Ok(None) => {}
                Err(_) => bad += 1,
            }
        }
        self.bad_lists = bad;
        // the latest day first; whatever isn't one comes after them
        l.sort_by(|a, b| (day::day(&b.2), &b.2).cmp(&(day::day(&a.2), &a.2)).then(a.1.cmp(&b.1)));
        self.lists = l;
    }
    /// What there is to begin with: no songs, and a name that says so in the language in use.
    pub fn blank_list(&self) -> Setlist {
        Setlist { id: new_id(), title: plain(self.t("เซ็ตลิสต์ใหม่", "New setlist")), ..Default::default() }
    }
    /// Is the open setlist still like that? The language may have been another one when it was made.
    pub fn is_blank(&self) -> bool {
        let s = &self.set;
        s.songs.is_empty() && s.date.is_empty() && s.notes.is_empty() && self.langs.iter().any(|l| s.title == plain(l.t("เซ็ตลิสต์ใหม่", "New setlist")))
    }
    /// Calls it by its name in the language that was chosen just now. That is no step to undo.
    pub fn name_blank(&mut self) {
        if self.is_blank() {
            self.set.title = self.blank_list().title;
            self.last_seen = Arc::new(self.set.clone());
        }
    }
    /// Opens another setlist, after asking when the open one can't be saved.
    pub fn open_list(&mut self, s: Setlist) {
        self.autosave(true);
        if self.save_failed.is_some() && self.set != self.saved {
            let m = self.t("เซ็ตลิสต์ที่เปิดอยู่ยังบันทึกไม่ได้ ถ้าเปิดเซ็ตอื่น สิ่งที่เพิ่งแก้จะหาย เปิดเลยไหม?", "The open setlist couldn't be saved. Opening another one loses your latest changes. Open it anyway?");
            self.confirm = Some((m.into(), Confirm::OpenList(Box::new(s))));
            return;
        }
        self.switch_list(s);
    }
    pub(super) fn switch_list(&mut self, mut s: Setlist) {
        s.songs.iter_mut().for_each(Song::mend_bare);
        self.audio.send(Cmd::Stop);
        self.set = s;
        self.cleared = None;
        self.saved = Setlist::default();
        self.last_seen = Arc::new(self.set.clone());
        self.undo.clear();
        self.redo.clear();
        self.cur = 0;
        self.slot = None;
        self.pending = None;
        self.taken.clear();
        self.song_win = None;
        self.new_list.take_if(|n| n.set.id == self.set.id);
        self.sel_sec = None;
        self.sel_auto = None;
        self.sel_midi = None;
        self.sel_voice = None;
        self.autosave(true);
    }
    pub fn open_shared_file(&mut self, p: &Path) {
        self.done(Done::Opened(open_shared(p)));
    }
    pub fn autosave(&mut self, now: bool) {
        if self.quiet || self.resetting {
            return;
        }
        if now || (!self.playing() && self.changed.elapsed() >= Duration::from_secs(1)) {
            self.st.wave_zoom = self.zoom;
        }
        if self.set == self.saved && self.st == self.saved_st {
            self.save_failed = None;
            return;
        }
        if !now && (self.changed.elapsed() < Duration::from_secs(1) || self.save_failed.is_some_and(|t| t.elapsed() < SAVE_AGAIN)) {
            return;
        }
        self.changed = Instant::now();
        let mut r = Ok(());
        if self.set != self.saved && self.set.id != 0 {
            r = store(&self.set, &mut self.saved, |s| {
                save_json(&Self::list_path(s.id), s)?;
                save_json(&data_dir().join("last.json"), &s.id)
            });
        }
        if self.st != self.saved_st {
            r = r.and(store(&self.st, &mut self.saved_st, |s| save_json(&data_dir().join("settings.json"), s)));
        }
        // said once, not at every new try
        match (r, self.save_failed.is_some()) {
            (Err(e), before) => {
                self.save_failed = Some(Instant::now());
                if !before {
                    self.say(self.tell(msg!("บันทึกไม่สำเร็จ แอปจะลองใหม่เรื่อย ๆ: {why}", "Couldn't save. The app keeps trying: {why}", why = e)));
                }
            }
            (Ok(()), true) => {
                self.save_failed = None;
                let m = self.t("บันทึกได้แล้ว", "Saved now");
                self.say(m);
            }
            _ => {}
        }
    }
    /// Would closing now lose something that couldn't be saved?
    pub fn unsaved(&self) -> bool {
        self.save_failed.is_some() && (self.set != self.saved || self.st != self.saved_st)
    }
    /// One undo step per change, with a dragged fader counting as one.
    pub(super) fn history(&mut self) {
        if self.set != *self.last_seen {
            if self.changed.elapsed() > Duration::from_millis(700) || self.undo.is_empty() {
                self.undo.push(Setlist::clone(&self.last_seen));
                self.redo.clear();
                if self.undo.len() > 60 {
                    self.undo.remove(0);
                }
            }
            self.changed = Instant::now();
            self.last_seen = Arc::new(self.set.clone());
        }
    }
    /// Makes the change that comes next an undo step of its own, however quickly it follows the last one.
    pub fn new_step(&mut self) {
        self.history();
        self.changed = self.changed.checked_sub(Duration::from_secs(1)).unwrap_or(self.changed);
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn undo(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(s) = from.pop() {
            let id = self.set.songs.get(self.cur).map(|s| s.id);
            to.push(std::mem::replace(&mut self.set, s));
            self.last_seen = Arc::new(self.set.clone());
            if let Some(i) = id.and_then(|id| self.set.songs.iter().position(|s| s.id == id)) {
                self.cur = i;
            }
            self.settle();
        }
    }
    /// The list of songs changed: what points into it has to stay inside.
    pub(super) fn settle(&mut self) {
        let n = self.set.songs.len();
        self.cur = self.cur.min(n.saturating_sub(1));
        self.pending = self.pending.filter(|p| *p < n && *p != self.cur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_reached_the_disk_counts_as_saved() {
        let d = std::env::temp_dir().join(format!("livestems-store-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.json");
        let mut saved = 1;
        // a folder in the way of the side file, as good as a full disk
        std::fs::create_dir(d.join("a.tmp")).unwrap();
        assert!(store(&2, &mut saved, |v| save_json(&p, v)).is_err());
        assert_eq!(saved, 1);
        std::fs::remove_dir(d.join("a.tmp")).unwrap();
        store(&2, &mut saved, |v| save_json(&p, v)).unwrap();
        assert_eq!((saved, read_json::<i32>(&p).unwrap()), (2, Some(2)));
    }
    #[test]
    fn damaged_settings_are_put_aside() {
        let d = std::env::temp_dir().join(format!("livestems-settings-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("settings.json");
        let new = || Settings { lang: Lang::of_computer(), ..Default::default() };
        assert_eq!(saved_settings(&p, false), (new(), None), "a new computer has none, and that is fine");
        assert_eq!(saved_settings(&p, true), (Settings::default(), None), "a picture is the same on every computer");
        for name in ["settings (damaged).json", "settings (damaged 2).json"] {
            std::fs::write(&p, format!("{{ half of {name}")).unwrap();
            assert_eq!(saved_settings(&p, true), (Settings::default(), None));
            assert!(p.exists(), "taking a picture changes nothing");
            assert_eq!(saved_settings(&p, false), (new(), Some(name.into())));
            assert!(!p.exists() && std::fs::read_to_string(d.join(name)).unwrap().ends_with(name));
        }
        let st = tidy(Settings { auto_pan: true, ..Default::default() });
        save_json(&p, &st).unwrap();
        assert_eq!(saved_settings(&p, false), (st, None));
    }
    /// Whoever has used the app before finds it as they left it: only a new computer begins with English, the newest skin and the tone of
    /// the computer, and only there is anybody asked about it.
    #[test]
    fn an_update_leaves_the_screen_as_it_was() {
        let new = tidy(Settings::default());
        assert_eq!((new.lang, new.skin, new.tone, new.greeted, new.swipe), (Lang::En, 2, Tone::Auto, false, true));
        assert_eq!((new.click_sound, new.metro_sound), (METRONOME, Some(METRONOME)));
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let o = v.as_object_mut().unwrap();
        for k in ["lang", "skin", "tone", "theme", "theme_light", "greeted", "swipe", "click_sound", "metro_sound"] {
            o.remove(k).unwrap();
        }
        let old = |l: &[(&str, serde_json::Value)]| {
            let mut v = v.clone();
            l.iter().for_each(|(k, x)| drop(v.as_object_mut().unwrap().insert(k.to_string(), x.clone())));
            tidy(serde_json::from_value(v).unwrap())
        };
        let s = old(&[]);
        assert_eq!((s.lang, s.skin, s.tone, s.theme, s.greeted, s.swipe), (Lang::Th, 0, Tone::Dark, 0, true, false), "from before there was anything to choose");
        assert_eq!((s.click_sound, s.metro_sound), (CLASSIC, Some(CLASSIC)));
        let s = old(&[("lang", "En".into()), ("skin", 1.into()), ("theme", 3.into())]);
        assert_eq!((s.lang, s.skin, s.tone, s.theme, s.greeted), (Lang::En, 1, Tone::Dark, 3, true));
        // the one theme there was may have been a light one
        for k in [5, 9] {
            let s = old(&[("theme", k.into())]);
            assert_eq!((s.tone, s.theme, s.theme_light), (Tone::Light, 0, k));
            assert_eq!(tidy(s.clone()), s, "and stays that way");
        }
        // numbers from a later version
        let s = tidy(Settings { theme: 99, theme_light: 99, skin: 99, ..Default::default() });
        assert_eq!((s.theme, s.theme_light, s.skin), (0, 5, 2));
        let s = tidy(Settings { theme_light: 3, ..Default::default() });
        assert_eq!(s.theme_light, 5, "a dark one is none for the light");
    }
    /// Settings saved before there was a metronome: they get its key, unless M already does something else.
    #[test]
    fn the_metronome_gets_a_key_once() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let o = v.as_object_mut().unwrap();
        (o.remove("keys"), o.remove("metro"));
        let old = |map: Vec<(&str, Action)>| {
            let mut s: Settings = serde_json::from_value(v.clone()).unwrap();
            s.key_map = map.into_iter().map(|m| (m.0.to_string(), m.1)).collect();
            tidy(s)
        };
        let key = |s: &Settings, a: Action| s.key_map.iter().filter(|m| m.1 == a).map(|m| m.0.clone()).collect::<Vec<_>>();
        let s = old(vec![("Space", Action::PlayPause)]);
        assert_eq!((key(&s, Action::Metronome), key(&s, Action::PlayPause), s.metro), (vec!["M".into()], vec!["Space".into()], Metro::default()));
        let s = old(vec![("M", Action::Pad)]);
        assert_eq!((key(&s, Action::Metronome), key(&s, Action::Pad)), (vec![], vec!["M".into()]));
        // taken away by the person, it stays away
        let mut s = old(vec![]);
        s.key_map.clear();
        assert!(tidy(s).key_map.is_empty());
        // numbers nobody can play
        let s = tidy(Settings { metro: Metro { bpm: f64::NAN, num: 0, den: 3, split: 9, beats: [9; 12], vol: 7.0 }, ..Default::default() });
        assert_eq!(s.metro, Metro { split: 4, ..Default::default() });
    }
}
