//! When photos were taken, read in them in the background after a scan (ADR-0115).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use anyhow::{Context, Result};
use hub_core::Dated;
use hub_library::photos::{Photo, read_taken};

use crate::fs::DesktopFs;
use crate::when;

/// How many are taken in at once. Each time the whole library is put in order anew.
const BATCH: usize = 5_000;

/// Photos being read. Dropping this stops it.
pub struct Reading {
    results: Receiver<(Photo, Dated)>,
    /// Those not taken in yet.
    read: Vec<(Photo, Dated)>,
}

impl Reading {
    /// Reads the `unread`.
    pub fn start(unread: Vec<Photo>) -> Result<Self> {
        let (sender, results) = channel();
        std::thread::Builder::new()
            .name("photo-dates".into())
            .spawn(move || {
                let (start, count) = (Instant::now(), unread.len());
                let fs = DesktopFs::new();
                for photo in unread {
                    let taken = match read_taken(&fs, &photo.path, &when::ahead) {
                        Ok(taken) => taken,
                        // It may be there again the next time.
                        Err(error) => {
                            tracing::warn!(path = %photo.path.display(), %error, "cannot read a photo");
                            continue;
                        }
                    };
                    let stamp = photo.stamp;
                    let dated = Dated { stamp, taken };
                    if sender.send((photo, dated)).is_err() {
                        return;
                    }
                }
                let elapsed_ms = start.elapsed().as_millis();
                tracing::info!(count, elapsed_ms, "photos dated");
            })
            .context("starting to read photos")?;
        Ok(Self {
            results,
            read: Vec::new(),
        })
    }

    /// What was read, once that is enough to take in, and whether that is all.
    pub fn poll(&mut self) -> (Vec<(Photo, Dated)>, bool) {
        let is_over = loop {
            match self.results.try_recv() {
                Ok(read) => self.read.push(read),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        if is_over || self.read.len() >= BATCH {
            return (std::mem::take(&mut self.read), is_over);
        }
        (Vec::new(), false)
    }
}

/// Which of the `known` photos are not among those `found` any more. Where a root has none at
/// all, it may be on a disk that is not there now, and its photos are not gone.
pub fn gone(known: &HashMap<PathBuf, Dated>, found: &[Photo], roots: &[PathBuf]) -> Vec<PathBuf> {
    let found: HashSet<&Path> = found.iter().map(|photo| &*photo.path).collect();
    let is_empty = |root: &&PathBuf| !found.iter().any(|path| path.starts_with(root));
    let absent: Vec<_> = roots.iter().filter(is_empty).collect();
    let gone = known.keys().filter(|path| {
        !found.contains(&***path) && !absent.iter().any(|root| path.starts_with(root))
    });
    gone.cloned().collect()
}

#[cfg(test)]
mod tests {
    use hub_core::ItemId;
    use hub_traits::Stamp;

    use super::*;

    #[test]
    fn photos_on_a_disk_that_is_absent_are_not_gone() {
        let dated = Dated {
            stamp: Stamp::default(),
            taken: None,
        };
        let paths = ["/a/1.jpg", "/a/2.jpg", "/disk/3.jpg", "/other/4.jpg"];
        let known = paths.map(|path| (PathBuf::from(path), dated)).into();
        let found = Photo {
            id: ItemId::for_content(hub_core::ContentKind::Photo, Path::new("/a/1.jpg")),
            path: "/a/1.jpg".into(),
            thumbnail: PathBuf::new(),
            stamp: Stamp::default(),
            is_read: true,
        };
        let mut gone = gone(&known, &[found], &["/a".into(), "/disk".into()]);
        gone.sort();
        assert_eq!(gone, [Path::new("/a/2.jpg"), Path::new("/other/4.jpg")]);
    }

    #[test]
    fn what_was_read_comes_when_that_is_all() {
        let photo = |path: &Path| Photo {
            id: ItemId::for_content(hub_core::ContentKind::Photo, path),
            path: path.into(),
            thumbnail: PathBuf::new(),
            stamp: Stamp::default(),
            is_read: false,
        };
        // This one says nothing about when it was taken. Of the other that is not known.
        let there = photo(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"));
        let absent = photo(Path::new("/none/1.jpg"));
        let mut reading = Reading::start(vec![absent, there.clone()]).unwrap();
        let start = Instant::now();
        let read = loop {
            let (read, is_over) = reading.poll();
            if is_over {
                break read;
            }
            assert!(read.is_empty() && start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        let stamp = Stamp::default();
        assert_eq!(read, [(there, Dated { stamp, taken: None })]);
    }
}
