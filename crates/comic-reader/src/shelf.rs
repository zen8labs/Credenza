//! The comics beside the one that is read, for next to its pages (ADR-0090).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::Result;
use hub_colors::{Color, Colors};
use hub_picture::shrink;
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use crate::book;
use crate::names::comics_around;

/// How many there is room for.
const ROOM: usize = 3;

/// The front of a comic.
struct Front {
    comic: PathBuf,
    pixels: SharedPixelBuffer<Rgb8Pixel>,
    colors: Colors,
}

/// Those around the comic that is read, with their covers.
pub struct Shelf {
    /// The one that is read.
    current: PathBuf,
    comics: Vec<PathBuf>,
    /// The longest side of a cover, in pixels.
    side: u32,
    covers: HashMap<PathBuf, (Image, Colors)>,
    made: (Sender<Front>, Receiver<Front>),
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            current: PathBuf::new(),
            comics: Vec::new(),
            side: 0,
            covers: HashMap::new(),
            made: channel(),
        }
    }
}

impl Shelf {
    /// Has those around `current` here, with covers of which the longest side has `side` pixels.
    /// They are made on a thread, which says when one has `arrived`.
    pub fn want(&mut self, current: &Path, side: u32, arrived: impl Fn() + Send + 'static) {
        if self.current == current && self.side == side {
            return;
        }
        if self.current != current {
            self.current = current.into();
            self.comics = comics_around(current, ROOM);
            self.covers.retain(|comic, _| self.comics.contains(comic));
        }
        let is_larger = std::mem::replace(&mut self.side, side) != side;
        let lacks = |comic: &&PathBuf| is_larger || !self.covers.contains_key(*comic);
        let mut wanted: Vec<_> = self.comics.iter().filter(lacks).cloned().collect();
        // What is around everything has its color.
        wanted.sort_by_key(|comic| comic != current);
        let made = self.made.0.clone();
        let make = move || {
            for comic in wanted {
                match front(&comic, side) {
                    Ok(front) => {
                        if made.send(front).is_err() {
                            return;
                        }
                        arrived();
                    }
                    Err(error) => {
                        tracing::warn!(comic = %comic.display(), "no cover to show: {error:#}");
                    }
                }
            }
        };
        let thread = std::thread::Builder::new().name("shelf".into());
        if let Err(error) = thread.spawn(make) {
            tracing::error!(%error, "there are no covers");
        }
    }

    /// Takes in covers that were made. Returns whether there were any.
    pub fn collect(&mut self) -> bool {
        let mut any = false;
        for front in self.made.1.try_iter() {
            // It may be on another comic by now.
            if self.comics.contains(&front.comic) {
                let image = Image::from_rgb8(front.pixels);
                self.covers.insert(front.comic, (image, front.colors));
                any = true;
            }
        }
        any
    }

    /// The covers there are, in order, and whether each is of the comic that is read.
    pub fn covers(&self) -> impl Iterator<Item = (Image, bool)> {
        self.comics.iter().map(|comic| {
            let cover = self.covers.get(comic).map(|(image, _)| image.clone());
            (cover.unwrap_or_default(), *comic == self.current)
        })
    }

    /// The color for what is around the pages.
    pub fn ground(&self) -> Color {
        let colors = self.covers.get(&self.current).map(|(_, colors)| *colors);
        colors.unwrap_or_default().ground()
    }
}

fn front(comic: &Path, side: u32) -> Result<Front> {
    let (image, region) = book::cover(comic)?;
    let image = shrink(&image, region, side)?;
    let with_alpha = |pixel: &image::Rgb<u8>| {
        let [red, green, blue] = pixel.0;
        [red, green, blue, u8::MAX]
    };
    let colored: Vec<u8> = image.pixels().flat_map(with_alpha).collect();
    Ok(Front {
        comic: comic.into(),
        colors: hub_colors::of_picture(&colored),
        pixels: SharedPixelBuffer::clone_from_slice(&image, image.width(), image.height()),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use image::ImageFormat::Png;

    use super::*;
    use crate::testing::{TempDir, picture};

    #[test]
    fn covers_arrive_for_the_comics_around() {
        let dir = TempDir::new("shelf");
        let page = |color| vec![("1.png", picture(200, 300, color, Png))];
        dir.comic("A 1.cbz", &page([255, 0, 0]));
        let second = dir.comic("A 2.cbz", &page([0, 0, 255]));
        dir.comic("A 3.cbz", &[("1.png", vec![1])]);
        let (arrived, arrives) = channel();
        let mut shelf = Shelf::default();
        shelf.want(&second, 30, move || arrived.send(()).unwrap());
        let sizes = |shelf: &Shelf| {
            let covers = shelf.covers();
            let sizes = covers.map(|(image, is_current)| (image.size().height, is_current));
            sizes.collect::<Vec<_>>()
        };
        assert_eq!(sizes(&shelf), [(0, false), (0, true), (0, false)]);
        for _ in 0..2 {
            arrives.recv_timeout(Duration::from_secs(9)).unwrap();
        }
        assert!(shelf.collect());
        // The last one is broken.
        assert_eq!(sizes(&shelf), [(30, false), (30, true), (0, false)]);
        let [red, _, blue] = shelf.ground();
        assert!(blue > red);
    }
}
