//! Filling the library: scanning the folders, making the covers that comics lack, and asking what
//! was read without Hub.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::channel;

use hub_display::window::boot::Stage;
use hub_library::photos::Photo;
use hub_metadata::Settings;
use hub_players::comic;
use hub_traits::{Ended, Report, Supervisor};

use crate::covers::{Making, Wanted};
use crate::dates::Reading;
use crate::lookups::Lookups;
use crate::session::{Scan, Session};
use crate::thumbnails::Thumbnails;
use crate::{LOOK_EVERY, SHOW_FOUND_EVERY};

/// The scan that runs, if any, and what comes after it.
pub struct Scans {
    session: Rc<Session>,
    lookups: Rc<Lookups>,
    scan: RefCell<Option<Scan>>,
    timer: slint::Timer,
    /// Makes covers.
    supervisor: Rc<dyn Supervisor>,
    thumbnails: Rc<Thumbnails>,
    /// Where they are kept.
    covers: PathBuf,
    /// Shows them as they come, while some are being made.
    covers_timer: RefCell<Option<slint::Timer>>,
    /// Takes in when photos were taken, while that is being read.
    dates_timer: slint::Timer,
    /// Waits for what the comic-reader knows.
    comics_timer: slint::Timer,
    this: Weak<Self>,
}

impl Scans {
    /// None yet. After each, `lookups` look for what the library lacks, and `supervisor` has
    /// covers made in the folder `covers`. `thumbnails` are made of photos.
    pub fn new(
        session: Rc<Session>,
        lookups: Rc<Lookups>,
        (supervisor, thumbnails): (Rc<dyn Supervisor>, Rc<Thumbnails>),
        covers: PathBuf,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            session,
            lookups,
            scan: RefCell::default(),
            timer: slint::Timer::default(),
            supervisor,
            thumbnails,
            covers,
            covers_timer: RefCell::default(),
            dates_timer: slint::Timer::default(),
            comics_timer: slint::Timer::default(),
            this: this.clone(),
        })
    }

    /// Whether one is running.
    pub fn is_running(&self) -> bool {
        self.timer.running()
    }

    /// Shows the library once `scan` is done, looks up what it lacks as `settings`
    /// say, and does `after`. Drops the results of an earlier scan still running.
    pub fn follow(&self, scan: Scan, settings: Settings, after: impl FnOnce() + 'static) {
        self.scan.replace(Some(scan));
        // What these find would be lost with the library it is for.
        self.lookups.stop(settings);
        self.covers_timer.replace(None);
        // Drops what reads, too.
        self.dates_timer.stop();
        self.session.begin_scan();
        let this = self.this.clone();
        let mut after = Some(after);
        let poll = move || {
            let Some(scans) = this.upgrade() else {
                return;
            };
            let scanned = scans.scan.borrow().as_ref().and_then(Scan::poll);
            let Some(scanned) = scanned else { return };
            scans.timer.stop();
            scans.scan.replace(None);
            scans.thumbnails.set(scanned.thumbnails);
            scans
                .session
                .finish_scan(scanned.library, scanned.photos_not_shown);
            scans.make_covers(scanned.covers);
            scans.session.forget_dates(scanned.gone);
            scans.read_dates(scanned.unread);
            scans.catch_up();
            scans.lookups.start();
            if let Some(after) = after.take() {
                after();
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }

    /// Has the covers made that are `wanted`, and shows them as they come.
    fn make_covers(&self, wanted: Vec<Wanted>) {
        if wanted.is_empty() {
            return;
        }
        if let Err(error) = std::fs::create_dir_all(&self.covers) {
            tracing::error!(%error, dir = %self.covers.display(), "no place for covers");
            return;
        }
        let list = self.covers.join("wanted.list");
        let covers = wanted.iter().map(|one| (&*one.comic, &*one.cover));
        let plan = self.session.players().comics.covers_plan(covers, &list);
        let mut making = Making::start(&*self.supervisor, &plan, wanted);
        let this = self.this.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::Repeated, SHOW_FOUND_EVERY, move || {
            let Some(scans) = this.upgrade() else {
                return;
            };
            let (made, is_over) = making.poll();
            if !made.is_empty() {
                scans.session.add_covers(made);
            }
            if is_over && let Some(timer) = &*scans.covers_timer.borrow() {
                timer.stop();
            }
        });
        self.covers_timer.replace(Some(timer));
    }

    /// Has photos where they belong once it is read in the `unread` when they were taken.
    fn read_dates(&self, unread: Vec<Photo>) {
        if unread.is_empty() {
            return;
        }
        let mut reading = match Reading::start(unread) {
            Ok(reading) => reading,
            Err(error) => {
                tracing::error!("photos stay where they are: {error:#}");
                return;
            }
        };
        let this = self.this.clone();
        self.dates_timer
            .start(slint::TimerMode::Repeated, SHOW_FOUND_EVERY, move || {
                let Some(scans) = this.upgrade() else {
                    return;
                };
                let (read, is_over) = reading.poll();
                if !read.is_empty() {
                    scans.session.add_dates(read);
                }
                if is_over {
                    scans.dates_timer.stop();
                }
            });
    }

    /// Asks the comic-reader how far comics were read, and takes in what Hub was not told, such
    /// as of those that were opened without it.
    pub fn catch_up(&self) {
        if !self.session.has_comics() {
            return;
        }
        let plan = self.session.players().comics.positions_plan();
        let (sender, reports) = channel();
        let report = move |report| {
            // Somebody may have asked anew.
            let _ = sender.send(report);
        };
        // It is over by itself.
        self.supervisor.start(&plan, Box::new(report));
        let this = self.this.clone();
        let mut lines = Vec::new();
        let poll = move || {
            let Some(scans) = this.upgrade() else {
                return;
            };
            for report in reports.try_iter() {
                match report {
                    Report::Running { .. } => continue,
                    Report::Said(line) => {
                        lines.push(line);
                        continue;
                    }
                    Report::Ended(Ended::Exited(0)) => {}
                    Report::Ended(_) | Report::Failed(_) => {
                        tracing::warn!(?report, "the comic-reader does not say what was read");
                    }
                }
                scans.comics_timer.stop();
                let read = comic::read(lines.iter().map(|line| &**line));
                scans.session.catch_up(&read);
                return;
            }
        };
        self.comics_timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }

    /// What there is still to wait for before the library is as it will be, short of
    /// what comes from the network; `None` for nothing.
    pub fn waiting_for(&self) -> Option<Stage> {
        if let Some(scan) = &*self.scan.borrow() {
            return Some(Stage::Scan(scan.current()));
        }
        self.lookups.is_reading_cache().then_some(Stage::Details)
    }
}
