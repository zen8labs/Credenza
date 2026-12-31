//! Loading artwork off the UI thread (ADR-0018).
//!
//! Covers can be several megapixels and a library has thousands, so an image is
//! only decoded once something on screen asks for it, on a worker thread, and is
//! scaled down to the size it is shown at. What has been loaded is kept in
//! memory up to a limit. Artwork may come from the network, so decoding is
//! bounded: a crafted file fails to load rather than exhausting memory.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, Cursor, Seek};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use anyhow::{Context, Result};
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits, RgbaImage};
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// How many images are decoded at once.
const WORKERS: usize = 2;
/// How many requests may wait. Scrolling past more than this drops the oldest,
/// which are off screen by then.
const MAX_WAITING: usize = 64;
/// How much decoded image data to keep.
const MAX_CACHED_BYTES: usize = 128 * 1024 * 1024;
/// The same on a screen with many pixels.
const MAX_CACHED_FINE: usize = 384 * 1024 * 1024;
/// The largest source image accepted, per side and in decoded bytes.
const MAX_SIDE: u32 = 12_000;
const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

/// What an image is for, which decides the size it is kept at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Purpose {
    /// A card in the grid.
    Card,
    /// The large cover in the detail pane.
    Detail,
    /// The blurred picture behind the screen.
    Backdrop,
    /// The same, sharp.
    Scene,
}

impl Purpose {
    /// The box the image is scaled down to fit, twice as large if `fine`.
    fn bounds(self, fine: bool) -> (u32, u32) {
        let (width, height) = match self {
            Purpose::Card => (320, 480),
            Purpose::Detail => (640, 640),
            // Detail that the blur removes is not worth keeping.
            Purpose::Backdrop => return (160, 160),
            Purpose::Scene => (1920, 1080),
        };
        if fine {
            (2 * width, 2 * height)
        } else {
            (width, height)
        }
    }
}

type OnAbsent = Box<dyn Fn(&Path) -> bool>;

/// Identifies one loaded image.
pub type Key = (PathBuf, Purpose);

/// What a worker made of a request, and whether it was a fine one.
type Loaded = (Key, bool, Result<RgbaImage>);

/// The images in memory, and the workers loading more.
pub struct ImageStore {
    requests: Arc<Requests>,
    results: Receiver<Loaded>,
    state: RefCell<State>,
    /// Told of every request, to collect what comes of it.
    on_request: OnceCell<Box<dyn Fn()>>,
    /// Told of files that are not there. Says whether they will be.
    on_absent: OnceCell<OnAbsent>,
}

#[derive(Default)]
struct State {
    /// Loaded images, with when each was last used.
    loaded: HashMap<Key, (slint::Image, usize, u64)>,
    bytes: usize,
    /// Whether images are kept at twice the size, for a screen with many pixels.
    fine: bool,
    /// A counter standing in for time, to order uses.
    clock: u64,
    waiting: HashSet<Key>,
    /// Files that will be there later, and what for.
    coming: HashMap<PathBuf, Vec<Purpose>>,
    /// Files that could not be loaded, so they are not tried again.
    failed: HashSet<PathBuf>,
}

/// The queue the workers take from.
#[derive(Default)]
struct Requests {
    queue: Mutex<Queue>,
    ready: Condvar,
}

#[derive(Default)]
struct Queue {
    keys: VecDeque<(Key, bool)>,
    closed: bool,
}

impl ImageStore {
    /// Starts the workers.
    pub fn start() -> Result<Self> {
        let requests = Arc::new(Requests::default());
        let (sender, results) = channel();
        for number in 0..WORKERS {
            let (requests, sender) = (requests.clone(), sender.clone());
            std::thread::Builder::new()
                .name(format!("artwork-{number}"))
                .spawn(move || work(&requests, &sender))
                .context("starting an artwork loader")?;
        }
        Ok(Self {
            requests,
            results,
            state: RefCell::default(),
            on_request: OnceCell::new(),
            on_absent: OnceCell::new(),
        })
    }

    /// Sets what is told of each file that is asked for and is not there, once. It returns
    /// whether the file will be. Then [`arrived`](Self::arrived) or [`forget`](Self::forget)
    /// is to follow; until that, the file is not looked for again.
    pub fn on_absent(&self, handler: impl Fn(&Path) -> bool + 'static) {
        let _ = self.on_absent.set(Box::new(handler));
    }

    /// Loads the file at `path`, which was not there and is now. If it `is_there` not, it never
    /// will be.
    pub fn arrived(&self, path: &Path, is_there: bool) {
        let mut state = self.state.borrow_mut();
        let purposes = state.coming.remove(path);
        if !is_there {
            state.failed.insert(path.to_path_buf());
            return;
        }
        drop(state);
        for purpose in purposes.into_iter().flatten() {
            self.get(path, purpose);
        }
    }

    /// Nobody makes the file at `path` now. It is asked for anew when it is wanted again.
    pub fn forget(&self, path: &Path) {
        self.state.borrow_mut().coming.remove(path);
    }

    /// Sets what is told of every request, once. The UI makes some while it is being
    /// drawn, when nothing else would know of them.
    pub fn on_request(&self, handler: impl Fn() + 'static) {
        let _ = self.on_request.set(Box::new(handler));
    }

    /// Sets whether images are for a screen with many pixels. Returns whether that is new;
    /// what was loaded is then gone.
    pub fn set_fine(&self, fine: bool) -> bool {
        let mut state = self.state.borrow_mut();
        if state.fine == fine {
            return false;
        }
        state.fine = fine;
        state.loaded.clear();
        state.bytes = 0;
        true
    }

    /// The image at `path`, if it is loaded. If not, it is requested, and
    /// [`collect`](Self::collect) reports it when it is ready.
    pub fn get(&self, path: &Path, purpose: Purpose) -> Option<slint::Image> {
        let key = (path.to_path_buf(), purpose);
        let mut state = self.state.borrow_mut();
        state.clock += 1;
        let now = state.clock;
        if let Some((image, _, used)) = state.loaded.get_mut(&key) {
            *used = now;
            return Some(image.clone());
        }
        if let Some(purposes) = state.coming.get_mut(path) {
            if !purposes.contains(&purpose) {
                purposes.push(purpose);
            }
            return None;
        }
        if !state.failed.contains(path) && state.waiting.insert(key.clone()) {
            let mut queue = lock(&self.requests.queue);
            queue.keys.push_back((key, state.fine));
            if queue.keys.len() > MAX_WAITING
                && let Some((dropped, _)) = queue.keys.pop_front()
            {
                state.waiting.remove(&dropped);
            }
            self.requests.ready.notify_one();
            drop(queue);
            drop(state);
            if let Some(handler) = self.on_request.get() {
                handler();
            }
        }
        None
    }

    /// Whether any image is still being loaded.
    pub fn is_loading(&self) -> bool {
        !self.state.borrow().waiting.is_empty()
    }

    /// Takes in the images that finished loading, and returns which they are.
    pub fn collect(&self) -> Vec<Key> {
        let mut state = self.state.borrow_mut();
        let (mut arrived, mut outdated, mut absent) = (Vec::new(), Vec::new(), Vec::new());
        for (key, fine, result) in self.results.try_iter() {
            state.waiting.remove(&key);
            if fine != state.fine && result.is_ok() {
                outdated.push(key);
                continue;
            }
            match result {
                Ok(image) => {
                    state.insert(key.clone(), &image);
                    arrived.push(key);
                }
                Err(error) if is_absent(&error) && self.on_absent.get().is_some() => {
                    absent.push(key);
                }
                Err(error) => {
                    tracing::warn!(path = %key.0.display(), "cannot load artwork: {error:#}");
                    state.failed.insert(key.0);
                }
            }
        }
        drop(state);
        for (path, purpose) in absent {
            self.look_out(path, purpose);
        }
        for (path, purpose) in outdated {
            self.get(&path, purpose);
        }
        arrived
    }

    /// Asks whether the file at `path`, which is not there, will be.
    fn look_out(&self, path: PathBuf, purpose: Purpose) {
        let state = self.state.borrow();
        if state.failed.contains(&path) {
            return;
        }
        let is_known = state.coming.contains_key(&path);
        drop(state);
        // It may ask to forget another one.
        let is_coming = is_known || self.on_absent.get().is_some_and(|will_be| will_be(&path));
        let mut state = self.state.borrow_mut();
        if is_coming {
            let purposes = state.coming.entry(path).or_default();
            if !purposes.contains(&purpose) {
                purposes.push(purpose);
            }
        } else {
            tracing::warn!(path = %path.display(), "there is no such artwork");
            state.failed.insert(path);
        }
    }
}

fn is_absent(error: &anyhow::Error) -> bool {
    let error = error.downcast_ref::<std::io::Error>();
    error.is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

impl Drop for ImageStore {
    fn drop(&mut self) {
        lock(&self.requests.queue).closed = true;
        self.requests.ready.notify_all();
    }
}

impl State {
    fn insert(&mut self, key: Key, image: &RgbaImage) {
        let size = image.as_raw().len();
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            image.as_raw(),
            image.width(),
            image.height(),
        );
        let image = slint::Image::from_rgba8(buffer);
        self.clock += 1;
        if let Some((_, old, _)) = self.loaded.insert(key, (image, size, self.clock)) {
            self.bytes -= old;
        }
        self.bytes += size;
        let most = if self.fine {
            MAX_CACHED_FINE
        } else {
            MAX_CACHED_BYTES
        };
        while self.bytes > most && self.loaded.len() > 1 {
            let oldest = self.loaded.iter().min_by_key(|(_, (.., used))| *used);
            let Some(key) = oldest.map(|(key, _)| key.clone()) else {
                break;
            };
            if let Some((_, size, _)) = self.loaded.remove(&key) {
                self.bytes -= size;
            }
        }
    }
}

/// Locks the queue. A worker that panicked cannot have left it half-changed.
fn lock(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Decodes requested images until the store goes away.
fn work(requests: &Requests, results: &Sender<Loaded>) {
    loop {
        let mut queue = lock(&requests.queue);
        let (key, fine) = loop {
            if queue.closed {
                return;
            }
            // Newest first: the last thing asked for is what is on screen now.
            if let Some(key) = queue.keys.pop_back() {
                break key;
            }
            queue = requests
                .ready
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        };
        drop(queue);
        let image = load(&key.0, key.1, fine);
        if results.send((key, fine, image)).is_err() {
            return;
        }
    }
}

/// Whether `bytes` are an image that can be shown. Returns the usual extension of such a
/// file.
pub fn check(bytes: &[u8]) -> Result<&'static str> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let format = reader.format().context("it is not a JPEG or PNG")?;
    decode(reader)?;
    Ok(format.extensions_str().first().copied().unwrap_or("image"))
}

fn decode(mut reader: ImageReader<impl BufRead + Seek>) -> Result<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits);
    Ok(reader.decode()?)
}

/// Decodes the image at `path` and scales it for `purpose`.
fn load(path: &Path, purpose: Purpose, fine: bool) -> Result<RgbaImage> {
    let image = decode(ImageReader::open(path)?.with_guessed_format()?)?;
    let (width, height) = purpose.bounds(fine);
    let scaled = if image.width() <= width && image.height() <= height {
        image
    } else {
        // Smooth scaling costs several times the decoding for a poster of twenty
        // megapixels. A coarse pass first leaves it little to do.
        let coarse = if image.width() > 4 * width && image.height() > 4 * height {
            image.thumbnail(2 * width, 2 * height)
        } else {
            image
        };
        coarse.resize(width, height, FilterType::Triangle)
    };
    Ok(match purpose {
        Purpose::Backdrop => scaled.fast_blur(5.0).into_rgba8(),
        Purpose::Card | Purpose::Detail | Purpose::Scene => scaled.into_rgba8(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("hub-images-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn wait(store: &ImageStore) -> Vec<Key> {
        let start = Instant::now();
        let mut arrived = Vec::new();
        while store.is_loading() {
            assert!(start.elapsed() < Duration::from_secs(20), "loader stalled");
            std::thread::sleep(Duration::from_millis(2));
            arrived.extend(store.collect());
        }
        arrived
    }

    #[test]
    fn images_load_in_the_background_scaled_to_purpose() {
        let dir = TempDir::new("load");
        let path = dir.0.join("cover.png");
        RgbaImage::new(1000, 1500).save(&path).unwrap();

        let store = ImageStore::start().unwrap();
        let requests = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = requests.clone();
        store.on_request(move || counted.set(counted.get() + 1));
        assert!(store.get(&path, Purpose::Card).is_none());
        assert_eq!(wait(&store), [(path.clone(), Purpose::Card)]);
        let size = store.get(&path, Purpose::Card).unwrap().size();
        assert_eq!((size.width, size.height), (320, 480));
        assert_eq!(requests.get(), 1, "what is loaded is not requested");

        // On its way while the screen changes, it comes in the new size.
        assert!(store.set_fine(true) && !store.set_fine(true));
        assert!(store.get(&path, Purpose::Card).is_none());
        assert!(store.set_fine(false) && store.set_fine(true));
        wait(&store);
        let size = store.get(&path, Purpose::Card).unwrap().size();
        assert_eq!((size.width, size.height), (640, 960));
    }

    #[test]
    fn a_broken_image_is_tried_once() {
        let dir = TempDir::new("broken");
        let path = dir.0.join("cover.jpg");
        std::fs::write(&path, b"not an image").unwrap();

        let store = ImageStore::start().unwrap();
        assert!(store.get(&path, Purpose::Card).is_none());
        assert!(wait(&store).is_empty());
        assert!(store.get(&path, Purpose::Card).is_none());
        assert!(!store.is_loading());
    }

    #[test]
    fn a_file_that_is_still_to_be_made_is_loaded_once_it_is_there() {
        let dir = TempDir::new("coming");
        let [path, never, other] = ["a.png", "b.png", "c.png"].map(|name| dir.0.join(name));
        let store = ImageStore::start().unwrap();
        let asked = std::rc::Rc::new(RefCell::new(Vec::new()));
        let (told, no) = (asked.clone(), other.clone());
        store.on_absent(move |path| {
            told.borrow_mut().push(path.to_path_buf());
            path != no
        });
        let ask = |path: &Path| {
            assert!(store.get(path, Purpose::Card).is_none());
            assert!(store.get(path, Purpose::Detail).is_none());
            assert!(wait(&store).is_empty());
        };
        for path in [&path, &never, &other, &path] {
            ask(path);
        }
        assert_eq!(*asked.borrow(), [&*path, &*never, &*other]);

        RgbaImage::new(48, 48).save(&path).unwrap();
        store.arrived(&path, true);
        let mut loaded = wait(&store);
        loaded.sort_by_key(|(_, purpose)| *purpose == Purpose::Detail);
        let both = [Purpose::Card, Purpose::Detail].map(|purpose| (path.clone(), purpose));
        assert_eq!(loaded, both);
        store.arrived(&never, false);
        ask(&never);
        assert_eq!(asked.borrow().len(), 3);

        // Out of view before it was made, and in view again.
        let later = dir.0.join("d.png");
        ask(&later);
        store.forget(&later);
        ask(&later);
        assert_eq!(asked.borrow().len(), 5);
    }

    #[test]
    fn memory_is_bounded_and_the_least_recently_used_go_first() {
        let mut state = State::default();
        let image = RgbaImage::new(1024, 1024); // 4 MiB
        let key = |n: usize| (PathBuf::from(n.to_string()), Purpose::Card);
        for n in 0..40 {
            state.insert(key(n), &image);
        }
        assert!(state.bytes <= MAX_CACHED_BYTES);
        assert_eq!(state.loaded.len(), 32);
        assert!(!state.loaded.contains_key(&key(0)));
        assert!(state.loaded.contains_key(&key(39)));
    }
}
