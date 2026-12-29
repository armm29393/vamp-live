//! One song in one file, for another computer or another person: the stems, the sections, the cues and the mix.
//! The file is an ordinary zip (nothing in it is squeezed): `song.json` and the audio beside it.
use crate::app::*;
use crate::model::*;
use crate::library::stems::{self, Progress};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Error, Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

/// What the files end in.
pub const EXT: &str = "vamplive";
/// What they ended in while the app was called LiveStems. Inside they are the same.
pub const OLD_EXT: &str = "livestems";
/// Goes up when older versions of the app could no longer read what is written.
pub const VERSION: u32 = 1;
const LIST: &str = "song.json";
/// The longest `song.json` that is read, in bytes.
const LONGEST: u64 = 32 << 20;
/// More tracks than this are no song.
const MOST: usize = 500;

#[derive(Serialize, Deserialize)]
struct Parcel {
    /// the version, under the name that every file made so far has it
    livestems: u32,
    song: Song,
    /// the track types made by the sender that this song uses
    #[serde(default)]
    types: Vec<MyType>,
}
fn said(e: impl std::fmt::Display) -> Msg {
    Msg::raw(e)
}

pub fn is_song_file(p: &Path) -> bool {
    // some mail and chat programs see what it is and add their own ending
    let n = p.to_string_lossy().to_lowercase();
    let n = n.trim_end_matches(".zip");
    [EXT, OLD_EXT].iter().any(|e| n.ends_with(&format!(".{e}")))
}
pub fn file_name(title: &str) -> String {
    format!("{}.{EXT}", stems::clean(title))
}

/// Writes the song and everything it needs into one file. An older file of that name stays until the new one is whole.
pub fn pack(song: &Song, types: &[MyType], to: &Path) -> Result<(), Msg> {
    let half = PathBuf::from(format!("{}.part", to.display()));
    let r = pack_in(song, types, &half).and_then(|_| std::fs::rename(&half, to).map_err(said));
    if r.is_err() {
        let _ = std::fs::remove_file(half);
    }
    r
}
fn pack_in(song: &Song, types: &[MyType], to: &Path) -> Result<(), Msg> {
    let mut s = song.clone();
    // the library is this computer's own, and what comes after a song belongs to the setlist
    (s.lib, s.transition) = (0, Transition::default());
    if !s.tame() || s.tracks.len() > MOST {
        // better said here than on the other computer
        return Err(msg!("ส่งออกไม่ได้ ข้อมูลเพลงนี้ไม่สมบูรณ์", "Can't export: this song's data is incomplete"));
    }
    // no path of this computer goes along, only names inside the file
    let mut files: Vec<(PathBuf, String)> = vec![];
    for (k, t) in s.tracks.iter_mut().enumerate() {
        if !t.path.is_file() {
            return Err(msg!("ส่งออกไม่ได้ หาไฟล์ของ “{name}” ไม่พบ", "Can't export: the file of “{name}” is missing", name = t.name));
        }
        let ext = t.path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let name = format!("{:02} {}.{ext}", k + 1, stems::clean(&t.name));
        files.push((std::mem::replace(&mut t.path, name.clone().into()), name));
    }
    if let Some(c) = s.cover.take().filter(|c| c.is_file()) {
        files.push((c, "cover.png".into()));
        s.cover = Some("cover.png".into());
    }
    let used = types.iter().filter(|m| s.tracks.iter().any(|t| t.kind == format!("my:{}", m.id))).cloned().collect();
    let mut z = ZipWriter::new(std::io::BufWriter::new(File::create(to).map_err(said)?));
    let how = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    z.start_file(LIST, how).map_err(said)?;
    z.write_all(&serde_json::to_vec_pretty(&Parcel { livestems: VERSION, song: s, types: used }).map_err(said)?).map_err(said)?;
    for (from, name) in files {
        let mut f = File::open(&from).map_err(said)?;
        let big = f.metadata().map_err(said)?.len() >= u32::MAX as u64;
        z.start_file(name, how.large_file(big)).map_err(said)?;
        std::io::copy(&mut f, &mut z).map_err(said)?;
    }
    z.finish().map_err(said)?.into_inner().map_err(said)?.sync_all().map_err(said)
}

/// Reads a song someone sent and keeps it in the library with its audio. Such a file may come from anywhere, so nothing in
/// it is trusted: only sound files under names chosen here are written, and only into the song's own new folder.
pub fn unpack(from: &Path) -> Result<(Song, Vec<MyType>), Msg> {
    let bad = || msg!("ไฟล์เพลงนี้เสียหรือไม่สมบูรณ์ ลองให้ผู้ส่งส่งมาใหม่", "This song file is damaged or incomplete. Ask for it again");
    let mut z = ZipArchive::new(std::io::BufReader::new(File::open(from).map_err(said)?)).map_err(|_| bad())?;
    let mut text = vec![];
    z.by_name(LIST).map_err(|_| bad())?.take(LONGEST).read_to_end(&mut text).map_err(|_| bad())?;
    #[derive(Deserialize)]
    struct Head {
        livestems: u32,
    }
    if serde_json::from_slice::<Head>(&text).map_err(|_| bad())?.livestems > VERSION {
        return Err(msg!("ไฟล์นี้มาจาก Vamp Live รุ่นใหม่กว่า อัปเดตแอปก่อน", "This file comes from a newer Vamp Live. Update the app first"));
    }
    let Parcel { mut song, types, .. } = serde_json::from_slice(&text).map_err(|_| bad())?;
    if !song.tame() || song.tracks.len() > MOST {
        return Err(bad());
    }
    song.lib = new_id();
    song.mend_bare();
    let dir = stems::library_dir().join(song.lib.to_string());
    let r = fill(&mut z, &dir, &mut song).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::Other => bad(),
        _ => said(e),
    });
    if r.is_err() {
        // half a song is no use; this folder was made just now
        let _ = std::fs::remove_dir_all(&dir);
    }
    r.map(|_| (song, types))
}
fn fill<R: Read + std::io::Seek>(z: &mut ZipArchive<R>, dir: &Path, song: &mut Song) -> std::io::Result<()> {
    let wrong = || Error::from(std::io::ErrorKind::InvalidData);
    let name = |p: &Path| match p.components().collect::<Vec<_>>()[..] {
        [Component::Normal(n)] => n.to_str().map(String::from).ok_or_else(wrong),
        _ => Err(wrong()),
    };
    std::fs::create_dir_all(dir)?;
    for (k, t) in song.tracks.iter_mut().enumerate() {
        let n = name(&t.path)?;
        let ext = Path::new(&n).extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if !stems::EXTS.contains(&ext.as_str()) {
            return Err(wrong());
        }
        let to = dir.join(format!("{:02} {}.{ext}", k + 1, stems::clean(&t.name)));
        // the reader checks every byte against the sum written with it
        std::io::copy(&mut z.by_name(&n).map_err(|_| wrong())?, &mut File::create(&to)?)?;
        t.path = to;
    }
    let mut cover = None;
    if let Some(c) = song.cover.take() {
        let mut b = vec![];
        if let Ok(f) = z.by_name(&name(&c)?) {
            f.take(LONGEST).read_to_end(&mut b)?;
        }
        cover = stems::picture(&b);
    }
    stems::keep(song, false, cover.as_ref(), &Progress::default())
}

fn numbered(name: &str, n: usize) -> String {
    if n < 2 { format!("{name}.{EXT}") } else { format!("{name} {n}.{EXT}") }
}

impl App {
    /// Asks where one song should go, with everything it needs.
    pub fn send_song(&mut self, s: Song) {
        if self.quiet || self.busy.contains(&"dialog") {
            return;
        }
        self.parcel = Some(s);
        self.ask(Pick::SongTo);
    }
    pub fn pack_song(&mut self, to: PathBuf) {
        let Some(s) = self.parcel.take() else { return };
        // the panel asks before it replaces a file, but only for the name it was given
        let mut p = to.clone();
        if !is_song_file(&to) {
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            let free = |n: &usize| !to.with_file_name(numbered(&name, *n)).exists();
            p = to.with_file_name(numbered(&name, (1..).find(free).unwrap_or(1)));
        }
        self.busy.push("export");
        let (types, lang) = (self.st.types.clone(), self.st.lang);
        self.work("export", 0, move || {
            let m = match pack(&s, &types, &p) {
                Ok(()) => {
                    let (n, size) = (p.file_name().unwrap_or_default().to_string_lossy(), crate::screen::intake::size(p.metadata().map_or(0, |m| m.len())));
                    msg!("ส่งออกแล้ว: {name} ({size})", "Exported: {name} ({size})", name = n, size)
                }
                Err(e) => e,
            };
            Done::Note(lang.tell(&m))
        });
    }
    /// Takes in songs made by `pack`, one after another.
    pub fn receive(&mut self, files: Vec<PathBuf>) {
        if self.quiet || files.is_empty() {
            return;
        }
        self.busy.push("receive");
        self.work("receive", 0, move || Done::Received(files.iter().map(|f| unpack(f)).collect()));
    }
    pub fn received(&mut self, l: Vec<Result<(Song, Vec<MyType>), Msg>>) {
        let (mut names, mut wrong) = (vec![], None);
        for r in l {
            match r {
                Ok((mut s, types)) => {
                    self.learn_types(&mut s, types);
                    names.push(s.title.clone());
                    self.put(s);
                }
                Err(e) => wrong = Some(self.tell(e)),
            }
        }
        self.load_library();
        let mut m = vec![];
        if !names.is_empty() {
            self.look_at = Some(self.set.songs.len() - 1);
            m.push(self.tell(msg!("เพิ่มลงคลังเพลงและเซ็ตลิสต์แล้ว: {songs}", "Added to your library and setlist: {songs}", songs = names.join(", "))));
        }
        m.extend(wrong);
        self.say(m.join("\n"));
    }
    /// The sender's own track types join this person's, unless the same one is there already.
    fn learn_types(&mut self, s: &mut Song, types: Vec<MyType>) {
        let before = s.tracks.clone();
        for mut m in types {
            let was = format!("my:{}", m.id);
            m.name = m.name.trim().chars().take(30).collect();
            m.bus = m.bus.min(NBUS - 1);
            let same = |t: &&MyType| (&t.name, t.art, t.color) == (&m.name, m.art, m.color);
            let id = match self.st.types.iter().find(same) {
                Some(t) => t.id,
                None => {
                    m.id = new_id();
                    self.st.types.push(m.clone());
                    m.id
                }
            };
            for t in s.tracks.iter_mut().filter(|t| t.kind == was) {
                t.kind = format!("my:{id}");
            }
        }
        if s.tracks != before {
            let _ = stems::keep(s, false, None, &Progress::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(d: &Path) -> (Song, Vec<MyType>) {
        let mut s = Song { title: "วันใหม่/New: Day".into(), artist: "วง".into(), duration: 20.0, bpm: 90.0, key: 3, lib: 77, transition: Transition::AutoLink, color: 4, lead_bars: 1, ..Default::default() };
        for (k, n) in ["กลอง/Drums", "Horns", "Bass"].into_iter().enumerate() {
            let w = d.join(format!("from {k}.wav"));
            crate::sound::pcm::write_wav(&w, &vec![0.1 * k as f32; 3000 + k], 1, 44100).unwrap();
            s.tracks.push(Track { id: 10 + k as u64, name: n.into(), path: w, bus: 2 + k, vol: 0.5, pan: -0.25, mute: k == 2, kind: if k == 1 { "my:5".into() } else { String::new() }, ..Default::default() });
        }
        s.sections = vec![Section::new(Kind::Verse, 1, 0.0, 8.0), Section { infinite: true, ..Section::new(Kind::Chorus, 2, 8.0, 20.0) }];
        s.default_sections = s.sections.clone();
        s.sections.swap(0, 1);
        let sec = s.sections[0].id;
        s.autos.push(AutoCue { id: 1, section: sec, offset: 1.5, name: "x".into(), beats: 4, items: vec![(Target::Track(10), 0.2), (Target::Bus(3), 0.7)] });
        s.midi.push(MidiCue { id: 2, section: sec, offset: 2.0, bus: 1, kind: MidiKind::Cc, a: 5, b: 9, text: String::new(), not_in_loop: true });
        s.voice.push(VoiceCue { id: 3, section: sec, offset: 0.0, say: "Build".into(), not_in_loop: false });
        s.arrangements.push(Arrangement { name: "สั้น".into(), key: 5, bpm: 100.0, sections: s.sections[..1].to_vec(), autos: s.autos.clone(), midi: vec![], voice: vec![], mix: vec![(10, 0.4, false)], fades: Some((1.0, 0.5, false)), fade_curves: Some([Curve::Quiet, Curve::Loud]) });
        let cover = d.join("pic.png");
        stems::save_picture(&cover, &eframe::egui::ColorImage::filled([8, 8], eframe::egui::Color32::RED)).unwrap();
        s.cover = Some(cover);
        let my = |id| MyType { id, name: format!("แตร {id}"), art: 3, color: [1, 2, 3], bus: 7 };
        (s, vec![my(5), my(6)])
    }
    fn here() -> PathBuf {
        let d = std::env::temp_dir().join(format!("livestems-parcel-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_song_travels_in_one_file() {
        let d = here();
        let (s, types) = song(&d);
        let f = d.join(file_name(&s.title));
        assert_eq!(f.file_name().unwrap(), "วันใหม่_New_ Day.vamplive");
        std::fs::write(&f, "an older one").unwrap();
        pack(&s, &types, &f).unwrap();
        // nothing about this computer is in it
        let raw = std::fs::read(&f).unwrap();
        let has = |w: &str| raw.windows(w.len()).any(|x| x == w.as_bytes());
        assert!(has("song.json") && !has("livestems-parcel") && !has("from 1.wav") && !has(".part"));
        let audio: Vec<_> = s.tracks.iter().map(|t| std::fs::read(&t.path).unwrap()).collect();
        // the other computer has only the file
        let g = d.join("got.vamplive.zip");
        std::fs::rename(&f, &g).unwrap();
        s.tracks.iter().for_each(|t| std::fs::remove_file(&t.path).unwrap());
        assert!(is_song_file(&g) && is_song_file(Path::new("A.VampLive")) && is_song_file(Path::new("a.livestems")) && !is_song_file(Path::new("a.zip")) && !is_song_file(Path::new("vamplive")));
        let (o, t) = unpack(&g).unwrap();
        assert_eq!(t, types[..1], "only the type it uses");
        let dir = stems::library_dir().join(o.lib.to_string());
        assert!(o.lib != 0 && o.lib != 77 && o.tracks.iter().all(|t| t.path.starts_with(&dir)) && o.cover.as_ref().is_some_and(|c| c.starts_with(&dir) && c.exists()));
        assert_eq!(o.tracks.iter().map(|t| std::fs::read(&t.path).unwrap()).collect::<Vec<_>>(), audio);
        let bare = |s: &Song| {
            let mut s = s.clone();
            (s.lib, s.cover, s.transition) = (0, None, Transition::default());
            s.tracks.iter_mut().for_each(|t| t.path = PathBuf::new());
            s
        };
        assert_eq!(bare(&o), bare(&s), "sections, cues, versions and mix are the same");
        assert!(stems::library().iter().any(|e| e.song == o && !e.missing), "and it is in the library");
        // the type joins the person's own once, whatever number it has here
        let mut a = App::new(true, Some(Settings { device: Some("-".into()), ..Default::default() }));
        let was = a.set.songs.len();
        a.received(vec![Ok((o.clone(), t.clone())), Ok((o.clone(), t)), Err(Msg::raw("b"))]);
        assert_eq!((a.set.songs.len(), a.st.types.len()), (was + 2, 1));
        assert!(a.set.songs[was..].iter().all(|s| s.tracks[1].kind == format!("my:{}", a.st.types[0].id)) && a.set.songs[was].id != a.set.songs[was + 1].id);
        stems::forget(o.lib).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_broken_song_file_is_refused() {
        let d = here();
        let (mut s, _) = song(&d);
        let mark = format!("zz{}", new_id());
        s.tracks.iter_mut().for_each(|t| t.name = mark.clone());
        let f = d.join("a.livestems");
        pack(&s, &[], &f).unwrap();
        let whole = std::fs::read(&f).unwrap();
        // cut short, a byte of sound changed, not such a file at all
        std::fs::write(&f, &whole[..whole.len() / 2]).unwrap();
        assert!(unpack(&f).is_err());
        let mut b = whole.clone();
        let n = b.len() / 2;
        b[n] ^= 0xff;
        std::fs::write(&f, &b).unwrap();
        assert!(unpack(&f).is_err());
        std::fs::write(&f, "hello").unwrap();
        assert!(unpack(&f).is_err());
        // made to do harm
        let make = |s: &Song, v: u32, file: &str| {
            let mut z = ZipWriter::new(File::create(&f).unwrap());
            let how = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            z.start_file(LIST, how).unwrap();
            z.write_all(&serde_json::to_vec(&Parcel { livestems: v, song: s.clone(), types: vec![] }).unwrap()).unwrap();
            z.start_file(file, how).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
            unpack(&f)
        };
        let with = |p: &str| Song { cover: None, tracks: vec![Track { path: p.into(), ..s.tracks[0].clone() }], ..s.clone() };
        for p in ["../a.wav", "/tmp/a.wav", "x/a.wav", "a.command", "..", ""] {
            assert!(make(&with(p), 1, p).is_err(), "{p}");
        }
        assert!(make(&with("b.wav"), 1, "a.wav").is_err(), "a file is missing");
        assert!(make(&with("a.wav"), 2, "a.wav").is_err_and(|e| Lang::En.tell(&e).contains("newer")));
        for f in [|s: &mut Song| s.sections.clear(), |s: &mut Song| s.sections[0].end = 1e9, |s: &mut Song| s.tempos.clear(), |s: &mut Song| s.tempos[0].bpm = 0.0, |s: &mut Song| s.duration = -1.0] {
            let mut s = with("a.wav");
            f(&mut s);
            assert!(make(&s, 1, "a.wav").is_err());
        }
        // what can be put right is
        let mut odd = with("a.wav");
        (odd.master, odd.tracks[0].vol, odd.tracks[0].bus, odd.click_sound, odd.key) = (50.0, 9.0, 999, Some(999), 200);
        odd.voice[0].section = 1;
        let (o, _) = make(&odd, 1, "a.wav").unwrap();
        assert_eq!((o.master, o.tracks[0].vol, o.tracks[0].bus, o.click_sound, o.key, o.voice.len()), (1.0, 1.0, NBUS - 1, None, 8, 0));
        stems::forget(o.lib).unwrap();
        // nothing is left of the ones that were refused
        let left = std::fs::read_dir(stems::library_dir()).unwrap().flatten().flat_map(|e| std::fs::read_dir(e.path()).into_iter().flatten().flatten()).filter(|e| e.file_name().to_string_lossy().contains(&mark)).count();
        assert_eq!(left, 0);
        // a stem that has gone missing is said by name, and leaves no file behind
        std::fs::remove_file(&s.tracks[2].path).unwrap();
        let g = d.join("b.livestems");
        assert!(pack(&s, &[], &g).is_err_and(|e| Lang::En.tell(&e).contains(&mark)));
        assert!(!g.exists() && std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains(".part")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
