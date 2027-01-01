//! The page of a content type, and its themes.

use crate::idle::{IDLE_MINUTES, IdleShow};
use crate::library::ContentKind;

use super::{Action, Page, Row, SettingsPages, SettingsRequest, Step, ThemeField, ViewControl};

/// What its license wants to be read where it can be turned off, in these words (ADR-0101).
const CODEC_NOTICE: &str = "OpenH264 Video Codec provided by Cisco Systems, Inc.";

impl SettingsPages {
    /// How one content type looks and is played.
    pub(super) fn kind(&self, kind: ContentKind) -> Vec<Row> {
        let texts = &self.texts().settings;
        let preferences = &self.preferences;
        let mut themes = preferences.themes.iter();
        let themes = themes.find(|themes| themes.kind == kind);
        let mut choices = themes.iter().flat_map(|themes| &themes.choices);
        let theme = choices.find(|theme| themes.is_some_and(|used| theme.id == used.chosen));
        let theme = Row::new(texts.theme, Action::Open(Page::Themes(kind)))
            .value(theme.map_or("", |theme| &theme.name));
        let mut rows = vec![theme];
        if self.has_views(kind) || themes.is_some_and(|themes| !themes.fields.is_empty()) {
            let open = Action::Open(Page::ThemeFields(kind));
            rows.push(Row::new(texts.theme_fields, open));
        }
        match kind {
            ContentKind::Game => {
                let emulators = self.texts().player.emulators;
                rows.push(Row::new(emulators, Action::Open(Page::Emulators)));
                rows.extend(self.mode_for_all());
                rows.push(self.browsed_filter());
                rows.extend(self.card_for_all());
                let pc_games = self.texts().player.pc_games;
                rows.push(Row::new(pc_games, Action::Open(Page::PcGames)));
                if !self.consoles_with_games().is_empty() {
                    rows.push(Row::new(texts.controls, Action::Open(Page::Controls)));
                }
            }
            ContentKind::Video => {
                rows.extend(self.video_rows());
                rows.extend(preferences.codec.map(|on| {
                    let other = Action::Request(SettingsRequest::Codec(!on));
                    Row::new(CODEC_NOTICE, other).control(ViewControl::Switch(on))
                }));
            }
            ContentKind::Music => rows.extend(self.track_rows()),
            ContentKind::Comic => rows.extend(self.comic_rows()),
            ContentKind::Photo => {
                rows.extend(self.photo_mode());
                rows.extend(self.idle_rows());
                let not_shown = preferences.photos_not_shown;
                if not_shown > 0 {
                    let row = Row::new(texts.photos_not_shown, Action::Nothing);
                    rows.push(row.value(not_shown.to_string()));
                }
            }
        }
        rows
    }

    /// When photos show by themselves, and which if they do.
    fn idle_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let idle = &self.preferences.idle;
        let all: Vec<_> = [None].into_iter().chain(IDLE_MINUTES.map(Some)).collect();
        let after = self.choice(
            texts.screensaver,
            &all,
            idle.after,
            |after| after.map_or_else(|| texts.off.into(), texts.minutes),
            |after| {
                let photos = idle.photos.clone();
                SettingsRequest::Idle(IdleShow { after, photos })
            },
        );
        if idle.after.is_none() {
            return vec![after];
        }
        let choices = self.of_photos.iter().map(|(title, photos)| {
            let request = SettingsRequest::Idle(IdleShow {
                photos: photos.clone(),
                ..idle.clone()
            });
            Row::new(title, Action::Finish(request)).chosen(*photos == idle.photos)
        });
        let mut titles = self.of_photos.iter();
        let title = titles.find(|(_, photos)| *photos == idle.photos);
        let photos = Row::new(texts.screensaver_photos, Action::Choose(choices.collect()));
        vec![after, photos.value(title.map_or("", |(title, _)| title))]
    }

    /// Whether the user can choose how the tab for `kind` shows its collections.
    fn has_views(&self, kind: ContentKind) -> bool {
        self.preferences.layout.tab_views(kind).allowed.len() > 1
    }

    /// The setting for how the tab for `kind` shows its collections.
    fn view_type(&self, kind: ContentKind) -> Row {
        let view = self.preferences.layout.of_tab(kind);
        let texts = self.texts();
        self.choice(
            texts.settings.layout,
            &self.preferences.layout.tab_views(kind).allowed,
            view,
            |view| (texts.view_type)(view).into(),
            |view| self.arrange(|layout| layout.set_tab(kind, view)),
        )
    }

    /// What can be changed about the look of the tab for `kind`, and taking the values of its
    /// theme back.
    pub(super) fn theme_fields(&self, kind: ContentKind) -> Vec<Row> {
        let mut themes = self.preferences.themes.iter();
        let themes = themes.find(|themes| themes.kind == kind);
        let fields = themes.map_or(&[][..], |themes| &themes.fields);
        let mut rows = Vec::new();
        if self.has_views(kind) {
            rows.push(self.view_type(kind));
        }
        let first = rows.len();
        let fields_of = fields.iter().enumerate();
        rows.extend(fields_of.map(|(index, field)| self.theme_field(kind, field, first + index)));
        let layout = &self.preferences.layout;
        if layout.of_tab(kind) != layout.tab_views(kind).usual
            || fields.iter().any(|field| field.value != field.original)
        {
            let reset = Action::Request(SettingsRequest::ResetTheme(kind));
            rows.push(Row::new(self.texts().settings.reset_theme, reset));
        }
        rows
    }

    /// The row for `field`, which is the one at `index`.
    fn theme_field(&self, kind: ContentKind, field: &ThemeField, index: usize) -> Row {
        let options = &field.options;
        let at = options
            .iter()
            .position(|option| option.value == field.value);
        let (at, count) = (at.unwrap_or(0), options.len());
        // A range has an end at both sides.
        let ends = |end: usize| field.is_range && at == end;
        let request = |to: usize| {
            let value = options.get(to).map_or(&field.value, |option| &option.value);
            SettingsRequest::ThemeField(kind, field.name.clone(), value.clone())
        };
        let step = |to: usize| Step {
            request: request(to),
            focus: index,
        };
        let next = (at + 1) % count.max(1);
        let previous = at.checked_sub(1).unwrap_or(count.saturating_sub(1));
        let label = options.get(at).map_or("", |option| &option.label);
        let colors: Option<Vec<_>> = options.iter().map(|option| option.color).collect();
        let is_switch = matches!(&options[..], [one, other]
            if [&*one.value, &*other.value] == ["false", "true"]);
        let is_colors = colors.as_ref().is_some_and(|all| !all.is_empty());
        if !is_colors && !is_switch && !field.is_range {
            let choices = options.iter().enumerate().map(|(to, option)| {
                Row::new(&option.label, Action::Finish(request(to))).chosen(to == at)
            });
            return Row::new(&field.label, Action::Choose(choices.collect())).value(label);
        }
        let mut row = Row::new(&field.label, Action::Request(request(next)));
        row.left = (!ends(0)).then(|| step(previous));
        row.right = (!ends(count.saturating_sub(1))).then(|| step(next));
        let control = match colors {
            Some(all) if is_colors => ViewControl::Colors { all, at },
            _ if is_switch => ViewControl::Switch(at == 1),
            _ => ViewControl::Level {
                at,
                last: count.saturating_sub(1),
            },
        };
        match control {
            ViewControl::Switch(_) => row,
            _ => row.value(label),
        }
        .control(control)
    }

    pub(super) fn themes(&self, kind: ContentKind) -> Vec<Row> {
        let preferences = &self.preferences;
        let mut themes = preferences.themes.iter();
        let Some(themes) = themes.find(|themes| themes.kind == kind) else {
            return Vec::new();
        };
        let locked = themes.locked.as_ref();
        let rows = themes.choices.iter().map(|theme| {
            let refusal = theme.problem.as_ref().or(locked);
            let action = match refusal {
                Some(reason) => Action::Refuse(reason.clone()),
                None => Action::Finish(SettingsRequest::Theme(kind, theme.id.clone())),
            };
            let used = theme.id == themes.chosen;
            Row::new(&theme.name, action).chosen(used)
        });
        rows.collect()
    }
}
