//! Photos in HEIF files, such as HEIC of phones and AVIF, by the libheif of the system. Which of
//! them it can decode depends on what is installed, so that is asked.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use hub_pipe::photo::EXTENSIONS;
use image::{DynamicImage, RgbImage, RgbaImage};
use libheif_rs::{
    ColorPrimaries, ColorSpace, CompressionFormat, DecodingOptions, HeifContext, ImageHandle,
    LibHeif, RgbChroma, StreamReader,
};

/// More than what comes before the pixels has in any photo.
const MAX_HEAD: u64 = 16 * 1024 * 1024;

/// A photo that is not decoded yet.
pub struct Heif {
    image: ImageHandle,
    /// Has the file that the pixels are read from, so it is dropped last.
    _context: HeifContext<'static>,
    /// Whether the file says itself which side is up. Then libheif sees to it, and EXIF, which
    /// often says the same, does not count.
    pub is_upright: bool,
}

/// Which files the machine can show, by what their names end in.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    let lib = LibHeif::new();
    let decodes = |format| !lib.decoder_descriptors(1, Some(format)).is_empty();
    let (hevc, av1) = (
        decodes(CompressionFormat::Hevc),
        decodes(CompressionFormat::Av1),
    );
    EXTENSIONS.into_iter().filter(move |it| match *it {
        "heic" | "heif" | "hif" => hevc,
        "avif" => av1,
        _ => true,
    })
}

/// Whether `file` is one of these. It is at its beginning again after that.
pub fn is_heif(file: &mut (impl Read + Seek)) -> std::io::Result<bool> {
    let mut head = Vec::new();
    file.by_ref().take(8).read_to_end(&mut head)?;
    file.rewind()?;
    Ok(head.get(4..) == Some(b"ftyp"))
}

impl Heif {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let is_upright = says_what_is_up(&mut file).unwrap_or_default();
        file.rewind()?;
        let size = file.metadata()?.len();
        let reader = StreamReader::new(BufReader::new(file), size);
        let context = HeifContext::read_from_reader(Box::new(reader))?;
        Ok(Self {
            image: context.primary_image_handle()?,
            _context: context,
            is_upright,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.image.width(), self.image.height())
    }

    pub fn exif(&self) -> Option<Vec<u8>> {
        let mut blocks = self.image.all_metadata().into_iter();
        let exif = blocks.find(|block| block.item_type.0 == *b"Exif")?;
        let mut exif = exif.raw_data;
        // It says first how much else there is before it.
        let before = u32::from_be_bytes(exif.first_chunk().copied()?);
        let start = usize::try_from(before).ok()?.checked_add(4)?;
        (start <= exif.len()).then(|| exif.split_off(start))
    }

    /// The ICC profile, if there is one.
    pub fn profile(&self) -> Option<Vec<u8>> {
        self.image.color_profile_raw().map(|profile| profile.data)
    }

    /// Which colors the numbers stand for, where that is said without a profile.
    pub fn primaries(&self) -> Option<ColorPrimaries> {
        let colors = self.image.color_profile_nclx();
        colors.map(|colors| colors.color_primaries())
    }

    pub fn decode(&self) -> Result<DynamicImage> {
        let has_alpha = self.image.has_alpha_channel();
        let (chroma, bytes) = match has_alpha {
            true => (RgbChroma::Rgba, 4),
            false => (RgbChroma::Rgb, 3),
        };
        let mut options = DecodingOptions::new().context("there is no memory")?;
        options.set_convert_hdr_to_8bit(true);
        let space = ColorSpace::Rgb(chroma);
        let image = LibHeif::new().decode(&self.image, space, Some(options))?;
        let plane = image.planes().interleaved.context("there are no pixels")?;
        let line = plane.width as usize * bytes;
        ensure!(line > 0 && plane.stride >= line, "it is empty");
        let lines = plane.data.chunks(plane.stride).take(plane.height as usize);
        let mut pixels = Vec::with_capacity(line * plane.height as usize);
        for each in lines {
            pixels.extend_from_slice(each.get(..line).context("there are pixels missing")?);
        }
        let (width, height) = (plane.width, plane.height);
        let image = match has_alpha {
            true => RgbaImage::from_vec(width, height, pixels).map(DynamicImage::from),
            false => RgbImage::from_vec(width, height, pixels).map(DynamicImage::from),
        };
        image.context("there are pixels missing")
    }
}

/// Whether something in the `file` is turned or mirrored by it.
fn says_what_is_up(file: &mut (impl Read + Seek)) -> Option<bool> {
    // Boxes in boxes. The first part of `meta` is its version.
    let meta = loop {
        let mut head = [0; 8];
        file.read_exact(&mut head).ok()?;
        let (kind, mut size, mut before) = (&head[4..], u64::from(number(&head)?), 8);
        if size == 1 {
            let mut long = [0; 8];
            file.read_exact(&mut long).ok()?;
            (size, before) = (u64::from_be_bytes(long), 16);
        }
        let inside = match size {
            // Until the end of the file.
            0 => MAX_HEAD,
            _ => size.checked_sub(before)?,
        };
        if kind == b"meta" {
            let mut meta = Vec::new();
            file.take(inside.min(MAX_HEAD))
                .read_to_end(&mut meta)
                .ok()?;
            break meta;
        }
        file.seek(SeekFrom::Current(inside.try_into().ok()?)).ok()?;
    };
    let properties = inside(meta.get(4..)?, b"iprp")?;
    let properties = inside(properties, b"ipco")?;
    Some(
        [b"irot", b"imir"]
            .iter()
            .any(|kind| inside(properties, kind).is_some()),
    )
}

/// What is in the first box of a `kind` among those in `bytes`.
fn inside<'a>(mut bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    loop {
        let size = usize::try_from(number(bytes)?).ok()?;
        let whole = bytes.get(..size)?;
        if whole.get(4..8)? == kind {
            return whole.get(8..);
        }
        bytes = &bytes[size.max(8).min(bytes.len())..];
    }
}

fn number(bytes: &[u8]) -> Option<u32> {
    bytes.first_chunk().copied().map(u32::from_be_bytes)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::testing::TempDir;

    fn boxed(kind: &[u8; 4], contents: &[&[u8]]) -> Vec<u8> {
        let contents = contents.concat();
        let size = u32::try_from(contents.len() + 8).unwrap().to_be_bytes();
        [&size, &kind[..], &contents].concat()
    }

    /// The beginning of a file with these properties.
    fn file(properties: &[&[u8]]) -> Vec<u8> {
        let properties = boxed(b"iprp", &[&boxed(b"ipco", properties)]);
        let handler = boxed(b"hdlr", &[b"pict"]);
        let meta = boxed(b"meta", &[&[0; 4], &handler, &properties]);
        [boxed(b"ftyp", &[b"heic"]), meta].concat()
    }

    #[test]
    fn a_file_can_say_which_side_is_up() {
        let says = |bytes: Vec<u8>| says_what_is_up(&mut Cursor::new(bytes));
        let size = boxed(b"ispe", &[&[0; 12]]);
        assert_eq!(says(file(&[&size])), Some(false));
        for kind in [b"irot", b"imir"] {
            assert_eq!(says(file(&[&size, &boxed(kind, &[&[1]])])), Some(true));
        }
        // Whatever is in it, there is an answer.
        let whole = file(&[&size]);
        for end in 0..whole.len() {
            assert_ne!(says(whole[..end].to_vec()), Some(true), "{end}");
        }
        assert_eq!(says(vec![0; 64]), None);
    }

    #[test]
    fn a_photo_is_decoded() {
        // Not every machine has a decoder.
        if !extensions().any(|extension| extension == "avif") {
            return;
        }
        let dir = TempDir::new("heif");
        let path = dir.file("red.avif", include_bytes!("testing/red.avif"));
        let photo = Heif::open(&path).unwrap();
        assert_eq!((photo.size(), photo.is_upright), ((64, 32), false));
        let pixels = photo.decode().unwrap().into_rgb8();
        assert_eq!(pixels.dimensions(), (64, 32));
        let [red, green, blue] = pixels.get_pixel(40, 20).0;
        let near = |one: u8, other: u8| one.abs_diff(other) < 8;
        assert!(near(red, 200) && near(green, 60) && near(blue, 60));
    }

    #[test]
    fn files_are_known_by_what_is_in_them() {
        let mut heif = Cursor::new(file(&[]));
        assert!(is_heif(&mut heif).unwrap());
        assert_eq!(heif.position(), 0);
        assert!(!is_heif(&mut Cursor::new(b"\xff\xd8\xff")).unwrap());
    }

    #[test]
    fn some_files_can_be_shown_everywhere() {
        let extensions: Vec<_> = extensions().collect();
        assert!(
            ["jpg", "png", "webp"]
                .iter()
                .all(|it| extensions.contains(it))
        );
    }
}
