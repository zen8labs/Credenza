//! The comics in a folder, in order.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use hub_picture::compare_names as compare;

/// The comics in the folder of the one at `path`, with their names, in order.
fn comics_beside(path: &Path) -> Vec<(String, PathBuf)> {
    let files = path
        .parent()
        .and_then(|folder| std::fs::read_dir(folder).ok());
    let files = files.into_iter().flatten().flatten();
    let comics = files.filter_map(|file| {
        let name = file.file_name().to_string_lossy().into_owned();
        let is_comic = Path::new(&name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("cbz"));
        // Some systems leave files with such names beside the real ones.
        (is_comic && !name.starts_with('.')).then(|| (name, file.path()))
    });
    let mut comics: Vec<_> = comics.collect();
    comics.sort_by(|(a, _), (b, _)| compare(a, b));
    comics
}

/// The comic after the one at `path` in its folder, if there is one.
pub fn next_comic(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy();
    let mut comics = comics_beside(path).into_iter();
    let next = comics.find(|(other, _)| compare(other, &name) == Ordering::Greater);
    next.map(|(_, path)| path)
}

/// The comic at `path` and those next to it in its folder, up to `count`, in order: the one before
/// it and those after it, as far as there are any.
pub fn comics_around(path: &Path, count: usize) -> Vec<PathBuf> {
    let comics = comics_beside(path).into_iter();
    let mut comics: Vec<_> = comics.map(|(_, path)| path).collect();
    let Some(at) = comics.iter().position(|comic| comic == path) else {
        return vec![path.into()];
    };
    let last = comics.len().saturating_sub(count);
    comics.drain(..at.saturating_sub(1).min(last));
    comics.truncate(count);
    comics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_next_comic_is_the_next_in_the_folder() {
        let dir = TempDir::new("next");
        for name in ["A 1.cbz", "A 2.CBZ", "A 10.cbz", "A 3.zip", "._A 1.cbz"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let next = |name: &str| {
            let next = next_comic(&dir.path().join(name))?;
            Some(next.file_name()?.to_string_lossy().into_owned())
        };
        assert_eq!(next("A 1.cbz").as_deref(), Some("A 2.CBZ"));
        assert_eq!(next("A 2.CBZ").as_deref(), Some("A 10.cbz"));
        assert_eq!(next("A 10.cbz"), None);
        // Also after one that is gone.
        assert_eq!(next("A 5.cbz").as_deref(), Some("A 10.cbz"));
    }

    #[test]
    fn those_around_a_comic_are_as_many_as_there_are() {
        let dir = TempDir::new("around");
        for name in ["A 1.cbz", "A 2.cbz", "A 3.cbz", "A 4.cbz"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let around = |name: &str, count| {
            let comics = comics_around(&dir.path().join(name), count).into_iter();
            let names = comics.map(|comic| comic.file_stem().unwrap().to_owned());
            names.collect::<Vec<_>>()
        };
        assert_eq!(around("A 1.cbz", 3), ["A 1", "A 2", "A 3"]);
        assert_eq!(around("A 3.cbz", 3), ["A 2", "A 3", "A 4"]);
        assert_eq!(around("A 4.cbz", 3), ["A 2", "A 3", "A 4"]);
        assert_eq!(around("A 4.cbz", 9), ["A 1", "A 2", "A 3", "A 4"]);
        assert_eq!(around("gone.cbz", 3), ["gone"]);
    }
}
