//! The room the prepared copies take on the disk, and giving it back.
use super::*;
use crate::sound::cache::{self, Kept};

impl App {
    /// Has the cache measured while its page is on screen, and once in a while again, as copies come and go.
    pub fn watch_cache(&mut self) {
        let due = self.kept.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2) && !self.live_now());
        if due && !self.busy.contains(&"clearing") {
            self.cache_job("cache", |_, _| None);
        }
    }
    /// Lets go of the copies no setlist needs, because the person said so.
    pub fn clear_spare(&mut self) {
        self.cache_job("clearing", |dir, needed| Some(cache::sweep(dir, needed, cache::FRESH)));
    }
    /// Measures the cache, after `clear` has taken from it what it says it did.
    fn cache_job(&mut self, name: &'static str, clear: fn(&Path, &HashSet<PathBuf>) -> Option<u64>) {
        if self.busy.contains(&name) {
            return;
        }
        self.kept.1 = Some(Instant::now());
        self.busy.push(name);
        let (set, rate) = (self.set.clone(), self.audio.rate);
        self.work(name, 0, move || {
            let (dir, (songs, bad)) = (cache::dir(), cache::all_songs(&data_dir().join("setlists"), set));
            let (needed, lost) = cache::needed(&dir, &songs, rate);
            let freed = clear(&dir, &needed);
            Done::Cache(Kept { unknown: lost + bad, ..cache::look(&dir, &needed) }, freed)
        });
    }
    pub(super) fn got_cache(&mut self, k: Kept, freed: Option<u64>) {
        self.free(if freed.is_some() { "clearing" } else { "cache" });
        self.kept.0 = Some(k);
        if let Some(n) = freed {
            let n = crate::screen::intake::size(n);
            let m = self.tell(msg!("ล้างแคชแล้ว ได้พื้นที่คืน {size}", "Cache cleared: {size} freed", size = n));
            self.say(m);
        }
    }
    /// Lets go of every copy, also those of the songs that are up. These aren't made again before somebody gets ready to play:
    /// made at once they would take the same room again, and the person cleared it for a reason.
    /// Closes the app and deletes what it keeps, so that it opens as it did the first time.
    pub(super) fn reset_app(&mut self) {
        // the question may have been open while a pedal started a song
        if self.live_now() {
            let m = self.t("หยุดเพลงก่อน จึงจะรีเซ็ตแอปได้", "Stop the music to reset the app");
            return self.say(m);
        }
        if !self.quiet {
            if let Err(e) = ask_reset(&data_dir()) {
                return self.say(e.to_string());
            }
        }
        (self.resetting, self.quit_ok) = (true, true);
    }
    pub(super) fn clear_cache(&mut self) {
        // the question may have been open while a pedal started a song
        if self.live_now() {
            let m = self.t("หยุดเพลงก่อน จึงจะล้างแคชได้", "Stop the music to clear the cache");
            return self.say(m);
        }
        // the pictures of the songs come from the copies too, and they stay
        (0..self.set.songs.len()).for_each(|i| drop(self.wave(i)));
        self.cleared = Some(self.set.songs.iter().flat_map(|s| self.wants(s)).collect::<HashSet<_>>()).filter(|l| !l.is_empty()).map(Arc::new);
        self.pcms.clear();
        if !self.quiet {
            self.cache_job("clearing", |dir, _| Some(cache::empty(dir)));
        }
    }
    /// Has nobody needed the songs since everything was cleared? Going on stage, the check before it and the tour are for playing,
    /// and so is a copy that wasn't wanted then: a song was added or changed, or another sound device is there.
    pub(super) fn resting(&mut self) -> bool {
        let Some(was) = &self.cleared else { return false };
        if self.stage || self.check_win || self.tour.is_some() || self.set.songs.iter().any(|s| self.wants(s).iter().any(|w| !was.contains(w))) {
            self.cleared = None;
        }
        self.cleared.is_some()
    }
    /// A copy that was still being made when everything was cleared goes too.
    pub(super) fn too_late(&mut self, w: Want, p: Arc<Pcm>) {
        drop(p);
        if !self.quiet {
            std::thread::spawn(move || cache::file(&cache::dir(), &w).and_then(std::fs::remove_file));
        }
    }
    /// Once after each start, when all songs are ready and nothing plays: copies nobody needed for a month go.
    pub(super) fn sweep_once(&mut self) {
        let wait = self.quiet || self.swept || self.stage || self.live_now() || !self.loading.is_empty() || !self.busy.is_empty();
        if wait || self.due().is_some() {
            return;
        }
        self.swept = true;
        let (set, rate) = (self.set.clone(), self.audio.rate);
        // nobody waits for it, and nobody has to hear of it
        std::thread::spawn(move || {
            let dir = cache::dir();
            let songs = cache::all_songs(&data_dir().join("setlists"), set).0;
            cache::sweep(&dir, &cache::needed(&dir, &songs, rate).0, cache::STALE)
        });
    }
}
