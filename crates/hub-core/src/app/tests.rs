mod about;
mod bios;
mod captures;
mod cards;
mod collections;
mod display;
mod drivers;
mod input;
mod menu;
mod network;
mod panel;
mod photos;
mod search;
mod shown;

use NavInput::{Back, Confirm, Down, Favorite, Filter, Left, Menu, NextTab, PrevTab, Right, Up};

use hub_traits::{Cue, NavInput, Target as Pick, Way};

use super::shown::facts;
use super::*;
use crate::Language;
use crate::asking::LEAVE;
use crate::cues::cue;
use crate::layout::{Section, Selector, Shelf, ThemeViews, Views};
use crate::library::{ItemDetails, Rating};
use crate::matches::{Entry, Service};
use crate::player::{Core, Scope};
use crate::query::Sort;
use crate::settings::Files;
use crate::view::{Empty, ViewSettingsRow};

/// Rows of the filter panel, where the theme leaves the view type to the user.
const ROW_LAYOUT: usize = 4;

fn game(title: &str, system: &str) -> LibraryItem {
    let details = ItemDetails::Game {
        system: system.into(),
        region: None,
    };
    LibraryItem::new(title, format!("/roms/{title}"), None, details)
}

fn movie(title: &str) -> LibraryItem {
    let details = ItemDetails::Video {
        show: None,
        season: None,
        episode: None,
    };
    LibraryItem::new(title, format!("/videos/{title}"), None, details)
}

/// Collections on the Games tab: All Games (5), NES (1), SNES (4).
fn library() -> Library {
    Library::from_items(vec![
        game("A", "SNES"),
        game("B", "SNES"),
        game("C", "SNES"),
        game("D", "SNES"),
        game("E", "NES"),
        movie("Akira"),
    ])
}

/// What focus is among in the settings or a menu: the values to choose from if they are open, and
/// else the rows of the page.
fn listed(app: &AppState) -> Vec<ViewSettingsRow> {
    let settings = app.view().settings.unwrap();
    let choices = settings.choices.map(|choices| choices.rows);
    choices.unwrap_or(settings.rows)
}

fn press(app: &mut AppState, inputs: &[NavInput]) -> Option<Effect> {
    inputs.iter().map(|&i| app.handle_input(i)).last().flatten()
}

fn titles(app: &AppState) -> Vec<String> {
    app.view().entries.iter().map(|e| e.title.clone()).collect()
}

fn focused_title(app: &AppState) -> String {
    app.view().detail.expect("a focused card").title
}

/// What each of `inputs` is heard as.
fn cues(app: &mut AppState, inputs: &[NavInput]) -> Vec<Option<Cue>> {
    let inputs = inputs.iter().map(|&input| {
        let before = app.place();
        let effect = app.handle_input(input);
        cue(&before, &app.place(), input, effect.as_ref())
    });
    inputs.collect()
}

fn song(title: &str, artist: &str, album: Option<&str>, track: u32) -> LibraryItem {
    let details = ItemDetails::Music {
        artist: Some(artist.into()),
        album_artist: None,
        album: album.map(Into::into),
        disc: None,
        track: Some(track),
    };
    LibraryItem::new(title, format!("/music/{title}"), None, details)
}

#[test]
fn a_track_is_played_from_the_list_it_is_opened_in() {
    let songs = [
        song("b", "Q", Some("One"), 1),
        song("a", "Q", Some("One"), 2),
        song("c", "Q", Some("Two"), 1),
        song("d", "Z", None, 1),
    ];
    let mut app = AppState::new(Library::from_items(songs.to_vec()));
    let played = |app: &AppState, song: usize| {
        let (tracks, at) = app.tracks_around(songs[song].id);
        let titles = tracks.iter().map(|item| &*item.title);
        (titles.collect::<Vec<_>>().join(""), at)
    };
    // From a shelf or a search, it is the album, or the track alone.
    assert_eq!(played(&app, 1), ("ba".into(), 1));
    assert_eq!(played(&app, 3), ("d".into(), 0));
    press(&mut app, &[NextTab, NextTab, Confirm]);
    assert_eq!(app.view().entries.len(), 4);
    assert_eq!(played(&app, 1).0.len(), 4);
    // As it is sorted.
    app.open_query(Query::kind(None).sorted(Sort::TitleDesc));
    assert_eq!(played(&app, 1), ("dcba".into(), 3));
    app.handle_input(NavInput::Search);
    app.edit_text("a");
    assert_eq!(played(&app, 1), ("ba".into(), 1));
    let gone = app.tracks_around(ItemId::new(1));
    assert_eq!(gone, (Vec::new(), 0));
}

#[test]
fn a_video_is_played_among_the_episodes_of_its_show() {
    let video = |title: &str, show: Option<&str>, season, episode| {
        let details = ItemDetails::Video {
            show: show.map(Into::into),
            season: show.map(|_| season),
            episode: show.map(|_| episode),
        };
        LibraryItem::new(title, format!("/v/{title}"), None, details)
    };
    let videos = [
        video("c", Some("S"), 2, 1),
        video("a", Some("S"), 1, 2),
        video("b", Some("S"), 1, 1),
        video("x", Some("T"), 1, 1),
        video("m", None, 0, 0),
    ];
    let mut app = AppState::new(Library::from_items(videos.to_vec()));
    let played = |app: &AppState, video: usize| {
        let (episodes, at) = app.episodes_around(videos[video].id);
        let titles = episodes.iter().map(|item| &*item.title);
        (titles.collect::<Vec<_>>().join(""), at)
    };
    assert_eq!(played(&app, 1), ("bac".into(), 1));
    assert_eq!(played(&app, 3), ("x".into(), 0));
    assert_eq!(played(&app, 4), ("m".into(), 0));
    // What is showing makes no difference.
    app.open_query(Query::kind(None).sorted(Sort::TitleDesc));
    assert_eq!(played(&app, 0), ("bac".into(), 2));
    assert_eq!(app.episodes_around(ItemId::new(1)), (Vec::new(), 0));
}

fn card(shelf: usize, index: usize) -> NavInput {
    NavInput::Pick(Pick::Card { shelf, index })
}

/// Leaves Hub from the root.
const LEAVING: [NavInput; 3] = [Back, Right, Confirm];

/// Two consoles, a movie, an album, and nothing for the comics shelf.
fn mixed() -> Library {
    let game = |system: &str, title: &str| {
        let details = ItemDetails::Game {
            system: system.into(),
            region: None,
        };
        LibraryItem::new(title, format!("/g/{title}"), None, details)
    };
    let movie = ItemDetails::Video {
        show: None,
        season: None,
        episode: None,
    };
    let track = ItemDetails::Music {
        artist: Some("Q".into()),
        album_artist: None,
        album: Some("L".into()),
        disc: None,
        track: None,
    };
    Library::from_items(vec![
        game("A", "a1"),
        game("A", "a2"),
        game("B", "b1"),
        LibraryItem::new("m", "/v/m", None, movie),
        LibraryItem::new("t", "/m/t", None, track),
    ])
}

fn home() -> AppState {
    let shelf = |section| Shelf {
        title: None,
        section,
        hidden: false,
    };
    let mut app = AppState::new(Library::new());
    app.set_layout(Layout {
        home: vec![
            shelf(Section::Groups(Selector::All(GroupKind::System))),
            shelf(Section::Groups(Selector::All(GroupKind::Series))),
            shelf(Section::Groups(Selector::One(Group::System("A".into())))),
            shelf(Section::Groups(Selector::All(GroupKind::Movies))),
            shelf(Section::Groups(Selector::All(GroupKind::Album))),
        ],
        ..Layout::default()
    });
    app.replace_library(mixed());
    app
}
