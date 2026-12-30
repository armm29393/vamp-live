//! What a new person is asked before anything else: which language, dark or light, and whether to be shown around.
use super::*;
use crate::screen::theme;

const WIDE: f32 = 580.0;
const PAD: f32 = 28.0;
const GAP: f32 = 8.0;
/// The picture of a tone, in the shape of the ones for the skins, and the card it lies on.
const PIC: Vec2 = vec2(176.0, 109.0);
const CARD: Vec2 = vec2(188.0, 147.0);
/// This many languages in a row.
const ROW: usize = 4;

/// The skin in use as it looks in a theme. Two of them stand for "as the computer is": the one in use on the left.
fn tone_sample(p: &Painter, r: Rect, skin: usize, l: [usize; 2]) {
    for (k, x) in [(l[0], r.left()..=r.center().x), (l[1], r.center().x..=r.right())] {
        let p = p.with_clip_rect(Rect::from_x_y_ranges(x, r.y_range()).intersect(p.clip_rect()));
        theme::dressed_as(k, || skin_sample(&p, r, skin));
    }
}

impl App {
    /// The person has answered. It isn't asked again.
    fn greeted(&mut self, around: bool) {
        (self.hello, self.st.greeted) = (false, true);
        if around {
            self.start_tour();
        }
    }
    pub(super) fn first_window(&mut self, ctx: &Context) {
        if !self.hello {
            return;
        }
        // whoever drops songs in right away knows what to do
        if ctx.input(|i| !i.raw.dropped_files.is_empty()) {
            return self.greeted(false);
        }
        let v = &ctx.style().visuals;
        let frame = Frame::new().fill(v.window_fill).corner_radius(18.0).stroke(v.window_stroke).shadow(v.window_shadow).inner_margin(Margin::same(PAD as i8));
        // the screen behind it shows at once what is chosen, so it isn't hidden much
        let m = Modal::new(Id::new("first")).frame(frame).backdrop_color(Color32::from_black_alpha(90));
        let mut answer = None;
        m.show(ctx, |ui| {
            ui.set_width(WIDE);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(self.t("ก่อนเริ่มใช้", "Before you start")).font(bold(24.0)).color(strong()));
            ui.add_space(20.0);
            // whoever can't read the language in use finds their own
            ui.label(RichText::new("Language / ภาษา").color(dim()));
            ui.add_space(GAP);
            let l = self.langs.clone();
            let (r, _) = ui.allocate_exact_size(vec2(WIDE, l.len().div_ceil(ROW) as f32 * (34.0 + GAP) - GAP), Sense::hover());
            let w = (WIDE - GAP * (ROW - 1) as f32) / ROW as f32;
            for (k, l) in l.into_iter().enumerate() {
                let q = Rect::from_min_size(r.min + vec2((k % ROW) as f32 * (w + GAP), (k / ROW) as f32 * (34.0 + GAP)), vec2(w, 34.0));
                if key(ui, q, Icon::None, l.name(), ink(), (self.st.lang == l).then_some(accent()), true).clicked() {
                    self.st.lang = l;
                    self.name_blank();
                }
            }
            ui.add_space(20.0);
            ui.label(RichText::new(self.t("โทนสี", "Tone||dark or light")).color(dim()));
            ui.add_space(GAP);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                let (now, other) = if self.is_dark() { (self.st.theme, self.st.theme_light) } else { (self.st.theme_light, self.st.theme) };
                for (t, l) in self.tones() {
                    let (r, resp) = ui.allocate_exact_size(CARD, Sense::click());
                    let on = self.st.tone == t;
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, l));
                    super::settings::chosen(ui, r, on, &resp);
                    let pic = match t {
                        Tone::Auto => [now, other],
                        Tone::Dark => [self.st.theme; 2],
                        Tone::Light => [self.st.theme_light; 2],
                    };
                    tone_sample(ui.painter(), Rect::from_min_size(r.min + vec2(6.0, 6.0), PIC), self.st.skin, pic);
                    fit(ui.painter(), pos2(r.center().x, r.bottom() - 16.0), Align2::CENTER_CENTER, l, plain(14.0), if on { strong() } else { dim() }, r.width() - 14.0);
                    if resp.clicked() {
                        self.st.tone = t;
                    }
                }
            });
            ui.add_space(12.0);
            ui.label(RichText::new(self.t("สีอื่นและการจัดหน้าจอแบบอื่นอยู่ใน ตั้งค่า > หน้าตา", "Other colours and layouts are in Settings > Look")).size(13.0).color(dim()));
            ui.add_space(24.0);
            let (r, _) = ui.allocate_exact_size(vec2(WIDE, 40.0), Sense::hover());
            if key(ui, r.with_max_x(r.left() + 226.0), Icon::None, self.t("ข้าม เคยใช้แล้ว", "Skip, I've used it before"), dim(), None, true).clicked() {
                answer = Some(false);
            }
            if key(ui, r.with_min_x(r.right() - 190.0), Icon::None, self.t("ดูวิธีใช้", "Show me around"), ink(), Some(accent()), true).clicked() {
                answer = Some(true);
            }
        });
        let press = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if answer.is_none() {
            answer = if press(Key::Escape) { Some(false) } else if press(Key::Enter) { Some(true) } else { None };
        }
        if let Some(around) = answer {
            self.greeted(around);
        }
    }
}
