//! Scanning photo directories (ADR-0115).
//!
//! The folder a photo is in is its album. When it was taken says its EXIF, which is slow to read
//! for thousands of files: a scan opens none, and goes by what was read in the same file before,
//! then by a day in the name, then by when the file was changed. [`read_taken`] is for those that
//! nothing was read in yet. Where a photo was taken is never read.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};

use exif::{Exif, In, Tag, Value};
use hub_core::{ContentKind, Dated, Group, ItemDetails, ItemId, LibraryItem, Taken};
use hub_pipe::photo::EXTENSIONS;
use hub_traits::{FileSystem, Stamp, StorageError};

use crate::about::{About, Folder};
use crate::walk::{extension, file_name, stem, walk};

/// Folders in which storage devices keep small copies of photos, and what was deleted.
const NOT_ALBUMS: [&str; 4] = ["@eaDir", "@Recycle", "#recycle", "$RECYCLE.BIN"];

/// What photos are dated by without opening them.
pub struct Dates<'a> {
    /// What was read before, by the path.
    pub known: &'a HashMap<PathBuf, Dated>,
    /// How many seconds the clocks here are ahead of UTC at a time since the Unix epoch.
    pub ahead: &'a dyn Fn(i64) -> i64,
}

/// The file of a photo that a scan found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Photo {
    /// The item that it is.
    pub id: ItemId,
    /// Where it is.
    pub path: PathBuf,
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
    dates: &Dates<'_>,
    about: &mut About,
) -> (Vec<LibraryItem>, Vec<Photo>) {
    let (mut items, mut photos) = (Vec::new(), Vec::new());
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
            for path in files.iter().filter(|path| is_photo(path)) {
                let id = ItemId::for_content(ContentKind::Photo, path);
                if !seen.insert(id) {
                    continue;
                }
                let stamp = match fs.stamp(path) {
                    Ok(stamp) => stamp,
                    Err(error) => {
                        tracing::warn!(path = %path.display(), %error, "skipping a photo");
                        continue;
                    }
                };
                let known = dates.known.get(path).filter(|known| known.stamp == stamp);
                let name = stem(path);
                let taken = known.and_then(|known| known.taken);
                let taken = taken
                    .or_else(|| Taken::in_text(&name))
                    .or_else(|| Taken::from_unix(stamp.modified + (dates.ahead)(stamp.modified)));
                let album = album.clone();
                let details = ItemDetails::Photo { album, taken };
                let year = taken.map(Taken::year);
                items.push(LibraryItem::new(name, path, year, details));
                photos.push(Photo {
                    id,
                    path: path.clone(),
                    stamp,
                    is_read: known.is_some(),
                });
            }
            if let Some(album) = album
                && items.len() > first
                && let Some(folder) = Folder::read(fs, dir, files)
            {
                about.add(Group::Photos(album), &folder.said);
            }
        });
    }
    (items, photos)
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

/// When the photo at `path` says that it was taken. Fails if it cannot be read, but not if it
/// says nothing.
pub fn read_taken(fs: &dyn FileSystem, path: &Path) -> Result<Option<Taken>, StorageError> {
    let file = fs.open(path)?;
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

    fn scan_with(fs: &MemoryFs, known: &HashMap<PathBuf, Dated>) -> (Vec<LibraryItem>, Vec<Photo>) {
        let dates = Dates {
            known,
            ahead: &|_| 7 * 3600,
        };
        let not = ["/p/Credenza".into()];
        scan(fs, &["/p".into()], &not, &dates, &mut About::default())
    }

    fn summary(fs: &MemoryFs, known: &HashMap<PathBuf, Dated>) -> Vec<String> {
        let (items, _) = scan_with(fs, known);
        let items = items.iter().map(|item| match &item.details {
            ItemDetails::Photo { album, taken } => format!(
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

        let is_read = |known: HashMap<_, _>| scan_with(&fs, &known).1[0].is_read;
        assert!(is_read(known(0, None)));
        assert!(!is_read(known(1, read)));
    }

    #[test]
    fn an_album_has_what_its_folder_says_and_its_cover_stays_in_it() {
        let fs = MemoryFs::empty_files(&["/p/Trip/cover.jpg", "/p/Trip/z.jpg", "/p/cover.jpg"]);
        let mut about = About::default();
        let known = HashMap::new();
        let dates = Dates {
            known: &known,
            ahead: &|_| 0,
        };
        let (items, _) = scan(&fs, &["/p".into()], &[], &dates, &mut about);
        assert_eq!(items.len(), 3);
        let about = about.into_groups();
        let cover = &about[&Group::Photos("Trip".into())].cover;
        assert_eq!(cover.as_deref(), Some(Path::new("/p/Trip/cover.jpg")));
        assert_eq!(about.len(), 1);
        assert_eq!(
            items[1].subtitle(Language::English.texts()),
            "Trip · 2001-01-02"
        );
    }

    #[test]
    fn a_photo_in_two_roots_is_one() {
        let fs = MemoryFs::empty_files(&["/p/Trip/a.jpg"]);
        let known = HashMap::new();
        let dates = Dates {
            known: &known,
            ahead: &|_| 0,
        };
        let roots = ["/p".into(), "/p/Trip".into()];
        let (items, photos) = scan(&fs, &roots, &[], &dates, &mut About::default());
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
        let read = |name: &str| read_taken(&fs, &Path::new("/p").join(name)).ok();
        let taken = Taken::in_text("2020:01:02 03:04:05");
        assert_eq!(read("a.jpg"), Some(taken));
        for name in ["never-set.jpg", "cut.jpg", "text.jpg", "empty.jpg"] {
            assert_eq!(read(name), Some(None), "{name}");
        }
        // Which is not the same as one that says nothing.
        assert!(read("absent.jpg").is_none());
    }
}
