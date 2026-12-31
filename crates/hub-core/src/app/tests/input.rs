use super::*;
use crate::Ending;
use crate::edits::{Edit, Field};

#[test]
fn inputs_are_heard_as_what_they_do() {
    const MOVE: Option<Cue> = Some(Cue::Move);
    const OPEN: Option<Cue> = Some(Cue::Open);
    const BACK: Option<Cue> = Some(Cue::Back);
    const TAB: Option<Cue> = Some(Cue::Tab);

    let mut app = AppState::with_columns(library(), 2);
    assert_eq!(cues(&mut app, &[NextTab, Right, Right]), [TAB, MOVE, None]);
    // Into a list, a game, and out again.
    assert_eq!(cues(&mut app, &[Left, Confirm, Left]), [MOVE, OPEN, None]);
    let heard = cues(&mut app, &[Confirm, Favorite, Back]);
    assert_eq!(heard, [Some(Cue::Launch), Some(Cue::Favorite), BACK]);
    // Everything there is cannot be a favorite.
    assert_eq!(cues(&mut app, &[Favorite]), [None]);
    // The tabs, which end at the first.
    assert_eq!(cues(&mut app, &[Up, Left, Left]), [MOVE, TAB, None]);
    // The panel, with a filter changed, and a view saved.
    assert_eq!(cues(&mut app, &[NextTab, Filter]), [TAB, OPEN]);
    assert_eq!(cues(&mut app, &[Up, Down, Right]), [None, MOVE, MOVE]);
    let heard = cues(&mut app, &[Down, Down, Down, Down, Confirm, Back, Back]);
    assert_eq!(heard, [MOVE, MOVE, MOVE, MOVE, OPEN, BACK, BACK]);
    // To the first tab, and whether to leave.
    let heard = cues(&mut app, &[Back, Back, Right, Right, Back]);
    assert_eq!(heard, [BACK, OPEN, MOVE, None, BACK]);
    app.handle_input(NextTab);
    // A search, which is typed on the screen.
    let search = NavInput::Search;
    assert_eq!(cues(&mut app, &[search, Up, Confirm]), [OPEN, MOVE, MOVE]);
    assert_eq!(cues(&mut app, &[Favorite, Favorite]), [MOVE, None]);
    assert_eq!(cues(&mut app, &[Back]), [BACK]);
    // The menu of a collection that has one.
    let heard = cues(&mut app, &[Menu, Menu, PrevTab, Right, Menu]);
    assert_eq!(heard, [OPEN, BACK, TAB, MOVE, OPEN]);
    assert_eq!(cues(&mut app, &[Menu]), [BACK]);
}

#[test]
fn settings_are_heard_as_pages_and_choices() {
    let mut app = AppState::new(library());
    app.handle_input(PrevTab);
    let heard = cues(&mut app, &[Down, Up, Confirm, Down, Back]);
    let [step, open, back] = [Cue::Move, Cue::Open, Cue::Back].map(Some);
    assert_eq!(heard, [step, step, open, step, back]);
}

#[test]
fn grid_focus_moves_by_row_and_column_and_clamps() {
    // All Games: rows [A B] [C D] [E].
    let mut app = AppState::with_columns(library(), 2);
    press(&mut app, &[Confirm]);
    for (input, expected) in [
        (Left, "A"),
        (Right, "B"),
        (Right, "B"),
        (Down, "D"),
        (Down, "E"), // the last row is shorter: land on its last card
        (Down, "E"),
        (Right, "E"),
        (Up, "C"),
    ] {
        press(&mut app, &[input]);
        assert_eq!(focused_title(&app), expected, "after {input:?}");
    }
}

#[test]
fn collections_open_into_items_and_back_restores_focus() {
    let mut app = AppState::new(library());
    assert_eq!(titles(&app), ["All Games", "NES", "SNES"]);
    assert_eq!(app.view().entries[2].subtitle, "4 items");

    press(&mut app, &[Right, Right, Confirm]);
    assert_eq!(app.view().heading, "Games · SNES");
    assert_eq!(titles(&app), ["A", "B", "C", "D"]);
    assert_eq!(app.view().detail.unwrap().location, "/roms/A");

    assert_eq!(
        press(&mut app, &[Right, Confirm]),
        Some(Effect::Activate(game("B", "SNES").id))
    );
    assert_eq!(press(&mut app, &[Back]), None);
    assert_eq!(focused_title(&app), "SNES");
    assert_eq!(press(&mut app, &LEAVING), Some(Effect::Quit));
}

#[test]
fn the_music_that_plays_can_be_controlled_from_the_tabs() {
    use MusicAction::{Next, Open, Toggle};
    let act = |action| Some(Effect::Music(action));
    let zone = |app: &AppState| (app.view().zone, app.view().music_focused);
    let mut app = AppState::new(library());
    // Without any, there is nothing beyond the tabs.
    press(&mut app, &[Up, Up]);
    assert_eq!(app.view().zone, Zone::Tabs);
    assert_eq!(press(&mut app, &[NavInput::Pick(Pick::Music(2))]), None);

    let music = NowPlaying {
        title: "a".into(),
        artist: "Q".into(),
        plays: true,
        ..NowPlaying::default()
    };
    app.set_now_playing(Some(music.clone()));
    assert_eq!(app.view().now_playing, Some(music));
    // Straight to what is wanted most, leaving the tab as it is.
    assert_eq!(press(&mut app, &[Up, Confirm]), act(Toggle));
    assert_eq!(press(&mut app, &[Right, Confirm]), act(Next));
    assert_eq!(app.view().active_tab, 0);
    press(&mut app, &[Left, Left, Left]);
    assert_eq!(zone(&app), (Zone::Music, 0));
    assert_eq!(press(&mut app, &[Confirm]), act(Open));
    press(&mut app, &[Left]);
    assert_eq!(app.view().zone, Zone::Tabs);
    // Or on from the last tab before that of the settings.
    press(&mut app, &[Right; 5]);
    assert_eq!((zone(&app), app.view().active_tab), ((Zone::Music, 0), 4));
    press(&mut app, &[NavInput::Scroll(Way::Up), Back]);
    assert_eq!(app.view().zone, Zone::Tabs, "going back is not leaving");
    press(&mut app, &[Up, Down]);
    assert_eq!(app.view().zone, Zone::Grid);
    let click = NavInput::Pick(Pick::Music(3));
    assert_eq!(press(&mut app, &[click]), act(Next));
    assert_eq!(app.view().zone, Zone::Grid);
    // It ends while its buttons have focus.
    press(&mut app, &[PrevTab, Up, Up]);
    assert_eq!(zone(&app), (Zone::Music, 2));
    app.set_now_playing(None);
    assert_eq!(app.view().zone, Zone::Tabs);
}

#[test]
fn the_search_is_between_the_tabs_and_the_settings() {
    let mut app = AppState::new(library());
    let at = |app: &AppState| (app.view().zone, app.view().active_tab);
    let settings = app.view().tabs.len() - 1;
    let last = settings - 1;
    press(&mut app, &[Up]);
    press(&mut app, &vec![Right; last]);
    assert_eq!(at(&app), (Zone::Tabs, last));
    press(&mut app, &[Right]);
    assert_eq!(at(&app), (Zone::Search, last), "the page stays");
    press(&mut app, &[Left]);
    assert_eq!(at(&app), (Zone::Tabs, last));
    press(&mut app, &[Right, Right, Right]);
    assert_eq!(at(&app), (Zone::Tabs, settings), "and there it ends");
    press(&mut app, &[Left]);
    assert_eq!(at(&app), (Zone::Search, settings));
    press(&mut app, &[Left]);
    assert_eq!(at(&app), (Zone::Tabs, last));

    // The music comes before it, both ways.
    app.set_now_playing(Some(NowPlaying::default()));
    press(&mut app, &[Right; 4]);
    assert_eq!((at(&app).0, app.view().music_focused), (Zone::Music, 3));
    press(&mut app, &[Right, Right, Left]);
    assert_eq!(at(&app), (Zone::Search, settings));
    press(&mut app, &[Left; 4]);
    assert_eq!((at(&app).0, app.view().music_focused), (Zone::Music, 0));
    press(&mut app, &[Left]);
    assert_eq!(at(&app), (Zone::Tabs, last));

    // It begins a search, and going back ends that.
    press(&mut app, &[NextTab, Up, Left, Confirm]);
    assert_eq!(app.view().zone, Zone::Typing);
    press(&mut app, &[Back]);
    assert_eq!(at(&app).1, settings);
    press(&mut app, &[PrevTab, Right, Menu]);
    let click = NavInput::Pick(Pick::Search);
    assert_eq!(press(&mut app, &[click]), None);
    assert_eq!(app.view().zone, Zone::Typing);
    assert!(!app.view().menu.is_some());
}

#[test]
fn a_click_focuses_a_card_and_another_opens_it() {
    let mut app = AppState::new(library());
    assert_eq!(press(&mut app, &[card(0, 2)]), None);
    assert_eq!(
        (focused_title(&app).as_str(), app.view().heading.as_str()),
        ("SNES", "Games")
    );
    press(&mut app, &[card(0, 2)]);
    assert_eq!(app.view().heading, "Games · SNES");
    press(&mut app, &[card(0, 9)]);
    assert_eq!(focused_title(&app), "A", "there is no such card");
    assert_eq!(
        press(&mut app, &[card(0, 1), card(0, 1)]),
        Some(Effect::Activate(game("B", "SNES").id))
    );
    // From the tabs, the first click only comes back to it.
    press(&mut app, &[Up]);
    assert_eq!(app.view().zone, Zone::Tabs);
    assert_eq!(press(&mut app, &[card(0, 1)]), None);
    assert_eq!(app.view().zone, Zone::Grid);
}

#[test]
fn tabs_settings_the_panel_and_answers_can_be_clicked() {
    let pick = |target| NavInput::Pick(target);
    let mut app = AppState::new(library());
    press(&mut app, &[Filter, pick(Pick::PanelRow(ROW_LAYOUT))]);
    let view = app.view();
    assert_eq!(
        (view.zone, view.panel.unwrap().focused),
        (Zone::Panel, ROW_LAYOUT)
    );
    press(&mut app, &[card(0, 0)]);
    assert_eq!(app.view().zone, Zone::Grid, "which closes the panel");

    let settings = app.view().tabs.len() - 1;
    press(&mut app, &[pick(Pick::Tab(settings)), pick(Pick::Tab(99))]);
    assert_eq!(app.view().active_tab, settings);
    press(&mut app, &[card(0, 0), pick(Pick::Section(1))]);
    let view = app.view().settings.unwrap();
    assert_eq!((view.section, view.in_sections), (1, false));
    press(&mut app, &[pick(Pick::Section(0)), pick(Pick::Row(99))]);
    let view = app.view().settings.unwrap();
    assert_eq!((view.section, view.in_sections), (0, false));

    // Only the answers can be clicked while there is a question. The first tab is still where it
    // was: in a list.
    press(&mut app, &[Back, Back]);
    assert_eq!(app.view().active_tab, 0);
    press(&mut app, &[Back, Back, pick(Pick::Tab(1)), card(0, 0)]);
    assert_eq!(app.view().zone, Zone::Dialog);
    assert_eq!(press(&mut app, &[pick(Pick::Answer(0))]), None);
    assert_eq!(app.view().zone, Zone::Grid);
    assert_eq!(
        press(&mut app, &[Back, pick(Pick::Answer(LEAVE))]),
        Some(Effect::Quit)
    );
}

#[test]
fn scrolling_moves_focus_and_stays_in_the_list() {
    use Way::{Down as ScrollDown, Right as ScrollRight, Up as ScrollUp};
    let scroll = NavInput::Scroll;
    // All Games: rows [A B] [C D] [E].
    let mut app = AppState::with_columns(library(), 2);
    press(
        &mut app,
        &[Confirm, scroll(ScrollDown), scroll(ScrollRight)],
    );
    assert_eq!(focused_title(&app), "C");
    press(&mut app, &[scroll(ScrollUp), scroll(ScrollUp)]);
    assert_eq!(
        (focused_title(&app).as_str(), app.view().zone),
        ("A", Zone::Grid)
    );
    // A row scrolls with the same wheel.
    let mut layout = Layout::default();
    layout.set_query(&Query::kind(Some(ContentKind::Game)), ViewType::Carousel);
    app.rearrange(layout);
    press(&mut app, &[scroll(ScrollDown), scroll(ScrollDown)]);
    assert_eq!(focused_title(&app), "C");
    press(&mut app, &[scroll(ScrollUp)]);
    assert_eq!(focused_title(&app), "B");
    // It is no way to the tabs, but one back from them.
    press(&mut app, &[Up, scroll(ScrollUp)]);
    assert_eq!(app.view().zone, Zone::Tabs);
    press(&mut app, &[scroll(ScrollDown)]);
    assert_eq!(
        (focused_title(&app).as_str(), app.view().zone),
        ("B", Zone::Grid)
    );
}

#[test]
fn leaving_has_to_be_confirmed() {
    let mut app = AppState::new(library());
    press(&mut app, &[Up, Right, Back]);
    let view = app.view();
    assert_eq!((view.zone, view.active_tab), (Zone::Tabs, 0));
    assert!(view.dialog.is_none(), "it is only asked on the first tab");
    press(&mut app, &[Back]);
    let view = app.view();
    assert_eq!((view.zone, view.dialog.unwrap().focused), (Zone::Dialog, 0));

    // Nothing else reacts meanwhile, and staying changes nothing.
    assert_eq!(press(&mut app, &[NextTab, Filter, Down, Confirm]), None);
    let view = app.view();
    assert_eq!((view.zone, view.active_tab), (Zone::Tabs, 0));
    assert!(view.dialog.is_none());
    assert_eq!(press(&mut app, &[Back, Right, Back]), None);
    assert_eq!(app.view().zone, Zone::Tabs, "going back is staying");
    assert_eq!(press(&mut app, &LEAVING), Some(Effect::Quit));
}

#[test]
fn the_computer_ends_with_hub_only_where_it_can_be_told() {
    let mut app = AppState::new(library());
    app.handle_input(Back);
    let options = app.view().dialog.unwrap().options;
    assert_eq!(options, ["Stay", "Leave"]);
    assert_eq!(
        press(&mut app, &[Right, Right, Confirm]),
        Some(Effect::Quit)
    );

    let mut app = AppState::new(library());
    app.set_preferences(Preferences {
        ends_computer: true,
        ..Preferences::default()
    });
    let end = |app: &mut AppState, steps: &[NavInput]| {
        let ended = press(app, steps);
        // The question is over, as the system may say no.
        assert!(app.view().dialog.is_none());
        match ended {
            Some(Effect::Settings(SettingsRequest::EndComputer(ending))) => ending,
            other => panic!("{other:?} is not the end of the computer"),
        }
    };
    let restart = end(&mut app, &[Back, Right, Right, Confirm]);
    assert_eq!(restart, Ending::Restart);
    let off = end(&mut app, &[Back, Right, Right, Right, Right, Confirm]);
    assert_eq!(off, Ending::TurnOff);
    assert_eq!(press(&mut app, &LEAVING), Some(Effect::Quit));
}

#[test]
fn nothing_but_the_question_reacts_while_playing() {
    let mut app = AppState::new(library());
    press(&mut app, &[Confirm, Right]);
    let before = app.view();
    app.set_playing("B".into(), None);
    assert_eq!(app.view().zone, Zone::Dialog);
    let others = [Back, NextTab, Filter, Left, NavInput::Scroll(Way::Down)];
    assert_eq!(press(&mut app, &others), None);
    assert_eq!(
        press(&mut app, &[Confirm, Right, Confirm]),
        Some(Effect::Stop)
    );
    assert_eq!(press(&mut app, &[Confirm]), None, "only once");
    // As when the library was scanned meanwhile.
    app.replace_library(library());
    app.end_playing();
    assert_eq!(app.view(), before);
}

#[test]
fn what_plays_has_its_own_pictures() {
    let mut library = library();
    let item = library.items_mut().next().unwrap();
    let id = item.id;
    item.metadata.cover = Some("/cover".into());
    let mut app = AppState::new(library.clone());
    assert_eq!(app.view().playing, None);
    let pictures = |app: &AppState| {
        let playing = app.view().playing.unwrap();
        (playing.cover, playing.backdrop)
    };
    let cover = || Some(PathBuf::from("/cover"));
    app.set_playing("A".into(), Some(id));
    assert_eq!(pictures(&app), (cover(), cover()));

    // Hub can be back before the library is.
    let item = library.items_mut().next().unwrap();
    item.metadata.background = Some("/wide".into());
    app.replace_library(Library::default());
    assert_eq!(pictures(&app), (None, None));
    app.replace_library(library);
    assert_eq!(pictures(&app), (cover(), Some("/wide".into())));

    app.set_playing("A player".into(), None);
    assert_eq!(pictures(&app), (None, None));
    app.end_playing();
    assert_eq!(app.view().playing, None);
}

#[test]
fn the_tab_bar_is_above_the_grid() {
    let mut app = AppState::new(library());
    press(&mut app, &[Up]);
    assert_eq!(app.view().zone, Zone::Tabs);
    press(&mut app, &[Left, Right]); // clamps, then moves to Video
    assert_eq!(app.view().active_tab, 1);
    assert_eq!(titles(&app), ["All Video", "Movies"]);
    assert_eq!(app.view().zone, Zone::Tabs, "browsing tabs keeps focus");
    press(&mut app, &[Down]);
    assert_eq!(app.view().zone, Zone::Grid);
}

#[test]
fn tab_shortcuts_wrap_and_work_from_an_open_list() {
    let mut app = AppState::new(library());
    press(&mut app, &[Confirm, NextTab]);
    assert_eq!(app.view().heading, "Video");
    press(&mut app, &[PrevTab, PrevTab]);
    assert_eq!(app.view().heading, "Settings");
    press(&mut app, &[NextTab]);
    assert_eq!(app.view().heading, "Games");
}

#[test]
fn tabs_are_where_they_were_left() {
    let mut app = home();
    press(&mut app, &[Down, Right, NextTab, Right, Confirm]);
    let heading = app.view().heading;
    assert_eq!(heading, "Games · A");
    // Home keeps its shelf, and a list what it was opened from.
    press(&mut app, &[PrevTab]);
    assert_eq!((app.view().focused_shelf, app.view().focused), (1, 1));
    press(&mut app, &[NextTab]);
    assert_eq!(app.view().heading, heading);
    press(&mut app, &[Back]);
    assert_eq!(focused_title(&app), "A");

    // Going back out of a tab leads home, to where that was left.
    press(&mut app, &[Back]);
    let view = app.view();
    assert_eq!((view.active_tab, view.focused_shelf), (0, 1));
    assert!(view.dialog.is_none());

    // A search is over, and leaves what was there before.
    press(&mut app, &[NextTab, Confirm, NavInput::Search]);
    app.submit_text("b");
    assert_eq!(titles(&app), ["b1"]);
    press(&mut app, &[NextTab, PrevTab]);
    assert_eq!(app.view().heading, heading);
    assert!(app.view().typing.is_none());

    // The tab that is showing begins anew when it is chosen, and so does one asked for by name.
    app.handle_input(NavInput::Pick(Pick::Tab(1)));
    let top = |app: &AppState| (app.view().heading, app.view().focused);
    assert_eq!(top(&app), ("Games".into(), 0));
    press(&mut app, &[Right, Confirm, NextTab]);
    assert!(app.open_tab(Tab::Kind(ContentKind::Game)));
    assert_eq!(top(&app), ("Games".into(), 0));
}

#[test]
fn what_a_tab_was_left_at_goes_by_its_new_name_or_is_gone() {
    let mut app = AppState::new(mixed());
    let album = Group::Album {
        artist: Some("Q".into()),
        album: "L".into(),
    };
    let mut edits = Edits::default();
    let name = Edit::Text("Zot".into());
    edits.set(&Target::Groups(vec![album]), Field::Title, Some(name));
    assert!(app.open_tab(Tab::Kind(ContentKind::Music)));
    press(&mut app, &[Right, Right, Confirm]);
    assert_eq!(app.view().heading, "Music · Album L — Q");
    app.handle_input(NextTab);
    app.set_edits(edits);
    app.handle_input(PrevTab);
    assert_eq!(app.view().heading, "Music · Album Zot — Q");
    assert_eq!(titles(&app), ["t"]);
    press(&mut app, &[Back]);
    assert_eq!(focused_title(&app), "Zot — Q");

    // Without that album, its list is no more.
    press(&mut app, &[Confirm, NextTab]);
    let mut others = mixed().items().to_vec();
    others.retain(|item| item.kind() != ContentKind::Music);
    app.replace_library(Library::from_items(others));
    app.handle_input(PrevTab);
    assert_eq!(app.view().heading, "Music");
}

#[test]
fn a_show_is_opened_at_what_comes_next() {
    let episode = |season, episode: u32| {
        let details = ItemDetails::Video {
            show: Some("S".into()),
            season: Some(season),
            episode: Some(episode),
        };
        let title = format!("{season}x{episode}");
        LibraryItem::new(&title, format!("/v/{title}"), None, details)
    };
    let items = [episode(1, 1), episode(1, 2), episode(2, 1)];
    let [first, second, third] = items.each_ref().map(|item| item.id);
    let mut app = AppState::new(Library::from_items(items.to_vec()));
    press(&mut app, &[NextTab, Right]);
    let mut opens_at = |watched: &[(ItemId, u32)]| {
        for (id, place) in watched {
            let reached = Reached::at(*place, 1000, *place >= 900);
            app.note(*id, ContentKind::Video, reached, 1);
        }
        press(&mut app, &[Confirm]);
        let title = focused_title(&app);
        press(&mut app, &[Back]);
        title
    };
    assert_eq!(opens_at(&[]), "1x1");
    assert_eq!(opens_at(&[(first, 300)]), "1x1");
    assert_eq!(opens_at(&[(first, 1000), (second, 950)]), "2x1");
    assert_eq!(opens_at(&[(second, 70)]), "1x2");
    assert_eq!(opens_at(&[(third, 1000)]), "1x1", "it is over");
}

#[test]
fn settings_are_a_tab_without_cards_or_filter() {
    let mut app = AppState::new(library());
    press(&mut app, &[PrevTab, Filter]);
    let view = app.view();
    assert_eq!((view.zone, view.empty), (Zone::Grid, None));
    assert!(view.entries.is_empty() && view.detail.is_none());
    let refresh = Effect::Settings(SettingsRequest::Refresh);
    assert_eq!(press(&mut app, &[Confirm]), Some(refresh));
    assert!(!app.view().settings.unwrap().in_sections);

    // Leaving the tab closes the page; back leaves it one page at a time.
    press(&mut app, &[NextTab, PrevTab]);
    assert!(app.view().settings.unwrap().in_sections);
    assert_eq!(press(&mut app, &[Confirm, Back]), None);
    press(&mut app, &[Up]);
    assert_eq!(app.view().zone, Zone::Tabs);
    assert!(app.view().settings.is_some());
    press(&mut app, &[NextTab]);
    assert!(app.view().settings.is_none());
}

#[test]
fn items_can_be_marked_and_listed() {
    let mut app = AppState::new(library());
    assert_eq!(press(&mut app, &[Favorite]), None, "everything");
    press(&mut app, &[Confirm]);
    for steps in [&[Favorite][..], &[Right, Right, Favorite]] {
        assert_eq!(press(&mut app, steps), Some(Effect::SaveFavorites));
    }
    let marked = |app: &AppState| {
        let marks = app.favorites().as_slice().iter();
        let titles = marks.map(|mark| match mark {
            crate::Member::Item(item) => item.title.clone(),
            crate::Member::Collection(group) => format!("{group:?}"),
        });
        titles.collect::<Vec<_>>()
    };
    assert_eq!(marked(&app), ["C", "A"], "the latest first");
    let view = app.view();
    assert_eq!(view.entries[2].subtitle, "♥ SNES");
    assert_eq!(view.detail.unwrap().facts, "♥ Favorite");

    // They can be all that is listed, and losing one moves on to the next.
    press(&mut app, &[Filter, Down, Down, Right, Back]);
    assert_eq!(app.view().heading, "Games · Favorites");
    assert_eq!(titles(&app), ["A", "C"]);
    press(&mut app, &[Favorite]);
    assert_eq!(titles(&app), ["C"]);
    assert_eq!(marked(&app), ["C"]);

    // A mark survives its item's absence.
    app.replace_library(Library::new());
    assert_eq!(marked(&app), ["C"]);
    app.replace_library(library());
    assert_eq!(titles(&app), ["C"]);
}

#[test]
fn sections_are_jumped_to_and_named() {
    use NavInput::{NextSection, PrevSection};
    let rated = |title: &str, year, score| {
        let mut item = game(title, "S");
        item.metadata.year = year;
        item.metadata.rating = Rating::new(score, 10.0, None, None);
        item
    };
    let mut app = AppState::new(Library::from_items(vec![
        rated("3D", Some(1995), 8.9),
        rated("Alpha", None, 8.1),
        rated("Ấm", Some(1990), 0.0),
        rated("Azure", Some(1995), 7.0),
        rated("Zoo", Some(1990), 9.0),
    ]));
    // Collections go by their titles: All Games, S.
    press(&mut app, &[NextSection]);
    assert_eq!(app.view().jump.unwrap().label, "S");
    press(&mut app, &[PrevSection, Confirm]);
    assert!(app.view().jump.is_none(), "gone with the next input");
    assert_eq!(titles(&app), ["3D", "Alpha", "Ấm", "Azure", "Zoo"]);

    let mut visit = |input, expected: &[(&str, &str)]| {
        for &(title, label) in expected {
            press(&mut app, &[input]);
            let view = app.view();
            assert_eq!(view.jump.unwrap().label, label);
            assert_eq!(view.detail.unwrap().title, title);
        }
    };
    visit(NextSection, &[("Alpha", "A"), ("Zoo", "Z"), ("Zoo", "Z")]);
    visit(Left, &[]);
    visit(PrevSection, &[("Alpha", "A"), ("3D", "#"), ("3D", "#")]);

    // From inside a section, back is to its start first.
    press(&mut app, &[Right, Right, PrevSection]);
    assert_eq!(focused_title(&app), "Alpha");

    let order = |app: &mut AppState| {
        press(app, &[Filter, Down, Down, Down, Down, Down, Right, Back]);
    };
    order(&mut app); // A–Z
    order(&mut app); // Z–A
    order(&mut app); // newest
    let labels = |app: &mut AppState| {
        press(app, &[PrevSection, PrevSection, PrevSection, PrevSection]);
        let steps = [PrevSection, NextSection, NextSection, NextSection];
        steps.map(|step| {
            press(app, &[step]);
            app.view().jump.unwrap().label
        })
    };
    assert_eq!(labels(&mut app), ["1995", "1990", "—", "—"]);
    order(&mut app); // best rated
    assert_eq!(labels(&mut app), ["★ 9", "★ 8", "★ 7", "—"]);
}

#[test]
fn shelves_keep_their_place() {
    let mut app = home();
    press(&mut app, &[Right, Right, Down]);
    let view = app.view();
    assert_eq!((view.focused_shelf, view.focused), (1, 0));
    assert_eq!(view.shelves[0].focused, 1);
    assert_eq!(view.detail.unwrap().title, "a1");
    assert!(matches!(
        app.handle_input(Confirm),
        Some(Effect::Activate(_))
    ));

    // Into a collection and back to where it was opened.
    press(&mut app, &[Up, Confirm]);
    let view = app.view();
    assert_eq!(
        (view.heading.as_str(), view.shelves.len()),
        ("Games · B", 0)
    );
    press(&mut app, &[Back]);
    assert_eq!((app.view().focused_shelf, app.view().focused), (0, 1));

    // A shelf that appears above does not move focus to another shelf.
    press(&mut app, &[Down, Right]);
    let comic = ItemDetails::Comic {
        series: Some("S".into()),
        number: None,
    };
    let mut items = mixed().items().to_vec();
    items.push(LibraryItem::new("c", "/c/c", None, comic));
    app.replace_library(Library::from_items(items));
    let view = app.view();
    assert_eq!((view.focused_shelf, view.focused), (2, 1));
    assert_eq!(view.detail.unwrap().title, "a2");

    press(&mut app, &[Up, Up, Up]);
    assert_eq!(app.view().zone, Zone::Tabs);
    press(&mut app, &[Down]);
    assert_eq!(press(&mut app, &LEAVING), Some(Effect::Quit));
}

#[test]
fn view_types_decide_where_directions_lead() {
    let list = |app: &mut AppState, layout: Layout| {
        app.set_layout(layout);
        press(app, &[Right, Confirm]);
    };
    let mut app = AppState::new(mixed());
    let sort = (Selector::All(GroupKind::System), ViewType::List);
    let one = (Selector::One(Group::System("A".into())), ViewType::Carousel);
    let layout = Layout {
        tabs: vec![(ContentKind::Game, ViewType::Shelf)],
        collections: vec![one, sort],
        everything: Some(ViewType::List),
        ..Layout::default()
    };

    // The tab: `All Games`, `A` and `B` in one row.
    app.set_layout(layout.clone());
    let view = app.view();
    assert_eq!((view.view_type, view.columns), (ViewType::Shelf, 3));
    press(&mut app, &[Down]);
    assert_eq!(app.view().focused, 0);

    // The setting for `A` itself outranks the one for all consoles.
    list(&mut app, layout.clone());
    let view = app.view();
    assert_eq!((view.view_type, view.columns), (ViewType::Carousel, 2));
    press(&mut app, &[Right, Right, Down]);
    assert_eq!(app.view().focused, 1);

    // `All Games` as a list: one per line.
    app.set_layout(layout);
    press(&mut app, &[Confirm, Right]);
    let view = app.view();
    assert_eq!((view.view_type, view.columns), (ViewType::List, 1));
    assert_eq!(view.focused, 0);
    press(&mut app, &[Down, Down, Down]);
    assert_eq!(app.view().focused, 2);
}
