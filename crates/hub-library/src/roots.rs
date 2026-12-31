//! Which directories are scanned.

use std::path::PathBuf;

use hub_core::{ContentKind, FolderUse};

/// The directories to scan, per content type.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Roots {
    /// ROM directories.
    pub games: Vec<PathBuf>,
    /// Programs that are games for the PC.
    pub pc_games: Vec<PathBuf>,
    /// Movie and show directories.
    pub video: Vec<PathBuf>,
    /// Music directories.
    pub music: Vec<PathBuf>,
    /// Comic directories.
    pub comics: Vec<PathBuf>,
    /// Photo directories.
    pub photos: Vec<PathBuf>,
    /// Directories holding RetroArch `.lpl` playlists.
    pub playlists: Vec<PathBuf>,
    /// RetroArch thumbnail directories.
    pub thumbnails: Vec<PathBuf>,
    /// What comes with Hub about consoles ([`about::source`](crate::about::source)).
    pub consoles: PathBuf,
    /// Directories without movies and shows, even where they are in one of the others.
    pub not_video: Vec<PathBuf>,
    /// The same for photos.
    pub not_photos: Vec<PathBuf>,
}

impl Roots {
    /// The directories with content of every type.
    pub fn content(&self) -> impl Iterator<Item = &PathBuf> {
        let all = [
            &self.games,
            &self.video,
            &self.music,
            &self.comics,
            &self.photos,
        ];
        all.into_iter().flatten()
    }

    /// The directories for `of`.
    pub fn of(&mut self, of: FolderUse) -> &mut Vec<PathBuf> {
        match of {
            FolderUse::Content(ContentKind::Game) => &mut self.games,
            FolderUse::Content(ContentKind::Video) => &mut self.video,
            FolderUse::Content(ContentKind::Music) => &mut self.music,
            FolderUse::Content(ContentKind::Comic) => &mut self.comics,
            FolderUse::Content(ContentKind::Photo) => &mut self.photos,
            FolderUse::Playlists => &mut self.playlists,
            FolderUse::Thumbnails => &mut self.thumbnails,
        }
    }
}
