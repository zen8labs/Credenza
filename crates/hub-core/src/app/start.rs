//! Starting what a card is for, and what that is called.

use crate::conditions::Status;
use crate::edits::Target;
use crate::library::{ContentKind, ItemId, LibraryItem};
use crate::player::scopes_of;
use crate::query::{Group, Query};

use super::{AppState, Effect, Slides};

/// What there is to do about an item, or whatever a collection goes on with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Start {
    /// What starting it is called.
    pub(crate) label: &'static str,
    /// The same from its beginning, where it would go on.
    pub(crate) anew: Option<&'static str>,
    /// What saying that the user is through with it is called, or not at all, and whether it is
    /// the first.
    pub(crate) mark: Option<(&'static str, bool)>,
}

impl AppState {
    /// Whether the player of `item` goes on where it was left.
    fn goes_on(&self, item: &LibraryItem) -> bool {
        let players = &self.settings.preferences().players;
        let scopes = scopes_of(item, &self.names);
        let reached = self.progress.of(item.id);
        reached.is_some_and(|reached| reached.status() == Status::Begun)
            && match item.kind() {
                ContentKind::Game => {
                    let (settings, _) = players.games_in(&scopes, |_| true);
                    // What another emulator does is up to that.
                    settings.emulator.is_none() && settings.resume.unwrap_or(true)
                }
                ContentKind::Video => players.videos_in(&scopes).resume.unwrap_or(true),
                ContentKind::Comic => true,
                ContentKind::Music | ContentKind::Photo => false,
            }
    }

    /// What there is to do about `item`.
    pub(super) fn start_of(&self, item: &LibraryItem) -> Start {
        let texts = &self.texts().start;
        let goes_on = self.goes_on(item);
        let label = match (item.kind(), goes_on) {
            (ContentKind::Photo, _) if !item.is_clip() => texts.look,
            (ContentKind::Comic, true) => texts.read_on,
            (ContentKind::Comic, false) => texts.read,
            (_, true) => texts.resume,
            (_, false) => texts.play,
        };
        let anew = match item.kind() {
            ContentKind::Game => texts.start_over,
            ContentKind::Comic => texts.read_anew,
            ContentKind::Video | ContentKind::Music | ContentKind::Photo => texts.play_anew,
        };
        let marks = match item.kind() {
            ContentKind::Video => Some([texts.watched, texts.not_watched]),
            ContentKind::Comic => Some([texts.read_all, texts.not_read]),
            ContentKind::Game | ContentKind::Music | ContentKind::Photo => None,
        };
        let is_done = item.status == Status::Done;
        Start {
            label,
            anew: goes_on.then_some(anew),
            mark: marks.map(|marks| (marks[usize::from(is_done)], !is_done)),
        }
    }

    /// The same for the collection `group`, as it is shown, if it can be started as a whole.
    pub(super) fn start_of_group(&self, group: &Group) -> Option<Start> {
        let label = match self.next_or_first(group) {
            Some(id) => self.start_of(self.library.get(id)?).label,
            None if self.is_heard_as_one(group) => self.texts().start.play,
            None => return None,
        };
        Some(Start {
            label,
            anew: None,
            mark: None,
        })
    }

    /// The part of the show or series `group` to begin with, or to go on with.
    fn next_or_first(&self, group: &Group) -> Option<ItemId> {
        if !matches!(group, Group::Show(_) | Group::Series(_)) {
            return None;
        }
        let first = || {
            let (_, parts) = self.library.work(group)?;
            Some(self.library.items()[*parts.first()?].id)
        };
        self.progress.next_in(&self.library, group).or_else(first)
    }

    fn is_heard_as_one(&self, group: &Group) -> bool {
        let collection = self.catalog.get(group, None);
        collection.is_some_and(|collection| collection.kind == Some(ContentKind::Music))
    }

    /// The photos that the open menu is about, or that are around the one that it is about.
    pub(super) fn menu_slides(&self) -> Option<Slides> {
        if let Some(which) = self.settings.menu_fixed() {
            return which.photos().map(Slides::Of);
        }
        Some(match self.settings.menu_target()? {
            Target::Item(id) => Slides::From(*id),
            Target::Groups(groups) => {
                let shown = self.names.shown(groups.first()?);
                Slides::Of(Query::group(shown))
            }
        })
    }

    /// Starts `target`: from its beginning if it is to be `anew`, and else where it was left.
    pub(super) fn start(&self, target: &Target, anew: bool) -> Option<Effect> {
        let groups = match target {
            Target::Item(id) if anew => return Some(Effect::StartOver(*id)),
            Target::Item(id) => return Some(Effect::Activate(*id)),
            Target::Groups(groups) => groups,
        };
        let group = self.names.shown(groups.first()?);
        match self.next_or_first(&group) {
            Some(id) => Some(Effect::Activate(id)),
            None => Some(Effect::Listen(target.clone())),
        }
    }
}
