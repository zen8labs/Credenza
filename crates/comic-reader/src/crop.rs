//! Finding the empty borders of a page.

use hub_picture::Region;
use image::RgbImage;

use crate::book::Size;
use crate::spreads::Half;

/// The most to cut off each side, as a share of it. A page that is nearly empty stays as it
/// is.
const MOST: f32 = 0.25;
/// How much of the border to leave, so that nothing touches the edge.
const MARGIN: f32 = 0.01;
/// How far from white or black a pixel of a border can be: scans are never clean.
const TOLERANCE: u32 = 48;
/// The share of pixels of a row that can be anything, for dust.
const DUST: f32 = 0.01;
/// Of how many pixels in a row one is looked at.
const EVERY: usize = 3;

/// All of a page of this `size`.
pub fn whole(size: Size) -> Region {
    Region::whole(size.width, size.height)
}

/// One `half` of a `region`, if that is asked for.
pub fn half_of(region: Region, half: Option<Half>) -> Region {
    let left = (region.width / 2).max(1);
    match half {
        None => region,
        Some(Half::Left) => Region {
            width: left,
            ..region
        },
        Some(Half::Right) => Region {
            x: region.x + left,
            width: (region.width - left).max(1),
            ..region
        },
    }
}

/// What is left of `page` without its empty borders.
pub fn find(page: &RgbImage) -> Region {
    let (width, height) = page.dimensions();
    let whole = Region::whole(width, height);
    let rows = |y| empty((0..width).step_by(EVERY).map(move |x| luma(page, x, y)));
    let (top, bottom) = trim(height, rows);
    // Only what is left counts now: a border above can be of another color.
    let columns = |x| {
        let rows = (top..height - bottom).step_by(EVERY);
        empty(rows.map(move |y| luma(page, x, y)))
    };
    let (left, right) = trim(width, columns);
    let region = Region {
        x: left,
        y: top,
        width: width - left - right,
        height: height - top - bottom,
    };
    if region.width == 0 || region.height == 0 {
        whole
    } else {
        region
    }
}

/// How much to cut off at both ends of `length`, given which lines are empty.
fn trim(length: u32, is_empty: impl Fn(u32) -> bool) -> (u32, u32) {
    let most = (length as f32 * MOST) as u32;
    let margin = (length as f32 * MARGIN) as u32;
    let count = |lines: &mut dyn Iterator<Item = u32>| {
        let empty = lines.take_while(|&line| is_empty(line)).count() as u32;
        // More than a border: there is no telling where the page begins.
        if empty > most {
            0
        } else {
            empty.saturating_sub(margin)
        }
    };
    (
        count(&mut (0..length).take(most as usize + 1)),
        count(&mut (0..length).rev().take(most as usize + 1)),
    )
}

/// Whether a line is all paper, or all black.
fn empty(line: impl Iterator<Item = u32>) -> bool {
    let (mut all, mut light, mut dark) = (0u32, 0u32, 0u32);
    for luma in line {
        all += 1;
        light += u32::from(luma >= 255 - TOLERANCE);
        dark += u32::from(luma <= TOLERANCE);
    }
    let enough = all as f32 * (1.0 - DUST);
    light as f32 >= enough || dark as f32 >= enough
}

fn luma(page: &RgbImage, x: u32, y: u32) -> u32 {
    let [r, g, b] = page.get_pixel(x, y).0.map(u32::from);
    (r * 3 + g * 6 + b) / 10
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    /// A page of 100x200 with something gray in it.
    fn page(paper: u8, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> RgbImage {
        RgbImage::from_fn(100, 200, |at_x, at_y| {
            let inside = x.contains(&at_x) && y.contains(&at_y);
            Rgb([if inside { 128 } else { paper }; 3])
        })
    }

    #[test]
    fn borders_are_cut_off_but_for_a_margin() {
        let region = Region {
            x: 9,
            y: 18,
            width: 72,
            height: 164,
        };
        for paper in [255, 230, 0, 30] {
            assert_eq!(find(&page(paper, 10..80, 20..180)), region, "{paper}");
        }
        let mut dusty = page(255, 10..80, 20..180);
        dusty.put_pixel(51, 3, Rgb([0; 3]));
        // One pixel of those that are looked at is not enough of a line to matter in a real
        // page, but it is in one this small.
        assert_eq!(find(&dusty).y, 1);
    }

    #[test]
    fn a_page_that_is_mostly_empty_stays_whole() {
        let whole = Region {
            x: 0,
            y: 0,
            width: 100,
            height: 200,
        };
        assert_eq!(find(&page(255, 0..0, 0..0)), whole);
        assert_eq!(find(&page(255, 40..60, 90..110)), whole);
        assert_eq!(find(&page(255, 0..100, 0..200)), whole);
    }

    #[test]
    fn halves_make_up_the_whole() {
        let region = Region {
            x: 10,
            y: 5,
            width: 101,
            height: 50,
        };
        let [left, right] = [Half::Left, Half::Right].map(|half| half_of(region, Some(half)));
        assert_eq!((left.x, left.width), (10, 50));
        assert_eq!((right.x, right.width), (60, 51));
        assert_eq!(half_of(region, None), region);
    }
}
