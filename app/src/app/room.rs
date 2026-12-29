//! The room the prepared copies take on the disk, and giving it back.
use super::*;
use crate::sound::cache::{self, Kept};

impl App {
    /// Has the cache measured while its page is on screen, and once in a while again, as copies come and go.
    pub fn watch_cache(&mut self) {
        let due = self.kept.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2) && !self.live_now());
        if due && !self.busy.contains(&"cache") {
            self.cache_job(None);
        }
    }
    /// Lets go of the copies no setlist needs, because the person said so.
    pub fn clear_spare(&mut self) {
        if !self.busy.contains(&"cache") {
            self.cache_job(Some(cache::FRESH));
        }
    }
    fn cache_job(&mut self, clear: Option<Duration>) {
        self.kept.1 = Some(Instant::now());
        self.busy.push("cache");
        let (set, rate) = (self.set.clone(), self.audio.rate);
        self.work("cache", 0, move || {
            let (dir, (songs, bad)) = (cache::dir(), cache::all_songs(&data_dir().join("setlists"), set));
            let (needed, lost) = cache::needed(&dir, &songs, rate);
            let freed = clear.map(|rest| cache::sweep(&dir, &needed, rest));
            Done::Cache(Kept { unknown: lost + bad, ..cache::look(&dir, &needed) }, freed)
        });
    }
    pub(super) fn got_cache(&mut self, k: Kept, freed: Option<u64>) {
        self.free("cache");
        self.kept.0 = Some(k);
        if let Some(n) = freed {
            let n = crate::screen::intake::size(n);
            let m = self.tell(msg!("ล้างแคชแล้ว ได้พื้นที่คืน {size}", "Cache cleared: {size} freed", size = n));
            self.say(m);
        }
    }
    /// Lets go of every copy, also those of the songs that are up: they are made again at once.
    pub(super) fn clear_cache(&mut self) {
        // Windows won't delete a file that is still in use
        self.pcms.clear();
        cache::sweep(&cache::dir(), &HashSet::new(), Duration::ZERO);
        self.waves.clear();
        self.kept.1 = None;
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
