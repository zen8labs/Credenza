//! An in-memory [`FileSystem`] for the scanner tests.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hub_core::Library;
use hub_traits::{DirEntry, FileSystem, ReadSeek, Stamp, StorageError};

use crate::Roots;
use crate::photos::Kept;

/// What is in `roots`, where nothing was read in photos before.
pub fn scan(fs: &MemoryFs, roots: &Roots) -> Library {
    let kept = Kept {
        dates: &HashMap::new(),
        ahead: &|_| 0,
        thumbnails: Path::new("/small"),
        formats: &["jpg".into()],
    };
    crate::scan(fs, roots, &kept, &|_| {}).library
}

/// When every file was changed: on the 2nd of January 2001, at 3:04:05.
pub const MODIFIED: i64 = 978_404_645;

/// Files by path; directories exist by having something in them.
#[derive(Default)]
pub struct MemoryFs(Mutex<BTreeMap<PathBuf, Vec<u8>>>);

impl MemoryFs {
    /// A filesystem holding the given files.
    pub fn new<P: Into<PathBuf>, C: Into<Vec<u8>>>(
        files: impl IntoIterator<Item = (P, C)>,
    ) -> Self {
        let files = files.into_iter().map(|(p, c)| (p.into(), c.into()));
        Self(Mutex::new(files.collect()))
    }

    /// A filesystem holding empty files.
    pub fn empty_files(paths: &[&str]) -> Self {
        Self::new(paths.iter().map(|path| (*path, "")))
    }
}

impl FileSystem for MemoryFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, StorageError> {
        let files = self.0.lock().unwrap();
        let contents = files.get(path).cloned();
        contents.ok_or_else(|| StorageError::NotFound(path.into()))
    }

    fn open(&self, path: &Path) -> Result<Box<dyn ReadSeek>, StorageError> {
        Ok(Box::new(Cursor::new(self.read(path)?)))
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>, StorageError> {
        let mut entries: Vec<_> = self
            .0
            .lock()
            .unwrap()
            .keys()
            .filter_map(|file| {
                let mut rest = file.strip_prefix(path).ok()?.components();
                let child = path.join(rest.next()?);
                let is_dir = rest.next().is_some();
                Some(DirEntry {
                    path: child,
                    is_dir,
                })
            })
            .collect();
        entries.sort();
        entries.dedup();
        if entries.is_empty() {
            return Err(StorageError::NotFound(path.into()));
        }
        Ok(entries)
    }

    fn stamp(&self, path: &Path) -> Result<Stamp, StorageError> {
        let size = self.read(path)?.len() as u64;
        Ok(Stamp {
            modified: MODIFIED,
            size,
        })
    }

    fn write(&self, path: &Path, contents: &[u8]) -> Result<(), StorageError> {
        let mut files = self.0.lock().unwrap();
        files.insert(path.into(), contents.into());
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.lock().unwrap().keys().any(|f| f.starts_with(path))
    }
}
