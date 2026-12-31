//! The filter panel, which edits the query behind the open list.

use hub_traits::NavInput;

use crate::collections::{CollectionChange, Contents};
use crate::conditions::{Choices, Conditions};
use crate::layout::Views;
use crate::library::ContentKind;
use crate::query::{Group, Query, Sort};
use crate::settings::{SettingsRequest, around};
use crate::view::{ViewPanel, ViewPanelRow, Zone};

use super::{AppState, Editing, Effect, OpenList};

/// A row of the filter panel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelRow {
    Kind,
    Group,
    Genre,
    Year,
    Players,
    Rating,
    Status,
    Favorites,
    /// Whole works, or single items.
    Show,
    Sort,
    Layout,
    /// Keeps what was changed about the collection.
    Change,
    /// Keeps it as a new one.
    Save,
}

/// With more values than this, one is chosen from a list instead of stepping through them.
const FEW: usize = 2;

/// What a row can be set to: how it is called, and the query it makes.
type Values = Vec<(String, Query)>;

/// The value after (or before) `current` in `values`, wrapping. A `current`
/// that is not listed — a saved group no longer in the library — steps to the
/// first value.
pub(super) fn step<T: Clone + PartialEq>(values: &[T], current: &T, forward: bool) -> T {
    let len = values.len();
    match values.iter().position(|value| value == current) {
        Some(index) if forward => values[(index + 1) % len].clone(),
        Some(index) => values[(index + len - 1) % len].clone(),
        None => values.first().unwrap_or(current).clone(),
    }
}

impl AppState {
    pub(super) fn handle_panel(&mut self, input: NavInput) -> Option<Effect> {
        if let Some(choice) = self.panel_choice {
            self.handle_choice(input, choice);
            return None;
        }
        let row = self.focused_panel_row();
        match input {
            NavInput::Up => self.panel_row = self.panel_row.saturating_sub(1),
            NavInput::Down => self.panel_row = (self.panel_row + 1).min(self.last_panel_row()),
            NavInput::Left if row == PanelRow::Layout => return self.step_layout(false),
            NavInput::Right | NavInput::Confirm if row == PanelRow::Layout => {
                return self.step_layout(true);
            }
            NavInput::Confirm if row == PanelRow::Change => return self.save_changes(),
            NavInput::Confirm if row == PanelRow::Save => self.ask_name(),
            NavInput::Left => self.step_filter(row, false),
            NavInput::Right => self.step_filter(row, true),
            NavInput::Confirm => {
                let values = self.values(row);
                if values.len() > FEW {
                    let query = self.open.as_ref().map(|open| &open.query);
                    let mut all = values.iter();
                    let now = all.position(|(_, value)| Some(value) == query);
                    self.panel_choice = Some(now.unwrap_or(0));
                } else {
                    self.step_filter(row, true);
                }
            }
            NavInput::Back => self.close_panel(),
            _ => {}
        }
        None
    }

    /// Moves through the values of the focused row, and takes one.
    fn handle_choice(&mut self, input: NavInput, choice: usize) {
        let row = self.focused_panel_row();
        let mut values = self.values(row);
        let last = values.len().saturating_sub(1);
        match input {
            NavInput::Up => self.panel_choice = Some(choice.saturating_sub(1)),
            NavInput::Down => self.panel_choice = Some((choice + 1).min(last)),
            NavInput::Confirm => {
                self.panel_choice = None;
                if choice <= last && !values.is_empty() {
                    self.change_filter(row, values.swap_remove(choice).1);
                }
            }
            NavInput::Back => self.panel_choice = None,
            _ => {}
        }
    }

    /// Opens the filter panel over an item list, or closes it. From a grid of
    /// collections it first opens the list being filtered: everything in the
    /// tab, as whole works. The settings and the captures have nothing to filter.
    pub(super) fn toggle_panel(&mut self) {
        if self.on_settings() || self.on_captures() {
            return;
        }
        if self.zone == Zone::Panel {
            self.close_panel();
            return;
        }
        if self.open.is_none() {
            let kind = self.tab_kind();
            let has_works = kind != Some(ContentKind::Game);
            self.open_query(Query::kind(kind).in_works(has_works));
        }
        if let Some((name, query)) = self.open_filter()
            && let Some(open) = &mut self.open
        {
            let whole = std::mem::replace(&mut open.query, query);
            open.editing = Some(Editing { name, whole });
            self.refresh_list();
        }
        self.panel_row = 0;
        self.panel_choice = None;
        self.zone = Zone::Panel;
    }

    /// The filter of the user that is open, if one is: the name it was made with, and its query.
    fn open_filter(&self) -> Option<(String, Query)> {
        let open = self.open.as_ref().filter(|open| open.editing.is_none())?;
        let query = Some(&open.query).filter(|query| query.is_whole())?;
        let origins = self.names.origins(query.group_filter()?);
        // Several that were given the same name cannot be changed as one.
        let [Group::Own(name)] = &origins[..] else {
            return None;
        };
        match &self.layers.own.get(name)?.contents {
            Contents::Filter(query) => Some((name.clone(), self.names.query(query))),
            Contents::Picked(_) => None,
        }
    }

    /// Goes back to the list. What was changed about a filter stays to be seen.
    pub(super) fn close_panel(&mut self) {
        self.zone = Zone::Grid;
        self.panel_choice = None;
        if !self.is_changed()
            && let Some(open) = &mut self.open
            && let Some(editing) = open.editing.take()
        {
            open.query = editing.whole;
            self.refresh_list();
        }
    }

    /// Whether anything about the filter being changed is not as it is kept.
    fn is_changed(&self) -> bool {
        let Some(open) = &self.open else { return false };
        let editing = open.editing.as_ref();
        let own = editing.and_then(|editing| self.layers.own.get(&editing.name));
        own.is_some_and(|own| own.contents != Contents::Filter(self.names.origin(&open.query)))
    }

    /// Steps `row` to its next or previous value, wrapping.
    fn step_filter(&mut self, row: PanelRow, forward: bool) {
        let Some(open) = &self.open else { return };
        let queries: Vec<_> = self
            .values(row)
            .into_iter()
            .map(|(_, query)| query)
            .collect();
        if !queries.is_empty() {
            let query = step(&queries, &open.query, forward);
            self.change_filter(row, query);
        }
    }

    /// Lists `query`, with focus still on `row`, although there can be others now.
    fn change_filter(&mut self, row: PanelRow, query: Query) {
        self.open_query(query);
        let mut rows = self.panel_rows().into_iter();
        self.panel_row = rows.position(|other| other == row).unwrap_or(0);
    }

    /// What `row` can be set to, in order. Nothing for one that is not a filter.
    fn values(&self, row: PanelRow) -> Values {
        let Some(open) = &self.open else {
            return Values::new();
        };
        let texts = self.texts();
        let query = &open.query;
        let (kind, conditions) = (query.content_kind(), query.conditions());
        let any = || texts.filter.any.to_string();
        // Those of one condition: none, and each there is something for.
        fn all<T: Clone>(
            query: &Query,
            any: String,
            choices: &[T],
            name: impl Fn(&T) -> String,
            set: impl Fn(&mut Conditions, Option<T>),
        ) -> Values {
            let with = |value| {
                let mut conditions = query.conditions().clone();
                set(&mut conditions, value);
                query.clone().having(conditions)
            };
            let choices = choices.iter();
            let choices = choices.map(|choice| (name(choice), with(Some(choice.clone()))));
            std::iter::once((any, with(None))).chain(choices).collect()
        }
        match row {
            PanelRow::Kind => {
                let kinds = std::iter::once(None).chain(ContentKind::ALL.map(Some));
                let kinds = kinds.map(|to| {
                    let name = to.map_or(texts.everything, texts.kinds);
                    // A group belongs to one type, so changing the type drops it.
                    let query = match to == kind {
                        true => query.clone(),
                        false => query.clone().within(to, None),
                    };
                    (name.into(), query)
                });
                kinds.collect()
            }
            PanelRow::Group => {
                let within = |group| query.clone().within(kind, group);
                let of_list = open.editing.as_ref().map(|editing| editing.name.as_str());
                let groups = self.catalog.all(kind).filter_map(|collection| {
                    let group = collection.query.group_filter()?;
                    // A filter cannot be for what has it.
                    let mut origins = self.names.origins(group).into_iter();
                    let can_be = of_list.is_none_or(|name| {
                        origins.all(|origin| self.layers.own.can_be_in(&origin, name))
                    });
                    can_be.then(|| (self.group_name(group), within(Some(group.clone()))))
                });
                std::iter::once((any(), within(None)))
                    .chain(groups)
                    .collect()
            }
            PanelRow::Genre => all(
                query,
                any(),
                &self.choices(open).genres,
                |genre| genre.name().into(),
                |conditions, genre| conditions.genre = genre,
            ),
            PanelRow::Year => all(
                query,
                any(),
                &self.choices(open).decades,
                |first| (texts.filter.decade)(*first),
                |conditions, decade| conditions.decade = decade,
            ),
            PanelRow::Players => all(
                query,
                any(),
                &self.choices(open).players,
                |least| (texts.filter.at_least_players)(*least),
                |conditions, players| conditions.players = players,
            ),
            PanelRow::Rating => all(
                query,
                any(),
                &self.choices(open).ratings,
                |least| (texts.filter.at_least_rating)(*least),
                |conditions, rating| conditions.rating = rating,
            ),
            PanelRow::Status => {
                let mut statuses = self.choices(open).statuses.clone();
                // The one that is set is among them, though nothing may be like it any more.
                statuses.extend(conditions.status);
                statuses.sort();
                statuses.dedup();
                all(
                    query,
                    any(),
                    &statuses,
                    |status| (texts.filter.is_status)(kind, *status).into(),
                    |conditions, status| conditions.status = status,
                )
            }
            PanelRow::Favorites => [(any(), false), (texts.filter.only.into(), true)]
                .map(|(name, only)| (name, query.clone().only_favorites(only)))
                .into(),
            PanelRow::Show => {
                let works = (texts.filter.works)(kind);
                [(works, true), (texts.filter.items, false)]
                    .map(|(name, works)| (name.into(), query.clone().in_works(works)))
                    .into()
            }
            PanelRow::Sort => {
                // Nobody rates photos.
                let is_rated = kind != Some(ContentKind::Photo);
                let sorts = Sort::ALL.into_iter();
                let sorts = sorts.filter(|sort| is_rated || *sort != Sort::RatingDesc);
                let sorts =
                    sorts.map(|sort| ((texts.sort)(sort).into(), query.clone().sorted(sort)));
                sorts.collect()
            }
            PanelRow::Layout | PanelRow::Change | PanelRow::Save => Values::new(),
        }
    }

    /// What there is to choose from in what `open` is for, whatever its other conditions.
    fn choices<'a>(&self, open: &'a OpenList) -> &'a Choices {
        open.choices.get_or_init(|| {
            let query = &open.query;
            let (kind, group) = (query.content_kind(), query.group_filter());
            let items = self.library.items().iter();
            let items = items.filter(|item| {
                kind.is_none_or(|kind| kind == item.kind())
                    && group.is_none_or(|group| group.has(item))
            });
            Choices::among(items, query.finds_works())
        })
    }

    /// Asks for the next or previous layout for the open collection, or for lists that
    /// are not of one.
    fn step_layout(&mut self, forward: bool) -> Option<Effect> {
        let query = self.open.as_ref()?.whole();
        let (previous, next) = around(&self.item_views().allowed, self.view_type());
        let view = if forward { next } else { previous };
        let mut layout = self.layout.clone();
        match query.group_filter() {
            Some(group) => {
                for origin in self.names.origins(group) {
                    layout.set_query(&Query::group(origin), view);
                }
            }
            None => layout.set_query(query, view),
        }
        Some(Effect::Settings(SettingsRequest::Layout(layout)))
    }

    /// Asks for what was changed about the open filter to be kept.
    fn save_changes(&mut self) -> Option<Effect> {
        let open = self.open.as_ref()?;
        let query = self.names.origin(&open.query);
        let change = CollectionChange::Filter(open.editing.as_ref()?.name.clone(), query);
        self.zone = Zone::Grid;
        Some(Effect::Settings(SettingsRequest::Collection(change)))
    }

    /// Asks what to call the collection that the open list is to be kept as.
    fn ask_name(&mut self) {
        let Some(open) = &self.open else { return };
        let name = self
            .layers
            .own
            .free_name(&open.query.name(&self.names, self.texts()), &self.names);
        let query = self.names.origin(&open.query);
        let taken = self.layers.own.as_slice().iter();
        let taken = taken.map(|own| self.names.shown(&own.group()).title(self.texts()));
        let taken = taken.collect();
        self.settings.ask_name(&name, query, taken);
        self.zone = Zone::Grid;
    }

    /// The view types the theme has for the open list.
    fn item_views(&self) -> Views {
        self.shown_layout.query_views(self.theme())
    }

    /// The rows of the panel, top to bottom. A condition has one if there is anything to choose,
    /// or it is set.
    fn panel_rows(&self) -> Vec<PanelRow> {
        let Some(open) = &self.open else {
            return vec![PanelRow::Kind];
        };
        let query = &open.query;
        let conditions = query.conditions();
        let choices = self.choices(open);
        let is_work = query.group_filter().is_some_and(Group::is_one_work);
        let rows = [
            (PanelRow::Kind, true),
            (PanelRow::Group, true),
            (
                PanelRow::Genre,
                !choices.genres.is_empty() || conditions.genre.is_some(),
            ),
            (
                PanelRow::Year,
                !choices.decades.is_empty() || conditions.decade.is_some(),
            ),
            (
                PanelRow::Players,
                !choices.players.is_empty() || conditions.players.is_some(),
            ),
            (
                PanelRow::Rating,
                !choices.ratings.is_empty() || conditions.rating.is_some(),
            ),
            (
                PanelRow::Status,
                !choices.statuses.is_empty() || conditions.status.is_some(),
            ),
            (PanelRow::Favorites, true),
            (
                PanelRow::Show,
                query.content_kind() != Some(ContentKind::Game) && !is_work,
            ),
            (PanelRow::Sort, true),
            (PanelRow::Layout, self.item_views().allowed.len() > 1),
            (PanelRow::Change, self.is_changed()),
            (PanelRow::Save, true),
        ];
        let rows = rows.into_iter().filter(|(_, is_there)| *is_there);
        rows.map(|(row, _)| row).collect()
    }

    /// The last of what the panel has: its rows, or the values to choose from.
    pub(super) fn last_panel_row(&self) -> usize {
        let count = match self.panel_choice {
            Some(_) => self.values(self.focused_panel_row()).len(),
            None => self.panel_rows().len(),
        };
        count.saturating_sub(1)
    }

    /// The row in focus. There can be fewer than there were, with another theme.
    fn focused_panel_row(&self) -> PanelRow {
        let rows = self.panel_rows();
        rows[self.panel_row.min(rows.len() - 1)]
    }

    pub(super) fn panel(&self) -> Option<ViewPanel> {
        if self.zone != Zone::Panel {
            return None;
        }
        if let Some(choice) = self.panel_choice {
            return Some(self.view_choice(choice));
        }
        let texts = self.texts();
        let rows = self.panel_rows();
        let focused = self.panel_row.min(rows.len() - 1);
        let rows = rows.into_iter().map(|row| ViewPanelRow {
            label: self.row_label(row).into(),
            value: self.row_value(row),
            chosen: false,
        });
        Some(ViewPanel {
            title: texts.filter.filter,
            rows: rows.collect(),
            focused,
        })
    }

    /// The values to choose from for the focused row.
    fn view_choice(&self, choice: usize) -> ViewPanel {
        let row = self.focused_panel_row();
        let query = self.open.as_ref().map(|open| &open.query);
        let values = self.values(row);
        let focused = choice.min(values.len().saturating_sub(1));
        let rows = values.into_iter().map(|(name, value)| ViewPanelRow {
            label: name,
            value: String::new(),
            chosen: Some(&value) == query,
        });
        ViewPanel {
            title: self.row_label(row),
            rows: rows.collect(),
            focused,
        }
    }

    fn row_label(&self, row: PanelRow) -> &'static str {
        let texts = self.texts();
        match row {
            PanelRow::Kind => texts.filter.kind,
            PanelRow::Group => texts.filter.group,
            PanelRow::Genre => texts.filter.genre,
            PanelRow::Year => texts.filter.year,
            PanelRow::Players => texts.filter.players,
            PanelRow::Rating => texts.filter.rating,
            PanelRow::Status => texts.filter.status,
            PanelRow::Favorites => texts.favorites,
            PanelRow::Show => texts.filter.show,
            PanelRow::Sort => texts.filter.sort,
            PanelRow::Layout => texts.settings.layout,
            PanelRow::Change => texts.filter.save_changes,
            PanelRow::Save => texts.filter.save,
        }
    }

    /// What a row is set to; empty for one that does something.
    fn row_value(&self, row: PanelRow) -> String {
        let texts = self.texts();
        let filter = &texts.filter;
        let Some(open) = &self.open else {
            return String::new();
        };
        let query = &open.query;
        let kind = query.content_kind();
        let conditions = query.conditions();
        let value = match row {
            PanelRow::Kind => Some(kind.map_or(texts.everything, texts.kinds).into()),
            PanelRow::Group => {
                let group = query.group_filter();
                group.map(|group| self.group_name(group))
            }
            PanelRow::Genre => conditions.genre.as_ref().map(|genre| genre.name().into()),
            PanelRow::Year => conditions.decade.map(filter.decade),
            PanelRow::Players => conditions.players.map(filter.at_least_players),
            PanelRow::Rating => conditions.rating.map(filter.at_least_rating),
            PanelRow::Status => {
                let status = conditions.status;
                status.map(|status| (filter.is_status)(kind, status).into())
            }
            PanelRow::Favorites => query.is_only_favorites().then(|| filter.only.into()),
            PanelRow::Show if query.is_in_works() => Some((filter.works)(kind).into()),
            PanelRow::Show => Some(filter.items.into()),
            PanelRow::Sort => Some((texts.sort)(query.sort()).into()),
            PanelRow::Layout => Some((texts.view_type)(self.view_type()).into()),
            PanelRow::Change | PanelRow::Save => return String::new(),
        };
        value.unwrap_or_else(|| filter.any.into())
    }

    /// What a collection to filter by is called: also of which sort it is.
    fn group_name(&self, group: &Group) -> String {
        let texts = self.texts();
        let sort = (texts.group)(group.kind_of_group());
        format!("{} ({sort})", self.names.title(group, texts))
    }
}
