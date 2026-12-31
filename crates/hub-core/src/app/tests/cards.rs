use super::*;

#[test]
fn covers_that_are_made_count_as_found_on_disk() {
    let own = Metadata {
        cover: Some("/own.jpg".into()),
        ..Metadata::default()
    };
    let items = vec![game("A", "SNES"), game("B", "SNES").with(&own)];
    let [a, b] = [items[0].id, items[1].id];
    let mut app = AppState::new(Library::from_items(items));
    let online = Metadata {
        cover: Some("/online.jpg".into()),
        ..Metadata::default()
    };
    app.set_found(HashMap::from([(a, online)]));
    let cover = |app: &AppState, id| app.library().get(id).unwrap().metadata.cover.clone();
    assert_eq!(cover(&app, a), Some("/online.jpg".into()));
    let made = |id| (id, PathBuf::from("/made.jpg"));
    app.add_covers(HashMap::from([made(a), made(b)]));
    assert_eq!(cover(&app, a), Some("/made.jpg".into()));
    assert_eq!(cover(&app, b), own.cover);
}

#[test]
fn an_empty_library_is_navigable() {
    let mut app = AppState::new(Library::new());
    for input in [Left, Right, Down, Confirm, Up, Down] {
        assert_eq!(press(&mut app, &[input]), None);
    }
    assert!(app.view().detail.is_none());
    assert_eq!(app.view().empty, Some(Empty::NoContent));
    // The panel has no groups to offer, and must cope.
    press(&mut app, &[Filter, Down, Right, Left, Back]);
    press(&mut app, &[Back]);
    assert_eq!(press(&mut app, &LEAVING), Some(Effect::Quit));
}

#[test]
fn a_new_library_keeps_the_user_in_place() {
    let mut app = AppState::new(library());
    press(&mut app, &[Right, Right, Confirm, Right]);
    assert_eq!(focused_title(&app), "B");

    let mut items = library().items().to_vec();
    items.push(game("0 First", "SNES"));
    items.push(game("X", "GBA"));
    app.replace_library(Library::from_items(items));
    assert_eq!(focused_title(&app), "B");
    press(&mut app, &[Back]);
    assert_eq!(focused_title(&app), "SNES");

    app.replace_library(Library::from_items(vec![game("A", "NES")]));
    assert_eq!(focused_title(&app), "NES", "clamped to the shorter list");
}

#[test]
fn favorites_have_a_shelf_while_there_are_any() {
    let mut app = AppState::new(mixed());
    app.set_layout(Layout::standard());
    assert_eq!(app.view().shelves[0].title, "Consoles");
    press(&mut app, &[Confirm, Down, Favorite, Back]);
    press(&mut app, &[Down, Down, Confirm, Favorite, Back]);
    let shelf = app.view().shelves[0].clone();
    assert_eq!(shelf.title, "Favorites");
    let titles: Vec<_> = shelf.entries.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["t", "a2"]);
    // Focus stays on its shelf as the new one appears above.
    assert_eq!(focused_title(&app), "L — Q");
    assert!(press(&mut app, &[Up, Up, Confirm]).is_some());
}

#[test]
fn a_series_that_was_begun_goes_on() {
    let issue = |number: &str| {
        let details = ItemDetails::Comic {
            series: Some("Akira".into()),
            number: Some(number.into()),
        };
        LibraryItem::new(number, format!("/c/{number}.cbz"), None, details)
    };
    let items = ["1", "2", "3"].map(issue);
    let [first, second, third] = [0, 1, 2].map(|index: usize| items[index].id);
    let at = |page, finished| Reached::at(page, 124, finished);
    let mut app = AppState::new(Library::new());
    app.set_layout(Layout::standard());
    app.set_progress(Progress::new([
        (ItemId::new(9), at(2, false), 3),
        (second, at(34, false), 2),
        (first, at(124, true), 1),
    ]));
    let read = |app: &mut AppState, id, reached| app.note(id, ContentKind::Comic, reached, 4);
    app.replace_library(Library::from_items(items.into()));
    let shelf = |app: &AppState| {
        let shelf = app.view().shelves[0].clone();
        let entries = shelf.entries.iter().map(|entry| entry.title.clone());
        (shelf.title, entries.collect::<Vec<_>>())
    };
    let titles = |titles: &[&str]| -> (String, Vec<String>) {
        let titles = titles.iter().map(|title| title.to_string());
        ("Continue".into(), titles.collect())
    };
    assert_eq!(shelf(&app), titles(&["2"]));
    assert_eq!(app.view().detail.unwrap().facts, "Page 34 of 124");
    read(&mut app, second, at(124, true));
    assert_eq!(shelf(&app), titles(&["3"]), "the next of the series");
    assert_eq!(app.view().detail.unwrap().facts, "");
    read(&mut app, third, at(124, true));
    assert_eq!(shelf(&app).0, "Comics");

    press(&mut app, &[Confirm, Favorite]);
    assert_eq!(app.view().detail.unwrap().facts, "♥ Favorite\nRead");
}

#[test]
fn music_that_was_heard_has_shelves() {
    let songs = [
        song("a", "Q", Some("One"), 1),
        song("b", "Q", Some("Two"), 1),
        song("c", "Z", None, 1),
    ];
    let [a, b, c] = songs.each_ref().map(|song| song.id);
    let mut app = AppState::new(Library::from_items(songs.to_vec()));
    app.set_layout(Layout::standard());
    let shelves = |app: &AppState| {
        let shelves = app.view().shelves.into_iter().take(3);
        let shelves = shelves.map(|shelf| {
            let is_mixed = shelf.title == "Continue";
            assert_eq!(shelf.square_covers, !is_mixed);
            let titles = shelf.entries.iter().map(|entry| entry.title.clone());
            format!("{}: {}", shelf.title, titles.collect::<Vec<_>>().join(", "))
        });
        shelves.collect::<Vec<_>>()
    };
    app.set_progress(Progress::new([
        (a, Reached::times(2), 2),
        (b, Reached::times(1), 1),
    ]));
    assert_eq!(
        shelves(&app),
        [
            "Continue: One — Q",
            "Recently played: Two — Q",
            "Most played: a"
        ]
    );
    for id in [c, b, b] {
        app.count(id, 3);
    }
    let expected = [
        "Continue: Two — Q",
        "Recently played: c, One — Q",
        "Most played: b, a",
    ];
    assert_eq!(shelves(&app), expected);
    // An album opens, and a track is played.
    assert_eq!(press(&mut app, &[Up, Up, Up, Left, Left, Confirm]), None);
    assert_eq!(titles(&app), ["b"]);
    let effect = press(&mut app, &[Back, Down, Down, Right, Confirm]);
    assert_eq!(effect, Some(Effect::Activate(a)));

    // Where nothing says what to go on with, the last album is among the others.
    let mut layout = app.layout.clone();
    layout.home[0].hidden = true;
    app.rearrange(layout);
    assert_eq!(shelves(&app)[0], "Recently played: Two — Q, c, One — Q");
}

#[test]
fn favorites_marked_in_a_player_are_like_any_other() {
    let track = song("a", "Q", Some("One"), 1);
    let mut app = AppState::new(Library::from_items(vec![track.clone()]));
    app.set_layout(Layout::standard());
    assert!(app.mark(track.kept(), true));
    assert!(!app.mark(track.kept(), true), "it is one already");
    assert_eq!(app.view().shelves[0].title, "Favorites");
    assert!(app.library().get(track.id).unwrap().favorite);
    assert!(app.mark(track.kept(), false));
    assert!(!app.mark(track.kept(), false));
    assert!(app.favorites().as_slice().is_empty());
}

#[test]
fn a_show_that_was_begun_goes_on() {
    let episode = |episode: u32| {
        let details = ItemDetails::Video {
            show: Some("S".into()),
            season: Some(1),
            episode: Some(episode),
        };
        LibraryItem::new(episode.to_string(), format!("/v/{episode}"), None, details)
    };
    let items = [1, 2].map(episode);
    let [first, second] = [items[0].id, items[1].id];
    let at = |position, finished| Reached::at(position, 7100, finished);
    let watch = |app: &mut AppState, id, reached| app.note(id, ContentKind::Video, reached, 1);
    let mut app = AppState::new(Library::new());
    app.set_layout(Layout::standard());
    app.replace_library(Library::from_items(items.into()));
    let shelf = |app: &AppState| {
        let shelf = app.view().shelves[0].clone();
        let entries = shelf.entries.iter().map(|entry| entry.title.clone());
        (shelf.title, entries.collect::<Vec<_>>().join(","))
    };
    assert!(!watch(&mut app, first, at(20, false)));
    assert_eq!(shelf(&app).0, "Shows");
    assert!(watch(&mut app, first, at(2520, false)));
    assert_eq!(shelf(&app), ("Continue".into(), "1".into()));
    let card = app.view().shelves[0].entries[0].clone();
    assert_eq!((card.progress, card.finished), (36, false));
    press(&mut app, &[Up]);
    assert_eq!(app.view().detail.unwrap().facts, "42 min of 1 h 58 min");
    assert!(watch(&mut app, first, at(7000, true)));
    assert_eq!(shelf(&app), ("Continue".into(), "2".into()));
    assert!(watch(&mut app, second, at(7100, true)));
    assert_eq!(shelf(&app).0, "Shows");
    press(&mut app, &[Confirm]);
    assert_eq!(app.view().detail.unwrap().facts, "Watched");
    let entries = app.view().entries;
    let cards = entries.iter().map(|card| (card.progress, card.finished));
    assert_eq!(cards.collect::<Vec<_>>(), [(100, true); 2]);
    app.mark_finished(first, false, 2);
    let card = app.view().entries[0].clone();
    assert_eq!((card.progress, card.finished), (0, false));
}

#[test]
fn late_metadata_leaves_the_user_where_they_were() {
    let mut app = AppState::new(Library::from_items(vec![game("A", "S"), game("B", "S")]));
    press(&mut app, &[Confirm, Right]);
    let id = app.library().items()[1].id;
    let found = Metadata {
        cover: Some("/b.png".into()),
        ..Metadata::default()
    };
    app.add_found(HashMap::from([(id, found.clone())]));
    let view = app.view();
    assert_eq!(view.focused, 1);
    assert_eq!(view.entries[1].cover, found.cover);
}

#[test]
fn moving_focus_reuses_the_card_list() {
    let mut app = AppState::new(library());
    let before = app.view().entries;
    press(&mut app, &[Right]);
    assert!(Rc::ptr_eq(&before, &app.view().entries));
    press(&mut app, &[Confirm]);
    assert!(!Rc::ptr_eq(&before, &app.view().entries));
}

#[test]
fn home_shows_its_sections_as_shelves() {
    let view = home().view();
    assert_eq!(view.tabs[0].title, "Home");
    assert_eq!((view.active_tab, view.zone), (0, Zone::Grid));
    let shelves: Vec<_> = view
        .shelves
        .iter()
        .map(|shelf| {
            let cards: Vec<_> = shelf
                .entries
                .iter()
                .map(|entry| entry.title.as_str())
                .collect();
            (shelf.title.as_str(), cards.join(","), shelf.square_covers)
        })
        .collect();
    // The comics shelf is left out: there are none.
    assert_eq!(
        shelves,
        [
            ("Consoles", "A,B".to_string(), false),
            ("A", "a1,a2".to_string(), false),
            ("Movies", "m".to_string(), false),
            ("Albums", "L — Q".to_string(), true),
        ]
    );
    let mut plain = AppState::new(mixed());
    assert!(plain.view().shelves.is_empty());
    plain.set_layout(Layout::standard());
    plain.set_scanning(true);
    plain.replace_library(Library::new());
    assert_eq!(plain.view().empty, Some(Empty::Scanning));
}

#[test]
fn rearranging_leaves_the_user_in_place() {
    let mut app = home();
    press(&mut app, &[PrevTab, Confirm]);
    let mut layout = app.layout.clone();
    layout.home.iter_mut().for_each(|shelf| shelf.hidden = true);
    app.rearrange(layout.clone());
    let view = app.view();
    assert_eq!((view.tabs[0].title, view.active_tab), ("Games", 5));
    assert!(!view.settings.unwrap().in_sections);

    layout.home[3].hidden = false;
    app.rearrange(layout);
    assert_eq!(app.view().active_tab, 6);
    press(&mut app, &[NextTab]);
    let view = app.view();
    assert_eq!(view.shelves.len(), 1);
    assert_eq!(view.shelves[0].title, "Movies");
    app.rearrange(Layout::default());
    assert_eq!(app.view().heading, "Games", "the home tab is gone");
}

#[test]
fn collections_can_be_favorites() {
    let mut app = AppState::new(library());
    assert_eq!(titles(&app), ["All Games", "NES", "SNES"]);
    // SNES, and a game of it.
    let marked = press(&mut app, &[Right, Right, Favorite]);
    assert_eq!(marked, Some(Effect::SaveFavorites));
    assert_eq!(titles(&app), ["All Games", "Favorites", "NES", "SNES"]);
    assert_eq!(focused_title(&app), "SNES", "focus stays on it");
    let view = app.view();
    assert_eq!(view.entries[3].subtitle, "♥ 4 items");
    assert_eq!(view.entries[1].subtitle, "1 item");
    let detail = view.detail.unwrap();
    assert_eq!(
        (&*detail.facts, &*detail.subtitle),
        ("♥ Favorite", "4 items")
    );
    press(&mut app, &[Confirm, Right, Favorite, Back]);
    assert_eq!(app.view().entries[1].subtitle, "2 items");

    // Both are in the list, and back leads through it.
    press(&mut app, &[Left, Left, Confirm]);
    assert_eq!(app.view().heading, "Games · Favorites");
    assert_eq!(titles(&app), ["SNES", "B"]);
    assert!(matches!(
        press(&mut app, &[Right, Confirm]),
        Some(Effect::Activate(_))
    ));
    let heard = cues(&mut app, &[Left, Confirm]);
    assert_eq!(heard, [Some(Cue::Move), Some(Cue::Open)]);
    assert_eq!(titles(&app), ["A", "B", "C", "D"]);
    // A search in between makes no difference.
    app.handle_input(NavInput::Search);
    app.edit_text("a");
    app.handle_input(Back);
    assert_eq!(titles(&app), ["A", "B", "C", "D"]);
    assert_eq!(cues(&mut app, &[Back]), [Some(Cue::Back)]);
    assert_eq!(titles(&app), ["SNES", "B"]);
    assert_eq!(focused_title(&app), "SNES");

    // The last one takes the card with it.
    press(&mut app, &[Favorite, Favorite]);
    assert!(titles(&app).is_empty());
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["All Games", "NES", "SNES"]);
    assert!(app.favorites().as_slice().is_empty());
}

#[test]
fn favorite_collections_are_on_the_home_tab_and_in_views() {
    let mut app = AppState::new(mixed());
    app.set_layout(Layout::standard());
    let shelf = |app: &AppState, index: usize| {
        let shelf = app.view().shelves[index].clone();
        let titles = shelf.entries.iter().map(|entry| entry.title.clone());
        (shelf.title, titles.collect::<Vec<_>>())
    };
    // Console B, then the item a1 in console A.
    press(&mut app, &[Right, Favorite, Up, Left]);
    assert_eq!(shelf(&app, 0), ("Favorites".into(), vec!["B".into()]));
    press(&mut app, &[Down, Left, Confirm, Favorite, Back]);
    let both = vec!["a1".to_string(), "B".into()];
    assert_eq!(shelf(&app, 0), ("Favorites".into(), both));
    press(&mut app, &[Up, Right, Confirm]);
    assert_eq!(titles(&app), ["b1"]);

    app.open_query(Query::default().only_favorites(true));
    assert_eq!(titles(&app), ["B", "a1"]);
    // Of another type there are none.
    app.open_query(Query::kind(Some(ContentKind::Music)).only_favorites(true));
    assert!(titles(&app).is_empty());

    // A mark survives the absence of its collection.
    let marks = app.favorites().clone();
    app.replace_library(Library::new());
    assert_eq!(app.favorites(), &marks);
}
