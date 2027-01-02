#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Vamp Live: plays multitrack songs live. Free, and everything stays on this computer.
mod app;
mod bench;
mod library;
mod model;
#[cfg(test)]
mod monkey;
mod screen;
mod sound;
mod system;

use app::{keeper::Keeper, App};
use eframe::egui::{self, *};
use screen::{swipe, thai};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use system::{icon, menu, quit};

/// Picture mode: draw for a while, save the window, leave.
struct Shot {
    path: PathBuf,
    frames: u32,
    start: Instant,
    asked: bool,
    /// the app is meant to stay busy
    still: bool,
    /// parts of the app to open first, and when they were
    views: Vec<String>,
    opened: Option<u32>,
}
struct Root {
    keeper: Arc<Keeper>,
    shot: Option<Shot>,
    /// the window's close button is off
    locked: bool,
    /// the fonts read for other languages so far
    far: Vec<usize>,
    /// which icon the app has now, none before it was given one
    icon: Option<usize>,
    /// when the computer was last asked whether it is dark
    sky: Option<Instant>,
    pace: Pace,
    #[cfg(debug_assertions)]
    fail: Fail,
}
/// A window that is seen waits for the screen before each picture. One behind another app doesn't, and would draw hundreds
/// a second for nobody.
struct Pace {
    last: Instant,
    /// pictures that came sooner than any screen asks for them, less the others
    rushed: u8,
}
impl Pace {
    fn new() -> Pace {
        Pace { last: Instant::now(), rushed: 0 }
    }
    /// Is it time to slow down? Asked once for each picture. A few in a hurry are nothing unusual.
    fn unseen(&mut self, now: Instant) -> bool {
        let soon = now.duration_since(self.last) < Duration::from_millis(3);
        self.last = now;
        self.rushed = if soon { (self.rushed + 1).min(11) } else { self.rushed.saturating_sub(1) };
        self.rushed > 10
    }
}

const SUKHUMVIT: &str = "/System/Library/Fonts/Supplemental/SukhumvitSet.ttc";
/// Fonts of tens of megabytes, read only once a language needs them: (code, where they are).
type Far = (&'static str, &'static [(&'static str, u32)]);
const FAR: [Far; 3] = [
    ("ja", &[("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0), ("C:\\Windows\\Fonts\\YuGothR.ttc", 0), ("C:\\Windows\\Fonts\\meiryo.ttc", 0)]),
    ("zh-Hant", &[("/System/Library/Fonts/STHeiti Light.ttc", 0), ("C:\\Windows\\Fonts\\msjh.ttc", 0)]),
    ("zh", &[("/System/Library/Fonts/Hiragino Sans GB.ttc", 0), ("C:\\Windows\\Fonts\\msyh.ttc", 0)]),
];
fn far(code: &str) -> Option<usize> {
    let code = if matches!(code, "zh-TW" | "zh-HK" | "zh-MO") { "zh-Hant" } else { code };
    FAR.iter().position(|f| code == f.0 || code.strip_prefix(f.0).is_some_and(|r| r.starts_with('-')))
}
/// `more` are places in `FAR`, the most wanted first.
fn fonts(more: &[usize]) -> FontDefinitions {
    // Sukhumvit Set and the app's own Thai font both have the ready-made forms `thai::shape` asks for
    thai::FORMS.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut f = FontDefinitions::default();
    let mut add = |name: &str, paths: &[(&str, u32)]| -> bool {
        for (p, i) in paths {
            if let Ok(b) = std::fs::read(p) {
                let mut d = FontData::from_owned(b);
                d.index = *i;
                f.font_data.insert(name.into(), d.into());
                return true;
            }
        }
        false
    };
    let sans = add("sans", &[("/System/Library/Fonts/HelveticaNeue.ttc", 0), ("C:\\Windows\\Fonts\\segoeui.ttf", 0)]);
    let sans_b = add("sans-b", &[("/System/Library/Fonts/HelveticaNeue.ttc", 1), ("C:\\Windows\\Fonts\\segoeuib.ttf", 0)]);
    let thai = add("thai", &[(SUKHUMVIT, 2)]);
    let thai_b = add("thai-b", &[(SUKHUMVIT, 4)]);
    // Korean names in the language list
    let ko = add("ko", &[("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0), ("C:\\Windows\\Fonts\\malgun.ttf", 0)]);
    let more: Vec<&str> = more.iter().map(|k| FAR[*k]).filter(|f| add(f.0, f.1)).map(|f| f.0).collect();
    // the app's own, wherever Sukhumvit Set is missing: the same Thai on every computer
    if !(thai && thai_b) {
        f.font_data.insert("thai".into(), FontData::from_static(include_bytes!("../assets/font/thai.ttf")).into());
        f.font_data.insert("thai-b".into(), FontData::from_static(include_bytes!("../assets/font/thai-bold.ttf")).into());
    }
    let base = f.families[&FontFamily::Proportional].clone();
    let pick = |l: &[(bool, &str)]| -> Vec<String> { l.iter().filter(|x| x.0).map(|x| x.1).chain(more.iter().copied()).map(String::from).chain(base.clone()).collect() };
    f.families.insert(FontFamily::Proportional, pick(&[(sans, "sans"), (true, "thai"), (ko, "ko")]));
    f.families.insert(FontFamily::Name("bold".into()), pick(&[(sans_b, "sans-b"), (true, "thai-b"), (true, "thai"), (ko, "ko")]));
    f
}
fn style(ctx: &Context) {
    ctx.set_fonts(fonts(&[]));
    ctx.set_theme(Theme::Dark);
    // two taps may be this far apart, as on a phone; a section changes this way in the middle of a show
    ctx.options_mut(|o| o.input_options.max_double_click_delay = 0.35);
    ctx.all_styles_mut(|s| {
        for (t, z) in [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Heading, 18.0), (TextStyle::Small, 11.0)] {
            s.text_styles.insert(t, FontId::proportional(z));
        }
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.window_margin = Margin::same(16);
        s.visuals.window_corner_radius = CornerRadius::same(12);
        s.visuals.menu_corner_radius = CornerRadius::same(10);
    });
}

impl Root {
    fn of(keeper: Arc<Keeper>, shot: Option<Shot>) -> Root {
        Root {
            keeper,
            shot,
            locked: false,
            far: vec![],
            icon: None,
            sky: None,
            pace: Pace::new(),
            #[cfg(debug_assertions)]
            fail: Fail(std::env::var("LIVESTEMS_FAIL").ok().filter(|_| !FAILED.swap(true, std::sync::atomic::Ordering::Relaxed))),
        }
    }
    /// The language in use needs its letters, and so do the names of all of them while they are there to choose from.
    fn letters(&mut self, ctx: &Context, app: &App) {
        let names = app.langs.iter().filter(|_| app.settings_win || app.hello).filter_map(|l| far(l.code()));
        let mut want: Vec<usize> = far(app.st.lang.code()).into_iter().chain(names).chain(self.far.iter().copied()).collect();
        // Japanese and Chinese draw some of the same letters differently: the one in use comes first
        let mut once = std::collections::HashSet::new();
        want.retain(|k| once.insert(*k));
        if want != self.far {
            ctx.set_fonts(fonts(&want));
            self.far = want;
        }
    }
    /// The app is as dark as the computer, unless the person wants it otherwise, and the edge of its window as dark as the app.
    fn tone(&mut self, ctx: &Context, app: &mut App) {
        if self.sky.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.sky = Some(Instant::now());
            if let Some(dark) = system::dark(ctx) {
                app.follow(dark);
            }
        }
        screen::theme::edge(ctx, app.is_dark(), false);
    }
}
impl eframe::App for Root {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // the show is kept going by the keeper, which waits for the app no longer than it has to (`app/keeper.rs`)
        let keeper = self.keeper.clone();
        let mut held = keeper.app();
        let app = &mut *held;
        #[cfg(debug_assertions)]
        let after = self.fail.before(ctx, app);
        self.letters(ctx, app);
        if !app.quiet {
            self.tone(ctx, app);
        }
        app.draw(ctx);
        bench::drawn();
        let quick = self.shot.is_some() || app.live_now();
        let unseen = self.pace.unseen(Instant::now()) && self.shot.is_none();
        ctx.request_repaint_after(Duration::from_millis(match (quick, app.st.power_saver) {
            _ if unseen => 50,
            (_, true) if self.shot.is_none() => 50,
            (true, _) => 16,
            // still often enough to answer a pedal or the phone at once
            _ => 33,
        }));
        // closing by accident would stop the band: the button is off while something plays,
        // and other ways to close the window ask first
        if app.heard_now() != self.locked {
            self.locked = !self.locked;
            ctx.send_viewport_cmd(ViewportCommand::EnableButtons { close: !self.locked, minimized: true, maximize: true });
        }
        let mut leave = ctx.input(|i| i.viewport().close_requested()) && !app.quit_ok && self.shot.is_none();
        if leave {
            app.autosave(true);
        }
        if !app.quiet {
            if self.icon != Some(app.st.icon) {
                self.icon = Some(app.st.icon);
                icon::wear(ctx, app.st.icon);
            }
            if menu::about() {
                // the menu bar is there while the window is put away as well
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                app.open_about();
            }
            quit::watch(&app.audio.sh);
            quit::unsaved(app.unsaved() && !app.quit_ok);
            let refused = quit::refused();
            leave |= refused && !app.heard_now() && app.unsaved();
            if refused && app.heard_now() {
                let m = if app.metro_on() {
                    app.t("เมโทรนอมเปิดอยู่ หยุดก่อนจึงจะปิดแอปได้", "The metronome is on. Stop it before quitting.")
                } else if app.playing() {
                    app.t("เพลงกำลังเล่นอยู่ หยุดเพลงก่อนจึงจะปิดแอปได้", "A song is playing. Stop it before quitting.")
                } else {
                    app.t("แพดเล่นอยู่ ปิดแพดก่อนจึงจะปิดแอปได้", "A pad is playing. Turn it off before quitting.")
                };
                app.say(m);
            }
        }
        if leave && (app.heard_now() || app.unsaved()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let m = if app.metro_on() {
                app.t("เมโทรนอมเปิดอยู่ ปิดแอปเลยไหม?", "The metronome is on. Quit anyway?")
            } else if app.playing() {
                app.t("เพลงกำลังเล่นอยู่ ปิดแอปเลยไหม?", "A song is playing. Quit anyway?")
            } else if app.heard_now() {
                app.t("แพดเล่นอยู่ ปิดแอปเลยไหม?", "A pad is playing. Quit anyway?")
            } else {
                app.t("ยังบันทึกงานล่าสุดไม่ได้ ถ้าปิดตอนนี้ สิ่งที่เพิ่งแก้จะหาย ปิดเลยไหม?", "Your latest changes couldn't be saved. Quitting now loses them. Quit anyway?")
            };
            app.confirm = Some((m.into(), app::Confirm::Quit));
            // the metronome's window may be in front
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if app.quit_ok {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if let Some(s) = &mut self.shot {
            ctx.request_repaint();
            s.frames += 1;
            let calm = s.still || (app.busy.is_empty() && (app.due().is_none() || app.cleared.is_some()));
            let late = s.start.elapsed() > Duration::from_secs(20);
            // one after the other, since a later one may need what an earlier one opened
            if calm && !app.set.songs.is_empty() && (s.opened.is_none() || !s.views.is_empty()) {
                s.opened = Some(s.frames);
                if !s.views.is_empty() {
                    let v = s.views.remove(0);
                    // this one stays as it is
                    s.still |= v == "getting";
                    app.preview(&v);
                }
            }
            // what a view asked for has to arrive first
            if !calm {
                s.opened = s.opened.map(|_| s.frames);
            }
            let shown = s.opened.is_some_and(|f| s.frames >= f + 60);
            if !s.asked && s.frames >= 120 && (shown || late) {
                s.asked = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
            }
            let img = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = img {
                let r = save_png(&s.path, &img);
                if let Err(e) = &r {
                    eprintln!("couldn't save the picture: {e}");
                }
                std::process::exit(r.is_err() as i32);
            }
            if s.start.elapsed() > Duration::from_secs(40) {
                eprintln!("the window never gave a picture");
                std::process::exit(1);
            }
        }
        #[cfg(debug_assertions)]
        {
            drop(held);
            after();
        }
    }
}
/// How many windows are opened, one after the other breaking down, before the show goes on without any.
const WINDOWS: u32 = 4;

fn save_png(p: &std::path::Path, img: &ColorImage) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(p)?), img.size[0] as u32, img.size[1] as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header()?;
    let px: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    w.write_image_data(&px)?;
    w.finish()?;
    Ok(())
}

/// Things going wrong on purpose, three seconds into a song, to see what becomes of the show: `LIVESTEMS_FAIL=draw` breaks one
/// picture and `always` every one from then on, `hang` has the window stop for 20 s in the middle of a picture, `stall`
/// between two. `paint` breaks what comes after the drawing, where nothing of ours can catch it; for that one the window
/// library has to be built as in a release: `cargo build --config 'profile.dev.package.winit.debug-assertions=false'`.
#[cfg(debug_assertions)]
struct Fail(Option<String>);
/// Only the first window fails.
#[cfg(debug_assertions)]
static FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(debug_assertions)]
impl Fail {
    fn before(&mut self, ctx: &Context, app: &App) -> impl FnOnce() + use<> {
        let due = app.playing() && app.now() > 3.0;
        let what = self.0.clone().filter(|_| due).unwrap_or_default();
        if due && what != "always" {
            self.0 = None;
        }
        let long = || std::thread::sleep(Duration::from_secs(20));
        match what.as_str() {
            "draw" | "always" => screen::falls::trip::after(30),
            "hang" => long(),
            "paint" => {
                let f = eframe::egui_glow::CallbackFn::new(|_, _| panic!("a mistake on purpose, after the drawing"));
                ctx.debug_painter().add(PaintCallback { rect: ctx.content_rect(), callback: Arc::new(f) });
            }
            _ => {}
        }
        move || {
            if what == "stall" {
                long();
            }
        }
    }
}

fn main() -> eframe::Result {
    #[cfg(windows)]
    system::win::fine_timing();
    let args: Vec<String> = std::env::args().collect();
    let shot = match args.iter().position(|a| a == "--screenshot") {
        Some(i) => match args.get(i + 1) {
            Some(p) => Some(PathBuf::from(p)),
            None => {
                eprintln!("--screenshot needs a file name");
                std::process::exit(2);
            }
        },
        None => None,
    };
    // started by the app itself, to find out whether this computer is up to a show
    let job = bench::job();
    let quiet = shot.is_some() || job.is_some();
    if !quiet {
        model::move_in();
        model::finish_reset(&model::data_dir());
        system::notes::begin(model::data_dir().join("problems.txt"));
    }
    // Windows keeps the one it is given here in its taskbar
    let worn = model::read_json::<model::Settings>(&model::data_dir().join("settings.json")).ok().flatten().map_or(0, |s| s.icon);
    let mut view = ViewportBuilder::default().with_title("Vamp Live").with_inner_size([1366.0, 900.0]).with_min_inner_size([1060.0, 640.0]).with_app_id("vamplive").with_icon(icon::data(worn));
    let mut opt = eframe::NativeOptions::default();
    if shot.is_some() || (cfg!(debug_assertions) && std::env::var_os("LIVESTEMS_FAIL").is_some()) {
        // the person keeps the keyboard while a picture is taken
        view = view.with_active(false);
        if std::env::var("LIVESTEMS_VIEW").is_ok_and(|v| v.split(',').any(|v| v == "small")) {
            view = view.with_inner_size([1060.0, 640.0]);
        }
        #[cfg(target_os = "macos")]
        {
            opt.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
        #[cfg(target_os = "windows")]
        {
            view = view.with_window_level(WindowLevel::AlwaysOnBottom);
        }
    }
    if job.is_some() {
        // a window behind others isn't drawn as often, and that would count against the computer
        view = view.with_window_level(WindowLevel::AlwaysOnTop);
    }
    opt.viewport = view.clone();
    // for looking at one part of the app: LIVESTEMS_VIEW=midi,settings,…
    let views: Vec<String> = std::env::var("LIVESTEMS_VIEW").unwrap_or_default().split(',').filter(|v| !v.is_empty()).map(String::from).collect();
    // the app outlives its window: it is made with the first one, and saved when the last one has gone
    let mut kept: Option<Arc<Keeper>> = None;
    let mut windows = 0;
    loop {
        windows += 1;
        let (views, shot) = (views.clone(), shot.clone());
        // the first one keeps what can't be copied
        let how = if windows == 1 { std::mem::take(&mut opt) } else { eframe::NativeOptions { viewport: view.clone(), ..Default::default() } };
        let make = |cc: &eframe::CreationContext| -> Result<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>> {
            style(&cc.egui_ctx);
            let first = kept.is_none();
            let keeper = kept.get_or_insert_with(|| Arc::new(Keeper::start(App::new(quiet, job.as_ref().map(|j| j.1.st.clone()))))).clone();
            if let Some((dir, plan)) = job.clone().filter(|_| first) {
                bench::drive(keeper.clone(), dir, plan);
            }
            if !quiet {
                quit::install(cc);
                menu::install();
                if first {
                    swipe::install();
                }
            }
            // a picture is of one window: the metronome's is drawn inside it, unless it is asked for as it really is
            if quiet && !views.iter().any(|v| v == "apart") {
                cc.egui_ctx.set_embed_viewports(true);
            }
            Ok(Box::new(Root::of(keeper, shot.map(|path| Shot { path, frames: 0, start: Instant::now(), asked: false, still: false, views, opened: None }))))
        };
        let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| eframe::run_native("Vamp Live", how, Box::new(make))));
        let live = || kept.as_ref().is_some_and(|k| k.app().live_now());
        match shown {
            // closed by the person, or it never opened
            Ok(r) if r.is_ok() || kept.is_none() => {
                if !quiet {
                    model::finish_reset(&model::data_dir());
                }
                return r;
            }
            Err(why) if kept.is_none() => std::panic::resume_unwind(why),
            // something under the drawing broke down, and took the window along. The song hasn't noticed: it gets another one
            _ if windows < WINDOWS => {
                system::notes::write("the window was lost; opening another one");
                if let Some(k) = &kept {
                    k.app().lost_window();
                }
            }
            _ => {
                // none stays open. Pedals and phones still run the show, so that comes to its end first
                while live() {
                    std::thread::sleep(Duration::from_millis(100));
                }
                drop(kept);
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_nobody_sees_slows_down() {
        let run = |p: &mut Pace, t: &mut Instant, gaps: &[u64]| gaps.iter().map(|ms| {
            *t += Duration::from_millis(*ms);
            p.unseen(*t)
        }).collect::<Vec<_>>();
        let (mut p, mut t) = (Pace::new(), Instant::now());
        assert!(!run(&mut p, &mut t, &[16, 1, 1, 8, 4, 2, 2, 8, 16, 8, 8, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4]).contains(&true), "a fast screen, now and then two pictures at once");
        let l = run(&mut p, &mut t, &[1; 12]);
        assert!(!l[9] && l[11], "nothing holds it back");
        assert_eq!(run(&mut p, &mut t, &[34, 1, 34, 1]), [false, true, false, true], "and it stays slow");
        assert!(!run(&mut p, &mut t, &[8, 8, 8, 8]).contains(&true), "seen again: smooth at once");
    }
}
