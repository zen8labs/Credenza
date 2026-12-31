//! The [`FileSystem`] port backed by [`std::fs`].
//!
//! Finds and reads content for the library scan and persists small state (saved
//! views). Paths are absolute, as the port
//! documents; `write` creates missing parent directories so persisting a
//! file is a single call. A missing file on `read` is
//! [`StorageError::NotFound`] (normal control flow), every other failure is
//! [`StorageError::Io`].

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hub_traits::{DirEntry, FileSystem, ReadSeek, Stamp, StorageError};

/// A filesystem over `std::fs`.
pub struct DesktopFs;

impl DesktopFs {
    /// Builds the adapter.
    pub fn new() -> Self {
        Self
    }
}

impl Default for DesktopFs {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps a `std::io::Error` to the port's platform-neutral error, keeping
/// "not found" distinct so the core can treat an absent file as normal.
fn to_storage_error(path: &Path, error: io::Error) -> StorageError {
    if error.kind() == io::ErrorKind::NotFound {
        StorageError::NotFound(path.to_path_buf())
    } else {
        StorageError::Io(error.to_string())
    }
}

impl FileSystem for DesktopFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, StorageError> {
        std::fs::read(path).map_err(|e| to_storage_error(path, e))
    }

    fn open(&self, path: &Path) -> Result<Box<dyn ReadSeek>, StorageError> {
        let file = std::fs::File::open(path).map_err(|e| to_storage_error(path, e))?;
        Ok(Box::new(io::BufReader::new(file)))
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>, StorageError> {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(path).map_err(|e| to_storage_error(path, e))? {
            let entry = entry.map_err(|e| to_storage_error(path, e))?;
            let path = entry.path();
            // An entry can vanish mid-listing and a link can dangle; neither is
            // a reason to fail the whole directory.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let is_dir = file_type.is_dir();
            if is_dir || file_type.is_file() || path.is_file() {
                entries.push(DirEntry { path, is_dir });
            }
        }
        entries.sort();
        Ok(entries)
    }

    fn stamp(&self, path: &Path) -> Result<Stamp, StorageError> {
        let file = std::fs::metadata(path).map_err(|e| to_storage_error(path, e))?;
        let modified = file.modified().map_err(|e| to_storage_error(path, e))?;
        // One from before the epoch is as good as from then.
        let modified = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
        Ok(Stamp {
            modified: modified.as_secs().try_into().unwrap_or(i64::MAX),
            size: file.len(),
        })
    }

    fn write(&self, path: &Path, contents: &[u8]) -> Result<(), StorageError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| to_storage_error(parent, e))?;
        }
        // A link, as dotfile managers make, is written through, not replaced.
        let real = path.canonicalize();
        let path = real.as_deref().unwrap_or(path);
        // Write beside the target, then rename over it: the rename is atomic.
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        let write = || {
            let mut file = std::fs::File::create(&temporary)?;
            // Before the contents, which can be meant for the user alone.
            if let Ok(existing) = std::fs::metadata(path) {
                file.set_permissions(existing.permissions())?;
            }
            file.write_all(contents)
        };
        write().map_err(|e| to_storage_error(&temporary, e))?;
        std::fs::rename(&temporary, path).map_err(|e| to_storage_error(path, e))
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    /// A unique, self-cleaning temp directory for one test, so the tests touch
    /// real files without a tempfile dependency or cross-test interference.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("hub-desktop-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn write_creates_parents_then_read_round_trips() {
        let dir = TempDir::new("roundtrip");
        let fs = DesktopFs::new();
        // A nested path whose parent does not exist yet.
        let path = dir.path.join("state/resume.bin");

        assert!(!fs.exists(&path));
        fs.write(&path, b"page=42").unwrap();

        assert!(fs.exists(&path));
        assert_eq!(fs.read(&path).unwrap(), b"page=42");
    }

    #[test]
    fn reading_an_absent_path_is_not_found() {
        let dir = TempDir::new("absent");
        let fs = DesktopFs::new();
        let path = dir.path.join("missing");

        match fs.read(&path) {
            Err(StorageError::NotFound(p)) => assert_eq!(p, path),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn write_replaces_and_leaves_no_temporary_file() {
        let dir = TempDir::new("replace");
        let fs = DesktopFs::new();
        let path = dir.path.join("answer.json");
        fs.write(&path, b"a long first version").unwrap();
        fs.write(&path, b"short").unwrap();

        assert_eq!(fs.read(&path).unwrap(), b"short");
        assert_eq!(fs.read_dir(&dir.path).unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn write_keeps_links_and_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = TempDir::new("link");
        let (real, link) = (dir.path.join("real"), dir.path.join("link"));
        std::fs::write(&real, b"old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&real, &link).unwrap();
        DesktopFs::new().write(&link, b"new").unwrap();

        assert!(link.is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn listing_is_sorted_and_does_not_follow_directory_links() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new("listing");
        let fs = DesktopFs::new();
        std::fs::write(dir.path.join("b.sfc"), b"").unwrap();
        std::fs::create_dir(dir.path.join("a")).unwrap();
        symlink(dir.path.join("b.sfc"), dir.path.join("c.sfc")).unwrap();
        symlink(&dir.path, dir.path.join("loop")).unwrap();
        symlink(dir.path.join("gone"), dir.path.join("dangling")).unwrap();

        let entries = fs.read_dir(&dir.path).unwrap();
        let names: Vec<_> = entries
            .iter()
            .map(|e| (e.path.file_name().unwrap().to_str().unwrap(), e.is_dir))
            .collect();
        assert_eq!(names, [("a", true), ("b.sfc", false), ("c.sfc", false)]);

        // A content root may itself be a link.
        assert_eq!(fs.read_dir(&dir.path.join("loop")).unwrap().len(), 3);
    }
}
