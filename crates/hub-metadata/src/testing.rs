//! Fakes for the ports.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hub_traits::{
    Answers, DirEntry, FileSystem, HttpClient, HttpError, HttpResponse, KeptAnswer, ReadSeek,
    Stamp, StorageError,
};

use crate::client::{Client, Network};

/// Enough of a PNG to be recognized as one.
pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n...";

/// Serves canned responses and records what was asked for.
#[derive(Default)]
pub struct FakeHttp {
    bodies: HashMap<String, Vec<u8>>,
    statuses: Mutex<HashMap<String, Vec<u16>>>,
    requests: Mutex<Vec<String>>,
}

impl FakeHttp {
    /// Answers the given URLs, and any other with a 404.
    pub fn new(responses: &[(&str, &[u8])]) -> Self {
        let bodies = responses.iter();
        Self {
            bodies: bodies.map(|(u, b)| (u.to_string(), b.to_vec())).collect(),
            ..Self::default()
        }
    }

    /// Answers `url` with the given statuses in turn.
    pub fn with_statuses(url: &str, statuses: &[u16]) -> Self {
        let statuses = statuses.iter().rev().copied().collect();
        Self {
            statuses: Mutex::new(HashMap::from([(url.into(), statuses)])),
            ..Self::default()
        }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpClient for FakeHttp {
    fn get(&self, url: &str, max_bytes: u64) -> Result<HttpResponse, HttpError> {
        self.requests.lock().unwrap().push(url.into());
        let mut statuses = self.statuses.lock().unwrap();
        let status = statuses.get_mut(url).and_then(Vec::pop);
        let body = self.bodies.get(url).cloned();
        if body.as_ref().is_some_and(|b| b.len() as u64 > max_bytes) {
            return Err(HttpError::TooLarge);
        }
        Ok(HttpResponse {
            status: status.unwrap_or(if body.is_some() { 200 } else { 404 }),
            retry_after: None,
            body: body.unwrap_or_default(),
        })
    }
}

/// The way to `http`, without waiting.
pub fn network(http: &dyn HttpClient) -> Network<'_> {
    Network {
        http,
        pace: Arc::default(),
        pause: &|_| {},
        cancelled: &|| false,
    }
}

/// A client for `http`.
pub fn client(http: &dyn HttpClient) -> Client<'_> {
    Client::new(&network(http))
}

/// Files, and answers, in memory.
#[derive(Default)]
pub struct MemoryFs(
    Mutex<HashMap<PathBuf, Vec<u8>>>,
    Mutex<HashMap<String, KeptAnswer>>,
);

impl Answers for MemoryFs {
    fn answers(&self, keys: Vec<String>) -> Vec<Option<KeptAnswer>> {
        let kept = self.1.lock().unwrap();
        keys.iter().map(|key| kept.get(key).cloned()).collect()
    }

    fn keep_answer(&self, key: &str, answer: KeptAnswer) -> Result<(), StorageError> {
        self.1.lock().unwrap().insert(key.into(), answer);
        Ok(())
    }
}

impl MemoryFs {
    pub fn remove(&self, path: &Path) {
        self.0.lock().unwrap().remove(path);
    }
}

impl FileSystem for MemoryFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, StorageError> {
        let contents = self.0.lock().unwrap().get(path).cloned();
        contents.ok_or_else(|| StorageError::NotFound(path.into()))
    }

    fn open(&self, path: &Path) -> Result<Box<dyn ReadSeek>, StorageError> {
        Ok(Box::new(Cursor::new(self.read(path)?)))
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>, StorageError> {
        Err(StorageError::NotFound(path.into()))
    }

    fn stamp(&self, path: &Path) -> Result<Stamp, StorageError> {
        let size = self.read(path)?.len() as u64;
        Ok(Stamp { modified: 0, size })
    }

    fn write(&self, path: &Path, contents: &[u8]) -> Result<(), StorageError> {
        let mut files = self.0.lock().unwrap();
        files.insert(path.into(), contents.into());
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.lock().unwrap().contains_key(path)
    }
}
