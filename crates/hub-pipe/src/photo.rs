//! What Hub asks the `photo-viewer` for, and what that says.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What the names of photos that `photo-viewer` can show end in, in small letters.
pub const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "jpe", "png", "webp"];

/// What Hub asks `photo-viewer thumbnails` for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Wanted {
    /// To make small pictures of these photos, in this order, and none that was asked for before.
    Want { photos: Vec<Photo> },
}

/// A photo, and where the small picture of it is to be.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct Photo {
    pub path: PathBuf,
    pub thumbnail: PathBuf,
}

/// What came of that.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Made {
    /// The small picture of the photo at `path` is there.
    Made { path: PathBuf },
    /// There can be none.
    Failed { path: PathBuf },
}
