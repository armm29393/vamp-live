//! Going over to a song that was picked while another one plays. The one that plays goes on to the end of its section, or of its bar
//! when nobody wants to wait that long. Then the band is told to stop and counted in at the new song's own speed, with one bar or with two
//! quick ones, while the old music dies away and the bar that leads into the new one comes up. When both songs have the same beat, the count lies over the last bars of the first one instead, and the music never stops.
use super::*;

/// How a song is left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Parting {
    /// where in the file
    pub cut: i64,
    /// at the end of the bar, not of the section
    pub rush: bool,
    /// so many of its bars lie under the count for the other song. With none, that is counted in once this one is over
    pub under: u8,
    /// from here on the band hears of the other song only, and this one's guide says nothing
    pub from: i64,
    /// where the word that tells the band to stop is said, when there is room for it
    pub word: Option<i64>,
}

/// Bars as good as equal: closer than anybody hears over two of them.
fn alike(a: i64, b: i64) -> bool {
    (a - b).abs() * 500 < a
}
impl RtSong {
    /// How loud the app's own guide speaks: like the one that came with the song, when there is one.
    pub(super) fn loud(&self) -> f32 {
        if self.voice_guide || self.guide_top <= 0.0 { 1.0 } else { self.guide_top }
    }
    /// Only a pad, or nothing at all: there is no beat to wait for.
    fn silent(&self) -> bool {
        self.tracks.is_empty() && !self.click
    }
}
impl Deck {
    /// It was asked for by hand: it begins at `t`, or where it always does, and `entry` counts up to that.
    pub fn ask(&mut self, t: Option<i64>, entry: Vec<Lead>) {
        self.begin_at(t.unwrap_or(self.song.start_t));
        (self.asked, self.entry) = (true, entry);
    }
    #[cfg(test)]
    pub fn asked_at(&self) -> Option<(i64, usize)> {
        self.asked.then(|| (self.t(), self.entry.len()))
    }
    /// The section it stands in, when its name is to be said.
    pub(super) fn called(&self) -> Option<&RtElem> {
        self.song.elems.get(self.e).filter(|e| e.guide && e.voice.is_some())
    }
    /// When the other song has the same beat: how many frames before its first downbeat it has to begin.
    fn beside(&self, to: &Deck) -> Option<i64> {
        let (a, b) = (self.song.elems.get(self.e)?, to.song.elems.get(to.e)?);
        if self.song.silent() || a.num != b.num || !alike(a.bar, b.bar) {
            return None;
        }
        let early = to.entry.iter().find(|l| l.named == Some(0))?.at + b.bar - to.pos;
        (-8..b.quarter as i64).contains(&early).then_some(early.max(0))
    }
    /// Where and how it is left for `to`. `word` is how long the word takes. Music that is fading away is nothing to count over.
    fn parting(&self, to: &Deck, rush: bool, word: i64, fading: bool) -> Parting {
        let (song, pos) = (&self.song, self.pos);
        let el = &song.elems[self.e];
        if self.preroll > 0 || song.silent() {
            return Parting { cut: pos, rush, under: 0, from: pos, word: None };
        }
        let last = el.end.min(el.start + song.end_t - el.tl0);
        // a song that nobody has split has no other end than its own
        let soon = rush || song.elems.len() == 1;
        let ones = || el.beats.iter().filter(|b| b.1 == 0 && b.0 < last - 8).map(|b| b.0);
        let next = ones().find(|f| *f > pos).unwrap_or(last);
        if let Some(early) = self.beside(to).filter(|_| !fading) {
            if soon {
                let end = ones().find(|f| *f > next).unwrap_or(last);
                if next < last && alike(el.bar, end - next) {
                    return Parting { cut: end - early, rush, under: 1, from: next, word: None };
                }
            } else {
                let (mut two, mut one) = (None, None);
                ones().filter(|f| *f >= pos).for_each(|f| (two, one) = (one, Some(f)));
                if let Some(f) = one.filter(|f| alike(el.bar, last - f)) {
                    let two = two.filter(|t| alike(el.bar, f - t));
                    return Parting { cut: last - early, rush, under: 1 + two.is_some() as u8, from: two.unwrap_or(f), word: None };
                }
            }
        }
        let cut = if soon { next } else { last };
        let bar = ones().filter(|f| *f < cut).last().unwrap_or(el.start);
        // too late for the one: on the next beat, if it is over before the count begins
        let at = if bar >= pos { Some(bar) } else { el.beats.iter().map(|b| b.0).find(|f| *f >= pos && *f < cut) };
        Parting { cut, rush, under: 0, from: bar.max(pos), word: at.filter(|f| cut - f >= word) }
    }
    /// A new version of the song takes over while it is still being counted in.
    pub(super) fn go_on_counting(&mut self, was: &mut Deck, k: f64) {
        std::mem::swap(&mut self.entry, &mut was.entry);
        self.entry.iter_mut().for_each(|l| l.at = (l.at as f64 * k).round() as i64);
        was.preroll = (was.preroll as f64 * k).round() as i64;
        self.early = (was.early as f64 * k).round() as i64;
    }
    /// How much of the recording before its place can lead into it: a bar, if the song has that much music there. Where the person
    /// has drawn a way in of their own, that one counts.
    pub(super) fn way_up(&self) -> i64 {
        let (l, bar) = (&self.song.elems, self.song.elems.get(self.e).map_or(0, |e| e.bar));
        if self.song.fade_in.is_some_and(|f| f.elem == self.e) {
            return 0;
        }
        let mut from = self.pos;
        while let Some(e) = l.iter().find(|e| from > self.pos - bar && e.start < from && e.end >= from - 8) {
            from = e.start;
        }
        (self.pos - from).min(bar).min(self.preroll)
    }
    /// It is let go while it is still counted in: nobody counts any more, and music that was on its way up goes on from there.
    pub(super) fn uncount(&mut self) {
        self.pos -= std::mem::take(&mut self.preroll);
        self.count = Counting::No;
    }
}
impl Engine {
    /// The song that waits as the next one is to come at the end of the section, or of the bar.
    pub(super) fn part(&mut self, rush: bool) {
        let word = self.g.stop.as_ref().map_or(0, |v| v.len() as i64);
        let on = self.playing && !self.stopping;
        let Some(d) = self.cur.as_mut() else { return };
        let to = self.next.as_ref().filter(|n| on && n.asked && !n.song.elems.is_empty() && !d.song.elems.is_empty());
        d.part = to.map(|to| match d.part {
            // sent once more, perhaps with a new version of that song: the bar that was chosen stays, and so does what is being said
            Some(p) if p.rush == rush && (rush || d.pos >= p.from) => if p.under == 0 || d.beside(to).is_some() { p } else { Parting { under: 0, ..p } },
            _ => d.parting(to, rush, word, self.fading),
        });
        if d.part.is_some() {
            (d.enq, d.cut, d.tell) = (None, None, false);
        }
    }
    /// The same after the song that plays was changed, or its playhead moved.
    pub(super) fn part_again(&mut self) {
        if let Some(p) = self.cur.as_mut().and_then(|d| d.part.take()) {
            self.part(p.rush);
        }
    }
    /// What the guide says of the song that comes, between here and `run` frames further.
    pub(super) fn farewell(&mut self, d: &Deck, p: Parting, i: usize, run: i64, gain: f32) {
        let el = &d.song.elems[d.e];
        let gain = gain * d.song.loud();
        let here = |f: i64| (d.pos..d.pos + run).contains(&f).then(|| i + (f - d.pos) as usize);
        if let (Some(at), Some(v)) = (p.word.and_then(here), self.g.stop.clone()) {
            self.shot(v, at, B_GUIDE, gain, Talk::Word);
        }
        let (num, bars) = (el.num.max(1) as i64, p.under as i64);
        let first = el.beats.partition_point(|b| b.0 < p.from);
        for (k, b) in el.beats[first..].iter().take((num * bars) as usize).enumerate() {
            let (Some(at), Some(n)) = (here(b.0), call(k as i64, num, bars)) else { continue };
            // the name takes the place of the last "one"
            let since = k as i64 - num * (bars - 1);
            match self.next.as_ref().filter(|_| since >= 0).and_then(|n| n.called()) {
                Some(x) if since == 0 => self.shot(x.voice.clone().unwrap(), at, B_GUIDE, gain, Talk::Name),
                Some(x) if !el.counts(since as usize, x) => {}
                _ => self.count(n as usize, at, gain),
            }
        }
    }
    /// The music that leads into a song comes up while that is still being counted in, `p` a place in the file before its own. Its
    /// click and guide wait for the first beat: until then the app counts.
    pub(super) fn music_early(&mut self, d: &mut Deck, song: &RtSong, i: usize, run: usize, p: i64, master: f32) {
        let (t, last) = (d.t(), d.target().is_none());
        let (pos, beat) = (std::mem::replace(&mut d.pos, p), std::mem::replace(&mut d.beat, Gate { to: 0.0, ..Gate::open(1.0, Shape::Line) }));
        self.tracks(d, song, i, run, t, last, master);
        (d.pos, d.beat) = (pos, beat);
    }
    /// The song is over as far as it was wanted, and the other one takes its place, `i` frames into this block of `n`.
    pub(super) fn go_over(&mut self, mut d: Box<Deck>, i: usize, n: usize) {
        let Some(p) = d.part.take() else { return self.cur = Some(d) };
        let Some(mut nx) = self.next.take() else { return self.cur = Some(d) };
        if p.under > 0 {
            self.cross(&mut d, &mut nx);
        } else {
            (nx.short, nx.count) = (false, Counting::Entry);
            nx.preroll = nx.count_len();
            nx.early = nx.way_up();
            // its music dies away under the whole count, but its click and its guide would be in the way. A pad comes up slowly
            let (own, counts) = (&d.song.elems[d.e], nx.song.elems.get(nx.e).filter(|e| e.kind == Kind::CountOff));
            let (frames, shape) = if nx.song.silent() {
                (nx.song.lead_in as f64, Shape::Power)
            } else if nx.preroll > 0 {
                (nx.preroll as f64, Shape::Square)
            } else if let Some(el) = counts {
                (el.bar as f64, Shape::Square)
            } else {
                // nobody counts, and the other music is there at once
                (own.quarter.clamp(self.secs(SHORT.0), self.secs(SHORT.1)), Shape::Power)
            };
            d.leave(frames, self.secs(SHUT), shape);
            (nx.gate, nx.beat) = (Gate::open(self.secs(OPEN), Shape::Line), Gate::open(self.secs(OPEN), Shape::Line));
            if nx.early > 0 {
                nx.gate = Gate::open(nx.early as f64, Shape::Square);
            }
        }
        self.fading = false;
        self.song_started(&nx);
        let id = nx.song.id;
        self.cur = Some(nx);
        let _ = self.ev.try_send(Event::SongChanged(id));
        if d.preroll > 0 && d.gate.v <= 0.0 {
            // it hadn't begun yet
            return self.bin(Trash::Deck(d));
        }
        d.uncount();
        self.run(&mut d, i, n, true);
        self.push_out(d);
    }
}
