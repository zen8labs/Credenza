//! `hub-store` — what Hub keeps, in one SQLite database (ADR-0029).
//!
//! A [`Store`] is one thread with the one connection. Changes are sent to it and made in
//! order, each whole or not at all, while the user interface goes on; one that fails is
//! reported to whoever opened the store. Reading waits for the changes sent before, so it
//! is for the start, and for threads that may wait.

#![forbid(unsafe_code)]

mod answers;
mod backup;
mod collections;
mod edits;
mod emulators;
mod gamepads;
mod items;
mod matches;
mod photos;
mod players;
mod progress;
mod schema;
mod sessions;
mod settings;
mod stored;
mod themes;

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

use rusqlite::{Connection, ErrorCode, Transaction};
use thiserror::Error;

pub use backup::{Backup, backups, go_back, set_aside};
pub use players::PlayerSetting;
pub use settings::{NotText, Settings};
pub use themes::KeptField;

/// Why a database could not be opened.
#[derive(Debug, Error)]
pub enum OpenError {
    /// Another Hub has it open.
    #[error("another Credenza is using it")]
    InUse,
    /// A newer Hub has changed its schema. It is as it was.
    #[error("it is from a newer version of Credenza")]
    Newer,
    /// It is not a database, or a broken one.
    #[error("it is damaged")]
    Damaged,
    /// The file cannot be read or written.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Anything else.
    #[error(transparent)]
    Other(rusqlite::Error),
}

impl From<rusqlite::Error> for OpenError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Self::Damaged,
            _ => Self::Other(error),
        }
    }
}

/// Why something could not be read or stored.
#[derive(Debug, Error)]
#[error(transparent)]
pub struct StoreError(#[from] rusqlite::Error);

impl From<StoreError> for OpenError {
    fn from(StoreError(error): StoreError) -> Self {
        error.into()
    }
}

type Report = Box<dyn Fn(&StoreError) + Send>;
/// What the thread is sent: it gets the connection, and whom to tell of a failure.
type Job = Box<dyn FnOnce(&mut Connection, &Report) + Send>;

/// The open database, until it is closed or dropped.
pub struct Store {
    /// `None` once closed.
    thread: Mutex<Option<(Sender<Job>, JoinHandle<()>)>>,
}

impl Store {
    /// Opens the database at `path`, creating it if it is missing, in a folder that is
    /// there. Before its schema changes, and once a day, it is copied; see [`backups`]. `report` is told, on another thread, of each change that could not be made.
    pub fn open(
        path: &Path,
        report: impl Fn(&StoreError) + Send + 'static,
    ) -> Result<Self, OpenError> {
        private_file(path)?;
        let connection = Connection::open(path)?;
        take(&connection)?;
        backup::keep(&connection, path)?;
        Self::start(connection, Box::new(report))
    }

    /// A database that is gone once this is dropped.
    pub fn in_memory() -> Result<Self, OpenError> {
        let report = |error: &StoreError| tracing::error!(%error, "cannot store a change");
        Self::start(Connection::open_in_memory()?, Box::new(report))
    }

    fn start(mut connection: Connection, report: Report) -> Result<Self, OpenError> {
        connection.pragma_update(None, "foreign_keys", true)?;
        schema::update(&mut connection)?;

        let (jobs, waiting) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("store".into())
            .spawn(move || {
                for job in waiting {
                    job(&mut connection, &report);
                }
            })?;
        Ok(Self {
            thread: Mutex::new(Some((jobs, thread))),
        })
    }

    /// Makes a change, some time soon.
    fn change(
        &self,
        change: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send + 'static,
    ) {
        self.send(Box::new(move |connection, report| {
            if let Err(error) = make(connection, change) {
                report(&error.into());
            }
        }));
    }

    /// Makes a change and waits for it. A failure is for the caller to report.
    fn change_now(
        &self,
        change: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()> + Send + 'static,
    ) -> Result<(), StoreError> {
        self.ask(|connection| make(connection, change))
    }

    /// Waits for what `read` finds.
    fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, StoreError> {
        self.ask(|connection| read(connection))
    }

    /// Has the thread do `work` and waits for what comes of it.
    fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, StoreError> {
        let (sender, answer) = channel();
        self.send(Box::new(move |connection, _| {
            let _ = sender.send(work(connection));
        }));
        // Only if the store is closed, or its thread died.
        let answer = answer.recv().map_err(|_| rusqlite::Error::InvalidQuery)?;
        Ok(answer?)
    }

    fn send(&self, job: Job) {
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        // Closed is only at the end, when what comes too late is of no use.
        let sent = thread.as_ref().map(|(jobs, _)| jobs.send(job));
        if matches!(sent, Some(Err(_))) {
            tracing::error!("the store has stopped; nothing is kept any more");
        }
    }

    /// Waits until the changes sent so far are made, or have failed.
    pub fn settle(&self) {
        // What comes of it does not matter, only that it comes last.
        let _ = self.read(|_| Ok(()));
    }

    /// Closes the database once the changes sent so far are made, or have failed.
    pub fn close(&self) {
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((jobs, thread)) = thread.take() {
            // It ends when there is nobody left to send it anything.
            drop(jobs);
            let _ = thread.join();
        }
    }

    /// Every setting that has a value.
    fn settings(&self) -> Result<HashMap<String, String>, StoreError> {
        self.read(|connection| {
            let mut rows = connection.prepare("SELECT name, value FROM setting")?;
            let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
    }

    /// Gives a setting a value, or none.
    fn set(&self, name: &str, value: Option<String>) {
        let name = name.to_string();
        self.change(move |transaction| {
            match value {
                Some(value) => transaction.execute(
                    "INSERT OR REPLACE INTO setting (name, value) VALUES (?1, ?2)",
                    (name, value),
                )?,
                None => transaction.execute("DELETE FROM setting WHERE name = ?1", [name])?,
            };
            Ok(())
        });
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.close();
    }
}

/// Keeps others out of the database until `connection` is closed.
fn take(connection: &Connection) -> rusqlite::Result<()> {
    // Waiting would not help: whoever has it keeps it.
    connection.busy_timeout(std::time::Duration::ZERO)?;
    connection.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    // Taken by this, and kept from then on.
    connection.execute_batch("BEGIN EXCLUSIVE; COMMIT;")
}

/// Makes `change` whole, or not at all.
fn make(
    connection: &mut Connection,
    change: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()>,
) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    change(&transaction)?;
    transaction.commit()
}

/// Creates the file at `path` if it is missing, and lets only the user read it: it has
/// keys to services in it. SQLite gives the files it puts beside it the same rights.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = file.metadata()?.permissions();
        if permissions.mode() & 0o077 != 0 {
            permissions.set_mode(0o600);
            file.set_permissions(permissions)?;
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;

    /// A directory of its own for one test.
    pub(crate) struct Folder(PathBuf);

    impl Folder {
        pub(crate) fn new(test: &str) -> Self {
            let name = format!("hub-store-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub(crate) fn file(&self) -> PathBuf {
            self.0.join("hub.db")
        }

        pub(crate) fn open(&self) -> Result<Store, OpenError> {
            Store::open(&self.file(), |error| panic!("{error}"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn changes_are_there_the_next_time() {
        let folder = Folder::new("kept");
        let store = folder.open().unwrap();
        store.set("a", Some("1".into()));
        store.set("b", Some("2".into()));
        store.set("a", Some("3".into()));
        store.set("b", None);
        drop(store);
        let settings = folder.open().unwrap().settings().unwrap();
        assert_eq!(settings, HashMap::from([("a".into(), "3".into())]));
    }

    #[test]
    fn a_database_in_use_is_refused() {
        let folder = Folder::new("used");
        let first = folder.open().unwrap();
        assert!(matches!(folder.open(), Err(OpenError::InUse)));
        first.set("a", Some("1".into()));
        assert_eq!(first.settings().unwrap().len(), 1);
        assert!(matches!(folder.open(), Err(OpenError::InUse)));
        first.close();
        folder.open().unwrap();
    }

    #[test]
    fn a_newer_database_is_not_changed() {
        let folder = Folder::new("newer");
        folder.open().unwrap();
        let connection = Connection::open(folder.file()).unwrap();
        connection.pragma_update(None, "user_version", 999).unwrap();
        drop(connection);
        let before = std::fs::read(folder.file()).unwrap();
        assert!(matches!(folder.open(), Err(OpenError::Newer)));
        assert_eq!(std::fs::read(folder.file()).unwrap(), before);
    }

    #[test]
    fn something_else_is_damaged_and_not_changed() {
        let folder = Folder::new("damaged");
        let text = "not a database, but long enough to have a header. ".repeat(20);
        std::fs::write(folder.file(), &text).unwrap();
        assert!(matches!(folder.open(), Err(OpenError::Damaged)));
        assert_eq!(std::fs::read(folder.file()).unwrap(), text.as_bytes());
    }

    #[test]
    fn a_change_that_fails_is_reported_and_undone() {
        let folder = Folder::new("failed");
        let failures = std::sync::Arc::new(Mutex::new(0));
        let count = failures.clone();
        let report = move |_: &StoreError| *count.lock().unwrap() += 1;
        let store = Store::open(&folder.file(), report).unwrap();
        store.change(|transaction| {
            transaction.execute("INSERT INTO setting VALUES ('a', '1')", [])?;
            transaction.execute("INSERT INTO setting VALUES ('a', '2')", [])?;
            Ok(())
        });
        store.set("b", Some("1".into()));
        let settings = store.settings().unwrap();
        assert_eq!(settings, HashMap::from([("b".into(), "1".into())]));
        assert_eq!(*failures.lock().unwrap(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("private");
        let mode = || {
            std::fs::metadata(folder.file())
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        folder.open().unwrap();
        assert_eq!(mode(), 0o600);
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(folder.file(), open).unwrap();
        folder.open().unwrap();
        assert_eq!(mode(), 0o600);
    }
}
