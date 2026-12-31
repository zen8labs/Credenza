//! What is in a comic: its pages in order, and what it says about itself.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use hub_picture::Region;
use image::{ImageReader, Limits, Rgb, RgbImage};
use serde::Deserialize;
use zip::ZipArchive;

use crate::crop::{half_of, whole};
use crate::names;
use crate::spreads::Half;

/// The most to decompress of a page: a crafted archive must not exhaust memory.
const MAX_PAGE_BYTES: u64 = 256 * 1024 * 1024;
/// The largest page accepted, per side and in decoded bytes.
const MAX_SIDE: u32 = 30_000;
const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;
/// The most of a `ComicInfo.xml` to read. Real ones are a few kilobytes.
const MAX_INFO_BYTES: u64 = 1024 * 1024;
/// How much of a page to read to know its size, where that is enough.
const HEAD_BYTES: u64 = 64 * 1024;
/// The size to assume of a page that does not say, which is the shape of most.
const USUAL_SIZE: Size = Size {
    width: 1000,
    height: 1500,
};

/// The size of a picture in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn is_wide(self) -> bool {
        self.width > self.height
    }
}

/// A comic whose pages can be read.
#[derive(Debug)]
pub struct Book {
    pub path: PathBuf,
    /// What it calls itself, or else its file.
    pub title: String,
    /// Whether it says that it is read from right to left.
    pub right_to_left: bool,
    /// How large each page is.
    pub sizes: Vec<Size>,
    /// Which file in the archive each page is.
    entries: Vec<usize>,
}

/// The files of an open archive.
pub struct Archive(ZipArchive<File>);

/// What is of interest in a `ComicInfo.xml`.
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Info {
    title: Option<String>,
    manga: Option<String>,
}

impl Book {
    /// Opens the comic at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        let mut archive = Archive::open(path)?;
        let (entries, info) = archive.contents()?;
        let sizes = entries.iter().map(|&entry| {
            archive.size(entry).unwrap_or_else(|error| {
                tracing::warn!(entry, "cannot tell the size of a page: {error:#}");
                USUAL_SIZE
            })
        });
        let sizes = sizes.collect();
        let right_to_left = info.is_right_to_left();
        Ok(Self {
            title: info.title_of(path),
            right_to_left,
            path: path.into(),
            sizes,
            entries,
        })
    }

    /// Decodes a page, through an `archive` that was opened for this comic.
    pub fn page(&self, archive: &mut Archive, page: usize) -> Result<RgbImage> {
        let entry = *self.entries.get(page).context("there is no such page")?;
        archive.decode(entry)
    }
}

/// The first page of the comic at `path`, and the part of it that is the front cover: it may
/// have been scanned together with the back.
pub fn cover(path: &Path) -> Result<(RgbImage, Region)> {
    let mut archive = Archive::open(path)?;
    let (entries, info) = archive.contents()?;
    let page = archive.decode(entries[0])?;
    let size = Size {
        width: page.width(),
        height: page.height(),
    };
    let front = match (size.is_wide(), info.is_right_to_left()) {
        (false, _) => None,
        (true, false) => Some(Half::Right),
        (true, true) => Some(Half::Left),
    };
    Ok((page, half_of(whole(size), front)))
}

/// What the comic at `path` calls itself, or else its file.
pub fn title_of(path: &Path) -> String {
    let info = Archive::open(path).and_then(|mut archive| Ok(archive.contents()?.1));
    // Whoever opens it will be told what is wrong with it.
    info.unwrap_or_default().title_of(path)
}

impl Info {
    fn title_of(self, path: &Path) -> String {
        let title = self.title.filter(|title| !title.trim().is_empty());
        title.unwrap_or_else(|| name_of(path))
    }

    fn is_right_to_left(&self) -> bool {
        self.manga.as_deref() == Some("YesAndRightToLeft")
    }
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        Ok(Self(ZipArchive::new(file).context("it is not a CBZ file")?))
    }

    /// The files in it that are pages, in order, of which there is at least one; and what is
    /// in its `ComicInfo.xml`.
    fn contents(&mut self) -> Result<(Vec<usize>, Info)> {
        let mut pages = Vec::new();
        let mut info = None;
        for index in 0..self.0.len() {
            let Ok(entry) = self.0.by_index_data(index) else {
                continue;
            };
            let name = String::from_utf8_lossy(entry.name_raw()).into_owned();
            if name.eq_ignore_ascii_case("ComicInfo.xml") {
                info = Some(index);
            } else if is_page(&name) {
                pages.push((name, index));
            }
        }
        ensure!(!pages.is_empty(), "there are no pages in it");
        pages.sort_by(|(a, _), (b, _)| names::compare(a, b));
        let info = info.and_then(|index| {
            let info = self.info(index);
            info.inspect_err(|error| tracing::warn!("cannot read ComicInfo.xml: {error:#}"))
                .ok()
        });
        let pages = pages.into_iter().map(|(_, index)| index);
        Ok((pages.collect(), info.unwrap_or_default()))
    }

    /// Decodes one of the pages.
    fn decode(&mut self, index: usize) -> Result<RgbImage> {
        let mut reader = reader(self.read(index, MAX_PAGE_BYTES)?)?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_DECODED_BYTES);
        reader.limits(limits);
        let image = reader.decode()?;
        if !image.color().has_alpha() {
            return Ok(image.into_rgb8());
        }
        // What can be seen through is paper.
        let image = image.into_rgba8();
        Ok(RgbImage::from_fn(image.width(), image.height(), |x, y| {
            let [r, g, b, alpha] = image.get_pixel(x, y).0.map(u16::from);
            Rgb([r, g, b].map(|part| ((part * alpha + 255 * (255 - alpha)) / 255) as u8))
        }))
    }

    /// The first `most` bytes of a file in it.
    fn read(&mut self, index: usize, most: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let entry = self.0.by_index(index)?;
        entry.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn size(&mut self, index: usize) -> Result<Size> {
        let dimensions = |bytes| Ok::<_, anyhow::Error>(reader(bytes)?.into_dimensions()?);
        let head = dimensions(self.read(index, HEAD_BYTES)?);
        // Something large can come before the size.
        let size = head.or_else(|_| dimensions(self.read(index, MAX_PAGE_BYTES)?));
        let (width, height) = size?;
        ensure!(width > 0 && height > 0, "it is empty");
        Ok(Size { width, height })
    }

    fn info(&mut self, index: usize) -> Result<Info> {
        let xml = self.read(index, MAX_INFO_BYTES)?;
        let xml = String::from_utf8_lossy(&xml);
        Ok(quick_xml::de::from_str(xml.trim_start_matches('\u{feff}'))?)
    }
}

fn reader(bytes: Vec<u8>) -> Result<ImageReader<Cursor<Vec<u8>>>> {
    Ok(ImageReader::new(Cursor::new(bytes)).with_guessed_format()?)
}

/// Whether a file in an archive is a page, by its `name`.
fn is_page(name: &str) -> bool {
    let hidden = |part: &str| part.starts_with('.') || part == "__MACOSX";
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    let extension = extension.unwrap_or_default().to_ascii_lowercase();
    matches!(&*extension, "jpg" | "jpeg" | "png" | "webp") && !name.split(['/', '\\']).any(hidden)
}

/// What the file at `path` is called, for people.
pub fn name_of(path: &Path) -> String {
    let name = path.file_stem().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use image::ImageFormat::{Jpeg, Png, WebP};

    use super::*;
    use crate::testing::{TempDir, picture};

    #[test]
    fn pages_are_in_order_and_everything_else_is_left_out() {
        let dir = TempDir::new("book");
        let info = "\u{feff}<?xml version=\"1.0\"?><ComicInfo><Title>Tom &amp; Jerry</Title>\
                    <Year>0</Year><Manga>YesAndRightToLeft</Manga><Pages><Page Image=\"0\"/>\
                    </Pages></ComicInfo>";
        let path = dir.comic(
            "a.cbz",
            &[
                ("p10.webp", picture(30, 40, [0, 0, 255], WebP)),
                ("ComicInfo.xml", info.into()),
                ("p2.PNG", picture(20, 10, [0, 255, 0], Png)),
                ("p1.jpg", picture(16, 24, [255, 0, 0], Jpeg)),
                ("__MACOSX/p1.jpg", vec![0]),
                (".thumb.jpg", vec![0]),
                ("notes.txt", vec![0]),
            ],
        );
        let book = Book::open(&path).unwrap();
        assert_eq!(book.title, "Tom & Jerry");
        assert_eq!(title_of(&path), "Tom & Jerry");
        assert!(book.right_to_left);
        let sizes: Vec<_> = book.sizes.iter().map(|s| (s.width, s.height)).collect();
        assert_eq!(sizes, [(16, 24), (20, 10), (30, 40)]);
        let mut archive = Archive::open(&path).unwrap();
        for (page, strongest) in [0, 1, 2].into_iter().enumerate() {
            let pixel = book.page(&mut archive, page).unwrap().get_pixel(5, 5).0;
            assert!(pixel[strongest] > 240, "page {page} is {pixel:?}");
        }
        assert!(book.page(&mut archive, 3).is_err());
    }

    #[test]
    fn what_is_broken_is_told_apart_from_what_can_be_read() {
        let dir = TempDir::new("broken");
        let good = picture(16, 24, [9, 9, 9], Png);
        let path = dir.comic("b 1.cbz", &[("1.jpg", vec![1, 2, 3]), ("2.png", good)]);
        let book = Book::open(&path).unwrap();
        assert_eq!((&*book.title, book.right_to_left), ("b 1", false));
        assert_eq!(book.sizes[0], USUAL_SIZE);
        let mut archive = Archive::open(&path).unwrap();
        assert!(book.page(&mut archive, 0).is_err());
        assert!(book.page(&mut archive, 1).is_ok());

        let none = dir.comic("none.cbz", &[("a.txt", vec![0])]);
        assert!(Book::open(&none).is_err());
        std::fs::write(dir.path().join("no.cbz"), "text").unwrap();
        assert!(Book::open(&dir.path().join("no.cbz")).is_err());
        assert_eq!(title_of(&dir.path().join("no.cbz")), "no");
        assert_eq!(title_of(&path), "b 1");
        assert!(Book::open(&dir.path().join("missing.cbz")).is_err());
    }
}
