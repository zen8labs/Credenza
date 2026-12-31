//! What tests need: a folder of their own, and photos to put in it.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgb, RgbImage};

/// A folder that is gone when this is.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("photo-viewer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes a file, and the folders it is in.
    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A photo with these colors.
pub fn jpeg(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    RgbImage::from_fn(width, height, |x, y| Rgb(color(x, y)))
        .write_to(&mut file, ImageFormat::Jpeg)
        .unwrap();
    file.into_inner()
}

/// The same with a segment of this kind at its beginning.
fn with_segment(jpeg: &[u8], kind: u8, contents: &[&[u8]]) -> Vec<u8> {
    let contents = contents.concat();
    let size = u16::try_from(contents.len() + 2).unwrap().to_be_bytes();
    [&jpeg[..2], &[0xff, kind], &size, &contents, &jpeg[2..]].concat()
}

pub fn with_exif(jpeg: &[u8], exif: &[u8]) -> Vec<u8> {
    with_segment(jpeg, 0xe1, &[b"Exif\0\0", exif])
}

pub fn with_profile(jpeg: &[u8], profile: &[u8]) -> Vec<u8> {
    with_segment(jpeg, 0xe2, &[b"ICC_PROFILE\0\x01\x01", profile])
}

/// EXIF with this orientation, and if it is `full` with all else that is read.
pub fn exif(orientation: u16, full: bool) -> Vec<u8> {
    use exif::{Field, In, Rational, Tag, Value};
    let field = |tag, value| Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    };
    let text = |text: &str| Value::Ascii(vec![text.into()]);
    let ratio = |num, denom| Value::Rational(vec![Rational { num, denom }]);
    let mut fields = vec![field(Tag::Orientation, Value::Short(vec![orientation]))];
    if full {
        fields.extend([
            field(Tag::Make, text("Apple")),
            field(Tag::Model, text("iPhone 15 Pro")),
            field(Tag::LensModel, text("Main ")),
            field(Tag::DateTimeOriginal, text("2024:06:12 06:10:00")),
            field(Tag::ExposureTime, ratio(1, 250)),
            field(Tag::FNumber, ratio(18, 10)),
            field(Tag::PhotographicSensitivity, Value::Short(vec![200])),
        ]);
    }
    let mut writer = exif::experimental::Writer::new();
    fields.iter().for_each(|field| writer.push_field(field));
    let mut bytes = Cursor::new(Vec::new());
    writer.write(&mut bytes, true).unwrap();
    bytes.into_inner()
}
