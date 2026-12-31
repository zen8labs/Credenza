//! The storage / filesystem port: read content and persist state.
//!
//! `hub-library` scans content directories and reads the metadata in and beside
//! the files it finds, and small pieces of state (saved views) are persisted.
//! All of it goes through this one port, so none of that logic calls `std::fs`
//! directly and it can be tested against an in-memory fake.
//!
//! Operations are deliberately byte-level and path-addressed: parsing is the
//! caller's concern, this port only finds and moves bytes.

use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Why a storage operation failed.
///
/// [`NotFound`](StorageError::NotFound) is separated out because reading an
/// absent resume file is normal control flow (there is simply no resume point
/// yet), whereas other I/O failures are genuine errors. The `Io` message is a
/// platform-neutral string so this port carries no OS-specific error type.
#[derive(Debug, Error)]
pub enum StorageError {
    /// The path does not exist.
    #[error("path not found: {}", .0.display())]
    NotFound(PathBuf),

    /// Any other I/O failure, described in platform-neutral terms.
    #[error("storage I/O error: {0}")]
    Io(String),
}

/// One entry of a directory listing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct DirEntry {
    /// The entry's full path: the listed directory joined with its name.
    pub path: PathBuf,
    /// Whether the entry is a directory, as opposed to a file.
    pub is_dir: bool,
}

/// What tells whether a file is still the one it was, without opening it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Stamp {
    /// When it was changed last, in seconds since the Unix epoch.
    pub modified: i64,
    /// How many bytes it has.
    pub size: u64,
}

/// An open file, readable from any position.
pub trait ReadSeek: Read + Seek + Send {}

impl<T: Read + Seek + Send> ReadSeek for T {}

/// The filesystem the core reads content from and writes state to.
///
/// The desktop adapter backs this with `std::fs` under the platform's data and
/// content directories; a test backs it with an in-memory map.
pub trait FileSystem {
    /// Reads the whole file at `path` into a byte vector.
    ///
    /// Returns [`StorageError::NotFound`] when the path does not exist, so the
    /// caller can treat "no file yet" as a normal, non-error case.
    fn read(&self, path: &Path) -> Result<Vec<u8>, StorageError>;

    /// Opens the file at `path` for reading, for content too large to load
    /// whole when only its metadata is wanted. Fails as [`read`] does.
    ///
    /// [`read`]: FileSystem::read
    fn open(&self, path: &Path) -> Result<Box<dyn ReadSeek>, StorageError>;

    /// Lists the files and directories directly inside `path`, sorted by path
    /// so that a scan is deterministic.
    ///
    /// A symbolic link to a file is listed as that file. A symbolic link to a
    /// directory is left out, which guarantees that walking a tree terminates;
    /// `path` itself may be such a link.
    fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>, StorageError>;

    /// The [`Stamp`] of the file at `path`. Fails as [`read`] does.
    ///
    /// [`read`]: FileSystem::read
    fn stamp(&self, path: &Path) -> Result<Stamp, StorageError>;

    /// Writes `contents` to `path`, replacing any existing file.
    ///
    /// The replacement is atomic: an interrupted write leaves the old contents
    /// intact, never a truncated file.
    ///
    /// Implementations create missing parent directories as needed, so writing
    /// a resume point is a single call regardless of whether its directory
    /// exists yet.
    fn write(&self, path: &Path, contents: &[u8]) -> Result<(), StorageError>;

    /// Whether a file or directory exists at `path`.
    fn exists(&self, path: &Path) -> bool;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    /// An in-memory filesystem, proving the port is implementable without any
    /// real I/O — exactly what keeps the core testable.
    #[derive(Default)]
    struct MemoryFs {
        files: Mutex<HashMap<PathBuf, Vec<u8>>>,
    }

    impl FileSystem for MemoryFs {
        fn read(&self, path: &Path) -> Result<Vec<u8>, StorageError> {
            self.files
                .lock()
                .unwrap()
                .get(path)
                .cloned()
                .ok_or_else(|| StorageError::NotFound(path.to_path_buf()))
        }

        fn open(&self, path: &Path) -> Result<Box<dyn ReadSeek>, StorageError> {
            Ok(Box::new(std::io::Cursor::new(self.read(path)?)))
        }

        fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>, StorageError> {
            let files = self.files.lock().unwrap();
            let mut entries: Vec<_> = files
                .keys()
                .filter(|file| file.parent() == Some(path))
                .map(|file| DirEntry {
                    path: file.clone(),
                    is_dir: false,
                })
                .collect();
            entries.sort();
            Ok(entries)
        }

        fn stamp(&self, path: &Path) -> Result<Stamp, StorageError> {
            let size = self.read(path)?.len() as u64;
            Ok(Stamp { modified: 0, size })
        }

        fn write(&self, path: &Path, contents: &[u8]) -> Result<(), StorageError> {
            self.files
                .lock()
                .unwrap()
                .insert(path.to_path_buf(), contents.to_vec());
            Ok(())
        }

        fn exists(&self, path: &Path) -> bool {
            self.files.lock().unwrap().contains_key(path)
        }
    }

    #[test]
    fn write_then_read_round_trips() {
        let fs = MemoryFs::default();
        let path = Path::new("/state/resume.bin");

        assert!(!fs.exists(path));
        fs.write(path, b"page=42").unwrap();

        assert!(fs.exists(path));
        assert_eq!(fs.read(path).unwrap(), b"page=42");
    }

    #[test]
    fn reading_an_absent_path_is_not_found() {
        let fs = MemoryFs::default();
        match fs.read(Path::new("/state/missing")) {
            Err(StorageError::NotFound(p)) => assert_eq!(p, PathBuf::from("/state/missing")),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }
}
