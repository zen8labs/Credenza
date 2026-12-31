use std::path::Path;

use super::*;
use crate::library::KeptItem;

#[test]
fn keys_are_typed_and_never_shown() {
    let mut pages = pages(Preferences {
        keys: vec![Service::Tmdb],
        ..preferences()
    });
    open(&mut pages, &["Library", "Online metadata"]);
    assert_eq!(
        labels(&pages),
        [
            "Online metadata Off",
            "RAWG key Not set",
            "TMDB key Set",
            "Comic Vine key Not set",
        ]
    );
    let toggle = press(&mut pages, &[Confirm]);
    assert_eq!(toggle, Some(SettingsRequest::Online(true)));
    assert_eq!(pages.submit("stray"), None);

    press(&mut pages, &[Down, Down, Down, Confirm]);
    assert!(pages.is_typing());
    assert!(matches!(pages.handle_input(Up), Outcome::Handled));
    assert_eq!(press(&mut pages, &[Down, Left, Confirm]), None);
    let request = pages.submit(" abc ").unwrap();
    assert!(!format!("{request:?}").contains("abc"));
    let key = Some(Secret("abc".into()));
    assert_eq!(request, SettingsRequest::Key(Service::ComicVine, key));
    assert!(!pages.is_typing());

    press(&mut pages, &[Confirm]);
    let none = SettingsRequest::Key(Service::ComicVine, None);
    assert_eq!(pages.submit(""), Some(none));
    press(&mut pages, &[Confirm, Confirm, Back]);
    assert_eq!(pages.view().page, "Online");

    // With a gamepad alone. What was typed and then left is gone.
    let request = press(&mut pages, &[Confirm, Confirm, Confirm, Search]).unwrap();
    let key = Some(Secret("qq".into()));
    assert_eq!(request, SettingsRequest::Key(Service::ComicVine, key));
}

#[test]
fn hidden_items_of_every_type_are_in_one_list() {
    let mut pages = pages(preferences());
    let library = [
        "Games No folders",
        "Video No folders",
        "Music No folders",
        "Comics No folders",
        "Photos No folders",
        "Scan again ",
        "Online metadata Off",
    ];
    open(&mut pages, &["Library"]);
    assert_eq!(labels(&pages), library, "none is hidden");

    let item = |kind, title: &str, path: &str| KeptItem {
        id: ItemId::for_content(kind, Path::new(path)),
        kind,
        title: title.into(),
        path: path.into(),
    };
    let comic = item(ContentKind::Comic, "Alpha", "/c/alpha.cbz");
    let games = [
        item(ContentKind::Game, "Beta", "/g/beta (disc 1).chd"),
        item(ContentKind::Game, "Beta", "/g/beta (disc 2).chd"),
    ];
    let hidden = [&[comic.clone()][..], &games].concat();
    pages.set_preferences(Preferences {
        hidden: Hidden::new(hidden),
        ..preferences()
    });
    assert_eq!(labels(&pages)[7], "Hidden items 3");
    open(&mut pages, &["Library", "Hidden items"]);
    assert_eq!(
        labels(&pages),
        [
            "beta (disc 1).chd Show",
            "beta (disc 2).chd Show",
            "Alpha Show",
        ]
    );
    let show = press(&mut pages, &[Down, Down, Confirm]);
    assert_eq!(show, Some(SettingsRequest::Show(comic.id)));
    // Without any there is no list.
    pages.set_preferences(preferences());
    assert_eq!(pages.view().page, "Library");
    assert_eq!(pages.view().focused, 6);
}
