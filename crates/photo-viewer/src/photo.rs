//! One photo in a file: what it says about itself, and its pixels.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, ensure};
use exif::{Exif, In, Tag, Value};
use hub_picture::{Region, Resizer, scale};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage};
use moxcms::{ColorProfile, Layout, TransformExecutor, TransformOptions};

use crate::texts;
use crate::turn::Turn;

/// The largest photo accepted, per side and in decoded bytes: 200 megapixels, which phones have.
const MAX_SIDE: u32 = 40_000;
const MAX_DECODED_BYTES: u64 = 640 * 1024 * 1024;
/// Photos with more bytes than this are decoded one at a time.
const LARGE: u64 = 80 * 1024 * 1024;

/// What is known of a photo without decoding it.
#[derive(Clone, PartialEq, Debug)]
pub struct Facts {
    /// As it is in the file.
    pub size: (u32, u32),
    pub turn: Turn,
    pub about: About,
}

/// How a photo was taken, as text; what the file does not say is not there. Where it was taken is
/// not read.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct About {
    pub taken: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub exposure: Option<String>,
}

/// The pixels of a photo as they are in the file, and what makes its colors those of a screen.
pub struct Decoded {
    pub pixels: RgbImage,
    colors: Option<Arc<dyn TransformExecutor<u8> + Send + Sync>>,
}

/// Reads what the photo at `path` says about itself.
pub fn look(path: &Path) -> Result<Facts> {
    let mut decoder = open(path)?;
    let exif = decoder.exif_metadata().ok().flatten().and_then(parse);
    Ok(Facts {
        size: decoder.dimensions(),
        turn: exif.as_ref().map(turn).unwrap_or_default(),
        about: exif.as_ref().map(about).unwrap_or_default(),
    })
}

/// Decodes the photo at `path`.
pub fn decode(path: &Path) -> Result<Decoded> {
    // Two of these at once would take more memory than there may be.
    static ONE_LARGE: Mutex<()> = Mutex::new(());
    let mut decoder = open(path)?;
    let is_large = decoder.total_bytes() > LARGE;
    let _alone = is_large.then(|| ONE_LARGE.lock().unwrap_or_else(PoisonError::into_inner));
    let profile = decoder.icc_profile().ok().flatten();
    let image = DynamicImage::from_decoder(decoder)?;
    let pixels = if image.color().has_alpha() {
        on_black(&image)?
    } else {
        image.into_rgb8()
    };
    Ok(Decoded {
        pixels,
        colors: profile.as_deref().and_then(colors),
    })
}

impl Decoded {
    /// The `region` of the photo in this `size`, both of them upright after this `turn`.
    pub fn make(
        &self,
        region: Region,
        size: (u32, u32),
        turn: Turn,
        resizer: &mut Resizer,
    ) -> Result<Vec<u8>> {
        // Turning and coloring come last, when there is least to do.
        let region = turn.in_file(region, self.pixels.dimensions());
        let in_file = turn.size(size);
        let mut pixels = scale(&self.pixels, region, in_file, resizer)?;
        if let Some(colors) = &self.colors {
            let mut colored = vec![0; pixels.len()];
            colors
                .transform(&pixels, &mut colored)
                .context("converting the colors")?;
            pixels = colored;
        }
        Ok(turn.apply(pixels, in_file))
    }

    /// How much memory it takes.
    pub fn bytes(&self) -> usize {
        self.pixels.len()
    }
}

fn open(path: &Path) -> Result<impl ImageDecoder + use<>> {
    let file = BufReader::new(File::open(path)?);
    let mut reader = ImageReader::new(file).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits);
    let decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    ensure!(width > 0 && height > 0, "it is empty");
    ensure!(
        width <= MAX_SIDE && height <= MAX_SIDE && decoder.total_bytes() <= MAX_DECODED_BYTES,
        "it is too large"
    );
    Ok(decoder)
}

/// What can be seen through shows what is around the photo.
fn on_black(image: &DynamicImage) -> Result<RgbImage> {
    let image = image.to_rgba8();
    let pixels = image.pixels().flat_map(|pixel| {
        let [r, g, b, alpha] = pixel.0.map(u16::from);
        [r, g, b].map(|part| (part * alpha / 255) as u8)
    });
    let (width, height) = image.dimensions();
    let image = RgbImage::from_vec(width, height, pixels.collect());
    image.context("there are pixels missing")
}

/// What brings colors of this ICC `profile` to those of a screen. Without that they are shown as
/// they are, which is right for most photos and not far off for the others.
fn colors(profile: &[u8]) -> Option<Arc<dyn TransformExecutor<u8> + Send + Sync>> {
    let transform = ColorProfile::new_from_slice(profile).and_then(|profile| {
        let screen = ColorProfile::new_srgb();
        let options = TransformOptions::default();
        profile.create_transform_8bit(Layout::Rgb, &screen, Layout::Rgb, options)
    });
    // Such as one for gray, which the pixels are not any more.
    let log = |error: &_| tracing::debug!(?error, "the color profile is not used");
    transform.inspect_err(log).ok()
}

fn parse(exif: Vec<u8>) -> Option<Exif> {
    // The decoder may leave the name of the segment before it.
    let exif = exif
        .strip_prefix(b"Exif\0\0")
        .map(<[u8]>::to_vec)
        .unwrap_or(exif);
    let mut reader = exif::Reader::new();
    let parsed = reader.continue_on_error(true).read_raw(exif);
    let parsed = parsed.or_else(|error| error.distill_partial_result(|_| {}));
    let log = |error: &_| tracing::debug!(%error, "EXIF cannot be read");
    parsed.inspect_err(log).ok()
}

fn turn(exif: &Exif) -> Turn {
    let field = exif.get_field(Tag::Orientation, In::PRIMARY);
    let orientation = field.and_then(|field| field.value.get_uint(0));
    Turn::of_exif(orientation.and_then(|it| it.try_into().ok()).unwrap_or(1))
}

fn about(exif: &Exif) -> About {
    let make = text(exif, Tag::Make);
    let camera = text(exif, Tag::Model).map(|model| {
        // Many models begin with who made them.
        let maker = make.as_deref().and_then(|make| make.split(' ').next());
        match (&make, maker) {
            (Some(make), Some(maker)) if !starts_with(&model, maker) => format!("{make} {model}"),
            _ => model,
        }
    });
    let speed = ratio(exif, Tag::ExposureTime).map(texts::speed);
    let aperture = ratio(exif, Tag::FNumber).map(texts::aperture);
    let sensitivity = exif.get_field(Tag::PhotographicSensitivity, In::PRIMARY);
    let sensitivity = sensitivity.and_then(|field| field.value.get_uint(0));
    let sensitivity = sensitivity.filter(|iso| *iso > 0).map(texts::sensitivity);
    let exposure: Vec<_> = [speed, aperture, sensitivity]
        .into_iter()
        .flatten()
        .collect();
    About {
        taken: text(exif, Tag::DateTimeOriginal).and_then(|taken| texts::taken(&taken)),
        camera,
        lens: text(exif, Tag::LensModel),
        exposure: (!exposure.is_empty()).then(|| exposure.join("   ")),
    }
}

fn starts_with(text: &str, start: &str) -> bool {
    text.to_lowercase().starts_with(&start.to_lowercase())
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    let Value::Ascii(lines) = &exif.get_field(tag, In::PRIMARY)?.value else {
        return None;
    };
    let text = String::from_utf8_lossy(lines.first()?);
    let text = text.replace(|char: char| char.is_control(), "");
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

fn ratio(exif: &Exif, tag: Tag) -> Option<f64> {
    let Value::Rational(values) = &exif.get_field(tag, In::PRIMARY)?.value else {
        return None;
    };
    let value = values.first()?.to_f64();
    (value.is_finite() && value > 0.0).then_some(value)
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;
    use crate::testing::{TempDir, exif, jpeg, with_exif, with_profile};

    #[test]
    fn a_photo_says_how_it_was_taken() {
        let dir = TempDir::new("facts");
        let photo = jpeg(60, 40, |_, _| [90, 90, 90]);
        let full = dir.file("full.jpg", &with_exif(&photo, &exif(6, true)));
        let facts = look(&full).unwrap();
        assert_eq!((facts.size, facts.turn), ((60, 40), Turn::of_exif(6)));
        let about = About {
            taken: Some("12 June 2024, 06:10".into()),
            camera: Some("Apple iPhone 15 Pro".into()),
            lens: Some("Main".into()),
            exposure: Some("1/250 s   f/1.8   ISO 200".into()),
        };
        assert_eq!(facts.about, about);
        let bare = dir.file("bare.jpg", &photo);
        assert_eq!(look(&bare).unwrap().about, About::default());
    }

    #[test]
    fn what_is_no_photo_is_an_error() {
        let dir = TempDir::new("broken");
        let photo = jpeg(600, 400, |x, y| [x as u8, y as u8, 7]);
        for (name, bytes) in [("empty.jpg", &b""[..]), ("text.jpg", b"This is text.")] {
            let path = dir.file(name, bytes);
            assert!(look(&path).is_err() && decode(&path).is_err(), "{name}");
        }
        assert!(look(&dir.file("head.jpg", &photo[..20])).is_err());
        assert!(look(&dir.path().join("none.jpg")).is_err());
    }

    #[test]
    fn colors_are_those_of_the_profile() {
        let dir = TempDir::new("colors");
        let photo = jpeg(16, 16, |_, _| [200, 60, 60]);
        let profile = ColorProfile::new_display_p3().encode().unwrap();
        let color = |name: &str, bytes: &[u8]| {
            let decoded = decode(&dir.file(name, bytes)).unwrap();
            let size = (4, 4);
            let whole = Region::whole(16, 16);
            let made = decoded.make(whole, size, Turn::default(), &mut Resizer::new());
            let made = made.unwrap();
            [made[0], made[1], made[2]]
        };
        let [red, green, _] = color("plain.jpg", &photo);
        assert!(red.abs_diff(200) < 4 && green.abs_diff(60) < 4);
        // The same numbers mean a stronger red there: 217, 42, 52 by the matrices of both.
        let [red, green, blue] = color("p3.jpg", &with_profile(&photo, &profile));
        let near = |one: u8, other: u8| one.abs_diff(other) < 6;
        assert!(
            near(red, 217) && near(green, 42) && near(blue, 52),
            "{red} {green} {blue}"
        );
        // One that makes no sense changes nothing.
        let [red, ..] = color("odd.jpg", &with_profile(&photo, b"nonsense"));
        assert!(red.abs_diff(200) < 4);
    }

    #[test]
    fn what_can_be_seen_through_is_black() {
        let mut image = image::RgbaImage::from_pixel(2, 1, image::Rgba([200, 100, 50, 255]));
        image.put_pixel(1, 0, image::Rgba([200, 100, 50, 0]));
        let image = on_black(&DynamicImage::ImageRgba8(image)).unwrap();
        assert_eq!(image.get_pixel(0, 0), &Rgb([200, 100, 50]));
        assert_eq!(image.get_pixel(1, 0), &Rgb([0, 0, 0]));
    }
}
