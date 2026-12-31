//! The photos that show while nobody uses Hub (ADR-0117).

use std::time::Duration;

use crate::layout::Which;
use crate::library::ContentKind;

/// After how many minutes they can begin.
pub const IDLE_MINUTES: [u32; 6] = [2, 5, 10, 15, 30, 60];

/// What the user wants to see then.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IdleShow {
    /// After how many minutes, or never.
    pub after: Option<u32>,
    /// Which photos: those of this collection.
    pub photos: Which,
}

impl IdleShow {
    /// How long nobody has to use Hub before, if they are to show at all.
    pub fn wait(&self) -> Option<Duration> {
        let minutes = self.after?;
        Some(Duration::from_secs(60 * u64::from(minutes)))
    }
}

impl Default for IdleShow {
    /// Never: Hub shows no photo to a room by itself.
    fn default() -> Self {
        Self {
            after: None,
            photos: Which::All(ContentKind::Photo),
        }
    }
}
