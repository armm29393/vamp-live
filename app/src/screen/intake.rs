//! Adding the person's own stems: the check before importing, and trying files out.
use crate::app::*;
use crate::sound::engine::Cmd;
use crate::library::kit::{self, Look};
use crate::model::*;
use crate::library::stems::{self, Draft, How, Progress, Stem};
use crate::screen::ui::*;
use eframe::egui::{self, *};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Instant;

/// What files are being read for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// a new song, or more stems for a song that is there
    New(Option<u64>),
    More,
}
/// Songs waiting for the person's yes.
pub struct Intake {
    pub drafts: Vec<Draft>,
    pub at: usize,
    /// the song the stems join, instead of making a new one
    pub to: Option<u64>,
    pub add: bool,
    pub other: Vec<String>,
    pub touched: bool,
}
/// A file, or the whole mix, being tried out.
#[derive(Clone, Copy)]
pub struct Hear {
    /// a stem, or everything ticked
    pub stem: Option<u64>,
    pub from: f64,
    pub ver: u64,
    pub since: Option<Instant>,
}
const METERS: [(u8, u8); 8] = [(4, 4), (3, 4), (2, 4), (5, 4), (6, 8), (7, 8), (9, 8), (12, 8)];
const ROW: f32 = 50.0;

pub enum Chosen {
    No,
    Type(String, usize),
    Make,
}
/// The list of track types with their drawings.
#[allow(clippy::too_many_arguments)]
pub fn type_menu(ui: &mut Ui, salt: impl std::hash::Hash, w: f32, now: &Look, key: &str, mine: &[MyType], lang: Lang, more: &str) -> Chosen {
    let mut out = Chosen::No;
    ComboBox::from_id_salt(salt).width(w).truncate().height(430.0).selected_text(crate::screen::thai::shape(&now.name)).show_ui(ui, |ui| {
        ui.set_min_width(210.0);
        let mut item = |ui: &mut Ui, k: &str, l: Look| {
            let r = ui.add_sized([210.0, 30.0], Button::selectable(k == key, ""));
            kit::badge(ui.painter(), pos2(r.rect.left() + 18.0, r.rect.center().y), 12.0, &l);
            line(ui.painter(), pos2(r.rect.left() + 40.0, r.rect.center().y), Align2::LEFT_CENTER, &l.name, plain(14.0), ink(), 164.0);
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &l.name));
            if r.clicked() {
                out = Chosen::Type(k.into(), l.bus);
            }
        };
        for m in mine {
            let k = format!("my:{}", m.id);
            item(ui, &k, kit::look(&k, m.bus, mine, lang));
        }
        for p in &kit::PARTS {
            item(ui, p.key, kit::look(p.key, p.bus, mine, lang));
        }
        if ui.add_sized([210.0, 32.0], Button::new(RichText::new(more).color(deep(SKY)))).clicked() {
            out = Chosen::Make;
        }
    });
    out
}
/// Round play button: `None` at rest, `Some(false)` loading, `Some(true)` playing.
fn play_dot(ui: &mut Ui, c: Pos2, rad: f32, id: Id, label: &str, state: Option<bool>) -> bool {
    let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 4.0)), id, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let p = ui.painter();
    let on = state == Some(true);
    p.circle(c, rad, if on { mix(face(), GREEN, 0.35) } else if resp.hovered() { grey(0x34) } else { face() }, stroke(1.0, if on { GREEN } else { grey(0x46) }));
    if state == Some(false) {
        let t = ui.input(|i| i.time) as f32 * 5.0;
        p.add(Shape::line((0..10).map(|i| c + Vec2::angled(t + i as f32 * 0.35) * rad * 0.55).collect(), stroke(1.6, ink())));
    } else {
        icon(p, if on { Icon::Pause } else { Icon::Play }, c, rad * 0.5, ink());
    }
    if resp.has_focus() {
        p.circle_stroke(c, rad + 2.0, stroke(1.5, strong()));
    }
    resp.on_hover_text(label).clicked()
}
fn paint_wave(p: &Painter, r: Rect, wave: &[u8], col: Color32) {
    if wave.is_empty() || r.width() < 2.0 {
        return;
    }
    let n = r.width() as usize;
    for i in 0..n {
        let a = i * wave.len() / n;
        let b = ((i + 1) * wave.len() / n).clamp(a + 1, wave.len());
        let v = wave[a..b].iter().copied().max().unwrap_or(0) as f32 / 255.0;
        let h = (v * r.height() / 2.0).max(0.5);
        let x = r.left() + i as f32 + 0.5;
        p.line_segment([pos2(x, r.center().y - h), pos2(x, r.center().y + h)], stroke(1.0, col));
    }
}
pub fn size(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{:.1} GB", b as f64 / 1e9)
    } else {
        // a little is still something
        format!("{:.0} MB", (b as f64 / 1e6).max((b > 0) as u8 as f64))
    }
}
fn small(ui: &mut Ui, s: &str, c: Color32) -> Response {
    ui.add(Label::new(RichText::new(s).size(12.0).color(c)).wrap())
}
pub fn title(ui: &mut Ui, s: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(s).font(bold(13.0)).color(dim()));
}
/// A small button that leaves room for Thai vowels.
pub fn mini(ui: &mut Ui, s: &str) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(9.0, 2.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.add(Button::new(RichText::new(s).size(13.0)))
    })
    .inner
}
/// White tick inside a box or circle.
pub fn tick(p: &Painter, c: Pos2) {
    p.add(Shape::line(vec![c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0), c + vec2(5.0, -4.0)], stroke(2.0, Color32::WHITE)));
}

impl App {
    // ---------- reading files ----------
    pub fn read(&mut self, paths: Vec<PathBuf>, what: What) {
        if self.reading.is_some() || self.saving.is_some() {
            let m = self.t("กำลังอ่านไฟล์ชุดก่อนอยู่ รอสักครู่", "Still reading the last files");
            return self.say(m);
        }
        self.busy.push("import");
        let (ver, pr) = (new_id(), Arc::new(Progress::default()));
        self.reading = Some((ver, pr.clone(), what));
        self.work("read", ver, move || Done::Read(ver, stems::read(&paths, &pr)));
    }
    fn stop_reading(&mut self) {
        if let Some((_, pr, _)) = self.reading.take() {
            pr.stop.store(true, Relaxed);
            self.busy.retain(|b| *b != "import");
        }
    }
    pub fn got(&mut self, drafts: Vec<Draft>, other: Vec<String>, what: What) {
        if drafts.is_empty() {
            if other.iter().any(|o| o.to_lowercase().ends_with(".als")) {
                let m = self.t("เปิดโปรเจกต์ Ableton นี้ไม่ได้ ต้องมีคลิปเสียงวางอยู่ในหน้า Arrangement", "Can't open this Ableton project; it needs audio clips in the Arrangement");
                return self.say(m);
            }
            let packed = |o: &String| [".zip", ".rar", ".7z"].iter().any(|e| o.to_lowercase().ends_with(e));
            let m = if other.iter().any(packed) {
                self.t("แตกไฟล์ zip ก่อน แล้วลากโฟลเดอร์ที่ได้มาวาง", "Unzip it first, then drop the folder here")
            } else {
                self.t("ไม่พบไฟล์เสียง (ใช้ได้: WAV, AIFF, MP3, M4A, FLAC, OGG)", "No audio files found (WAV, AIFF, MP3, M4A, FLAC and OGG work)")
            };
            return self.say(m);
        }
        // a project is a whole song: it never joins another one
        let whole = drafts.iter().any(|d| d.plan.is_some());
        let what = if whole { What::New(None) } else { what };
        match (&mut self.intake, what) {
            (Some(i), What::More) => {
                let at = i.at.min(i.drafts.len() - 1);
                let d = &mut i.drafts[at];
                let none = d.tempo_from.is_none();
                d.stems.extend(drafts.into_iter().flat_map(|x| x.stems));
                stems::mark_copies(&mut d.stems);
                // a click or guide that comes later takes the place of the app's own
                (d.click, d.guide) = (d.click && !d.brings(B_CLICK), d.guide && !d.brings(B_GUIDE));
                if none {
                    d.redetect();
                }
                i.other = other;
                i.touched = true;
            }
            (Some(i), What::New(_)) => {
                i.at = i.drafts.len();
                i.drafts.extend(drafts);
                i.other = other;
            }
            (None, w) => {
                let to = if let What::New(t) = w { t } else { None };
                self.intake = Some(Intake { drafts, at: 0, to, add: true, other, touched: false });
            }
        }
    }
    pub fn got_cover(&mut self, song: Option<u64>, pic: Option<ColorImage>) {
        let Some(pic) = pic else {
            let m = self.t("เปิดรูปนี้ไม่ได้ ใช้ไฟล์ PNG หรือ JPEG", "Can't open this picture; use a PNG or JPEG");
            return self.say(m);
        };
        let Some(id) = song else {
            if let Some(d) = self.intake.as_mut().and_then(|i| i.drafts.get_mut(i.at)) {
                d.cover = Some(Arc::new(pic));
            }
            return;
        };
        let p = data_dir().join("covers").join(format!("{:x}.png", new_id()));
        match stems::save_picture(&p, &pic) {
            Ok(()) => {
                if let Some(s) = self.set.songs.iter_mut().find(|s| s.id == id) {
                    s.cover = Some(p);
                }
            }
            Err(e) => self.say(e.to_string()),
        }
    }
    /// Another file for one track of a song.
    pub fn swap(&mut self, song: u64, track: u64, file: PathBuf) {
        let Some(s) = self.set.songs.iter().find(|s| s.id == song) else { return };
        let Some(t) = s.tracks.iter().find(|t| t.id == track).cloned() else { return };
        let (lib, disk, lang) = (s.lib, !self.quiet, self.st.lang);
        self.busy.push("import");
        self.work("swap", 0, move || {
            let s = stems::read_stem(&file, t.name.clone());
            let r = match s.bad {
                Some(e) => Err(format!("{}: {}", file.file_name().unwrap_or_default().to_string_lossy(), lang.tell(&e))),
                None if lib != 0 && disk => stems::change(lib, vec![Track { path: file, ..t }], s.secs, &Progress::default()).map(|t| (t[0].path.clone(), s.secs)).map_err(|e| e.to_string()),
                None => Ok((file, s.secs)),
            };
            Done::Swap(song, track, r)
        });
    }

    // ---------- importing ----------
    pub fn close_intake(&mut self) {
        if let Some(i) = self.intake.take() {
            i.drafts.iter().filter_map(|d| d.plan.as_ref()).for_each(crate::library::ableton::clear);
        }
        self.stop_hearing();
    }
    /// The person said yes.
    pub fn take_in(&mut self) {
        let Some(it) = self.intake.take() else { return };
        self.stop_hearing();
        let vol = if self.st.fader80 { 0.8 } else { 1.0 };
        let (copies, disk, pr) = (self.st.keep_copies, !self.quiet, Arc::new(Progress::default()));
        self.busy.push("import");
        self.saving = Some(pr.clone());
        let to = it.to.and_then(|id| self.set.songs.iter().find(|s| s.id == id)).map(|s| (s.id, s.lib));
        if let Some((id, lib)) = to {
            let tracks: Vec<Track> = it.drafts.iter().flat_map(|d| d.tracks(vol)).collect();
            let secs = it.drafts.iter().map(|d| d.secs()).fold(0.0, f64::max);
            pr.all.store(tracks.len(), Relaxed);
            self.work("save", 0, move || {
                let t = if lib != 0 && disk { stems::change(lib, tracks.clone(), secs, &pr).unwrap_or(tracks) } else { tracks };
                Done::Tracks(id, t, secs)
            });
            return;
        }
        let from = self.set.songs.len().max(self.lib.len());
        let songs: Vec<(Song, Option<Arc<ColorImage>>)> = it.drafts.iter().filter(|d| d.used().next().is_some()).enumerate().map(|(k, d)| (Song { color: from + k, ..d.song(vol) }, d.cover.clone())).collect();
        pr.all.store(songs.iter().map(|s| s.0.tracks.len()).sum(), Relaxed);
        let sorry = self.t("คัดลอกไฟล์ไม่สำเร็จ จึงใช้ไฟล์จากที่เดิม", "Couldn't copy the files, so they play from where they are");
        self.work("save", 0, move || {
            let (mut out, mut err) = (vec![], None);
            for (s, pic) in songs {
                let mut k = s.clone();
                if !disk {
                    out.push(s);
                } else if let Err(e) = stems::keep(&mut k, copies, pic.as_deref(), &pr) {
                    err = Some(format!("{sorry} ({e})"));
                    out.push(s);
                } else {
                    out.push(k);
                }
            }
            if disk && err.is_none() {
                // every file in use has moved; what is left wasn't ticked
                it.drafts.iter().filter_map(|d| d.plan.as_ref()).for_each(crate::library::ableton::clear);
            }
            Done::Songs(out, it.add, err)
        });
    }

    // ---------- trying files out ----------
    pub fn listen_to(&mut self, stem: Option<u64>, from: f64, files: Vec<PathBuf>, beat: Option<Tempo>) {
        if self.playing() {
            let m = self.t("หยุดเพลงก่อน จึงจะลองฟังได้", "Stop the song to try files out");
            return self.say(m);
        }
        self.audio.send(Cmd::Hear(None));
        let (ver, rate, sound) = (new_id(), self.audio.rate, self.st.click_sound);
        self.hear = Some(Hear { stem, from, ver, since: None });
        self.work("hear", ver, move || Done::Heard(ver, stems::audition(&files, from, 60.0, rate, beat.map(|b| (b, sound)))));
    }
    pub fn heard(&mut self, ver: u64, r: Result<Vec<f32>, Msg>) {
        let Some(h) = self.hear.as_mut().filter(|h| h.ver == ver) else { return };
        match r {
            Ok(v) if !v.is_empty() => {
                h.since = Some(Instant::now());
                self.audio.send(Cmd::Hear(Some(Arc::new(v))));
            }
            Ok(_) => self.hear = None,
            Err(e) => {
                self.hear = None;
                self.say(self.tell(e));
            }
        }
    }
    pub fn stop_hearing(&mut self) {
        if self.hear.take().is_some() {
            self.audio.send(Cmd::Hear(None));
        }
    }
    /// The state of a play button, and seconds into the file while it plays.
    fn hearing(&self, stem: Option<u64>) -> (Option<bool>, Option<f64>) {
        match self.hear.filter(|h| h.stem == stem) {
            Some(Hear { since: None, .. }) => (Some(false), None),
            Some(h) => (Some(true), Some(h.from + self.audio.sh.heard.load(Relaxed).max(0) as f64 / self.audio.rate as f64)),
            None => (None, None),
        }
    }

    // ---------- windows ----------
    pub fn intake_windows(&mut self, ctx: &Context) {
        let over = self.hear.and_then(|h| h.since).is_some_and(|t| t.elapsed().as_secs_f32() > 0.4) && self.audio.sh.heard.load(Relaxed) < 0;
        if over {
            self.hear = None;
        } else if self.playing() {
            self.stop_hearing();
        }
        self.library_window(ctx);
        self.theirs_window(ctx);
        self.intake_window(ctx);
        self.type_form(ctx);
        self.progress(ctx);
    }
    fn progress(&mut self, ctx: &Context) {
        let (pr, read) = match (&self.reading, &self.saving) {
            (Some(r), _) => (r.1.clone(), true),
            (_, Some(s)) => (s.clone(), false),
            _ => return,
        };
        let (d, n) = (pr.done.load(Relaxed), pr.all.load(Relaxed));
        let l = if read { self.t("กำลังฟังและวิเคราะห์ stem", "Listening to your stems") } else { self.t("กำลังเก็บไฟล์เข้าคลังเพลง", "Copying into your library") };
        let mut stop = false;
        egui::Window::new("progress").title_bar(false).resizable(false).order(Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).fixed_size(vec2(340.0, 90.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(l).font(bold(15.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(if n > 0 { format!("{d}/{n}") } else { "…".into() }).color(dim())));
            });
            ui.add_space(4.0);
            ui.add(ProgressBar::new(if n > 0 { d as f32 / n as f32 } else { 0.0 }).desired_width(340.0).desired_height(8.0).fill(GREEN));
            if read {
                ui.add_space(6.0);
                stop = ui.button(self.t("ยกเลิก", "Cancel")).clicked();
            }
        });
        if stop {
            self.stop_reading();
        }
    }
    fn intake_window(&mut self, ctx: &Context) {
        let Some(mut it) = self.intake.take() else { return };
        it.at = it.at.min(it.drafts.len().saturating_sub(1));
        let scr = ctx.content_rect();
        let sz = vec2((scr.width() - 60.0).min(1120.0), (scr.height() - 110.0).min(720.0));
        let mut done = None;
        egui::Window::new("intake")
            .id(Id::new(("intake", sz.x as i32, sz.y as i32)))
            .title_bar(false)
            .resizable(false)
            .default_pos(pos2((scr.width() - sz.x) / 2.0 - 16.0, (scr.height() - sz.y) / 2.0 - 16.0))
            .fixed_size(sz)
            .show(ctx, |ui| done = self.intake_body(ui, sz, &mut it));
        let touched = it.touched;
        self.intake = Some(it);
        match done {
            Some(true) => self.take_in(),
            Some(false) if touched => {
                let m = self.t("ทิ้งการนำเข้านี้? ไฟล์ต้นฉบับของคุณยังอยู่เหมือนเดิม", "Drop this import? Your own files stay as they are");
                self.confirm = Some((m.into(), Confirm::DropIntake));
            }
            Some(false) => self.close_intake(),
            None => {}
        }
    }
    /// Some(true) to import, Some(false) to leave.
    fn intake_body(&mut self, ui: &mut Ui, sz: Vec2, it: &mut Intake) -> Option<bool> {
        let (all, _) = ui.allocate_exact_size(sz, Sense::hover());
        let mut out = None;
        let to = it.to.and_then(|id| self.set.songs.iter().position(|s| s.id == id));
        if to.is_none() {
            it.to = None;
        }
        let locked = to.is_some_and(|i| i == self.cur && self.playing());
        let n: usize = it.drafts.iter().map(|d| d.used().count()).sum();
        let most = match to {
            Some(i) => n + self.set.songs[i].tracks.len(),
            None => it.drafts.iter().map(|d| d.used().count()).max().unwrap_or(0),
        };
        // Cancel, title, Import
        let head = Rect::from_min_size(all.min, vec2(all.width(), 40.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(head).id_salt("head"));
        if key(&mut c, Rect::from_min_size(head.min, vec2(104.0, 38.0)), Icon::None, self.t("ยกเลิก", "Cancel"), ink(), None, true).clicked() {
            out = Some(false);
        }
        line(ui.painter(), head.center(), Align2::CENTER_CENTER, self.t("นำเข้า stem ของคุณ", "Import your stems"), bold(19.0), strong(), head.width() - 300.0);
        let l = match (to, it.drafts.len()) {
            (Some(_), _) => self.tell(msg!("เพิ่ม {n} stem", "Add {n} stem" | "Add {n} stems"; n)),
            (_, 1) => self.t("นำเข้า", "Import").into(),
            (_, k) => self.tell(msg!("นำเข้า {n} เพลง", "Import {n} song" | "Import {n} songs"; n = k)),
        };
        let ok = n > 0 && !locked && most <= stems::MAX_STEMS;
        if key(&mut c, Rect::from_min_size(pos2(head.right() - 150.0, head.top()), vec2(150.0, 38.0)), Icon::None, &l, ink(), ok.then_some(GREEN), ok).clicked() {
            out = Some(true);
        }
        // a new song, or into one that is there
        let bar = Rect::from_min_size(pos2(all.left(), head.bottom() + 8.0), vec2(all.width(), 34.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)).id_salt("dest"));
        if c.selectable_label(to.is_none(), self.t("เป็นเพลงใหม่", "As a new song")).clicked() {
            it.to = None;
        }
        if !self.set.songs.is_empty() && it.drafts.iter().all(|d| d.plan.is_none()) {
            if c.selectable_label(to.is_some(), self.t("เพิ่มเข้าเพลงที่มีอยู่", "Into a song in the setlist")).clicked() && to.is_none() {
                it.to = self.song().map(|s| s.id);
            }
            if let Some(i) = to {
                ComboBox::from_id_salt("to").width(230.0).selected_text(crate::screen::thai::shape(&self.set.songs[i].title)).show_ui(&mut c, |ui| {
                    for s in &self.set.songs {
                        ui.selectable_value(&mut it.to, Some(s.id), crate::screen::thai::shape(&s.title));
                    }
                });
            }
        }
        let warn = if locked {
            self.t("เพลงนี้กำลังเล่นอยู่ หยุดก่อนจึงจะเพิ่มได้", "This song is playing; stop it first")
        } else if most > stems::MAX_STEMS {
            self.t("เล่นได้ไม่เกิน 64 stem ต่อเพลง เอาบางไฟล์ออก", "A song plays up to 64 stems; untick some")
        } else if n == 0 {
            self.t("ติ๊กอย่างน้อย 1 stem", "Tick at least one stem")
        } else {
            ""
        };
        if !warn.is_empty() {
            c.label(RichText::new(warn).color(deep(ORANGE)));
        }
        let mut top = bar.bottom() + 8.0;
        if it.drafts.len() > 1 {
            // one tab for every folder that was chosen
            let q = Rect::from_min_size(pos2(all.left(), top), vec2(all.width(), 38.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(q).id_salt("tabs"));
            let mut drop = None;
            ScrollArea::horizontal().id_salt("tabs").auto_shrink([false, true]).show(&mut c, |ui| {
                ui.horizontal(|ui| {
                    for (k, d) in it.drafts.iter().enumerate() {
                        let name: String = d.title.chars().take(26).collect();
                        if ui.selectable_label(k == it.at, format!("{}. {}", k + 1, crate::screen::thai::shape(&name))).clicked() {
                            it.at = k;
                        }
                        if k == it.at && mini(ui, "×").on_hover_text(self.t("ไม่นำเข้าเพลงนี้", "Leave this song out")).clicked() {
                            drop = Some(k);
                        }
                    }
                });
            });
            if let Some(k) = drop {
                if let Some(p) = &it.drafts.remove(k).plan {
                    crate::library::ableton::clear(p);
                }
                it.touched = true;
            }
            it.at = it.at.min(it.drafts.len() - 1);
            top = q.bottom() + 6.0;
        }
        ui.painter().line_segment([pos2(all.left(), top), pos2(all.right(), top)], stroke(1.0, grey(0x36)));
        let body = Rect::from_min_max(pos2(all.left(), top + 8.0), all.max);
        let lw = if to.is_some() { 0.0 } else { (all.width() * 0.31).clamp(280.0, 330.0) };
        let (at, many) = (it.at, it.drafts.len() > 1);
        if to.is_none() {
            let r = Rect::from_min_size(body.min, vec2(lw, body.height()));
            let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("facts"));
            ScrollArea::vertical().id_salt(("facts", at)).auto_shrink(false).show(&mut c, |ui| {
                ui.set_width(lw - 14.0);
                it.touched |= self.facts(ui, &mut it.drafts[at], &mut it.add, many);
            });
        }
        let r = Rect::from_min_max(pos2(body.left() + lw + if lw > 0.0 { 12.0 } else { 0.0 }, body.top()), body.max);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r).id_salt("stems"));
        let beat = match to {
            Some(i) => self.set.songs[i].tempos[0],
            None => it.drafts[at].tempo(),
        };
        it.touched |= self.stem_list(&mut c, r, &mut it.drafts[at], beat, &it.other);
        out
    }
    /// Left side: what the song is.
    fn facts(&mut self, ui: &mut Ui, d: &mut Draft, add: &mut bool, many: bool) -> bool {
        let w = ui.available_width();
        let all = |d: &Draft| (d.title.clone(), d.artist.clone(), [d.bpm, d.first], [d.num, d.den, d.key], [d.minor, d.skip, d.click, d.guide, d.cover.is_some()]);
        let was = all(d);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let (r, pic) = ui.allocate_exact_size(vec2(92.0, 92.0), Sense::click());
            pic.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, self.t("เลือกรูปปก", "Choose a cover")));
            match &d.cover {
                Some(c) => paint_picture(ui, r, c, Color32::WHITE),
                None => paint_cover(ui, r, self.set.songs.len().max(self.lib.len()), &d.title, Color32::WHITE),
            }
            if pic.hovered() || pic.has_focus() {
                ui.painter().rect_stroke(r, 6.0, stroke(1.5, strong()), StrokeKind::Inside);
            }
            if pic.on_hover_text(self.t("เลือกรูปปก", "Choose a cover")).clicked() {
                self.ask(Pick::Cover(None));
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(self.t("ชื่อเพลง", "Title")).color(dim()).size(12.0));
                typed(ui, &mut d.title, w - 106.0, "", 1);
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if mini(ui, self.t("เลือกรูป…", "Cover…")).clicked() {
                        self.ask(Pick::Cover(None));
                    }
                    if d.cover.is_some() && mini(ui, self.t("เอารูปออก", "Take it off")).clicked() {
                        d.cover = None;
                    }
                });
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("ศิลปิน", "Artist")).color(dim()).size(12.0));
            if !d.artist.is_empty() && mini(ui, self.t("สลับกับชื่อเพลง", "Swap with title")).clicked() {
                std::mem::swap(&mut d.title, &mut d.artist);
            }
        });
        typed(ui, &mut d.artist, w - 4.0, "", 1);
        // what was found
        ui.add_space(8.0);
        let mut again = false;
        Frame::new().fill(tone(Color32::from_rgb(0x1a, 0x1c, 0x1d))).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(w - 26.0);
            ui.horizontal(|ui| {
                let l = if d.plan.as_ref().is_some_and(|p| p.theirs()) { self.t("จาก Playback", "From Playback") } else if d.plan.is_some() { self.t("จากโปรเจกต์ Ableton", "From the Ableton project") } else { self.t("ตรวจพบ", "Detected") };
                ui.label(RichText::new(l).font(bold(13.0)).color(vu()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    again = mini(ui, self.t("ตรวจใหม่", "Again||listen to the files once more")).on_hover_text(self.t("ฟังใหม่จาก stem ที่ติ๊กไว้ แล้วใช้ค่าที่พบ", "Work it out again from the ticked stems")).clicked();
                });
            });
            let mut v = vec![];
            if let Some((_, b, _)) = d.tempo_from {
                v.push(format!("{} BPM", (b * 100.0).round() / 100.0));
            }
            if let Some((_, k, m)) = d.key_from {
                v.push(key_name(k, m));
            }
            match &d.plan {
                Some(p) => v.push(self.tell(msg!("{n} ท่อน", "{n} section" | "{n} sections"; n = p.sections.len()))),
                None => v.push(self.tell(msg!("เสียงแรก {secs} s", "sound at {secs} s", secs = format!("{:.1}", d.sound())))),
            }
            ui.label(RichText::new(v.join("  ·  ")).font(bold(15.0)));
            let (s, c) = match (d.tempo_from.map(|t| t.0), d.key_from.map(|k| k.0)) {
                (None, _) => (self.t("ไม่พบจังหวะที่ชัดเจน ใส่เทมโปเองด้านล่าง", "No clear pulse; enter the tempo below"), deep(ORANGE)),
                (Some(How::Project), Some(How::Project)) => (self.t("เทมโป คีย์ และท่อนมาตามที่ตั้งไว้ใน Playback", "Tempo, key and sections are as they were in Playback"), dim()),
                (Some(How::Project), _) => (self.t("เทมโป ท่อน และการตัดต่อมาจากโปรเจกต์ ส่วนคีย์ประมาณจากเสียง", "Tempo, sections and edits come from the project; key estimated"), dim()),
                (Some(How::Ear), _) => (self.t("ประมาณจากเสียง กดปุ่มเล่นด้านขวาเพื่อฟังเทียบคลิกก่อนใช้จริง", "Estimated by ear: use the play button on the right to check it against a click"), deep(ORANGE)),
                (Some(How::Click), Some(How::Ear)) => (self.t("เทมโปวัดจากแทร็กคลิก ส่วนคีย์ประมาณจากเสียง", "Tempo measured from the click; key estimated"), dim()),
                (Some(How::Click), _) => (self.t("เทมโปวัดจากแทร็กคลิก", "Tempo measured from the click"), dim()),
                (Some(How::Name), _) => (self.t("เทมโปมาจากชื่อไฟล์", "Tempo taken from the file name"), dim()),
            };
            small(ui, s, c);
            if let Some(p) = &d.plan {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for s in &p.sections {
                        let c = kind_color(s.kind);
                        let r = ui.add(Label::new(RichText::new(format!(" {} ", s.abbr())).font(bold(12.0)).color(c).background_color(mix(bg(), c, 0.2))));
                        r.on_hover_text(format!("{} · {}", s.title(), clock(s.start)));
                    }
                });
                for n in &p.notes {
                    ui.add_space(3.0);
                    small(ui, &self.tell(n.clone()), deep(ORANGE));
                }
            }
        });
        if again {
            d.redetect();
        }
        ui.add_space(6.0);
        let (lt, lk, lm, lf) = (self.t("เทมโป", "Tempo"), self.t("คีย์", "Key"), self.t("จังหวะ", "Meter"), self.t("ห้องแรก", "First bar"));
        Grid::new("facts").num_columns(2).spacing(vec2(10.0, 8.0)).show(ui, |ui| {
            ui.label(lt);
            ui.horizontal(|ui| {
                number(ui, &mut d.bpm, 30.0..=300.0, 2, 0.1, " BPM");
                // a group of three heard as one beat is one and a half quarters
                let l = [("÷2", 0.5), ("×2", 2.0), ("÷1.5", 1.0 / 1.5), ("×1.5", 1.5)];
                for (n, k) in l.into_iter().take(if d.tempo().threes() { 4 } else { 2 }) {
                    if ui.add_enabled((30.0..=300.0).contains(&(d.bpm * k)), Button::new(n)).clicked() {
                        d.bpm *= k;
                    }
                }
            });
            ui.end_row();
            ui.label(lk);
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("k").width(64.0).height(400.0).selected_text(key_name(d.key, d.minor)).show_ui(ui, |ui| {
                    for k in 0..12 {
                        ui.selectable_value(&mut d.key, k, key_name(k, d.minor));
                    }
                });
                ui.switch(&mut d.minor, self.t("ไมเนอร์", "Minor"));
            });
            ui.end_row();
            ui.label(lm);
            ComboBox::from_id_salt("m").width(64.0).selected_text(format!("{}/{}", d.num, d.den)).show_ui(ui, |ui| {
                for m in METERS {
                    if ui.selectable_label((d.num, d.den) == m, format!("{}/{}", m.0, m.1)).clicked() {
                        (d.num, d.den) = m;
                    }
                }
            });
            ui.end_row();
            ui.label(lf);
            ui.horizontal(|ui| {
                let b = d.tempo().beat_secs();
                let tip = self.t("เลื่อนทีละ 1 จังหวะ", "One beat earlier or later");
                if ui.add_enabled(d.first - b > -0.02, Button::new("–")).on_hover_text(tip).clicked() {
                    d.first = (d.first - b).max(0.0);
                }
                let end = d.secs().max(0.1);
                number(ui, &mut d.first, 0.0..=end, 3, 0.005, " s");
                if ui.add_enabled(d.first + b < end, Button::new("+")).on_hover_text(tip).clicked() {
                    d.first += b;
                }
            });
            ui.end_row();
        });
        ui.add_space(6.0);
        let s = d.sound();
        if s > 0.05 {
            let l = self.tell(msg!("ข้ามช่วงเงียบ เริ่มเล่นที่ {secs} s", "Start playback at {secs} s", secs = format!("{s:.1}")));
            ui.switch(&mut d.skip, l);
        }
        let has = d.used().any(|s| s.bus == B_CLICK);
        ui.switch(&mut d.click, self.t("ใช้คลิกของแอป", "Built-in click"));
        if has && d.click {
            small(ui, self.t("มี stem คลิกอยู่แล้ว จะได้ยินคลิกซ้อนกัน", "There is a click stem already; you'd hear both"), deep(ORANGE));
        }
        ui.switch(&mut d.guide, self.t("เสียงบอกชื่อท่อน", "Announce sections"));
        title(ui, if many { self.t("ใช้กับทุกเพลงที่นำเข้า", "For every song here") } else { self.t("เมื่อนำเข้าแล้ว", "Once imported") });
        ui.switch(add, self.t("เพิ่มเข้าเซ็ตลิสต์นี้", "Add to this setlist"));
        let l = self.tell(msg!("เก็บสำเนาไฟล์ไว้ในแอป ({size})", "Keep copies in the app ({size})", size = size(d.used().map(|s| s.bytes).sum())));
        ui.switch(&mut self.st.keep_copies, l);
        if !self.st.keep_copies {
            small(ui, self.t("ถ้าย้ายหรือลบไฟล์ต้นฉบับ เพลงนี้จะไม่มีเสียง", "If you move or delete the files, this song goes silent"), deep(ORANGE));
        }
        ui.add_space(8.0);
        was != all(d)
    }
    /// Right side: every stem with its type, name, picture and a way to hear it.
    fn stem_list(&mut self, ui: &mut Ui, r: Rect, d: &mut Draft, beat: Tempo, other: &[String]) -> bool {
        let mut ch = false;
        let len = d.stems.iter().map(|s| s.secs).fold(0.1, f64::max);
        let used = d.used().count();
        let files = |d: &Draft| d.used().map(|s| s.path.clone()).collect::<Vec<_>>();
        // everything together
        let strip = Rect::from_min_size(r.min, vec2(r.width(), 60.0));
        ui.painter().rect_filled(strip, 8.0, tone(Color32::from_rgb(0x1a, 0x1c, 0x1d)));
        let (st, at) = self.hearing(None);
        if play_dot(ui, pos2(strip.left() + 28.0, strip.center().y), 17.0, Id::new("hear all"), self.t("ฟังรวมกับคลิก", "Hear it with a click"), st) {
            if st.is_some() {
                self.stop_hearing();
            } else if used > 0 {
                self.listen_to(None, (beat.time - beat.beat_secs()).max(0.0), files(d), Some(beat));
            }
        }
        let wr = Rect::from_min_max(strip.min + vec2(56.0, 23.0), strip.max - vec2(12.0, 5.0));
        let mut sum = vec![0u16; stems::DOTS];
        for s in d.used().filter(|s| s.bus != B_CLICK && s.bus != B_GUIDE) {
            for (i, o) in sum.iter_mut().enumerate() {
                let k = (i as f64 / stems::DOTS as f64 * len / s.secs.max(0.01) * s.wave.len() as f64) as usize;
                *o += (s.wave.get(k).copied().unwrap_or(0) as f32 * s.peak.min(1.0)) as u16;
            }
        }
        let top = sum.iter().copied().max().unwrap_or(1).max(1) as u32;
        let sum: Vec<u8> = sum.into_iter().map(|v| (v as u32 * 255 / top) as u8).collect();
        let x = |t: f64| wr.left() + (t / len).clamp(0.0, 1.0) as f32 * wr.width();
        let p = ui.painter().clone();
        paint_wave(&p, wr, &sum, grey(0x9a));
        line(&p, pos2(wr.left(), strip.top() + 12.0), Align2::LEFT_CENTER, self.t("ฟังรวมกับคลิก · แตะบนคลื่นเสียงเพื่อฟังจากจุดนั้น", "Hear it with a click · tap the wave to listen from there"), plain(12.0), dim(), wr.width() - 60.0);
        line(&p, pos2(wr.right(), strip.top() + 12.0), Align2::RIGHT_CENTER, &clock(len), plain(12.0), dim(), 60.0);
        p.line_segment([pos2(x(beat.time), wr.top() - 2.0), pos2(x(beat.time), wr.bottom() + 2.0)], stroke(1.5, GREEN));
        if let Some(t) = at {
            p.line_segment([pos2(x(t), wr.top() - 2.0), pos2(x(t), wr.bottom() + 2.0)], stroke(2.0, strong()));
        }
        let w = ui.interact(wr, Id::new("wave all"), Sense::click());
        if let Some(m) = w.interact_pointer_pos().filter(|_| w.clicked() && used > 0) {
            self.listen_to(None, ((m.x - wr.left()) / wr.width()).clamp(0.0, 0.98) as f64 * len, files(d), Some(beat));
        }
        // heading and tools
        let bar = Rect::from_min_size(pos2(r.left(), strip.bottom() + 8.0), vec2(r.width(), 34.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)).id_salt("tools"));
        c.label(RichText::new(format!("{}  {used}/{}", self.t("Stem", "Stem"), d.stems.len())).font(bold(16.0)));
        c.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(RichText::new(self.t("+ เพิ่มไฟล์…", "+ Add files…")).color(strong())).clicked() {
                self.ask(Pick::More);
            }
            if ui.button(self.t("เรียงตามชนิด", "Sort by type")).clicked() {
                d.sort();
                ch = true;
            }
            let every = d.stems.iter().all(|s| s.on || s.bad.is_some());
            if ui.button(if every { self.t("ไม่เลือกเลย", "None||tick no stem") } else { self.t("เลือกทั้งหมด", "All||tick every stem") }).clicked() {
                d.stems.iter_mut().for_each(|s| s.on = !every && s.bad.is_none());
                ch = true;
            }
        });
        let mut low = r.bottom();
        if !other.is_empty() {
            low -= 20.0;
            let l = self.tell(msg!("ข้ามไฟล์ที่ไม่ใช่เสียง: {files}", "Not audio, left out: {files}", files = other.join(", ")));
            line(&p, pos2(r.left(), r.bottom() - 8.0), Align2::LEFT_CENTER, &l, plain(11.5), dim(), r.width());
        }
        let list = Rect::from_min_max(pos2(r.left(), bar.bottom() + 6.0), pos2(r.right(), low));
        let mut c = ui.new_child(UiBuilder::new().max_rect(list).id_salt("list"));
        let (mut del, mut moved, mut told) = (None, None, false);
        ScrollArea::vertical().id_salt("stems").auto_shrink(false).show(&mut c, |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(list.width() - 12.0, d.stems.len() as f32 * ROW), Sense::hover());
            for k in 0..d.stems.len() {
                let q = Rect::from_min_size(area.min + vec2(0.0, k as f32 * ROW), vec2(area.width(), ROW - 4.0));
                if !ui.is_rect_visible(q) {
                    continue;
                }
                let (c, x) = self.stem_row(ui, q, &mut d.stems[k], len);
                ch |= c;
                told |= c && d.stems[k].bus == B_CLICK;
                if x {
                    del = Some(k);
                }
                // drag the grip to put it elsewhere
                let g = ui.interact(Rect::from_min_size(q.min, vec2(20.0, q.height())), Id::new(("grip", d.stems[k].id)), Sense::drag());
                for y in [-5.0, 0.0, 5.0] {
                    ui.painter().line_segment([pos2(q.left() + 6.0, q.center().y + y), pos2(q.left() + 15.0, q.center().y + y)], stroke(1.5, if g.hovered() || g.dragged() { ink() } else { grey(0x55) }));
                }
                if let Some(m) = g.interact_pointer_pos().filter(|_| g.dragged()) {
                    let to = (((m.y - area.top()) / ROW) as i64).clamp(0, d.stems.len() as i64 - 1) as usize;
                    if to != k {
                        moved = Some((k, to));
                    }
                }
                g.on_hover_cursor(CursorIcon::Grab);
            }
        });
        if let Some((a, b)) = moved {
            let s = d.stems.remove(a);
            d.stems.insert(b, s);
            ch = true;
        } else if let Some(k) = del {
            let s = d.stems.remove(k);
            if self.hear.is_some_and(|h| h.stem == Some(s.id)) {
                self.stop_hearing();
            }
            stems::mark_copies(&mut d.stems);
            ch = true;
        }
        // a file that turns out to be the click says more than any guess
        if told && d.tempo_from.is_none_or(|t| t.0 != How::Click) && d.used().any(|s| s.bus == B_CLICK && s.click.is_some()) {
            d.redetect();
        }
        ch
    }
    /// One stem. Returns whether it changed and whether it goes.
    fn stem_row(&mut self, ui: &mut Ui, r: Rect, s: &mut Stem, len: f64) -> (bool, bool) {
        let look = kit::look(&s.kind, s.bus, &self.st.types, self.st.lang);
        let (y, bad) = (r.center().y, s.bad.is_some());
        let mut ch = false;
        ui.painter().rect_filled(r, 7.0, if s.on { mix(tone(Color32::from_rgb(0x23, 0x25, 0x27)), look.color, 0.09) } else { tone(Color32::from_rgb(0x20, 0x22, 0x23)) });
        // in or out
        let b = Rect::from_center_size(pos2(r.left() + 34.0, y), Vec2::splat(20.0));
        let t = ui.interact(b.expand(4.0), Id::new(("on", s.id)), if bad { Sense::hover() } else { Sense::click() });
        t.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, !bad, s.on, &s.name));
        let p = ui.painter().clone();
        p.rect(b, 5.0, if s.on { accent() } else { face() }, stroke(1.0, if s.on { accent() } else { grey(if bad { 0x34 } else { 0x5a }) }), StrokeKind::Inside);
        if s.on {
            tick(&p, b.center());
        }
        if t.has_focus() {
            p.rect_stroke(b, 5.0, stroke(1.5, strong()), StrokeKind::Outside);
        }
        if t.clicked() {
            s.on = !s.on;
            ch = true;
        }
        // type
        kit::badge(&p, pos2(r.left() + 66.0, y), 15.0, &look);
        let q = Rect::from_min_max(pos2(r.left() + 88.0, y - 15.0), pos2(r.left() + 226.0, y + 15.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(q).id_salt(("type", s.id)));
        match type_menu(&mut c, "type", 128.0, &look, &s.kind, &self.st.types, self.st.lang, self.t("+ สร้างชนิดใหม่…", "+ New type…")) {
            Chosen::Type(k, bus) => {
                (s.kind, s.bus) = (k, bus);
                ch = true;
            }
            Chosen::Make => self.new_type(s.id),
            Chosen::No => {}
        }
        // name, with what to know about the file under it
        let warn = if let Some(e) = &s.bad {
            Some((self.tell(e.clone()), deep(RED)))
        } else if let Some(o) = &s.same {
            Some((self.tell(msg!("เสียงซ้ำกับ {name}", "Same as {name}", name = o)), deep(ORANGE)))
        } else if s.peak < 0.0005 {
            Some((self.t("ไม่มีเสียงในไฟล์นี้", "Nothing on it").into(), deep(ORANGE)))
        } else if s.mute {
            Some((self.t("ปิดเสียงไว้ใน Ableton จึง Mute ไว้", "Off in Ableton, so it comes in muted").into(), deep(ORANGE)))
        } else if s.bus == B_REF && !self.st.reference {
            Some((self.t("แทร็กอ้างอิง ปิดเสียงไว้ก่อน", "Reference: silent for now").into(), dim()))
        } else if s.peak >= 0.999 {
            Some((self.t("ดังสุดเพดาน อาจมีเสียงแตก", "At full level; may be distorted").into(), dim()))
        } else if len - s.secs > 0.5 && s.bus != B_CLICK {
            Some((self.tell(msg!("สั้นกว่าเพลง {secs} s", "Shorter than the song by {secs} s", secs = format!("{:.0}", len - s.secs))), dim()))
        } else {
            None
        };
        let nw = ((r.width() - 420.0) * 0.45).clamp(110.0, 210.0);
        let q = Rect::from_min_size(pos2(r.left() + 230.0, if warn.is_some() { r.top() + 1.0 } else { y - 15.0 }), vec2(nw, 30.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(q).id_salt(("name", s.id)));
        ch |= typed(&mut c, &mut s.name, nw, "", 1).on_hover_text(s.path.file_name().unwrap_or_default().to_string_lossy()).changed();
        if let Some((w, c)) = warn {
            let width = if bad { r.width() - 280.0 } else { nw };
            line(&p, pos2(q.left() + 4.0, r.bottom() - 7.5), Align2::LEFT_CENTER, &w, plain(11.0), c, width);
        }
        let gone = ui.interact(Rect::from_center_size(pos2(r.right() - 16.0, y), vec2(26.0, 30.0)), Id::new(("gone", s.id)), Sense::click());
        gone.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "×"));
        p.text(gone.rect.center(), Align2::CENTER_CENTER, "×", plain(18.0), if gone.hovered() { deep(RED) } else { dim() });
        if gone.has_focus() {
            p.rect_stroke(gone.rect, 5.0, stroke(1.5, strong()), StrokeKind::Inside);
        }
        if bad {
            return (ch, gone.clicked());
        }
        // hear it
        let (st, at) = self.hearing(Some(s.id));
        let px = q.right() + 24.0;
        if play_dot(ui, pos2(px, y), 13.0, Id::new(("play", s.id)), self.t("ฟังไฟล์นี้", "Hear this file"), st) {
            if st.is_some() {
                self.stop_hearing();
            } else {
                // from just before it starts to sound
                self.listen_to(Some(s.id), (s.quiet - 0.3).max(0.0), vec![s.path.clone()], None);
            }
        }
        let wr = Rect::from_min_max(pos2(px + 22.0, r.top() + 6.0), pos2(r.right() - 82.0, r.bottom() - 6.0));
        line(&p, pos2(r.right() - 32.0, y - 8.0), Align2::RIGHT_CENTER, &clock(s.secs), plain(12.0), ink(), 46.0);
        line(&p, pos2(r.right() - 32.0, y + 8.0), Align2::RIGHT_CENTER, if s.ch == 1 { self.t("mono", "mono") } else { self.t("stereo", "stereo") }, plain(10.5), dim(), 46.0);
        if wr.width() > 20.0 {
            let me = Rect::from_min_size(wr.min, vec2(wr.width() * (s.secs / len) as f32, wr.height()));
            paint_wave(&p, me, &s.wave, if s.on { mix(deep(look.color), Color32::WHITE, 0.15) } else { grey(0x4c) });
            if let Some(t) = at {
                let x = me.left() + (t / s.secs.max(0.01)).min(1.0) as f32 * me.width();
                p.line_segment([pos2(x, wr.top()), pos2(x, wr.bottom())], stroke(2.0, strong()));
            }
            let w = ui.interact(me, Id::new(("wave", s.id)), Sense::click());
            if let Some(m) = w.interact_pointer_pos().filter(|_| w.clicked()) {
                self.listen_to(Some(s.id), ((m.x - me.left()) / me.width().max(1.0)).clamp(0.0, 0.98) as f64 * s.secs, vec![s.path.clone()], None);
            }
        }
        (ch, gone.clicked())
    }
}
