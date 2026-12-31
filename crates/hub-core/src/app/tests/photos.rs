use super::*;
use crate::hidden::Hidden;
use crate::idle::IdleShow;
use crate::layout::{Places, Which};
use crate::settings::Preferences;
use crate::taken::Taken;
use crate::time::DateStyle;

/// Photos in two trips, whose folders have the same name, and one in none.
fn photos() -> AppState {
    let photo = |album: Option<&str>, name: &str, taken: Option<i64>| {
        let details = ItemDetails::Photo {
            album: album.map(Into::into),
            taken: taken.and_then(Taken::from_number),
            is_clip: name.ends_with("mp4"),
        };
        let path = format!("/p/{}/{name}", album.unwrap_or_default());
        LibraryItem::new(name, path, None, details)
    };
    let (old, new) = (Some("2019/Đà Lạt"), Some("2024/Đà Lạt"));
    AppState::new(Library::from_items(vec![
        photo(old, "DSC2", Some(20190501080000)),
        photo(old, "DSC1", Some(20190501090000)),
        photo(new, "IMG_1", Some(20240611100000)),
        photo(new, "IMG_2", Some(20240612070000)),
        photo(new, "IMG_3", Some(20240703070000)),
        photo(None, "scan", None),
    ]))
}

#[test]
fn a_video_among_photos_says_so_and_is_played() {
    let details = ItemDetails::Photo {
        album: Some("Trip".into()),
        taken: Taken::from_number(20240612070000),
        is_clip: true,
    };
    let video = LibraryItem::new("VID_1", "/p/Trip/VID_1.mp4", None, details);
    let mut app = AppState::new(Library::from_items(vec![video]));
    press(&mut app, &[PrevTab, PrevTab, Confirm]);
    let entry = app.view().entries[0].clone();
    assert_eq!((entry.badge, entry.is_clip), ("Video", true));
    assert_eq!(entry.subtitle, "▶ Trip · 2024-06-12");
    let video = &app.library().items()[0];
    assert_eq!(app.start_of(video).label, "Play");
}

#[test]
fn all_photos_begin_with_the_latest_and_an_album_with_the_first() {
    let mut app = photos();
    press(&mut app, &[PrevTab, PrevTab]);
    let entries = app.view().entries;
    let albums = entries.iter().map(|card| {
        let subtitle = card.subtitle.clone();
        (card.title.clone(), subtitle)
    });
    let expected = [
        ("All Photos", "6 items"),
        ("Đà Lạt", "2 items"),
        ("Đà Lạt", "3 items"),
    ];
    let expected = expected.map(|(title, items)| (title.to_string(), items.to_string()));
    assert_eq!(albums.collect::<Vec<_>>(), expected);

    press(&mut app, &[Confirm]);
    let all = ["IMG_3", "IMG_2", "IMG_1", "DSC1", "DSC2", "scan"];
    assert_eq!(titles(&app), all);
    // By the month.
    press(&mut app, &[NavInput::NextSection]);
    assert_eq!(focused_title(&app), "IMG_2");
    press(&mut app, &[NavInput::NextSection]);
    assert_eq!(focused_title(&app), "DSC1");
    press(&mut app, &[NavInput::NextSection]);
    assert_eq!(focused_title(&app), "scan");

    press(&mut app, &[Back, Right, Confirm]);
    assert_eq!(titles(&app), ["DSC2", "DSC1"]);
    assert_eq!(app.view().heading, "Photos · Đà Lạt");
    let detail = app.view().detail.unwrap();
    assert_eq!(detail.subtitle, "Đà Lạt · 2019-05-01");
    assert_eq!((detail.action, &*detail.facts), ("Open", ""));
    let mut preferences = app.preferences().clone();
    preferences.time.date = DateStyle::DayFirst;
    app.set_preferences(preferences);
    assert_eq!(app.view().entries[0].subtitle, "Đà Lạt · 1 May 2019");
}

#[test]
fn photos_are_found_by_their_album_and_their_day() {
    let mut app = photos();
    let found = |app: &mut AppState, text: &str| {
        app.handle_input(NavInput::Search);
        app.edit_text(text);
        let found = titles(app).join(" ");
        press(app, &[Back]);
        found
    };
    for (text, expected) in [
        ("da lat", "IMG_3 IMG_2 IMG_1 DSC1 DSC2"),
        ("da lat 2024", "IMG_3 IMG_2 IMG_1"),
        ("2024-06", "IMG_2 IMG_1"),
        ("jun 2024", "IMG_2 IMG_1"),
        ("img_2", "IMG_2"),
    ] {
        assert_eq!(found(&mut app, text), expected, "{text}");
    }
}

#[test]
fn photos_have_no_player_genre_or_rating() {
    let mut app = photos();
    press(&mut app, &[PrevTab, PrevTab, Confirm, Menu]);
    let settings = app.view().settings.unwrap();
    let rows = settings.sections.iter().map(|row| &*row.label);
    let expected = [
        "Open",
        "Slideshow",
        "Details",
        "Favorite",
        "Add to collection",
        "Hide",
    ];
    assert_eq!(rows.collect::<Vec<_>>(), expected);
    press(&mut app, &[Down, Down, Confirm]);
    let rows = listed(&app).into_iter().map(|row| row.label);
    assert_eq!(rows.collect::<Vec<_>>(), ["Title", "Description"]);

    press(&mut app, &[Menu, Filter]);
    let rows = app.view().panel.unwrap().rows.into_iter();
    let rows: Vec<_> = rows.map(|row| row.label).collect();
    let expected = [
        "Type",
        "Collection",
        "Favorites",
        "Show",
        "Sort",
        "Layout",
        "Save as collection",
    ];
    assert_eq!(rows, expected);
}

#[test]
fn photos_move_to_where_they_belong_once_that_is_known() {
    let mut app = photos();
    press(&mut app, &[PrevTab, PrevTab, Confirm, Right]);
    assert_eq!(focused_title(&app), "IMG_2");
    let id = |name: &str| {
        let items = app.library().items().iter();
        items.clone().find(|item| item.title == name).unwrap().id
    };
    let read = |number| Taken::from_number(number).unwrap();
    let dates = [
        (id("scan"), read(20250101120000)),
        (id("IMG_1"), read(20180101120000)),
    ];
    app.set_taken(&HashMap::from(dates));
    let all = ["scan", "IMG_3", "IMG_2", "DSC1", "DSC2", "IMG_1"];
    assert_eq!(titles(&app), all);
    // Whoever looks at them stays with the one they are at.
    assert_eq!(focused_title(&app), "IMG_2");
}

#[test]
fn a_photo_opens_with_those_around_it_and_focus_goes_along() {
    let mut app = photos();
    let id = |app: &AppState, name: &str| {
        let mut items = app.library().items().iter();
        items.find(|item| item.title == name).unwrap().id
    };
    let around = |app: &AppState, name: &str| {
        let (photos, place) = app.photos_around(id(app, name));
        let names: Vec<_> = photos.iter().map(|photo| &*photo.title).collect();
        (names.join(" "), place)
    };
    // From nowhere: its album, from the first on, or all.
    assert_eq!(around(&app, "IMG_2"), ("IMG_1 IMG_2 IMG_3".into(), 1));
    let all = "IMG_3 IMG_2 IMG_1 DSC1 DSC2 scan";
    assert_eq!(around(&app, "scan"), (all.into(), 5));

    press(&mut app, &[PrevTab, PrevTab, Confirm]);
    let photo = id(&app, "IMG_3");
    assert_eq!(press(&mut app, &[Confirm]), Some(Effect::Activate(photo)));
    assert_eq!(around(&app, "IMG_2"), (all.into(), 1));
    app.go_to(id(&app, "DSC1"));
    assert_eq!(focused_title(&app), "DSC1");

    // What was searched for, in its order.
    app.handle_input(NavInput::Search);
    app.edit_text("2024-06");
    assert_eq!(around(&app, "IMG_1"), ("IMG_2 IMG_1".into(), 1));
    app.go_to(id(&app, "IMG_1"));
    assert_eq!(focused_title(&app), "IMG_1");
    // One that is not there leaves focus where it is.
    app.go_to(id(&app, "DSC2"));
    assert_eq!(focused_title(&app), "IMG_1");
}

#[test]
fn a_slideshow_is_of_what_the_menu_is_about() {
    let mut app = photos();
    let mut slides = |keys: &[NavInput]| {
        let Some(Effect::Slideshow(slides)) = press(&mut app, keys) else {
            panic!("no slideshow");
        };
        assert!(!app.in_menu());
        let (photos, start) = app.slides(&slides);
        let names: Vec<_> = photos.iter().map(|photo| &*photo.title).collect();
        (names.join(" "), start)
    };
    // The card with all photos, an album, and a photo in that.
    let all = "IMG_3 IMG_2 IMG_1 DSC1 DSC2 scan";
    let on_all = [PrevTab, PrevTab, Menu, Confirm];
    assert_eq!(slides(&on_all), (all.into(), 0));
    assert_eq!(slides(&[Right, Menu, Confirm]), ("DSC2 DSC1".into(), 0));
    let on_photo = [Confirm, Right, Menu, Down, Confirm];
    assert_eq!(slides(&on_photo), ("DSC2 DSC1".into(), 1));
}

#[test]
fn a_track_named_while_photos_are_open_plays_with_its_album() {
    let mut items = photos().library().items().to_vec();
    items.extend(["a", "b"].map(|title| {
        let details = ItemDetails::Music {
            artist: Some("Q".into()),
            album_artist: None,
            album: Some("One".into()),
            disc: None,
            track: None,
        };
        LibraryItem::new(title, format!("/m/{title}.mp3"), None, details)
    }));
    let track = items.last().unwrap().id;
    let mut app = AppState::new(Library::from_items(items));
    press(&mut app, &[PrevTab, PrevTab, Confirm]);
    let (tracks, place) = app.tracks_around(track);
    let titles: Vec<_> = tracks.iter().map(|track| &*track.title).collect();
    assert_eq!((titles, place), (vec!["a", "b"], 1));
}

#[test]
fn an_album_is_shown_by_a_photo_rather_than_by_a_video() {
    let one = |name: &str, day: i64, is_clip: bool| {
        let details = ItemDetails::Photo {
            album: Some("Trip".into()),
            taken: Taken::from_number(20240600000000 + day * 1_000_000),
            is_clip,
        };
        let mut item = LibraryItem::new(name, format!("/p/{name}"), None, details);
        item.metadata.cover = Some(format!("/covers/{name}").into());
        item
    };
    let items = vec![one("a", 1, true), one("b", 2, false), one("c", 3, true)];
    let mut app = AppState::new(Library::from_items(items));
    press(&mut app, &[PrevTab, PrevTab]);
    let entries = app.view().entries;
    let covers: Vec<_> = entries.iter().map(|card| card.cover.clone()).collect();
    assert_eq!(covers, [Some("/covers/b".into()), Some("/covers/b".into())]);
}

#[test]
fn while_nobody_is_there_only_photos_show_that_are_on_the_tab() {
    let old = Which::One(Group::Photos("2019/Đà Lạt".into()));
    let mut app = photos();
    let mut items = app.library().items().to_vec();
    let details = ItemDetails::Photo {
        album: Some("2024/Đà Lạt".into()),
        taken: None,
        is_clip: true,
    };
    items.push(LibraryItem::new("clip", "/p/clip.mp4", None, details));
    app.replace_library(Library::from_items(items));
    let shown = |app: &AppState| {
        let photos = app.idle_photos().into_iter();
        let mut titles: Vec<_> = photos.map(|photo| photo.title.to_string()).collect();
        titles.sort();
        titles.join(" ")
    };
    assert_eq!(shown(&app), "DSC1 DSC2 IMG_1 IMG_2 IMG_3 scan");

    let mut layout = Layout::default();
    let places = Places {
        tab: false,
        home: false,
    };
    layout.set_places(old.clone(), places);
    app.rearrange(layout);
    assert_eq!(shown(&app), "IMG_1 IMG_2 IMG_3 scan");

    // What the user hides is nowhere.
    let hidden = app
        .library()
        .items()
        .iter()
        .find(|item| &*item.title == "scan");
    app.set_hidden(Hidden::new(vec![hidden.unwrap().kept()]));
    assert_eq!(shown(&app), "IMG_1 IMG_2 IMG_3");

    let choose = |app: &mut AppState, photos| {
        let after = Some(5);
        app.set_preferences(Preferences {
            idle: IdleShow { after, photos },
            ..Preferences::default()
        });
    };
    let new = Which::One(Group::Photos("2024/Đà Lạt".into()));
    choose(&mut app, new);
    assert_eq!(shown(&app), "IMG_1 IMG_2 IMG_3");
    // An album that was chosen before it was taken off the tab.
    choose(&mut app, old);
    assert_eq!(shown(&app), "");
}
