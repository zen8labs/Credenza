//! Every text of the interface.

pub const PHOTO: &str = "Photo";
pub const FAVORITE: &str = "Favorite";
pub const ROTATE: &str = "Rotate";
pub const SLIDESHOW: &str = "Slideshow";
pub const TIME_PER_PHOTO: &str = "Time per photo";
pub const SHUFFLE: &str = "Shuffle";
pub const REPEAT: &str = "Repeat";

pub const TAKEN: &str = "Taken";
pub const CAMERA: &str = "Camera";
pub const LENS: &str = "Lens";
pub const EXPOSURE: &str = "Exposure";
pub const SIZE: &str = "Size";

pub const NOTHING: &str = "There are no photos here";

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Where the photo is, counted from 0.
pub fn place(at: usize, count: usize) -> String {
    format!("{} / {count}", at + 1)
}

pub fn quarters(quarters: u8) -> String {
    format!("{}°", u16::from(quarters) * 90)
}

pub fn on_or_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

pub fn seconds(seconds: u32) -> String {
    format!("{seconds} s")
}

pub fn size((width, height): (u32, u32)) -> String {
    format!("{width} × {height}")
}

/// A date as EXIF has it, such as `2024:06:12 06:10:00`. Cameras without a clock write zeros.
pub fn taken(exif: &str) -> Option<String> {
    let (date, time) = exif.split_once(' ')?;
    let mut date = date.splitn(3, ':').map(|part| part.parse::<usize>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let month = MONTHS.get(month.checked_sub(1)?)?;
    let mut time = time.splitn(3, ':').map(|part| part.parse::<u8>().ok());
    let (hour, minute) = (time.next()??, time.next()??);
    let is_real = year > 0 && (1..=31).contains(&day) && hour < 24 && minute < 60;
    is_real.then(|| format!("{day} {month} {year}, {hour:02}:{minute:02}"))
}

/// How long the photo was exposed, in seconds.
pub fn speed(seconds: f64) -> String {
    if seconds < 0.3 {
        format!("1/{} s", (1.0 / seconds).round())
    } else {
        format!("{} s", tenths(seconds))
    }
}

pub fn aperture(number: f64) -> String {
    format!("f/{}", tenths(number))
}

pub fn sensitivity(iso: u32) -> String {
    format!("ISO {iso}")
}

fn tenths(number: f64) -> f64 {
    (number * 10.0).round() / 10.0
}

/// In place of a photo that cannot be shown.
pub fn broken(name: &str) -> String {
    format!("{name} cannot be shown")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_dates_are_said() {
        let date = |exif| taken(exif);
        assert_eq!(
            date("2024:12:01 23:59:30").unwrap(),
            "1 December 2024, 23:59"
        );
        for wrong in [
            "0000:00:00 00:00:00",
            "2024:13:01 10:00:00",
            "2024:06:12",
            "    :  :     :  :  ",
        ] {
            assert_eq!(date(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn numbers_are_written_as_on_a_camera() {
        assert_eq!(
            [speed(0.004), speed(0.5), speed(2.0)],
            ["1/250 s", "0.5 s", "2 s"]
        );
        assert_eq!([aperture(1.8), aperture(8.0)], ["f/1.8", "f/8"]);
    }
}
