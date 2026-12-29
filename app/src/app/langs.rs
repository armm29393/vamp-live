//! The languages to choose from: the app's own and the ones in the person's `lang` folder, which are read again as they
//! are written, so that a translator sees every change on the screen at once.
use super::*;
use std::time::SystemTime;

#[derive(Default)]
pub struct Langs {
    /// the person's own; tests and pictures have none, unless a folder was made for them
    pub dir: Option<PathBuf>,
    /// after Thai and English
    pub list: Vec<&'static Pack>,
    /// what is wrong with the person's own files
    pub wrong: Vec<String>,
    /// their names and times when they were last read
    seen: Vec<(PathBuf, SystemTime)>,
    looked: Option<Instant>,
}
impl Langs {
    pub fn of(dir: Option<PathBuf>) -> Langs {
        Langs { dir, ..Default::default() }
    }
}
fn stamps(d: Option<&Path>) -> Vec<(PathBuf, SystemTime)> {
    let mut l: Vec<_> = d.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?))).filter(|f| f.0.extension().is_some_and(|e| e == "json")).collect();
    l.sort();
    l
}

impl App {
    /// Reads the folder if something in it has changed, and goes on in the same language.
    pub fn read_langs(&mut self) {
        let seen = stamps(self.langs.dir.as_deref());
        if self.langs.looked.replace(Instant::now()).is_some() && seen == self.langs.seen {
            return;
        }
        let (own, wrong) = self.langs.dir.as_deref().map(theirs).unwrap_or_default();
        let mut list: Vec<&'static Pack> = ours().iter().copied().filter(|o| !own.iter().any(|t| t.code == o.code)).collect();
        list.extend(own);
        list.sort_by(|a, b| a.name.cmp(&b.name));
        if let Lang::More(now) = self.st.lang {
            // while its file is broken or gone, what is on the screen stays
            self.st.lang = list.iter().find(|p| p.code == now.code).map_or(self.st.lang, |p| Lang::More(p));
        }
        self.langs = Langs { list, wrong, seen, dir: self.langs.dir.take(), looked: self.langs.looked };
    }
    /// While the languages are on the screen, about once a second. Never while something plays.
    pub fn watch_langs(&mut self) {
        if !self.live_now() && self.langs.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            self.read_langs();
        }
    }
    /// Puts what a translator needs into the folder and shows it. Files that are there already stay as they are, except the
    /// template, which goes with this version of the app.
    pub fn translate(&mut self) {
        let Some(d) = self.langs.dir.clone() else { return };
        let put = |name: &str, text: &str, over: bool| if over || !d.join(name).exists() { std::fs::write(d.join(name), text) } else { Ok(()) };
        let r = std::fs::create_dir_all(&d).and_then(|_| put("template.json", TEMPLATE, true)).and_then(|_| put("README.md", HOW_TO, true)).and_then(|_| match self.st.lang {
            Lang::More(p) => OURS.iter().find(|o| o.0 == p.code).map_or(Ok(()), |o| put(&format!("{}.json", p.code), o.1, false)),
            _ => Ok(()),
        });
        let m = match r {
            Ok(()) => {
                if !self.quiet {
                    show_folder(&d);
                }
                msg!("คัดลอก template.json เป็นรหัสภาษา เช่น es.json แล้วแปลได้เลย บันทึกเมื่อไร แอปเปลี่ยนตามทันที", "Copy template.json, name it after the language, such as es.json, and fill it in. The app follows each time you save")
            }
            Err(e) => Msg::raw(e),
        };
        self.say(self.tell(m));
    }
}
/// Opens a folder in Finder or Explorer.
pub fn show_folder(d: &Path) {
    let app = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    let _ = std::process::Command::new(app).arg(d).spawn();
}
