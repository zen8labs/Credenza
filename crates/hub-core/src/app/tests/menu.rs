use super::*;
use crate::collections::{Contents, Own};
use crate::emulator::{Emulator, Offer, Upkeep};
use crate::hardware::GraphicsCard;
use crate::player::{GameSettings, Graphics};
use crate::system::System;
use crate::view::ViewControl;

/// What there is to do about a collection that is as it was found.
const COLLECTION: [&str; 6] = [
    "Player",
    "Details",
    "Favorite",
    "Add to collection",
    "Show in tab",
    "On Home",
];

#[test]
fn a_menu_is_about_the_focused_card() {
    let mut app = AppState::new(library());
    let refresh = Some(Effect::Settings(SettingsRequest::Refresh));
    assert_eq!(press(&mut app, &[Menu]), refresh, "all games");
    assert_eq!(menu_rows(&app), ["Show in tab On"]);
    press(&mut app, &[Back]);
    assert!(app.view().settings.is_none());
    assert_eq!(press(&mut app, &[Right, Right, Menu]), refresh);
    let view = app.view();
    assert_eq!(
        view.menu.as_ref().map(|menu| menu.title.as_str()),
        Some("SNES")
    );
    let sections = view.settings.unwrap().sections;
    let labels = sections.iter().map(|row| row.label.as_str());
    assert_eq!(labels.collect::<Vec<_>>(), COLLECTION);
    // The page it was opened on is still there.
    assert_eq!(
        (view.heading.as_str(), view.theme),
        ("Games", Some(ContentKind::Game))
    );
    assert_eq!(titles(&app), ["All Games", "NES", "SNES"]);
    assert_eq!(view.detail.unwrap().title, "SNES");
    // What is behind it does not react.
    press(&mut app, &[Up, Filter, Favorite, Right]);
    let view = app.view();
    assert_eq!((view.zone, view.menu.is_some()), (Zone::Grid, true));
    press(&mut app, &[Back, Back]);
    let view = app.view();
    assert!(!view.menu.is_some() && view.settings.is_none());
    assert_eq!(focused_title(&app), "SNES");

    press(&mut app, &[Confirm, Right, Menu]);
    assert_eq!(menu_title(&app), "B");
    press(&mut app, &[Menu]);
    assert_eq!(focused_title(&app), "B");
    press(&mut app, &[Menu, NextTab]);
    assert!(!app.view().menu.is_some());
    press(&mut app, &[Right, Menu]);
    let sections = app.view().settings.unwrap().sections;
    let labels = sections.iter().map(|row| row.label.as_str());
    assert_eq!(labels.collect::<Vec<_>>(), COLLECTION);
}

/// Does what the menu asks for with `inputs`, as the adapter does.
pub(super) fn enter(
    app: &mut AppState,
    edits: &mut Edits,
    inputs: &[NavInput],
    text: Option<&str>,
) {
    let effect = press(app, inputs);
    let request = match text {
        Some(text) => app.submit_text(text),
        None => effect.map(|effect| match effect {
            Effect::Settings(request) => request,
            other => panic!("unexpected {other:?}"),
        }),
    };
    let Some(SettingsRequest::Edit(target, field, edit)) = request else {
        panic!("nothing was entered: {request:?}");
    };
    edits.set(&target, field, edit);
    app.set_edits(edits.clone());
}

#[test]
fn details_are_changed_in_the_menu() {
    let episode = |title: &str, show: &str| {
        let details = ItemDetails::Video {
            show: Some(show.into()),
            season: Some(1),
            episode: None,
        };
        LibraryItem::new(title, format!("/v/{title}"), None, details)
    };
    let items = vec![episode("Pilot", "Fire Fly"), episode("Safe", "Firefly")];
    let mut app = AppState::new(Library::from_items(items.clone()));
    let mut edits = Edits::default();
    press(&mut app, &[NextTab, Confirm]);
    assert_eq!(titles(&app), ["Pilot", "Safe"]);
    press(&mut app, &[Menu, Down, Down, Down, Confirm]);
    let row = |app: &AppState, index: usize| {
        let row = app.view().settings.unwrap().rows[index].clone();
        format!("{} {}", row.label, row.value)
    };
    assert_eq!(row(&app, 2), "Show Fire Fly");

    // Into the other collection.
    enter(
        &mut app,
        &mut edits,
        &[Down, Down, Confirm, Confirm],
        Some("Firefly"),
    );
    assert_eq!(row(&app, 2), "Show ✎ Firefly");
    assert_eq!(app.view().settings.unwrap().focused, 2);
    press(&mut app, &[Menu, Back]);
    assert_eq!(titles(&app), ["All Video", "Firefly"]);

    // A title cannot be empty, and a season is a number.
    press(
        &mut app,
        &[
            Right, Confirm, Menu, Down, Down, Down, Confirm, Confirm, Confirm,
        ],
    );
    for (text, problem) in [(" ", "empty"), ("", "empty")] {
        assert_eq!(app.submit_text(text), None);
        assert!(app.view().settings.unwrap().note.contains(problem));
        assert!(app.view().typing.is_some(), "still to be entered");
    }
    press(&mut app, &[Back, Back, Down, Down, Down, Confirm, Confirm]);
    assert_eq!(app.submit_text("one"), None);
    assert!(app.view().settings.unwrap().note.contains("number"));
    press(&mut app, &[Back]);
    enter(&mut app, &mut edits, &[Down, Confirm], None);
    assert_eq!(row(&app, 3), "Season ✎ ");

    // The name on top is the new one; a new scan and answers leave it alone.
    enter(
        &mut app,
        &mut edits,
        &[Up, Up, Up, Confirm, Confirm],
        Some("Serenity"),
    );
    assert_eq!(menu_title(&app), "Serenity");
    app.replace_library(Library::from_items(items));
    let found = Metadata {
        year: Some(2002),
        ..Metadata::default()
    };
    app.set_found(HashMap::from([(app.library().items()[0].id, found)]));
    press(&mut app, &[Menu]);
    assert_eq!(titles(&app), ["Serenity", "Safe"], "it has no season");
    assert_eq!(app.view().entries[0].subtitle, "Firefly · 2002");

    // Put back, one by one.
    press(&mut app, &[Menu, Down, Down, Down, Confirm]);
    for down in [0, 2, 1] {
        let mut inputs = vec![Down; down];
        inputs.extend([Confirm, Down, Down, Confirm]);
        if down == 0 {
            inputs = vec![Confirm, Down, Confirm];
        }
        enter(&mut app, &mut edits, &inputs, None);
    }
    assert_eq!(edits, Edits::default());
    assert_eq!(menu_title(&app), "Pilot");
}

#[test]
fn a_collection_keeps_what_it_has_under_another_name() {
    let issue = |series: &str, number: &str| {
        let details = ItemDetails::Comic {
            series: Some(series.into()),
            number: Some(number.into()),
        };
        let title = format!("{series} {number}");
        LibraryItem::new(&title, format!("/c/{title}"), None, details)
    };
    let items = vec![
        issue("Bone", "1"),
        issue("Bone Vol 2", "2"),
        issue("Akira", "1"),
    ];
    let series = |name: &str| Group::Series(name.into());
    let view = Query::group(series("Bone Vol 2")).sorted(Sort::TitleAsc);
    let mut layout = Layout::default();
    layout.set_query(&view, ViewType::List);
    layout.toggle_shelf(&series("Bone Vol 2"));

    let mut app = AppState::new(Library::from_items(items));
    app.set_layout(layout.clone());
    let own = Collections::new(vec![Own {
        name: "Kept".into(),
        contents: Contents::Filter(view),
    }]);
    app.set_own(own.clone());
    let mut edits = Edits::default();
    press(&mut app, &[&[PrevTab; 3][..], &[Right; 4]].concat());
    let all = ["All Comics", "Kept", "Akira", "Bone", "Bone Vol 2"];
    assert_eq!(titles(&app), all);

    // Another name, and everything goes along.
    press(&mut app, &[Menu]);
    assert_eq!(menu_title(&app), "Bone Vol 2");
    enter(
        &mut app,
        &mut edits,
        &[Down, Down, Confirm, Confirm, Confirm],
        Some("Zot"),
    );
    assert_eq!(menu_title(&app), "Zot");
    press(&mut app, &[Menu]);
    assert_eq!(focused_title(&app), "Zot");
    press(&mut app, &[Confirm]);
    assert_eq!(app.view().view_type, ViewType::List);
    press(&mut app, &[Back, Left, Left, Left, Confirm]);
    assert_eq!(titles(&app), ["Bone Vol 2 2"], "the filter follows");
    press(&mut app, &[Back, NextTab, NextTab, NextTab]);
    assert_eq!(app.view().shelves[0].title, "Zot");

    // The name of the other makes them one.
    press(
        &mut app,
        &[&[PrevTab; 3][..], &[Right; 3], &[Menu]].concat(),
    );
    press(&mut app, &[Down, Down, Confirm]);
    enter(&mut app, &mut edits, &[Confirm, Confirm], Some("Bone"));
    press(&mut app, &[Menu]);
    assert_eq!(titles(&app), ["All Comics", "Kept", "Akira", "Bone"]);
    assert_eq!(app.view().entries[3].subtitle, "2 items");
    // What is entered now counts for both.
    press(&mut app, &[Menu, Down, Confirm]);
    let settings = ComicSettings {
        direction: Some(ReadingDirection::LeftToRight),
        ..ComicSettings::default()
    };
    let both = [series("Bone"), series("Bone Vol 2")].map(Scope::Group);
    let request = SettingsRequest::Comic(both.into(), settings);
    let direction = press(&mut app, &[Confirm, Down, Confirm]);
    assert_eq!(direction, Some(Effect::Settings(request)));
    press(&mut app, &[Back, Down, Confirm, Down]);
    enter(&mut app, &mut edits, &[Confirm, Confirm], Some("Cartoons"));
    assert_eq!(app.view().detail.unwrap().description, "Cartoons");
    press(&mut app, &[Up, Confirm, Down, Down]);
    // And they are taken apart, with what they had.
    let rows = app.view().settings.unwrap().rows;
    assert_eq!(rows.len(), 2, "a name cannot be left empty");
    assert_eq!(rows[1].value, "Bone / Bone Vol 2");
    enter(&mut app, &mut edits, &[Confirm], None);
    press(&mut app, &[Menu]);
    assert_eq!(titles(&app), all);
    assert_eq!(*app.own(), own);
    press(&mut app, &[Right, Confirm]);
    assert_eq!(app.view().heading, "Comics · Bone Vol 2");
    assert_eq!(app.view().view_type, ViewType::List);
}

#[test]
fn a_series_and_a_comic_are_set_up_in_their_menus() {
    let details = ItemDetails::Comic {
        series: Some("Akira".into()),
        number: Some("1".into()),
    };
    let issue = LibraryItem::new("Akira 1", "/c/akira 1.cbz", None, details);
    let mut app = AppState::new(Library::from_items(vec![issue.clone()]));
    let mut preferences = Preferences::default();
    let mut set_up = |app: &mut AppState, inputs: &[NavInput]| {
        let Some(Effect::Settings(SettingsRequest::Comic(scopes, settings))) = press(app, inputs)
        else {
            panic!("nothing was set");
        };
        for scope in &scopes {
            preferences.players.set_comics(scope.clone(), settings);
        }
        app.set_preferences(preferences.clone());
        scopes
    };
    let values = |app: &AppState| -> Vec<String> {
        let rows = listed(app).into_iter();
        rows.map(|row| row.value).collect()
    };
    press(&mut app, &[PrevTab, PrevTab, PrevTab, Right, Menu]);
    assert_eq!(app.view().settings.unwrap().sections[1].label, "Reader");
    press(&mut app, &[Down, Confirm]);
    assert_eq!(values(&app)[..7], ["Not set"; 7]);
    assert_eq!(values(&app)[7..], ["Not set · Full screen"]);
    let series = Scope::Group(Group::Series("Akira".into()));
    let only_series = std::slice::from_ref(&series);
    let last = [&[Confirm][..], &[Down; 9], &[Confirm]].concat();
    assert_eq!(set_up(&mut app, &last), only_series);
    press(&mut app, &[Down]);
    assert_eq!(set_up(&mut app, &last), only_series);
    assert_eq!(values(&app)[..2], ["Long strip", "Off"]);

    press(&mut app, &[Menu, Confirm, Menu, Down, Down, Confirm]);
    assert_eq!(menu_title(&app), "Akira 1");
    assert_eq!(values(&app)[0], "Not set · Long strip");
    let first = set_up(&mut app, &[Confirm, Down, Confirm]);
    assert_eq!(first, [Scope::Item(issue.id)]);
    assert_eq!(values(&app)[0], "Left to right");

    let (settings, usual) = app.comic_settings(&issue, &preferences.players);
    assert_eq!(settings.direction, Some(ReadingDirection::LeftToRight));
    assert_eq!((settings.two_pages, usual), (Some(false), None));
}

#[test]
fn music_is_set_up_for_all_an_album_and_a_track() {
    let track = song("a", "Q", Some("One"), 1);
    let mut app = AppState::new(Library::from_items(vec![track.clone()]));
    let mut preferences = Preferences::default();
    let mut set_up = |app: &mut AppState, inputs: &[NavInput]| {
        let Some(Effect::Settings(SettingsRequest::Listening(scopes, settings))) =
            press(app, inputs)
        else {
            panic!("nothing was set");
        };
        for scope in &scopes {
            let players = &mut preferences.players;
            players.set_music(scope.clone(), settings.clone());
        }
        app.set_preferences(preferences.clone());
        scopes
    };
    let rows = |app: &AppState| -> Vec<(String, String)> {
        let rows = listed(app).into_iter();
        rows.map(|row| (row.label, row.value)).collect()
    };
    let all = Scope::Kind(ContentKind::Music);

    press(&mut app, &[&[PrevTab][..], &[Down; 7], &[Confirm]].concat());
    let first = rows(&app).iter().position(|row| row.0 == "ReplayGain");
    press(&mut app, &vec![Down; first.unwrap()]);
    let all = std::slice::from_ref(&all);
    let last = [&[Confirm][..], &[Down; 9], &[Confirm]].concat();
    assert_eq!(set_up(&mut app, &last), all);

    // An album has less, and a track more.
    press(&mut app, &[NextTab, NextTab, NextTab]);
    assert_eq!(app.view().heading, "Music");
    press(&mut app, &[Right, Right, Menu, Down, Down, Down, Confirm]);
    assert_eq!(menu_title(&app), "One — Q");
    assert_eq!(rows(&app).len(), 3);
    assert_eq!(rows(&app)[0].1, "Not set · Album");
    let album = set_up(&mut app, &[Confirm, Down, Confirm]);
    assert!(matches!(&*album, [Scope::Group(Group::Album { .. })]));
    press(&mut app, &[Menu, Confirm, Menu, Down, Down, Down, Confirm]);
    assert_eq!(menu_title(&app), "a");
    assert_eq!(rows(&app).len(), 6);
    assert_eq!(rows(&app)[0].1, "Not set · Off");
    // What is a little quieter or louder is next to what is usual.
    let quieter = set_up(&mut app, &[Down, Down, Confirm, Up, Confirm]);
    assert_eq!(quieter, [Scope::Item(track.id)]);
    assert_eq!(rows(&app)[2].1, "90%");

    let settings = app.track_settings(&track, &preferences.players);
    let expected = MusicSettings {
        replay_gain: Some(crate::ReplayGain::Off),
        volume: Some(90),
        ..MusicSettings::default()
    };
    assert_eq!(settings, expected, "the device is not up to a track");
}

#[test]
fn videos_are_set_up_for_all_a_show_and_an_episode() {
    let details = ItemDetails::Video {
        show: Some("S".into()),
        season: Some(1),
        episode: Some(1),
    };
    let episode = LibraryItem::new("e", "/v/e", None, details);
    let mut app = AppState::new(Library::from_items(vec![episode.clone()]));
    let mut preferences = Preferences::default();
    let mut set_up = |app: &mut AppState, inputs: &[NavInput]| {
        let Some(Effect::Settings(SettingsRequest::Watching(scopes, settings))) =
            press(app, inputs)
        else {
            panic!("nothing was set");
        };
        for scope in &scopes {
            let players = &mut preferences.players;
            players.set_videos(scope.clone(), settings.clone());
        }
        app.set_preferences(preferences.clone());
        scopes
    };
    let rows = |app: &AppState| -> Vec<(String, String)> {
        let rows = listed(app).into_iter();
        rows.map(|row| (row.label, row.value)).collect()
    };

    // On the page for videos.
    press(&mut app, &[&[PrevTab][..], &[Down; 6], &[Confirm]].concat());
    let first = rows(&app).iter().position(|row| row.0 == "Audio language");
    let first = first.unwrap();
    assert_eq!(rows(&app).len() - first, 11);
    press(&mut app, &vec![Down; first]);
    press(&mut app, &[Confirm]);
    assert_eq!(
        rows(&app)[..2]
            .iter()
            .map(|row| &*row.0)
            .collect::<Vec<_>>(),
        ["Not set", "Arabic"]
    );
    let all = Scope::Kind(ContentKind::Video);
    assert_eq!(
        set_up(&mut app, &[Down, Down, Confirm]),
        std::slice::from_ref(&all)
    );
    assert_eq!(rows(&app)[first].1, "Chinese");
    let off = [Down, Down, Confirm, Down, Down, Confirm];
    assert_eq!(set_up(&mut app, &off), [all]);
    assert_eq!(rows(&app)[first + 2].1, "Off");

    // A show has less, and an episode more.
    press(&mut app, &[NextTab, NextTab]);
    assert_eq!(app.view().heading, "Video");
    press(&mut app, &[Right, Menu, Down, Confirm]);
    assert_eq!(menu_title(&app), "S");
    assert_eq!(rows(&app).len(), 9);
    assert_eq!(rows(&app)[0].1, "Not set · Chinese");
    assert_eq!(rows(&app)[2].1, "Not set · Off");
    let show = set_up(&mut app, &[Down, Down, Down, Confirm, Down, Confirm]);
    assert_eq!(show, [Scope::Group(Group::Show("S".into()))]);
    press(&mut app, &[Menu, Confirm, Menu, Down, Down, Confirm]);
    assert_eq!(menu_title(&app), "e");
    assert_eq!(rows(&app).len(), 14);
    assert_eq!(rows(&app)[3].1, "Not set · 110%");
    let delayed = set_up(
        &mut app,
        &[&[Down; 11][..], &[Confirm, Up, Confirm]].concat(),
    );
    assert_eq!(delayed, [Scope::Item(episode.id)]);
    assert_eq!(rows(&app)[11].1, "-0.1 s");
    set_up(&mut app, &[Up, Confirm, Down, Confirm]);
    assert_eq!(rows(&app)[10].1, "1");

    let settings = app.video_settings(&episode, &preferences.players);
    let expected = VideoSettings {
        subtitle_size: Some(110),
        subtitle_track: Some(1),
        audio_delay: Some(-100),
        ..VideoSettings::default()
    };
    assert_eq!(settings, expected, "the language is for all");
}

#[test]
fn an_entry_of_a_service_is_chosen() {
    let mut app = AppState::new(library());
    let mut matches = Matches::default();
    // Without lookups there is nothing to choose.
    press(&mut app, &[Confirm, Menu]);
    let labels = |app: &AppState| {
        let sections = app.view().settings.unwrap().sections.into_iter();
        sections.map(|row| row.label).collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&app),
        [
            "Play",
            "Player",
            "Details",
            "Favorite",
            "Add to collection",
            "Hide"
        ]
    );
    app.set_preferences(Preferences {
        online: true,
        ..Preferences::default()
    });
    assert_eq!(labels(&app)[3], "Online match");
    press(&mut app, &[Down, Down, Down, Confirm]);
    let rows = app.view().settings.unwrap().rows;
    assert_eq!(rows.len(), 1, "RAWG needs a key");
    assert_eq!(rows[0].value, "Automatic");

    let ask = |effect| match effect {
        Some(Effect::Settings(SettingsRequest::Candidates(question))) => question,
        other => panic!("nothing was asked: {other:?}"),
    };
    let first = ask(press(&mut app, &[Confirm]));
    let title = menu_title(&app);
    assert_eq!((first.service, &first.name), (Service::Libretro, &title));
    assert_eq!(app.view().settings.unwrap().note, "Searching…");

    // Another name, before there is an answer to the first.
    press(&mut app, &[Confirm]);
    let Some(SettingsRequest::Candidates(second)) = app.submit_text("Zelda") else {
        panic!("nothing was asked");
    };
    assert_eq!(second.name, "Zelda");
    let candidate = |title: &str| Candidate {
        entry: Entry {
            id: title.to_lowercase(),
            title: title.into(),
        },
        about: "1991".into(),
    };
    app.set_candidates(&first, Ok(vec![candidate("Old")]));
    assert_eq!(app.view().settings.unwrap().rows.len(), 3);
    app.set_candidates(&second, Ok(vec![candidate("A"), candidate("B")]));
    let settings = app.view().settings.unwrap();
    assert_eq!((settings.rows.len(), settings.focused), (5, 3));
    assert_eq!(
        (&*settings.rows[4].label, &*settings.rows[4].value),
        ("B", "1991")
    );

    let chosen = press(&mut app, &[Down, Confirm]);
    let Some(Effect::Settings(SettingsRequest::Match(target, service, to))) = chosen else {
        panic!("nothing was chosen: {chosen:?}");
    };
    matches.set(&target, service, to);
    app.set_matches(matches);
    assert_eq!(app.view().settings.unwrap().rows[0].value, "B");
    press(&mut app, &[Confirm]);
    app.set_candidates(&first, Err("offline".into()));
    assert_eq!(app.view().settings.unwrap().note, "offline");
}

#[test]
fn hidden_items_are_nowhere_but_in_their_list() {
    let mut app = AppState::new(library());
    let mut hidden = Hidden::default();
    press(&mut app, &[Confirm]);
    let before = titles(&app);
    let hide = |app: &mut AppState, hidden: &mut Hidden| {
        press(app, &[Menu, Down, Down, Down, Down, Down]);
        // Only confirm does it, as right leads into the other sections.
        assert_eq!(press(app, &[Right]), None);
        let Some(Effect::Settings(SettingsRequest::Hide(id))) = press(app, &[Confirm]) else {
            panic!("nothing was hidden");
        };
        hidden.hide(app.library().get(id).unwrap().kept());
        app.set_hidden(hidden.clone());
    };
    hide(&mut app, &mut hidden);
    let view = app.view();
    assert!(!view.menu.is_some());
    assert_eq!(titles(&app), before[1..]);
    assert_eq!(app.library_for_lookups().len(), library().len() - 1);
    // What is found goes to the right items.
    let last = app.library().items().last().unwrap().id;
    let about = |year| Metadata {
        year: Some(year),
        ..Metadata::default()
    };
    app.add_found([(last, about(1999))].into());
    let items = app.library().items().iter();
    let found: Vec<_> = items
        .filter(|item| item.metadata.year == Some(1999))
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, last);

    press(&mut app, &[Back, NavInput::Search]);
    app.edit_text(&before[0]);
    assert!(!titles(&app).contains(&before[0]));

    app.set_preferences(Preferences {
        hidden: hidden.clone(),
        ..Preferences::default()
    });
    press(&mut app, &[Back, Back, Back, PrevTab]);
    press(&mut app, &[Down, Down, Down, Confirm]);
    let rows = app.view().settings.unwrap().rows;
    assert_eq!(rows.last().unwrap().label, "Hidden items");
    assert_eq!(rows.last().unwrap().value, "1");
    press(&mut app, &vec![Down; rows.len()]);
    press(&mut app, &[Confirm]);
    assert_eq!(app.view().settings.unwrap().rows[0].label, before[0]);
    let Some(Effect::Settings(SettingsRequest::Show(id))) = press(&mut app, &[Confirm]) else {
        panic!("nothing was shown");
    };
    hidden.show(id);
    app.set_hidden(hidden);
    assert_eq!(app.library().len(), library().len());
}

#[test]
fn an_image_is_chosen_from_files() {
    let mut app = AppState::new(library());
    let mut edits = Edits::default();
    press(&mut app, &[Confirm, Menu, Down, Down, Confirm]);
    press(&mut app, &[Down; 9]);
    let browse = press(&mut app, &[Confirm, Confirm]);
    let images = SettingsRequest::Browse(Files::Images, None);
    assert_eq!(browse, Some(Effect::Settings(images)));
    app.set_listing(Listing {
        path: "/p".into(),
        files: vec!["/p/a.png".into(), "/p/b.jpg".into()],
        ..Listing::default()
    });
    enter(&mut app, &mut edits, &[Down, Confirm], None);
    let view = app.view();
    assert_eq!(view.settings.unwrap().rows[9].value, "✎ Your own");
    assert_eq!(view.detail.unwrap().cover, Some("/p/b.jpg".into()));

    enter(&mut app, &mut edits, &[Confirm, Down, Down, Confirm], None);
    assert_eq!(app.view().detail.unwrap().cover, None);
    assert_eq!(edits, Edits::default());
}

#[test]
fn a_console_and_a_game_are_set_up_in_their_menus() {
    let core = |id: &str, name: &str, systems: &[&str]| Core {
        id: id.into(),
        name: name.into(),
        systems: systems.iter().map(|name| name.to_string()).collect(),
        usual_for: Vec::new(),
        graphics: Graphics {
            most_scale: if id == "bsnes" { 2 } else { 1 },
            ..Graphics::PLAIN
        },
    };
    let mut preferences = Preferences {
        cores: vec![
            core("bsnes", "bsnes", &["SNES"]),
            core("fceumm", "FCEUmm", &["NES"]),
            Core {
                usual_for: vec!["SNES".into()],
                ..core("snes9x", "Snes9x", &["SNES"])
            },
        ],
        ..Preferences::default()
    };
    let mut app = AppState::new(library());
    app.set_preferences(preferences.clone());
    let labels = |app: &AppState| -> Vec<String> {
        let rows = listed(app).into_iter();
        rows.map(|row| format!("{}: {}", row.label, shown(&row)))
            .collect()
    };
    press(&mut app, &[Right, Right, Menu, Confirm]);
    assert_eq!(
        labels(&app)[..2],
        ["Core: Not set · Snes9x", "Filter: Not set"]
    );
    let scales = |app: &AppState| labels(app)[5].starts_with("3D resolution");
    assert!(!scales(&app), "this core cannot");
    press(&mut app, &[Confirm]);
    assert_eq!(labels(&app), ["Not set: ✓", "bsnes: ", "Snes9x: "]);
    let mut set_up = |app: &mut AppState, inputs: &[NavInput]| {
        let Some(Effect::Settings(SettingsRequest::Game(scope, settings))) = press(app, inputs)
        else {
            panic!("nothing was set");
        };
        preferences.players.set_games(scope.clone(), settings);
        app.set_preferences(preferences.clone());
        scope
    };
    let console = Scope::Group(Group::System("SNES".into()));
    assert_eq!(set_up(&mut app, &[Down, Confirm]), console);
    assert_eq!(labels(&app)[0], "Core: bsnes");
    assert!(scales(&app));
    let on = [Down, Down, Down, Confirm, Down, Confirm];
    assert_eq!(set_up(&mut app, &on), console);
    assert_eq!(labels(&app)[3], "Integer scaling: On");

    press(&mut app, &[Menu, Confirm, Menu, Down, Confirm]);
    assert_eq!(menu_title(&app), "A");
    assert_eq!(labels(&app)[0], "Core: Not set · bsnes");
    assert_eq!(labels(&app)[3], "Integer scaling: Not set · On");
    let item = Scope::Item(game("A", "SNES").id);
    let off = [Down, Down, Down, Confirm, Down, Down, Confirm];
    assert_eq!(set_up(&mut app, &off), item);
    assert_eq!(labels(&app)[3], "Integer scaling: Off");
    set_up(&mut app, &[Confirm, Up, Up, Confirm]);
    assert_eq!(labels(&app)[3], "Integer scaling: Not set · On");
}

#[test]
fn how_3d_is_drawn_is_asked_where_that_can_be_changed() {
    let consoles = || vec!["GameCube".to_string(), "Wii".into()];
    let mut preferences = Preferences {
        cores: vec![Core {
            id: "dolphin".into(),
            name: "Dolphin".into(),
            systems: consoles(),
            usual_for: consoles(),
            graphics: Graphics {
                most_scale: 6,
                antialiasing: true,
                widescreen: true,
            },
        }],
        ..Preferences::default()
    };
    let rows = |preferences: &Preferences, console: &str| -> Vec<String> {
        let mut app = AppState::new(Library::from_items(vec![game("A", console)]));
        app.set_preferences(preferences.clone());
        press(&mut app, &[Right, Right, Menu, Confirm]);
        let rows = listed(&app).into_iter();
        let rows = rows.map(|row| format!("{}: {}", row.label, shown(&row)));
        let rows = rows.skip_while(|row| !row.starts_with("3D"));
        rows.take_while(|row| !row.starts_with("Save")).collect()
    };
    let usual = [
        "3D resolution: Not set · 1×",
        "Anti-aliasing: Not set · Off",
        "Widescreen: Not set · Off",
    ];
    assert_eq!(rows(&preferences, "GameCube"), usual);
    assert_eq!(rows(&preferences, "Wii"), usual[..2], "it is wide already");

    preferences.players.set_games(
        Scope::Kind(ContentKind::Game),
        GameSettings {
            scale: Some(8),
            antialiasing: Some(4),
            ..GameSettings::default()
        },
    );
    let counting = [
        "3D resolution: Not set · 6×",
        "Anti-aliasing: Not set · 4×",
        "Widescreen: Not set · Off",
    ];
    assert_eq!(rows(&preferences, "GameCube"), counting, "as far as it can");
}

#[test]
fn how_an_emulator_draws_3d_is_asked_if_hub_installed_it() {
    let emulator = |version: Option<&str>| Emulator {
        id: "pcsx2".into(),
        name: "PCSX2".into(),
        program: "/opt/pcsx2".into(),
        arguments: "{game}".into(),
        scripts: Default::default(),
        version: version.map(Into::into),
    };
    let mut preferences = Preferences {
        emulators: vec![emulator(Some("1"))],
        offers: vec![Offer {
            id: "pcsx2".into(),
            name: "PCSX2".into(),
            systems: vec![System::PlayStation2],
            graphics: Graphics {
                most_scale: 8,
                antialiasing: true,
                widescreen: true,
            },
            upkeep: Upkeep::default(),
        }],
        ..Preferences::default()
    };
    let console = Scope::Group(Group::System("PlayStation 2".into()));
    let chosen = GameSettings {
        emulator: Some("pcsx2".into()),
        scale: Some(3),
        ..GameSettings::default()
    };
    preferences.players.set_games(console.clone(), chosen);
    let mut app = AppState::new(Library::from_items(vec![game("A", "PlayStation 2")]));
    app.set_preferences(preferences.clone());
    let labels = |app: &AppState| -> Vec<String> {
        let rows = listed(app).into_iter();
        rows.map(|row| format!("{}: {}", row.label, shown(&row)))
            .collect()
    };
    press(&mut app, &[Right, Right, Menu, Confirm]);
    let rows = labels(&app);
    assert_eq!(
        rows[rows.len() - 3..],
        [
            // It was a choice once.
            "3D resolution: 3×",
            "Anti-aliasing: Not set · Off",
            "Widescreen: Not set · Off",
        ]
    );
    press(&mut app, &vec![Down; rows.len() - 1]);
    let Some(Effect::Settings(SettingsRequest::Game(scope, settings))) =
        press(&mut app, &[Confirm, Down, Confirm])
    else {
        panic!("nothing was set");
    };
    assert_eq!((scope, settings.widescreen), (console, Some(true)));
    assert_eq!(settings.scale, Some(3), "the others stay");

    preferences.emulators = vec![emulator(None)];
    app.set_preferences(preferences);
    let rows = labels(&app);
    assert!(!rows.iter().any(|row| row.starts_with("3D")), "{rows:?}");
}

#[test]
fn a_game_can_have_a_graphics_card_of_its_own_whatever_plays_it() {
    let card = |id: &str| GraphicsCard {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let emulator = Emulator {
        id: "1".into(),
        name: "ares".into(),
        program: "/opt/ares".into(),
        arguments: "{game}".into(),
        scripts: Default::default(),
        version: None,
    };
    for (console, plays) in [("SNES", None), ("SNES", Some("1")), ("PC", None)] {
        let mut preferences = Preferences {
            graphics_cards: vec![card("slow"), card("fast")],
            emulators: vec![emulator.clone()],
            ..Preferences::default()
        };
        let settings = |card: &str, emulator: Option<&str>| GameSettings {
            card: Some(card.into()),
            emulator: emulator.map(Into::into),
            ..GameSettings::default()
        };
        let players = &mut preferences.players;
        players.set_games(Scope::Kind(ContentKind::Game), settings("fast", None));
        let scope = Scope::Group(Group::System(console.into()));
        let of_console = GameSettings {
            card: None,
            ..settings("", plays)
        };
        players.set_games(scope, of_console);
        let mut app = AppState::new(Library::from_items(vec![game("A", console)]));
        app.set_preferences(preferences);
        press(&mut app, &[Right, Right, Menu, Confirm]);
        let mut rows = listed(&app).into_iter();
        let row = rows.find(|row| row.label == "Graphics card").unwrap();
        assert_eq!(shown(&row), "Not set · FAST", "{console} {plays:?}");
    }
}

#[test]
fn a_game_can_have_another_emulator_than_its_console() {
    let emulator = Emulator {
        id: "1".into(),
        name: "ares".into(),
        program: "/opt/ares".into(),
        arguments: "{game}".into(),
        scripts: Default::default(),
        version: None,
    };
    let mut preferences = Preferences {
        cores: vec![Core {
            id: "snes9x".into(),
            name: "Snes9x".into(),
            systems: vec!["SNES".into()],
            usual_for: vec!["SNES".into()],
            graphics: Graphics::PLAIN,
        }],
        emulators: vec![emulator],
        ..Preferences::default()
    };
    let console = Scope::Group(Group::System("SNES".into()));
    let mut app = AppState::new(library());
    app.set_preferences(preferences.clone());
    let labels = |app: &AppState| -> Vec<String> {
        let rows = listed(app).into_iter();
        rows.map(|row| format!("{}: {}", row.label, shown(&row)))
            .collect()
    };
    press(&mut app, &[Right, Right, Menu, Confirm]);
    assert_eq!(
        labels(&app)[..2],
        ["Emulator: Not set · RetroArch", "Core: Not set · Snes9x"]
    );
    preferences.players.set_games(
        console,
        GameSettings {
            emulator: Some("1".into()),
            ..GameSettings::default()
        },
    );
    app.set_preferences(preferences);
    assert_eq!(
        labels(&app),
        ["Emulator: ares"],
        "the rest is for RetroArch"
    );
    press(&mut app, &[Menu, Confirm, Menu, Down, Confirm]);
    assert_eq!(labels(&app), ["Emulator: Not set · ares"]);
    press(&mut app, &[Confirm]);
    let choices = ["Not set: ✓", "RetroArch: ", "ares: "];
    assert_eq!(labels(&app), choices);
    let Some(Effect::Settings(SettingsRequest::Game(scope, settings))) =
        press(&mut app, &[Down, Confirm])
    else {
        panic!("nothing was set");
    };
    assert_eq!(scope, Scope::Item(game("A", "SNES").id));
    assert_eq!(settings.emulator.as_deref(), Some("retroarch"));
}

#[test]
fn a_game_for_the_pc_has_nothing_of_retroarch() {
    let ninja = game("Ninja School", "PC");
    let program = ninja.source.clone();
    let mut app = AppState::new(Library::from_items(vec![ninja]));
    let mut preferences = Preferences {
        pc_games: vec![crate::PcGame {
            program,
            arguments: String::new(),
        }],
        decorates: true,
        ..Preferences::default()
    };
    app.set_preferences(preferences.clone());
    let has_player = |app: &AppState| {
        let sections = app.view().settings.unwrap().sections;
        sections.iter().any(|row| row.label == "Player")
    };
    let labels = |app: &AppState| -> Vec<String> {
        let rows = listed(app).into_iter();
        rows.map(|row| row.label).collect()
    };
    press(&mut app, &[Right, Right, Menu]);
    // It plays itself, so there is only where on the screen.
    assert!(has_player(&app));
    press(&mut app, &[Confirm]);
    assert_eq!(labels(&app), ["Display", "Filter"]);
    press(&mut app, &[Back]);

    preferences.emulators = vec![Emulator {
        id: "1".into(),
        name: "Wine".into(),
        program: "/usr/bin/wine".into(),
        arguments: "{game}".into(),
        scripts: Default::default(),
        version: None,
    }];
    app.set_preferences(preferences);
    press(&mut app, &[Confirm]);
    assert_eq!(labels(&app), ["Emulator", "Display", "Filter"]);
    press(&mut app, &[Confirm]);
    assert_eq!(labels(&app), ["Not set", "Wine"]);

    // In the settings it is called what it is in the library.
    let rows = app.settings.pc_games_shown();
    assert_eq!(rows, ["Ninja School", "Add a PC game"]);
}

#[test]
fn a_menu_adds_music_to_what_plays() {
    let songs = [
        song("b", "Q", Some("One"), 2),
        song("a", "Q", Some("One"), 1),
        song("c", "Q", Some("Two"), 1),
    ];
    let mut app = AppState::new(Library::from_items(songs.to_vec()));
    let rows = |app: &AppState| {
        let sections = app.view().settings.unwrap().sections.into_iter();
        let rows = sections.map(|row| (row.label, row.value)).skip(1).take(2);
        rows.collect::<Vec<_>>()
    };
    let row = |label: &str, value: &str| (label.to_string(), value.to_string());
    // An artist, while something plays.
    app.set_now_playing(Some(NowPlaying::default()));
    press(&mut app, &[NextTab, NextTab, Right, Menu]);
    assert_eq!(rows(&app), [row("Play next", ""), row("Add to queue", "")]);
    let Some(Effect::Add(target, Adding::Next)) = press(&mut app, &[Down, Confirm]) else {
        panic!("nothing is added");
    };
    let titles = app.tracks_of(&target).into_iter();
    let titles: Vec<_> = titles.map(|item| &*item.title).collect();
    assert_eq!(titles, ["a", "b", "c"]);
    assert_eq!(rows(&app)[0], row("Play next", "Added"));
    // Also when something else changes meanwhile.
    app.count(songs[0].id, 1);
    assert_eq!(rows(&app)[0], row("Play next", "Added"));
    let effect = press(&mut app, &[Down, Confirm]);
    assert_eq!(effect, Some(Effect::Add(target, Adding::Last)));
    assert_eq!(
        rows(&app),
        [row("Play next", ""), row("Add to queue", "Added")]
    );
    press(&mut app, &[Back, Menu]);
    assert_eq!(rows(&app)[1], row("Add to queue", ""));

    // Without music, the player opens, and the menu is not in the way after it.
    app.set_now_playing(None);
    let effect = press(&mut app, &[Down, Confirm]);
    assert!(matches!(effect, Some(Effect::Add(..))));
    assert!(!app.view().menu.is_some());
}

/// What a menu shows beside its sections, or the sections themselves, each with its value.
/// What the menu showing is about.
pub(super) fn menu_title(app: &AppState) -> String {
    app.view().menu.unwrap().title
}

/// The value of a row as it can be seen.
fn shown(row: &ViewSettingsRow) -> &str {
    match row.control {
        ViewControl::Switch(true) => "On",
        ViewControl::Switch(false) => "Off",
        ViewControl::Chosen => "✓",
        _ => &row.value,
    }
}

pub(super) fn menu_rows(app: &AppState) -> Vec<String> {
    let settings = app.view().settings.unwrap();
    let rows = match settings.in_sections {
        true => settings.sections,
        false => settings.rows,
    };
    let rows = rows
        .iter()
        .map(|row| format!("{} {}", row.label, shown(row)));
    rows.map(|row| row.trim_end().to_string()).collect()
}

/// Goes to the row that begins with `label`, and confirms it.
pub(super) fn choose(app: &mut AppState, label: &str) -> Option<Effect> {
    let rows = menu_rows(app);
    let row = rows.iter().position(|row| row.starts_with(label));
    let row = row.unwrap_or_else(|| panic!("no {label} in {rows:?}"));
    let settings = app.view().settings.unwrap();
    let focused = match settings.in_sections {
        true => settings.section,
        false => settings.focused,
    };
    press(app, &vec![Up; focused.saturating_sub(row)]);
    press(app, &vec![Down; row.saturating_sub(focused)]);
    let effect = press(app, &[Confirm]);
    carry_out(app, effect)
}

/// Chooses `value` from the list that is open.
pub(super) fn choose_value(app: &mut AppState, value: &str) {
    let rows = listed(app);
    let at = rows.iter().position(|row| row.label == value);
    let at = at.unwrap_or_else(|| panic!("no {value} in {rows:?}"));
    let effect = app.handle_input(NavInput::Pick(Pick::Choice(at)));
    carry_out(app, effect);
}

/// Does what the adapter would, if it is about collections.
pub(super) fn carry_out(app: &mut AppState, effect: Option<Effect>) -> Option<Effect> {
    match effect {
        Some(Effect::Settings(SettingsRequest::Collection(change))) => {
            assert!(app.change_own(&change), "{change:?}");
            None
        }
        Some(Effect::Settings(SettingsRequest::Layout(layout))) => {
            app.rearrange(layout.clone());
            let preferences = Preferences {
                layout,
                ..Preferences::default()
            };
            app.set_preferences(preferences);
            None
        }
        effect => effect,
    }
}

#[test]
fn a_menu_marks_favorites() {
    let mut app = AppState::new(library());
    let state = |app: &AppState| {
        let sections = app.view().settings.unwrap().sections.into_iter();
        let row = { sections }.find(|row| row.label == "Favorite").unwrap();
        shown(&row).to_string()
    };
    // A console and a game.
    press(&mut app, &[Right, Menu]);
    assert_eq!(state(&app), "Off");
    let row = 2;
    for expected in ["On", "Off", "On"] {
        let effect = app.handle_input(NavInput::Pick(Pick::Section(row)));
        assert_eq!(effect, Some(Effect::SaveFavorites));
        assert!(app.view().menu.is_some(), "it stays open");
        assert_eq!(state(&app), expected);
    }
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["All Games", "Favorites", "NES", "SNES"]);
    press(&mut app, &[Confirm, Menu, Down, Down, Down]);
    assert_eq!(press(&mut app, &[Right]), None);
    assert_eq!(press(&mut app, &[Confirm]), Some(Effect::SaveFavorites));
    assert_eq!(state(&app), "On");
    assert_eq!(app.favorites().as_slice().len(), 2);
}

#[test]
fn favorites_go_along_with_the_names_of_collections() {
    use crate::{Edit, Field, Target};

    let episode = |title: &str, show: &str| {
        let details = ItemDetails::Video {
            show: Some(show.into()),
            season: Some(1),
            episode: Some(1),
        };
        LibraryItem::new(title, format!("/v/{title}"), None, details)
    };
    let items = [episode("a1", "A"), episode("b1", "B")];
    let mut app = AppState::new(Library::from_items(items.into()));
    press(&mut app, &[NextTab, Right, Favorite]);
    assert_eq!(titles(&app), ["All Video", "Favorites", "A", "B"]);
    let show = |name: &str| Target::Groups(vec![Group::Show(name.into())]);
    let mut edits = Edits::default();
    let named = Some(Edit::Text("B".into()));
    edits.set(&show("A"), Field::Title, named);
    press(&mut app, &[Left, Confirm]);
    app.set_edits(edits);
    assert_eq!(titles(&app), ["B"], "what are now one are listed once");
    press(&mut app, &[Favorite]);
    assert!(app.favorites().as_slice().is_empty());
}

#[test]
fn a_menu_begins_with_what_there_is_to_do() {
    let episode = |episode: u32| {
        let details = ItemDetails::Video {
            show: Some("S".into()),
            season: Some(1),
            episode: Some(episode),
        };
        LibraryItem::new(episode.to_string(), format!("/v/{episode}"), None, details)
    };
    let items = [episode(1), episode(2)];
    let [first, second] = items.each_ref().map(|item| item.id);
    let mut app = AppState::new(Library::from_items(items.to_vec()));
    app.note(first, ContentKind::Video, Reached::at(300, 1000, false), 1);
    let first_rows = |app: &AppState, count| menu_rows(app)[..count].join(", ");

    // A show goes on with one of its episodes, and leaves its menu for that.
    press(&mut app, &[NextTab, Right, Menu]);
    assert_eq!(first_rows(&app, 2), "Resume, Player");
    assert_eq!(press(&mut app, &[Confirm]), Some(Effect::Activate(first)));
    assert!(app.view().menu.is_none());

    press(&mut app, &[Confirm]);
    assert_eq!(app.view().detail.unwrap().action, "Resume");
    press(&mut app, &[Menu]);
    let begun = "Resume, Play from the start, Mark as watched, Player";
    assert_eq!(first_rows(&app, 4), begun);
    let effect = press(&mut app, &[Down, Confirm]);
    assert_eq!(effect, Some(Effect::StartOver(first)));

    // Focus stays on the row, though the one above goes.
    press(&mut app, &[Menu, Down, Down]);
    for (finished, rows) in [
        (true, "Play, Mark as not watched, Player"),
        (false, "Play, Mark as watched, Player"),
    ] {
        let mark = SettingsRequest::MarkFinished(first, finished);
        let effect = press(&mut app, &[Confirm]);
        assert_eq!(effect, Some(Effect::Settings(mark)));
        app.mark_finished(first, finished, 2);
        assert_eq!(first_rows(&app, 3), rows);
        assert_eq!(app.view().settings.unwrap().section, 1);
    }
    // What is said to be not watched is not gone on with.
    assert_eq!(app.progress().of(first), Some(Reached::at(0, 1000, false)));
    app.mark_finished(first, true, 3);
    press(&mut app, &[Back, Back, Menu]);
    assert_eq!(press(&mut app, &[Confirm]), Some(Effect::Activate(second)));

    // Where the position is not remembered, there is only the start.
    app.note(second, ContentKind::Video, Reached::at(300, 1000, false), 4);
    let mut preferences = Preferences::default();
    let forgets = VideoSettings {
        resume: Some(false),
        ..VideoSettings::default()
    };
    preferences
        .players
        .set_videos(Scope::Kind(ContentKind::Video), forgets);
    app.set_preferences(preferences);
    press(&mut app, &[Menu]);
    assert_eq!(first_rows(&app, 2), "Play, Player");
}

#[test]
fn a_game_can_start_over_and_music_plays_as_a_whole() {
    let mut app = AppState::new(library());
    let rows = |app: &mut AppState| {
        press(app, &[Menu]);
        let rows = menu_rows(app)[..2].join(", ");
        press(app, &[Menu]);
        rows
    };
    press(&mut app, &[Right, Right]);
    assert_eq!(rows(&mut app), "Player, Details", "a console");
    press(&mut app, &[Confirm]);
    assert_eq!(rows(&mut app), "Play, Player");
    app.count(game("A", "SNES").id, 1);
    assert_eq!(rows(&mut app), "Resume, Start over");
    // What another emulator does is not known.
    let mut preferences = Preferences::default();
    let other = GameSettings {
        emulator: Some("ares".into()),
        ..GameSettings::default()
    };
    let console = Scope::Group(Group::System("SNES".into()));
    preferences.players.set_games(console, other);
    app.set_preferences(preferences);
    assert_eq!(rows(&mut app), "Play, Player");

    let mut app = AppState::new(mixed());
    assert!(app.open_tab(Tab::Kind(ContentKind::Music)));
    press(&mut app, &[Right, Menu]);
    let artist = Target::Groups(vec![Group::Artist("Q".into())]);
    assert_eq!(press(&mut app, &[Confirm]), Some(Effect::Listen(artist)));
}
