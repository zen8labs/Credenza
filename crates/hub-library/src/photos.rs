//! Scanning photo directories (ADR-0115).
//!
//! The folder a photo is in is its album. When it was taken says its EXIF, which is slow to read
//! for thousands of files: a scan opens none, and goes by what was read in the same file before,
//! then by a day in the name, then by when the file was changed. [`read_taken`] is for those that
//! nothing was read in yet. Where a photo was taken is never read.
//!
//! Videos in these folders are among the photos, but for the seconds of one that a phone keeps
//! with a photo of the same name.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use exif::{Exif, In, Tag, Value};
use hub_core::{ContentKind, Dated, Group, ItemDetails, ItemId, LibraryItem, Taken};
use hub_pipe::photo::{CLIPS, EXTENSIONS};
use hub_traits::{FileSystem, ReadSeek, Stamp, StorageError};

use crate::about::{About, Folder};
use crate::walk::{extension, file_name, stem, walk};

/// Folders in which storage devices keep small copies of photos, and what was deleted.
const NOT_ALBUMS: [&str; 4] = ["@eaDir", "@Recycle", "#recycle", "$RECYCLE.BIN"];

/// The most bytes in the video that a phone keeps with a photo, which is of three seconds. A larger
/// one with the name of a photo is something else.
const MAX_WITH_PHOTO: u64 = 16 * 1024 * 1024;

/// What is kept of photos, so that a scan need not open them.
pub struct Kept<'a> {
    /// What was read in them before, by the path.
    pub dates: &'a HashMap<PathBuf, Dated>,
    /// How many seconds the clocks here are ahead of UTC at a time since the Unix epoch.
    pub ahead: &'a dyn Fn(i64) -> i64,
    /// The folder with small pictures of them.
    pub thumbnails: &'a Path,
    /// What the names of those end in that can be shown on this machine.
    pub formats: &'a [String],
}

/// What a scan found of photos.
#[derive(Default)]
pub(crate) struct Found {
    pub items: Vec<LibraryItem>,
    /// The files of these, in the same order.
    pub photos: Vec<Photo>,
    /// How many are left out, as they cannot be shown.
    pub not_shown: usize,
}

/// The file of a photo that a scan found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Photo {
    /// The item that it is.
    pub id: ItemId,
    /// Where it is.
    pub path: PathBuf,
    /// Where the small picture of it is, once that is made. Another one if the photo changes.
    pub thumbnail: PathBuf,
    /// Tells it from what may be there later.
    pub stamp: Stamp,
    /// Whether it is known what it says about when it was taken, even if that is nothing.
    pub is_read: bool,
}

/// Scans `roots` for photos, leaving out the directories in `not`. What folders say about albums
/// goes to `about`.
pub(crate) fn scan(
    fs: &dyn FileSystem,
    roots: &[PathBuf],
    not: &[PathBuf],
    kept: &Kept<'_>,
    about: &mut About,
) -> Found {
    let (mut items, mut photos, mut not_shown) = (Vec::new(), Vec::new(), 0);
    // Of two directories one can be in the other.
    let mut seen = HashSet::new();
    for root in roots {
        let is_album = |dir: &Path| {
            let is_other = NOT_ALBUMS.contains(&file_name(dir).as_str());
            !is_other && !not.iter().any(|not| not == dir)
        };
        walk(fs, root, &is_album, &mut |dir, files| {
            let album = album(root, dir);
            let first = items.len();
            let is_shown = |path: &&PathBuf| kept.formats.contains(&extension(path));
            let shown = files.iter().filter(is_shown).map(|path| stem(path));
            let shown: HashSet<_> = shown.collect();
            for path in files {
                let is_clip = is_clip(path);
                if !is_clip && !is_photo(path) {
                    continue;
                }
                let id = ItemId::for_content(ContentKind::Photo, path);
                if !seen.insert(id) {
                    continue;
                }
                if !is_clip && !is_shown(&path) {
                    not_shown += 1;
                    continue;
                }
                let stamp = match fs.stamp(path) {
                    Ok(stamp) => stamp,
                    Err(error) => {
                        tracing::warn!(path = %path.display(), %error, "skipping a photo");
                        continue;
                    }
                };
                if is_clip && stamp.size <= MAX_WITH_PHOTO && shown.contains(&stem(path)) {
                    continue;
                }
                let known = kept.dates.get(path).filter(|known| known.stamp == stamp);
                let name = stem(path);
                let taken = known.and_then(|known| known.taken);
                let taken = taken
                    .or_else(|| Taken::in_text(&name))
                    .or_else(|| Taken::from_unix(stamp.modified + (kept.ahead)(stamp.modified)));
                let album = album.clone();
                let details = ItemDetails::Photo {
                    album,
                    taken,
                    is_clip,
                };
                let year = taken.map(Taken::year);
                let thumbnail = thumbnail(kept.thumbnails, id, stamp);
                let mut item = LibraryItem::new(name, path, year, details);
                item.metadata.cover = Some(thumbnail.clone());
                items.push(item);
                photos.push(Photo {
                    id,
                    path: path.clone(),
                    thumbnail,
                    stamp,
                    is_read: known.is_some(),
                });
            }
            if let Some(album) = album
                && items.len() > first
                && let Some(mut folder) = Folder::read(fs, dir, files)
            {
                // If its cover is one of the photos, it need not be loaded as large as that is.
                let mut photos = photos[first..].iter();
                let cover = photos.find(|photo| Some(&photo.path) == folder.said.cover.as_ref());
                if let Some(cover) = cover {
                    folder.said.cover = Some(cover.thumbnail.clone());
                }
                about.add(Group::Photos(album), &folder.said);
            }
        });
    }
    Found {
        items,
        photos,
        not_shown,
    }
}

/// Where in `folder` the small picture is of the photo `id` as it is by its `stamp`.
fn thumbnail(folder: &Path, id: ItemId, stamp: Stamp) -> PathBuf {
    folder.join(format!("{:016x}-{}.jpg", id.get(), stamp.modified))
}

/// The album for the photos in `dir`: its path from `root`, and none for those in that itself.
fn album(root: &Path, dir: &Path) -> Option<String> {
    let folders = dir.strip_prefix(root).ok()?.iter();
    let folders: Vec<_> = folders.map(|folder| folder.to_string_lossy()).collect();
    (!folders.is_empty()).then(|| folders.join("/"))
}

fn is_photo(path: &Path) -> bool {
    EXTENSIONS.contains(&extension(path).as_str())
}

/// Whether the file at `path` is a video.
fn is_clip(path: &Path) -> bool {
    CLIPS.contains(&extension(path).as_str())
}

/// When the photo or video at `path` says that it was taken. Fails if it cannot be read, but not if
/// it says nothing. Clocks here are `ahead` of UTC, which is what videos go by.
pub fn read_taken(
    fs: &dyn FileSystem,
    path: &Path,
    ahead: &dyn Fn(i64) -> i64,
) -> Result<Option<Taken>, StorageError> {
    let file = fs.open(path)?;
    if is_clip(path) {
        return match created(&mut BufReader::new(file)) {
            Ok(created) => Ok(created.and_then(|at| Taken::from_unix(at + ahead(at)))),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(None),
            Err(error) => Err(StorageError::Io(error.to_string())),
        };
    }
    let mut reader = exif::Reader::new();
    let exif = reader
        .continue_on_error(true)
        .read_from_container(&mut BufReader::new(file))
        // Of one with a fault in it, the rest.
        .or_else(|error| error.distill_partial_result(|_| {}));
    match exif {
        Ok(exif) => Ok(taken(&exif)),
        Err(exif::Error::Io(error)) if error.kind() != ErrorKind::UnexpectedEof => {
            Err(StorageError::Io(error.to_string()))
        }
        Err(_) => Ok(None),
    }
}

/// When an MP4 or a QuickTime `file` was made, in seconds since the Unix epoch. Nothing if it does
/// not say so, or is another file.
fn created(file: &mut BufReader<Box<dyn ReadSeek>>) -> std::io::Result<Option<i64>> {
    /// From 1904, which these count from, to 1970.
    const TO_1970: i64 = 2_082_844_800;
    // One that is recorded in parts has a box for each. What is wanted is before these.
    for _ in 0..64 {
        let start = file.stream_position()?;
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        let [a, b, c, d, name @ ..] = head;
        let mut header = 8;
        let size = match u32::from_be_bytes([a, b, c, d]) {
            // Up to the end.
            0 => u64::MAX,
            1 => {
                let mut size = [0; 8];
                file.read_exact(&mut size)?;
                header = 16;
                u64::from_be_bytes(size)
            }
            size => size.into(),
        };
        match &name {
            // What is in it comes next.
            b"moov" => continue,
            b"mvhd" => {
                let mut version = [0; 4];
                file.read_exact(&mut version)?;
                let mut time = [0; 8];
                let from = if version[0] == 1 { 0 } else { 4 };
                file.read_exact(&mut time[from..])?;
                let time = i64::from_be_bytes(time);
                // A camera that does not know leaves 0.
                return Ok(time.checked_sub(TO_1970).filter(|time| *time > 0));
            }
            _ => {}
        }
        if size < header {
            return Ok(None);
        }
        let Some(next) = start
            .checked_add(size)
            .filter(|next| *next < i64::MAX as u64)
        else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(next))?;
    }
    Ok(None)
}

fn taken(exif: &Exif) -> Option<Taken> {
    let read = |tag| match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(texts) => Taken::in_text(std::str::from_utf8(texts.first()?).ok()?),
        _ => None,
    };
    read(Tag::DateTimeOriginal).or_else(|| read(Tag::DateTimeDigitized))
}

#[cfg(test)]
mod tests {
    use exif::Field;
    use exif::experimental::Writer;
    use hub_core::Language;

    use super::*;
    use crate::testing::{MODIFIED, MemoryFs};

    /// A photo without a picture, that says it was taken at `when`.
    fn taken_at(when: &str) -> Vec<u8> {
        let field = Field {
            tag: Tag::DateTimeOriginal,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![when.as_bytes().to_vec()]),
        };
        let mut writer = Writer::new();
        writer.push_field(&field);
        let mut exif = std::io::Cursor::new(b"Exif\0\0".to_vec());
        exif.set_position(6);
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        std::io::Write::write_all(&mut exif, tiff.get_ref()).unwrap();
        let exif = exif.into_inner();
        let mut photo = vec![0xff, 0xd8, 0xff, 0xe1];
        photo.extend(u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
        photo.extend(exif);
        photo.extend([0xff, 0xd9]);
        photo
    }

    fn scan_with(fs: &MemoryFs, known: &HashMap<PathBuf, Dated>) -> Found {
        let kept = Kept {
            dates: known,
            ahead: &|_| 7 * 3600,
            thumbnails: Path::new("/small"),
            formats: &["jpg", "jpeg", "webp"].map(String::from),
        };
        let not = ["/p/Credenza".into()];
        scan(fs, &["/p".into()], &not, &kept, &mut About::default())
    }

    fn summary(fs: &MemoryFs, known: &HashMap<PathBuf, Dated>) -> Vec<String> {
        let items = scan_with(fs, known).items;
        let items = items.iter().map(|item| match &item.details {
            ItemDetails::Photo { album, taken, .. } => format!(
                "{} | {} | {}",
                item.title,
                album.as_deref().unwrap_or("-"),
                taken.map_or(0, Taken::number)
            ),
            _ => panic!("not a photo"),
        });
        items.collect()
    }

    #[test]
    fn folders_are_albums() {
        let fs = MemoryFs::empty_files(&[
            "/p/IMG_20240612_061007.jpg",
            "/p/2019/Đà Lạt/a.JPEG",
            "/p/2019/Đà Lạt/notes.txt",
            "/p/2019/b.webp",
            "/p/Credenza/2024-01-01 10-00-00.png",
            "/p/2019/@eaDir/b.jpg",
            "/p/.trash/c.jpg",
        ]);
        let expected = [
            "IMG_20240612_061007 | - | 20240612061007",
            // By when the file was changed, by the clocks here.
            "b | 2019 | 20010102100405",
            "a | 2019/Đà Lạt | 20010102100405",
        ];
        assert_eq!(summary(&fs, &HashMap::new()), expected);
    }

    #[test]
    fn what_was_read_counts_while_the_file_is_the_same() {
        let fs = MemoryFs::empty_files(&["/p/IMG_20240612_061007.jpg"]);
        let known = |size, taken| {
            let stamp = Stamp {
                modified: MODIFIED,
                size,
            };
            let path = PathBuf::from("/p/IMG_20240612_061007.jpg");
            HashMap::from([(path, Dated { stamp, taken })])
        };
        let read = Taken::in_text("2020:01:02 03:04:05");
        let date_of = |known: HashMap<_, _>| summary(&fs, &known)[0].clone();
        assert!(date_of(known(0, read)).ends_with("| 20200102030405"));
        // Of another file, and of one that says nothing.
        assert!(date_of(known(1, read)).ends_with("| 20240612061007"));
        assert!(date_of(known(0, None)).ends_with("| 20240612061007"));

        let is_read = |known: HashMap<_, _>| scan_with(&fs, &known).photos[0].is_read;
        assert!(is_read(known(0, None)));
        assert!(!is_read(known(1, read)));
    }

    #[test]
    fn an_album_has_what_its_folder_says_and_its_cover_stays_in_it() {
        let fs = MemoryFs::empty_files(&["/p/Trip/cover.jpg", "/p/Trip/z.jpg", "/p/cover.jpg"]);
        let mut about = About::default();
        let known = HashMap::new();
        let kept = Kept {
            dates: &known,
            ahead: &|_| 0,
            thumbnails: Path::new("/small"),
            formats: &["jpg", "jpeg", "webp"].map(String::from),
        };
        let Found { items, photos, .. } = scan(&fs, &["/p".into()], &[], &kept, &mut about);
        assert_eq!(items.len(), 3);
        let about = about.into_groups();
        let cover = &about[&Group::Photos("Trip".into())].cover;
        // The small picture of it.
        assert_eq!(photos[1].path, Path::new("/p/Trip/cover.jpg"));
        assert_eq!(cover.as_ref(), Some(&photos[1].thumbnail));
        assert_eq!(items[1].metadata.cover, *cover);
        assert!(
            photos[1]
                .thumbnail
                .to_str()
                .unwrap()
                .ends_with("-978404645.jpg")
        );
        assert_eq!(about.len(), 1);
        assert_eq!(
            items[1].subtitle(Language::English.texts()),
            "Trip · 2001-01-02"
        );
    }

    #[test]
    fn photos_that_cannot_be_shown_are_only_counted() {
        let fs = MemoryFs::empty_files(&["/p/a.jpg", "/p/b.HEIC", "/p/c.heic", "/p/d.txt"]);
        let found = scan_with(&fs, &HashMap::new());
        assert_eq!((found.items.len(), found.photos.len()), (1, 1));
        assert_eq!(found.not_shown, 2);
    }

    #[test]
    fn videos_are_among_the_photos() {
        let large = vec![0; MAX_WITH_PHOTO as usize + 1];
        let fs = MemoryFs::new([
            ("/p/IMG_1.jpg", Vec::new()),
            // What a phone keeps with a photo.
            ("/p/IMG_1.MOV", vec![0; 9]),
            ("/p/IMG_2.MOV", vec![0; 9]),
            // Of one that cannot be shown.
            ("/p/IMG_3.heic", Vec::new()),
            ("/p/IMG_3.mov", vec![0; 9]),
            // It only has the same name.
            ("/p/Trip.jpg", Vec::new()),
            ("/p/Trip.mp4", large),
        ]);
        let found = scan_with(&fs, &HashMap::new());
        let items = found.items.iter().map(|item| match item.details {
            ItemDetails::Photo { is_clip, .. } => (item.title.as_str(), is_clip),
            _ => panic!("not a photo"),
        });
        let mut items: Vec<_> = items.collect();
        items.sort_unstable();
        let expected = [
            ("IMG_1", false),
            ("IMG_2", true),
            ("IMG_3", true),
            ("Trip", false),
            ("Trip", true),
        ];
        assert_eq!(items, expected);
        assert_eq!(found.not_shown, 1);
    }

    /// An MP4 whose recording was begun `at` a time since 1904.
    fn made_at(at: u64, is_long: bool) -> Vec<u8> {
        let boxed = |name: &[u8; 4], inside: &[u8]| {
            let size = u32::try_from(inside.len() + 8).unwrap().to_be_bytes();
            [&size[..], name, inside].concat()
        };
        let time = at.to_be_bytes();
        let head = match is_long {
            true => [&[1, 0, 0, 0][..], &time, &[0; 8]].concat(),
            false => [&[0; 4][..], &time[4..], &[0; 8]].concat(),
        };
        // A long one says its size after its name.
        let pictures = [&[0, 0, 0, 1][..], b"mdat", &24_u64.to_be_bytes(), &[7; 8]].concat();
        let movie = boxed(b"moov", &boxed(b"mvhd", &head));
        [boxed(b"ftyp", b"isom"), pictures, movie].concat()
    }

    #[test]
    fn a_video_says_when_it_was_recorded() {
        // 2020-01-02 03:04:05 UTC.
        let at = 2_082_844_800 + 1_577_934_245;
        let mut cut = made_at(at, false);
        cut.truncate(50);
        let fs = MemoryFs::new([
            ("/p/short.mp4", made_at(at, false)),
            ("/p/long.mov", made_at(at, true)),
            ("/p/never-set.mp4", made_at(0, false)),
            ("/p/cut.mp4", cut),
            ("/p/text.mp4", b"no video at all".to_vec()),
            ("/p/nothing.mp4", vec![0; 100]),
            ("/p/empty.mkv", Vec::new()),
        ]);
        let ahead = |_| 7 * 3600;
        let read = |name: &str| read_taken(&fs, &Path::new("/p").join(name), &ahead).unwrap();
        let expected = Taken::in_text("2020-01-02 10:04:05");
        assert_eq!((read("short.mp4"), read("long.mov")), (expected, expected));
        for name in [
            "never-set.mp4",
            "cut.mp4",
            "text.mp4",
            "nothing.mp4",
            "empty.mkv",
        ] {
            assert_eq!(read(name), None, "{name}");
        }
    }

    #[test]
    fn a_photo_in_two_roots_is_one() {
        let fs = MemoryFs::empty_files(&["/p/Trip/a.jpg"]);
        let known = HashMap::new();
        let kept = Kept {
            dates: &known,
            ahead: &|_| 0,
            thumbnails: Path::new("/small"),
            formats: &["jpg", "jpeg", "webp"].map(String::from),
        };
        let roots = ["/p".into(), "/p/Trip".into()];
        let Found { items, photos, .. } = scan(&fs, &roots, &[], &kept, &mut About::default());
        assert_eq!((items.len(), photos.len()), (1, 1));
    }

    #[test]
    fn exif_says_when_a_photo_was_taken() {
        let cut = taken_at("2020:01:02 03:04:05")[..30].to_vec();
        let fs = MemoryFs::new([
            ("/p/a.jpg", taken_at("2020:01:02 03:04:05")),
            ("/p/never-set.jpg", taken_at("0000:00:00 00:00:00")),
            ("/p/cut.jpg", cut),
            ("/p/text.jpg", b"no picture".to_vec()),
            ("/p/empty.jpg", Vec::new()),
        ]);
        let read = |name: &str| read_taken(&fs, &Path::new("/p").join(name), &|_| 0).ok();
        let taken = Taken::in_text("2020:01:02 03:04:05");
        assert_eq!(read("a.jpg"), Some(taken));
        for name in ["never-set.jpg", "cut.jpg", "text.jpg", "empty.jpg"] {
            assert_eq!(read(name), Some(None), "{name}");
        }
        // Which is not the same as one that says nothing.
        assert!(read("absent.jpg").is_none());
    }
}
