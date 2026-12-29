//! The languages of the screen. Thai and English stand side by side in the code; every other one is a file that goes by the
//! English text, so that adding one takes no Rust: `lang/README.md` tells how.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;
use std::path::Path;
use std::sync::OnceLock;

// OURS: (code, what is in the file) of everything in `lang/`, put together by build.rs
include!(concat!(env!("OUT_DIR"), "/langs.rs"));
/// Every text there is, with nothing filled in. Written by the test `texts`.
pub const TEMPLATE: &str = include_str!("../../lang/template.json");
pub const HOW_TO: &str = include_str!("../../lang/README.md");

/// One text in Thai and in English.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Words(pub &'static str, pub &'static str);
impl Words {
    /// A name that Thai musicians use in English as well.
    pub const fn same(en: &'static str) -> Words {
        Words(en, en)
    }
}

/// What tells apart two texts that are the same in English: "Again||the same section once more". Nobody sees it.
fn bare(en: &str) -> &str {
    en.find("||").map_or(en, |i| &en[..i])
}
/// The names between { and }.
fn gaps(t: &str) -> BTreeSet<&str> {
    t.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect()
}

// ---------- languages out of files ----------
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged, expecting = "a translation has to be a text between quotes, or forms such as { \"one\": \"…\", \"other\": \"…\" }")]
pub enum Text {
    One(String),
    /// by the kind of number, "one", "few", "many", "other": see `form`
    Forms(BTreeMap<String, String>),
}
#[derive(Deserialize)]
pub struct File {
    pub language: String,
    #[serde(default)]
    pub translators: Vec<String>,
    pub texts: BTreeMap<String, Text>,
    /// what the app had once
    #[cfg(test)]
    #[serde(default)]
    pub unused: BTreeMap<String, Text>,
}
pub struct Pack {
    pub code: String,
    /// the way its own speakers write it
    pub name: String,
    pub by: Vec<String>,
    texts: HashMap<String, Text>,
    /// changes with the texts: phones ask for them again
    pub id: u32,
}
/// Every text in the app, by its English.
fn known() -> &'static BTreeMap<String, Text> {
    static ALL: OnceLock<BTreeMap<String, Text>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str::<File>(TEMPLATE).map(|f| f.texts).unwrap_or_default())
}
/// "es", "pt-BR", "zh-Hans"
fn is_code(c: &str) -> bool {
    let mut p = c.split('-');
    p.next().is_some_and(|l| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())) && p.all(|s| (2..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}
impl Pack {
    fn new(code: &str, name: String, by: Vec<String>, texts: HashMap<String, Text>) -> Pack {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut l: Vec<_> = texts.iter().map(|(k, v)| (k, format!("{v:?}"))).collect();
        l.sort();
        (code, l).hash(&mut h);
        Pack { code: code.into(), name, by, texts, id: h.finish() as u32 }
    }
    /// Reads a file. A text that would lose a name or a number on the way is left out, and English shows in its place;
    /// what was wrong comes back with the rest.
    pub fn read(code: &str, json: &str) -> Result<(Pack, Vec<String>), String> {
        if !is_code(code) || matches!(code, "th" | "en") {
            return Err(format!("“{code}” can't be the name of a language file. Use its code, such as es or pt-BR"));
        }
        let f: File = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let (mut texts, mut wrong) = (HashMap::new(), vec![]);
        for (en, mut t) in f.texts {
            let want = gaps(&en);
            let all: Vec<&mut String> = match &mut t {
                Text::One(s) => vec![s],
                Text::Forms(m) => {
                    m.retain(|_, s| !s.trim().is_empty());
                    m.values_mut().collect()
                }
            };
            all.into_iter().for_each(|s| *s = bare(s).to_string());
            let fine = match &t {
                // nothing filled in yet
                Text::One(s) if s.trim().is_empty() => continue,
                Text::Forms(m) if m.is_empty() => continue,
                Text::One(s) => gaps(s) == want,
                // "one song" may do without its number
                Text::Forms(m) => m.values().all(|s| gaps(s).is_subset(&want)),
            };
            if fine {
                texts.insert(en, t);
            } else {
                let l: Vec<String> = want.iter().map(|g| format!("{{{g}}}")).collect();
                wrong.push(format!("“{en}”: keep {} as it is", if l.is_empty() { "it without { }".into() } else { l.join(" ") }));
            }
        }
        let name = if f.language.trim().is_empty() { code.to_string() } else { f.language.trim().to_string() };
        Ok((Pack::new(code, name, f.translators, texts), wrong))
    }
    fn find(&'static self, en: &str, n: Option<usize>) -> Option<&'static str> {
        match self.texts.get(en)? {
            Text::One(s) => Some(s),
            Text::Forms(m) => m.get(form(&self.code, n.unwrap_or(2))).or_else(|| m.get("other")).or_else(|| m.values().next_back()).map(|s| s.as_str()),
        }
    }
    /// How much of the app it covers, in percent; 100 only when nothing is missing.
    pub fn done(&self) -> usize {
        let all = known();
        all.keys().filter(|k| self.texts.contains_key(*k)).count() * 100 / all.len().max(1)
    }
    /// The texts a page has in it, for the phone.
    pub fn for_page(&'static self, page: &str) -> HashMap<&'static str, &'static str> {
        self.texts.keys().filter(|k| page.contains(k.as_str())).filter_map(|k| Some((k.as_str(), self.find(k, None)?))).collect()
    }
    /// Everything a third longer and full of accents: shows what doesn't fit, and what can't be translated yet.
    pub fn long() -> &'static Pack {
        static P: OnceLock<&'static Pack> = OnceLock::new();
        P.get_or_init(|| {
            let long = |s: &str| {
                let mut inside = false;
                let l: String = bare(s).chars().map(|c| {
                    inside = c == '{' || inside && c != '}';
                    match "aeiou".find(c).filter(|_| !inside) {
                        Some(i) => ["áá", "éé", "íí", "óó", "úú"][i].to_string(),
                        None => c.to_string(),
                    }
                }).collect();
                format!("[{l}]")
            };
            let texts = known().iter().map(|(k, t)| (k.clone(), match t {
                Text::One(_) => Text::One(long(k)),
                Text::Forms(_) => Text::Forms([("other".to_string(), long(k))].into()),
            })).collect();
            Box::leak(Box::new(Pack::new("qps", "[Lóóng]".into(), vec![], texts)))
        })
    }
}
/// Which of a language's forms goes with a number, by the rules of Unicode's CLDR for whole numbers.
fn form(code: &str, n: usize) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    let teen = (11..=14).contains(&hundred);
    match code.split('-').next().unwrap_or(code) {
        "ja" | "ko" | "zh" | "yue" | "vi" | "id" | "ms" | "jv" | "su" | "lo" | "my" | "km" => "other",
        "fr" | "hy" => if n < 2 { "one" } else { "other" },
        "pt" if code != "pt-PT" => if n < 2 { "one" } else { "other" },
        "ru" | "uk" | "be" => match ten {
            1 if !teen => "one",
            2..=4 if !teen => "few",
            _ => "many",
        },
        "sr" | "hr" | "bs" => match ten {
            1 if !teen => "one",
            2..=4 if !teen => "few",
            _ => "other",
        },
        "pl" => match ten {
            _ if n == 1 => "one",
            2..=4 if !teen => "few",
            _ => "many",
        },
        "cs" | "sk" => match n {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "sl" => match hundred {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        "lt" => match ten {
            _ if (11..=19).contains(&hundred) => "other",
            1 => "one",
            2..=9 => "few",
            _ => "other",
        },
        "ro" => match n {
            1 => "one",
            _ if n == 0 || (1..=19).contains(&hundred) => "few",
            _ => "other",
        },
        _ => if n == 1 { "one" } else { "other" },
    }
}

// ---------- the one in use ----------
#[derive(Clone, Copy, Default)]
pub enum Lang {
    #[default]
    Th,
    En,
    /// kept for as long as the app runs, so that its texts can be handed around like the ones in the code
    More(&'static Pack),
}
impl PartialEq for Lang {
    fn eq(&self, o: &Lang) -> bool {
        match (self, o) {
            (Lang::More(a), Lang::More(b)) => (&a.code, a.id) == (&b.code, b.id),
            _ => self.code() == o.code(),
        }
    }
}
impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
// Thai and English are saved the way they were before there were others
impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Lang::Th => "Th",
            Lang::En => "En",
            Lang::More(p) => &p.code,
        })
    }
}
impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Lang, D::Error> {
        Ok(Lang::of(&String::deserialize(d)?))
    }
}
impl Lang {
    /// One the app doesn't have (any more) shows English, and is remembered for when its file is back.
    pub fn of(code: &str) -> Lang {
        match code {
            "Th" | "th" => Lang::Th,
            "En" | "en" => Lang::En,
            c => Lang::More(ours().iter().copied().find(|p| p.code == c).unwrap_or_else(|| Box::leak(Box::new(Pack::new(c, c.into(), vec![], HashMap::new()))))),
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Lang::Th => "th",
            Lang::En => "en",
            Lang::More(p) => &p.code,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Lang::Th => "ไทย",
            Lang::En => "English",
            Lang::More(p) => &p.name,
        }
    }
    pub fn t(self, th: &'static str, en: &'static str) -> &'static str {
        #[cfg(test)]
        texts::listed(en);
        match self {
            Lang::Th => crate::screen::thai::label(th),
            Lang::En => bare(en),
            Lang::More(p) => p.find(en, None).unwrap_or(bare(en)),
        }
    }
    pub fn words(self, w: Words) -> &'static str {
        self.t(w.0, w.1)
    }
    /// What an English name means, for beside it. None where that would say the same again.
    pub fn meaning(self, w: Words) -> Option<&'static str> {
        Some(self.words(w)).filter(|t| *t != bare(w.1))
    }
    pub fn tell(self, m: &Msg) -> String {
        if m.en.is_empty() {
            return crate::screen::thai::shape(m.vals.first().map_or("", |v| &v.1));
        }
        #[cfg(test)]
        texts::listed(m.en);
        let en = m.one.filter(|_| m.n == Some(1)).unwrap_or(m.en);
        let t = match self {
            Lang::Th => m.th,
            Lang::En => bare(en),
            Lang::More(p) => p.find(m.en, m.n).unwrap_or(bare(en)),
        };
        crate::screen::thai::shape(&fill(t, &m.vals))
    }
}
/// The languages that come with the app.
pub fn ours() -> &'static [&'static Pack] {
    static L: OnceLock<Vec<&'static Pack>> = OnceLock::new();
    L.get_or_init(|| OURS.iter().filter_map(|(c, t)| Pack::read(c, t).ok()).map(|p| &*Box::leak(Box::new(p.0))).collect())
}
/// The ones in a folder of the person's own. What such a file leaves out comes from the app's file of that language.
pub fn theirs(dir: &Path) -> (Vec<&'static Pack>, Vec<String>) {
    let (mut l, mut wrong) = (vec![], vec![]);
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    for p in files {
        let code = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        if code == "template" || code.starts_with('.') {
            continue;
        }
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| Pack::read(&code, &t)) {
            Ok((mut p, w)) => {
                wrong.extend(w.into_iter().map(|w| format!("{code}.json: {w}")));
                if let Some(o) = ours().iter().find(|o| o.code == p.code) {
                    o.texts.iter().for_each(|(k, v)| { p.texts.entry(k.clone()).or_insert_with(|| v.clone()); });
                }
                l.push(&*Box::leak(Box::new(p)));
            }
            Err(e) => wrong.push(format!("{code}.json: {e}")),
        }
    }
    (l, wrong)
}

// ---------- sentences with something in them ----------
/// A sentence before it is known in which language it will be shown: a worker can send one. Made with `msg!`.
#[derive(Clone, PartialEq, Debug)]
pub struct Msg {
    th: &'static str,
    en: &'static str,
    /// the English for exactly one
    one: Option<&'static str>,
    n: Option<usize>,
    vals: Vec<(&'static str, String)>,
}
impl Msg {
    pub fn new(th: &'static str, en: &'static str) -> Msg {
        Msg { th, en, one: None, n: None, vals: vec![] }
    }
    /// Someone else's words, such as the computer's own reason: shown as they are.
    pub fn raw(e: impl Display) -> Msg {
        Msg::new("", "").with("", e)
    }
    pub fn count(self, one: &'static str, n: usize) -> Msg {
        Msg { one: Some(one), n: Some(n), ..self }
    }
    pub fn with(mut self, name: &'static str, v: impl Display) -> Msg {
        self.vals.push((name, v.to_string()));
        self
    }
}
impl From<String> for Msg {
    fn from(e: String) -> Msg {
        Msg::raw(e)
    }
}
fn fill(t: &str, vals: &[(&str, String)]) -> String {
    let (mut out, mut rest) = (String::with_capacity(t.len() + 24), t);
    while let Some((a, b)) = rest.split_once('{') {
        out += a;
        let Some((name, after)) = b.split_once('}') else {
            rest = &rest[a.len()..];
            break;
        };
        match vals.iter().find(|v| v.0 == name) {
            Some(v) => out += &v.1,
            None => out.extend(["{", name, "}"]),
        }
        rest = after;
    }
    out + rest
}
/// Does every { } in a text have a value? With `all`, is every value used as well? Asked while compiling.
pub const fn fits(t: &str, names: &[&str], all: bool) -> bool {
    const fn at(t: &[u8], i: usize, name: &[u8]) -> bool {
        let mut k = 0;
        while k < name.len() {
            if i + k >= t.len() || t[i + k] != name[k] {
                return false;
            }
            k += 1;
        }
        i + k < t.len() && t[i + k] == b'}'
    }
    let t = t.as_bytes();
    let mut used = 0u64;
    let mut i = 0;
    while i < t.len() {
        if t[i] == b'{' {
            let (mut k, mut found) = (0, false);
            while k < names.len() {
                if at(t, i + 1, names[k].as_bytes()) {
                    used |= 1 << k;
                    found = true;
                }
                k += 1;
            }
            if !found {
                return false;
            }
        }
        i += 1;
    }
    !all || used == (1 << names.len()) - 1
}
/// `msg!("ไม่พบ “{name}”", "“{name}” is missing", name)`, a value being a variable or `name = something`.
/// With a number that English words go by: `msg!("{n} เพลง", "{n} song" | "{n} songs"; n)`.
macro_rules! msg {
    (@ $k:ident) => { $k };
    (@ $k:ident $v:expr) => { $v };
    ($th:literal, $one:literal | $en:literal; $c:ident $(= $cv:expr)? $(, $k:ident $(= $v:expr)?)* $(,)?) => {{
        const _: () = assert!($crate::model::fits($th, &[stringify!($c) $(, stringify!($k))*], false) && $crate::model::fits($one, &[stringify!($c) $(, stringify!($k))*], false) && $crate::model::fits($en, &[stringify!($c) $(, stringify!($k))*], false), "a gap without a value");
        let n: usize = msg!(@ $c $($cv)?);
        $crate::model::Msg::new($th, $en).count($one, n).with(stringify!($c), n)$(.with(stringify!($k), &msg!(@ $k $($v)?)))*
    }};
    ($th:literal, $en:literal $(, $k:ident $(= $v:expr)?)* $(,)?) => {{
        const _: () = assert!($crate::model::fits($th, &[$(stringify!($k)),*], true) && $crate::model::fits($en, &[$(stringify!($k)),*], true), "the values and the gaps in both texts differ");
        $crate::model::Msg::new($th, $en)$(.with(stringify!($k), &msg!(@ $k $($v)?)))*
    }};
}
pub(crate) use msg;

#[cfg(test)]
mod texts;
