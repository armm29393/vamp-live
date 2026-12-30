//! Notes which commit the app is built from, for the page about it, and gives the Windows program its icon and the
//! details Windows shows about it. Also gathers the languages in `lang/`, so that a new file there is all a new language takes,
//! and the recordings in `assets/`, which the app can do without.
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let o = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8(o.stdout).ok()?.trim().to_string())
}
fn folder(var: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).expect("cargo names the folder"))
}
/// The files of one kind in a folder, by their names without the ending. None where there is no such folder.
fn files(dir: &Path, ending: &str) -> Vec<(String, PathBuf)> {
    let l = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == ending));
    let mut l: Vec<_> = l.filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), p))).collect();
    l.sort();
    l
}
fn languages() {
    let l = files(&folder("CARGO_MANIFEST_DIR").join("lang"), "json");
    let list: String = l.iter().filter(|(c, _)| c != "template").map(|(c, p)| format!("({c:?}, include_str!({p:?})), ")).collect();
    std::fs::write(folder("OUT_DIR").join("langs.rs"), format!("pub const OURS: &[(&str, &str)] = &[{list}];\n")).expect("the list of languages");
}
/// The recorded click and guide voice, as `sound/samples.rs` takes them in. "pre-chorus-1.wav" says "Pre Chorus 1".
fn recordings() {
    let from = folder("CARGO_MANIFEST_DIR").join("assets");
    let click = files(&from.join("click"), "wav");
    let click: Vec<String> = ["accents", "quarter", "eighth", "sixteenth"].iter().filter_map(|n| click.iter().find(|f| f.0 == *n)).map(|f| format!("include_bytes!({:?})", f.1)).collect();
    let click = if click.len() == 4 { format!("Some([{}])", click.join(", ")) } else { "None".into() };
    let capital = |w: &str| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>();
    let say = |file: &str| file.split('-').map(capital).collect::<Vec<_>>().join(" ");
    let voice: String = files(&from.join("voice"), "wav").iter().map(|(n, p)| format!("({:?}, include_bytes!({p:?})), ", say(n))).collect();
    let text = format!("pub static CLICK: Option<[&[u8]; 4]> = {click};\npub static VOICE: &[(&str, &[u8])] = &[{voice}];\n");
    std::fs::write(folder("OUT_DIR").join("samples.rs"), text).expect("the list of recordings");
}
fn main() {
    for f in ["build.rs", "Cargo.toml", "Cargo.lock", "src", "assets", "lang"] {
        println!("cargo:rerun-if-changed={f}");
    }
    languages();
    recordings();
    // written to by every commit and every change of branch
    if let Some(l) = git(&["rev-parse", "--git-path", "logs/HEAD"]).filter(|l| Path::new(l).exists()) {
        println!("cargo:rerun-if-changed={l}");
    }
    // without git the page only names the version
    if let Some((id, when)) = git(&["log", "-1", "--format=%h %cd", "--date=format:%Y-%m-%d %H:%M"]).as_deref().and_then(|l| l.split_once(' ')) {
        // a plus says there were changes that no commit has
        let more = if git(&["status", "--porcelain", "--", "."]).is_some_and(|s| s.is_empty()) { "" } else { "+" };
        println!("cargo:rustc-env=LIVESTEMS_BUILD={id}{more} {when}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon/icon.ico").set("ProductName", "Vamp Live").set("FileDescription", "Vamp Live");
        r.compile().expect("the program's icon");
    }
}
