//! The cards there are: collections, the items of a list, and the shelves of the home tab.

use std::collections::HashSet;
use std::rc::Rc;

use crate::captures::Capture;
use crate::collections::{Contents, Member};
use crate::language::Texts;
use crate::layout::{Section, Selector, ViewType, Which};
use crate::library::{ContentKind, ItemId, LibraryItem};
use crate::progress::Found;
use crate::query::{Collection, Group, GroupKind, Key, Query, Sort};
use crate::text::initial;
use crate::view::ViewEntry;

use super::captures::{self, capture_entry};
use super::{AppState, Card, HomeShelf, Tab};

/// What a card stands for, borrowed from wherever that is.
pub(super) enum CardRef<'a> {
    Collection(&'a Collection),
    Item(ItemId),
    Capture(&'a Capture),
}

/// How many photos are in a row of a grid.
const PHOTO_COLUMNS: usize = 8;

fn collection_entry(collection: &Collection, texts: &Texts) -> ViewEntry {
    ViewEntry {
        title: collection.title.clone(),
        badge: collection.label,
        subtitle: marked((texts.items)(collection.count), collection.favorite),
        cover: collection.overview.cover.clone(),
        progress: 0,
        finished: false,
        is_collection: true,
        favorite: collection.favorite,
        is_clip: false,
    }
}

/// `subtitle`, with a heart for a favorite. Here every theme shows it, without knowing about
/// favorites.
fn marked(subtitle: String, favorite: bool) -> String {
    if favorite {
        format!("♥ {subtitle}").trim_end().into()
    } else {
        subtitle
    }
}

/// Where focus belongs in a rebuilt list of `len`: on the entry it was on, or
/// else at the old position clamped to the list.
pub(super) fn refocus(old: usize, len: usize, is_same: impl Fn(usize) -> bool) -> usize {
    (0..len)
        .find(|&index| is_same(index))
        .unwrap_or(old.min(len.saturating_sub(1)))
}

impl AppState {
    /// How many cards make a row of the list showing.
    pub(super) fn row_length(&self) -> usize {
        match self.view_type() {
            ViewType::Grid if self.on_captures() => captures::COLUMNS,
            // The pictures say enough by themselves, without a text.
            ViewType::Grid if self.are_photos() => PHOTO_COLUMNS,
            ViewType::Grid => self.columns,
            ViewType::List => 1,
            ViewType::Shelf | ViewType::Carousel => self.entries.len().max(1),
        }
    }

    /// What the card at `index` stands for.
    pub(super) fn card(&self, index: usize) -> Option<CardRef<'_>> {
        let cards = match &self.open {
            Some(open) => &open.cards,
            None if self.on_shelves() => &self.shelves.get(self.shelf)?.cards,
            None if self.on_captures() => return self.captures.get(index).map(CardRef::Capture),
            None => return self.collections.get(index).map(CardRef::Collection),
        };
        match cards.get(index)? {
            Card::Collection(collection) => Some(CardRef::Collection(collection)),
            Card::Item(id) => Some(CardRef::Item(*id)),
        }
    }

    /// Recomputes the lists derived from the library, its collections and the
    /// open query, keeping focus on the same collection and item.
    pub(super) fn refresh(&mut self) {
        let focused_query = self
            .collections
            .get(self.collection_focus)
            .map(|collection| collection.query.clone());
        self.collections = match self.tabs[self.tab] {
            Tab::Kind(kind) => self.tab_collections(kind),
            Tab::Home | Tab::Captures | Tab::Settings => Vec::new(),
        };
        if self.tabs[self.tab] != Tab::Captures {
            let len = self.collections.len();
            self.collection_focus = refocus(self.collection_focus, len, |index| {
                Some(&self.collections[index].query) == focused_query.as_ref()
            });
            // One that its menu hid and shows again is where it was.
            let mut collections = self.collections.iter();
            if self.open.is_none()
                && let Some(index) = collections.position(|one| self.is_menu_of(one))
            {
                self.collection_focus = index;
            }
        }

        if self.tabs[self.tab] == Tab::Home {
            self.refresh_shelves();
        }
        self.refresh_list();
        if let Some(target) = self.settings.menu_target() {
            match self.subject(target) {
                Some(subject) => self.settings.update_menu(subject),
                // It is gone.
                None => self.settings.reset(),
            }
        }
    }

    /// Recomputes the cards of the list showing.
    pub(super) fn refresh_list(&mut self) {
        let texts = self.texts();
        let cards = match &self.open {
            Some(_) if self.is_blank_search() => Vec::new(),
            Some(open) => self.cards_of(&open.query),
            None => Vec::new(),
        };
        let entries = cards.iter().filter_map(|(card, _)| self.card_entry(card));
        let entries = entries.collect();
        let Some(open) = &mut self.open else {
            if let Some(shelf) = self.shelves.get(self.shelf) {
                self.entries = shelf.entries.clone();
                return;
            }
            if self.tabs[self.tab] == Tab::Captures {
                let cards = self.captures.iter();
                let cards = cards.map(|capture| capture_entry(capture, texts));
                self.entries = Rc::new(cards.collect());
                return;
            }
            let cards = self.collections.iter();
            let cards = cards.map(|collection| collection_entry(collection, texts));
            self.entries = Rc::new(cards.collect());
            return;
        };
        self.entries = Rc::new(entries);
        let (cards, sections) = cards.into_iter().unzip();
        open.sections = sections;
        open.choices.take();
        let before = std::mem::replace(&mut open.cards, cards);
        let before = before.get(open.focused);
        open.focused = refocus(open.focused, open.cards.len(), |index| {
            before.is_some_and(|before| open.cards[index].is_same(before))
        });
    }

    /// The cards that `query` lists, each with the section it is in. A collection of the user
    /// has the cards of what was put in it; for anything else they are of single items, after
    /// any collections among the favorites.
    pub(super) fn cards_of(&self, query: &Query) -> Vec<(Card, String)> {
        if query.is_whole()
            && let Some(group @ Group::Own(_)) = query.group_filter()
        {
            let mut cards = Vec::new();
            for origin in self.names.origins(group) {
                let name = origin.name().unwrap_or_default();
                self.cards_in(name, query, &mut Vec::new(), &mut cards);
            }
            return cards;
        }
        let favorites = self.favorites_in(query).into_iter();
        let favorites = favorites.map(|one| {
            let section = initial(&one.title);
            (Card::Collection(Box::new(one)), section)
        });
        let mut cards: Vec<_> = favorites.collect();
        let marked = cards.len();
        let items = query.run(&self.library).into_iter();
        if !query.finds_works() {
            cards.extend(
                items.map(|item| (Card::Item(item.id), query.section_of(item, self.texts()))),
            );
            return cards;
        }
        let mut works = HashSet::new();
        for item in items {
            let place = self.library.place_of(item.id);
            let work = place.and_then(|place| self.library.work_at(place));
            let card = match work {
                Some((work, group, _)) if works.insert(work) => {
                    let Some(work) = self.catalog.get(group, None) else {
                        continue;
                    };
                    let card = Card::Collection(Box::new(work.clone()));
                    // It can be a favorite itself.
                    if cards[..marked]
                        .iter()
                        .any(|(other, _)| other.is_same(&card))
                    {
                        continue;
                    }
                    card
                }
                Some(_) => continue,
                None => Card::Item(item.id),
            };
            cards.push((card, query.section_of(item, self.texts())));
        }
        // An item can be older than the show it is in, and go by another title.
        if query.sort() != Sort::Natural {
            self.sort(&mut cards, query);
        }
        cards
    }

    /// Adds the cards of what is in the user's collection `name`, as far as they are of the type
    /// that `query` is for, and in its order. `within` has those that this one is opened for.
    fn cards_in(
        &self,
        name: &str,
        query: &Query,
        within: &mut Vec<String>,
        cards: &mut Vec<(Card, String)>,
    ) {
        let kind = query.content_kind();
        let Some(own) = self.layers.own.get(name) else {
            return;
        };
        if within.iter().any(|other| other == name) {
            return;
        }
        let mut found = match &own.contents {
            Contents::Picked(members) => {
                let members = members
                    .iter()
                    .filter_map(|member| self.card_of(member, kind));
                let members = members.map(|card| {
                    let section = initial(self.key(&card).title);
                    (card, section)
                });
                members.collect()
            }
            Contents::Filter(filter) => {
                let Some(filter) = self.names.query(filter).part(kind) else {
                    return;
                };
                within.push(name.into());
                let found = match filter.group_filter() {
                    Some(Group::Own(_)) if filter.is_whole() => {
                        let mut found = Vec::new();
                        let origin = self.names.origin(&filter);
                        let name = origin.group_filter().and_then(Group::name);
                        self.cards_in(name.unwrap_or_default(), &filter, within, &mut found);
                        found
                    }
                    _ => self.cards_of(&filter),
                };
                // The favorites can have the collection that finds them.
                let is_within = |card: &Card| match card {
                    Card::Collection(one) => {
                        let group = one.query.group_filter();
                        let origins = group.map(|group| self.names.origins(group));
                        origins.into_iter().flatten().any(|origin| {
                            let name = origin.name().unwrap_or_default();
                            matches!(origin, Group::Own(_)) && within.iter().any(|one| one == name)
                        })
                    }
                    Card::Item(_) => false,
                };
                let mut found = found;
                found.retain(|(card, _)| !is_within(card));
                within.pop();
                found
            }
        };
        if query.sort() != Sort::Natural {
            self.sort(&mut found, query);
        }
        for (card, section) in found {
            // Two in it can have been given the same name.
            if !cards.iter().any(|(other, _)| other.is_same(&card)) {
                cards.push((card, section));
            }
        }
    }

    /// The card for something the user picked, if it is there and has something of the type
    /// `kind`.
    pub(super) fn card_of(&self, member: &Member, kind: Option<ContentKind>) -> Option<Card> {
        match member {
            Member::Item(item) => {
                let is_there = kind.is_none_or(|kind| kind == item.kind)
                    && self.library.get(item.id).is_some();
                is_there.then_some(Card::Item(item.id))
            }
            Member::Collection(group) => {
                let collection = self.catalog.get(&self.names.shown(group), kind)?;
                Some(Card::Collection(Box::new(collection.clone())))
            }
        }
    }

    /// `card` as it is shown, if it is still there.
    fn card_entry(&self, card: &Card) -> Option<ViewEntry> {
        let texts = self.texts();
        let id = match card {
            Card::Collection(collection) => return Some(collection_entry(collection, texts)),
            Card::Item(id) => *id,
        };
        let item = self.library.get(id)?;
        let reached = self.progress.of(id).unwrap_or_default();
        let subtitle = item.subtitle_in(&self.settings.preferences().time, texts);
        Some(ViewEntry {
            title: item.title.clone(),
            badge: match item.is_clip() {
                true => texts.captures.video,
                false => (texts.kind)(item.kind()),
            },
            subtitle: marked(subtitle, item.favorite),
            cover: item.metadata.cover.clone(),
            progress: reached.percent(),
            finished: reached.finished,
            is_collection: false,
            favorite: item.favorite,
            is_clip: item.is_clip(),
        })
    }

    /// What a card is sorted by.
    fn key<'a>(&'a self, card: &'a Card) -> Key<'a> {
        match card {
            Card::Collection(collection) => Key::of_collection(collection),
            Card::Item(id) => self.library.get(*id).map_or_else(Key::default, Key::of),
        }
    }

    /// Puts `cards` into the order of `query`, with the sections they are in then.
    fn sort(&self, cards: &mut [(Card, String)], query: &Query) {
        let sort = query.sort();
        cards.sort_by(|(a, _), (b, _)| self.key(a).compare(&self.key(b), sort));
        for (card, section) in cards {
            *section = self.key(card).section(sort);
        }
    }

    /// The collections on the tab for `kind`: everything there is, the favorites if there are
    /// any, the user's own, and those that were found.
    fn tab_collections(&self, kind: ContentKind) -> Vec<Collection> {
        let favorites = Some(self.marked(kind)).filter(|favorites| favorites.count > 0);
        let everything = self.catalog.everything(kind).cloned();
        let collections = everything.into_iter().chain(favorites);
        let collections = collections.chain(self.catalog.all(Some(kind)).cloned());
        collections
            .filter(|collection| self.is_on_tab(collection))
            .collect()
    }

    /// The favorites of a type, as a collection.
    fn marked(&self, kind: ContentKind) -> Collection {
        let query = Query::kind(Some(kind)).only_favorites(true);
        let texts = self.texts();
        let favorites = self.favorites_in(&query);
        let items = query.run(&self.library);
        let called = (texts.favorites.into(), texts.collection);
        Collection::of(query, &favorites, &items, called)
    }

    /// The marked collections that `query` lists beside items: only if it is for favorites
    /// alone, without looking for a text or within one collection.
    fn favorites_in(&self, query: &Query) -> Vec<Collection> {
        let kind = query.content_kind();
        if !query.is_favorites() {
            return Vec::new();
        }
        let marked = self.catalog.all(kind).filter(|one| one.favorite);
        marked.cloned().collect()
    }

    /// Rebuilds the home tab, keeping focus on the same shelf and each shelf's on
    /// the same card.
    fn refresh_shelves(&mut self) {
        let mut shelves = Vec::new();
        let home = &self.shown_layout.home;
        for (index, shelf) in home.iter().enumerate() {
            // Two for what has become one collection are one.
            let mut above = home[..index].iter().filter(|above| !above.hidden);
            if shelf.hidden || above.any(|above| above.section == shelf.section) {
                continue;
            }
            let (title, cards) = self.section(&shelf.section);
            if cards.is_empty() {
                continue;
            }
            let old = self.shelves.iter().find(|old| old.index == index);
            let focused = old.map_or(0, |old| {
                let before = old.cards.get(old.focused);
                refocus(old.focused, cards.len(), |index| {
                    before.is_some_and(|before| cards[index].is_same(before))
                })
            });
            shelves.push(HomeShelf {
                index,
                title: shelf.title.clone().unwrap_or(title),
                entries: Rc::new(
                    cards
                        .iter()
                        .filter_map(|card| self.card_entry(card))
                        .collect(),
                ),
                square_covers: match &shelf.section {
                    Section::Groups(_) => cards.iter().all(|card| self.is_square(card)),
                    Section::Heard | Section::MostHeard => true,
                    _ => false,
                },
                cards,
                focused,
            });
        }
        let focused = self.shelves.get(self.shelf).map(|shelf| shelf.index);
        self.shelf = refocus(self.shelf, shelves.len(), |index| {
            Some(shelves[index].index) == focused
        });
        self.shelves = shelves;
    }

    fn card_for(&self, found: Found) -> Option<Card> {
        match found {
            Found::Item(id) => Some(Card::Item(id)),
            Found::Album(album) => {
                let album = self.catalog.get(&album, None)?;
                Some(Card::Collection(Box::new(album.clone())))
            }
        }
    }

    fn is_square(&self, card: &Card) -> bool {
        let kind = match card {
            Card::Collection(collection) => collection.kind,
            Card::Item(id) => self.library.get(*id).map(LibraryItem::kind),
        };
        matches!(kind, Some(ContentKind::Music | ContentKind::Photo))
    }

    /// The title and the cards of a section of the home tab.
    pub(super) fn section(&self, section: &Section) -> (String, Vec<Card>) {
        let texts = self.texts();
        let card = |collection: &Collection| Card::Collection(Box::new(collection.clone()));
        let of = match section {
            Section::Favorites => {
                let mut shown: Vec<Card> = Vec::new();
                for mark in self.favorites.as_slice() {
                    let card = self.card_of(mark, None);
                    // Once, even if several were given the same name.
                    let is_new = |card: &Card| !shown.iter().any(|other| other.is_same(card));
                    shown.extend(card.filter(is_new));
                }
                return (texts.favorites.into(), shown);
            }
            Section::Continue => {
                let found = self.progress.to_go_on_with(&self.library).into_iter();
                let cards = found.filter_map(|found| self.card_for(found));
                return (texts.go_on.into(), cards.collect());
            }
            Section::Heard => {
                let mut found = self.progress.recent_albums(&self.library);
                let mut shelves = self.shown_layout.home.iter().filter(|shelf| !shelf.hidden);
                if shelves.any(|shelf| shelf.section == Section::Continue) {
                    // The last one is on that shelf.
                    let there = self.progress.to_go_on_with(&self.library);
                    found.retain(|one| !there.contains(one));
                }
                let cards = found.into_iter().filter_map(|found| self.card_for(found));
                return (texts.heard.into(), cards.collect());
            }
            Section::MostHeard => {
                let tracks = self.progress.most_heard(&self.library).into_iter();
                return (texts.most_heard.into(), tracks.map(Card::Item).collect());
            }
            Section::Groups(of) => of,
        };
        // Everything of a sort, apart from what the user does not want here.
        if let Selector::All(sort) = *of
            && sort != GroupKind::Movies
        {
            let shown = self.catalog.of_sort(sort).filter(|collection| {
                let which = Which::of(&collection.query);
                which.is_some_and(|which| self.shown_layout.places_of(&which).home)
            });
            return ((texts.groups)(sort).into(), shown.map(card).collect());
        }
        // What is in one collection.
        let group = match of {
            Selector::One(group) => group,
            Selector::All(_) => &Group::Movies,
        };
        let Some(collection) = self.catalog.get(group, None) else {
            return (String::new(), Vec::new());
        };
        let cards = self.cards_of(&collection.query).into_iter();
        let cards = cards.map(|(card, _)| card);
        (collection.title.clone(), cards.collect())
    }

    /// The focused index in the grid showing.
    pub(super) fn focused(&self) -> usize {
        match &self.open {
            Some(open) => open.focused,
            None if self.on_shelves() => self.shelves.get(self.shelf).map_or(0, |s| s.focused),
            None => self.collection_focus,
        }
    }

    pub(super) fn set_focused(&mut self, index: usize) {
        let on_shelves = self.on_shelves();
        match &mut self.open {
            Some(open) => open.focused = index,
            None if on_shelves => {
                if let Some(shelf) = self.shelves.get_mut(self.shelf) {
                    shelf.focused = index;
                }
            }
            None => self.collection_focus = index,
        }
    }
}
