//! Which files to show, and in which order.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use hub_picture::compare_names;
use hub_pipe::photo::{EXTENSIONS, List};

/// The photos that `paths` name, and the one to begin with. A folder stands for all in it and in
/// its folders. A single file is shown with those beside it.
pub fn find(paths: &[PathBuf]) -> Result<List> {
    if let [path] = paths
        && !path.is_dir()
    {
        std::fs::metadata(path).with_context(|| format!("cannot open {}", path.display()))?;
        let mut photos = path.parent().map(beside).unwrap_or_default();
        // Whatever it is called, it was asked for.
        let at = photos.iter().position(|photo| photo == path);
        let at = at.unwrap_or_else(|| {
            photos.insert(0, path.clone());
            0
        });
        return Ok(List {
            photos,
            start: at,
            ..List::default()
        });
    }
    let mut photos = Vec::new();
    for path in paths {
        if path.is_dir() {
            walk(path, &mut photos)?;
        } else {
            photos.push(path.clone());
        }
    }
    Ok(List {
        photos,
        ..List::default()
    })
}

/// Those in the file `list` that Hub wrote, and the one to begin with.
pub fn read(list: &Path) -> Result<List> {
    let text = std::fs::read(list).with_context(|| format!("cannot open {}", list.display()))?;
    let mut list: List = serde_json::from_slice(&text).context("it is no list of photos")?;
    list.start = list.start.min(list.photos.len().saturating_sub(1));
    Ok(list)
}

/// The photos of one folder.
fn beside(folder: &Path) -> Vec<PathBuf> {
    let (photos, _) = contents(folder).unwrap_or_default();
    photos
}

/// Adds the photos of a `folder`, and then those of the folders in it.
fn walk(folder: &Path, photos: &mut Vec<PathBuf>) -> Result<()> {
    let found = contents(folder);
    let (files, folders) = found.with_context(|| format!("cannot open {}", folder.display()))?;
    photos.extend(files);
    for folder in folders {
        if let Err(error) = walk(&folder, photos) {
            tracing::warn!("{error:#}");
        }
    }
    Ok(())
}

/// The photos and the folders in a `folder`, each in order. Links to folders are left out, as they
/// can lead back.
fn contents(folder: &Path) -> std::io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    // Without a name it is the folder one is in.
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let (mut photos, mut folders) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(folder)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Some systems leave files with such names beside the real ones.
        if name.starts_with('.') {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            folders.push((name, entry.path()));
        } else if is_photo(&name) {
            photos.push((name, entry.path()));
        }
    }
    let sorted = |mut entries: Vec<(String, PathBuf)>| {
        entries.sort_by(|(a, _), (b, _)| compare_names(a, b));
        entries.into_iter().map(|(_, path)| path).collect()
    };
    Ok((sorted(photos), sorted(folders)))
}

fn is_photo(name: &str) -> bool {
    let extension = Path::new(name).extension().and_then(|it| it.to_str());
    extension.is_some_and(|it| EXTENSIONS.iter().any(|own| it.eq_ignore_ascii_case(own)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_folder_stands_for_all_in_it() {
        let dir = TempDir::new("files");
        for name in [
            "b/2.jpg",
            "b/10.JPG",
            "b/.3.jpg",
            "b/note.txt",
            "9.png",
            "a/x/1.webp",
        ] {
            dir.file(name, b"");
        }
        let root = dir.path().to_path_buf();
        let names = |paths: &[PathBuf]| {
            let list = find(paths).unwrap();
            let names = list.photos.iter().map(|photo| {
                let name = photo.strip_prefix(&root).unwrap();
                name.to_str().unwrap().to_string()
            });
            (names.collect::<Vec<_>>(), list.start)
        };
        let all = ["9.png", "a/x/1.webp", "b/2.jpg", "b/10.JPG"].map(String::from);
        assert_eq!(names(std::slice::from_ref(&root)), (all.to_vec(), 0));
        // One is shown with those beside it, and several are only those.
        let beside = ["b/2.jpg", "b/10.JPG"].map(String::from).to_vec();
        assert_eq!(names(&[root.join("b/10.JPG")]), (beside, 1));
        let two = [root.join("b/10.JPG"), root.join("9.png")];
        assert_eq!(names(&two).0, ["b/10.JPG", "9.png"]);
        assert_eq!(names(&[root.join("b/note.txt")]).0[0], "b/note.txt");
        assert!(find(&[root.join("none.jpg")]).is_err());
    }
}
