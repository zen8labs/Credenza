//! A made-up library to look at a theme with.
//!
//! It has what is hard to draw: long titles, other scripts, items without a cover or a
//! description, and a list of thousands. The second item of each type is the awkward one.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use hub_core::{ItemDetails, Library, LibraryItem, Metadata, Rating, Taken};
use image::{Rgb, RgbImage};

/// How many different covers of each shape, and backgrounds, there are.
const COVERS: usize = 16;
const BACKGROUNDS: usize = 6;
/// How many items the long list has.
const MANY: usize = 2_000;
/// How many photos there are, and what they are in.
const PHOTOS: usize = 60;
const PHOTO_ALBUMS: [&str; 3] = ["2024/Harbour Weekend", "2024/Garden", "2023/Mountains"];

const LONG_TITLE: &str = "Adventures at the Very End of an Extraordinarily Long and Winding \
                          Title: The Complete Anniversary Edition";

const GAMES: [(&str, &[&str]); 4] = [
    (
        "Game Boy Advance",
        &["Abbey Lane", LONG_TITLE, "Castle of Glass", "Paper Kites"],
    ),
    (
        "PlayStation",
        &[
            "Crimson Circuit",
            "Hollow Harbor",
            "Night Train",
            "Zero Parallel",
        ],
    ),
    (
        "Super Nintendo",
        &[
            "Dragon Post",
            "Moon Garden",
            "Starfall Saga",
            "Tiny Titans",
            "星の旅人",
        ],
    ),
    ("Nintendo 64", &["Kart Kingdom", "Up"]),
];

const MOVIES: [&str; 10] = [
    "A Quiet Orbit",
    LONG_TITLE,
    "Before the Rain",
    "Đường về nhà",
    "Glass Mountain",
    "It",
    "Last Light in Lisbon",
    "The Cartographer",
    "Velvet Static",
    "Winter Signal",
];

const SHOWS: [&str; 3] = ["Harbor Lights", "Second Shift", "The Long Way Round"];

const ALBUMS: [(&str, &str); 7] = [
    ("Ada & the Engines", "First Principles"),
    ("Copper Choir", "Low Tide"),
    ("Copper Choir", "High Water"),
    ("Mira Sol", "Postcards"),
    ("Night Bus", "Terminus"),
    ("The Paper Lanterns", "Flicker"),
    ("Tuấn & Friends", "Mùa hè"),
];

const COMICS: [&str; 6] = [
    "Atlas Avenue",
    "Clockwork Cats",
    "Iron Petal",
    "Mister Midnight",
    "海の図書館",
    "The Tidekeepers",
];

const GENRES: [&str; 5] = ["Adventure", "Drama", "Puzzle", "Science fiction", "Comedy"];

const DESCRIPTIONS: [&str; 3] = [
    "A small town, an old map and a promise that should have been kept long ago.",
    "When the last ferry leaves without them, four strangers have one night to find out what \
     they have in common. By morning nothing on the island is where it used to be, and the \
     only person who could explain it has been missing for twenty years. Warm, strange and \
     often very funny, this is a story about the places people leave and the reasons they \
     come back. It was praised for its hand-drawn scenery, its patient pace and an ending \
     nobody saw coming.",
    "Quick to pick up, hard to put down.",
];

/// The library, with its artwork in the new directory `artwork`.
pub fn library(artwork: &Path) -> Result<Library> {
    let art = Art::paint(artwork).context("painting the sample artwork")?;
    let mut items = Vec::new();

    for (system, titles) in GAMES {
        for title in titles {
            let details = ItemDetails::Game {
                system: system.into(),
                region: Some("Europe".into()),
            };
            items.push(art.dress(title, details, items.len(), false));
        }
    }
    for number in 1..=MANY {
        let details = ItemDetails::Game {
            system: "Arcade".into(),
            region: None,
        };
        let title = format!("Quarter Quest {number}");
        items.push(art.dress(&title, details, items.len(), false));
    }
    for title in MOVIES {
        let details = ItemDetails::Video {
            show: None,
            season: None,
            episode: None,
        };
        items.push(art.dress(title, details, items.len(), false));
    }
    for (show, number) in SHOWS
        .iter()
        .flat_map(|show| (1..=8).map(move |n| (show, n)))
    {
        let details = ItemDetails::Video {
            show: Some((*show).into()),
            season: Some(1),
            episode: Some(number),
        };
        items.push(art.dress(&format!("Part {number}"), details, items.len(), false));
    }
    for (artist, album) in ALBUMS {
        for track in 1..=9 {
            let details = ItemDetails::Music {
                artist: Some(artist.into()),
                album_artist: None,
                album: Some(album.into()),
                disc: None,
                track: Some(track),
            };
            let title = match (album, track) {
                ("First Principles", 2) => LONG_TITLE.into(),
                _ => format!(
                    "{} {track}",
                    ["Prelude", "Letter", "Window"][track as usize % 3]
                ),
            };
            items.push(art.dress(&title, details, items.len(), true));
        }
    }
    for (series, number) in COMICS
        .iter()
        .flat_map(|name| (1..=6).map(move |n| (name, n)))
    {
        let details = ItemDetails::Comic {
            series: Some((*series).into()),
            number: Some(number.to_string()),
        };
        let title = match (*series, number) {
            ("Atlas Avenue", 2) => LONG_TITLE.into(),
            _ => format!("{series} #{number}"),
        };
        items.push(art.dress(&title, details, items.len(), false));
    }
    // The latest first, some days apart.
    for at in 0..PHOTOS {
        let album = PHOTO_ALBUMS[at * PHOTO_ALBUMS.len() / PHOTOS];
        let details = ItemDetails::Photo {
            album: Some(album.into()),
            taken: Taken::from_unix(1_735_000_000 - at as i64 * 777_777),
            is_clip: false,
        };
        let path = format!("/sample/{album}/IMG_{at:04}.jpg");
        let title = match at {
            1 => LONG_TITLE.into(),
            _ => format!("IMG_{at:04}"),
        };
        let shapes = if at % 3 == 2 { &art.tall } else { &art.wide };
        items.push(
            LibraryItem::new(title, path, None, details).with(&Metadata {
                cover: (at != 1).then(|| shapes[at % shapes.len()].clone()),
                ..Metadata::default()
            }),
        );
    }
    Ok(Library::from_items(items))
}

/// The files with artwork.
struct Art {
    tall: Vec<PathBuf>,
    square: Vec<PathBuf>,
    wide: Vec<PathBuf>,
}

impl Art {
    fn paint(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let paint = |shape: &str, count, (width, height)| {
            let paint = |index: usize| {
                let path = dir.join(format!("{shape}-{index}.png"));
                picture(width, height, index).save(&path)?;
                Ok(path)
            };
            (0..count).map(paint).collect::<Result<Vec<_>>>()
        };
        Ok(Self {
            tall: paint("tall", COVERS, (240, 360))?,
            square: paint("square", COVERS, (300, 300))?,
            wide: paint("wide", BACKGROUNDS, (960, 540))?,
        })
    }

    /// The item at `index`, with metadata that differs from the others'. The awkward one has
    /// next to none.
    fn dress(&self, title: &str, details: ItemDetails, index: usize, square: bool) -> LibraryItem {
        let source = format!("/sample/{index}");
        let item = LibraryItem::new(title, source, None, details);
        if title == LONG_TITLE {
            return item;
        }
        let covers = if square { &self.square } else { &self.tall };
        let description = DESCRIPTIONS[(index + 1) % DESCRIPTIONS.len()];
        let score = 45 + (index * 7 % 54) as u32;
        item.with(&Metadata {
            year: Some(1985 + (index * 5 % 40) as u32),
            genre: Some(GENRES[index % GENRES.len()].into()),
            description: Some(description.into()),
            rating: Rating::new(score.into(), 100.0, Some(12 + index as u32 * 31), None),
            developer: Some("Lantern Works".into()),
            publisher: Some("Northwind".into()),
            players: Some(1 + index as u32 % 4),
            // Every ninth has none, as in most libraries.
            cover: (index % 9 != 5).then(|| covers[index % COVERS].clone()),
            background: (index % 4 != 3).then(|| self.wide[index % BACKGROUNDS].clone()),
            credit: Some("Sample".into()),
            ..Metadata::default()
        })
    }
}

/// An abstract picture: hills under a sun, in colors given by `seed`.
fn picture(width: u32, height: u32, seed: usize) -> RgbImage {
    let hue = seed as f32 * 0.382;
    let (w, h) = (width as f32, height as f32);
    let sun = (0.25 + 0.5 * (seed as f32 * 0.618).fract(), 0.32);
    RgbImage::from_fn(width, height, |x, y| {
        let (u, v) = (x as f32 / w, y as f32 / h);
        let from_sun = ((u - sun.0) * w).hypot((v - sun.1) * h) / w.min(h);
        let mut color = shade(hue + 0.12 * v, 0.55, 0.35 + 0.4 * v);
        if from_sun < 0.17 {
            color = shade(hue + 0.5, 0.35, 0.95);
        }
        for hill in 0..3_u8 {
            let depth = f32::from(hill);
            let wave = (u * (5.0 + depth) + seed as f32 + depth * 2.0).sin();
            if v > 0.58 + 0.13 * depth + 0.06 * wave {
                color = shade(hue + 0.04 * depth, 0.6, 0.42 - 0.12 * depth);
            }
        }
        color
    })
}

/// A color by hue, saturation and value, each from 0 to 1; the hue wraps.
fn shade(hue: f32, saturation: f32, value: f32) -> Rgb<u8> {
    let channel = |offset: f32| {
        let distance = ((hue + offset).rem_euclid(1.0) * 6.0 - 3.0).abs();
        let full = (distance - 1.0).clamp(0.0, 1.0);
        (value * (1.0 - saturation * (1.0 - full)) * 255.0) as u8
    };
    Rgb([channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0)])
}

#[cfg(test)]
mod tests {
    use hub_core::{ContentKind, Query};

    use super::*;
    use hub_display::theme::making::Scratch;

    #[test]
    fn the_second_item_of_each_type_is_the_awkward_one() {
        let scratch = Scratch::new().unwrap();
        let library = library(&scratch.0.join("art")).unwrap();
        for kind in ContentKind::ALL {
            let items = Query::kind(Some(kind)).run(&library);
            assert!(items[0].metadata.cover.is_some(), "{kind:?}");
            assert_eq!(items[1].title, LONG_TITLE, "{kind:?}");
            assert!(items[1].metadata.cover.is_none(), "{kind:?}");
        }
    }
}
