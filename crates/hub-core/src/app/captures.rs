//! The tab with the pictures and videos of the screen (ADR-0064).

use std::path::{Path, PathBuf};

use hub_traits::NavInput;

use crate::captures::Capture;
use crate::language::Texts;
use crate::view::{ViewEntry, ViewPicture};

use super::cards::refocus;
use super::{AppState, Tab};

/// How many cards are beside each other. They are as wide as a screen.
pub(super) const COLUMNS: usize = 4;

pub(super) fn capture_entry(capture: &Capture, texts: &Texts) -> ViewEntry {
    let when = format!("{} {}", capture.day, capture.time);
    ViewEntry {
        title: capture.title.clone(),
        badge: match capture.is_video {
            true => texts.captures.video,
            false => texts.captures.picture,
        },
        subtitle: match capture.is_video {
            true => format!("▶ {when}"),
            false => when,
        },
        cover: capture.cover.clone(),
        progress: 0,
        finished: false,
        is_collection: false,
        favorite: false,
        is_clip: false,
    }
}

impl AppState {
    /// Takes the pictures and videos there are, the newest first. The user stays where they are.
    pub fn set_captures(&mut self, captures: Vec<Capture>) {
        if captures == self.captures {
            return;
        }
        // The new ones come first.
        self.forget_place(Tab::Captures);
        let before = std::mem::replace(&mut self.captures, captures);
        if self.tabs[self.tab] == Tab::Captures {
            let focused = before.get(self.collection_focus);
            let len = self.captures.len();
            self.collection_focus = refocus(self.collection_focus, len, |index| {
                focused.is_some_and(|focused| self.captures[index].path == focused.path)
            });
        }
        if self.viewing && self.picture_at(self.collection_focus).is_none() {
            let next = self.picture_from(self.collection_focus, true);
            match next.or_else(|| self.picture_from(self.collection_focus, false)) {
                Some(index) => self.collection_focus = index,
                None => self.viewing = false,
            }
        }
        let is_gone = |path: &Path| self.captures.iter().all(|capture| capture.path != path);
        if self.settings.menu_capture().is_some_and(is_gone) {
            self.settings.reset();
        }
        if before.is_empty() != self.captures.is_empty() {
            // The tab is there, or gone.
            self.rearrange(self.layout.clone());
        } else {
            self.refresh();
        }
    }

    /// Whether the pictures and videos are showing.
    pub(super) fn on_captures(&self) -> bool {
        self.open.is_none() && self.tabs[self.tab] == Tab::Captures
    }

    fn picture_at(&self, index: usize) -> Option<&Capture> {
        self.captures.get(index).filter(|capture| !capture.is_video)
    }

    /// The picture closest to `index`, after or before that.
    fn picture_from(&self, index: usize, forward: bool) -> Option<usize> {
        let is_picture = |index: &usize| self.picture_at(*index).is_some();
        match forward {
            true => (index + 1..self.captures.len()).find(is_picture),
            false => (0..index).rev().find(is_picture),
        }
    }

    /// Goes from one picture to the next, or back to the cards.
    pub(super) fn handle_viewing(&mut self, input: NavInput) {
        let to = match input {
            NavInput::Left => self.picture_from(self.collection_focus, false),
            NavInput::Right => self.picture_from(self.collection_focus, true),
            NavInput::Back => {
                self.viewing = false;
                None
            }
            _ => None,
        };
        if let Some(index) = to {
            self.collection_focus = index;
        }
    }

    /// The picture on all of the screen, and those that can be next.
    pub(super) fn picture(&self) -> Option<ViewPicture> {
        let index = self.collection_focus;
        let shown = self.picture_at(index).filter(|_| self.viewing)?;
        let beside = [true, false].map(|forward| self.picture_from(index, forward));
        let beside = beside.into_iter().flatten();
        Some(ViewPicture {
            path: shown.path.clone(),
            beside: beside
                .map(|index| self.captures[index].path.clone())
                .collect::<Vec<PathBuf>>(),
        })
    }
}
