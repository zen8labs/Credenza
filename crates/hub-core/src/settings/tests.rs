mod content;
mod controls;
mod display;
mod emulators;
mod files;
mod first_start;
mod gamepads;
mod input;
mod interface;
mod library;
mod network;
mod pc;
mod shelves;
mod sound;
mod time;
mod utilities;

use NavInput::{Back, Confirm, Down, Left, Right, Search, Up};

use super::*;
use crate::filter::Filter;
use crate::player::{Aspect, MOST_RUN_AHEAD, Mode, Shader};
use crate::query::Group;

fn theme(id: &str, problem: Option<&str>) -> ThemeChoice {
    ThemeChoice {
        id: id.into(),
        name: id.to_uppercase(),
        problem: problem.map(String::from),
    }
}

fn preferences() -> Preferences {
    Preferences {
        themes: vec![Themes {
            kind: ContentKind::Game,
            choices: vec![
                theme("default", None),
                theme("old", Some("too old")),
                theme("light", None),
            ],
            chosen: "default".into(),
            locked: None,
            fields: Vec::new(),
        }],
        ..Preferences::default()
    }
}

fn pages(preferences: Preferences) -> SettingsPages {
    let mut pages = SettingsPages::new();
    pages.set_preferences(preferences);
    pages
}

/// Presses `inputs`, returning what the last one asked for.
fn press(pages: &mut SettingsPages, inputs: &[NavInput]) -> Option<SettingsRequest> {
    let mut last = None;
    for &input in inputs {
        last = match pages.handle_input(input) {
            Outcome::Request(request) => Some(request),
            _ => None,
        };
    }
    last
}

#[test]
fn the_sections_stay_beside_the_page() {
    let mut pages = pages(preferences());
    let sections = pages.view().sections.into_iter();
    let sections: Vec<_> = sections.map(|row| row.label).collect();
    let shared = ["Interface", "Sound", "Input", "Library", "Utilities"];
    let kinds = ["Games", "Video", "Music", "Comics", "Photos"];
    assert_eq!(sections, [&shared[..], &kinds].concat());
    press(&mut pages, &[Down; 5]);
    let preview = pages.view();
    assert!(preview.in_sections);
    assert_eq!(preview.section, 5);
    assert_eq!(preview.page, "Kind(Game)");
    assert_eq!(preview.rows[0].value, "DEFAULT");

    let opened = press(&mut pages, &[Right]);
    assert_eq!(opened, Some(SettingsRequest::Refresh));
    let view = pages.view();
    assert!(!view.in_sections);
    assert_eq!((view.section, &view.page), (5, &preview.page));
    assert_eq!(view.rows, preview.rows);

    // Left changes a row that has levels, and else goes to the sections.
    open(&mut pages, &["Interface"]);
    let size = press(&mut pages, &[Down, Left]);
    assert!(matches!(size, Some(SettingsRequest::Size(_))));
    assert_eq!(press(&mut pages, &[Up, Left]), None);
    assert!(pages.view().in_sections);

    // What the desktop has to allow is only asked for: the switch follows once it has.
    let labels = pages.view().rows;
    let key = labels
        .iter()
        .position(|row| row.label == "Overlay with Shift+Tab");
    open(&mut pages, &["Interface"]);
    let asked = press(&mut pages, &vec![Down; key.unwrap()]).or(press(&mut pages, &[Confirm]));
    assert_eq!(asked, Some(SettingsRequest::OverlayKey(true)));

    // Further in, only back leaves a page.
    open(&mut pages, &["Games", "Emulators"]);
    press(&mut pages, &[Left]);
    assert_eq!(pages.view().page, "Emulators");
    assert_eq!(pages.view().section, 5);
}

#[test]
fn values_are_chosen_from_a_list_over_the_page() {
    let mut pages = pages(Preferences {
        language: Language::Bracketed,
        ..preferences()
    });
    open(&mut pages, &["Interface"]);
    let before = pages.view();
    assert_eq!(before.rows[0].control, ViewControl::Choice);
    assert_eq!(before.choices, None);
    assert_eq!(press(&mut pages, &[Confirm]), None);
    let view = pages.view();
    assert_eq!((&view.page, &view.rows), (&before.page, &before.rows));
    assert_eq!((view.focused, view.in_sections), (0, false));
    let choices = view.choices.unwrap();
    assert_eq!(choices.rows.len(), Language::ALL.len());
    // Focus begins on the one in use, and stays in the list.
    let used = |row: &ViewSettingsRow| row.control == ViewControl::Chosen;
    assert_eq!(choices.rows.iter().position(used), Some(choices.focused));
    press(&mut pages, &[Down; 9]);
    let last = pages.view().choices.unwrap().focused;
    assert_eq!(last, Language::ALL.len() - 1);
    assert_eq!(press(&mut pages, &[Left, Right]), None);
    assert!(matches!(pages.handle_input(Up), Outcome::Handled));
    for _ in Language::ALL {
        assert!(matches!(pages.handle_input(Up), Outcome::Handled));
    }
    assert_eq!(pages.view().choices.unwrap().focused, 0);

    // Going back changes nothing.
    press(&mut pages, &[Back]);
    assert_eq!(pages.view(), before);

    // The mouse chooses, too, and another row closes the list.
    pages.pick_row(0);
    let Outcome::Request(request) = pages.pick_choice(0) else {
        panic!("nothing was chosen");
    };
    assert_eq!(request, SettingsRequest::Language(Language::ALL[0]));
    assert_eq!(pages.view().choices, None);
    assert!(matches!(pages.pick_choice(0), Outcome::Handled));
    pages.pick_row(0);
    pages.pick_row(3);
    let view = pages.view();
    assert_eq!((view.choices, view.focused), (None, 3));
}

/// Goes from the sections to the page behind the rows with these `labels`, returning what
/// opening it asked for.
fn open(pages: &mut SettingsPages, labels: &[&str]) -> Option<SettingsRequest> {
    pages.reset();
    let mut last = None;
    for label in labels {
        focus(pages, label);
        last = press(pages, &[Confirm]);
    }
    last
}

/// Goes down to the row with this `label`.
fn focus(pages: &mut SettingsPages, label: &str) {
    let view = pages.view();
    let rows = if view.in_sections {
        &view.sections
    } else {
        &view.rows
    };
    let Some(row) = rows.iter().position(|row| row.label == label) else {
        panic!("no {label} in {rows:?}");
    };
    pages.focus(row);
}

/// What focus is among: the values to choose from if they are open, and else the rows.
fn labels(pages: &SettingsPages) -> Vec<String> {
    let view = pages.view();
    let rows = view.choices.map_or(view.rows, |choices| choices.rows);
    let rows = rows.into_iter();
    let shown = |row: ViewSettingsRow| match row.control {
        ViewControl::Switch(true) => "On".into(),
        ViewControl::Switch(false) => "Off".into(),
        ViewControl::Chosen => format!("{}✓", row.value),
        _ => row.value,
    };
    rows.map(|row| format!("{} {}", row.label.clone(), shown(row)))
        .collect()
}

/// Presses `inputs`, carrying out the last request for the settings of games.
fn set_up(pages: &mut SettingsPages, inputs: &[NavInput]) -> GameSettings {
    let Some(SettingsRequest::Game(scope, settings)) = press(pages, inputs) else {
        panic!("no settings asked for");
    };
    let mut preferences = pages.preferences.clone();
    preferences.players.set_games(scope, settings.clone());
    pages.set_preferences(preferences);
    settings
}
