//! The chosen themes, one per content type, and what it takes to open a window in
//! them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use hub_core::language::MessageTexts;
use hub_core::{ContentKind, Texts, ThemeChoice, ThemeViews, Themes as Choices};
use slint_interpreter::ComponentInstance;

use crate::theme::fields::Changes;
use crate::theme::package::{self, Manifest, Theme, Themes};
use crate::theme::ui;

/// The theme whose surfaces stand in for those others do not have. Its name always
/// means this one.
pub const BUILT_IN_THEME: &str = "default";
/// Overrides the configured themes for one run; see [`Look::new`].
pub const THEME_VARIABLE: &str = "CREDENZA_THEME";

/// The theme of a type for which none is chosen.
pub fn default_theme(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Game => BUILT_IN_THEME,
        ContentKind::Video => "netflix",
        ContentKind::Music => "spotify",
        ContentKind::Comic => "bookshelf",
        ContentKind::Photo => "gallery",
    }
}

/// The theme [`default_theme`] names, which comes with Hub.
pub fn read_default(ui: &Path, kind: ContentKind) -> Result<Theme> {
    match default_theme(kind) {
        BUILT_IN_THEME => package::read(ui::built_in(ui)),
        name => package::read(ui.join("themes").join(name)),
    }
}

/// The chosen themes.
#[derive(Clone)]
pub struct Look {
    ui: PathBuf,
    themes: Themes,
    /// The names, in the order of [`ContentKind::ALL`].
    names: [String; ContentKind::ALL.len()],
    /// Which of them `CREDENZA_THEME` sets.
    locked: [bool; ContentKind::ALL.len()],
    /// What the user changed about themes, each by the type and its name.
    changes: BTreeMap<(ContentKind, String), Changes>,
}

/// A window, and the themes it shows.
pub struct Opened {
    pub window: ComponentInstance,
    /// The chosen themes, but the default for those that do not work.
    pub look: Look,
    /// Tells the user about those; empty without any.
    pub notice: String,
}

impl Look {
    /// Those of the installed `themes` that `chosen` says, but for this run those in `forced`:
    /// names separated by commas, each used for all types it is made for. `ui` is Hub's
    /// directory with the shell.
    pub fn new<'a>(
        ui: PathBuf,
        themes: Themes,
        chosen: impl Fn(ContentKind) -> Option<&'a str>,
        forced: &str,
    ) -> Self {
        let name = |kind| chosen(kind).unwrap_or(default_theme(kind));
        let mut look = Self {
            ui,
            themes,
            names: ContentKind::ALL.map(|kind| name(kind).to_string()),
            locked: [false; ContentKind::ALL.len()],
            changes: BTreeMap::new(),
        };
        for name in forced.split(',').filter(|name| !name.is_empty()) {
            let about = look.about(name);
            for kind in ContentKind::ALL {
                // One that is not there is to be reported, so it has to be used.
                let used = about
                    .as_ref()
                    .map_or(kind == ContentKind::Game, |about| about.is_for(kind));
                if used {
                    look.names[kind as usize] = name.to_string();
                    look.locked[kind as usize] = true;
                }
            }
        }
        tracing::info!(chosen = ?look.names, installed = ?look.themes.names(), "themes");
        look
    }

    /// The same with the theme called `name` for `kind`.
    pub fn with(&self, kind: ContentKind, name: &str) -> Self {
        let mut look = self.clone();
        look.names[kind as usize] = name.to_string();
        look
    }

    /// The name of the theme for `kind`.
    pub fn theme(&self, kind: ContentKind) -> &str {
        &self.names[kind as usize]
    }

    /// Whether `kind` has the theme it has without a choice.
    pub fn is_default(&self, kind: ContentKind) -> bool {
        self.theme(kind) == default_theme(kind)
    }

    /// What there is to choose from for `kind`: the default, then the others made for
    /// it, including those that do not work.
    pub fn choices(&self, kind: ContentKind, texts: &Texts) -> Choices {
        let (settings, texts) = (&texts.settings, &texts.messages);
        let words = [settings.off, settings.on, settings.system_font];
        let fields = self.about(self.theme(kind));
        let fields = fields.map(|about| about.fields.configurable(&self.changes(kind), words));
        let default = default_theme(kind);
        let names = self.themes.names().into_iter();
        let names = names.filter(|name| name != BUILT_IN_THEME);
        let names = names.chain([BUILT_IN_THEME.to_string()]);
        let others = names.filter(|name| name != default);
        let names = std::iter::once(default.to_string()).chain(others);
        let choices = names.filter_map(|id| match self.about(&id) {
            Ok(about) => about.is_for(kind).then_some(ThemeChoice {
                name: about.name,
                problem: None,
                id,
            }),
            Err(error) => Some(ThemeChoice {
                name: id.clone(),
                problem: Some((texts.theme_problem)(&error)),
                id,
            }),
        });
        Choices {
            kind,
            choices: choices.collect(),
            chosen: self.theme(kind).to_string(),
            locked: self.locked[kind as usize].then(|| (texts.theme_locked)(THEME_VARIABLE)),
            fields: fields.unwrap_or_default(),
        }
    }

    /// What the theme called `name` says about itself.
    fn about(&self, name: &str) -> Result<Manifest> {
        if name == BUILT_IN_THEME {
            return package::about(&ui::built_in(&self.ui));
        }
        self.themes.about(name)
    }

    /// The view types of each theme; all for one that does not work.
    pub fn views(&self) -> [ThemeViews; ContentKind::ALL.len()] {
        ContentKind::ALL.map(|kind| {
            let about = self.about(self.theme(kind));
            about.map_or_else(|_| ThemeViews::default(), |about| about.fields.views())
        })
    }

    /// Uses `value` for the field called `name` of a theme when it is that of `kind`, or its own.
    pub fn keep(&mut self, kind: ContentKind, theme: &str, name: &str, value: Option<&str>) {
        let changes = self.changes.entry((kind, theme.into())).or_default();
        match value {
            Some(value) => changes.insert(name.into(), value.into()),
            None => changes.remove(name),
        };
    }

    /// Uses the values a theme has by itself.
    pub fn reset(&mut self, kind: ContentKind, theme: &str) {
        self.changes.remove(&(kind, theme.into()));
    }

    /// What is changed about the theme for `kind`.
    fn changes(&self, kind: ContentKind) -> Changes {
        let theme = (kind, self.theme(kind).to_string());
        self.changes.get(&theme).cloned().unwrap_or_default()
    }

    /// Whether the theme for `kind` has `value` for the field called `name` by itself.
    pub fn has(&self, kind: ContentKind, name: &str, value: &str) -> bool {
        let about = self.about(self.theme(kind));
        about.is_ok_and(|about| about.fields.has(name, value))
    }

    /// Shows the fields of the theme for `kind` as they are now in `window`, which has that.
    pub fn show_fields(&self, kind: ContentKind, window: &ComponentInstance) -> Result<()> {
        let fields = self.about(self.theme(kind))?.fields;
        let fields = fields.resolve(&window.definition(), kind, &self.changes(kind))?;
        fields.into_iter().try_for_each(|field| field.apply(window))
    }

    fn load(&self, kind: ContentKind) -> Result<Theme> {
        let name = self.theme(kind);
        let made_for_it = self.about(name)?.is_for(kind);
        ensure!(made_for_it, "it is not made for {}", ui::slot(kind));
        let mut theme = if name == BUILT_IN_THEME {
            package::read(ui::built_in(&self.ui))?
        } else {
            self.themes.load(name)?
        };
        theme.changes = self.changes(kind);
        Ok(theme)
    }

    fn check(&self) -> Result<ui::Checked> {
        let [games, video, music, comics, photos] = ContentKind::ALL.map(|kind| self.load(kind));
        ui::check(&self.ui, &[games?, video?, music?, comics?, photos?])
    }

    /// Opens a window in the themes.
    pub fn open(&self) -> Result<ComponentInstance> {
        self.check()?.open()
    }

    /// Opens a window in the themes, or in the default one for a type whose theme
    /// cannot be used. Without the defaults there is nothing to show.
    pub fn open_or_default(&self, texts: &MessageTexts) -> Result<Opened> {
        if let Ok(window) = self.open() {
            return Ok(Opened {
                window,
                look: self.clone(),
                notice: String::new(),
            });
        }
        let (look, notices) = self.working(texts);
        let window = look.open().context("opening the default themes")?;
        Ok(Opened {
            window,
            look,
            notice: notices.join(" "),
        })
    }

    /// The same with the default for each theme that does not work, and what to tell
    /// the user about those.
    fn working(&self, texts: &MessageTexts) -> (Self, Vec<String>) {
        // Which it is shows when each is alone among defaults.
        let mut defaults = self.clone();
        defaults.names = ContentKind::ALL.map(|kind| default_theme(kind).to_string());
        let mut look = defaults.clone();
        let mut notices = Vec::new();
        for kind in ContentKind::ALL {
            if self.is_default(kind) {
                continue;
            }
            match defaults.with(kind, self.theme(kind)).check() {
                Ok(_) => look = look.with(kind, self.theme(kind)),
                Err(error) => notices.push(self.report(kind, &error, texts)),
            }
        }
        (look, notices)
    }

    /// Logs why the theme for `kind` cannot be used, and returns what to tell the user.
    pub fn report(&self, kind: ContentKind, error: &anyhow::Error, texts: &MessageTexts) -> String {
        let name = self.theme(kind);
        tracing::error!(theme = name, ?kind, "cannot use the theme: {error:#}");
        (texts.theme_unusable)(name)
    }

    /// The directories to watch for edits to the themes.
    pub fn editable(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<_> = self
            .names
            .iter()
            .filter(|name| *name != BUILT_IN_THEME)
            .filter_map(|name| self.themes.directory(name))
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> &'static MessageTexts {
        &hub_core::Language::English.texts().messages
    }

    /// The defaults, with these themes installed: a name, what its manifest says
    /// besides the required, and its `item-card.slint` if it has one.
    fn look(test: &str, themes: &[(&str, &str, Option<&str>)]) -> Look {
        let dir = std::env::temp_dir().join(format!("hub-look-{}-{test}", std::process::id()));
        for (name, manifest, card) in themes {
            let theme = dir.join(name);
            std::fs::create_dir_all(&theme).unwrap();
            let manifest = format!(
                "name = '{name}'\nversion = '1'\ncontract_version = {}\n{manifest}",
                hub_core::BINDING_CONTRACT_VERSION
            );
            std::fs::write(theme.join("theme.toml"), manifest).unwrap();
            if let Some(card) = card {
                std::fs::write(theme.join("item-card.slint"), card).unwrap();
            }
        }
        Look {
            ui: ui::source(),
            themes: Themes {
                sources: vec![dir, ui::source().join("themes")],
                unpacked: PathBuf::new(),
            },
            names: ContentKind::ALL.map(|kind| default_theme(kind).to_string()),
            locked: [false; ContentKind::ALL.len()],
            changes: BTreeMap::new(),
        }
    }

    fn remove(look: &Look) {
        std::fs::remove_dir_all(&look.themes.sources[0]).unwrap();
    }

    #[test]
    fn themes_are_offered_for_the_types_they_are_made_for() {
        let look = look(
            "content",
            &[
                ("films", "content = ['video']", None),
                ("any", "", None),
                ("both", "content = ['video', 'comics']", None),
                ("odd", "content = ['radio']", None),
            ],
        );
        let offered = |kind| {
            let choices = look
                .choices(kind, hub_core::Language::English.texts())
                .choices
                .into_iter();
            // Those that come with Hub are not of interest here.
            let test = &look.themes.sources[0];
            let ids = choices.filter(|theme| test.join(&theme.id).is_dir());
            ids.map(|theme| (theme.id, theme.problem.is_none()))
                .collect::<Vec<_>>()
        };
        let list = |ids: &[&str]| -> Vec<_> {
            ids.iter()
                .map(|id| (id.to_string(), *id != "odd"))
                .collect()
        };
        assert_eq!(offered(ContentKind::Game), list(&["any", "odd"]));
        let video = list(&["any", "both", "films", "odd"]);
        assert_eq!(offered(ContentKind::Video), video);
        assert_eq!(offered(ContentKind::Comic), list(&["any", "both", "odd"]));
        assert!(look.load(ContentKind::Video).is_ok());
        let refused = look.with(ContentKind::Music, "films");
        let error = refused.load(ContentKind::Music).unwrap_err();
        assert_eq!(error.to_string(), "it is not made for music");
        remove(&look);
    }

    #[test]
    fn what_users_change_counts_for_one_theme_and_type() {
        let gap = "[fields.gap]\ntype = 'number'\nvalue = 4\nmin = 1\nmax = 9\n\
                   configurable = true\nlabel = 'Gap'\n[fields.radius]\ntype = 'number'\nvalue = 2";
        let look = look("fields", &[("a", gap, None), ("b", gap, None)]);
        let mut look = look
            .with(ContentKind::Game, "a")
            .with(ContentKind::Music, "a");
        look.keep(ContentKind::Game, "a", "gap", Some("7"));
        look.keep(ContentKind::Game, "a", "radius", Some("9"));
        let gap = |look: &Look, kind| {
            let fields = look.choices(kind, hub_core::Language::English.texts());
            let [field] = &fields.fields[..] else {
                panic!("only one can be changed");
            };
            (field.value.clone(), field.original.clone())
        };
        let own = ("4".to_string(), "4".to_string());
        assert_eq!(gap(&look, ContentKind::Game), ("7".into(), "4".into()));
        assert_eq!(gap(&look, ContentKind::Music), own);
        assert_eq!(
            gap(&look.with(ContentKind::Game, "b"), ContentKind::Game),
            own
        );
        let changes = look.load(ContentKind::Game).unwrap().changes;
        assert_eq!(changes["gap"], "7");
        assert!(look.has(ContentKind::Game, "gap", "4"));
        look.reset(ContentKind::Game, "a");
        assert_eq!(gap(&look, ContentKind::Game), own);
        remove(&look);
    }

    #[test]
    fn a_broken_theme_leaves_the_other_types_alone() {
        let look = look(
            "broken",
            &[
                ("red", "[fields]\naccent = '#ff0000'", None),
                ("typo", "[fields]\naccent = 'red'", None),
                ("syntax", "", Some("component {")),
            ],
        );
        let chosen = look
            .with(ContentKind::Game, "typo")
            .with(ContentKind::Music, "red")
            .with(ContentKind::Comic, "syntax")
            .with(ContentKind::Photo, "typo");
        let (working, notices) = chosen.working(texts());
        assert_eq!(working.theme(ContentKind::Music), "red");
        let others = [
            ContentKind::Game,
            ContentKind::Video,
            ContentKind::Comic,
            ContentKind::Photo,
        ];
        for kind in others {
            assert!(working.is_default(kind), "{kind:?}");
        }
        assert_eq!(notices.len(), 3);
        assert!(notices[0].contains("typo") && notices[1].contains("syntax"));
        assert!(working.check().is_ok());
        remove(&look);
    }
}
