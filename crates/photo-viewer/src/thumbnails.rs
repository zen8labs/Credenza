//! Making small pictures of photos for Hub, for as long as that wants some.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use hub_picture::{Region, Resizer, save_jpeg};
use hub_pipe::photo::{CLIPS, Made, Photo, Wanted};
use hub_pipe::{Heard, Pipe};
use image::RgbImage;

use crate::photo;

/// The shorter side of a small picture: enough for a square that is a sixth as wide as a 4K
/// screen, nearly.
const SHORT_SIDE: u32 = 480;
/// The longer side at most, which counts for a panorama.
const MAX_SIDE: u32 = 1280;
/// The most photos to work on at once.
const MAX_WORKERS: usize = 4;

/// What takes a picture out of a video, and how long it may take for that: some files never end.
const PLAYER: &str = "mpv";
const TAKES_AT_MOST: Duration = Duration::from_secs(20);
/// How often to look whether it has.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// What there is to make.
#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    ready: Condvar,
}

#[derive(Default)]
struct State {
    /// The first last.
    wanted: Vec<Photo>,
    /// What is being made.
    running: HashSet<Photo>,
    closed: bool,
}

/// What the thread that speaks to Hub waits for.
enum Event {
    Heard(Heard<Wanted>),
    Made(Made),
}

/// Does what Hub asks for over the standard input, until that is enough.
pub fn run() -> Result<()> {
    let mut pipe = Pipe::open().context("speaking to Hub")?;
    let (happened, events) = channel();
    let heard = happened.clone();
    let hear = move |what| {
        // Nobody listens at the end, here and below.
        let _ = heard.send(Event::Heard(what));
    };
    pipe.listen(hear).context("listening to Hub")?;
    let queue = Queue::default();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        // One is left for Hub, which is being used.
        for _ in 0..(cores - 1).clamp(1, MAX_WORKERS) {
            scope.spawn(|| queue.work(&|made| _ = happened.send(Event::Made(made))));
        }
        for event in &events {
            match event {
                Event::Heard(Heard::Asked(Wanted::Want { photos })) => queue.want(photos),
                Event::Heard(Heard::Quit) => break,
                Event::Made(made) => pipe.say(&made),
            }
        }
        queue.close();
    });
    Ok(())
}

impl Queue {
    /// Has these made instead of what was wanted until now.
    fn want(&self, mut photos: Vec<Photo>) {
        photos.reverse();
        let mut state = self.lock();
        photos.retain(|photo| !state.running.contains(photo));
        state.wanted = photos;
        drop(state);
        self.ready.notify_all();
    }

    fn close(&self) {
        self.lock().closed = true;
        self.ready.notify_all();
    }

    /// Makes one after the other until there is to be an end, and says what came of each.
    fn work(&self, say: &dyn Fn(Made)) {
        let mut resizer = Resizer::new();
        while let Some(photo) = self.next() {
            let made = make(&photo, &mut resizer, &|| self.lock().closed);
            self.lock().running.remove(&photo);
            let path = photo.path;
            say(match made {
                Ok(()) => Made::Made { path },
                Err(error) => {
                    tracing::warn!(path = %path.display(), "cannot make a small picture: {error:#}");
                    Made::Failed { path }
                }
            });
        }
    }

    /// Waits for something to make.
    fn next(&self) -> Option<Photo> {
        let mut state = self.lock();
        while !state.closed {
            if let Some(photo) = state.wanted.pop() {
                state.running.insert(photo.clone());
                return Some(photo);
            }
            let woken = self.ready.wait(state);
            state = woken.unwrap_or_else(PoisonError::into_inner);
        }
        None
    }

    /// Nothing here leaves anything half done, so a thread that panicked does no harm.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Makes the small picture of a `photo`, unless it is there or it `is_over`.
fn make(photo: &Photo, resizer: &mut Resizer, is_over: &dyn Fn() -> bool) -> Result<()> {
    if photo.thumbnail.exists() {
        return Ok(());
    }
    if !is_clip(&photo.path) {
        return make_from(&photo.path, &photo.thumbnail, resizer);
    }
    // What it writes is called what it wants.
    let folder = photo.thumbnail.with_extension("frame");
    let taken = take_frame(&photo.path, &folder, is_over);
    let made = taken.and_then(|frame| make_from(&frame, &photo.thumbnail, resizer));
    if let Err(error) = std::fs::remove_dir_all(&folder) {
        tracing::warn!(folder = %folder.display(), %error, "cannot delete a picture of a video");
    }
    made
}

fn is_clip(path: &Path) -> bool {
    let extension = path.extension().and_then(|it| it.to_str());
    extension.is_some_and(|it| CLIPS.iter().any(|clip| it.eq_ignore_ascii_case(clip)))
}

/// Has a picture of the video at `path` put in a new `folder`, from soon after its beginning, where
/// some are still dark.
fn take_frame(path: &Path, folder: &Path, is_over: &dyn Fn() -> bool) -> Result<PathBuf> {
    std::fs::create_dir_all(folder).context("no place for a picture of a video")?;
    let mut outdir = std::ffi::OsString::from("--vo-image-outdir=");
    outdir.push(folder);
    let mut player = Command::new(PLAYER)
        .args([
            // Whatever the user has mpv do is for what they watch.
            "--no-config",
            "--no-audio",
            "--sid=no",
            "--start=10%",
            "--hr-seek=no",
            "--frames=1",
            "--hwdec=no",
            "--vd-lavc-threads=2",
            "--vo=image",
            "--vo-image-format=jpg",
            "--really-quiet",
        ])
        .arg(outdir)
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("mpv does not start")?;
    let started = Instant::now();
    loop {
        if player.try_wait().context("following mpv")?.is_some() {
            break;
        }
        if is_over() || started.elapsed() > TAKES_AT_MOST {
            player.kill().context("ending mpv")?;
            player.wait().context("ending mpv")?;
        }
        std::thread::sleep(LOOK_EVERY);
    }
    let frame = folder.join("00000001.jpg");
    ensure!(frame.is_file(), "mpv finds no picture in it");
    Ok(frame)
}

/// Makes a small picture of the one at `path`.
fn make_from(path: &Path, thumbnail: &Path, resizer: &mut Resizer) -> Result<()> {
    let facts = photo::look(path)?;
    let (width, height) = facts.turn.size(facts.size);
    let by = (SHORT_SIDE as f32 / width.min(height) as f32)
        .min(MAX_SIDE as f32 / width.max(height) as f32)
        .min(1.0);
    let side = |side: u32| ((side as f32 * by).round() as u32).max(1);
    let size = (side(width), side(height));
    let whole = Region::whole(width, height);
    let pixels = photo::decode(path)?.make(whole, size, facts.turn, resizer)?;
    let picture = RgbImage::from_raw(size.0, size.1, pixels);
    save_jpeg(&picture.context("the picture has another size")?, thumbnail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, exif, jpeg, with_exif};

    #[test]
    fn what_is_wanted_is_made_and_nothing_else() {
        let dir = TempDir::new("thumbnails");
        let red_left = |x: u32| if x < 1000 { [250, 0, 0] } else { [0, 0, 250] };
        let large = jpeg(2000, 1000, |x, _| red_left(x));
        let photo = |name: &str, bytes: &[u8]| Photo {
            path: dir.file(name, bytes),
            thumbnail: dir.path().join(format!("{name}.small")),
        };
        let turned = photo("turned.jpg", &with_exif(&large, &exif(6, false)));
        let small = photo("small.jpg", &jpeg(30, 20, |_, _| [9; 3]));
        let broken = photo("broken.jpg", b"nothing");
        let there = photo("there.jpg", b"nothing");
        let late = photo("late.jpg", &large);
        std::fs::write(&there.thumbnail, "as it was").unwrap();

        let queue = Queue::default();
        let (sender, said) = channel();
        queue.want(vec![late.clone()]);
        let wanted = [&turned, &small, &broken, &there].map(Photo::clone);
        queue.want(wanted.to_vec());
        std::thread::scope(|scope| {
            scope.spawn(|| queue.work(&|made| sender.send(made).unwrap()));
            let path = |photo: &Photo| photo.path.clone();
            for expected in [
                Made::Made {
                    path: path(&turned),
                },
                Made::Made { path: path(&small) },
                Made::Failed {
                    path: path(&broken),
                },
                Made::Made { path: path(&there) },
            ] {
                assert_eq!(said.recv().unwrap(), expected);
            }
            queue.close();
        });
        let open = |photo: &Photo| {
            let bytes = std::fs::read(&photo.thumbnail).unwrap();
            image::load_from_memory(&bytes).unwrap().into_rgb8()
        };
        // Upright, the red half is above.
        let turned = open(&turned);
        assert_eq!(turned.dimensions(), (480, 960));
        assert!(turned.get_pixel(240, 100).0[0] > 230);
        assert_eq!(open(&small).dimensions(), (30, 20));
        assert_eq!(std::fs::read(&there.thumbnail).unwrap(), b"as it was");
        assert!(!broken.thumbnail.exists() && !late.thumbnail.exists());
    }
}
