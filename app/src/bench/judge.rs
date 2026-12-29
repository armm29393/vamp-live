//! What a test means. The limits are our own estimates: nobody has measured where a show begins to go wrong.
use super::{End, Numbers, Report};
use crate::app::check::{Found, Weight};
use crate::app::App;
use crate::model::*;

/// More than this share of the time a block lasts, in percent, and there is little left for a heavier song.
const TIGHT: f64 = 50.0;
/// Pictures per second below which the screen is seen to jerk. The app asks for 60.
const SMOOTH: f64 = 45.0;
/// The screen stood still for so long, in ms.
const STILL: f64 = 1000.0;
/// Nobody looked after pedals and phones for so long, in ms.
const DEAF: f64 = 400.0;
/// Minutes for the sounds of a whole setlist, after which it is better done at home.
const LATE: f64 = 30.0;
/// The setlist this is worked out for: ten songs of five minutes with fifteen tracks, in seconds of sound.
const SETLIST: f64 = 10.0 * 300.0 * 15.0;

/// How often the sound was not there in time.
fn holes(n: &Numbers) -> usize {
    n.gaps.max(n.over)
}
/// With nothing in the way there may be no hole at all. A single one can come from something that happened just then.
fn alone(n: &Numbers) -> Weight {
    match holes(n) {
        _ if n.stuck || n.blocks == 0 => Weight::Bad,
        0 if n.load_99 <= TIGHT => Weight::Good,
        0 | 1 => Weight::Look,
        _ => Weight::Bad,
    }
}

impl App {
    /// The answer in a few words.
    pub fn bench_head(&self, r: &Report) -> (Weight, String) {
        let l = self.bench_found(r);
        let n = l.iter().filter(|f| f.weight == Weight::Look).count();
        let w = l.iter().map(|f| f.weight).min().filter(|w| *w < Weight::Note).unwrap_or(Weight::Good);
        let s = match w {
            Weight::Bad => self.t("ไม่ควรใช้เครื่องนี้หน้างาน", "Don't take this computer to a show").into(),
            Weight::Look => self.tell(msg!("ใช้ได้ แต่ระวัง {n} เรื่องนี้", "It will do, but mind {n} thing" | "It will do, but mind {n} things"; n)),
            _ => self.t("เครื่องนี้ไหว ใช้หน้างานได้", "This computer is up to a show").into(),
        };
        (w, s)
    }
    /// One line for each thing that was tested, worst first.
    pub fn bench_found(&self, r: &Report) -> Vec<Found> {
        let mut l = vec![];
        let mut add = |weight, text: String, more: String| l.push(Found { weight, text, more, mend: None });
        let again = self.t("ลองปิดแอปอื่นให้หมดแล้วทดสอบใหม่ ถ้ายังเป็นอีก ให้ใช้เครื่องอื่น", "Close all other apps and test again. If it happens again, use another computer");
        match &r.end {
            End::Done => {}
            End::Failed(why) => {
                add(Weight::Bad, self.t("ทดสอบไม่สำเร็จ", "The test couldn't be done").into(), why.clone());
                return l;
            }
            End::Crashed(why) => {
                add(Weight::Bad, self.t("แอปปิดตัวเองระหว่างทดสอบ", "The app was gone in the middle of the test").into(), why.clone());
                return l;
            }
            End::Hung => {
                add(Weight::Bad, self.t("ทดสอบไม่จบ เครื่องช้าเกินไปหรือค้าง", "The test never came to an end: the computer is too slow, or it hung").into(), again.into());
                return l;
            }
        }
        // the sound, which is what a show stands or falls with
        for (n, hot) in [(Some(&r.calm), false), (r.hot.as_ref(), true)] {
            let Some(n) = n else { continue };
            let (w, times, most) = (alone(n), holes(n), n.load_99.ceil() as u32);
            let text = match (n.stuck || n.blocks == 0, times, hot) {
                (true, ..) => self.t("เพลงหยุดกลางคัน หรือเพลงถัดไปไม่มา", "A song stopped, or the next one didn't come").into(),
                (_, 0, false) => self.tell(msg!("เสียงไม่หลุดเลย ใช้แรงเครื่อง {n}%", "The sound never broke off. It takes {n}% of what there is", n = most)),
                (_, 0, true) => self.tell(msg!("เครื่องร้อนแล้วเสียงก็ยังไม่หลุด ใช้แรงเครื่อง {n}%", "Hot as well, the sound never broke off. It takes {n}% of what there is", n = most)),
                (_, _, false) => self.tell(msg!("เสียงหลุด {times} ครั้ง ทั้งที่ไม่มีอะไรรบกวน", "The sound broke off {times} time with nothing in the way" | "The sound broke off {times} times with nothing in the way"; times)),
                (_, _, true) => self.tell(msg!("เครื่องร้อนแล้วเสียงหลุด {times} ครั้ง", "The sound broke off {times} time once the computer was hot" | "The sound broke off {times} times once the computer was hot"; times)),
            };
            let more = match w {
                Weight::Good => self.tell(msg!("เล่นพร้อมกัน {n} แทร็ก กับคลิก ไกด์ และแพด", "With {n} tracks at once, the click, the guide and a pad", n = r.tracks)),
                Weight::Look if times == 0 => self.t("เหลือแรงน้อย เพลงที่มีแทร็กเยอะกว่านี้อาจไม่ไหว", "Little is left: songs with more tracks may be too much").into(),
                _ => again.into(),
            };
            add(w, text, more);
        }
        let times = holes(&r.busy);
        if times == 0 && !r.busy.stuck {
            add(Weight::Good, self.t("มีแอปอื่นแย่งเครื่องหนัก ๆ เสียงก็ไม่หลุด", "Other apps can keep the computer busy and the sound stays whole").into(), String::new());
        } else {
            let more = self.t("วันงานให้ปิดแอปอื่นให้หมดก่อนเล่น", "At a show, close every other app before playing").into();
            add(Weight::Look, self.tell(msg!("เสียงหลุด {times} ครั้งตอนมีแอปอื่นแย่งเครื่อง", "The sound broke off {times} time with other apps busy" | "The sound broke off {times} times with other apps busy"; times)), more);
        }
        // the screen and the controls
        let n = [Some(&r.calm), r.hot.as_ref()].into_iter().flatten().min_by(|a, b| a.pics.total_cmp(&b.pics)).unwrap_or(&r.calm);
        let (pics, still) = (n.pics.round() as u32, n.pic_max.max(n.look_max));
        let secs = format!("{:.1}", still / 1000.0);
        let more = self.t("เสียงไม่ได้สะดุดตาม แต่ปุ่มจะตอบสนองช้า", "The sound doesn't mind, but keys answer late").to_string();
        if n.pics < SMOOTH {
            add(Weight::Look, self.tell(msg!("หน้าจอกระตุก {n} ภาพต่อวินาที ค้างนานสุด {secs} วินาที", "The screen jerks: {n} pictures a second, and it stood still for up to {secs} s", n = pics, secs = secs)), more);
        } else if n.pic_max > STILL || n.look_max > DEAF {
            add(Weight::Look, self.tell(msg!("แอปค้างไปชั่วขณะ นานสุด {secs} วินาที", "The app stood still for a moment: {secs} s at worst", secs = secs)), more);
        } else {
            add(Weight::Good, self.tell(msg!("หน้าจอลื่น {n} ภาพต่อวินาที", "The screen is smooth: {n} pictures a second", n = pics)), String::new());
        }
        // getting ready
        let mins = |speed: f64| (SETLIST / speed.max(0.01) / 60.0).ceil().max(1.0) as u32;
        let (as_is, moved) = (mins(r.prep), mins(r.prep_moved));
        let more = self.tell(msg!("คิดจากเซ็ต 10 เพลง เพลงละ 5 นาที 15 แทร็ก ถ้าเปลี่ยนคีย์หรือเทมโปทุกเพลงจะเป็นราว {n} นาที", "For 10 songs of 5 minutes with 15 tracks. With every song in another key or tempo it is about {n} min", n = moved));
        let w = if as_is as f64 > LATE { Weight::Look } else { Weight::Good };
        add(w, self.tell(msg!("เตรียมเสียงทั้งเซ็ตใช้ราว {n} นาที", "Getting a whole setlist ready takes about {n} min", n = as_is)), more);
        // how the computer was
        if r.state.heat >= 2 {
            add(Weight::Look, self.t("เครื่องร้อนจนต้องลดความเร็วลง", "The computer got so hot that it slowed down").into(), self.t("วางในที่อากาศถ่ายเท อย่าให้โดนแดดหรือไฟเวที", "Keep it in the open, away from the sun and the stage lights").into());
        }
        if r.state.memory >= 1 {
            add(Weight::Look, self.t("แรมใกล้เต็มระหว่างทดสอบ", "The memory was nearly full").into(), self.t("ปิดแอปอื่นก่อนเล่น โดยเฉพาะเบราว์เซอร์", "Close other apps before playing, the browser above all").into());
        }
        if r.state.saving {
            add(Weight::Look, self.t("โหมดประหยัดพลังงานของเครื่องเปิดอยู่", "The computer's low power mode is on").into(), self.t("ปิดก่อน แล้วทดสอบใหม่ ผลจะตรงกว่านี้", "Turn it off and test again for a truer answer").into());
        }
        if r.state.battery == Some(true) {
            add(Weight::Note, self.t("ทดสอบตอนใช้แบตเตอรี่", "Tested on the battery").into(), self.t("วันงานให้เสียบสายชาร์จไว้", "At a show, keep the charger in").into());
        }
        if r.device.is_empty() {
            add(Weight::Look, self.t("เปิดอุปกรณ์เสียงไม่ได้ จึงยังไม่ได้ทดสอบกับของจริง", "No sound device could be opened, so none was tested").into(), String::new());
        } else {
            let more = self.t("ถ้าวันงานใช้ตัวอื่น ให้เสียบตัวนั้นแล้วทดสอบอีกครั้ง", "If another one is used at the show, plug that in and test again").into();
            add(Weight::Note, self.tell(msg!("ทดสอบกับ {device}", "Tested with {device}", device = r.device)), more);
        }
        // what is only worth knowing comes last here
        l.sort_by_key(|f| (f.weight == Weight::Note, f.weight));
        l
    }
    /// All of it as text, for sending to somebody. What happened second by second is only in the file.
    pub fn bench_text(&self, r: &Report) -> String {
        let c = &r.computer;
        let mut s = format!("Vamp Live {}\n{}, {}, {} cores, {:.0} GB, {}\n{}\n\n", r.app, c.model, c.chip, c.cores, c.ram_gb, c.system, crate::system::notes::clock(r.at) + " UTC");
        s += &format!("{}\n", self.bench_head(r).1);
        for f in self.bench_found(r) {
            let m = match f.weight {
                Weight::Bad => "[X]",
                Weight::Look => "[!]",
                Weight::Note => "[i]",
                Weight::Good => "[OK]",
            };
            s += &format!("{m} {}\n", f.text);
            if !f.more.is_empty() {
                s += &format!("     {}\n", f.more);
            }
        }
        s += &format!("\n{}\n", serde_json::to_string_pretty(r).unwrap_or_default());
        crate::screen::thai::plain(&s).to_string()
    }
}
