//! Editing strips and the windows for songs, setlists and settings.
mod about;
mod bench;
mod check;
mod edit;
mod first;
mod lists;
mod metro;
mod settings;
mod song;

pub use about::About;
pub use lists::{found, NewList};
pub use edit::{beat_near, nudge, where_is};
use crate::app::*;
use crate::model::*;
use crate::screen::ui::*;
use eframe::egui::{self, *};

/// Saved by number, shown by name.
fn clicks_by_name() -> Vec<(usize, &'static str)> {
    let mut l: Vec<_> = CLICK_SOUNDS.into_iter().enumerate().collect();
    l.sort_by_key(|x| x.1);
    l
}
fn heading(ui: &mut Ui, s: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(s).font(bold(14.0)).color(strong()));
    ui.add_space(1.0);
}
fn note(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(12.0).color(dim()));
}

impl App {
    pub fn windows(&mut self, ctx: &Context) {
        // a question about the metronome belongs in its own window when that is open
        let there = !ctx.embed_viewports() && self.metro_win;
        if !there || !matches!(self.confirm, Some((_, Confirm::MetroHere))) {
            self.question(ctx);
        }
        self.metro_window(ctx);
        if self.stage {
            return;
        }
        self.first_window(ctx);
        self.song_window(ctx);
        self.bare_window(ctx);
        self.list_window(ctx);
        self.new_list_window(ctx);
        self.check_window(ctx);
        self.bench_window(ctx);
        self.settings_window(ctx);
        self.intake_windows(ctx);
        self.about_window(ctx);
    }
    /// Asks before something that can't be taken back.
    fn question(&mut self, ctx: &Context) {
        if let Some((text, c)) = self.confirm.clone() {
            let m = Modal::new(Id::new("confirm")).show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(RichText::new(crate::screen::thai::shape(&text)).size(17.0));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.add_sized([150.0, 38.0], Button::new(self.t("ไม่ใช่", "Cancel"))).clicked() {
                        self.confirm = None;
                    }
                    if ui.add_sized([150.0, 38.0], Button::new(RichText::new(self.t("ใช่", "Yes")).color(Color32::WHITE)).fill(Color32::from_rgb(0xb3, 0x2a, 0x22))).clicked() {
                        self.confirm = None;
                        self.confirmed(c);
                    }
                });
            });
            if m.should_close() {
                self.confirm = None;
            }
        }
    }
    fn window(&self, ctx: &Context, title: &str, id: &str, w: f32) -> egui::Window<'static> {
        egui::Window::new(RichText::new(crate::screen::thai::shape(title)).font(bold(17.0))).id(Id::new(id)).collapsible(false).default_width(w).default_pos(pos2((ctx.content_rect().width() - w) / 2.0 - 16.0, 96.0)).max_height(640.0).resizable(true)
    }
}
