//! Pages as pictures of the size they are shown at, made on threads of their own.
//!
//! Decoding a large page takes a tenth of a second, so the ones that come next are made
//! before they are asked for. What is wanted changes with every page turned; whatever is not
//! wanted any more is not begun.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use hub_picture::{Pixels, Region, Resizer, bands, scale, size_to_make};
use image::RgbImage;

use crate::Band;
use crate::book::{Archive, Book};
use crate::crop;
use crate::reader::{Placed, Reader};
use crate::spreads::Leaf;

/// The most pages to make at once.
const MAX_WORKERS: usize = 4;
/// How much to keep of pictures that are not wanted now.
const MAX_IDLE_BYTES: usize = 192 * 1024 * 1024;
/// How much to keep of decoded pages, for when one is wanted again in another size.
const MAX_DECODED_BYTES: usize = 160 * 1024 * 1024;
/// Something to make.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Job {
    /// Finding the borders of a page.
    Crop(usize),
    /// The picture of a part of a page.
    Picture(Leaf, Region, (u32, u32)),
}

impl Job {
    fn page(self) -> usize {
        match self {
            Job::Crop(page) | Job::Picture(Leaf { page, .. }, ..) => page,
        }
    }
}

enum Made {
    Crop(Region),
    Picture(Vec<Pixels>),
}

/// The pages of one comic. The threads end when this is dropped.
pub struct Pages {
    shared: Arc<Shared>,
    results: Receiver<(Job, Result<Made>)>,
    pictures: HashMap<Leaf, Picture>,
    broken: HashSet<usize>,
    /// Stands in for time, to order uses.
    clock: u64,
    /// How many pictures there were.
    made: u64,
}

struct Picture {
    /// Tells it from every other one.
    number: u64,
    region: Region,
    size: (u32, u32),
    bands: Vec<Band>,
    used: u64,
}

impl Picture {
    fn bytes(&self) -> usize {
        self.size.0 as usize * self.size.1 as usize * 4
    }
}

struct Shared {
    book: Arc<Book>,
    queue: Mutex<Queue>,
    ready: Condvar,
    decoded: Mutex<Decoded>,
}

#[derive(Default)]
struct Queue {
    /// What there is to make, the first last.
    jobs: Vec<Job>,
    /// What is being made.
    running: HashSet<Job>,
    closed: bool,
}

/// The pages decoded last, the latest last.
#[derive(Default)]
struct Decoded(Vec<(usize, Arc<RgbImage>)>);

impl Pages {
    /// Gets ready to make pages of `book`. `arrived` is called, on another thread, whenever
    /// there is something to [`collect`](Self::collect).
    pub fn start(book: Arc<Book>, arrived: impl Fn() + Send + Clone + 'static) -> Result<Self> {
        let shared = Arc::new(Shared {
            book,
            queue: Mutex::default(),
            ready: Condvar::new(),
            decoded: Mutex::default(),
        });
        let (sender, results) = channel();
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        for number in 0..(cores / 2).clamp(1, MAX_WORKERS) {
            let (shared, sender) = (shared.clone(), sender.clone());
            let arrived = arrived.clone();
            std::thread::Builder::new()
                .name(format!("page-{number}"))
                .spawn(move || work(&shared, &sender, &arrived))
                .context("starting a thread for pages")?;
        }
        Ok(Self {
            shared,
            results,
            pictures: HashMap::new(),
            broken: HashSet::new(),
            clock: 0,
            made: 0,
        })
    }

    /// Has everything made that `reader` wants, and nothing else.
    pub fn want(&mut self, reader: &Reader) {
        self.clock += 1;
        let mut jobs = Vec::new();
        for placed in reader.wanted() {
            let leaf = placed.leaf;
            if self.broken.contains(&leaf.page) {
                continue;
            }
            let job = if reader.lacks_crop(leaf.page) {
                Job::Crop(leaf.page)
            } else {
                let region = reader.region(leaf);
                let size = size_to_make((placed.width, placed.height), region);
                if let Some(picture) = self.pictures.get_mut(&leaf) {
                    picture.used = self.clock;
                    if (picture.region, picture.size) == (region, size) {
                        continue;
                    }
                }
                Job::Picture(leaf, region, size)
            };
            if !jobs.contains(&job) {
                jobs.push(job);
            }
        }
        jobs.reverse();
        let mut queue = lock(&self.shared.queue);
        jobs.retain(|job| !queue.running.contains(job));
        queue.jobs = jobs;
        drop(queue);
        self.shared.ready.notify_all();
    }

    /// Takes in what was made since the last time, and tells `reader` about borders. Returns
    /// whether that was anything.
    pub fn collect(&mut self, reader: &mut Reader) -> bool {
        let mut any = false;
        for (job, made) in self.results.try_iter() {
            any = true;
            match (job, made) {
                (Job::Picture(leaf, region, size), Ok(Made::Picture(pixels))) => {
                    self.made += 1;
                    let picture = Picture {
                        number: self.made,
                        region,
                        size,
                        bands: pixels.into_iter().map(|band| shown(band, size)).collect(),
                        used: self.clock,
                    };
                    self.pictures.insert(leaf, picture);
                }
                (Job::Crop(page), Ok(Made::Crop(region))) => reader.set_crop(page, region),
                (job, Err(error)) => {
                    tracing::warn!(page = job.page() + 1, "cannot show a page: {error:#}");
                    self.broken.insert(job.page());
                }
                (_, Ok(_)) => {}
            }
        }
        self.forget();
        any
    }

    /// The picture for a `leaf`, if there is one of the part `reader` shows. It can be of
    /// another size, until there is one of the right size. With it comes a number that no
    /// other has, counted from 1.
    pub fn picture(&self, reader: &Reader, leaf: Leaf) -> Option<(u64, &[Band])> {
        let picture = self.pictures.get(&leaf)?;
        let fits = picture.region == reader.region(leaf) && !reader.lacks_crop(leaf.page);
        fits.then_some((picture.number, &*picture.bands))
    }

    pub fn is_broken(&self, page: usize) -> bool {
        self.broken.contains(&page)
    }

    /// Whether everything on the screen is there as it should be.
    pub fn is_ready(&self, reader: &Reader) -> bool {
        let mut visible = reader.visible().into_iter();
        visible.all(|placed| {
            let page = placed.leaf.page;
            self.is_broken(page) || self.is_sharp(reader, &placed) && !reader.lacks_crop(page)
        })
    }

    /// Whether the picture of what is `placed` has the size it is shown at.
    pub fn is_sharp(&self, reader: &Reader, placed: &Placed) -> bool {
        let region = reader.region(placed.leaf);
        let picture = self.pictures.get(&placed.leaf);
        picture.is_some_and(|picture| {
            (picture.region, picture.size)
                == (region, size_to_make((placed.width, placed.height), region))
        })
    }

    /// Drops pictures that nobody wanted for longest, if there are too many.
    fn forget(&mut self) {
        let now = self.clock;
        let mut idle: Vec<_> = self.pictures.iter().filter(|(_, p)| p.used < now).collect();
        idle.sort_by_key(|(_, picture)| std::cmp::Reverse(picture.used));
        let mut bytes = 0;
        let too_much = idle.into_iter().filter(|(_, picture)| {
            bytes += picture.bytes();
            bytes > MAX_IDLE_BYTES
        });
        let too_much: Vec<_> = too_much.map(|(leaf, _)| *leaf).collect();
        for leaf in too_much {
            self.pictures.remove(&leaf);
        }
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        lock(&self.shared.queue).closed = true;
        self.shared.ready.notify_all();
    }
}

/// Makes one thing after the other until the comic is closed.
fn work(shared: &Shared, results: &Sender<(Job, Result<Made>)>, arrived: &impl Fn()) {
    let mut archive = None;
    let mut resizer = Resizer::new();
    loop {
        let mut queue = lock(&shared.queue);
        let job = loop {
            if queue.closed {
                return;
            }
            if let Some(job) = queue.jobs.pop() {
                break job;
            }
            let woken = shared.ready.wait(queue);
            queue = woken.unwrap_or_else(PoisonError::into_inner);
        };
        queue.running.insert(job);
        drop(queue);
        let made = make(shared, job, &mut archive, &mut resizer);
        // Sent before it stops running, or it could be asked for again in between.
        let sent = results.send((job, made));
        lock(&shared.queue).running.remove(&job);
        if sent.is_err() {
            return;
        }
        arrived();
    }
}

fn make(
    shared: &Shared,
    job: Job,
    archive: &mut Option<Archive>,
    resizer: &mut Resizer,
) -> Result<Made> {
    let page = decoded(shared, job.page(), archive)?;
    match job {
        Job::Crop(_) => Ok(Made::Crop(crop::find(&page))),
        Job::Picture(_, region, size) => {
            let colors = scale(&page, region, size, resizer)?;
            Ok(Made::Picture(bands(&colors, size)))
        }
    }
}

/// A decoded page, which may have been needed just before.
fn decoded(shared: &Shared, page: usize, archive: &mut Option<Archive>) -> Result<Arc<RgbImage>> {
    let kept = {
        let decoded = lock(&shared.decoded);
        let mut decoded = decoded.0.iter();
        let kept = decoded.find(|(kept, _)| *kept == page);
        kept.map(|(_, image)| image.clone())
    };
    // Not held while decoding, or the others would wait.
    if let Some(image) = kept {
        return Ok(image);
    }
    let archive = match archive {
        Some(archive) => archive,
        None => archive.insert(Archive::open(&shared.book.path)?),
    };
    let image = Arc::new(shared.book.page(archive, page)?);
    let mut decoded = lock(&shared.decoded);
    let kept = &mut decoded.0;
    kept.push((page, image.clone()));
    while kept.len() > 1
        && kept.iter().map(|(_, image)| image.len()).sum::<usize>() > MAX_DECODED_BYTES
    {
        kept.remove(0);
    }
    Ok(image)
}

/// The band for the window, of a picture of this `size`.
fn shown((from, pixels): Pixels, (_, height): (u32, u32)) -> Band {
    Band {
        from: from as f32 / height as f32,
        height: pixels.height() as f32 / height as f32,
        image: slint::Image::from_rgba8_premultiplied(pixels),
    }
}

/// Nothing here leaves anything half done, so a thread that panicked does no harm.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use image::ImageFormat::Png;
    use slint::Rgba8Pixel;

    use super::*;
    use crate::press::Press;
    use crate::settings::Settings;
    use crate::testing::TempDir;

    /// Collects until everything on the screen is there.
    fn wait(pages: &mut Pages, reader: &mut Reader, arrivals: &Receiver<()>) {
        pages.want(reader);
        while !pages.is_ready(reader) {
            let arrived = arrivals.recv_timeout(Duration::from_secs(10));
            arrived.expect("a page did not arrive");
            pages.collect(reader);
            pages.want(reader);
        }
    }

    #[test]
    fn pages_arrive_in_the_size_they_are_shown_at() {
        let dir = TempDir::new("pages");
        let page = |color| crate::testing::picture(200, 300, color, Png);
        let path = dir.comic(
            "a.cbz",
            &[
                ("1.png", page([255, 0, 0])),
                ("2.png", page([0, 255, 0])),
                ("3.png", vec![1, 2, 3]),
            ],
        );
        let book = Arc::new(Book::open(&path).unwrap());
        let (sender, arrivals) = channel();
        let mut pages = Pages::start(book.clone(), move || {
            let _ = sender.send(());
        })
        .unwrap();
        let settings = Settings {
            crop: true,
            ..Settings::default()
        };
        let mut reader = Reader::new(book.sizes.clone(), 0, settings, (400.0, 150.0), false);
        wait(&mut pages, &mut reader, &arrivals);
        let leaf = reader.visible()[0].leaf;
        let (_, bands) = pages.picture(&reader, leaf).unwrap();
        let [Band { image, .. }] = bands else {
            panic!("a small page has one band");
        };
        assert_eq!((image.size().width, image.size().height), (100, 150));
        let pixels = image.to_rgba8().unwrap();
        assert_eq!(pixels.as_slice()[99], Rgba8Pixel::new(255, 0, 0, 255));

        reader.press(Press::TurnRight);
        wait(&mut pages, &mut reader, &arrivals);
        assert!(!pages.is_broken(1) && pages.is_broken(2));
        // Another size is made, and the old one shown until then.
        reader.set_screen((800.0, 300.0));
        let leaf = reader.visible()[0].leaf;
        let size = |pages: &Pages, reader: &Reader| {
            let picture = pages.picture(reader, leaf);
            picture.map(|(_, bands)| bands[0].image.size().height)
        };
        assert_eq!(size(&pages, &reader), Some(150));
        wait(&mut pages, &mut reader, &arrivals);
        assert_eq!(size(&pages, &reader), Some(300));
    }
}
