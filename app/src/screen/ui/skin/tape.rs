//! The sound of a song in one grey line, and where its bars and cues are.
use super::paint::*;
use super::*;
use std::sync::Arc;

/// What a recording looks like: its peaks, and how many there are to a second of it.
pub struct Tape {
    pub peaks: Arc<Vec<u8>>,
    pub per: f64,
}
impl Tape {
    /// How high a stroke is that stands for a stretch of the recording, 0 to 1. `part` is how much of it is let through.
    pub fn high(&self, from: f64, to: f64, part: f32) -> f32 {
        let (a, b) = ((from.max(0.0) * self.per) as usize, (to.max(0.0) * self.per) as usize);
        let v = self.peaks.get(a..(b + 1).min(self.peaks.len())).and_then(|l| l.iter().max()).copied().unwrap_or(0) as f32 / 255.0;
        (v * part).powf(1.15)
    }
    /// Draws what lies between two places on the screen (`xs`): `from` is a place on the screen and where in the recording that is.
    /// `inks` are the whole of it and its lighter heart, `part` how much of it is let through.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, m: &mut Mesh, body: Rect, from: (f32, f64), xs: (f32, f32), pps: f64, inks: [Color32; 2], part: impl Fn(f64) -> f32) {
        // two strokes to a point: sharp on the screens this is used on
        const W: f32 = 0.5;
        let (mid, half) = (body.center().y, body.height() / 2.0);
        let n = (((xs.1 - xs.0) / W) as usize).min(20_000);
        for i in 0..n {
            let x = xs.0 + i as f32 * W;
            let t = from.1 + (x - from.0) as f64 / pps;
            if t < 0.0 {
                continue;
            }
            let v = self.high(t, t + W as f64 / pps, part(t)) * half;
            if v < 0.2 {
                continue;
            }
            m.add_colored_rect(Rect::from_min_max(pos2(x, mid - v), pos2(x + W, mid + v)), inks[0]);
            if v > 1.5 {
                m.add_colored_rect(Rect::from_min_max(pos2(x, mid - v * 0.55), pos2(x + W, mid + v * 0.55)), inks[1]);
            }
        }
    }
}
/// The beats of a stretch of the recording, and which bar each is in, counted from 1. A stretch that begins inside a bar goes on with
/// that bar.
pub fn bars(s: &Song, a: f64, b: f64) -> Vec<(f64, bool, u32)> {
    let mut n = 0;
    s.beats().into_iter().filter(|x| x.0 >= a - 1e-3 && x.0 < b - 1e-3).enumerate().map(|(i, x)| {
        n += (i == 0 || x.1 == 0) as u32;
        (x.0, x.1 == 0, n)
    }).collect()
}
/// The same for a whole section, which its first beat always begins.
pub fn cells(s: &Song, x: &crate::model::Section) -> Vec<(f64, bool, u32)> {
    let mut l = bars(s, x.start, x.end);
    if l.first().is_none_or(|b| b.0 > x.start + 0.02) {
        l.insert(0, (x.start, true, 0));
    }
    l
}
/// Lines for the bars and beats, with the number of each bar on top.
#[allow(clippy::too_many_arguments)]
pub fn grid(p: &Painter, r: Rect, l: &[(f64, bool, u32)], x: impl Fn(f64) -> f32, inks: [Color32; 2], numbers: bool) {
    let firsts: Vec<f32> = l.iter().filter(|b| b.1).map(|b| x(b.0)).collect();
    let bar = firsts.windows(2).map(|w| w[1] - w[0]).fold(f32::MAX, f32::min);
    let beat = l.windows(2).map(|w| x(w[1].0) - x(w[0].0)).fold(f32::MAX, f32::min);
    let every = [1, 2, 4, 8, 16, 32].into_iter().find(|n| bar * *n as f32 > 24.0).unwrap_or(64);
    for (t, first, n) in l {
        let u = x(*t).round();
        if u < r.left() || u > r.right() || (!first && beat < 5.0) || (*first && bar < 4.0 && (n - 1) % every != 0) {
            continue;
        }
        p.rect_filled(Rect::from_min_max(pos2(u, if *first { r.top() } else { r.top() + TOP }), pos2(u + 1.0, r.bottom())), 0.0, inks[!first as usize]);
        if *first && numbers && (n - 1) % every == 0 {
            p.text(pos2(u + 5.0, r.top() + 8.0), Align2::LEFT_CENTER, n, plain(10.5), c(0x7d));
        }
    }
}
/// The room above the sound for the numbers of the bars.
pub const TOP: f32 = 16.0;
/// The lane below it for cues.
pub const LANE: f32 = 20.0;

/// A cue as it is shown: its shape says what it does.
#[derive(Clone)]
pub struct Pin {
    pub kind: Edit,
    pub id: u64,
    pub sec: u64,
    pub off: f64,
    pub text: String,
}
pub fn pins(s: &Song) -> Vec<Pin> {
    let mut l: Vec<Pin> = (s.midi.iter().map(|x| Pin { kind: Edit::Midi, id: x.id, sec: x.section, off: x.offset, text: if x.text.is_empty() { MIDI_BUSES[x.bus.min(7)].into() } else { x.text.clone() } }))
        .chain(s.voice.iter().map(|x| Pin { kind: Edit::Voice, id: x.id, sec: x.section, off: x.offset, text: x.say.clone() }))
        .chain(s.autos.iter().map(|x| Pin { kind: Edit::Auto, id: x.id, sec: x.section, off: x.offset, text: x.name.clone() }))
        .collect();
    l.sort_by(|a, b| a.off.total_cmp(&b.off));
    l
}
/// A square is MIDI, a circle is spoken, a triangle moves the mixer.
pub fn shape(p: &Painter, kind: Edit, m: Pos2, r: f32, ink: Color32) {
    match kind {
        Edit::Midi => p.rect_filled(Rect::from_center_size(m, Vec2::splat(r * 1.8)), 0.0, ink),
        Edit::Voice => p.circle_filled(m, r, ink),
        _ => p.add(Shape::convex_polygon(vec![m + vec2(-r, r), m + vec2(r, -r), m + vec2(r, r)], ink, Stroke::NONE)),
    };
}
impl App {
    /// What one of the songs sounds like.
    pub(super) fn tape_of(&mut self, i: usize) -> Tape {
        let k = self.set.songs[i].ratio();
        let (peaks, frames) = self.wave(i);
        Tape { peaks, per: k * self.audio.rate as f64 / frames as f64 }
    }
    /// The cues of a section, in the lane under it. Those too close together move on.
    pub(super) fn pin_row(&mut self, ui: &mut Ui, r: Rect, s: &Song, i: usize, x: impl Fn(f64) -> f32) {
        let p = ui.painter().with_clip_rect(r);
        let sec = &s.sections[i];
        let edit = self.edit != Edit::Off;
        let mut to = r.left() - 99.0;
        for k in pins(s).into_iter().filter(|k| k.sec == sec.id && k.off < sec.len() - 1e-3) {
            let u = x(sec.start + k.off) - 1.0;
            // moved out of the picture
            if u < r.left() - 3.0 || u > r.right() {
                continue;
            }
            let u = u.max(to);
            let w = wide(&p, &k.text, plain(12.0)) + 24.0;
            to = u + w + 3.0;
            let on = match k.kind {
                Edit::Midi => self.sel_midi == Some(k.id),
                Edit::Voice => self.sel_voice == Some(k.id),
                _ => self.sel_auto == Some(k.id),
            } && edit;
            let q = Rect::from_min_size(pos2(u, r.top() + 2.0), vec2(w, r.height() - 2.0));
            let (back, ink) = if on { picked() } else { (Color32::TRANSPARENT, less()) };
            p.rect_filled(q, 2.0, back);
            let mut ink = ink;
            if edit {
                let e = ui.interact(q.intersect(r), Id::new(("pin", k.id)), Sense::click());
                e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &k.text));
                if e.hovered() && !on {
                    ink = say();
                }
                if e.clicked() {
                    self.choose_cue(k.kind, k.id);
                }
            }
            shape(&p, k.kind, pos2(q.left() + 8.0, q.center().y), 4.0, ink);
            line(&p, pos2(q.left() + 17.0, q.center().y), Align2::LEFT_CENTER, &k.text, plain(12.0), ink, w);
        }
    }
    /// Opens a cue for editing.
    pub(super) fn choose_cue(&mut self, kind: Edit, id: u64) {
        self.edit = kind;
        match kind {
            Edit::Midi => self.sel_midi = Some(id),
            Edit::Voice => self.sel_voice = Some(id),
            _ => {
                self.sel_auto = Some(id);
                // the mixer shows what it stores: groups, or tracks
                let (mut bus, mut track) = (false, false);
                for x in self.song().and_then(|s| s.autos.iter().find(|a| a.id == id)).map_or(&[][..], |a| &a.items) {
                    bus |= matches!(x.0, Target::Bus(_) | Target::BusMute(_));
                    track |= matches!(x.0, Target::Track(_) | Target::TrackMute(_));
                }
                if bus != track {
                    self.mix = if track { MixView::Tracks } else { MixView::Buses };
                }
            }
        }
        // and the playhead goes there, unless something plays
        let to = self.song().and_then(|s| {
            let q = pins(s).into_iter().find(|q| q.id == id)?;
            Some((q.sec, s.section_start(s.sections.iter().position(|x| x.id == q.sec)?) + q.off))
        });
        if let Some((sec, t)) = to {
            self.sel_sec = Some(sec);
            if !self.playing() && (self.at() - t).abs() > 1e-3 {
                self.bring(t);
            }
        }
    }
}
