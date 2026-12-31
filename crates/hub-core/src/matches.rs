//! Which entry of an online service an item or a collection is, where the user said so
//! (ADR-0031).

use std::collections::{BTreeMap, HashMap};

use crate::edits::Target;
use crate::library::{ContentKind, ItemDetails, ItemId, LibraryItem};
use crate::query::Group;

/// An online service.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Service {
    /// The databases and thumbnails of RetroArch.
    Libretro,
    /// MusicBrainz.
    MusicBrainz,
    /// TVmaze.
    TvMaze,
    /// The Movie Database.
    Tmdb,
    /// Comic Vine.
    ComicVine,
    /// RAWG.
    Rawg,
}

impl Service {
    /// Every service.
    pub const ALL: [Self; 6] = [
        Self::Libretro,
        Self::MusicBrainz,
        Self::TvMaze,
        Self::Tmdb,
        Self::ComicVine,
        Self::Rawg,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Service::Libretro => "libretro",
            Service::MusicBrainz => "MusicBrainz",
            Service::TvMaze => "TVmaze",
            Service::Tmdb => "TMDB",
            Service::ComicVine => "Comic Vine",
            Service::Rawg => "RAWG",
        }
    }

    /// Whether it wants a key of the user's own.
    pub fn needs_key(self) -> bool {
        matches!(self, Self::Tmdb | Self::ComicVine | Self::Rawg)
    }

    /// What it knows about.
    pub(crate) fn kind(self) -> ContentKind {
        match self {
            Service::Libretro | Service::Rawg => ContentKind::Game,
            Service::TvMaze | Service::Tmdb => ContentKind::Video,
            Service::MusicBrainz => ContentKind::Music,
            Service::ComicVine => ContentKind::Comic,
        }
    }

    /// The services that have entries for `item` by itself.
    pub(crate) fn of_item(item: &LibraryItem) -> &'static [Self] {
        match &item.details {
            ItemDetails::Game { .. } => &[Self::Libretro, Self::Rawg],
            ItemDetails::Video { show: None, .. } => &[Self::Tmdb],
            _ => &[],
        }
    }

    /// Those that have entries for `group`, and the name to look for there.
    pub(crate) fn of_group(group: &Group) -> Option<(Self, String)> {
        match group {
            Group::Show(name) => Some((Self::TvMaze, name.clone())),
            Group::Series(name) => Some((Self::ComicVine, name.clone())),
            Group::Album {
                artist: Some(artist),
                album,
            } => Some((Self::MusicBrainz, format!("{artist} {album}"))),
            _ => None,
        }
    }
}

/// An entry of a service.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// What the service knows it by.
    pub id: String,
    /// What it is called there.
    pub title: String,
}

/// What the user said an item or a collection is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Match {
    /// This one.
    Entry(Entry),
    /// Nothing the service has.
    Nothing,
}

/// An entry that could be meant.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Candidate {
    /// The entry.
    pub entry: Entry,
    /// What tells it from others of the same name, such as a year.
    pub about: String,
}

/// What entries are asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    /// What they are for.
    pub target: Target,
    /// Who is asked.
    pub service: Service,
    /// What to look for.
    pub name: String,
}

type Chosen = BTreeMap<Service, Match>;

/// Everything the user said about which entry is which.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Matches {
    items: HashMap<ItemId, Chosen>,
    /// By the names their items give them.
    groups: BTreeMap<Group, Chosen>,
}

fn change(chosen: &mut Chosen, service: Service, to: Option<Match>) {
    match to {
        Some(to) => chosen.insert(service, to),
        None => chosen.remove(&service),
    };
}

impl Matches {
    /// Takes what the user said; `None` to leave it to the lookup again.
    pub fn set(&mut self, target: &Target, service: Service, to: Option<Match>) {
        match target {
            Target::Item(id) => {
                change(self.items.entry(*id).or_default(), service, to);
                self.items.retain(|_, chosen| !chosen.is_empty());
            }
            Target::Groups(groups) => {
                for group in groups {
                    let chosen = self.groups.entry(group.clone()).or_default();
                    change(chosen, service, to.clone());
                }
                self.groups.retain(|_, chosen| !chosen.is_empty());
            }
        }
    }

    /// What the user said. For several collections, the first that has something.
    pub fn get(&self, target: &Target, service: Service) -> Option<&Match> {
        match target {
            Target::Item(id) => self.items.get(id)?.get(&service),
            Target::Groups(groups) => {
                let mut chosen = groups.iter().filter_map(|group| self.groups.get(group));
                chosen.find_map(|chosen| chosen.get(&service))
            }
        }
    }

    /// What `service` is to use for `item`, by itself or as part of a collection.
    pub fn for_item(&self, item: &LibraryItem, service: Service) -> Option<&Match> {
        let own = self.get(&Target::Item(item.id), service);
        if own.is_some() || self.groups.is_empty() {
            return own;
        }
        self.get(&Target::Groups(Group::of(item)), service)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_service_is_for_photos() {
        let kinds = Service::ALL.map(Service::kind);
        assert!(!kinds.contains(&ContentKind::Photo));
    }

    #[test]
    fn an_item_follows_its_collection() {
        let episode = |show: &str| {
            let details = ItemDetails::Video {
                show: Some(show.into()),
                season: None,
                episode: None,
            };
            LibraryItem::new(show, format!("/v/{show}"), None, details)
        };
        let of = Target::Groups(vec![Group::Show("A".into())]);
        let mut matches = Matches::default();
        matches.set(&of, Service::TvMaze, Some(Match::Nothing));
        let found = |matches: &Matches, show: &str| {
            let chosen = matches.for_item(&episode(show), Service::TvMaze);
            chosen.cloned()
        };
        assert_eq!(found(&matches, "A"), Some(Match::Nothing));
        assert_eq!(found(&matches, "B"), None);
        assert_eq!(matches.for_item(&episode("A"), Service::Tmdb), None);
        matches.set(&of, Service::TvMaze, None);
        assert_eq!(matches, Matches::default());
    }
}
