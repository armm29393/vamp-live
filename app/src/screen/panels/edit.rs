//! The strip for editing sections and cues: MIDI, voice and automation.
use super::*;
use crate::screen::ui::fades::curve_icon;

fn kind_menu(ui: &mut Ui, salt: impl std::hash::Hash, kind: &mut Kind, lang: Lang) -> bool {
    let was = *kind;
    let name = |k: Kind| lang.meaning(k.words()).map_or(k.title().into(), |m| format!("{} · {m}", k.title()));
    ComboBox::from_id_salt(salt).width(150.0).height(420.0).selected_text(name(*kind)).show_ui(ui, |ui| {
        for k in KINDS {
            ui.selectable_value(kind, k, RichText::new(name(k)).color(kind_color(k)));
        }
    });
    *kind != was
}
/// The beat nearest to a timeline point, as section and seconds into it.
pub fn beat_near(s: &Song, t: f64) -> Option<(u64, f64)> {
    let (i, off) = s.locate(t);
    let sec = s.sections.get(i)?;
    let at = sec.start + off;
    let b = s.beats().into_iter().map(|b| b.0).filter(|b| *b >= sec.start - 1e-6 && *b < sec.end - 1e-6);
    let b = b.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(sec.start);
    Some((sec.id, (b - sec.start).max(0.0)))
}
/// Moves a cue by beats, across section borders if needed.
pub fn nudge(s: &Song, sec: u64, off: f64, beats: f64) -> Option<(u64, f64)> {
    let i = s.sections.iter().position(|x| x.id == sec)?;
    let step = s.tempo_at(s.sections[i].start + off).beat_secs() * beats;
    let t = s.section_start(i) + off + step;
    if t < -1e-6 || t >= s.map_len() {
        return None;
    }
    let (i, off) = s.locate(t.max(0.0) + 1e-7);
    Some((s.sections[i].id, (off - 1e-7).max(0.0)))
}
pub fn where_is(s: &Song, sec: u64, off: f64) -> String {
    let Some(x) = s.sections.iter().find(|x| x.id == sec) else { return "?".into() };
    let t = s.tempo_at(x.start + off);
    // a section cut inside a bar goes on counting that bar
    let first = s.beats().iter().find(|b| (b.0 - x.start).abs() < 1e-3).map_or(0, |b| b.1 as u32);
    let n = (off / t.beat_secs() + 0.01).floor() as u32 + first;
    let at = format!("{}.{}", n / t.num as u32 + 1, n % t.num as u32 + 1);
    if s.unnamed() { at } else { format!("{} · {at}", x.title()) }
}
fn target_name(s: &Song, st: &Settings, t: Target) -> String {
    let tr = |id: u64| s.tracks.iter().find(|t| t.id == id).map(|t| t.name.clone()).unwrap_or("?".into());
    match t {
        Target::Track(id) => tr(id),
        Target::TrackMute(id) => format!("{} M", tr(id)),
        Target::Bus(b) => st.bus_names[b.min(NBUS - 1)].clone(),
        Target::BusMute(b) => format!("{} M", st.bus_names[b.min(NBUS - 1)]),
        Target::Master => "Master".into(),
        Target::PadOn => "Pad".into(),
        Target::MidiMute => "MIDI M".into(),
    }
}
/// A section as a block that can be picked up: grip dots, then its name, or its letters when narrow.
fn block(p: &Painter, r: Rect, x: &Section, chosen: bool, hot: bool, playing: bool) {
    let col = kind_color(x.kind);
    let fill = mix(band(), col, if chosen { 0.42 } else if hot { 0.32 } else { 0.2 });
    let edge = if chosen { stroke(2.0, accent()) } else { stroke(1.0, mix(band(), col, 0.6)) };
    p.rect(r, 6.0, fill, edge, StrokeKind::Inside);
    let grip = veil(if hot || chosen { 170 } else { 80 });
    for gx in [8.0, 12.0] {
        for gy in [-5.0, 0.0, 5.0] {
            p.circle_filled(pos2(r.left() + gx, r.center().y + gy), 1.2, grip);
        }
    }
    let name = if r.width() < 74.0 { x.abbr() } else { x.title() };
    let c = pos2((r.left() + 16.0 + r.right()) / 2.0, r.center().y);
    fit(p, c, Align2::CENTER_CENTER, &name, if chosen { bold(13.5) } else { plain(13.5) }, strong(), r.width() - 24.0);
    if playing {
        p.rect_filled(Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 5.0), pos2(r.right() - 6.0, r.bottom() - 2.5)), 1.0, GREEN);
    }
}
/// One of the song's two fades, for its keys in the strip.
struct Fade {
    out: bool,
    name: &'static str,
    long: String,
    on: bool,
    curve: Curve,
}
/// What was pressed: longer or shorter, or another shape.
enum FadeKey {
    By(i32),
    Shape(Curve),
}
const SHAPE_KEY: f32 = 54.0;
/// The room the keys of one fade take, which stay on one line.
fn fade_wide(ui: &Ui, f: &Fade) -> f32 {
    let wide = |t: &str| ui.painter().layout_no_wrap(crate::screen::thai::shape(t), plain(14.0), ink()).size().x;
    let (gap, pad) = (ui.spacing().item_spacing.x, ui.spacing().button_padding.x);
    wide(f.name) + wide(&f.long) + wide(" – ") + wide(" + ") + pad * 4.0 + gap * 4.0 + SHAPE_KEY + 2.0
}
fn fade_keys(ui: &mut Ui, l: &[Fade], lang: Lang) -> Option<(bool, FadeKey)> {
    let mut hit = None;
    for f in l {
        ui.allocate_ui_with_layout(vec2(fade_wide(ui, f), 30.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(f.name);
            for (t, d) in [(" – ", -1), (" + ", 1)] {
                if d > 0 {
                    ui.label(RichText::new(&f.long).color(if f.on { ink() } else { dim() }));
                }
                if ui.button(t).clicked() {
                    hit = Some((f.out, FadeKey::By(d)));
                }
            }
            if let Some(c) = shape_key(ui, f, lang) {
                hit = Some((f.out, FadeKey::Shape(c)));
            }
        });
    }
    hit
}
/// A key with a picture of the fade's shape on it, which opens a menu of all of them. Without a fade there is nothing to shape.
fn shape_key(ui: &mut Ui, f: &Fade, lang: Lang) -> Option<Curve> {
    let name = |c: Curve| lang.words(c.words());
    let (r, b) = ui.allocate_exact_size(vec2(SHAPE_KEY, 30.0), if f.on { Sense::click() } else { Sense::hover() });
    let what = lang.t("รูปทรงของเฟด", "Shape of the fade");
    b.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, f.on, format!("{} · {what}", f.name)));
    let v = if f.on { *ui.style().interact(&b) } else { ui.visuals().widgets.inactive };
    let col = if f.on { ink() } else { grey(0x62) };
    let p = ui.painter();
    p.rect(r, v.corner_radius, v.weak_bg_fill, v.bg_stroke, StrokeKind::Inside);
    curve_icon(p, Rect::from_min_size(r.min + vec2(11.0, 8.0), vec2(20.0, 14.0)), f.curve, f.out, col);
    let c = pos2(r.right() - 12.0, r.center().y);
    p.add(Shape::convex_polygon(vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)], col, Stroke::NONE));
    if !f.on {
        return None;
    }
    let b = b.on_hover_text(crate::screen::thai::shape(&format!("{what}: {}", name(f.curve))));
    let mut to = None;
    Popup::menu(&b).show(|ui| {
        for c in CURVES {
            let (q, b) = ui.allocate_exact_size(vec2(210.0, 36.0), Sense::click());
            b.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, c == f.curve, name(c)));
            let p = ui.painter();
            if b.hovered() {
                p.rect_filled(q, 6.0, veil(14));
            }
            curve_icon(p, Rect::from_center_size(pos2(q.left() + 26.0, q.center().y), vec2(30.0, 18.0)), c, f.out, ink());
            line(p, pos2(q.left() + 54.0, q.center().y), Align2::LEFT_CENTER, name(c), plain(14.5), ink(), 124.0);
            if c == f.curve {
                icon(p, Icon::Select, pos2(q.right() - 16.0, q.center().y), 8.0, accent());
            }
            if b.clicked() {
                to = Some(c);
            }
        }
    });
    to
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cues_snap_and_move_by_beats() {
        let mut s = Song { duration: 16.0, ..Default::default() };
        s.make_whole_map();
        s.add_section_at(8.0, Kind::Verse, 1).unwrap();
        let (sec, off) = beat_near(&s, 8.6).unwrap();
        assert_eq!((sec, off), (s.sections[1].id, 0.5));
        assert_eq!(where_is(&s, sec, 2.5), "Verse 1 · 2.2");
        // cut on the third beat of a bar, it goes on with that beat
        s.trim_section(1, 2, 0).unwrap();
        assert_eq!((where_is(&s, sec, 0.0), where_is(&s, sec, 1.0)), ("Verse 1 · 1.3".into(), "Verse 1 · 2.1".into()));
        s.trim_section(1, -2, 0).unwrap();
        let (a, b) = nudge(&s, sec, 0.0, -1.0).unwrap();
        assert!(a == s.sections[0].id && (b - 7.5).abs() < 1e-5);
        assert!(nudge(&s, s.sections[0].id, 0.0, -1.0).is_none());
    }
}

impl App {
    pub fn edit_strip(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, 0.0, tone(Color32::from_rgb(0x1a, 0x1c, 0x1d)));
        let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 8.0))).id_salt("edit"));
        c.set_clip_rect(r);
        if self.song().is_none() {
            return;
        }
        ScrollArea::vertical().id_salt("strip").auto_shrink(false).show(&mut c, |ui| match self.edit {
            Edit::Sections => self.edit_sections(ui),
            Edit::Midi => self.edit_midi(ui),
            Edit::Auto => self.edit_auto(ui),
            Edit::Voice => self.edit_voice(ui),
            _ => {}
        });
    }
    fn edit_sections(&mut self, ui: &mut Ui) {
        let lang = self.st.lang;
        let now = self.now();
        let Some(id) = self.song().map(|s| s.id) else { return };
        let i = self.sel_sec.and_then(|x| self.song().and_then(|s| s.sections.iter().position(|y| y.id == x)));
        let mut go = self.section_row(ui, i);
        // the ends of the song: how long the music takes to come in, or to go out
        let fades: Vec<Fade> = self.song().zip(i).map_or(vec![], |(s, i)| {
            let ways = [(false, self.t("เฟดเข้า", "Fade in")), (true, self.t("เฟดออก", "Fade out"))];
            ways.into_iter().filter(|w| s.fade_room(w.0).is_some_and(|r| r.0 == i)).map(|(out, name)| Fade { out, name, long: self.fade_text(s, out, s.fade(out)), on: s.fade(out) > 0.0, curve: s.fade_curves[out as usize] }).collect()
        });
        let (mut fade, mut faded) = (None, false);
        ui.horizontal_wrapped(|ui| {
            match i {
                Some(i) => go = self.move_keys(ui, i).or(go),
                None => note(ui, self.t("ลากท่อนด้านบนเพื่อย้ายที่ หรือแตะเพื่อแก้ไข", "Drag a section above to move it, or tap it to edit")),
            }
            if ui.add_enabled(self.can_undo(), Button::new(self.t("เลิกทำ", "Undo"))).clicked() {
                self.undo(true);
            }
            ui.separator();
            let key = Id::new("new_kind");
            let mut k = ui.data(|d| d.get_temp::<Kind>(key)).unwrap_or(Kind::Verse);
            if kind_menu(ui, "new", &mut k, lang) {
                ui.data_mut(|d| d.insert_temp(key, k));
            }
            if ui.button(self.t("+ แบ่งท่อนที่หัวอ่าน", "+ Split at playhead")).clicked() {
                let s = self.song_mut().unwrap();
                let n = s.sections.iter().filter(|x| x.kind == k).map(|x| x.num).max();
                let num = match k {
                    Kind::Verse | Kind::Chorus | Kind::Bridge => n.unwrap_or(0) + 1,
                    _ => n.map(|n| n.max(1) + 1).unwrap_or(0),
                };
                match s.add_section_at(now, k, num) {
                    Ok(()) => {
                        let e = s.locate(now).0;
                        let near = s.sections.get(e + 1).filter(|x| x.kind == k && x.num == num).or(s.sections.get(e)).map(|x| x.id);
                        self.sel_sec = near;
                    }
                    Err(e) => self.say(self.tell(e)),
                }
            }
            if ui.button(self.t("คืนค่าเดิม", "Reset to original")).clicked() {
                let m = self.t("ยกเลิกการเรียงท่อนทั้งหมดของเพลงนี้?", "Undo every section change in this song?");
                self.confirm = Some((m.into(), Confirm::ResetMap(id)));
            }
            // where there is room left, so that the row below stays as it is
            if ui.available_size_before_wrap().x > fades.iter().map(|f| fade_wide(ui, f) + 8.0).sum::<f32>() {
                faded = true;
                fade = fade_keys(ui, &fades, lang);
            }
        });
        if let Some((from, to)) = go {
            return self.move_section(from, to);
        }
        // undo may have taken the section away
        let Some(i) = i.filter(|i| self.song().is_some_and(|s| s.sections.get(*i).map(|x| x.id) == self.sel_sec)) else { return };
        let labels = [
            self.t("ทำซ้ำ", "Duplicate"),
            self.t("รวมกับท่อนถัดไป", "Join with next"),
            self.t("ลบ", "Delete"),
            self.t("ตัดหน้า", "Trim front"),
            self.t("ตัดท้าย", "Trim end"),
            self.t("วนไม่จบ", "Infinite"),
            self.t("เสียงไกด์", "Voice guide"),
            self.t("นับเข้าเมื่อวน", "Count in on loop"),
            self.t("เลขท่อน", "Number"),
            self.t("ทีละ", "by"),
        ];
        let mut msg = None;
        let mut gone = false;
        let far = self.t("ท่อนถัดไปไม่ได้อยู่ติดกันในเพลงต้นฉบับ", "The next section isn't its neighbour in the recording");
        let short = self.t("ตัดได้ไม่เกินความยาวเพลง และต้องเหลืออย่างน้อย 1 จังหวะ", "It has to stay inside the song and keep one beat");
        let units = [self.t("ห้อง", "Bar"), self.t("จังหวะ", "Beat")];
        let mut by_beat = self.trim_beats;
        let long = self.song().map(|s| (s.sections[i].start, s.sections[i].end)).map(|(a, b)| self.long(a, b)).unwrap_or_default();
        let long = self.tell(msg!("ยาว {long}", "Length: {long}", long));
        let mut cut = None;
        let s = self.song_mut().unwrap();
        ui.horizontal_wrapped(|ui| {
            let mut k = s.sections[i].kind;
            if kind_menu(ui, "kind", &mut k, lang) {
                s.sections[i].kind = k;
            }
            ui.label(labels[8]);
            count(ui, &mut s.sections[i].num, 0..=20);
            if ui.button(labels[0]).clicked() {
                s.duplicate_section(i);
            }
            if ui.button(labels[1]).clicked() && !s.combine_with_next(i) {
                msg = Some(far);
            }
            for (l, front) in [(labels[3], true), (labels[4], false)] {
                ui.label(l);
                for (t, d) in [(" – ", -1), (" + ", 1)] {
                    if ui.button(t).clicked() {
                        let x = &s.sections[i];
                        let n = d * if by_beat { 1 } else { s.tempo_at(if front { x.start + 1e-3 } else { x.end - 1e-3 }).num as i32 };
                        cut = Some(s.trim_section(i, if front { n } else { 0 }, if front { 0 } else { n }));
                    }
                }
            }
            // what one press takes away
            ui.label(labels[9]);
            for (k, l) in units.into_iter().enumerate() {
                ui.selectable_value(&mut by_beat, k == 1, l);
            }
            note(ui, &long);
            let x = &mut s.sections[i];
            ui.switch(&mut x.infinite, labels[5]);
            ui.switch(&mut x.guide, labels[6]);
            ui.switch(&mut x.count_in, labels[7]);
            if ui.add_enabled(s.sections.len() > 1, Button::new(RichText::new(labels[2]).color(deep(RED)))).clicked() {
                s.remove_section(i);
                gone = true;
            }
            if !faded {
                fade = fade_keys(ui, &fades, lang);
            }
        });
        match fade.filter(|_| !gone) {
            Some((out, FadeKey::By(by))) => s.step_fade(out, by * if by_beat { 1 } else { s.tempo_at(s.sections[i].start + 1e-3).num as i32 }),
            Some((out, FadeKey::Shape(c))) => {
                self.new_step();
                if let Some(s) = self.song_mut() {
                    s.fade_curves[out as usize] = c;
                }
            }
            None => {}
        }
        if gone {
            self.sel_sec = None;
        }
        self.trim_beats = by_beat;
        match cut {
            Some(None) => msg = Some(short),
            Some(Some(n)) => self.cues_gone(n),
            None => {}
        }
        if let Some(m) = msg {
            self.say(m);
        }
    }
    /// Every section as a block, in playing order. A block is dragged to its new place or tapped to choose it.
    fn section_row(&mut self, ui: &mut Ui, sel: Option<usize>) -> Option<(usize, usize)> {
        let l = self.song()?.sections.clone();
        let (n, playing, here) = (l.len(), self.playing(), self.elem());
        let step = (ui.available_width() / n as f32).clamp(50.0, 150.0);
        let mut go = None;
        ScrollArea::horizontal().id_salt("order").auto_shrink([false, true]).scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(step * n as f32, 42.0), Sense::hover());
            let seen = ui.clip_rect();
            let chosen = Id::new("order_at");
            if ui.data(|d| d.get_temp::<Option<u64>>(chosen)) != Some(self.sel_sec) {
                ui.data_mut(|d| d.insert_temp(chosen, self.sel_sec));
                if let Some(i) = sel {
                    ui.scroll_to_rect(Rect::from_min_size(pos2(area.left() + i as f32 * step, area.top()), vec2(step, 42.0)).expand2(vec2(step, 0.0)), None);
                }
            }
            let slot = |k: f32| Rect::from_min_size(pos2(area.left() + k * step, area.top() + 1.0), vec2(step - 5.0, 40.0));
            let mut held = None;
            let mut seen_as = vec![];
            for (i, x) in l.iter().enumerate() {
                let b = ui.interact(slot(i as f32), Id::new(("order", x.id)), Sense::click_and_drag());
                b.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, sel == Some(i), x.title()));
                if b.dragged() || b.drag_stopped() {
                    held = b.interact_pointer_pos().map(|m| (i, m, b.drag_stopped()));
                } else if b.clicked() {
                    self.sel_sec = Some(x.id);
                    if !playing {
                        let t = self.song().map_or(0.0, |s| s.section_start(i));
                        self.bring(t);
                    }
                }
                if b.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                }
                seen_as.push((b.hovered(), b.has_focus()));
            }
            // where it would land; let go well away from the row and nothing moves
            let to = held.map(|(i, m, _)| {
                let near = m.y > area.top() - 50.0 && m.y < area.bottom() + 50.0;
                ui.ctx().set_cursor_icon(if near { CursorIcon::Grabbing } else { CursorIcon::NoDrop });
                if near { (((m.x - area.left()) / step).max(0.0) as usize).min(n - 1) } else { i }
            });
            // the others make room, so the row already looks the way it will be
            for (i, x) in l.iter().enumerate() {
                let k = match (held, to) {
                    (Some((h, ..)), Some(to)) if i == h => to,
                    (Some((h, ..)), Some(to)) if i > h && i <= to => i - 1,
                    (Some((h, ..)), Some(to)) if i < h && i >= to => i + 1,
                    _ => i,
                };
                let at = ui.ctx().animate_value_with_time(Id::new(("order at", x.id)), k as f32, 0.12);
                if held.is_some_and(|h| h.0 == i) {
                    ui.painter().rect(slot(k as f32), 6.0, shade(110), stroke(1.5, veil(120)), StrokeKind::Inside);
                    continue;
                }
                let (hot, focus) = seen_as[i];
                block(ui.painter(), slot(at), x, sel == Some(i), hot && held.is_none(), playing && here == i);
                if focus {
                    ui.painter().rect_stroke(slot(at).shrink(3.0), 4.0, stroke(1.0, strong()), StrokeKind::Inside);
                }
            }
            let (Some((i, m, done)), Some(to)) = (held, to) else { return };
            if done {
                go = (to != i).then_some((i, to));
                return;
            }
            // a long row runs along under the hand
            for (edge, d) in [(seen.left() + 30.0 - m.x, 8.0), (m.x - seen.right() + 30.0, -8.0)] {
                if edge > 0.0 {
                    ui.scroll_with_delta_animation(vec2(d, 0.0), style::ScrollAnimation::none());
                    ui.ctx().request_repaint();
                }
            }
            block(ui.painter(), Rect::from_center_size(pos2(m.x, area.center().y), vec2(step - 5.0, 40.0)), &l[i], true, true, false);
        });
        go
    }
    /// Two large keys that say where the chosen section would go.
    fn move_keys(&mut self, ui: &mut Ui, i: usize) -> Option<(usize, usize)> {
        let l: Vec<String> = self.song()?.sections.iter().map(|x| x.title()).collect();
        let first = i.checked_sub(1).map(|k| (k, self.tell(msg!("ย้ายไปก่อน {section}", "Move before {section}", section = l[k]))));
        let last = l.get(i + 1).map(|t| (i + 1, self.tell(msg!("ย้ายไปหลัง {section}", "Move after {section}", section = t))));
        let ends = [self.t("อยู่หน้าสุดแล้ว", "Already first"), self.t("อยู่ท้ายสุดแล้ว", "Already last")];
        let mut go = None;
        for (k, (to, end)) in [first, last].into_iter().zip(ends).enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(218.0, 34.0), Sense::hover());
            let b = ui.interact(r, Id::new(("move", k)), if to.is_some() { Sense::click() } else { Sense::hover() });
            let on = to.is_some();
            let text = to.as_ref().map_or(end, |t| t.1.as_str());
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, text));
            let base = if on { mix(face(), accent(), if b.is_pointer_button_down_on() { 0.15 } else if b.hovered() { 0.45 } else { 0.28 }) } else { face() };
            let ink = if on { strong() } else { grey(0x62) };
            let p = ui.painter();
            plate(p, r, base, if on { mix(face(), accent(), 0.85) } else { hair() }, 5.0);
            let d = if k == 0 { 1.0 } else { -1.0 };
            fit(p, r.center() + vec2(d * 9.0, 0.0), Align2::CENTER_CENTER, text, plain(14.0), ink, r.width() - 46.0);
            if on {
                icon(p, if k == 0 { Icon::Prev } else { Icon::Next }, pos2(if k == 0 { r.left() + 16.0 } else { r.right() - 16.0 }, r.center().y), 8.0, ink);
            }
            if b.has_focus() {
                p.rect_stroke(r, 5.0, stroke(1.5, strong()), StrokeKind::Inside);
            }
            if b.clicked() {
                go = to.map(|t| (i, t.0));
            }
        }
        go
    }
    /// A stretch of the recording in bars and beats: "3 bars 2 beats".
    pub fn long(&self, a: f64, b: f64) -> String {
        self.song().map_or(String::new(), |s| self.long_in(s, a, b))
    }
    pub fn long_in(&self, s: &Song, a: f64, b: f64) -> String {
        let (bars, beats) = s.bars_in(a, b);
        let l = [(bars, msg!("{n} ห้อง", "{n} bar" | "{n} bars"; n = bars as usize)), (beats, msg!("{n} จังหวะ", "{n} beat" | "{n} beats"; n = beats as usize))];
        l.into_iter().filter(|x| x.0 > 0).map(|x| self.tell(x.1)).collect::<Vec<_>>().join(" ")
    }
    /// Says that a cut has taken cues with it.
    pub fn cues_gone(&mut self, n: usize) {
        if n > 0 {
            let m = msg!("คิว {n} จุดที่อยู่ในส่วนที่ตัดถูกลบไปด้วย กดเลิกทำเพื่อเอากลับมา", "The cue in the part that was cut went with it. Undo brings it back" | "{n} cues in the part that was cut went with it. Undo brings them back"; n);
            self.say(self.tell(m));
        }
    }
    /// Moves a section, keeps it chosen and in sight, and says what happened.
    pub fn move_section(&mut self, from: usize, to: usize) {
        self.new_step();
        let Some(s) = self.song_mut() else { return };
        s.move_section(from, to);
        let name = |k: usize| s.sections.get(k).map(|x| x.title());
        let (Some(it), next) = (name(to), name(to + 1)) else { return };
        let (id, at) = (s.sections[to].id, s.section_start(to));
        self.sel_sec = Some(id);
        if !self.playing() {
            self.bring(at);
        }
        let m = match next {
            Some(next) => msg!("ย้าย {section} ไปก่อน {next} แล้ว", "Moved {section} before {next}", section = it, next),
            None => msg!("ย้าย {section} ไปท้ายสุดแล้ว", "Moved {section} to the end", section = it),
        };
        self.say(self.tell(m));
    }
    fn edit_midi(&mut self, ui: &mut Ui) {
        let now = self.now();
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("คิว MIDI", "MIDI cues")).font(bold(15.0)));
            if ui.button(self.t("+ เพิ่มที่หัวอ่าน", "+ Add at playhead")).clicked() {
                let s = self.song_mut().unwrap();
                if let Some((sec, off)) = beat_near(s, now) {
                    let c = MidiCue { id: new_id(), section: sec, offset: off, bus: 0, kind: MidiKind::Note, a: 60, b: 127, text: String::new(), not_in_loop: false };
                    let id = c.id;
                    s.midi.push(c);
                    self.sel_midi = Some(id);
                }
            }
            if ui.button(self.t("คัดลอกทั้งท่อน", "Copy section's cues")).clicked() {
                let e = self.elem();
                let s = self.song().unwrap();
                let sec = s.sections[e].id;
                self.clip = s.midi.iter().filter(|c| c.section == sec).cloned().collect();
                let m = self.tell(msg!("คัดลอกแล้ว {n}", "Copied {n}", n = self.clip.len()));
                self.say(m);
            }
            if !self.clip.is_empty() && ui.button(self.t("วางในท่อนนี้", "Paste here")).clicked() {
                let e = self.elem();
                let clip = self.clip.clone();
                let s = self.song_mut().unwrap();
                let (sec, len) = (s.sections[e].id, s.sections[e].len());
                s.midi.extend(clip.into_iter().filter(|c| c.offset < len).map(|c| MidiCue { id: new_id(), section: sec, ..c }));
            }
            let mut mute = self.st.midi_mute;
            if ui.switch(&mut mute, self.t("ปิด MIDI ทั้งหมด", "Mute all MIDI")).changed() {
                self.st.midi_mute = mute;
            }
            if self.sel_midi.is_none() {
                note(ui, self.t("แตะสามเหลี่ยมสีม่วงใต้เวฟฟอร์มเพื่อแก้ไข", "Tap a purple triangle under the waveform to edit it"));
            }
        });
        let Some(i) = self.sel_midi.and_then(|x| self.song().and_then(|s| s.midi.iter().position(|c| c.id == x))) else { return };
        let l = [
            self.t("โน้ต", "Note"),
            self.t("ปล่อยโน้ต", "Note off"),
            self.t("ค่า", "Value"),
            self.t("ข้อความเตือนความจำ", "Label"),
            self.t("ข้ามเมื่อวนซ้ำ", "Skip on repeats"),
            self.t("ลบ", "Delete"),
        ];
        let mut del = false;
        let s = self.song_mut().unwrap();
        let pos = where_is(s, s.midi[i].section, s.midi[i].offset);
        ui.horizontal_wrapped(|ui| {
            let mut mv = 0.0;
            if ui.button(" ‹ ").clicked() {
                mv = -1.0;
            }
            ui.label(RichText::new(pos).color(vu()));
            if ui.button(" › ").clicked() {
                mv = 1.0;
            }
            if mv != 0.0 {
                if let Some((sec, off)) = nudge(s, s.midi[i].section, s.midi[i].offset, mv) {
                    s.midi[i].section = sec;
                    s.midi[i].offset = off;
                }
            }
            let c = &mut s.midi[i];
            ComboBox::from_id_salt("mbus").width(100.0).selected_text(MIDI_BUSES[c.bus.min(7)]).show_ui(ui, |ui| {
                for (k, n) in MIDI_BUSES.iter().enumerate() {
                    ui.selectable_value(&mut c.bus, k, *n);
                }
            });
            let name = |k: MidiKind| match k {
                MidiKind::Note => l[0],
                MidiKind::NoteOff => l[1],
                MidiKind::Cc => "CC",
                MidiKind::Program => "Program",
            };
            ComboBox::from_id_salt("mkind").width(90.0).selected_text(name(c.kind)).show_ui(ui, |ui| {
                for k in [MidiKind::Note, MidiKind::NoteOff, MidiKind::Cc, MidiKind::Program] {
                    ui.selectable_value(&mut c.kind, k, name(k));
                }
            });
            count(ui, &mut c.a, 0..=127);
            if matches!(c.kind, MidiKind::Note | MidiKind::NoteOff) {
                // middle C written as C3, as in most stage gear
                note(ui, &format!("{}{}", KEYS[c.a as usize % 12], c.a as i32 / 12 - 2));
            }
            if c.kind != MidiKind::Program {
                ui.label(l[2]);
                count(ui, &mut c.b, 0..=127);
            }
            typed(ui, &mut c.text, 150.0, l[3], 1);
            ui.switch(&mut c.not_in_loop, l[4]);
            del = ui.button(RichText::new(l[5]).color(deep(RED))).clicked();
        });
        if del {
            s.midi.remove(i);
            self.sel_midi = None;
        }
    }
    fn edit_voice(&mut self, ui: &mut Ui) {
        let now = self.now();
        let lang = self.st.lang;
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("เสียงบอกคิว", "Voice cues")).font(bold(15.0)));
            if ui.button(self.t("+ เพิ่มที่หัวอ่าน", "+ Add at playhead")).clicked() {
                // the word used last is often wanted again
                let say = self.song().and_then(|s| s.voice.last()).map_or("Build".into(), |c| c.say.clone());
                let s = self.song_mut().unwrap();
                if let Some((section, offset)) = beat_near(s, now) {
                    let c = VoiceCue { id: new_id(), section, offset, say, not_in_loop: false };
                    let id = c.id;
                    s.voice.push(c);
                    self.sel_voice = Some(id);
                }
            }
            note(
                ui,
                match self.sel_voice {
                    None => self.t("แตะสามเหลี่ยมสีฟ้าใต้เวฟฟอร์มเพื่อแก้ไข", "Tap a blue triangle under the waveform to edit it"),
                    _ => self.t("เสียงพูดตรงจุดที่วาง ควรวางก่อนถึงจุดจริงราว 2 ห้อง", "Spoken right where it stands: put it about two bars ahead"),
                },
            );
        });
        let Some(i) = self.sel_voice.and_then(|x| self.song().and_then(|s| s.voice.iter().position(|c| c.id == x))) else { return };
        let l = [self.t("ฟังเสียง", "Listen"), self.t("ข้ามเมื่อวนซ้ำ", "Skip on repeats"), self.t("ลบ", "Delete")];
        let still = !self.playing();
        let (mut del, mut hear) = (false, false);
        let s = self.song_mut().unwrap();
        let pos = where_is(s, s.voice[i].section, s.voice[i].offset);
        ui.horizontal_wrapped(|ui| {
            let mut mv = 0.0;
            if ui.button(" ‹ ").clicked() {
                mv = -1.0;
            }
            ui.label(RichText::new(pos).color(vu()));
            if ui.button(" › ").clicked() {
                mv = 1.0;
            }
            if mv != 0.0 {
                if let Some((sec, off)) = nudge(s, s.voice[i].section, s.voice[i].offset, mv) {
                    s.voice[i].section = sec;
                    s.voice[i].offset = off;
                }
            }
            let c = &mut s.voice[i];
            let name = |w: &str| CUE_WORDS.iter().find(|x| x.1 == w).and_then(|x| lang.meaning(*x)).map_or(w.into(), |m| format!("{w} · {m}"));
            ComboBox::from_id_salt("word").width(250.0).height(420.0).selected_text(name(&c.say)).show_ui(ui, |ui| {
                for Words(_, w) in CUE_WORDS {
                    ui.selectable_value(&mut c.say, w.to_string(), name(w));
                }
            });
            hear = ui.add_enabled(still, Button::new(l[0])).clicked();
            ui.switch(&mut c.not_in_loop, l[1]);
            del = ui.button(RichText::new(l[2]).color(deep(RED))).clicked();
        });
        if hear {
            let w = self.song().map(|s| s.voice[i].say.clone()).unwrap_or_default();
            if let Some(v) = self.voices.cues.get(w.as_str()).cloned() {
                self.audio.send(crate::sound::engine::Cmd::Say(v));
            }
        }
        if del {
            self.song_mut().unwrap().voice.remove(i);
            self.sel_voice = None;
        }
    }
    fn edit_auto(&mut self, ui: &mut Ui) {
        let now = self.now();
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.t("ออโตเมชัน", "Automation")).font(bold(15.0)));
            if ui.button(self.t("+ เพิ่มที่หัวอ่าน", "+ Add at playhead")).clicked() {
                let s = self.song_mut().unwrap();
                if let Some((sec, off)) = beat_near(s, now) {
                    let n = s.autos.len() + 1;
                    let c = AutoCue { id: new_id(), section: sec, offset: off, name: format!("Cue {n}"), beats: 4, items: vec![] };
                    let id = c.id;
                    s.autos.push(c);
                    self.sel_auto = Some(id);
                }
            }
            if self.clip_auto.is_some() && ui.button(self.t("วางที่หัวอ่าน", "Paste at playhead")).clicked() {
                let c = self.clip_auto.clone().unwrap();
                let s = self.song_mut().unwrap();
                if let Some((sec, off)) = beat_near(s, now) {
                    let c = AutoCue { id: new_id(), section: sec, offset: off, ..c };
                    self.sel_auto = Some(c.id);
                    self.song_mut().unwrap().autos.push(c);
                }
            }
            if !self.taken.is_empty() && ui.button(self.t("คืนค่าตามออโตเมชัน", "Resync to automation")).clicked() {
                self.taken.clear();
            }
            note(
                ui,
                match self.sel_auto {
                    None => self.t("แตะสามเหลี่ยมสีส้มใต้เวฟฟอร์มเพื่อแก้ไข", "Tap an orange triangle under the waveform to edit it"),
                    _ => self.t("ขยับเฟดเดอร์หรือปุ่มปิดเสียงในมิกเซอร์ เพื่อบันทึกลงคิวนี้", "Move faders or mutes in the mixer to store them here"),
                },
            );
        });
        let Some(i) = self.sel_auto.and_then(|x| self.song().and_then(|s| s.autos.iter().position(|c| c.id == x))) else { return };
        let l = [
            self.t("ใช้เวลา (จังหวะ)", "Over beats"),
            self.t("คัดลอก", "Copy"),
            self.t("เสร็จ", "Done"),
            self.t("ลบ", "Delete"),
            self.t("แพดเปิด", "Pad on"),
            self.t("แพดปิด", "Pad off"),
            self.t("ปิด MIDI", "MIDI mute"),
            self.t("เปิด MIDI", "MIDI on"),
        ];
        let st = self.st.clone();
        let (mut del, mut done, mut copy) = (false, false, None);
        let s = self.song_mut().unwrap();
        let pos = where_is(s, s.autos[i].section, s.autos[i].offset);
        ui.horizontal_wrapped(|ui| {
            let mut mv = 0.0;
            if ui.button(" ‹ ").clicked() {
                mv = -1.0;
            }
            ui.label(RichText::new(pos).color(vu()));
            if ui.button(" › ").clicked() {
                mv = 1.0;
            }
            if mv != 0.0 {
                if let Some((sec, off)) = nudge(s, s.autos[i].section, s.autos[i].offset, mv) {
                    s.autos[i].section = sec;
                    s.autos[i].offset = off;
                }
            }
            typed(ui, &mut s.autos[i].name, 120.0, "", 1);
            ui.label(l[0]);
            count(ui, &mut s.autos[i].beats, 0..=64);
            for (t, a, b) in [(Target::PadOn, l[4], l[5]), (Target::MidiMute, l[6], l[7])] {
                for (v, n) in [(1.0, a), (0.0, b)] {
                    let has = s.autos[i].items.iter().any(|x| x.0 == t && x.1 == v);
                    if ui.selectable_label(has, n).clicked() {
                        s.autos[i].items.retain(|x| x.0 != t);
                        if !has {
                            s.autos[i].items.push((t, v));
                        }
                    }
                }
            }
            let items: Vec<_> = s.autos[i].items.iter().map(|x| (x.0, format!("{} {}  ×", target_name(s, &st, x.0), if matches!(x.0, Target::Track(_) | Target::Bus(_) | Target::Master) { format!("{:.0}", x.1 * 100.0) } else if x.1 > 0.5 { "✔".into() } else { "–".into() }))).collect();
            for (t, n) in items {
                if ui.button(RichText::new(n).color(deep(ORANGE))).clicked() {
                    s.autos[i].items.retain(|x| x.0 != t);
                }
            }
            if ui.button(l[1]).clicked() {
                copy = Some(s.autos[i].clone());
            }
            done = ui.button(l[2]).clicked();
            del = ui.button(RichText::new(l[3]).color(deep(RED))).clicked();
        });
        if del {
            s.autos.remove(i);
        }
        if del || done {
            self.sel_auto = None;
        }
        if copy.is_some() {
            self.clip_auto = copy;
        }
    }
}
