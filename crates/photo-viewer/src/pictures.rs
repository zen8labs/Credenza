//! Photos as pictures of the size they are shown at, made on threads of their own.
//!
//! Of the photo that shows, and of those next to it, there is a picture as large as the screen.
//! Zoomed in, there is one more of the part in view, so that memory depends on the screen and not
//! on the photo. What is wanted changes with every photo; whatever is not wanted any more is not
//! begun.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use hub_colors::{Color, Colors};
use hub_picture::{Pixels, Region, Resizer, bands};

use crate::Band;
use crate::photo::{self, Decoded, Facts};
use crate::turn::Turn;
use crate::viewer::Viewer;

/// The most photos to work on at once.
const MAX_WORKERS: usize = 4;
/// How much to keep of pictures that are not wanted now.
const MAX_IDLE_BYTES: usize = 96 * 1024 * 1024;
/// How much to keep of decoded photos, for when one is zoomed in. The one that shows is kept
/// whatever its size is.
const MAX_DECODED_BYTES: usize = 160 * 1024 * 1024;

/// For around a photo without colors.
const GRAY: Color = [0.17, 0.17, 0.18];

/// Which picture of a photo.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Part {
    /// All of it, in the size it has on the screen.
    Whole,
    /// What is in view of a larger one.
    Detail,
}

/// Something to make.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Job {
    /// Reading what a photo says about itself.
    Look(usize),
    /// The picture of a `region`, both of it and the `size` upright.
    Make {
        photo: usize,
        part: Part,
        region: Region,
        size: (u32, u32),
        turn: Turn,
    },
}

impl Job {
    fn photo(self) -> usize {
        match self {
            Job::Look(photo) | Job::Make { photo, .. } => photo,
        }
    }
}

enum Made {
    Facts(Facts),
    /// With a color for around it.
    Picture(Vec<Pixels>, Color),
}

/// The pictures of some photos. The threads end when this is dropped.
pub struct Pictures {
    shared: Arc<Shared>,
    results: Receiver<(Job, Result<Made>)>,
    pictures: HashMap<(usize, Part), Picture>,
    broken: HashSet<usize>,
    /// Stands in for time, to order uses.
    clock: u64,
    /// How many pictures there were.
    made: u64,
}

pub struct Picture {
    /// Tells it from every other one, counted from 1.
    pub number: u64,
    /// What of the photo it shows.
    pub region: Region,
    pub bands: Vec<Band>,
    /// For what is around it.
    pub ground: Color,
    size: (u32, u32),
    turn: Turn,
    used: u64,
}

impl Picture {
    fn bytes(&self) -> usize {
        self.size.0 as usize * self.size.1 as usize * 4
    }

    /// Whether it shows all of `region`, with so many pixels for one of the photo.
    fn covers(&self, region: Region, by: f32) -> bool {
        let own = self.region;
        self.size.0 == side(own.width, by)
            && own.x <= region.x
            && own.y <= region.y
            && own.x + own.width >= region.x + region.width
            && own.y + own.height >= region.y + region.height
    }
}

struct Shared {
    photos: Vec<PathBuf>,
    queue: Mutex<Queue>,
    ready: Condvar,
    decoded: Mutex<Vec<(usize, Arc<Decoded>)>>,
}

#[derive(Default)]
struct Queue {
    /// What there is to make, the first last.
    jobs: Vec<Job>,
    /// What is being made, or was and is not taken in yet.
    running: HashSet<Job>,
    /// The photo that shows.
    shown: usize,
    closed: bool,
}

impl Pictures {
    /// Gets ready to make pictures of `photos`. `arrived` is called, on another thread, whenever
    /// there is something to [`collect`](Self::collect).
    pub fn start(
        photos: Vec<PathBuf>,
        arrived: impl Fn() + Send + Clone + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            photos,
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
                .name(format!("photo-{number}"))
                .spawn(move || work(&shared, &sender, &arrived))
                .context("starting a thread for photos")?;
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

    /// Has everything made that `viewer` wants, and nothing else.
    pub fn want(&mut self, viewer: &Viewer) {
        self.clock += 1;
        let mut jobs = Vec::new();
        for photo in viewer.wanted() {
            if self.is_broken(photo) {
                continue;
            }
            if viewer.facts(photo).is_none() {
                jobs.push(Job::Look(photo));
                continue;
            }
            jobs.extend(self.whole(viewer, photo));
            if photo == viewer.at() {
                jobs.extend(self.detail_to_make(viewer));
            }
        }
        jobs.reverse();
        let mut queue = lock(&self.shared.queue);
        jobs.retain(|job| !queue.running.contains(job));
        queue.jobs = jobs;
        queue.shown = viewer.at();
        drop(queue);
        self.shared.ready.notify_all();
        self.forget(viewer.at());
    }

    /// What makes the picture of all of a `photo`, unless it is there.
    fn whole(&mut self, viewer: &Viewer, photo: usize) -> Option<Job> {
        let turn = viewer.turn(photo)?;
        let (width, height) = viewer.size(photo)?;
        let fitted = viewer.fitted(photo)?;
        let size = (fitted.0 as u32, fitted.1 as u32);
        if let Some(picture) = self.pictures.get_mut(&(photo, Part::Whole)) {
            picture.used = self.clock;
            if (picture.turn, picture.size) == (turn, size) {
                return None;
            }
        }
        Some(Job::Make {
            photo,
            part: Part::Whole,
            region: Region::whole(width, height),
            size,
            turn,
        })
    }

    /// The same for the part in view, if the photo is zoomed in.
    fn detail_to_make(&mut self, viewer: &Viewer) -> Option<Job> {
        let photo = viewer.at();
        let clock = self.clock;
        if let Some(picture) = self.pictures.get_mut(&(photo, Part::Detail)) {
            picture.used = clock;
        }
        if self.has_detail(viewer) {
            return None;
        }
        let (region, by) = viewer.to_make()?;
        Some(Job::Make {
            photo,
            part: Part::Detail,
            region,
            size: (side(region.width, by), side(region.height, by)),
            turn: viewer.turn(photo)?,
        })
    }

    /// Whether what is in view is there in detail, or need not be.
    fn has_detail(&self, viewer: &Viewer) -> bool {
        viewer.in_view().is_none_or(|(region, by)| {
            let detail = self.detail(viewer);
            detail.is_some_and(|detail| detail.covers(region, by))
        })
    }

    /// Takes in what was made since the last time, and tells `viewer` what photos say. Returns
    /// whether that was anything.
    pub fn collect(&mut self, viewer: &mut Viewer) -> bool {
        let mut any = false;
        for (job, made) in self.results.try_iter() {
            any = true;
            lock(&self.shared.queue).running.remove(&job);
            match (job, made) {
                (Job::Look(photo), Ok(Made::Facts(facts))) => viewer.set_facts(photo, facts),
                (
                    Job::Make {
                        photo,
                        part,
                        region,
                        size,
                        turn,
                    },
                    Ok(Made::Picture(pixels, ground)),
                ) => {
                    self.made += 1;
                    let picture = Picture {
                        number: self.made,
                        region,
                        bands: pixels.into_iter().map(|band| shown(band, size)).collect(),
                        ground,
                        size,
                        turn,
                        used: self.clock,
                    };
                    self.pictures.insert((photo, part), picture);
                }
                (job, Err(error)) => {
                    let photo = job.photo();
                    let path = self.shared.photos[photo].display();
                    tracing::warn!(%path, "cannot show a photo: {error:#}");
                    self.broken.insert(photo);
                }
                (_, Ok(_)) => {}
            }
        }
        any
    }

    /// The picture of all of the photo that shows, if there is one. It can be of another size,
    /// until there is one of the right size.
    pub fn picture(&self, viewer: &Viewer) -> Option<&Picture> {
        self.of(viewer, Part::Whole)
    }

    /// The picture of a part of it, for over the other one.
    pub fn detail(&self, viewer: &Viewer) -> Option<&Picture> {
        self.of(viewer, Part::Detail).filter(|_| viewer.is_zoomed())
    }

    fn of(&self, viewer: &Viewer, part: Part) -> Option<&Picture> {
        let picture = self.pictures.get(&(viewer.at(), part))?;
        (Some(picture.turn) == viewer.turn(viewer.at())).then_some(picture)
    }

    /// Whether there is one of all of a `photo`, whichever shows.
    pub fn has(&self, viewer: &Viewer, photo: usize) -> bool {
        let picture = self.pictures.get(&(photo, Part::Whole));
        picture.is_some_and(|picture| Some(picture.turn) == viewer.turn(photo))
    }

    pub fn is_broken(&self, photo: usize) -> bool {
        self.broken.contains(&photo)
    }

    /// Whether the photo that shows is there as it should be.
    pub fn is_ready(&self, viewer: &Viewer) -> bool {
        let fitted = viewer.fitted(viewer.at());
        let is_sharp = |picture: &Picture| {
            fitted.is_some_and(|size| picture.size == (size.0 as u32, size.1 as u32))
        };
        self.is_broken(viewer.at())
            || self.picture(viewer).is_some_and(is_sharp) && self.has_detail(viewer)
    }

    /// Drops details of photos that do not show, and pictures that nobody wanted for longest, if
    /// there are too many.
    fn forget(&mut self, at: usize) {
        let now = self.clock;
        let is_detail = |photo: usize, part| part == Part::Detail && photo != at;
        self.pictures
            .retain(|(photo, part), _| !is_detail(*photo, *part));
        let mut idle: Vec<_> = self.pictures.iter().filter(|(_, p)| p.used < now).collect();
        idle.sort_by_key(|(_, picture)| std::cmp::Reverse(picture.used));
        let mut bytes = 0;
        let too_much = idle.into_iter().filter(|(_, picture)| {
            bytes += picture.bytes();
            bytes > MAX_IDLE_BYTES
        });
        let too_much: Vec<_> = too_much.map(|(key, _)| *key).collect();
        for key in too_much {
            self.pictures.remove(&key);
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        lock(&self.shared.queue).closed = true;
        self.shared.ready.notify_all();
    }
}

/// How many pixels of the screen so many of the photo are.
fn side(length: u32, by: f32) -> u32 {
    ((length as f32 * by).round() as u32).max(1)
}

/// Makes one thing after the other until the viewer is closed.
fn work(shared: &Shared, results: &Sender<(Job, Result<Made>)>, arrived: &impl Fn()) {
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
        if results
            .send((job, make(shared, job, &mut resizer)))
            .is_err()
        {
            return;
        }
        arrived();
    }
}

fn make(shared: &Shared, job: Job, resizer: &mut Resizer) -> Result<Made> {
    match job {
        Job::Look(photo) => photo::look(&shared.photos[photo]).map(Made::Facts),
        Job::Make {
            photo,
            region,
            size,
            turn,
            ..
        } => {
            let colors = decoded(shared, photo)?.make(region, size, turn, resizer)?;
            let bands = bands(&colors, size);
            let ground = bands.first().map(|(_, band)| band.as_bytes());
            let ground = ground_of(ground.unwrap_or_default());
            Ok(Made::Picture(bands, ground))
        }
    }
}

/// The color for around a photo with these pixels.
fn ground_of(pixels: &[u8]) -> Color {
    let colors = hub_colors::of_picture(pixels);
    // One in black and white has none.
    if colors == Colors::default() {
        return GRAY;
    }
    colors.ground()
}

/// A decoded photo, which may have been needed just before.
fn decoded(shared: &Shared, photo: usize) -> Result<Arc<Decoded>> {
    let kept = {
        let decoded = lock(&shared.decoded);
        let kept = decoded.iter().find(|(kept, _)| *kept == photo);
        kept.map(|(_, image)| image.clone())
    };
    // Not held while decoding, or the others would wait.
    if let Some(image) = kept {
        return Ok(image);
    }
    let image = Arc::new(photo::decode(&shared.photos[photo])?);
    let shown = lock(&shared.queue).shown;
    let mut kept = lock(&shared.decoded);
    kept.retain(|(other, _)| *other != photo);
    kept.push((photo, image.clone()));
    while kept.iter().map(|(_, image)| image.bytes()).sum::<usize>() > MAX_DECODED_BYTES {
        let Some(oldest) = kept.iter().position(|(photo, _)| *photo != shown) else {
            break;
        };
        kept.remove(oldest);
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

    use super::*;
    use crate::press::Press;
    use crate::testing::{TempDir, exif, jpeg, with_exif};

    /// Collects until the photo that shows is there.
    fn wait(pictures: &mut Pictures, viewer: &mut Viewer, arrivals: &Receiver<()>) {
        pictures.want(viewer);
        while !pictures.is_ready(viewer) {
            let arrived = arrivals.recv_timeout(Duration::from_secs(10));
            arrived.expect("a photo did not arrive");
            pictures.collect(viewer);
            pictures.want(viewer);
        }
    }

    /// The color in the middle of a band.
    fn middle(band: &Band) -> [u8; 3] {
        let pixels = band.image.to_rgba8().unwrap();
        let at = pixels.width() * (pixels.height() / 2) + pixels.width() / 2;
        let pixel = pixels.as_slice()[at as usize];
        [pixel.r, pixel.g, pixel.b]
    }

    #[test]
    fn a_photo_without_colors_is_on_gray() {
        assert_eq!(ground_of(&[90, 90, 90, 255].repeat(100)), GRAY);
        let [red, _, blue] = ground_of(&[200, 40, 30, 255].repeat(100));
        assert!(red > blue);
    }

    #[test]
    fn photos_arrive_upright_in_the_size_they_are_shown_at() {
        let dir = TempDir::new("pictures");
        // Red on the left half, which with orientation 6 is the upper one.
        let photo = jpeg(
            400,
            300,
            |x, _| if x < 200 { [250, 0, 0] } else { [0, 0, 250] },
        );
        let photos = vec![
            dir.file("1.jpg", &with_exif(&photo, &exif(6, false))),
            dir.file("2.jpg", b"nothing"),
            dir.file("3.jpg", &photo),
        ];
        let (sender, arrivals) = channel();
        let arrived = move || {
            let _ = sender.send(());
        };
        let mut pictures = Pictures::start(photos, arrived).unwrap();
        let mut viewer = Viewer::new(3, 0, (200.0, 200.0));
        wait(&mut pictures, &mut viewer, &arrivals);
        assert_eq!(pictures.picture(&viewer).unwrap().size, (150, 200));

        // Zoomed in to the top, there is a detail of that, which is red.
        for press in [[Press::ZoomIn; 3], [Press::Up; 3], [Press::Up; 3]].concat() {
            viewer.press(press);
            (0..200).for_each(|_| viewer.tick(0.02, None));
        }
        assert!(!pictures.is_ready(&viewer));
        wait(&mut pictures, &mut viewer, &arrivals);
        let detail = pictures.detail(&viewer).unwrap();
        assert!(detail.region.y == 0 && detail.region.height < 200);
        let [red, _, blue] = middle(&detail.bands[0]);
        assert!(red > 230 && blue < 20);

        viewer.press(Press::Next);
        wait(&mut pictures, &mut viewer, &arrivals);
        assert!(pictures.is_broken(1) && pictures.picture(&viewer).is_none());
        viewer.press(Press::Next);
        wait(&mut pictures, &mut viewer, &arrivals);
        assert_eq!(pictures.picture(&viewer).unwrap().size, (200, 150));
        // The detail of the first one is not kept.
        assert!(!pictures.pictures.contains_key(&(0, Part::Detail)));
    }
}
