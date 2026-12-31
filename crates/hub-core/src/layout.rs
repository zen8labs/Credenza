//! How the user arranged the frontend: the shelves on the home tab, and how
//! each collection is laid out (ADR-0007: customization is data).

use crate::language::Texts;
use crate::library::ContentKind;
use crate::names::Names;
use crate::query::{Group, GroupKind, Query};

/// How a list of cards is laid out. The core needs to know, as it decides where
/// each direction leads.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ViewType {
    /// Rows of cards.
    #[default]
    Grid,
    /// One card per line.
    List,
    /// One row, with focus moving along it.
    Shelf,
    /// One row, moving past focus.
    Carousel,
}

impl ViewType {
    /// Every type, in the order to offer them.
    pub const ALL: [Self; 4] = [Self::Grid, Self::List, Self::Shelf, Self::Carousel];
}

/// The groups a setting is for: all of one sort, or the one with a name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Selector {
    /// All of a sort.
    All(GroupKind),
    /// Only this one.
    One(Group),
}

impl Selector {
    /// The one for `group` alone.
    fn only(group: &Group) -> Self {
        match group {
            // The only one of its sort.
            Group::Movies => Self::All(GroupKind::Movies),
            _ => Self::One(group.clone()),
        }
    }

    /// The sort of group.
    pub fn kind(&self) -> GroupKind {
        match self {
            Selector::All(kind) => *kind,
            Selector::One(group) => group.kind_of_group(),
        }
    }

    /// Whether `group` is meant.
    pub(crate) fn matches(&self, group: &Group) -> bool {
        match self {
            Selector::All(kind) => group.kind_of_group() == *kind,
            Selector::One(one) => one == group,
        }
    }
}

/// What a shelf on the home tab shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Section {
    /// The collections of one sort; or the items of one collection, if it is
    /// named or the only one of its sort.
    Groups(Selector),
    /// The items the user marked, the latest first.
    Favorites,
    /// What to go on with, whatever its type, the latest first: movies and comics that were
    /// begun, what is next in each show and series, and the last game and album.
    Continue,
    /// The albums that were heard, the latest first.
    Heard,
    /// The tracks that were heard most often.
    MostHeard,
}

impl Section {
    /// What to call it, going by the setting alone.
    pub(crate) fn label(&self, names: &Names, texts: &Texts) -> String {
        match self {
            Section::Favorites => texts.favorites.into(),
            Section::Continue => texts.go_on.into(),
            Section::Heard => texts.heard.into(),
            Section::MostHeard => texts.most_heard.into(),
            Section::Groups(Selector::All(kind)) => (texts.groups)(*kind).into(),
            Section::Groups(Selector::One(group)) => names.title(group, texts),
        }
    }
}

/// A shelf on the home tab.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shelf {
    /// The title, if not the one that follows from what it shows.
    pub title: Option<String>,
    /// What is on it.
    pub section: Section,
    /// Whether the user has hidden it, keeping its place.
    pub hidden: bool,
}

impl Shelf {
    /// What to call it, going by the settings alone.
    pub(crate) fn label(&self, names: &Names, texts: &Texts) -> String {
        let title = self.title.clone();
        title.unwrap_or_else(|| self.section.label(names, texts))
    }
}

/// A collection that has a card on a tab.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Which {
    /// Everything of a type.
    All(ContentKind),
    /// The favorites among that.
    Favorites(ContentKind),
    /// This one.
    One(Group),
}

impl Which {
    /// What finds what is in it, if that is always there and has nothing but photos.
    pub(crate) fn photos(&self) -> Option<Query> {
        let photos = Query::kind(Some(ContentKind::Photo));
        match self {
            Self::All(ContentKind::Photo) => Some(photos),
            Self::Favorites(ContentKind::Photo) => Some(photos.only_favorites(true)),
            _ => None,
        }
    }

    /// The one that `query` lists, if it is one as such.
    pub(crate) fn of(query: &Query) -> Option<Self> {
        if let Some(group) = query.group_filter() {
            return query.is_whole().then(|| Self::One(group.clone()));
        }
        let kind = query.content_kind()?;
        let all = Query::kind(Some(kind));
        if *query == all {
            Some(Self::All(kind))
        } else {
            (*query == all.only_favorites(true)).then_some(Self::Favorites(kind))
        }
    }
}

/// Where the card of a collection is. What is in it can be reached in other ways all the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Places {
    /// On the tab of each type that it has something of.
    pub tab: bool,
    /// On the home tab, on the shelf with those of its sort, if there is one.
    pub home: bool,
}

impl Places {
    /// Where the card of `which` is unless the user says otherwise. Hub does not put the user's
    /// own on the home tab by itself.
    fn usual(which: &Which) -> Self {
        Self {
            tab: true,
            home: !matches!(which, Which::One(Group::Own(_))),
        }
    }
}

/// The view types a theme has for one sort of list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Views {
    /// The one where the user has not chosen any.
    pub usual: ViewType,
    /// Those the user can choose from. Another one chosen before does not count.
    pub allowed: Vec<ViewType>,
}

impl Views {
    /// Every view type, but `usual` where none is chosen.
    fn all(usual: ViewType) -> Self {
        Self {
            usual,
            allowed: ViewType::ALL.into(),
        }
    }

    /// What to show if the user has `chosen` this.
    fn choose(&self, chosen: Option<ViewType>) -> ViewType {
        let chosen = chosen.filter(|view| self.allowed.contains(view));
        chosen.unwrap_or(self.usual)
    }
}

impl Default for Views {
    fn default() -> Self {
        Self::all(ViewType::default())
    }
}

/// The view types of a theme.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct ThemeViews {
    /// How a tab shows its collections.
    pub collections: Views,
    /// How an opened collection shows its items.
    pub items: Views,
}

/// The arrangement. The default has no home tab and shows everything in a grid.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Layout {
    /// The home tab, top to bottom. Without any to show there is no home tab.
    pub home: Vec<Shelf>,
    /// How tabs show their collections, where the user has chosen.
    pub tabs: Vec<(ContentKind, ViewType)>,
    /// How opened collections show their items.
    pub collections: Vec<(Selector, ViewType)>,
    /// How items that are not of one collection are shown, if the user has chosen.
    pub everything: Option<ViewType>,
    /// Where the cards of collections are, if not in the usual places.
    pub places: Vec<(Which, Places)>,
    /// What the theme of each type has for that.
    pub themes: Box<[ThemeViews; ContentKind::ALL.len()]>,
}

impl Layout {
    /// The arrangement for a user who has not chosen one: a home tab with
    /// what to go on with, the favorites, what was heard, consoles, shows, playlists, albums, comics and the user's collections.
    pub fn standard() -> Self {
        let kinds = [
            GroupKind::System,
            GroupKind::Show,
            GroupKind::Playlist,
            GroupKind::Album,
            GroupKind::Series,
            GroupKind::Own,
        ];
        let groups = kinds.map(|kind| Section::Groups(Selector::All(kind)));
        let home = [
            Section::Continue,
            Section::Favorites,
            Section::Heard,
            Section::MostHeard,
        ];
        let home = home.into_iter().chain(groups);
        let home = home.map(|section| Shelf {
            title: None,
            section,
            hidden: false,
        });
        Self {
            home: home.collect(),
            ..Self::default()
        }
    }

    /// Every shelf there can be on the home tab: the user's, then a hidden one for
    /// each sort of collection, what to go on with, the favorites, and what was heard, if they
    /// have none.
    pub(crate) fn all_shelves(&self) -> Vec<Shelf> {
        let groups = GroupKind::ALL.map(|kind| Section::Groups(Selector::All(kind)));
        let mut shelves = self.home.clone();
        let others = [
            Section::Continue,
            Section::Favorites,
            Section::Heard,
            Section::MostHeard,
        ];
        for section in groups.into_iter().chain(others) {
            if !shelves.iter().any(|shelf| shelf.section == section) {
                shelves.push(Shelf {
                    title: None,
                    section,
                    hidden: true,
                });
            }
        }
        shelves
    }

    /// Where the card of `which` is.
    pub fn places_of(&self, which: &Which) -> Places {
        let mut places = self.places.iter();
        let chosen = places.find(|(other, _)| other == which);
        chosen.map_or_else(|| Places::usual(which), |(_, places)| *places)
    }

    /// Changes where the card of `which` is.
    pub fn set_places(&mut self, which: Which, places: Places) {
        self.places.retain(|(other, _)| *other != which);
        if places != Places::usual(&which) {
            self.places.push((which, places));
        }
    }

    /// Whether the home tab has a shelf for all of the sort `kind`.
    pub(crate) fn has_shelf_for(&self, kind: GroupKind) -> bool {
        let section = Section::Groups(Selector::All(kind));
        let mut shelves = self.home.iter().filter(|shelf| !shelf.hidden);
        shelves.any(|shelf| shelf.section == section)
    }

    /// Shows that shelf.
    pub(crate) fn show_shelf_for(&mut self, kind: GroupKind) {
        let section = Section::Groups(Selector::All(kind));
        self.home = self.all_shelves();
        for shelf in &mut self.home {
            shelf.hidden &= shelf.section != section;
        }
    }

    /// Forgets all about `group`, which is gone.
    pub fn forget(&mut self, group: &Group) {
        let one = Selector::One(group.clone());
        let section = Section::Groups(one.clone());
        self.home.retain(|shelf| shelf.section != section);
        self.collections.retain(|(of, _)| *of != one);
        self.places
            .retain(|(of, _)| *of != Which::One(group.clone()));
    }

    /// Whether `group` has a shelf of its own on the home tab.
    pub(crate) fn has_shelf(&self, group: &Group) -> bool {
        let section = Section::Groups(Selector::only(group));
        let mut shelves = self.home.iter().filter(|shelf| !shelf.hidden);
        shelves.any(|shelf| shelf.section == section)
    }

    /// Gives `group` a shelf of its own, below the others, or takes it away.
    pub(crate) fn toggle_shelf(&mut self, group: &Group) {
        let had = self.has_shelf(group);
        let section = Section::Groups(Selector::only(group));
        self.home.retain(|shelf| shelf.section != section);
        if !had {
            self.home.push(Shelf {
                title: None,
                section,
                hidden: false,
            });
        }
    }

    /// Changes how the collections of the tab for `kind` are shown.
    pub(crate) fn set_tab(&mut self, kind: ContentKind, view: ViewType) {
        self.tabs.retain(|(tab, _)| *tab != kind);
        self.tabs.push((kind, view));
    }

    /// How to show the collections of the tab for `kind`.
    pub(crate) fn of_tab(&self, kind: ContentKind) -> ViewType {
        let chosen = self.tabs.iter().find(|(tab, _)| *tab == kind);
        self.tab_views(kind).choose(chosen.map(|(_, view)| *view))
    }

    /// The view types there are for the collections of the tab for `kind`.
    pub(crate) fn tab_views(&self, kind: ContentKind) -> &Views {
        &self.themes[kind as usize].collections
    }

    /// Changes how the items of `query` are shown: for its collection alone, or for
    /// everything that is not one collection.
    pub(crate) fn set_query(&mut self, query: &Query, view: ViewType) {
        let Some(group) = query.group_filter() else {
            self.everything = Some(view);
            return;
        };
        let of = Selector::only(group);
        self.collections.retain(|(other, _)| *other != of);
        self.collections.push((of, view));
    }

    /// How to show the items of `query` in the theme for `theme`, or in Hub's own look. A
    /// setting for the very collection outranks one for its sort.
    pub(crate) fn of_query(&self, query: &Query, theme: Option<ContentKind>) -> ViewType {
        let chosen = match query.group_filter() {
            Some(group) => {
                let matching = self.collections.iter().filter(|(of, _)| of.matches(group));
                matching
                    .max_by_key(|(of, _)| matches!(of, Selector::One(_)))
                    .map(|(_, view)| *view)
            }
            None => self.everything,
        };
        self.query_views(theme).choose(chosen)
    }

    /// The view types there are for items in the theme for `theme`, or in Hub's own look.
    pub(crate) fn query_views(&self, theme: Option<ContentKind>) -> Views {
        theme.map_or_else(
            || Views::all(ViewType::List),
            |kind| self.themes[kind as usize].items.clone(),
        )
    }
}
