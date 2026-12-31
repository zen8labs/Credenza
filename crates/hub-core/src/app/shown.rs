//! The state as it is shown.

use crate::language::Texts;
use crate::library::{ContentKind, Rating};
use crate::playing::Playing;
use crate::progress::Reached;
use crate::view::{Empty, View, ViewDetail, ViewPlaying, ViewShelf, ViewTab, Zone};

use super::cards::CardRef;
use super::{AppState, OpenList};

/// Lays out what is known, one line per sort of fact: how good, when and what, by
/// whom, and for how many.
pub(super) fn facts(
    rating: Option<Rating>,
    [year, genre]: [Option<String>; 2],
    [developer, publisher]: [Option<String>; 2],
    players: Option<u32>,
    texts: &Texts,
) -> String {
    let publisher = publisher.filter(|publisher| developer.as_ref() != Some(publisher));
    let join = |facts: [Option<String>; 2]| {
        let facts: Vec<_> = facts.into_iter().flatten().collect();
        facts.join(" · ")
    };
    let players = players.map_or_else(String::new, texts.players);
    let mut lines = vec![
        rating.map_or_else(String::new, |rating| rating.label(texts)),
        join([year, genre]),
        join([developer, publisher]),
        players,
    ];
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

/// What is said about a favorite.
fn heart(favorite: bool, texts: &Texts) -> Option<String> {
    favorite.then(|| format!("♥ {}", texts.favorite))
}

/// What is said about how far something of a `kind` is.
fn progress(kind: ContentKind, reached: Reached, texts: &Texts) -> Option<String> {
    let Reached {
        place, finished, ..
    } = reached;
    let length = reached.length.unwrap_or(0);
    match kind {
        ContentKind::Comic if finished => Some(texts.read.into()),
        ContentKind::Video if finished => Some(texts.watched.watched.into()),
        ContentKind::Comic if place > 0 => Some((texts.page_of)(place, length)),
        ContentKind::Video if place > 0 => Some((texts.watched.left_at)(place, length)),
        _ => None,
    }
}

impl AppState {
    /// The view model to present for the current state.
    pub fn view(&self) -> View {
        let texts = self.texts();
        let focused = self.focused();
        let tabs = self.tabs.iter().map(|tab| ViewTab {
            title: tab.title(texts),
            icon: tab.icon(),
        });
        let tabs: Vec<_> = tabs.collect();
        let shows_shelves = self.on_shelves();
        let shelves = self.shelves.iter().filter(|_| shows_shelves);
        let shelves = shelves.map(|shelf| ViewShelf {
            title: shelf.title.clone(),
            entries: shelf.entries.clone(),
            focused: shelf.focused,
            square_covers: shelf.square_covers,
        });
        View {
            language: self.settings.language(),
            heading: match &self.open {
                Some(_) if self.is_blank_search() => texts.search.into(),
                Some(open) => open.whole().name(&self.names, texts),
                None => tabs[self.tab].title.into(),
            },
            tabs,
            active_tab: self.tab,
            zone: match self.playing {
                Some(_) => Zone::Dialog,
                None => self.zone,
            },
            now_playing: self.music.clone(),
            music_focused: self.music_focus,
            recording: self.recording,
            entries: self.entries.clone(),
            focused,
            columns: self.row_length(),
            view_type: self.view_type(),
            shelves: shelves.collect(),
            focused_shelf: self.shelf,
            detail: self.detail(focused),
            theme: self.theme(),
            wide_covers: self.on_captures(),
            picture: self.picture(),
            square_covers: self.square_covers(),
            settings: self.on_settings().then(|| self.settings.view()),
            menu: self.view_menu(),
            panel: self.panel(),
            typing: match &self.search {
                Some(search) if self.zone == Zone::Typing => {
                    Some(search.typing.view(false, &texts.keys))
                }
                _ if self.on_settings() => self.settings.typing(),
                _ => None,
            },
            jump: self.jump.clone(),
            dialog: match (&self.playing, &self.asking) {
                (Some(playing), _) => Some(playing.view(&texts.playing)),
                (None, Some(asking)) => Some(asking.view(texts)),
                (None, None) => None,
            },
            playing: self
                .playing
                .as_ref()
                .map(|playing| self.view_playing(playing)),
            empty: self.empty(),
        }
    }

    /// The pictures of what plays. The library can be another one than when that was started, or
    /// still be on its way.
    fn view_playing(&self, playing: &Playing) -> ViewPlaying {
        let item = playing.item().and_then(|id| self.library.get(id));
        let Some(metadata) = item.map(|item| &item.metadata) else {
            return ViewPlaying::default();
        };
        let cover = metadata.cover.clone();
        ViewPlaying {
            backdrop: metadata.background.clone().or_else(|| cover.clone()),
            cover,
        }
    }

    /// Detail of the card at `index`.
    pub(super) fn detail(&self, index: usize) -> Option<ViewDetail> {
        let texts = self.texts();
        let entry = self.entries.get(index)?;
        let mut detail = ViewDetail {
            title: entry.title.clone(),
            badge: entry.badge,
            subtitle: entry.subtitle.clone(),
            facts: String::new(),
            description: String::new(),
            credit: String::new(),
            cover: entry.cover.clone(),
            backdrop: None,
            location: String::new(),
            action: texts.ui.open,
        };
        let background = match self.card(index)? {
            CardRef::Capture(capture) => {
                if capture.is_video {
                    detail.action = texts.start.play;
                }
                None
            }
            CardRef::Item(id) => {
                let item = self.library.get(id)?;
                detail.action = self.start_of(item).label;
                let metadata = item.metadata.clone();
                // A movie's subtitle is its year already.
                let year = metadata.year.map(|year| year.to_string());
                let year = year.filter(|year| !entry.subtitle.contains(year));
                detail.facts = facts(
                    metadata.rating,
                    [year, metadata.genre],
                    [metadata.developer, metadata.publisher],
                    metadata.players,
                    texts,
                );
                let reached = self.progress.of(id);
                let progress = reached.and_then(|reached| progress(item.kind(), reached, texts));
                let own = [heart(item.favorite, texts), progress, Some(detail.facts)];
                let own: Vec<_> = own.into_iter().flatten().collect();
                detail.facts = own.join("\n").trim_end().into();
                let description = item.metadata.own_or_series_description();
                detail.description = description.cloned().unwrap_or_default();
                detail.credit = metadata.credit.unwrap_or_default();
                // The heart is among the facts already.
                detail.subtitle = item.subtitle_in(&self.settings.preferences().time, texts);
                detail.location = item.source.display().to_string();
                metadata.background
            }
            CardRef::Collection(collection) => {
                let overview = collection.overview.clone();
                let years = overview.years_shown();
                detail.facts = facts(
                    overview.rating,
                    [years, overview.genre],
                    [None, overview.publisher],
                    None,
                    texts,
                );
                let own = [heart(collection.favorite, texts), Some(detail.facts)];
                let own: Vec<_> = own.into_iter().flatten().collect();
                detail.facts = own.join("\n").trim_end().into();
                detail.subtitle = (texts.items)(collection.count);
                detail.description = overview.description.unwrap_or_default();
                detail.credit = overview.credit.unwrap_or_default();
                overview.background
            }
        };
        detail.backdrop = background.or_else(|| entry.cover.clone());
        Some(detail)
    }

    /// Whether everything on screen is music or photos, whose covers are square.
    pub(super) fn square_covers(&self) -> bool {
        matches!(
            self.shown_kind(),
            Some(ContentKind::Music | ContentKind::Photo)
        )
    }

    /// Whether a list of nothing but photos is open.
    pub(super) fn are_photos(&self) -> bool {
        let has_albums = |open: &OpenList| open.query.finds_works();
        self.open.as_ref().is_some_and(|open| !has_albums(open))
            && self.shown_kind() == Some(ContentKind::Photo)
    }

    /// The type of everything on screen, if it is one.
    fn shown_kind(&self) -> Option<ContentKind> {
        match &self.open {
            Some(open) => {
                let group = open.whole().group_filter();
                let own = group.and_then(|group| self.catalog.get(group, None));
                let kind = open.whole().content_kind();
                kind.or_else(|| own?.kind)
            }
            None => self.tab_kind(),
        }
    }

    pub(super) fn empty(&self) -> Option<Empty> {
        if !self.entries.is_empty() || self.on_settings() {
            None
        } else if self.is_blank_search() {
            Some(Empty::NoQuery)
        } else if self.scanning {
            Some(Empty::Scanning)
        } else if self.open.is_some() {
            Some(Empty::NoMatch)
        } else {
            Some(Empty::NoContent)
        }
    }
}
