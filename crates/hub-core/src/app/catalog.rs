//! The collections there are. They are made anew when anything in the library changes, and not
//! while the user only moves about.

use std::collections::{BTreeMap, BTreeSet};

use crate::collections::{Contents, flatten, in_files};
use crate::layout::Which;
use crate::library::{ContentKind, LibraryItem};
use crate::query::{Collection, Group, GroupKind, Query, compare_text};

use super::AppState;

/// All of them, with what the user entered about them.
#[derive(Default)]
pub(super) struct Catalog {
    /// For each type everything there is, if there is anything, and then what the scanners found.
    found: [Vec<Collection>; ContentKind::ALL.len()],
    /// Where among them each one is.
    places: BTreeMap<Group, (usize, usize)>,
    /// The user's own, by title.
    own: Vec<Parts>,
}

/// A collection of the user.
struct Parts {
    /// All of it.
    all: Collection,
    /// What of it is of each type, where there is something to show.
    of_kind: [Option<Collection>; ContentKind::ALL.len()],
}

impl Catalog {
    /// Marks exactly the collections in `marks`.
    fn mark(&mut self, marks: &BTreeSet<Group>) {
        let own = self.own.iter_mut().flat_map(|parts| {
            let of_kind = parts.of_kind.iter_mut().flatten();
            std::iter::once(&mut parts.all).chain(of_kind)
        });
        for collection in self.found.iter_mut().flatten().chain(own) {
            let group = collection.query.group_filter();
            collection.favorite = group.is_some_and(|group| marks.contains(group));
        }
    }

    /// The user's own: all of each, or the part of a type.
    fn own(&self, kind: Option<ContentKind>) -> impl Iterator<Item = &Collection> {
        self.own.iter().filter_map(move |parts| match kind {
            Some(kind) => parts.of_kind[kind as usize].as_ref(),
            None => Some(&parts.all),
        })
    }

    /// The collection for `group`, or the part of it that is of the type `kind`.
    pub(super) fn get(&self, group: &Group, kind: Option<ContentKind>) -> Option<&Collection> {
        if matches!(group, Group::Own(_)) {
            return self
                .own(kind)
                .find(|own| own.query.group_filter() == Some(group));
        }
        let (of, place) = self.places.get(group)?;
        let is_of_kind = kind.is_none_or(|kind| kind as usize == *of);
        is_of_kind.then(|| &self.found[*of][*place])
    }

    /// Those of a type, or all: the user's, and then what was found. Everything there is is not
    /// one of them.
    pub(super) fn all(&self, kind: Option<ContentKind>) -> impl Iterator<Item = &Collection> {
        let kinds = ContentKind::ALL.into_iter();
        let kinds = kinds.filter(move |of| kind.is_none_or(|kind| kind == *of));
        let found = kinds.flat_map(|kind| self.found[kind as usize].iter().skip(1));
        self.own(kind).chain(found)
    }

    /// Those of a sort.
    pub(super) fn of_sort(&self, sort: GroupKind) -> impl Iterator<Item = &Collection> {
        self.all(sort.content_kind()).filter(move |collection| {
            let group = collection.query.group_filter();
            group.is_some_and(|group| group.kind_of_group() == sort)
        })
    }

    /// Everything of a type, if there is anything.
    pub(super) fn everything(&self, kind: ContentKind) -> Option<&Collection> {
        self.found[kind as usize].first()
    }
}

impl AppState {
    /// Notes what the user marked. What was found stays as it is, and so do the user's own
    /// if no filter goes by that.
    pub(super) fn follow_marks(&mut self) {
        self.library.mark(&self.favorites.ids());
        if self.has_filter(Query::is_only_favorites) {
            self.catalogue_own();
        }
        let marks = self.marks();
        self.catalog.mark(&marks);
        self.refresh();
    }

    /// Notes how far the user is with the items, in the same way.
    pub(super) fn follow_statuses(&mut self) {
        self.library.follow(&self.progress);
        if self.has_filter(|query| query.conditions().status.is_some()) {
            self.catalogue_own();
            let marks = self.marks();
            self.catalog.mark(&marks);
        }
        self.refresh();
    }

    fn has_filter(&self, is_one: impl Fn(&Query) -> bool) -> bool {
        let mut own = self.layers.own.as_slice().iter();
        own.any(|own| matches!(&own.contents, Contents::Filter(query) if is_one(query)))
    }

    /// The collections among the favorites, by what they are called.
    fn marks(&self) -> BTreeSet<Group> {
        let marks = self.favorites.groups();
        marks.map(|group| self.names.shown(group)).collect()
    }

    /// Notes what the user marked and collected in the library, and makes the catalog of it.
    pub(super) fn catalogue(&mut self) {
        let texts = self.texts();
        self.library.mark(&self.favorites.ids());
        self.library.follow(&self.progress);
        self.catalogue_own();

        let found = ContentKind::ALL.map(|kind| {
            let layers = &self.layers;
            layers.collections(&self.library, &self.names, kind, texts)
        });
        let mut places = BTreeMap::new();
        for (kind, found) in found.iter().enumerate() {
            for (place, collection) in found.iter().enumerate() {
                if let Some(group) = collection.query.group_filter() {
                    places.insert(group.clone(), (kind, place));
                }
            }
        }
        self.catalog.found = found;
        self.catalog.places = places;
        let marks = self.marks();
        self.catalog.mark(&marks);
    }

    /// Notes in the library what is in which list, and makes the user's own collections of it.
    fn catalogue_own(&mut self) {
        self.library.clear_lists();
        let files = in_files(self.layers.scanned.playlists(), &self.library, &self.names);
        self.library.place(&files);
        let marks: Vec<_> = self.favorites.groups().cloned().collect();
        let own = flatten(&self.layers.own, &self.library, &self.names, &marks);
        self.library.place(&own);
        let mut own: Vec<_> = own
            .into_iter()
            .map(|(group, items)| {
                let mut parts = self.parts(&group, &items);
                let all = std::slice::from_mut(&mut parts.all);
                let of_kind = parts.of_kind.iter_mut().map(Option::as_mut_slice);
                for collections in [all].into_iter().chain(of_kind) {
                    self.layers.dress(collections, &self.names);
                }
                parts
            })
            .collect();
        own.sort_by(|a, b| compare_text(&a.all.title, &b.all.title));
        self.catalog.own = own;
    }

    /// The collection of the user that is called `group` and has these items, by their places.
    fn parts(&self, group: &Group, items: &[usize]) -> Parts {
        let texts = self.texts();
        let items: Vec<_> = items.iter().map(|at| &self.library.items()[*at]).collect();
        let of = |kind| Query::group(group.clone()).within(kind, Some(group.clone()));
        let title = group.title(texts);
        let label = |kind| match kind {
            Some(ContentKind::Music) => (texts.group)(GroupKind::Playlist),
            _ => (texts.group)(GroupKind::Own),
        };
        let mut all = Collection::of(of(None), &[], &items, (title.clone(), ""));
        all.label = label(all.kind);
        // A filter that finds nothing is still there, to be changed.
        let mut filters = self.names.origins(group).into_iter().filter_map(|origin| {
            match &self.layers.own.get(origin.name()?)?.contents {
                Contents::Filter(query) => Some(query.content_kind()),
                Contents::Picked(_) => None,
            }
        });
        let filter = filters.rfind(|_| items.is_empty());
        let of_kind = ContentKind::ALL.map(|kind| {
            let items = items.iter().copied().filter(|item| item.kind() == kind);
            let items: Vec<_> = items.collect();
            let finds_none = filter.is_some_and(|of| of.is_none_or(|of| of == kind));
            (!items.is_empty() || finds_none).then(|| {
                let of = of(Some(kind));
                Collection::of(of, &[], &items, (title.clone(), all.label))
            })
        });
        Parts { all, of_kind }
    }

    /// The collections on the tab for photos, and what they are called there.
    pub(super) fn collections_of_photos(&self) -> Vec<(String, Which)> {
        let kind = ContentKind::Photo;
        let Some(all) = self.catalog.everything(kind) else {
            return Vec::new();
        };
        let favorites = self.texts().favorites.to_string();
        let fixed = [
            (all.title.clone(), Which::All(kind)),
            (favorites, Which::Favorites(kind)),
        ];
        let others = self.catalog.all(Some(kind));
        let others = others.filter(|collection| self.is_on_tab(collection));
        let others = others.filter_map(|collection| {
            // As it is kept, whatever it is called by then.
            let origins = self.names.origins(collection.query.group_filter()?);
            let group = origins.into_iter().next()?;
            Some((collection.title.clone(), Which::One(group)))
        });
        fixed.into_iter().chain(others).collect()
    }

    /// The photos to show while nobody uses Hub. Those of collections that the user took off
    /// the tab are not among them, whatever was chosen before. Neither are videos, which make sound.
    pub fn idle_photos(&self) -> Vec<&LibraryItem> {
        let of = &self.preferences().idle.photos;
        let query = match of {
            Which::One(group) => Some(Query::group(self.names.shown(group))),
            _ => of.photos(),
        };
        let mut photos = query.map_or_else(Vec::new, |query| query.run(&self.library));
        photos.retain(|item| {
            let is_shown = |group| self.shown_layout.places_of(&Which::One(group)).tab;
            item.kind() == ContentKind::Photo
                && !item.is_clip()
                && Group::of(item).into_iter().all(is_shown)
        });
        photos
    }

    /// Whether the card of `collection` is on the tab of its type.
    pub(super) fn is_on_tab(&self, collection: &Collection) -> bool {
        let which = Which::of(&collection.query);
        which.is_none_or(|which| self.shown_layout.places_of(&which).tab)
    }
}
