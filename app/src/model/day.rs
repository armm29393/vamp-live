//! Days, counted since 1 January 1970, and how they are written.
use super::*;

pub const MONTHS: [Words; 12] = [
    Words("ม.ค.", "Jan"), Words("ก.พ.", "Feb"), Words("มี.ค.", "Mar"), Words("เม.ย.", "Apr"), Words("พ.ค.", "May"), Words("มิ.ย.", "Jun"),
    Words("ก.ค.", "Jul"), Words("ส.ค.", "Aug"), Words("ก.ย.", "Sep"), Words("ต.ค.", "Oct"), Words("พ.ย.", "Nov"), Words("ธ.ค.", "Dec"),
];
const WEEK: [Words; 7] = [Words("อา.", "Sun"), Words("จ.", "Mon"), Words("อ.", "Tue"), Words("พ.", "Wed"), Words("พฤ.", "Thu"), Words("ศ.", "Fri"), Words("ส.", "Sat")];

/// How a setlist keeps its date: "2026-12-31".
pub fn date(day: i64) -> String {
    crate::system::notes::clock(day.max(0) as u64 * 86400)[..10].into()
}
/// The other way round. None for anything a person may have written instead, and for days that don't exist.
pub fn day(date: &str) -> Option<i64> {
    let mut n = date.trim().splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    // years begin in March here, so that a leap day comes last
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let n = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    (n >= 0 && self::date(n) == date.trim()).then_some(n)
}
fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(7) as usize
}
/// The first Sunday after this day.
pub fn sunday(day: i64) -> i64 {
    day + 7 - weekday(day) as i64
}
impl Lang {
    /// "Sun 3 Jan", with the year where it isn't clear.
    pub fn day(self, day: i64, year: bool) -> String {
        let s = date(day);
        let n = |r: std::ops::Range<usize>| s[r].parse::<usize>().unwrap_or(1);
        let (weekday, month, d) = (self.words(WEEK[weekday(day)]), self.words(MONTHS[n(5..7) - 1]), n(8..10));
        self.tell(&if year { msg!("{weekday} {day} {month} {year}", "{weekday} {day} {month} {year}", weekday, day = d, month, year = &s[..4]) } else { msg!("{weekday} {day} {month}", "{weekday} {day} {month}", weekday, day = d, month) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_dates_agree() {
        for d in (0..60_000).step_by(7).chain(11_000..11_800) {
            assert_eq!(day(&date(d)), Some(d));
        }
        assert_eq!((day("1970-01-01"), day("2026-12-29"), day(" 2026-12-29 ")), (Some(0), Some(20_816), Some(20_816)));
        for s in ["", "Sunday", "2026-02-30", "2026-13-01", "2026-1-5", "26-12-29", "2026-12", "2026-12-29 evening", "-5-1-1"] {
            assert_eq!(day(s), None, "{s}");
        }
        // a Tuesday, and what comes after it; on a Sunday it is the next one
        assert_eq!((date(sunday(20_816)), date(sunday(sunday(20_816)))), ("2027-01-03".into(), "2027-01-10".into()));
        assert_eq!(Lang::En.day(20_821, true), "Sun 3 Jan 2027");
        assert_eq!(crate::screen::thai::plain(&Lang::Th.day(20_821, false)), "อา. 3 ม.ค.");
        let d = crate::system::today();
        assert!((d - (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 86400) as i64).abs() <= 1, "{d}");
    }
}
