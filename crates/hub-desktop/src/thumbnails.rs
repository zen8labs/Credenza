//! Small pictures of photos, which the photo-viewer makes (ADR-0115): of those in view when
//! they are, and of the others while nothing else is to be done.
//!
//! Each photo has the file of its small picture as its cover from the start, whether that is
//! there or not. So the library stays as it is while thousands of them are made.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use hub_core::{ContentKind, ItemId};
use hub_display::images::artwork::Artwork;
use hub_library::photos::Photo;
use hub_pipe::photo::{self, Made, Wanted};
use hub_players::photo::PhotoViewer;
use hub_traits::{Report, Running, Supervisor};

use crate::handoff::reporter;

/// How many of those that were asked for are made. The first ones are out of view by then.
const MOST_WANTED: usize = 256;
/// How often to look what was made, which may be waited for.
const LOOK_EVERY: Duration = Duration::from_millis(30);

/// The small pictures there can be.
#[derive(Default)]
pub struct Possible {
    /// The photo that each is of.
    photos: HashMap<PathBuf, PathBuf>,
    /// Those that are not there, that of the latest photo last.
    rest: Vec<PathBuf>,
}

impl Possible {
    /// Those of the photos that were `found`, which are in `folder`.
    pub fn of(found: &[Photo], folder: &Path) -> Self {
        let there = names_in(folder);
        let is_there = |photo: &Photo| {
            let name = photo.thumbnail.file_name();
            name.is_some_and(|name| there.contains(name))
        };
        let mut rest: Vec<_> = found.iter().filter(|photo| !is_there(photo)).collect();
        rest.sort_by_key(|photo| photo.stamp.modified);
        let photos = found.iter();
        Self {
            photos: photos
                .map(|photo| (photo.thumbnail.clone(), photo.path.clone()))
                .collect(),
            rest: rest
                .into_iter()
                .map(|photo| photo.thumbnail.clone())
                .collect(),
        }
    }
}

fn names_in(folder: &Path) -> HashSet<OsString> {
    // Without a folder none was ever made.
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files.map(|file| file.file_name()).collect()
}

/// Deletes the small pictures in `folder` of photos that are `gone`, and of those `found` as
/// they were before they were changed.
pub fn remove_outdated(folder: &Path, found: &[Photo], gone: &[PathBuf]) {
    let names = found.iter().filter_map(|photo| photo.thumbnail.file_stem());
    let current: HashSet<_> = names.filter_map(|name| name.to_str()).collect();
    let gone = gone
        .iter()
        .map(|path| ItemId::for_content(ContentKind::Photo, path));
    let known: HashSet<ItemId> = found.iter().map(|photo| photo.id).chain(gone).collect();
    let known: HashSet<String> = known
        .iter()
        .map(|id| format!("{:016x}", id.get()))
        .collect();
    for name in names_in(folder) {
        // One that is being written has more after the same.
        let of = name.to_str().and_then(|name| name.split('.').next());
        let is_outdated = of.is_some_and(|of| {
            let id = of.split_once('-').map_or(of, |(id, _)| id);
            !current.contains(of) && known.contains(id)
        });
        if is_outdated && let Err(error) = std::fs::remove_file(folder.join(&name)) {
            tracing::warn!(?name, %error, "cannot delete an old picture");
        }
    }
}

/// Has them made.
pub struct Thumbnails {
    artwork: Rc<Artwork>,
    supervisor: Rc<dyn Supervisor>,
    viewer: PhotoViewer,
    folder: PathBuf,
    state: RefCell<State>,
    timer: slint::Timer,
    this: Weak<Self>,
}

#[derive(Default)]
struct State {
    possible: Possible,
    /// Those that were asked for, the latest last.
    wanted: VecDeque<PathBuf>,
    /// Whether the program does not know of all of these yet.
    is_news: bool,
    /// The one that is made while nobody asks for any.
    resting: Option<PathBuf>,
    /// What makes them, while there is something to make.
    running: Option<(Box<dyn Running>, Receiver<Report>)>,
    is_paused: bool,
    /// Whether they cannot be made at all.
    is_broken: bool,
}

/// What came of asking what to do next.
#[derive(PartialEq, Debug)]
enum Next {
    /// To have these made and none that was said before.
    Say(Vec<photo::Photo>),
    /// To wait for those that are being made.
    Wait,
    /// All are there.
    Over,
}

impl State {
    /// Takes in that the small picture at `path` is asked for. Returns one that is not to be made
    /// any more.
    fn want(&mut self, path: &Path) -> Option<PathBuf> {
        self.wanted.push_back(path.to_path_buf());
        self.is_news = true;
        let is_full = self.wanted.len() > MOST_WANTED;
        is_full.then(|| self.wanted.pop_front()).flatten()
    }

    fn next(&mut self) -> Next {
        let photo = |thumbnail: &PathBuf| {
            Some(photo::Photo {
                path: self.possible.photos.get(thumbnail)?.clone(),
                thumbnail: thumbnail.clone(),
            })
        };
        if std::mem::take(&mut self.is_news) && !self.wanted.is_empty() {
            // The latest is in view.
            let photos = self.wanted.iter().rev().filter_map(photo).collect();
            // It may not have been begun.
            self.possible.rest.extend(self.resting.take());
            return Next::Say(photos);
        }
        if !self.wanted.is_empty() || self.resting.is_some() {
            return Next::Wait;
        }
        self.resting = self.possible.rest.pop();
        match &self.resting {
            Some(resting) => Next::Say(photo(resting).into_iter().collect()),
            None => Next::Over,
        }
    }

    /// Takes in that the photo at `path` is through. Returns its small picture if that was asked
    /// for.
    fn finish(&mut self, path: &Path) -> Option<PathBuf> {
        let photos = &self.possible.photos;
        let is_of = |thumbnail: &PathBuf| photos.get(thumbnail).is_some_and(|of| of == path);
        if self.resting.as_ref().is_some_and(is_of) {
            self.resting = None;
            return None;
        }
        let place = self.wanted.iter().position(is_of)?;
        self.wanted.remove(place)
    }
}

impl Thumbnails {
    /// None yet. `viewer`, started by `supervisor`, makes those that `artwork` asks for in
    /// `folder`.
    pub fn new(
        artwork: Rc<Artwork>,
        supervisor: Rc<dyn Supervisor>,
        viewer: PhotoViewer,
        folder: PathBuf,
    ) -> Rc<Self> {
        let thumbnails = Rc::new_cyclic(|this: &Weak<Self>| Self {
            artwork,
            supervisor,
            viewer,
            folder,
            state: RefCell::default(),
            timer: slint::Timer::default(),
            this: this.clone(),
        });
        let this = thumbnails.this.clone();
        thumbnails.artwork.on_absent(move |path| {
            let thumbnails = this.upgrade();
            thumbnails.is_some_and(|thumbnails| thumbnails.want(path))
        });
        thumbnails
    }

    /// Goes by what is `possible` now, after a scan.
    pub fn set(&self, possible: Possible) {
        let mut state = self.state.borrow_mut();
        state.possible = possible;
        state.resting = None;
        state.is_news = true;
        state.is_broken = false;
        let State {
            possible, wanted, ..
        } = &mut *state;
        let (stay, gone) = wanted
            .drain(..)
            .partition(|path| possible.photos.contains_key(path));
        *wanted = stay;
        drop(state);
        for path in gone {
            self.artwork.forget(&path);
        }
        self.go_on();
    }

    /// Makes none for as long as this is so, as the machine is needed for something else.
    pub fn pause(&self, is_paused: bool) {
        self.state.borrow_mut().is_paused = is_paused;
        if is_paused {
            self.stop();
        } else {
            self.go_on();
        }
    }

    /// Has the small picture at `path` made. Returns whether it can be.
    fn want(&self, path: &Path) -> bool {
        let mut state = self.state.borrow_mut();
        if state.is_broken || !state.possible.photos.contains_key(path) {
            return false;
        }
        let dropped = state.want(path);
        drop(state);
        if let Some(dropped) = dropped {
            self.artwork.forget(&dropped);
        }
        self.go_on();
        true
    }

    fn go_on(&self) {
        if self.timer.running() || self.state.borrow().is_paused {
            return;
        }
        let this = self.this.clone();
        let turn = move || {
            if let Some(this) = this.upgrade() {
                this.turn();
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, turn);
    }

    fn stop(&self) {
        self.timer.stop();
        let mut state = self.state.borrow_mut();
        if let Some((running, _)) = state.running.take() {
            running.stop();
        }
        // The next one is to know of them all.
        state.is_news = true;
        let resting = state.resting.take();
        state.possible.rest.extend(resting);
    }

    fn turn(&self) {
        self.take_in();
        let next = self.state.borrow_mut().next();
        match next {
            Next::Say(photos) => self.say(photos),
            Next::Wait => {}
            Next::Over => self.stop(),
        }
    }

    /// Takes in what was made.
    fn take_in(&self) {
        let reports: Vec<_> = match &self.state.borrow().running {
            Some((_, reports)) => reports.try_iter().collect(),
            None => return,
        };
        for report in reports {
            let (path, is_there) = match report {
                Report::Running { .. } => continue,
                Report::Said(line) => match hub_pipe::read(&line) {
                    Some(Made::Made { path }) => (path, true),
                    Some(Made::Failed { path }) => (path, false),
                    None => continue,
                },
                Report::Ended(_) | Report::Failed(_) => {
                    tracing::error!(?report, "no small pictures of photos are made");
                    self.break_off();
                    return;
                }
            };
            let thumbnail = self.state.borrow_mut().finish(&path);
            if let Some(thumbnail) = thumbnail {
                self.artwork.arrived(&thumbnail, is_there);
            }
        }
    }

    /// Makes none any more, until the next scan.
    fn break_off(&self) {
        let mut state = self.state.borrow_mut();
        state.is_broken = true;
        state.running = None;
        state.possible.rest.clear();
        state.resting = None;
        let wanted = std::mem::take(&mut state.wanted);
        drop(state);
        for path in wanted {
            self.artwork.arrived(&path, false);
        }
    }

    fn say(&self, photos: Vec<photo::Photo>) {
        let mut state = self.state.borrow_mut();
        let (running, _) = state.running.get_or_insert_with(|| {
            if let Err(error) = std::fs::create_dir_all(&self.folder) {
                tracing::error!(%error, dir = %self.folder.display(), "no place for small pictures");
            }
            let (report, reports) = reporter();
            let plan = self.viewer.thumbnails_plan();
            (self.supervisor.start(&plan, report), reports)
        });
        if let Some(line) = hub_pipe::line(&Wanted::Want { photos }) {
            running.say(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use hub_traits::Stamp;

    use super::*;

    fn photo(name: &str, folder: &Path, modified: i64) -> Photo {
        let path = PathBuf::from(format!("/p/{name}.jpg"));
        let id = ItemId::for_content(ContentKind::Photo, &path);
        Photo {
            id,
            path,
            thumbnail: folder.join(format!("{:016x}-{modified}.jpg", id.get())),
            stamp: Stamp { modified, size: 1 },
            is_read: true,
        }
    }

    fn said(next: Next) -> Vec<String> {
        let Next::Say(photos) = next else {
            panic!("nothing is said but {next:?}");
        };
        let names = photos.iter().map(|photo| photo.path.file_stem().unwrap());
        names.map(|name| name.to_str().unwrap().into()).collect()
    }

    #[test]
    fn what_is_in_view_comes_first_and_then_the_latest() {
        let folder = Path::new("/none");
        let names = ["a", "b", "c", "d"];
        let photos: Vec<_> = (1..)
            .zip(names)
            .map(|(n, it)| photo(it, folder, n))
            .collect();
        let mut state = State {
            possible: Possible::of(&photos, folder),
            ..State::default()
        };
        assert_eq!(said(state.next()), ["d"]);
        assert_eq!(state.next(), Next::Wait);
        // What nobody waited for is not shown.
        assert_eq!(state.finish(&photos[3].path), None);
        assert_eq!(said(state.next()), ["c"]);

        // This one may be dropped for them, so it has its turn again.
        assert_eq!(state.want(&photos[0].thumbnail), None);
        assert_eq!(state.want(&photos[1].thumbnail), None);
        assert_eq!(said(state.next()), ["b", "a"]);
        assert_eq!(state.finish(&photos[2].path), None);
        let shown = state.finish(&photos[1].path);
        assert_eq!(shown.as_ref(), Some(&photos[1].thumbnail));
        assert_eq!(state.next(), Next::Wait);
        assert!(state.finish(&photos[0].path).is_some());
        assert_eq!(said(state.next()), ["c"]);
        assert_eq!(state.finish(&photos[2].path), None);
        // They were there already, which the viewer sees by itself.
        assert_eq!(said(state.next()), ["b"]);
        state.finish(&photos[1].path);
        assert_eq!(said(state.next()), ["a"]);
        state.finish(&photos[0].path);
        assert_eq!(state.next(), Next::Over);
    }

    #[test]
    fn what_was_scrolled_past_is_not_made() {
        let mut state = State::default();
        let path = |n: usize| PathBuf::from(n.to_string());
        let mut dropped = (0..MOST_WANTED + 2).filter_map(|n| state.want(&path(n)));
        assert_eq!(dropped.next(), Some(path(0)));
        assert_eq!(dropped.next(), Some(path(1)));
        assert_eq!(dropped.next(), None);
    }

    #[test]
    fn small_pictures_of_what_is_gone_or_changed_are_deleted() {
        let folder = std::env::temp_dir().join(format!("hub-thumbnails-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let of = |name, modified| photo(name, &folder, modified);
        let absent = of("on-another-disk", 1);
        let there = [of("a", 1), of("a", 2), of("gone", 1), absent.clone()];
        for photo in &there {
            std::fs::write(&photo.thumbnail, "").unwrap();
        }
        let found = [of("a", 2), of("b", 1)];
        remove_outdated(&folder, &found, &["/p/gone.jpg".into()]);
        let expected = [&found[0], &absent].map(|photo| photo.thumbnail.file_name().unwrap());
        assert_eq!(names_in(&folder), expected.map(Into::into).into());
        assert_eq!(
            Possible::of(&found, &folder).rest,
            [found[1].thumbnail.clone()]
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
