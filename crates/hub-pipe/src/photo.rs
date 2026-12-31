//! What Hub asks the `photo-viewer` for, and what that says.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What the names of photos that `photo-viewer` can show end in, in small letters.
pub const EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "jpe", "png", "webp"];

/// The file with the photos to show, which Hub writes before it starts the viewer.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct List {
    pub photos: Vec<PathBuf>,
    /// The place of the one to begin with, counted from 0.
    pub start: usize,
}

/// What Hub asks the viewer for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// Something of Hub is over the window, or not any more. Gamepads are not for the viewer until
    /// then, which hears them all the same.
    Aside { on: bool },
}

/// What the viewer says.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// The photo at `path` shows now.
    Showing { path: PathBuf },
}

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
