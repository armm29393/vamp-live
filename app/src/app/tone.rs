//! Dark or light: as the computer is, or as the person chose.
use super::*;
use crate::screen::theme::THEMES;

impl App {
    pub fn is_dark(&self) -> bool {
        match self.st.tone {
            Tone::Auto => self.dark,
            t => t == Tone::Dark,
        }
    }
    /// The theme in use: the one for dark or the one for light.
    pub fn worn(&self) -> usize {
        if self.is_dark() { self.st.theme } else { self.st.theme_light }
    }
    /// Told again and again what the computer is. Many turn dark by themselves in the evening, and a screen that changes in the
    /// middle of a song is the last thing a band needs: that waits until nothing plays and the stage is left.
    pub fn follow(&mut self, dark: bool) {
        if !self.live_now() && !self.stage {
            self.dark = dark;
        }
    }
    /// Keeps a theme as the one for its own tone.
    pub fn pick_theme(&mut self, k: usize) {
        match THEMES.get(k).map(|t| t.light()) {
            Some(true) => self.st.theme_light = k,
            Some(false) => self.st.theme = k,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(st: Settings) -> App {
        App::new(true, Some(Settings { device: Some("-".into()), ..st }))
    }
    #[test]
    fn it_is_as_dark_as_the_computer_until_told_otherwise() {
        let mut a = app(Settings::default());
        assert_eq!((a.st.tone, a.worn()), (Tone::Auto, a.st.theme), "dark until somebody says what the computer is");
        for dark in [false, true, false] {
            a.follow(dark);
            assert_eq!((a.is_dark(), THEMES[a.worn()].light()), (dark, !dark));
        }
        for (tone, dark) in [(Tone::Dark, true), (Tone::Light, false)] {
            a.st.tone = tone;
            for computer in [true, false] {
                a.follow(computer);
                assert_eq!((a.is_dark(), THEMES[a.worn()].light()), (dark, !dark), "{tone:?} is meant that way");
            }
        }
        // a theme is kept for its own tone, whichever is in use
        a.st.tone = Tone::Auto;
        a.follow(true);
        (a.pick_theme(9), a.pick_theme(2));
        assert_eq!((a.st.theme, a.st.theme_light, a.worn()), (2, 9, 2));
        a.follow(false);
        assert_eq!(a.worn(), 9);
    }
    #[test]
    fn nothing_changes_colour_while_the_band_plays() {
        let mut a = app(Settings::default());
        let t = Instant::now();
        let until = |a: &mut App, ok: &dyn Fn(&App) -> bool| while !ok(a) {
            a.tick();
            std::thread::sleep(Duration::from_millis(3));
            assert!(t.elapsed().as_secs() < 40);
        };
        until(&mut a, &|a| !a.set.songs.is_empty() && a.busy.is_empty() && a.due().is_none());
        a.follow(true);
        a.act(Action::PlayPause);
        until(&mut a, &|a| a.playing());
        a.follow(false);
        assert!(a.is_dark(), "evening comes in the middle of a song");
        a.act(Action::PlayPause);
        until(&mut a, &|a| !a.playing());
        assert!(a.is_dark());
        a.follow(false);
        assert!(!a.is_dark(), "and is taken over once it is quiet");
        a.act(Action::Metronome);
        until(&mut a, &|a| a.metro_on());
        a.follow(true);
        assert!(!a.is_dark(), "the metronome counts as well");
        a.act(Action::Metronome);
        until(&mut a, &|a| !a.metro_on());
        a.go_on_stage();
        a.follow(true);
        assert!(!a.is_dark(), "and so does the stage between two songs");
        a.leave_stage();
        a.follow(true);
        assert!(a.is_dark());
    }
}
