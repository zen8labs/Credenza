//! Pictures as large as they are shown, and how they move.
//!
//! [`scale`] makes a part of a picture in the size it has on the screen, [`bands`] cuts that for
//! the graphics card, and a [`Glide`] gets something somewhere without a jolt. For threads that
//! make pictures, and windows that show them.

#![forbid(unsafe_code)]

mod glide;
mod names;

use std::path::Path;

use anyhow::{Context, Result};
pub use fast_image_resize::Resizer;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeOptions};
pub use glide::Glide;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
pub use names::compare_names;
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// Pictures with more pixels than this are not made larger than what they show is. The graphics
/// card does the rest, and at that size it shows little.
const MAX_ENLARGED: u64 = 12_000_000;
/// The longest side graphics cards take.
const MAX_SIDE: u32 = 16_384;

/// How many pixels a band of a picture has. The graphics card gets a band when it comes into
/// view, which for a whole page can take longer than a frame.
const BAND: u32 = 1 << 20;
/// How many rows a band has in common with the next, so that no line shows between them.
const OVERLAP: u32 = 2;

const JPEG_QUALITY: u8 = 88;

/// A part of a picture, in its pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    /// All of a picture of this size.
    pub fn whole(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

/// A band of a picture, and the row it begins at.
pub type Pixels = (u32, SharedPixelBuffer<Rgba8Pixel>);

/// The size to make a picture in that shows this `region` and has this `width` and `height` on
/// the screen.
pub fn size_to_make((width, height): (f32, f32), region: Region) -> (u32, u32) {
    let (width, height) = (width as u32, height as u32);
    let source = u64::from(region.width) * u64::from(region.height);
    let wanted = u64::from(width) * u64::from(height);
    let (width, height) = if wanted > source && wanted > MAX_ENLARGED {
        (region.width, region.height)
    } else {
        (width, height)
    };
    let shrink = (MAX_SIDE as f32 / width.max(height) as f32).min(1.0);
    let side = |side: u32| ((side as f32 * shrink) as u32).max(1);
    (side(width), side(height))
}

/// The `region` of a picture in this size, as red, green and blue by turns.
pub fn scale(
    picture: &RgbImage,
    region: Region,
    (width, height): (u32, u32),
    resizer: &mut Resizer,
) -> Result<Vec<u8>> {
    let (whole_width, whole_height) = picture.dimensions();
    let source = ImageRef::new(whole_width, whole_height, picture.as_raw(), PixelType::U8x3)?;
    // The size the picture has may not be the one it said it has.
    let x = region.x.min(whole_width - 1);
    let y = region.y.min(whole_height - 1);
    let options = ResizeOptions::new().crop(
        x.into(),
        y.into(),
        region.width.min(whole_width - x).into(),
        region.height.min(whole_height - y).into(),
    );
    let mut target = Image::new(width, height, PixelType::U8x3);
    resizer.resize(&source, &mut target, &options)?;
    Ok(target.into_vec())
}

/// This `region` of a picture, with no side longer than `most`.
pub fn shrink(picture: &RgbImage, region: Region, most: u32) -> Result<RgbImage> {
    let (width, height) = (region.width, region.height);
    let by = (f64::from(most) / f64::from(width.max(height))).min(1.0);
    let side = |side: u32| ((f64::from(side) * by).round() as u32).max(1);
    let size = (side(width), side(height));
    let pixels = scale(picture, region, size, &mut Resizer::new())?;
    let picture = RgbImage::from_raw(size.0, size.1, pixels);
    picture.context("the picture has another size")
}

/// Red, green and blue as a picture, band by band. It has an alpha channel, though nothing shows
/// through, as graphics cards take that sooner.
pub fn bands(colors: &[u8], (width, height): (u32, u32)) -> Vec<Pixels> {
    let rows = (BAND / width).max(OVERLAP);
    let colors: &[[u8; 3]] = colors.as_chunks().0;
    let band = |from: u32| {
        let to = (from + rows + OVERLAP).min(height);
        let mut pixels = SharedPixelBuffer::new(width, to - from);
        let colors = colors[(from * width) as usize..].iter();
        for (pixel, [r, g, b]) in pixels.make_mut_slice().iter_mut().zip(colors) {
            *pixel = Rgba8Pixel::new(*r, *g, *b, 255);
        }
        (from, pixels)
    };
    (0..height).step_by(rows as usize).map(band).collect()
}

/// Writes `picture` as a JPEG to `path`. Whoever waits for that never sees half of it.
pub fn save_jpeg(picture: &RgbImage, path: &Path) -> Result<()> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY).encode_image(picture)?;
    let beside = path.with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&beside, jpeg)?;
    std::fs::rename(&beside, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_pictures_are_left_to_the_graphics_card() {
        let small = Region::whole(400, 600);
        assert_eq!(size_to_make((800.0, 1200.0), small), (800, 1200));
        assert_eq!(size_to_make((4000.0, 6000.0), small), (400, 600));
        let long = Region::whole(800, 40_000);
        assert_eq!(size_to_make((1000.0, 50_000.0), long), (327, 16_384));
    }

    #[test]
    fn a_picture_shows_its_part_of_the_whole() {
        let mut page = RgbImage::new(100, 50);
        for (x, _, pixel) in page.enumerate_pixels_mut() {
            pixel.0 = if x < 50 { [255, 0, 0] } else { [0, 0, 255] };
        }
        let right = Region {
            x: 50,
            ..Region::whole(50, 50)
        };
        let part = scale(&page, right, (20, 20), &mut Resizer::new()).unwrap();
        // At the edge, scaling takes in a little of what is beside it.
        assert!(part.as_chunks::<3>().0.iter().all(|[_, _, b]| *b >= 240));
    }

    #[test]
    fn large_pictures_are_cut_into_bands() {
        let (width, height) = (2048, 1100);
        let row = |row: u32| [row as u8, (row >> 8) as u8, 0].repeat(width as usize);
        let colors: Vec<u8> = (0..height).flat_map(row).collect();
        let bands = bands(&colors, (width, height));
        let rows = bands.iter().map(|(from, band)| (*from, band.height()));
        // Each has the first rows of the next as well.
        assert_eq!(rows.collect::<Vec<_>>(), [(0, 514), (512, 514), (1024, 76)]);
        let first = bands[1].1.as_slice()[0];
        assert_eq!((first.r, first.g, first.a), (0, 2, 255));
    }
}
