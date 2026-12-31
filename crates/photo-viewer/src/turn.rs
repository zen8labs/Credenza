//! How a photo lies in its file, and getting it upright.

use hub_picture::Region;

/// What brings a photo upright: first a mirror from left to right, if it is mirrored, then so
/// many quarters of a turn clockwise.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Turn {
    mirrored: bool,
    quarters: u8,
}

impl Turn {
    /// What the `orientation` in EXIF means, from 1 to 8.
    pub fn of_exif(orientation: u8) -> Self {
        let (mirrored, quarters) = match orientation {
            2 => (true, 0),
            3 => (false, 2),
            4 => (true, 2),
            5 => (true, 3),
            6 => (false, 1),
            7 => (true, 1),
            8 => (false, 3),
            _ => (false, 0),
        };
        Self { mirrored, quarters }
    }

    /// This, and then so many `quarters` more.
    pub fn and(self, quarters: u8) -> Self {
        Self {
            quarters: (self.quarters + quarters) % 4,
            ..self
        }
    }

    /// The size that something of this size has afterwards. The same turns it back.
    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.quarters.is_multiple_of(2) {
            (width, height)
        } else {
            (height, width)
        }
    }

    /// Where in the file this `region` of the upright photo is, which has this `size` in the
    /// file.
    pub fn in_file(self, region: Region, (width, height): (u32, u32)) -> Region {
        let Region {
            x,
            y,
            width: wide,
            height: high,
        } = region;
        // The turn undone, then the mirror.
        let region = match self.quarters {
            0 => region,
            1 => Region {
                x: y,
                y: height - x - wide,
                width: high,
                height: wide,
            },
            2 => Region {
                x: width - x - wide,
                y: height - y - high,
                ..region
            },
            _ => Region {
                x: width - y - high,
                y: x,
                width: high,
                height: wide,
            },
        };
        if self.mirrored {
            Region {
                x: width - region.x - region.width,
                ..region
            }
        } else {
            region
        }
    }

    /// Turns `pixels` of this `size`, as they are in the file.
    pub fn apply(self, pixels: Vec<u8>, size: (u32, u32)) -> Vec<u8> {
        if self == Self::default() {
            return pixels;
        }
        let (width, height) = (size.0 as usize, size.1 as usize);
        let old: &[[u8; 3]] = pixels.as_chunks().0;
        let (new_width, new_height) = self.size(size);
        let mut turned = Vec::with_capacity(pixels.len());
        for y in 0..new_height as usize {
            // Where the row begins in the file, and how far it is from one pixel to the next.
            let (x, y, step) = match self.quarters {
                0 => (0, y, (1, 0)),
                1 => (y, height - 1, (0, -1)),
                2 => (width - 1, height - 1 - y, (-1, 0)),
                _ => (width - 1 - y, 0, (0, 1)),
            };
            let (x, step) = if self.mirrored {
                (width - 1 - x, (-step.0, step.1))
            } else {
                (x, step)
            };
            let step = step.0 + step.1 * width as isize;
            let mut at = (y * width + x) as isize;
            for _ in 0..new_width {
                turned.extend_from_slice(&old[at as usize]);
                at += step;
            }
        }
        turned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photo of 3x2 pixels, `1 2 3` over `4 5 6`, as each orientation has it in the file.
    const FILES: [(u8, (u32, u32), &[u8]); 8] = [
        (1, (3, 2), &[1, 2, 3, 4, 5, 6]),
        (2, (3, 2), &[3, 2, 1, 6, 5, 4]),
        (3, (3, 2), &[6, 5, 4, 3, 2, 1]),
        (4, (3, 2), &[4, 5, 6, 1, 2, 3]),
        (5, (2, 3), &[1, 4, 2, 5, 3, 6]),
        (6, (2, 3), &[3, 6, 2, 5, 1, 4]),
        (7, (2, 3), &[6, 3, 5, 2, 4, 1]),
        (8, (2, 3), &[4, 1, 5, 2, 6, 3]),
    ];

    fn pixels(numbers: &[u8]) -> Vec<u8> {
        numbers.iter().flat_map(|number| [*number; 3]).collect()
    }

    #[test]
    fn every_orientation_ends_upright() {
        for (orientation, size, file) in FILES {
            let turn = Turn::of_exif(orientation);
            assert_eq!(turn.size(size), (3, 2), "{orientation}");
            let upright = turn.apply(pixels(file), size);
            assert_eq!(upright, pixels(&[1, 2, 3, 4, 5, 6]), "{orientation}");
        }
    }

    #[test]
    fn a_part_of_the_photo_is_found_in_the_file() {
        // The `5 6` at the bottom right.
        let part = Region {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };
        for (orientation, size, file) in FILES {
            let turn = Turn::of_exif(orientation);
            let found = turn.in_file(part, size);
            let rows = found.y..found.y + found.height;
            let numbers = rows.flat_map(|y| {
                let columns = found.x..found.x + found.width;
                columns.map(move |x| file[(y * size.0 + x) as usize])
            });
            let numbers = pixels(&numbers.collect::<Vec<_>>());
            let upright = turn.apply(numbers, (found.width, found.height));
            assert_eq!(upright, pixels(&[5, 6]), "{orientation}");
        }
    }

    #[test]
    fn four_quarters_are_none() {
        for orientation in 1..=8 {
            let turn = Turn::of_exif(orientation);
            assert_eq!(turn.and(1).and(3), turn);
        }
        let turned = Turn::default()
            .and(1)
            .apply(pixels(&[1, 2, 3, 4, 5, 6]), (3, 2));
        assert_eq!(turned, pixels(&[4, 1, 5, 2, 6, 3]));
    }
}
