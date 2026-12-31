//! `hub-library` — build the content library from disk (ADR-0017).
//!
//! [`scan`] walks the configured content directories and turns what it finds
//! into a [`Library`]. Existing collections import as they are: each content
//! type is read through the folder, file-name and metadata conventions its
//! community already uses, and a file with no metadata at all still shows up
//! under its file name.
//!
//! - [`games`] — ES `gamelist.xml`, RetroArch `.lpl`, No-Intro/Redump names.
//! - [`video`] — Kodi `.nfo`, Jellyfin/Plex names.
//! - [`music`] — ID3, Vorbis and MP4 tags, `Artist/Album/NN Title` folders.
//! - [`comics`] — `ComicInfo.xml` inside a CBZ, `Series #NN (Year)` names.
//! - [`photos`] — EXIF, dates in names; a folder is an album.
//! - [`about`] — `info.xml` and images of a collection, for all of them.
//!
//! Only metadata is read here; no content is decoded (invariant #3). All I/O
//! goes through the [`FileSystem`] port. Files are untrusted input: a broken
//! one is logged and falls back to its name, and never stops a scan.

#![forbid(unsafe_code)]

pub mod about;
mod art;
pub mod comics;
pub mod games;
pub mod music;
mod names;
pub mod photos;
mod roots;
pub mod video;
mod walk;
mod xml;

#[cfg(test)]
mod testing;

use std::collections::HashSet;

use hub_core::{ContentKind, Library};
use hub_traits::FileSystem;

use about::About;
use photos::{Kept, Photo};
pub use roots::Roots;

/// What a scan found.
pub struct Scanned {
    /// All of it.
    pub library: Library,
    /// What there is to know about the files of its photos.
    pub photos: Vec<Photo>,
    /// How many photos are left out, as they cannot be shown on this machine.
    pub photos_not_shown: usize,
}

/// Scans every directory in `roots` into a library.
///
/// The result depends only on the files: the same tree gives the same library
/// in the same order. A file reachable from two roots is listed once. `begin` is told
/// each content type as its turn comes. Photos are not opened: they are dated by what is `kept`
/// of them, or else by their names and when the files were changed.
pub fn scan(
    fs: &dyn FileSystem,
    roots: &Roots,
    kept: &Kept<'_>,
    begin: &dyn Fn(ContentKind),
) -> Scanned {
    let mut about = About::default();
    begin(ContentKind::Game);
    let mut items = games::for_pc(fs, &roots.pc_games);
    items.extend(games::scan(
        fs,
        &roots.games,
        &roots.playlists,
        &roots.thumbnails,
        &mut about,
    ));
    about.add_consoles(fs, &roots.consoles, &items);
    begin(ContentKind::Video);
    items.extend(video::scan(fs, &roots.video, &roots.not_video, &mut about));
    begin(ContentKind::Music);
    let (tracks, playlists) = music::scan(fs, &roots.music, &mut about);
    items.extend(tracks);
    begin(ContentKind::Comic);
    items.extend(comics::scan(fs, &roots.comics, &mut about));
    begin(ContentKind::Photo);
    let found = photos::scan(fs, &roots.photos, &roots.not_photos, kept, &mut about);
    items.extend(found.items);

    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.id));
    let library = Library::from_items(items)
        .with_playlists(playlists)
        .with_about(about.into_groups());
    Scanned {
        library,
        photos: found.photos,
        photos_not_shown: found.not_shown,
    }
}
