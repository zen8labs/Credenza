//! The collections of the user in a menu: adding what it is about to one, changing one, and
//! where the cards of any collection are (ADR-0066).

use crate::collections::CollectionChange;
use crate::edits::Target;
use crate::layout::{Layout, Places, Which};
use crate::query::{Group, GroupKind, Query};
use crate::typing::Typing;

use super::{
    Action, Input, Page, Row, SettingsPages, SettingsRequest, Step, ViewControl, ViewIcon,
};

/// What the menu showing has to do with the user's collections.
#[derive(Default)]
pub(crate) struct Lists {
    /// Those it can be added to.
    pub(crate) others: Vec<Choice>,
    /// What all that the user made are called, but for the one it is.
    pub(crate) taken: Vec<String>,
    /// The one it is, if it is one of them.
    pub(crate) own: Option<OwnList>,
    /// The one it was opened from, if it was picked for that.
    pub(crate) within: Option<String>,
}

/// A collection to add something to.
pub(crate) struct Choice {
    /// The name it was made with.
    pub(crate) name: String,
    /// What it is called.
    pub(crate) title: String,
    /// Whether it is in it already.
    pub(crate) has_it: bool,
}

/// A collection of the user that a menu is about.
pub(crate) struct OwnList {
    /// The name it was made with.
    pub(crate) name: String,
    /// What was picked for it, by its place there and what it is called; none for a filter.
    pub(crate) members: Vec<(usize, String)>,
}

/// A filter that is to be kept as a collection, when it has a name.
pub(super) struct Naming {
    query: Query,
    /// What the other collections of the user are called.
    taken: Vec<String>,
}

/// Where a collection is on the home tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum OnHome {
    Off,
    /// Among the others of its sort.
    Card,
    /// What is in it has a shelf.
    Shelf,
}

fn request(change: CollectionChange) -> SettingsRequest {
    SettingsRequest::Collection(change)
}

impl SettingsPages {
    fn lists(&self) -> Option<&Lists> {
        Some(&self.subject.as_ref()?.lists)
    }

    /// The collections to add to, after making a new one.
    pub(super) fn collection_rows(&self) -> Vec<Row> {
        let texts = &self.texts().collections;
        let (Some(lists), Some(target)) = (self.lists(), self.menu_target()) else {
            return Vec::new();
        };
        let new = Action::Open(Page::Text(Input::Collection));
        let new = Row::new(texts.new, new);
        let others = lists.others.iter().map(|choice| {
            if choice.has_it {
                return Row::new(&choice.title, Action::Nothing).value(texts.added);
            }
            let change = CollectionChange::Add(choice.name.clone(), target.clone());
            Row::new(&choice.title, Action::Request(request(change)))
        });
        std::iter::once(new).chain(others).collect()
    }

    /// Adds what the menu is about to the collection called `title`, which is made if there is
    /// none.
    pub(super) fn add_to_new(&self, title: &str) -> Option<SettingsRequest> {
        let lists = self.lists()?;
        let target = self.menu_target()?.clone();
        let mut others = lists.others.iter();
        if let Some(choice) = others.find(|choice| choice.title == title) {
            return Some(request(CollectionChange::Add(choice.name.clone(), target)));
        }
        Some(request(CollectionChange::New(title.into(), target)))
    }

    /// Asks what to call the collection that `query` is to be kept as, which can be `name`, but
    /// none that is `taken`. There is nothing else to see, as in a menu of its own.
    pub(crate) fn ask_name(&mut self, name: &str, query: Query, taken: Vec<String>) {
        self.reset();
        self.is_apart = true;
        self.typing = Typing::new(name);
        self.naming = Some(Naming { query, taken });
        self.pages.push((Page::Text(Input::Filter), 0));
    }

    /// Keeps the filter by the name `text`. Without one it is not kept.
    pub(super) fn name_filter(
        &self,
        text: Option<&str>,
    ) -> Result<Option<SettingsRequest>, &'static str> {
        let (Some(naming), Some(name)) = (&self.naming, text) else {
            return Ok(None);
        };
        if naming.taken.iter().any(|taken| taken == name) {
            return Err(self.texts().collections.taken);
        }
        let save = CollectionChange::Save(name.into(), naming.query.clone());
        Ok(Some(request(save)))
    }

    /// Whether the menu is about a collection of the user, and there is another called `title`.
    pub(super) fn is_taken(&self, title: &str) -> bool {
        let lists = self.lists().filter(|lists| lists.own.is_some());
        lists.is_some_and(|lists| lists.taken.iter().any(|other| other == title))
    }

    /// What was picked for the collection, which left and right move.
    pub(super) fn order_rows(&self) -> Vec<Row> {
        let Some(own) = self.lists().and_then(|lists| lists.own.as_ref()) else {
            return Vec::new();
        };
        let rows = own.members.iter().enumerate();
        let rows = rows.map(|(index, (place, title))| {
            let swap = |other: usize| {
                let (with, _) = own.members.get(other)?;
                Some(Step {
                    request: request(CollectionChange::Swap(own.name.clone(), *place, *with)),
                    focus: other,
                })
            };
            Row {
                left: index.checked_sub(1).and_then(swap),
                right: swap(index + 1),
                ..Row::new(title, Action::Nothing)
            }
        });
        rows.collect()
    }

    /// Whether to delete the collection. What does no harm comes first.
    pub(super) fn delete_collection(&self) -> Vec<Row> {
        let texts = &self.texts().collections;
        let Some(own) = self.lists().and_then(|lists| lists.own.as_ref()) else {
            return Vec::new();
        };
        let delete = Action::Request(request(CollectionChange::Delete(own.name.clone())));
        vec![
            Row::new(texts.keep, Action::Leave),
            Row::new(texts.delete, delete).icon(ViewIcon::Delete),
        ]
    }

    /// Taking what the menu is about out of the collection it was opened from.
    pub(super) fn out_of_collection(&self, lists: &Lists, target: &Target) -> Option<Row> {
        let remove = CollectionChange::Remove(lists.within.clone()?, target.clone());
        let remove = Action::Request(request(remove));
        Some(Row::new(self.texts().collections.remove, remove).icon(ViewIcon::Remove))
    }

    /// Shows the menu of `which`, which is always there and called `title`.
    pub(crate) fn open_fixed_menu(&mut self, title: String, which: Which) {
        self.reset();
        self.fixed = Some((title, which));
    }

    /// The collection that is always there which the open menu is about.
    pub(crate) fn menu_fixed(&self) -> Option<&Which> {
        Some(&self.fixed.as_ref()?.1)
    }

    /// The menu of a collection that is always there.
    pub(super) fn fixed_sections(&self, which: &Which) -> Vec<Row> {
        let slideshow = which.photos().map(|_| self.slideshow_row());
        let tab = self.tab_row(std::slice::from_ref(which));
        slideshow.into_iter().chain([tab]).collect()
    }

    /// Where the card of the collection is that `groups` are by themselves.
    pub(super) fn place_rows(&self, groups: &[Group]) -> [Row; 2] {
        let all: Vec<_> = groups.iter().cloned().map(Which::One).collect();
        let texts = &self.texts().collections;
        let (now, choices) = self.on_home(groups);
        let home = self.choice(
            texts.on_home,
            &choices,
            now,
            |place| {
                let name = match place {
                    OnHome::Off => texts.off,
                    OnHome::Card => texts.card,
                    OnHome::Shelf => texts.shelf,
                };
                name.into()
            },
            |place| self.arrange(|layout| put_on_home(layout, groups, place)),
        );
        [self.tab_row(&all), home.icon(ViewIcon::Home)]
    }

    /// Whether the card of `all`, which are one, is on the tab.
    fn tab_row(&self, all: &[Which]) -> Row {
        let layout = &self.preferences.layout;
        let is_on = all.first().is_none_or(|one| layout.places_of(one).tab);
        let toggle = self.arrange(|layout| put_on_tab(layout, all, !is_on));
        let texts = &self.texts().collections;
        let row = Row::new(texts.in_tab, Action::Request(toggle));
        row.control(ViewControl::Switch(is_on)).icon(ViewIcon::Tab)
    }

    /// Where the collection that `groups` are by themselves is on the home tab, and where it can
    /// be.
    fn on_home(&self, groups: &[Group]) -> (OnHome, Vec<OnHome>) {
        let layout = &self.preferences.layout;
        let sort = groups.first().map(Group::kind_of_group);
        let has_sort = sort.is_some_and(|sort| layout.has_shelf_for(sort));
        // The shelf of all movies has no cards of collections.
        let can_be_card =
            sort == Some(GroupKind::Own) || (has_sort && sort != Some(GroupKind::Movies));
        let is_card = |group: &Group| layout.places_of(&Which::One(group.clone())).home;
        let now = if groups.iter().any(|group| layout.has_shelf(group)) {
            OnHome::Shelf
        } else if can_be_card && has_sort && groups.first().is_some_and(is_card) {
            OnHome::Card
        } else {
            OnHome::Off
        };
        let all = [OnHome::Off, OnHome::Card, OnHome::Shelf].into_iter();
        let all = all.filter(|place| can_be_card || *place != OnHome::Card);
        (now, all.collect())
    }

    /// The collections that the user has put nowhere: what they are called, and what they are by
    /// themselves.
    fn hidden(&self) -> Vec<(String, Vec<Which>)> {
        let texts = self.texts();
        let layout = &self.preferences.layout;
        let mut hidden: Vec<(String, Vec<Which>)> = Vec::new();
        for (which, _) in layout.places.iter().filter(|(_, places)| !places.tab) {
            let one = match which {
                Which::All(kind) => ((texts.all_of)(*kind), vec![which.clone()]),
                Which::Favorites(kind) => {
                    let title = format!("{} · {}", (texts.kinds)(*kind), texts.favorites);
                    (title, vec![which.clone()])
                }
                Which::One(group) => {
                    let shown = self.names.shown(group);
                    let origins = self.names.origins(&shown);
                    if self.on_home(&origins).0 != OnHome::Off {
                        continue;
                    }
                    let all = origins.into_iter().map(Which::One);
                    (self.names.title(&shown, texts), all.collect())
                }
            };
            if !hidden.contains(&one) {
                hidden.push(one);
            }
        }
        hidden.sort_by(|(a, _), (b, _)| a.cmp(b));
        hidden
    }

    /// How many there are of them.
    pub(super) fn hidden_collections(&self) -> usize {
        self.hidden().len()
    }

    /// The same, to be shown on their tabs again.
    pub(super) fn hidden_collection_rows(&self) -> Vec<Row> {
        let show = self.texts().settings.show_again;
        let rows = self.hidden().into_iter().map(|(title, all)| {
            let request = self.arrange(|layout| put_on_tab(layout, &all, true));
            Row::new(title, Action::Request(request)).value(show)
        });
        rows.collect()
    }
}

fn put_on_tab(layout: &mut Layout, all: &[Which], tab: bool) {
    for which in all {
        let places = layout.places_of(which);
        layout.set_places(which.clone(), Places { tab, ..places });
    }
}

fn put_on_home(layout: &mut Layout, groups: &[Group], to: OnHome) {
    let sort = groups.first().map(Group::kind_of_group);
    for group in groups {
        if layout.has_shelf(group) {
            layout.toggle_shelf(group);
        }
        // Without a shelf for its sort, whether it is on that makes no difference.
        let counts = sort.is_some_and(|sort| layout.has_shelf_for(sort)) || to == OnHome::Card;
        if counts && *group != Group::Movies {
            let which = Which::One(group.clone());
            let places = layout.places_of(&which);
            let home = to == OnHome::Card;
            layout.set_places(which, Places { home, ..places });
        }
    }
    match (to, groups.first(), sort) {
        (OnHome::Shelf, Some(group), _) => layout.toggle_shelf(group),
        (OnHome::Card, _, Some(sort)) if !layout.has_shelf_for(sort) => layout.show_shelf_for(sort),
        _ => {}
    }
}
