//! When photos were taken.

use hub_traits::Stamp;

use crate::time::Moment;

/// When a photo was taken, by the clock of the camera: a day and a time without a time zone, as
/// cameras do not say in which one they are. To the second, as people take several in a minute.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Taken {
    year: u16,
    month: u8,
    day: u8,
    /// Hours, minutes and seconds, as seconds.
    second: u32,
}

/// What was read in a photo, and in which one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Dated {
    /// The photo as it was. If it is another one now, this says nothing about it.
    pub stamp: Stamp,
    /// When it was taken; `None` if it does not say so.
    pub taken: Option<Taken>,
}

const DAY: i64 = 24 * 60 * 60;

impl Taken {
    /// The day and the time. `None` if there is no such, as of a camera whose clock was never set.
    pub fn new([year, month, day]: [u32; 3], [hour, minute, second]: [u32; 3]) -> Option<Self> {
        let is_day = (1826..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_of(year, month)).contains(&day);
        // A leap second is the last one of its minute.
        let is_time = hour < 24 && minute < 60 && second <= 60;
        (is_day && is_time).then(|| Self {
            year: year as u16,
            month: month as u8,
            day: day as u8,
            second: hour * 3600 + minute * 60 + second.min(59),
        })
    }

    /// From a text that has the digits of a day and maybe a time, in that order, such as
    /// `2024:06:12 06:10:00` or `IMG_20240612_061000`. Other digits may be before and after it.
    pub fn in_text(text: &str) -> Option<Self> {
        let text = text.as_bytes();
        let starts = (0..text.len()).filter(|&at| {
            // Not in the middle of a longer number.
            text[at].is_ascii_digit() && (at == 0 || !text[at - 1].is_ascii_digit())
        });
        starts.into_iter().find_map(|at| {
            let mut digits = Digits(&text[at..]);
            let year = digits.take(4)?;
            let month = digits.after(b"-:._ ", 2)?;
            let day = digits.after(b"-:._ ", 2)?;
            let goes_on = digits.0.first().is_some_and(u8::is_ascii_digit);
            let time = digits.time();
            let taken = time.and_then(|time| Self::new([year, month, day], time));
            // A longer number that is no time is no day either.
            taken.or_else(|| Self::new([year, month, day], [0; 3]).filter(|_| !goes_on))
        })
    }

    /// From seconds since the Unix epoch, already moved to the time zone that is meant.
    pub fn from_unix(seconds: i64) -> Option<Self> {
        let days = seconds.div_euclid(DAY);
        // From 1970 back to a March that begins 400 years.
        let days = u32::try_from(days + 719_468).ok()?;
        let (era, day) = (days / 146_097, days % 146_097);
        let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let day = day - (153 * month + 2) / 5 + 1;
        // Counted from March.
        let (month, later) = if month < 10 {
            (month + 3, 0)
        } else {
            (month - 9, 1)
        };
        let year = year + era * 400 + later;
        let second = seconds.rem_euclid(DAY) as u32;
        Self::new(
            [year, month, day],
            [second / 3600, second / 60 % 60, second % 60],
        )
    }

    /// The year.
    pub fn year(self) -> u32 {
        self.year.into()
    }

    /// The month, from 1.
    pub fn month(self) -> u32 {
        self.month.into()
    }

    /// For showing it.
    pub fn moment(self) -> Moment {
        let (year, month) = (i32::from(self.year), i32::from(self.month));
        let day = i32::from(self.day);
        // Sakamoto's method, from 0 for Sunday.
        let of_month = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if month < 3 { year - 1 } else { year };
        let weekday = y + y / 4 - y / 100 + y / 400 + of_month[month as usize - 1] + day;
        Moment {
            year,
            month: month as u32,
            day: day as u32,
            weekday: ((weekday + 6) % 7) as u32,
            hour: self.second / 3600,
            minute: self.second / 60 % 60,
        }
    }

    /// As a number that keeps the order, for storing it: `20240612061000`.
    pub fn number(self) -> i64 {
        let day = i64::from(self.year) * 10_000 + i64::from(self.month) * 100 + i64::from(self.day);
        let time = i64::from(self.second);
        let time = time / 3600 * 10_000 + time / 60 % 60 * 100 + time % 60;
        day * 1_000_000 + time
    }

    /// What [`number`](Self::number) makes.
    pub fn from_number(number: i64) -> Option<Self> {
        let number = u64::try_from(number).ok()?;
        let two = |by: u64| (number / by % 100) as u32;
        let year = u32::try_from(number / 10_000_000_000).ok()?;
        Self::new(
            [year, two(100_000_000), two(1_000_000)],
            [two(10_000), two(100), two(1)],
        )
    }
}

fn days_of(year: u32, month: u32) -> u32 {
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Text that numbers are read from, one after the other.
struct Digits<'a>(&'a [u8]);

impl Digits<'_> {
    fn take(&mut self, count: usize) -> Option<u32> {
        let (digits, rest) = self.0.split_at_checked(count)?;
        let number = digits.iter().try_fold(0, |number, byte| {
            byte.is_ascii_digit()
                .then(|| number * 10 + u32::from(byte - b'0'))
        })?;
        self.0 = rest;
        Some(number)
    }

    /// A time of day after a day.
    fn time(&mut self) -> Option<[u32; 3]> {
        let hour = self.after(b"-_ T", 2)?;
        let minute = self.after(b"-:._ ", 2)?;
        let second = self.after(b"-:._ ", 2)?;
        Some([hour, minute, second])
    }

    /// The same after one of these signs, if there is one.
    fn after(&mut self, signs: &[u8], count: usize) -> Option<u32> {
        if let [first, rest @ ..] = self.0
            && signs.contains(first)
        {
            self.0 = rest;
        }
        self.take(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_found_in_names_as_programs_write_them() {
        let number = |text| Taken::in_text(text).map(Taken::number);
        for (name, expected) in [
            ("2024:06:12 06:10:07", 20240612061007),
            ("IMG_20240612_061007", 20240612061007),
            ("PXL_20240612_061007123", 20240612061007),
            ("20240612061007", 20240612061007),
            ("Screenshot from 2024-06-12 06-10-07", 20240612061007),
            ("Screenshot_2024-06-12-06-10-07-55", 20240612061007),
            ("photo_2024-06-12_06-10-07", 20240612061007),
            ("signal-2024-06-12-061007", 20240612061007),
            ("IMG-20240612-WA0003", 20240612000000),
            ("2024-06-12 Đà Lạt 12", 20240612000000),
            ("DSC 7 20240612", 20240612000000),
        ] {
            assert_eq!(number(name), Some(expected), "{name}");
        }
        for name in [
            "DSCF0001",
            "IMG_4032",
            "0000:00:00 00:00:00",
            "2024:13:01 10:00:00",
            "20230229",
            "1718172607123",
            "2024061",
            "202406123",
            "",
        ] {
            assert_eq!(number(name), None, "{name}");
        }
    }

    #[test]
    fn seconds_become_days() {
        for (seconds, expected) in [
            (0, 19700101000000),
            (-1, 19691231235959),
            (951_782_400, 20000229000000),
            (1_718_172_607, 20240612061007),
            (4_107_542_399, 21000228235959),
            (4_107_542_400, 21000301000000),
        ] {
            let taken = Taken::from_unix(seconds).unwrap();
            assert_eq!(taken.number(), expected);
            assert_eq!(Taken::from_number(expected), Some(taken));
        }
        assert_eq!(Taken::from_unix(i64::MAX), None);
        assert_eq!(Taken::from_number(-5), None);
    }

    #[test]
    fn it_is_shown_as_any_other_moment() {
        for (day, weekday) in [(20240612, 2), (20000229, 1), (20261231, 3), (20230101, 6)] {
            let moment = Taken::from_number(day * 1_000_000 + 61_007)
                .unwrap()
                .moment();
            assert_eq!(
                (moment.weekday, moment.hour, moment.minute),
                (weekday, 6, 10)
            );
        }
    }
}
