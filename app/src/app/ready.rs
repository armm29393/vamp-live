//! Whether everything a song is played from has been made. Nothing starts before that.
use super::*;

/// What is still being prepared.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Due {
    /// songs of the setlist with files to go; none of them when it is only the guide voice or the pads
    pub songs: usize,
    /// how much of it all is done, from 0 to 1
    pub part: f32,
}

impl App {
    /// Has a song all its files? One that won't open counts as done: it would hold the show up for ever.
    pub fn prepared(&self, s: &Song) -> bool {
        let l = self.load_state(s);
        l.0 >= l.1
    }
    /// Sounds that are still being made, for whichever song of the setlist.
    pub fn due(&self) -> Option<Due> {
        let (mut songs, mut have, mut of) = (0, 0, 0);
        for s in &self.set.songs {
            let l = self.load_state(s);
            (songs, have, of) = (songs + (l.0 < l.1) as usize, have + l.0, of + l.1);
        }
        let pads: HashSet<_> = self.set.songs.iter().take(PADS_AHEAD).map(|s| self.pad_id(s)).collect();
        let made = pads.iter().filter(|id| self.pads.contains_key(id) || self.pads_lost.contains(id)).count();
        let guide = self.busy.contains(&"voices");
        (songs > 0 || made < pads.len() || guide).then(|| Due { songs, part: (have + made) as f32 / (of + pads.len() + guide as usize).max(1) as f32 })
    }
    pub fn due_text(&self, d: Due) -> String {
        match d.songs {
            n if self.cleared.is_some() => self.tell(msg!("ล้างแคชไปแล้ว กดเล่นเพื่อเตรียมเสียงใหม่ {n} เพลง", "The cache was cleared. Press play to get {n} song ready again" | "The cache was cleared. Press play to get {n} songs ready again"; n)),
            0 => self.t("กำลังเตรียมเสียงไกด์และแพด รอสักครู่จึงจะเล่นได้", "The guide and the pads are still getting ready. Playing has to wait for them").into(),
            n => self.tell(msg!("ยังเตรียมเสียงไม่เสร็จ เหลืออีก {n} เพลง ต้องรอให้ครบก่อนจึงจะเล่นได้", "Still getting ready: {n} song to go. Playing has to wait for it" | "Still getting ready: {n} songs to go. Playing has to wait for all of them"; n)),
        }
    }
    /// What a song that isn't ready says of itself.
    pub fn wait_text(&self) -> &'static str {
        if self.cleared.is_some() { self.t("ยังไม่ได้เตรียมเสียง", "Not ready yet") } else { self.t("กำลังเตรียมเสียง…", "Getting ready…") }
    }
    /// Says why nothing can start yet. Every way to start a song by hand asks this first.
    pub(super) fn hold(&mut self) -> bool {
        let Some(d) = self.due() else { return false };
        let m = match self.cleared.take() {
            // now they are needed
            Some(_) => self.tell(msg!("ล้างแคชไปแล้ว กำลังเตรียมเสียงใหม่ {n} เพลง ครบแล้วกดเล่นอีกที", "The cache was cleared, so {n} song is getting ready again. Then press play once more" | "The cache was cleared, so {n} songs are getting ready again. Then press play once more"; n = d.songs)),
            None => self.due_text(d),
        };
        self.say(m);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(a: &mut App, what: &str, ok: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(3));
            assert!(t.elapsed().as_secs() < 40, "{what}: song {}, at {}", a.cur, a.now());
        }
    }
    fn ready() -> App {
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), lang: Lang::Th, ..Default::default() }));
        until(&mut a, "ready", |a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
        a
    }
    /// Puts a song back to where one of its files is still being made. It comes with what the player would get.
    fn unready(a: &mut App, i: usize) -> Done {
        let w = a.wants(&a.set.songs[i]).swap_remove(0);
        let p = a.pcms.remove(&w).unwrap();
        a.loading.insert(w.clone());
        Done::Pcm(w, Ok(p))
    }
    fn a_while(a: &mut App) {
        for _ in 0..30 {
            a.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn nothing_starts_while_any_song_is_being_prepared() {
        let mut a = ready();
        let (one, two) = (unready(&mut a, 1), unready(&mut a, 2));
        assert_eq!((a.due().unwrap().songs, a.prepared(&a.set.songs[0])), (2, true), "the song itself is ready, two others aren't");
        for left in [2, 1] {
            a.toast = None;
            a.act(Action::PlayPause);
            a_while(&mut a);
            assert!(!a.playing() && a.toast.as_ref().is_some_and(|t| crate::screen::thai::plain(&t.0).contains(&format!("อีก {left} เพลง"))), "{:?}", a.toast);
            if left == 2 {
                a.done(again(&one));
            }
        }
        // a file that won't open is done with, and so is a pad that couldn't be made
        let Done::Pcm(w, Ok(p)) = two else { unreachable!() };
        a.done(Done::Pcm(w.clone(), Err(Msg::raw("gone"))));
        let id = a.pad_id(&a.set.songs[0]);
        let pad = a.pads.remove(&id);
        assert!(a.due().is_some_and(|d| d.songs == 0 && d.part < 1.0));
        a.act(Action::PlayPause);
        a_while(&mut a);
        assert!(!a.playing(), "the pads are waited for too");
        a.done(Done::Pad(id.0, id.1, id.2, None));
        assert!(a.due().is_none());
        a.done(Done::Pad(id.0, id.1, id.2, pad));
        (a.failed.clear(), a.pcms.insert(w, p));
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        // going over to another song by hand would start that one. The one that was picked goes on waiting
        let back = unready(&mut a, 2);
        a.pick_song(1);
        a.act(Action::Select);
        a_while(&mut a);
        assert!(a.playing() && a.cur == 0 && a.pending == Some(1));
        a.done(back);
        a.act(Action::Select);
        until(&mut a, "the next song", |a| a.playing() && a.cur == 1 && a.now() > 0.0);
        // stopping always works
        let _back = unready(&mut a, 2);
        a.act(Action::PlayPause);
        until(&mut a, "stopped", |a| !a.playing());
    }
    fn again(d: &Done) -> Done {
        let Done::Pcm(w, Ok(p)) = d else { unreachable!() };
        Done::Pcm(w.clone(), Ok(p.clone()))
    }
    /// Nothing is made again at once, or clearing would free no room. Each of these is for playing, and needs them.
    #[test]
    fn cleared_songs_rest_until_somebody_gets_ready_to_play() {
        let mut a = ready();
        let ways: [(&str, fn(&mut App)); 7] = [
            ("play", |a| a.act(Action::PlayPause)),
            ("the check before a show", |a| a.check_win = true),
            ("the stage", |a| a.go_on_stage()),
            ("the tour", |a| a.start_tour()),
            ("another tempo", |a| a.set.songs[1].bpm += 3.0),
            ("another setlist", |a| a.open_list(Setlist { id: new_id(), ..a.set.clone() })),
            ("the key in the settings", |a| a.cleared = None),
        ];
        for (what, need) in ways {
            let waves: Vec<_> = (0..3).map(|i| a.wave(i).0).collect();
            a.confirmed(Confirm::ClearCache);
            a_while(&mut a);
            assert!(a.cleared.is_some() && a.pcms.is_empty() && a.loading.is_empty(), "they rest");
            assert_eq!(a.due().unwrap().songs, a.set.songs.len(), "none of them can play");
            assert!((0..3).all(|i| a.wave(i).0 == waves[i] && !waves[i].is_empty()), "their pictures stay");
            // so do a volume, and a song that goes
            a.set.songs[0].tracks[0].vol = 0.5;
            let s = a.set.songs.pop().unwrap();
            a_while(&mut a);
            a.set.songs.push(s);
            a_while(&mut a);
            assert!(a.cleared.is_some() && a.loading.is_empty(), "{what}: not yet");
            need(&mut a);
            until(&mut a, what, |a| a.due().is_none() && a.pcms.len() > 3);
            assert!(!a.playing() && a.cleared.is_none(), "{what}: nothing starts by itself");
            (a.check_win, a.stage, a.tour) = (false, false, None);
        }
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        // the question was open while a pedal started the song
        a.toast = None;
        a.confirmed(Confirm::ClearCache);
        assert!(a.cleared.is_none() && !a.pcms.is_empty() && a.toast.is_some(), "never under a song that plays");
    }
    #[test]
    fn a_copy_that_comes_after_the_clearing_is_not_kept() {
        let mut a = ready();
        let late = unready(&mut a, 1);
        a.confirmed(Confirm::ClearCache);
        a.done(late);
        a_while(&mut a);
        assert!(a.pcms.is_empty() && a.loading.is_empty() && a.cleared.is_some());
        // without songs there is nothing to wait for
        let mut a = ready();
        a.set.songs.clear();
        a.confirmed(Confirm::ClearCache);
        assert!(a.cleared.is_none());
    }
    #[test]
    fn tapping_the_tempo_starts_nothing_either() {
        let mut a = ready();
        let click = Song { id: new_id(), click: true, tracks: vec![], ..a.set.songs[0].clone() };
        a.set.songs.insert(0, click);
        until(&mut a, "ready", |a| a.due().is_none() && a.busy.is_empty());
        let back = unready(&mut a, 2);
        let four = |a: &mut App| {
            a.taps.clear();
            for _ in 0..a.set.songs[0].tempos[0].num {
                a.tap();
                std::thread::sleep(Duration::from_millis(250));
            }
        };
        four(&mut a);
        a_while(&mut a);
        assert!(!a.playing() && a.toast.is_some());
        a.done(back);
        four(&mut a);
        until(&mut a, "tapped in", |a| a.playing());
    }
    #[test]
    fn the_music_never_runs_into_a_song_that_isnt_ready() {
        let mut a = ready();
        a.set.songs.iter_mut().for_each(|s| s.transition = Transition::AutoLink);
        let near_the_end = |a: &mut App| {
            a.tick();
            let t = a.song().unwrap().map_len() - 1.0;
            a.seek(t);
            a.act(Action::PlayPause);
            until(a, "plays", |a| a.playing());
        };
        // another song that isn't ready doesn't stop a show that is running
        near_the_end(&mut a);
        let last = unready(&mut a, 2);
        until(&mut a, "on to the second song", |a| a.cur == 1);
        assert!(a.playing());
        // but this one is the next, so the music ends before it
        a.toast = None;
        let t = a.song().unwrap().map_len() - 0.5;
        a.seek(t);
        until(&mut a, "ended", |a| a.cur == 2);
        a_while(&mut a);
        assert!(!a.playing() && a.toast.is_some());
        a.done(last);
        a_while(&mut a);
        assert!(!a.playing(), "it doesn't start by itself later either");
        a.act(Action::PlayPause);
        until(&mut a, "asked for", |a| a.playing() && a.cur == 2);
    }
    #[test]
    fn a_song_that_takes_the_place_of_the_one_playing_has_to_be_ready() {
        let mut a = ready();
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        let _next = unready(&mut a, 1);
        a.confirmed(Confirm::RemoveSong(a.set.songs[0].id));
        a_while(&mut a);
        assert!(!a.playing() && a.due().is_some_and(|d| d.songs == 1));
        // another setlist, with everything ready, stops what plays and waits to be started
        let mut a = ready();
        a.act(Action::PlayPause);
        until(&mut a, "plays", |a| a.playing());
        let mut other = a.set.clone();
        (other.id, other.songs) = (new_id(), other.songs.into_iter().rev().map(|s| Song { id: new_id(), ..s }).collect());
        a.open_list(other);
        a_while(&mut a);
        assert!(!a.playing() && a.due().is_none());
    }
    #[test]
    fn on_stage_the_metronome_is_not_given_up_for_a_song_that_cant_start() {
        let mut a = ready();
        a.go_on_stage();
        a.act(Action::Metronome);
        until(&mut a, "the metronome", |a| a.metro_on());
        let back = unready(&mut a, 1);
        a.toast = None;
        a.act(Action::PlayPause);
        a_while(&mut a);
        assert!(a.metro_on() && !a.playing() && a.asked_again().is_none() && a.toast.is_some());
        a.done(back);
        a.act(Action::PlayPause);
        assert_eq!(a.asked_again(), Some(Action::PlayPause));
    }
}
