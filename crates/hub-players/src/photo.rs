//! The `photo-viewer` — what to start to show photos and to make small pictures of them (ADR-0114).

use std::path::PathBuf;

use hub_traits::LaunchPlan;

/// The file name of the viewer, without what the platform adds to it.
pub const PROGRAM: &str = "photo-viewer";

/// What shows photos.
pub struct PhotoViewer {
    program: PathBuf,
}

impl PhotoViewer {
    /// The one that is `program`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// How to have it make small pictures. Which ones it is told while it runs, with
    /// [`Wanted`](hub_pipe::photo::Wanted).
    pub fn thumbnails_plan(&self) -> LaunchPlan {
        LaunchPlan::new(&self.program)
            .arg("thumbnails")
            .piped(hub_pipe::quit())
    }
}
