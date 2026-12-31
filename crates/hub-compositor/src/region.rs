//! Where on the screen the player is.

use smithay::utils::{Logical, Point, Rectangle, Size};

/// How wide the sheet is for how high, which parts are of. It is as large as it can be in the middle
/// of the screen, so that what is around a part is where it belongs on any.
const SHEET: (i32, i32) = (16, 9);

/// What of the screen the player has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Region {
    /// All of it.
    Whole,
    /// A part of the sheet, in fractions of it.
    Part {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl Region {
    /// The part that is so far from the left and from the top, so wide and so high. Nothing if some
    /// of it would not be on the sheet.
    pub fn part([x, y, width, height]: [f64; 4]) -> Option<Self> {
        // Sums of fractions are not exact.
        let fits = |from: f64, size: f64| from >= 0.0 && size > 0.0 && from + size <= 1.0 + 1e-6;
        (fits(x, width) && fits(y, height)).then_some(Self::Part {
            x,
            y,
            width,
            height,
        })
    }

    /// The pixels of it on a screen of this `size`. An even number each way, as some players take
    /// no other, and never none.
    pub fn on(self, size: Size<i32, Logical>) -> Rectangle<i32, Logical> {
        let screen = Rectangle::from_size(size);
        let Self::Part {
            x,
            y,
            width,
            height,
        } = self
        else {
            return screen;
        };
        let sheet = Fitted::new(Rectangle::from_size(SHEET.into()), screen, false);
        let along = |from: f64, part: f64, whole: i32| {
            let start = (from * f64::from(whole)).round() as i32;
            let length = (part * f64::from(whole)).round() as i32;
            (start, (length & !1).max(2))
        };
        let whole = Size::<i32, Logical>::from(SHEET).to_f64();
        let whole = whole.upscale(sheet.scale).to_i32_round::<i32>();
        let (x, width) = along(x, width, whole.w);
        let (y, height) = along(y, height, whole.h);
        let origin = sheet.origin.to_i32_round();
        Rectangle::new(origin + Point::from((x, y)), (width, height).into())
    }
}

/// Where something is that is drawn larger or smaller than it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fitted {
    /// Where its own beginning is on the screen.
    pub origin: Point<f64, Logical>,
    /// How many pixels of the screen one of its own has.
    pub scale: f64,
}

impl Fitted {
    /// What is as large as `frame` as large as it can be in the middle of `area`, with its shape. If
    /// `never_larger`, only made smaller.
    pub fn new(
        frame: Rectangle<i32, Logical>,
        area: Rectangle<i32, Logical>,
        never_larger: bool,
    ) -> Self {
        let along = |own: i32, most: i32| f64::from(most) / f64::from(own.max(1));
        let scale = along(frame.size.w, area.size.w).min(along(frame.size.h, area.size.h));
        let scale = if never_larger { scale.min(1.0) } else { scale };
        Self::centred(frame, area, scale)
    }

    /// What is as large as `frame` all over `area`, with its shape. Something of its edges is cut off on each
    /// side, as old games leave them black.
    pub fn covering(frame: Rectangle<i32, Logical>, area: Rectangle<i32, Logical>) -> Self {
        const MORE: f64 = 1.1;
        let along = |own: i32, most: i32| f64::from(most) / f64::from(own.max(1));
        let scale = along(frame.size.w, area.size.w).max(along(frame.size.h, area.size.h));
        Self::centred(frame, area, scale * MORE)
    }

    fn centred(frame: Rectangle<i32, Logical>, area: Rectangle<i32, Logical>, scale: f64) -> Self {
        let drawn = frame.size.to_f64().upscale(scale).to_i32_round::<i32>();
        let rest = area.size.to_point() - drawn.to_point();
        // A pixel that is drawn as one is to be on one.
        let middle = area.loc + Point::from((rest.x / 2, rest.y / 2));
        Self {
            origin: middle.to_f64() - frame.loc.to_f64().upscale(scale),
            scale,
        }
    }

    /// What this `frame` of it has of the screen.
    pub fn area(self, frame: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let origin = self.on_screen(frame.loc.to_f64()).to_i32_round();
        let size = frame.size.to_f64().upscale(self.scale).to_i32_round();
        Rectangle::new(origin, size)
    }

    /// Where `place` of the screen is in it.
    pub fn within(self, place: Point<f64, Logical>) -> Point<f64, Logical> {
        (place - self.origin).downscale(self.scale)
    }

    /// Where `place` in it is on the screen.
    pub fn on_screen(self, place: Point<f64, Logical>) -> Point<f64, Logical> {
        self.origin + place.upscale(self.scale)
    }

    /// What is closest to `place` on the screen, of all that is in this `frame` of it.
    pub fn nearest(
        self,
        frame: Rectangle<i32, Logical>,
        place: Point<f64, Logical>,
    ) -> Point<f64, Logical> {
        let place = self.within(place);
        let along = |place: f64, start: i32, length: i32| {
            // What is as far as it is long is next to it.
            place.clamp(f64::from(start), f64::from(start + (length - 1).max(0)))
        };
        self.on_screen(Point::from((
            along(place.x, frame.loc.x, frame.size.w),
            along(place.y, frame.loc.y, frame.size.h),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_covers_an_area_leaves_nothing_of_it() {
        let area = Rectangle::from_size((256, 144).into());
        for size in [(720, 540), (912, 513), (432, 540), (1920, 800)] {
            let frame = Rectangle::from_size(size.into());
            let drawn = Fitted::covering(frame, area).area(frame);
            assert!(drawn.loc.x < 0 && drawn.loc.y < 0, "{size:?} {drawn:?}");
            let end = drawn.loc + drawn.size.to_point();
            assert!(end.x > 256 && end.y > 144, "{size:?} {drawn:?}");
        }
    }

    /// Reads `x,y,width,height`.
    fn parse(text: &str) -> Option<Region> {
        let numbers: Result<Vec<f64>, _> = text.split(',').map(str::parse).collect();
        Region::part(numbers.ok()?.try_into().ok()?)
    }

    fn pixels(region: &str, width: i32, height: i32) -> (i32, i32, i32, i32) {
        let area = parse(region).unwrap().on((width, height).into());
        (area.loc.x, area.loc.y, area.size.w, area.size.h)
    }

    #[test]
    fn a_region_is_the_same_part_of_any_screen() {
        assert_eq!(
            pixels("0.125,0.125,0.75,0.75", 1920, 1080),
            (240, 135, 1440, 810)
        );
        // Of the sheet, with the rest of the screen above and below it, or beside it.
        assert_eq!(
            pixels("0.125,0.125,0.75,0.75", 1280, 800),
            (160, 130, 960, 540)
        );
        assert_eq!(pixels("0,0,1,0.5", 2560, 1080), (320, 0, 1920, 540));
    }

    #[test]
    fn its_sizes_are_even_unless_it_is_the_whole_screen() {
        assert_eq!(pixels("0,0,0.5,0.5", 1366, 768), (0, 0, 682, 384));
        assert_eq!(pixels("0,0,0.0001,1", 160, 90), (0, 0, 2, 90));
        let whole = Region::Whole.on((1367, 767).into());
        assert_eq!(whole, Rectangle::from_size((1367, 767).into()));
    }

    #[test]
    fn what_is_not_on_the_sheet_is_no_region() {
        for text in [
            "",
            "0,0,1",
            "0,0,1,1,1",
            "0.5,0,0.6,1",
            "-0.1,0,1,1",
            "0,0,0,1",
            "a,0,1,1",
            "0,0,NaN,1",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
        assert!(parse("0.1,0.2,0.9,0.8").is_some());
    }

    fn fitted(frame: (i32, i32, i32, i32), never_larger: bool) -> (f64, f64, f64) {
        let (x, y, width, height) = frame;
        let frame = Rectangle::new((x, y).into(), (width, height).into());
        let area = Rectangle::new((100, 50).into(), (800, 600).into());
        let Fitted { origin, scale } = Fitted::new(frame, area, never_larger);
        (origin.x, origin.y, scale)
    }

    #[test]
    fn it_is_as_large_as_it_can_be_with_its_shape() {
        assert_eq!(fitted((0, 0, 800, 600), false), (100.0, 50.0, 1.0));
        assert_eq!(fitted((0, 0, 400, 300), false), (100.0, 50.0, 2.0));
        assert_eq!(fitted((0, 0, 400, 200), false), (100.0, 150.0, 2.0));
        assert_eq!(fitted((0, 0, 1600, 900), false), (100.0, 125.0, 0.5));
        // Shadows around it do not count.
        assert_eq!(fitted((10, 20, 400, 300), false), (80.0, 10.0, 2.0));
    }

    #[test]
    fn some_are_only_made_smaller() {
        assert_eq!(fitted((0, 0, 400, 300), true), (300.0, 200.0, 1.0));
        assert_eq!(fitted((0, 0, 1600, 1200), true), (100.0, 50.0, 0.5));
    }

    #[test]
    fn it_has_as_much_of_the_screen_as_is_drawn() {
        let area = Rectangle::new((100, 50).into(), (800, 600).into());
        // Without the shadows around it.
        let frame = Rectangle::new((10, 20).into(), (400, 200).into());
        let drawn = Fitted::new(frame, area, false).area(frame);
        assert_eq!(drawn, Rectangle::new((100, 150).into(), (800, 400).into()));
    }

    #[test]
    fn a_place_of_the_screen_is_found_in_it_and_back() {
        let area = Rectangle::new((100, 50).into(), (800, 600).into());
        let frame = Rectangle::from_size((400, 300).into());
        let fitted = Fitted::new(frame, area, false);
        assert_eq!(fitted.within((300.0, 150.0).into()), (100.0, 50.0).into());
        assert_eq!(
            fitted.on_screen((100.0, 50.0).into()),
            (300.0, 150.0).into()
        );
    }

    #[test]
    fn the_nearest_place_is_still_on_it() {
        let area = Rectangle::new((100, 50).into(), (800, 600).into());
        let frame = Rectangle::from_size((400, 300).into());
        let fitted = Fitted::new(frame, area, false);
        let nearest = |x: f64, y: f64| {
            let place = fitted.nearest(frame, (x, y).into());
            (place.x, place.y)
        };
        assert_eq!(nearest(300.0, 300.0), (300.0, 300.0));
        assert_eq!(nearest(0.0, 300.0), (100.0, 300.0));
        assert_eq!(nearest(2000.0, 2000.0), (898.0, 648.0));
    }
}
