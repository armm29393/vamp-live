//! The main screen: transport on top, then setlist, waveform and mixer.
mod mixer;
mod peek;
mod plugged;
mod setlist;
mod skin;
mod stage;
mod transport;
pub mod fades;
mod trim;
mod waveform;

use crate::app::*;
pub use crate::screen::look::*;
pub use crate::screen::tour::{spot, Spot};
pub use skin::{skin_sample, SKINS};
use crate::model::*;
use eframe::egui::{self, *};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

pub fn kind_color(k: Kind) -> Color32 {
    let c = k.color();
    deep(Color32::from_rgb(c[0], c[1], c[2]))
}
/// A number that is only taken over once the person lets go.
pub fn late(ui: &mut Ui, id: impl std::hash::Hash, now: f64, range: std::ops::RangeInclusive<f64>, dec: usize, suffix: &str) -> Option<f64> {
    let id = ui.id().with(id);
    let mut v = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(now);
    let r = number(ui, &mut v, range, dec, 0.2, suffix);
    let busy = r.dragged() || r.has_focus();
    if busy {
        ui.data_mut(|d| d.insert_temp(id, v));
        return None;
    }
    ui.data_mut(|d| d.remove_temp::<f64>(id));
    if (v - now).abs() > 1e-9 {
        Some(v)
    } else {
        None
    }
}

/// A text box that draws Thai properly.
pub fn typed(ui: &mut Ui, s: &mut String, width: f32, hint: &str, rows: usize) -> Response {
    let mut lay = |ui: &Ui, b: &dyn TextBuffer, w: f32| {
        let mut j = text::LayoutJob::simple(crate::screen::thai::shape(b.as_str()), plain(14.0), grey(228), w);
        if rows == 1 {
            j.wrap.max_width = f32::INFINITY;
        }
        ui.fonts_mut(|f| f.layout_job(j))
    };
    let e = if rows == 1 { TextEdit::singleline(s) } else { TextEdit::multiline(s).desired_rows(rows) };
    ui.add(e.hint_text(RichText::new(crate::screen::thai::shape(hint)).color(grey(110))).margin(Margin::symmetric(9, 6)).desired_width(width - 18.0).min_size(vec2(width, 0.0)).layouter(&mut lay))
}

/// How long a song that is playing may be looked through before the picture goes back to the playhead.
pub const LOOK_SECS: f64 = 3.0;
/// How long a song that was picked meanwhile is shown when nobody touches it.
pub const PEEK_SECS: f64 = 5.0;
/// With snapping on: how long the picture takes to slide to the bar, and how long two fingers or the wheel must rest first.
pub const SNAP_SECS: f64 = 0.12;
pub const SNAP_REST: f64 = 0.2;
/// Moved this far by two fingers or the wheel, in points, the song goes on to another bar and never back to the same one:
/// one step of a wheel is often less than half a bar.
pub const SNAP_STEP: f64 = 20.0;
/// How wide a second of the recording is before zooming, and how far the zoom goes.
pub const WAVE_PPS: f64 = 32.0;
pub const ZOOM: (f32, f32) = (0.3, 5.0);
impl App {
    pub fn screen(&mut self, ctx: &Context) {
        crate::screen::theme::dress(ctx, self.worn());
        crate::screen::swipe::begin(ctx, self.st.swipe, self.st.swipe_flip, SWIPES[self.st.swipe_speed].1);
        set_steady(ctx, self.stage);
        self.bench_only(ctx);
        if self.stage {
            self.keep_locked();
        }
        self.keys(ctx);
        // where the keys end that a song is played with
        let mut under = 0.0;
        CentralPanel::default().frame(Frame::new().fill(bg())).show(ctx, |ui| {
            let all = ui.max_rect();
            if self.st.skin > 0 {
                under = self.skin(ui, all);
                return;
            }
            let strip = matches!(self.edit, Edit::Sections | Edit::Midi | Edit::Auto | Edit::Voice);
            let (head, bar, sh) = (32.0, 66.0, match self.edit {
                _ if !strip => 0.0,
                Edit::Sections => if all.width() < 1250.0 { 184.0 } else { 146.0 },
                _ => if all.width() < 1250.0 { 134.0 } else { 96.0 },
            });
            // the lower rows share what the window has
            let heights = if all.height() < 760.0 { [96.0, 140.0, 196.0] } else { [110.0, 178.0, 250.0] };
            let wave: f32 = heights[self.st.wave_size.min(2) as usize];
            // what a low waveform gives up is for the faders, not for bigger song cards
            let big = if self.stage { stage::height(all.height()) } else { 0.0 };
            let left = all.height() - head - bar - sh - big - if self.show[1] { wave.max(heights[1]) } else { 0.0 };
            let tiles = if !self.show[0] {
                0.0
            } else if !self.show[2] || left > 186.0 + 260.0 {
                186.0
            } else if left > 134.0 + 200.0 {
                134.0
            } else {
                0.0
            };
            let mut y = all.top();
            let mut row = |h: f32| {
                let r = Rect::from_min_size(pos2(all.left(), y), vec2(all.width(), h.max(0.0)));
                y += h;
                r
            };
            self.title_row(ui, row(head));
            self.transport(ui, row(bar).shrink2(vec2(14.0, 1.0)));
            if self.stage {
                self.big_line(ui, row(big));
            }
            under = row(0.0).top() + 6.0;
            if tiles > 0.0 {
                self.tiles(ui, row(tiles));
            } else if !self.stage {
                row(10.0);
            }
            let rest = all.bottom() - row(0.0).top();
            if self.show[1] {
                self.waveform(ui, row(if self.show[2] { wave } else { (rest - sh).max(wave) }));
            }
            if strip {
                self.edit_strip(ui, row(sh));
            }
            if self.show[2] {
                let h = all.bottom() - row(0.0).top();
                self.mixer(ui, row(h.max(150.0)));
            }
        });
        self.windows(ctx);
        let y = self.toasts(ctx);
        self.plugged_card(ctx, y.max(under));
        self.tour_card(ctx);
        self.drops(ctx);
    }
    /// Setlist name in the middle, its length on the left, the sound device on the right.
    fn title_row(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        let y = r.center().y;
        let total: f64 = self.set.songs.iter().map(|s| s.map_len() * s.ratio()).sum();
        let a = format!("{}  ·  {}", self.tell(msg!("{n} เพลง", "{n} song" | "{n} songs"; n = self.set.songs.len())), clock(total));
        let a = line(p, pos2(r.left() + 16.0, y), Align2::LEFT_CENTER, &a, plain(12.0), dim(), 160.0);
        let (n, c) = if self.audio.silent() { (self.t("ไม่มีลำโพง", "No output").to_string(), RED) } else { (self.audio.name.clone(), if self.away().is_some() { RED } else { GREEN }) };
        let q = line(p, pos2(r.right() - 16.0, y), Align2::RIGHT_CENTER, &n, plain(12.0), dim(), 300.0);
        p.circle_filled(pos2(q.left() - 9.0, y), 3.0, deep(c));
        let mut x = a.right() + 14.0;
        if self.stage {
            x = line(p, pos2(x + 2.0, y), Align2::LEFT_CENTER, self.t("โหมดขึ้นเวที", "Stage mode"), bold(12.0), deep(ORANGE), 160.0).right() + 14.0;
        } else {
            let l = self.t("เช็กก่อนขึ้นเวที", "Before the show");
            let q = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(142.0, r.height() - 7.0));
            spot(ui, Spot::Check, q);
            // what is left to do shows here, without opening anything
            let mut e = marked(ui, q, self.verdict(), l, self.check_win.then_some(accent()));
            if !self.check_win {
                e = e.on_hover_ui(|ui| self.check_tip(ui));
            }
            if e.clicked() {
                self.check_win = !self.check_win;
            }
            x = q.right() + 8.0;
        }
        // one press away, on stage as well; it blinks on the beat and says how fast it goes
        let on = self.metro_on();
        let l = self.t("เมโทรนอม", "Metronome");
        let l = if on { format!("{l} {}", self.st.metro.bpm) } else { l.to_string() };
        let lit = if on { Some(mix(mix(face(), GREEN, 0.5), GREEN, self.levels.get(&9010).copied().unwrap_or(0.0))) } else { self.metro_win.then_some(accent()) };
        let q = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(112.0, r.height() - 7.0));
        // not while a song plays: it couldn't be started then
        let free = !self.playing();
        let mut e = key(ui, q, Icon::None, &l, ink(), lit, free);
        if !free {
            e = e.on_hover_text(self.t("หยุดเพลงก่อน จึงจะเปิดเมโทรนอมได้", "Stop the song to open the metronome"));
        }
        if e.clicked() {
            // it may be open behind this window
            (self.metro_win, self.metro_front) = (true, self.metro_win);
        }
        // the title takes what is left around the middle
        let room = ((r.center().x - q.right() - 14.0) * 2.0).min(r.width() * 0.34);
        if self.stage {
            line(ui.painter(), pos2(r.center().x, y), Align2::CENTER_CENTER, &self.set.title, bold(13.0), ink(), room);
            return;
        }
        // pressed, it leads to the other setlists
        let q = line(ui.painter(), pos2(r.center().x, y), Align2::CENTER_CENTER, &self.set.title, bold(13.0), ink(), room - 44.0);
        let e = ui.interact(Rect::from_min_max(pos2(q.left() - 12.0, r.top() + 4.0), pos2(q.right() + 26.0, r.bottom() - 3.0)), Id::new("setlist name"), Sense::click());
        e.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, self.t("เซ็ตลิสต์", "Setlists")));
        let (p, c) = (ui.painter(), pos2(q.right() + 12.0, y + 1.0));
        if e.hovered() || e.has_focus() {
            p.rect_filled(e.rect, 5.0, veil(12));
        }
        p.add(Shape::line(vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], stroke(1.5, dim())));
        self.list_menu(&e);
    }

    pub(super) fn keys(&mut self, ctx: &Context) {
        if let Learn::Key(a) = self.learn {
            let k = ctx.input_mut(|i| {
                let k = i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, physical_key, pressed: true, .. } => Some(any_language(*key, *physical_key)),
                    _ => None,
                });
                if k.is_some() {
                    i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
                }
                k
            });
            if let Some(k) = k {
                if k != Key::Escape {
                    self.st.key_map.retain(|m| m.0 != k.name() && m.1 != a);
                    self.st.key_map.push((k.name().into(), a));
                }
                self.learn = Learn::Off;
            }
            return;
        }
        // typing a name must never start the show
        if ctx.wants_keyboard_input() || self.confirm.is_some() || self.hello {
            return;
        }
        let (undo, redo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            (i.consume_key(Modifiers::COMMAND, Key::Z), redo)
        });
        if (undo || redo) && !self.stage {
            self.undo(undo);
        }
        let map = self.st.key_map.clone();
        let hit: Vec<Action> = ctx.input_mut(|i| {
            let mut hit = vec![];
            i.events.retain(|e| {
                if let egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } = e {
                    if !modifiers.command && !modifiers.ctrl && !modifiers.alt {
                        // the key as it is called now, for keys chosen before the place on the keyboard counted
                        let named = |k: Key| map.iter().find(|m| m.0 == k.name());
                        if let Some(m) = named(any_language(*key, *physical_key)).or_else(|| named(*key)) {
                            if !repeat {
                                hit.push(m.1);
                            }
                            return false;
                        }
                    }
                }
                true
            });
            hit
        });
        hit.into_iter().for_each(|a| self.act(a));
    }

    // ---------- messages, dropped files ----------
    /// The answer is where they end.
    fn toasts(&mut self, ctx: &Context) -> f32 {
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs_f32() > 4.0) {
            self.toast = None;
        }
        let busy = [
            ("import", self.t("กำลังอ่านไฟล์เสียง…", "Reading audio…")),
            ("demo", self.t("กำลังสร้างเพลงฝึกเล่น…", "Making the practice songs…")),
            ("export", self.t("กำลังคัดลอกไฟล์…", "Copying files…")),
            ("receive", self.t("กำลังนำเข้าเพลง…", "Bringing in the song…")),
            ("click", self.t("กำลังฟังแทร็กคลิก…", "Listening to the click…")),
        ];
        let mut y = match self.adrift() {
            Some(t) => bubble(ctx, &t, 100.0, Color32::from_rgb(0xa8, 0x2a, 0x22), RED),
            None => 100.0,
        };
        if let Some(t) = self.again_text() {
            y = bubble(ctx, t, y, Color32::from_rgb(0x8a, 0x4c, 0x08), ORANGE);
        }
        let t = self.toast.as_ref().map(|t| t.0.clone()).or(busy.iter().find(|b| self.busy.contains(&b.0)).map(|b| b.1.to_string())).filter(|_| self.toast.is_some() || (self.reading.is_none() && self.saving.is_none() && self.tour.is_none()));
        if let Some(t) = t {
            y = bubble(ctx, &t, y, quiet_bubble(), grey(0x50));
        }
        y
    }
    /// The same in the small window of the metronome, while the person is there: what they just pressed is answered there.
    pub fn toasts_beside(&self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().focused.unwrap_or(false)) {
            return;
        }
        if let Some(t) = self.again_text() {
            bubble(ctx, t, 8.0, Color32::from_rgb(0x8a, 0x4c, 0x08), ORANGE);
        } else if let Some(t) = &self.toast {
            bubble(ctx, &t.0, 8.0, quiet_bubble(), grey(0x50));
        } else if let Some(n) = self.plugged.as_ref().and_then(|p| p.list.first()) {
            // the card about it is in the app's window
            let t = self.tell(msg!("พบอุปกรณ์ใหม่: {name}", "New device: {name}", name = n.name));
            bubble(ctx, &t, 8.0, quiet_bubble(), grey(0x50));
        }
    }
    fn drops(&mut self, ctx: &Context) {
        let (f, over) = ctx.input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty()));
        if self.stage {
            if !f.is_empty() {
                let m = self.t("ล็อกอยู่ ปลดล็อกก่อนจึงจะเพิ่มเพลงได้", "Locked. Unlock to add songs");
                self.say(m);
            }
            return;
        }
        if over {
            let r = ctx.content_rect();
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("drop")));
            p.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            p.text(r.center(), Align2::CENTER_CENTER, self.t("วาง stem ตรงนี้", "Drop your stems"), bold(30.0), Color32::WHITE);
            let l = if self.intake.is_some() {
                self.t("ไฟล์จะเพิ่มเข้าเพลงที่กำลังนำเข้า", "Files join the song you're importing")
            } else {
                self.t("ไฟล์ที่วางพร้อมกันเป็นเพลงเดียว โฟลเดอร์ละเพลง หรือวางโปรเจกต์ Ableton และไฟล์ .vamplive ก็ได้", "Files together make one song, every folder its own. Ableton projects and .vamplive files work too")
            };
            p.text(r.center() + vec2(0.0, 36.0), Align2::CENTER_CENTER, l, plain(16.0), grey(0xc0));
        }
        // songs from another computer go straight in
        let (songs, f): (Vec<_>, Vec<_>) = f.into_iter().partition(|p| crate::library::share::is_song_file(p));
        self.receive(songs);
        if !f.is_empty() {
            let (lists, audio): (Vec<_>, Vec<_>) = f.into_iter().partition(|p| p.extension().is_some_and(|e| e == "json"));
            if let Some(l) = lists.first() {
                self.open_shared_file(l);
            }
            let pic = |p: &std::path::PathBuf| p.extension().is_some_and(|e| ["png", "jpg", "jpeg"].contains(&e.to_string_lossy().to_lowercase().as_str()));
            let files = audio.iter().all(|p| !p.is_dir());
            if self.intake.is_some() && audio.len() == 1 && pic(&audio[0]) {
                let c = std::fs::read(&audio[0]).ok().and_then(|b| crate::library::stems::picture(&b));
                self.got_cover(None, c);
            } else if self.intake.is_some() && files && !audio.is_empty() {
                self.read(audio, crate::screen::intake::What::More);
            } else if !audio.is_empty() {
                // onto an open song window: more stems for that song
                self.read(audio, crate::screen::intake::What::New(self.song_win.filter(|_| files)));
            }
        }
    }
}
/// Behind white words, so it stays dark on a light ground.
fn quiet_bubble() -> Color32 {
    let c = Color32::from_rgb(0x33, 0x36, 0x39);
    if light() { c } else { tone(c) }
}
/// A message on top of everything; the answer is where it ends. Only painted: a widget here would catch presses meant for
/// what lies under it.
fn bubble(ctx: &Context, t: &str, y: f32, fill: Color32, edge: Color32) -> f32 {
    let r = ctx.content_rect();
    let small = r.width() < 600.0;
    let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("toast")));
    let g = p.layout(crate::screen::thai::shape(t), plain(if small { 13.0 } else { 15.0 }), Color32::WHITE, r.width() - if small { 56.0 } else { 80.0 });
    let q = Rect::from_min_size(pos2(r.center().x - g.size().x / 2.0 - 16.0, r.top() + y), g.size() + vec2(32.0, 20.0));
    p.rect(q, 18.0, fill, stroke(1.0, edge), StrokeKind::Outside);
    p.galley(q.min + vec2(16.0, 10.0), g, Color32::WHITE);
    q.bottom() - r.top() + 10.0
}
/// The key that was pressed, whatever language the keyboard is set to. A key that gives a letter of another alphabet
/// already comes under its English name, but one that gives a sign comes as that sign: set to Thai, 2 is "/", and 3 is
/// "-" on Windows. Its place on the keyboard tells which it is.
pub fn any_language(key: Key, place: Option<Key>) -> Key {
    use Key::*;
    match key {
        Colon | Comma | Backslash | Slash | Pipe | Questionmark | Exclamationmark | OpenBracket | CloseBracket | OpenCurlyBracket | CloseCurlyBracket | Backtick | Minus | Period
        | Plus | Equals | Semicolon | Quote => place.unwrap_or(key),
        _ => key,
    }
}
