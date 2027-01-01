use super::*;

#[test]
fn a_theme_is_chosen_from_the_list() {
    let mut pages = pages(preferences());
    let games = open(&mut pages, &["Games"]);
    assert_eq!(games, Some(SettingsRequest::Refresh));
    assert_eq!(pages.view().rows[0].value, "DEFAULT");
    press(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages), ["DEFAULT ✓", "OLD ", "LIGHT "]);
    assert_eq!(
        press(&mut pages, &[Down, Down, Down, Confirm]),
        Some(SettingsRequest::Theme(ContentKind::Game, "light".into()))
    );
    assert_eq!(pages.view().choices, None);
    press(&mut pages, &[Back]);
    assert!(pages.view().in_sections);
    press(&mut pages, &[Up; 5]);
    assert!(matches!(pages.handle_input(Back), Outcome::Leave));
    assert!(matches!(pages.handle_input(Up), Outcome::Above));
}

#[test]
fn what_cannot_be_chosen_says_why() {
    let mut themes = pages(preferences());
    open(&mut themes, &["Games", "Theme"]);
    assert_eq!(press(&mut themes, &[Down, Confirm]), None);
    assert_eq!(themes.view().note, "too old");
    assert!(!themes.view().choices.unwrap().rows[1].enabled);
    press(&mut themes, &[Down]);
    assert_ne!(themes.view().note, "too old");

    let mut preferences = preferences();
    preferences.themes[0].locked = Some("line 3".into());
    let mut locked = pages(preferences);
    open(&mut locked, &["Games", "Theme"]);
    assert_eq!(press(&mut locked, &[Confirm]), None);
    assert_eq!(locked.view().note, "line 3");
}

#[test]
fn games_are_set_up_on_the_page_of_retroarch() {
    let mut pages = pages(preferences());
    open(&mut pages, &["Games", "Emulators"]);
    assert_eq!(labels(&pages)[0], "RetroArch Built in");
    press(&mut pages, &[Confirm]);
    assert_eq!(
        labels(&pages),
        [
            "Aspect ratio Not set",
            "Integer scaling Not set",
            "Smoothing Not set",
            "3D resolution Not set · 1×",
            "Anti-aliasing Not set · Off",
            "Save on exit, load at start Not set",
            "Rewind Not set",
            "Fast-forward speed Not set",
            "Run-ahead Not set",
            "Update ",
        ]
    );
    let aspect = set_up(&mut pages, &[Confirm, Down, Confirm]).aspect;
    assert_eq!(aspect, Some(Aspect::Core));
    let scaled = set_up(&mut pages, &[Down, Confirm, Down, Confirm]);
    assert_eq!(scaled.integer_scale, Some(true));
    press(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages), ["Not set ", "On ✓", "Off "]);
    let scaled = set_up(&mut pages, &[Down, Confirm]);
    assert_eq!(scaled.integer_scale, Some(false));
    assert_eq!(pages.view().focused, 1, "focus stays");
    assert_eq!(labels(&pages)[1], "Integer scaling Off");
    let scaled = set_up(&mut pages, &[Confirm, Up, Up, Confirm]);
    assert_eq!(scaled.integer_scale, None);
    let lag = set_up(&mut pages, &[Down, Down, Confirm, Down, Confirm]);
    assert_eq!(lag.scale, Some(1));
    press(&mut pages, &[Down; 5]);
    press(&mut pages, &[Confirm]);
    let lag = set_up(&mut pages, &[&[Down; 20][..], &[Confirm]].concat());
    assert_eq!(lag.run_ahead, Some(MOST_RUN_AHEAD));
    assert_eq!(lag.aspect, Some(Aspect::Core), "the others stay");
}

#[test]
fn a_game_has_a_part_of_the_screen_where_that_can_be() {
    let mut pages = pages(Preferences {
        decorates: true,
        ..preferences()
    });
    open(&mut pages, &["Games", "Display"]);
    let all = ["Not set ✓", "Full screen ", "Decorated "];
    assert_eq!(labels(&pages), all);
    let set = set_up(&mut pages, &[Down, Down, Confirm]);
    assert_eq!(set.mode, Some(Mode::Decorated));
}

#[test]
fn games_are_drawn_by_the_card_that_is_chosen() {
    let card = |id: &str, name: &str| GraphicsCard {
        id: id.into(),
        name: name.into(),
    };
    let mut preferences = Preferences {
        graphics_cards: vec![card("0:2", "Intel")],
        ..preferences()
    };
    let has_row = |pages: &SettingsPages| {
        let mut rows = labels(pages).into_iter();
        rows.any(|row| row.starts_with("Graphics card"))
    };
    let mut alone = pages(preferences.clone());
    open(&mut alone, &["Games"]);
    assert!(!has_row(&alone), "there is nothing to choose");

    preferences.graphics_cards.push(card("1:0", "NVIDIA"));
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Games", "Graphics card"]);
    assert_eq!(labels(&pages), ["Not set ✓", "Intel ", "NVIDIA "]);
    let set = set_up(&mut pages, &[Down, Down, Confirm]);
    assert_eq!(set.card.as_deref(), Some("1:0"));
    assert!(labels(&pages).contains(&"Graphics card NVIDIA".into()));

    // It was taken out since.
    preferences.players = pages.preferences.players.clone();
    preferences.graphics_cards[1] = card("2:0", "AMD");
    pages.set_preferences(preferences);
    assert!(labels(&pages).contains(&"Graphics card Not set".into()));
}

#[test]
fn what_a_theme_lets_users_change_has_a_control_of_its_kind() {
    let option = |value: &str| FieldOption {
        value: value.into(),
        label: value.to_uppercase(),
        color: match value {
            "red" => Some([255, 0, 0]),
            "blue" => Some([0, 0, 255]),
            _ => None,
        },
    };
    let field = |name: &str, options: &[&str], is_range, value: &str| ThemeField {
        name: name.into(),
        label: name.to_uppercase(),
        options: options.iter().copied().map(option).collect(),
        is_range,
        value: value.into(),
        original: "1".into(),
    };
    let mut preferences = preferences();
    let views = &mut preferences.layout.themes[ContentKind::Game as usize];
    views.collections.allowed.clear();
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Games"]);
    let rows = labels(&pages);
    assert_eq!(
        rows,
        ["Theme DEFAULT", "Emulators ", "Filter Not set", "PC games "],
        "nothing to change"
    );

    preferences.themes[0].fields = vec![
        field("gap", &["1", "2"], true, "1"),
        field("tint", &["blue", "red"], false, "blue"),
        field("blur", &["false", "true"], false, "true"),
        field("font", &["thin", "bold"], false, "thin"),
    ];
    pages.set_preferences(preferences.clone());
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(pages.view().page, "ThemeFields(Game)");
    assert_eq!(
        labels(&pages),
        [
            "GAP 1",
            "TINT BLUE",
            "BLUR On",
            "FONT THIN",
            "Reset to the theme's own "
        ]
    );
    let to = |name: &str, value: &str| {
        let kind = ContentKind::Game;
        Some(SettingsRequest::ThemeField(kind, name.into(), value.into()))
    };
    // A range has ends, colors go around.
    assert_eq!(press(&mut pages, &[Left]), None);
    assert_eq!(press(&mut pages, &[Right]), to("gap", "2"));
    assert_eq!(press(&mut pages, &[Down, Left]), to("tint", "red"));

    preferences.themes[0].fields[0].value = "2".into();
    preferences.themes[0].fields[1].value = "red".into();
    pages.set_preferences(preferences);
    let controls: Vec<_> = pages
        .view()
        .rows
        .into_iter()
        .map(|row| row.control)
        .collect();
    let tints = ViewControl::Colors {
        all: vec![[0, 0, 255], [255, 0, 0]],
        at: 1,
    };
    let gap = ViewControl::Level { at: 1, last: 1 };
    let blur = ViewControl::Switch(true);
    let expected = [gap, tints, blur, ViewControl::Choice, ViewControl::None];
    assert_eq!(controls, expected);
    assert_eq!(press(&mut pages, &[Up, Right]), None);
    let font = press(&mut pages, &[Down, Down, Down, Confirm, Down, Confirm]);
    assert_eq!(font, to("font", "bold"));
    let reset = press(&mut pages, &[Down, Confirm]);
    assert_eq!(reset, Some(SettingsRequest::ResetTheme(ContentKind::Game)));
}

#[test]
fn photos_that_cannot_be_shown_are_counted_in_the_settings_for_photos() {
    let last = |photos_not_shown| {
        let mut pages = pages(Preferences {
            photos_not_shown,
            ..preferences()
        });
        open(&mut pages, &["Photos"]);
        pages.view().rows.last().unwrap().clone()
    };
    let row = last(12);
    let shown = (&*row.label, &*row.value);
    assert_eq!(shown, ("Photos that cannot be shown", "12"));
    assert_ne!(last(0).label, row.label);
}

#[test]
fn the_codec_of_cisco_can_be_turned_off_where_its_name_is_read() {
    let row = |codec| {
        let mut pages = pages(Preferences {
            codec,
            ..preferences()
        });
        open(&mut pages, &["Video"]);
        let last = pages.view().rows.len() - 1;
        let row = pages.view().rows[last].clone();
        press(&mut pages, &vec![Down; last]);
        (row, press(&mut pages, &[Confirm]))
    };
    for on in [true, false] {
        let (row, asked) = row(Some(on));
        // The license has these words.
        let words = "OpenH264 Video Codec provided by Cisco Systems, Inc.";
        assert_eq!((&*row.label, row.control), (words, ViewControl::Switch(on)));
        assert_eq!(asked, Some(SettingsRequest::Codec(!on)));
    }
    assert!(!row(None).0.label.contains("Cisco"));
}
