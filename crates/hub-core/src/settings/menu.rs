//! The menu of one item or collection: the same pages as the settings, about that.

use std::path::PathBuf;

use crate::app::Start;
use crate::edits::{Field, Layers, Target};
use crate::language::Texts;
use crate::library::{ContentKind, LibraryItem};
use crate::matches::Service;
use crate::music::Adding;
use crate::names::Names;
use crate::player::{Scope, scopes_of};
use crate::query::{Collection, Group, Overview};
use crate::view::ViewMenu;

use super::collections::Lists;
use super::details::Detail;
use super::matching::Matching;
use super::{Action, Input, Page, Row, SettingsPages, SettingsRequest, ViewControl, ViewIcon};

/// What a menu is about.
pub(crate) struct Subject {
    pub(super) title: String,
    /// The type of everything in it, if that is one.
    pub(super) kind: Option<ContentKind>,
    /// Whether it is a favorite.
    pub(crate) favorite: bool,
    /// What starting it is called, if it can be.
    pub(crate) start: Option<Start>,
    /// Where it was just added to the music that plays.
    pub(super) added: Option<Adding>,
    /// What its settings are for, and what else counts for that; the closest first.
    pub(super) scopes: Vec<Scope>,
    /// What they are for as well, if it is several collections that were given the same name.
    pub(super) twins: Vec<Scope>,
    /// What it is called when something is entered about it.
    pub(super) target: Target,
    /// What is known about it.
    pub(super) details: Vec<Detail>,
    /// The services that can have an entry for it.
    pub(super) matching: Vec<Matching>,
    /// What it has to do with the collections of the user.
    pub(crate) lists: Lists,
}

impl Subject {
    /// The `shown` item, which `layers` and `names` say how it came to be.
    pub(crate) fn item(shown: &LibraryItem, layers: &Layers, names: &Names) -> Self {
        let target = Target::Item(shown.id);
        let found = layers
            .scanned
            .get(shown.id)
            .map(|item| layers.as_found(item));
        let fields = Field::ALL.into_iter();
        let fields = fields.filter(|field| field.is_of(shown.kind()));
        let details = fields.map(|field| Detail {
            field,
            value: field.of(shown),
            found: found.as_ref().and_then(|item| field.of(item)),
            edited: layers.edits.get(&target, field).is_some(),
        });
        let services = Service::of_item(shown).iter();
        let matching = services.map(|&service| Matching {
            service,
            name: shown.title.clone(),
            chosen: layers.matches.get(&target, service).cloned(),
        });
        Self {
            matching: matching.collect(),
            title: shown.title.clone(),
            kind: Some(shown.kind()),
            favorite: shown.favorite,
            added: None,
            start: None,
            scopes: scopes_of(shown, names),
            twins: Vec::new(),
            details: details.collect(),
            target,
            lists: Lists::default(),
        }
    }

    /// The `collection` of a `group`, as it is shown and with what was `found` about it.
    pub(crate) fn group(
        group: &Group,
        collection: &Collection,
        found: &Overview,
        layers: &Layers,
        names: &Names,
        texts: &Texts,
    ) -> Self {
        let shown = &collection.overview;
        let origins = names.origins(group);
        let own = origins.iter().map(|origin| {
            let said = layers.title_in_files(origin).map(String::from);
            said.unwrap_or_else(|| Names::default().name(origin, texts))
        });
        let own = own.collect::<Vec<_>>().join(" / ");
        let title = names.name(group, texts);
        let target = Target::Groups(origins.clone());
        let value = |field, name: &str, overview: &Overview| {
            let path = |path: &Option<PathBuf>| Some(path.as_ref()?.display().to_string());
            match field {
                Field::Title => Some(name.into()),
                Field::Year => overview.years_shown(),
                Field::Publisher => overview.publisher.clone(),
                Field::Description => overview.description.clone(),
                Field::Cover => path(&overview.cover),
                Field::Background => path(&overview.background),
                _ => None,
            }
        };
        let fields = Field::ALL.into_iter();
        let details = fields
            .filter(|field| field.is_of_group(group.kind_of_group()))
            .map(|field| Detail {
                field,
                value: value(field, &title, shown),
                found: value(field, &own, found),
                edited: layers.edits.get(&target, field).is_some(),
            });
        let service = origins.first().and_then(Service::of_group);
        let matching = service.map(|(service, name)| Matching {
            service,
            name,
            chosen: layers.matches.get(&target, service).cloned(),
        });
        // What is in a list is played the same as anywhere else.
        let is_list = group.is_list();
        let mut twins = origins.into_iter().filter(|_| !is_list).map(Scope::Group);
        let own = twins.next().into_iter();
        let scopes = own.chain(collection.kind.filter(|_| !is_list).map(Scope::Kind));
        Self {
            matching: matching.into_iter().collect(),
            title: collection.title.clone(),
            kind: collection.kind,
            favorite: collection.favorite,
            added: None,
            start: None,
            scopes: scopes.collect(),
            twins: twins.collect(),
            details: details.collect(),
            target,
            lists: Lists::default(),
        }
    }
}

impl SettingsPages {
    /// Shows the menu of `subject`, if there is anything in it.
    pub(crate) fn open_menu(&mut self, subject: Subject) {
        self.reset();
        self.subject = Some(subject);
        if self.sections().is_empty() {
            self.subject = None;
        }
    }

    /// What the menu showing is about.
    pub(crate) fn menu_target(&self) -> Option<&Target> {
        Some(&self.subject.as_ref()?.target)
    }

    /// Goes on with the menu for `subject`, which is what it was about, with changes.
    pub(crate) fn update_menu(&mut self, mut subject: Subject) {
        let before = self.subject.as_ref();
        subject.added = before.and_then(|before| before.added);
        let has_anew = |subject: &Subject| subject.start.is_some_and(|start| start.anew.is_some());
        let had = before.is_some_and(has_anew);
        let has = has_anew(&subject);
        self.subject = Some(subject);
        // The second row comes and goes with how far the item is, which the third one says.
        if let Some((Page::Sections, focused @ 1..)) = self.pages.first_mut() {
            *focused = *focused + usize::from(has) - usize::from(had);
        }
        self.clamp();
    }

    /// What the menu showing is about, by name.
    pub(crate) fn menu(&self) -> Option<&str> {
        let bios = self.bios.as_ref().filter(|_| self.is_apart);
        let console = bios.and_then(|bios| bios.lacks.first());
        let capture = self.capture.as_ref();
        let subject = self.subject.as_ref();
        let fixed = self.fixed.as_ref();
        subject
            .map(|subject| subject.title.as_str())
            .or_else(|| fixed.map(|(title, _)| title.as_str()))
            .or_else(|| capture.map(|(title, _)| title.as_str()))
            .or_else(|| console.map(|lack| lack.system.label()))
            .or_else(|| {
                self.naming
                    .is_some()
                    .then_some(self.texts().collections.new)
            })
            .or_else(|| {
                self.is_first_start
                    .then_some(self.texts().settings.first_start)
            })
    }

    /// The same for the screen.
    pub(crate) fn view_menu(&self) -> Option<ViewMenu> {
        let title = self.menu()?.into();
        // What is typed about a field goes by the name of that, two pages below.
        let is_field = matches!(self.page(), Page::Text(Input::Detail(_)));
        let pages = self.pages_below_choices();
        let below = pages.iter().rev().nth(if is_field { 2 } else { 1 });
        let opened = below.and_then(|(page, row)| self.rows_of(page).into_iter().nth(*row));
        Some(ViewMenu {
            title,
            page: opened.map_or(String::new(), |row| row.shown.label),
            of_card: self.subject.is_some() || self.capture.is_some() || self.fixed.is_some(),
        })
    }

    /// Showing the photos that the menu is about one after the other.
    pub(super) fn slideshow_row(&self) -> Row {
        let label = self.texts().start.slideshow;
        Row::new(label, Action::Slideshow).icon(ViewIcon::Slideshow)
    }

    pub(super) fn menu_sections(&self, subject: &Subject) -> Vec<Row> {
        let texts = self.texts();
        let mut rows = Vec::new();
        if let Some(start) = subject.start {
            let play = Action::Start { anew: false };
            rows.push(Row::new(start.label, play).icon(ViewIcon::Play));
            if let Some(anew) = start.anew {
                let action = Action::Start { anew: true };
                rows.push(Row::new(anew, action).icon(ViewIcon::StartOver));
            }
            if let (Some((label, finished)), Target::Item(id)) = (start.mark, &subject.target) {
                let mark = Action::Request(SettingsRequest::MarkFinished(*id, finished));
                rows.push(Row::new(label, mark).icon(ViewIcon::Finished));
            }
        }
        if subject.kind == Some(ContentKind::Photo) {
            rows.push(self.slideshow_row());
        }
        if subject.kind == Some(ContentKind::Music) {
            let adding = [
                (texts.listening.next, Adding::Next, ViewIcon::PlayNext),
                (texts.listening.last, Adding::Last, ViewIcon::PlayLast),
            ];
            rows.extend(adding.map(|(label, place, icon)| {
                let row = Row::new(label, Action::Add(place)).icon(icon);
                match subject.added == Some(place) {
                    true => row.value(texts.listening.added),
                    false => row,
                }
            }));
        }
        let own = subject.lists.own.as_ref();
        if own.is_some_and(|own| !own.members.is_empty()) {
            let contents = Action::Open(Page::Contents);
            rows.push(Row::new(texts.collections.contents, contents).icon(ViewIcon::Contents));
        }
        // A game for the PC plays itself.
        let plays_itself = self.is_for_pc() && self.preferences.emulators.is_empty();
        let is_empty = plays_itself && !self.preferences.decorates;
        let has_player = !subject.scopes.is_empty() && !is_empty;
        let player = match subject.kind.filter(|_| has_player) {
            Some(ContentKind::Game) => Some(texts.player.player),
            Some(ContentKind::Comic) => Some(texts.reader.reader),
            Some(ContentKind::Music) => Some(texts.listening.player),
            Some(ContentKind::Video) => Some(texts.watching.player),
            Some(ContentKind::Photo) | None => None,
        };
        if let Some(player) = player {
            rows.push(Row::new(player, Action::Open(Page::Player)).icon(ViewIcon::Player));
        }
        if !subject.details.is_empty() {
            rows.push(
                Row::new(texts.details.details, Action::Open(Page::Details))
                    .icon(ViewIcon::Details),
            );
        }
        if self.matching().next().is_some() {
            rows.push(
                Row::new(texts.matching.matches, Action::Open(Page::Matches))
                    .icon(ViewIcon::Matches),
            );
        }
        let is_favorite = ViewControl::Switch(subject.favorite);
        rows.push(
            Row::new(texts.favorite, Action::Favorite)
                .control(is_favorite)
                .icon(ViewIcon::Favorite),
        );
        let choose = Action::Open(Page::Collections);
        rows.push(Row::new(texts.collections.add, choose).icon(ViewIcon::Collection));
        match &subject.target {
            Target::Item(id) => {
                let hide = Action::Request(SettingsRequest::Hide(*id));
                rows.push(Row::new(texts.settings.hide, hide).icon(ViewIcon::Hide));
            }
            Target::Groups(groups) => rows.extend(self.place_rows(groups)),
        }
        rows.extend(self.out_of_collection(&subject.lists, &subject.target));
        if own.is_some() {
            let delete = Action::Open(Page::DeleteCollection);
            rows.push(Row::new(texts.collections.delete, delete).icon(ViewIcon::Delete));
        }
        rows
    }
}
