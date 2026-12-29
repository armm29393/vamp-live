//! What was plugged in while the app runs: which device it is, and whether the sound goes there.
use super::*;
use crate::system::midi::same_box;

/// How long the card about it stays.
const STAYS: Duration = Duration::from_secs(10);
/// So many devices are told about at once; a dock can bring several.
pub const MOST: usize = 3;

#[derive(Clone, PartialEq, Debug)]
pub struct New {
    pub name: String,
    /// how many outputs it has; none for a MIDI device
    pub outs: u16,
}
pub struct Plugged {
    pub list: Vec<New>,
    pub at: Instant,
}
/// What there is to say about it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stand {
    /// the sound comes out of it
    Here,
    /// it is about to
    Soon,
    /// something plays, and stays where it is
    Playing,
    /// on stage nothing goes elsewhere while the show's own device is there
    Locked,
    /// it can be used
    Free,
    /// a MIDI device, which is listened to by itself
    Midi,
}

/// The names that are there more often than before.
fn came(old: &[(String, u16)], now: &[(String, u16)]) -> Vec<New> {
    let count = |l: &[(String, u16)], n: &str| l.iter().filter(|x| x.0 == n).count();
    let mut l: Vec<New> = vec![];
    for (name, outs) in now {
        if count(now, name) > count(old, name) && l.iter().all(|x| x.name != *name) {
            l.push(New { name: name.clone(), outs: *outs });
        }
    }
    l
}

impl App {
    pub(super) fn plug_check(&mut self) {
        let mut l = vec![];
        let mut other = false;
        {
            let d = self.devices.lock().unwrap();
            if d.read && self.known.0.as_ref() != Some(&d.list) {
                // what was there when the app started is nothing new
                if let Some(old) = self.known.0.replace(d.list.clone()) {
                    l.extend(came(&old, &d.list));
                    other = true;
                }
            }
        }
        {
            let p = self.midi.ports.lock().unwrap();
            if p.gear.is_some() && self.known.1 != p.gear {
                let now = p.gear.clone().unwrap_or_default();
                if let Some(old) = self.known.1.replace(now.clone()) {
                    l.extend(now.into_iter().filter(|n| !old.iter().any(|o| same_box(o, n))).map(|name| New { name, outs: 0 }));
                    other = true;
                }
            }
        }
        if other {
            self.told_only_of_what_is_there();
        }
        if !l.is_empty() {
            self.plugged_in(l);
        }
    }
    /// Taken out again: there is nothing left to say about it.
    fn told_only_of_what_is_there(&mut self) {
        let Some(p) = &mut self.plugged else { return };
        let (sound, midi) = (&self.known.0, &self.known.1);
        p.list.retain(|n| match n.outs {
            0 => midi.iter().flatten().any(|m| same_box(m, &n.name)),
            _ => sound.iter().flatten().any(|s| s.0 == n.name),
        });
        if p.list.is_empty() {
            self.plugged = None;
        }
    }
    pub fn plugged_in(&mut self, new: Vec<New>) {
        // the show's own device goes on by itself, and says so
        let back = self.home.clone().filter(|_| !self.live_now());
        let mut l = self.plugged.take().map(|p| p.list).unwrap_or_default();
        for n in new.into_iter().filter(|n| n.outs == 0 || Some(&n.name) != back.as_ref()) {
            // an interface with a MIDI socket comes twice, in either order
            if n.outs == 0 && self.known.0.iter().flatten().any(|s| same_box(&s.0, &n.name)) {
                continue;
            }
            l.retain(|o| o.name != n.name && !(o.outs == 0 && same_box(&o.name, &n.name)));
            l.insert(0, n);
        }
        l.truncate(MOST);
        self.plugged = Some(Plugged { list: l, at: Instant::now() }).filter(|p| !p.list.is_empty());
    }
    pub fn stand(&self, n: &New) -> Stand {
        if n.outs == 0 {
            Stand::Midi
        } else if self.audio.name == n.name {
            Stand::Here
        } else if self.live_now() {
            Stand::Playing
        } else if self.goes_to(&n.name) {
            Stand::Soon
        } else if self.stage && self.away().is_none() {
            Stand::Locked
        } else {
            Stand::Free
        }
    }
    /// The sound goes to this device from now on, as if it were chosen in the settings.
    pub fn use_new(&mut self, n: &New) {
        if self.stand(n) == Stand::Free {
            self.st.device = Some(n.name.clone());
            self.plugged.iter_mut().for_each(|p| p.at = Instant::now());
        }
    }
    /// The card about what was plugged in, until it has been there long enough.
    pub fn plugged_now(&mut self) -> Option<Vec<New>> {
        self.plugged = self.plugged.take().filter(|p| p.at.elapsed() < STAYS);
        self.plugged.as_ref().map(|p| p.list.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sound(l: &[(&str, u16)]) -> Vec<(String, u16)> {
        l.iter().map(|x| (x.0.to_string(), x.1)).collect()
    }
    /// An app that sees only the devices it is told of.
    fn app(l: &[(&str, u16)]) -> App {
        let mut a = App::new(true, Some(Settings { device: Some(crate::sound::audio::NONE.into()), lang: Lang::En, ..Default::default() }));
        a.devices = Default::default();
        a.midi.ports = Default::default();
        a.known = (None, None);
        a.plugged = None;
        there(&mut a, l, &[]);
        a
    }
    fn there(a: &mut App, l: &[(&str, u16)], midi: &[&str]) {
        *a.devices.lock().unwrap() = Devices { list: sound(l), default: l.first().map(|x| x.0.into()), read: true };
        a.midi.ports.lock().unwrap().gear = Some(midi.iter().map(|m| m.to_string()).collect());
        a.plug_check();
    }
    fn names(a: &App) -> Vec<&str> {
        a.plugged.iter().flat_map(|p| p.list.iter().map(|n| n.name.as_str())).collect()
    }
    const MAC: (&str, u16) = ("Speakers", 2);
    const BOX: (&str, u16) = ("Scarlett 18i8 USB", 8);

    #[test]
    fn only_what_comes_later_is_new() {
        let mut a = app(&[MAC, BOX]);
        assert!(a.plugged.is_none(), "it was there from the start");
        there(&mut a, &[MAC], &[]);
        assert!(a.plugged.is_none(), "taken out");
        there(&mut a, &[MAC, BOX], &[]);
        assert_eq!(a.plugged.as_ref().unwrap().list, [New { name: BOX.0.into(), outs: 8 }]);
        there(&mut a, &[MAC, (BOX.0, 6)], &[]);
        assert_eq!(names(&a), [BOX.0], "another number of outputs is no other device");
        // its MIDI socket is part of it, a pedal is not
        there(&mut a, &[MAC, BOX], &["Scarlett 18i8 USB"]);
        assert_eq!(names(&a), [BOX.0]);
        there(&mut a, &[MAC, BOX], &["Scarlett 18i8 USB", "Foot Controller"]);
        assert_eq!(names(&a), ["Foot Controller", BOX.0]);
        there(&mut a, &[MAC], &["Foot Controller"]);
        assert_eq!(names(&a), ["Foot Controller"]);
        there(&mut a, &[MAC], &[]);
        assert!(a.plugged.is_none());
        // the MIDI socket was found first
        there(&mut a, &[MAC], &["Scarlett 18i8 USB"]);
        there(&mut a, &[MAC, BOX], &["Scarlett 18i8 USB"]);
        assert_eq!(a.plugged.as_ref().unwrap().list, [New { name: BOX.0.into(), outs: 8 }]);
        // a second one of the same name, and more than there is room for
        there(&mut a, &[MAC, BOX, BOX], &["Scarlett 18i8 USB"]);
        assert_eq!(names(&a), [BOX.0]);
        there(&mut a, &[MAC, BOX, BOX, ("A", 2), ("B", 2), ("C", 2)], &["Scarlett 18i8 USB"]);
        assert_eq!(names(&a), ["C", "B", "A"]);
        // it goes away by itself
        a.plugged.as_mut().unwrap().at = Instant::now().checked_sub(STAYS).unwrap();
        assert!(a.plugged_now().is_none() && a.plugged.is_none());
    }
    #[test]
    fn it_says_where_the_sound_goes() {
        let mut a = app(&[MAC]);
        a.st.device = None;
        a.audio.name = MAC.0.into();
        there(&mut a, &[MAC, BOX], &["Foot Controller"]);
        let l = a.plugged.as_ref().unwrap().list.clone();
        let (pedal, new) = (&l[0], &l[1]);
        assert_eq!((a.stand(new), a.stand(pedal)), (Stand::Free, Stand::Midi));
        // on stage it isn't offered, unless the show has lost its own
        a.stage = true;
        assert_eq!(a.stand(new), Stand::Locked);
        a.use_new(new);
        assert_eq!(a.st.device, None);
        a.home = Some("Old box".into());
        assert_eq!(a.stand(new), Stand::Free);
        (a.stage, a.home) = (false, None);
        a.use_new(pedal);
        assert_eq!(a.st.device, None, "no sound comes out of a pedal");
        a.use_new(new);
        assert_eq!((a.st.device.as_deref(), a.stand(new)), (Some(BOX.0), Stand::Soon));
        a.audio.name = BOX.0.into();
        assert_eq!(a.stand(new), Stand::Here);
        // the system's own choice is followed without being asked
        (a.st.device, a.audio.name, a.opened.0) = (None, MAC.0.into(), None);
        there(&mut a, &[BOX, MAC], &[]);
        assert_eq!(a.stand(new), Stand::Soon);
        a.audio.sh.pad_on.store(true, Relaxed);
        assert_eq!(a.stand(new), Stand::Free, "a pad that sounds stays where it is, until one asks for the other");
    }
    /// It comes back to the place in the song, which has a message of its own.
    #[test]
    fn the_shows_own_device_is_not_new() {
        let mut a = app(&[MAC, BOX]);
        there(&mut a, &[MAC], &[]);
        a.home = Some(BOX.0.into());
        there(&mut a, &[MAC, BOX], &[]);
        assert!(a.plugged.is_none());
    }
}
