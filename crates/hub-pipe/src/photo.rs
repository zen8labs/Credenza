//! What Hub asks the `photo-viewer` for, and what that says.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What the names of photos end in, in small letters. The `photo-viewer` cannot show all of them on
/// every machine: `photo-viewer formats` lists those that it can, as JSON.
pub const EXTENSIONS: [&str; 9] = [
    "jpg", "jpeg", "jpe", "png", "webp", "heic", "heif", "hif", "avif",
];

/// The same of the videos that phones and cameras leave among photos. mpv plays these.
pub const CLIPS: [&str; 9] = [
    "mp4", "m4v", "mov", "3gp", "mkv", "webm", "avi", "mts", "m2ts",
];

/// The file with the photos to show, which Hub writes before it starts the viewer.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct List {
    pub photos: Vec<PathBuf>,
    /// The place of the one to begin with, counted from 0.
    pub start: usize,
    /// The places of the favorites. Without it nobody keeps any, so there are none to show or
    /// change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorites: Option<Vec<usize>>,
    /// The places of the videos, each with the small picture of it, which may not be there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<(usize, PathBuf)>,
    /// The places of those that a slideshow leaves out, as they cannot be played.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broken: Vec<usize>,
    /// Has a slideshow go on after the one to begin with, a video that was played. This is the
    /// `order` that came with [`Said::Play`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Vec<usize>>,
}

/// What Hub asks the viewer for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// Something of Hub is over the window, or not any more. Gamepads are not for the viewer until
    /// then, which hears them all the same.
    Aside { on: bool },
    /// Whether photos have only a part of the window, in a frame on a wall (ADR-0090).
    Decorated { on: bool },
}

/// What the viewer says.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// The photo at `path` shows now.
    Showing { path: PathBuf },
    /// A slideshow runs, or does not any more.
    Slideshow { on: bool },
    /// The user made this photo a favorite, or it is none any more.
    Marked { path: PathBuf, on: bool },
    /// The video at `path` is to be played, for which the viewer ends. If a slideshow came to it,
    /// that has its photos in this `order`, which is empty if it is their own.
    Play {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        order: Option<Vec<usize>>,
    },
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
