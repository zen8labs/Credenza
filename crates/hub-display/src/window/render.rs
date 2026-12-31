//! The [`Renderer`] port backed by the runtime-loaded Slint window.
//!
//! The core computes a [`View`] and hands it here; this adapter projects it
//! onto the `Frame` global of `frame.slint`.

use std::rc::Rc;
use std::time::Instant;

use hub_core::language::MessageTexts;
use hub_core::{
    Drawing, Empty, Spot, View, ViewCell, ViewControl, ViewDetail, ViewIcon, ViewSettingsRow,
    ViewTab, ViewType, ViewTyping, Zone,
};
use hub_traits::Renderer;
use slint::{Brush, Color, Image, Model, ModelRc, SharedString, VecModel};
use slint_interpreter::{ComponentInstance, Struct, Value};

use crate::images::artwork::Artwork;
use crate::theme::ui::{slot, slot_of};
use crate::window::screen::Screen;
use crate::window::texts;

/// Presents the core's [`View`] by setting properties of the Slint window's `Frame`.
pub struct SlintRenderer {
    screen: Rc<Screen>,
    artwork: Rc<Artwork>,
    /// The gamepad that was drawn last.
    drawing: Option<(&'static Drawing, Image)>,
}

impl SlintRenderer {
    /// Builds a renderer over the window on `screen`.
    pub fn new(screen: Rc<Screen>, artwork: Rc<Artwork>) -> Self {
        Self {
            screen,
            artwork,
            drawing: None,
        }
    }

    /// The picture of a gamepad, or none. It is only made anew for another, as it would also be
    /// drawn again.
    fn drawing(&mut self, drawing: Option<&'static Drawing>) -> Image {
        let Some(drawing) = drawing else {
            return Image::default();
        };
        match &self.drawing {
            Some((last, image)) if *last == drawing => image.clone(),
            _ => {
                let image = Image::load_from_svg_data(drawing.svg().as_bytes());
                let image = image.expect("a drawing that comes with Hub can be read");
                self.drawing = Some((drawing, image.clone()));
                image
            }
        }
    }

    fn empty_message(empty: Option<Empty>, texts: &MessageTexts) -> String {
        let message = match empty {
            None | Some(Empty::NoQuery) => "",
            Some(Empty::Scanning) => texts.scanning,
            Some(Empty::NoContent) => texts.no_content,
            Some(Empty::NoMatch) => texts.no_match,
        };
        message.into()
    }
}

impl Renderer for SlintRenderer {
    type Frame = View;

    fn present(&mut self, frame: &View) {
        // The window may already be gone during shutdown; a dropped frame then
        // is correct, not an error.
        let Some(instance) = self.screen.window() else {
            return;
        };

        texts::show(&instance, frame.language);
        let texts = frame.language.texts();
        let music = frame.now_playing.as_ref();
        let title = music.map_or("", |music| &music.title);
        set(&instance, "music-title", shared(title));
        let artist = music.map_or("", |music| &music.artist);
        set(&instance, "music-artist", shared(artist));
        let plays = music.is_some_and(|music| music.plays);
        set(&instance, "music-plays", Value::Bool(plays));
        let length = music.and_then(|music| music.length).unwrap_or_default();
        let length = length.as_secs_f64();
        let played = music.and_then(|music| music.played(Instant::now()));
        let position = length * f64::from(played.unwrap_or_default());
        set(&instance, "music-length", Value::Number(length));
        set(&instance, "music-position", Value::Number(position));
        set(&instance, "has-music", Value::Bool(music.is_some()));
        set(&instance, "music-focused", number(frame.music_focused));
        set(&instance, "recording", Value::Bool(frame.recording));
        set(&instance, "theme", shared(slot_of(frame.theme)));
        let view_type = match frame.view_type {
            ViewType::Grid => "grid",
            ViewType::List => "list",
            ViewType::Shelf => "shelf",
            ViewType::Carousel => "carousel",
        };
        set(&instance, "view-type", shared(view_type));
        set(&instance, "count", number(frame.entries.len()));
        set(&instance, "focused-shelf", number(frame.focused_shelf));
        set(&instance, "columns", number(frame.columns));
        let square = Value::Bool(frame.square_covers);
        set(&instance, "square-covers", square);
        set(&instance, "wide-covers", Value::Bool(frame.wide_covers));
        set(&instance, "viewing", Value::Bool(frame.picture.is_some()));
        self.artwork.present(&instance, frame);
        set(&instance, "focused-index", number(frame.focused));

        set_tabs(&instance, &frame.tabs);
        set(&instance, "active-tab", number(frame.active_tab));
        let zone = match frame.zone {
            Zone::Tabs => "tabs",
            Zone::Music => "music",
            Zone::Search => "search",
            // The cards under a menu do not have focus.
            Zone::Grid if frame.menu.is_some() => "menu",
            Zone::Grid => "grid",
            Zone::Panel => "panel",
            Zone::Dialog => "dialog",
            Zone::Typing => "typing",
        };
        set(&instance, "zone", shared(zone));
        set(&instance, "heading", shared(&frame.heading));
        let message = Self::empty_message(frame.empty, &texts.messages);
        set(&instance, "empty-message", shared(&message));

        let detail = frame.detail.as_ref();
        type Text = fn(&ViewDetail) -> &str;
        let text = |field: Text| shared(detail.map_or("", field));
        let shown = record([
            ("title", text(|detail| &detail.title)),
            ("badge", text(|detail| detail.badge)),
            ("subtitle", text(|detail| &detail.subtitle)),
            ("facts", text(|detail| &detail.facts)),
            ("description", text(|detail| &detail.description)),
            ("credit", text(|detail| &detail.credit)),
            ("location", text(|detail| &detail.location)),
            ("action", text(|detail| detail.action)),
        ]);
        set(&instance, "detail", shown);
        set(&instance, "has-detail", Value::Bool(detail.is_some()));

        let settings = frame.settings.as_ref();
        let sections = settings.map_or(&[][..], |settings| &settings.sections);
        set(&instance, "settings-sections", settings_rows(sections));
        let section = settings.map_or(0, |settings| settings.section);
        set(&instance, "settings-section", number(section));
        let in_sections = settings.is_some_and(|settings| settings.in_sections);
        set(&instance, "in-settings-sections", Value::Bool(in_sections));
        let page = settings.map_or("", |settings| &settings.page);
        set(&instance, "settings-page", shared(page));
        let rows = settings.map_or(&[][..], |settings| &settings.rows);
        set(&instance, "settings-rows", settings_rows(rows));
        let focused = settings.map_or(0, |settings| settings.focused);
        set(&instance, "settings-focused", number(focused));
        let choices = settings.and_then(|settings| settings.choices.as_ref());
        set(
            &instance,
            "settings-choosing",
            Value::Bool(choices.is_some()),
        );
        let rows = choices.map_or(&[][..], |choices| &choices.rows);
        set(&instance, "settings-choices", settings_rows(rows));
        let focused = choices.map_or(0, |choices| choices.focused);
        set(&instance, "settings-choice", number(focused));
        let column = settings.map_or(0, |settings| settings.column);
        set(&instance, "settings-column", number(column));
        let drawing = settings.and_then(|settings| settings.drawing);
        set(&instance, "settings-drawn", Value::Bool(drawing.is_some()));
        let image = self.drawing(drawing);
        set(&instance, "settings-drawing", Value::Image(image));
        let hearing = settings.is_some_and(|settings| settings.hearing);
        set(&instance, "settings-hearing", Value::Bool(hearing));
        let note = settings.map_or("", |settings| &settings.note);
        set(&instance, "settings-note", shared(note));
        let menu = frame.menu.as_ref();
        let in_settings = settings.is_some() && menu.is_none();
        set(&instance, "in-settings", Value::Bool(in_settings));
        let title = menu.map_or("", |menu| &menu.title);
        set(&instance, "menu-title", shared(title));
        let page = menu.map_or("", |menu| &menu.page);
        set(&instance, "menu-page", shared(page));
        let of_card = menu.is_some_and(|menu| menu.of_card);
        set(&instance, "menu-of-card", Value::Bool(of_card));
        set(&instance, "in-menu", Value::Bool(menu.is_some()));

        let panel = frame.panel.as_ref();
        let rows = panel.map_or(&[][..], |panel| &panel.rows);
        set(
            &instance,
            "panel-rows",
            model(rows.iter().map(|row| {
                record([
                    ("label", shared(&row.label)),
                    ("value", shared(&row.value)),
                    ("chosen", Value::Bool(row.chosen)),
                ])
            })),
        );
        let title = panel.map_or("", |panel| panel.title);
        set(&instance, "panel-title", shared(title));
        let focused = panel.map_or(0, |panel| panel.focused);
        set(&instance, "panel-focused", number(focused));

        set_typing(&instance, frame.typing.as_ref());

        if let Some(jump) = &frame.jump {
            set(&instance, "jump-label", shared(&jump.label));
            set(&instance, "jump-count", number(jump.count));
        }

        set(
            &instance,
            "is-playing",
            Value::Bool(frame.playing.is_some()),
        );
        if let Some(dialog) = &frame.dialog {
            set(&instance, "dialog-title", shared(&dialog.title));
            let options = dialog.options.iter().map(|option| shared(option));
            set(&instance, "dialog-options", model(options));
            set(&instance, "dialog-focused", number(dialog.focused));
        }
    }
}

/// Rows of the settings, as a list for the shell.
fn settings_rows(rows: &[ViewSettingsRow]) -> Value {
    // Beside those with a picture the others leave its place free.
    let blank = rows.iter().any(|row| row.icon.is_some());
    let blank = if blank { "blank" } else { "" };
    model(rows.iter().map(|row| {
        record([
            ("icon", shared(row.icon.map_or(blank, icon_name))),
            ("label", shared(&row.label)),
            ("value", shared(&row.value)),
            ("control", shared(control_name(&row.control))),
            ("share", Value::Number(share(&row.control))),
            (
                "colors",
                model(colors(&row.control).iter().copied().map(color)),
            ),
            ("enabled", Value::Bool(row.enabled)),
            ("symbol", shared(row.symbol)),
            ("spot", spot(row.spot)),
            ("cells", model(row.cells.iter().map(cell))),
        ])
    }))
}

/// Where a button is on the drawing of its gamepad, if it is there.
fn spot(spot: Option<&Spot>) -> Value {
    let of = |field: fn(&Spot) -> i16| Value::Number(spot.map_or(0, field).into());
    let sign = spot.and_then(|spot| spot.sign_at);
    let [_, red, green, blue] = spot.map_or(0, |spot| spot.ink).to_be_bytes();
    record([
        (
            "outline",
            shared(&spot.map_or(String::new(), Spot::outline)),
        ),
        ("x", of(|spot| spot.at.0)),
        ("y", of(|spot| spot.at.1)),
        ("width", of(|spot| spot.size.0)),
        ("height", of(|spot| spot.size.1)),
        ("signed", Value::Bool(sign.is_some())),
        ("sign-x", Value::Number(sign.unwrap_or_default().0.into())),
        ("sign-y", Value::Number(sign.unwrap_or_default().1.into())),
        ("ink", color([red, green, blue])),
    ])
}

/// What a button of a console has on one device.
fn cell(cell: &ViewCell) -> Value {
    record([
        ("value", shared(&cell.value)),
        ("enabled", Value::Bool(cell.enabled)),
    ])
}

/// What `icons.slint` calls a picture.
fn icon_name(icon: ViewIcon) -> &'static str {
    match icon {
        ViewIcon::Home => "home",
        ViewIcon::Kind(kind) => slot(kind),
        ViewIcon::Captures => "captures",
        ViewIcon::Settings | ViewIcon::Player => "settings",
        ViewIcon::Interface => "interface",
        ViewIcon::Time => "time",
        ViewIcon::Display => "display",
        ViewIcon::Sound => "sound",
        ViewIcon::Network => "wifi-4",
        ViewIcon::Wifi(strength, is_locked) => match (strength, is_locked) {
            (0, false) => "wifi-0",
            (1, false) => "wifi-1",
            (2, false) => "wifi-2",
            (3, false) => "wifi-3",
            (_, false) => "wifi-4",
            (0, true) => "wifi-0-locked",
            (1, true) => "wifi-1-locked",
            (2, true) => "wifi-2-locked",
            (3, true) => "wifi-3-locked",
            (_, true) => "wifi-4-locked",
        },
        ViewIcon::Bluetooth => "bluetooth",
        ViewIcon::Gamepads => "gamepads",
        ViewIcon::Keyboard => "keyboard",
        ViewIcon::Library | ViewIcon::Folder => "folder",
        ViewIcon::Utilities => "utilities",
        ViewIcon::Play => "play",
        ViewIcon::StartOver => "start-over",
        ViewIcon::Slideshow => "slideshow",
        ViewIcon::Finished => "finished",
        ViewIcon::PlayNext => "play-next",
        ViewIcon::PlayLast => "play-last",
        ViewIcon::Collection => "collection",
        ViewIcon::Contents => "contents",
        ViewIcon::Tab => "tab",
        ViewIcon::Details => "details",
        ViewIcon::Matches => "search",
        ViewIcon::Favorite => "favorite",
        ViewIcon::Hide => "hide",
        ViewIcon::Remove => "remove",
        ViewIcon::Delete => "delete",
        ViewIcon::Up => "up",
    }
}

/// What the shell calls a control.
fn control_name(control: &ViewControl) -> &'static str {
    match control {
        ViewControl::None => "",
        ViewControl::Switch(_) => "switch",
        ViewControl::Level { .. } => "level",
        ViewControl::Choice => "choice",
        ViewControl::Colors { .. } => "colors",
        ViewControl::Chosen => "chosen",
    }
}

/// How far a control is from its least to its most, or the place of the color.
fn share(control: &ViewControl) -> f64 {
    match *control {
        ViewControl::Switch(on) => f64::from(u8::from(on)),
        ViewControl::Level { at, last } => at as f64 / last.max(1) as f64,
        ViewControl::Colors { at, .. } => at as f64,
        ViewControl::None | ViewControl::Choice | ViewControl::Chosen => 0.0,
    }
}

fn colors(control: &ViewControl) -> &[[u8; 3]] {
    match control {
        ViewControl::Colors { all, .. } => all,
        _ => &[],
    }
}

fn color([red, green, blue]: [u8; 3]) -> Value {
    Value::Brush(Brush::SolidColor(Color::from_rgb_u8(red, green, blue)))
}

/// Uses `accent` in the shell for what is on or chosen.
pub fn color_accent(instance: &ComponentInstance, accent: [u8; 3]) {
    if let Err(error) = instance.set_global_property("Palette", "accent", color(accent)) {
        tracing::warn!(?error, "failed to set the accent color");
    }
}

/// Sets the tabs if they are others than before. Replacing the model would create
/// them anew and cut their animations short.
fn set_tabs(instance: &ComponentInstance, tabs: &[ViewTab]) {
    let tabs = || {
        tabs.iter().map(|tab| {
            record([
                ("title", shared(tab.title)),
                ("icon", shared(icon_name(tab.icon))),
            ])
        })
    };
    if let Ok(Value::Model(shown)) = instance.get_global_property(FRAME, "tabs")
        && shown.iter().eq(tabs())
    {
        return;
    }
    set(instance, "tabs", model(tabs()));
}

/// Shows the text being entered and the keys for it, or clears them.
fn set_typing(instance: &ComponentInstance, typing: Option<&ViewTyping>) {
    // Before the box for the text appears, which must not show a secret even once.
    let secret = typing.is_some_and(|typing| typing.secret);
    set(instance, "typing-secret", Value::Bool(secret));
    let text = shared(typing.map_or("", |typing| &typing.text.0));
    // On a real keyboard it is there already, with the cursor where the user has it.
    if instance.get_global_property(FRAME, "typed-text") != Ok(text.clone()) {
        set(instance, "typed-text", text);
        let revision = match instance.get_global_property(FRAME, "typed-revision") {
            Ok(Value::Number(revision)) => revision + 1.0,
            _ => 0.0,
        };
        set(instance, "typed-revision", Value::Number(revision));
    }
    let rows = typing.map_or(&[][..], |typing| &typing.keys);
    let rows = rows.iter().map(|row| {
        model(row.iter().map(|key| {
            record([
                ("start", number(key.start)),
                ("span", number(key.span)),
                ("label", shared(&key.label)),
                ("focused", Value::Bool(key.focused)),
            ])
        }))
    });
    set(instance, "typing-keys", model(rows));
    set(instance, "typing", Value::Bool(typing.is_some()));
}

/// A `.slint` struct value.
pub fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let fields = fields.map(|(name, value)| (name.to_string(), value));
    Value::Struct(fields.into_iter().collect::<Struct>())
}

/// A `.slint` array value.
pub fn model(values: impl Iterator<Item = Value>) -> Value {
    Value::Model(ModelRc::new(VecModel::from(values.collect::<Vec<_>>())))
}

/// A `.slint` string value.
pub fn shared(text: &str) -> Value {
    Value::from(SharedString::from(text))
}

/// A `.slint` integer value.
pub fn number(value: usize) -> Value {
    Value::Number(value as f64)
}

/// The global that describes what is on screen.
pub const FRAME: &str = "Frame";

/// Sets a named property of [`FRAME`], logging (not failing) if the UI does not declare it —
/// a dropped binding is a UI/contract problem to see in the log, never a crash.
pub fn set(instance: &ComponentInstance, name: &str, value: Value) {
    if let Err(error) = instance.set_global_property(FRAME, name, value) {
        tracing::warn!(?error, property = name, "failed to set UI property");
    }
}
