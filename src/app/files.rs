//! File panels, new songs, and setlists shared as a folder.
use super::*;

/// A folder with the setlist and a copy of every sound in it, to move or share.
fn export(set: &Setlist, to: &Path) -> std::io::Result<()> {
    let clean = |s: &str| -> String {
        let c: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let c = c.trim_matches(|c| c == '.' || c == ' ').to_string();
        if c.is_empty() { "setlist".into() } else { c }
    };
    let mut dir = to.join(clean(&set.title));
    let mut n = 2;
    while dir.exists() {
        dir = to.join(format!("{} {n}", clean(&set.title)));
        n += 1;
    }
    let mut s = set.clone();
    for (i, song) in s.songs.iter_mut().enumerate() {
        let sub = format!("{:02} {}", i + 1, clean(&song.title));
        std::fs::create_dir_all(dir.join(&sub))?;
        for (k, t) in song.tracks.iter_mut().enumerate() {
            let ext = t.path.extension().unwrap_or_default().to_string_lossy().to_string();
            let rel = PathBuf::from(&sub).join(format!("{:02} {}.{ext}", k + 1, clean(&t.name)));
            std::fs::copy(&t.path, dir.join(&rel))?;
            t.path = rel;
        }
        // the library is this computer's own
        song.lib = 0;
        if let Some(c) = song.cover.take() {
            let rel = PathBuf::from(&sub).join("cover.png");
            if std::fs::copy(&c, dir.join(&rel)).is_ok() {
                song.cover = Some(rel);
            }
        }
    }
    std::fs::create_dir_all(&dir)?;
    save_json(&dir.join("setlist.json"), &s)
}
pub(super) fn open_shared(p: &Path) -> Result<Setlist, Msg> {
    let mut s: Setlist = load_json(p).ok_or(msg!("ไฟล์นี้ไม่ใช่เซ็ตลิสต์ของ Vamp Live", "This file isn't a Vamp Live setlist"))?;
    let dir = p.parent().unwrap_or(Path::new("."));
    s.id = new_id();
    s.songs.iter_mut().for_each(|s| s.lib = 0);
    for p in s.songs.iter_mut().flat_map(|s| s.tracks.iter_mut().map(|t| &mut t.path).chain(&mut s.cover)) {
        if p.is_relative() {
            // a shared file may only point inside its own folder
            if p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                return Err(msg!("เซ็ตลิสต์นี้เสียหาย", "This setlist is damaged"));
            }
            *p = dir.join(&*p);
        }
    }
    Ok(s)
}
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    struct W(std::thread::Thread);
    impl std::task::Wake for W {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let w = Arc::new(W(std::thread::current())).into();
    let mut cx = std::task::Context::from_waker(&w);
    let mut f = std::pin::pin!(f);
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

impl App {
    pub fn ask(&mut self, p: Pick) {
        if self.busy.contains(&"dialog") || self.quiet {
            return;
        }
        self.busy.push("dialog");
        let f = match p {
            Pick::Songs | Pick::TracksFor(_) | Pick::More | Pick::Swap(..) => rfd::AsyncFileDialog::new().add_filter("Audio", &stems::EXTS).set_title("Vamp Live"),
            Pick::Live => rfd::AsyncFileDialog::new().add_filter("Ableton Live", &["als"]).set_title("Vamp Live"),
            Pick::Cover(_) => rfd::AsyncFileDialog::new().add_filter("PNG, JPEG", &["png", "jpg", "jpeg"]),
            Pick::Open => rfd::AsyncFileDialog::new().add_filter("Vamp Live", &["json"]),
            Pick::ExportTo | Pick::Folder => rfd::AsyncFileDialog::new(),
            Pick::SongTo => rfd::AsyncFileDialog::new().add_filter("Vamp Live", &[crate::library::share::EXT]).set_file_name(crate::library::share::file_name(self.parcel.as_ref().map_or("", |s| &s.title))),
            Pick::SongFrom => rfd::AsyncFileDialog::new().add_filter("Vamp Live", &[crate::library::share::EXT, crate::library::share::OLD_EXT, "zip"]).set_title("Vamp Live"),
        };
        // the window keeps running while the panel is open
        macro_rules! wait {
            ($f:expr, $m:expr) => {{
                let fut = $f;
                self.work("dialog", 0, move || Done::Files(p, block_on(fut).map($m).unwrap_or_default()));
            }};
        }
        match p {
            Pick::Folder => wait!(f.pick_folders(), |x: Vec<rfd::FileHandle>| x.iter().map(|h| h.path().to_path_buf()).collect()),
            Pick::Live | Pick::Open | Pick::Swap(..) | Pick::Cover(_) => wait!(f.pick_file(), |x: rfd::FileHandle| vec![x.path().to_path_buf()]),
            Pick::SongTo => wait!(f.save_file(), |x: rfd::FileHandle| vec![x.path().to_path_buf()]),
            Pick::ExportTo => wait!(f.pick_folder(), |x: rfd::FileHandle| vec![x.path().to_path_buf()]),
            _ => wait!(f.pick_files(), |x: Vec<rfd::FileHandle>| x.iter().map(|h| h.path().to_path_buf()).collect()),
        }
    }
    pub(super) fn picked(&mut self, p: Pick, f: Vec<PathBuf>) {
        match p {
            Pick::Songs | Pick::Folder | Pick::Live => self.import(f),
            Pick::TracksFor(id) => self.read(f, What::New(Some(id))),
            Pick::More => self.read(f, What::More),
            Pick::Swap(song, track) => self.swap(song, track, f[0].clone()),
            Pick::Cover(song) => {
                self.work("cover", 0, move || Done::Cover(song, std::fs::read(&f[0]).ok().and_then(|b| stems::picture(&b))));
            }
            Pick::Open => self.open_shared_file(&f[0]),
            Pick::SongTo => self.pack_song(f[0].clone()),
            Pick::SongFrom => self.receive(f),
            Pick::ExportTo => {
                self.busy.push("export");
                let set = self.set.clone();
                let ok = self.t("บันทึกชุดเพลงพร้อมไฟล์เสียงแล้ว", "Setlist and its audio saved");
                self.work("export", 0, move || Done::Note(export(&set, &f[0]).map(|_| ok.to_string()).unwrap_or_else(|e| e.to_string())));
            }
        }
    }
    /// Files picked or dropped together make one song; every folder makes its own.
    pub fn import(&mut self, paths: Vec<PathBuf>) {
        self.read(paths, What::New(None));
    }
    /// A new song at the end of the setlist, set up the way the settings say.
    pub fn put(&mut self, mut s: Song) {
        s.id = new_id();
        s.pad_on |= self.st.pad_with_songs;
        self.set.songs.push(s);
    }
    pub fn find_click(&mut self, id: u64) {
        let Some(p) = self.set.songs.iter().find(|s| s.id == id).and_then(|s| s.tracks.iter().find(|t| t.bus == B_CLICK)).map(|t| t.path.clone()) else {
            let m = self.t("เพลงนี้ไม่มีแทร็กคลิก", "This song has no click track");
            return self.say(m);
        };
        self.busy.push("click");
        self.work("click", 0, move || Done::Click(id, crate::sound::pcm::decode(&p).ok().and_then(|(x, c, r)| crate::sound::pcm::detect_click(&x, c, r))));
    }
    /// Puts the song made in the click and pad page at the end of the setlist.
    pub fn add_bare(&mut self) {
        let Some(mut s) = self.bare.take().filter(|s| s.click || s.pad_on) else { return };
        s.name_bare();
        s.color = self.set.songs.len();
        let m = self.tell(msg!("เพิ่มในเซ็ตลิสต์แล้ว: {song}", "Added to the setlist: {song}", song = s.title));
        self.look_at = Some(self.set.songs.len());
        self.set.songs.push(s);
        self.page_taps.clear();
        self.say(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sharing_a_setlist() {
        let d = std::env::temp_dir().join(format!("livestems-share-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        let w = d.join("a.wav");
        crate::sound::pcm::write_wav(&w, &[0.1; 1000], 1, 44100).unwrap();
        let mut s = Song { title: "A/B".into(), ..Default::default() };
        s.tracks.push(Track { id: 1, name: "Drums".into(), path: w, bus: 2, ..Default::default() });
        let set = Setlist { id: 5, title: "Sunday".into(), songs: vec![s], ..Default::default() };
        export(&set, &d).unwrap();
        export(&set, &d).unwrap();
        assert!(d.join("Sunday 2/setlist.json").exists(), "never overwrites");
        let o = open_shared(&d.join("Sunday/setlist.json")).unwrap();
        assert!(o.songs[0].tracks[0].path.exists() && o.id != 5);
        let mut bad = set.clone();
        bad.songs[0].tracks[0].path = "../../etc/x".into();
        save_json(&d.join("bad.json"), &bad).unwrap();
        assert!(open_shared(&d.join("bad.json")).is_err());
    }
}
