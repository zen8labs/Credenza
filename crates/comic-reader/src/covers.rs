//! Making images of the covers of comics, for programs that list them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use hub_picture::{save_jpeg, shrink};
use serde::Deserialize;

use crate::book;

/// The longest side of an image: enough for a cover over half the height of a 4K screen.
const MAX_SIDE: u32 = 1280;
/// The most to make at once. This is done in the background of something else.
const MAX_WORKERS: usize = 4;

/// One line of the list.
#[derive(Deserialize)]
struct Wanted {
    comic: PathBuf,
    /// Where the image is to be.
    cover: PathBuf,
}

/// Makes every cover the file `list` asks for, except those that are there. One that cannot
/// be made is only logged.
pub fn make(list: &Path) -> Result<()> {
    let text = std::fs::read_to_string(list);
    let text = text.with_context(|| format!("cannot read {}", list.display()))?;
    let wanted = text.lines().map(serde_json::from_str::<Wanted>);
    let wanted = wanted.collect::<Result<Vec<_>, _>>();
    let wanted = wanted.with_context(|| format!("{} is no list of covers", list.display()))?;

    let next = AtomicUsize::new(0);
    let made = AtomicUsize::new(0);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..(cores / 2).clamp(1, MAX_WORKERS) {
            scope.spawn(|| {
                while let Some(one) = wanted.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if one.cover.exists() {
                        continue;
                    }
                    match make_one(one) {
                        Ok(()) => _ = made.fetch_add(1, Ordering::Relaxed),
                        Err(error) => {
                            let comic = one.comic.display();
                            tracing::warn!(%comic, "cannot make a cover: {error:#}");
                        }
                    }
                }
            });
        }
    });
    tracing::info!(made = made.into_inner(), of = wanted.len(), "covers made");
    Ok(())
}

fn make_one(wanted: &Wanted) -> Result<()> {
    let (page, region) = book::cover(&wanted.comic)?;
    save_jpeg(&shrink(&page, region, MAX_SIDE)?, &wanted.cover)
}

#[cfg(test)]
mod tests {
    use image::ImageFormat::{Jpeg, Png};
    use image::RgbImage;

    use super::*;
    use crate::testing::{TempDir, picture};

    #[test]
    fn covers_are_made_where_there_are_none() {
        let dir = TempDir::new("covers");
        let mut wide = RgbImage::new(4000, 2000);
        for (x, _, pixel) in wide.enumerate_pixels_mut() {
            pixel.0 = if x < 2000 { [0, 0, 255] } else { [255, 0, 0] };
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        wide.write_to(&mut bytes, Png).unwrap();
        let page = picture(300, 450, [0, 255, 0], Jpeg);
        let wide = dir.comic("wide.cbz", &[("1.png", bytes.into_inner())]);
        let small = dir.comic("small.cbz", &[("2.jpg", vec![]), ("1.jpg", page)]);
        let broken = dir.comic("broken.cbz", &[("1.jpg", vec![1, 2, 3])]);
        let cover = |name: &str| dir.path().join(name);
        std::fs::write(cover("there.jpg"), "as it was").unwrap();
        let lines = [
            (&broken, "broken.jpg"),
            (&wide, "wide.jpg"),
            (&small, "small.jpg"),
            (&small, "there.jpg"),
        ];
        let lines = lines.map(|(comic, name)| {
            serde_json::json!({"comic": comic, "cover": cover(name)}).to_string()
        });
        let list = dir.path().join("list");
        std::fs::write(&list, lines.join("\n")).unwrap();
        make(&list).unwrap();

        let open = |name: &str| image::open(cover(name)).unwrap().into_rgb8();
        // The front of a cover that was scanned with the back is on the right.
        let wide = open("wide.jpg");
        assert_eq!(wide.dimensions(), (1280, 1280));
        assert!(wide.get_pixel(640, 640).0[0] > 240);
        assert_eq!(open("small.jpg").dimensions(), (300, 450));
        assert_eq!(std::fs::read(cover("there.jpg")).unwrap(), b"as it was");
        assert!(!cover("broken.jpg").exists());
        let files = std::fs::read_dir(dir.path()).unwrap();
        assert_eq!(files.count(), 7, "nothing is left over");
    }
}
