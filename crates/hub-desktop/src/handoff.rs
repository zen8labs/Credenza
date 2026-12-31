//! Handing the screen, the devices and the sound to an external player, and taking them back
//! (ADR-0035).
//!
//! Hub's window stays where it is, behind that of the player, and says what is playing. Both are in
//! the [screen of Hub](crate::own_screen), if there is one, so nothing else shows in between.
//!
//! Music is the exception (ADR-0014): it goes on when its player is left, so that is followed
//! apart from the others.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hub_core::language::MessageTexts;
use hub_core::{ContentKind, ItemId, KeptItem, Mode, MusicAction, Output, Reached};
use hub_players::mpv::{NO_PICTURE, Viewing, Watched};
use hub_players::music::{self, Ask, Listening, Music, Turn};
use hub_players::{comic, compositor, photo};
use hub_traits::{Ended, LaunchError, LaunchPlan, Report, Reporter, Running, Supervisor};

use crate::awake::Awake;
use crate::frontend::Frontend;
use crate::input::{SharedInput, ShownCombo};
use crate::own_screen::{self, OwnScreen};
use crate::session::Session;
use crate::storage::Storage;

mod around;
mod decorated;
mod overlay;

pub use around::Frame;
use around::Framed;
pub use decorated::{Played, PlayedGame, PlayedVideo};
use overlay::Over;

/// How often to look for what is reported of a player.
const POLL_EVERY: Duration = Duration::from_millis(50);
/// How long to wait for what is played to end with Hub. The supervisor ends it by force before that.
const ENDS_WITHIN: Duration = Duration::from_secs(12);
/// How often to look what the music does.
const FOLLOW_MUSIC_EVERY: Duration = Duration::from_millis(100);

/// What the user wants of external players.
pub enum PlayerRequest {
    /// To play something.
    Start {
        item: KeptItem,
        /// The type whose player it has, which is another one for a video among photos.
        player: ContentKind,
        plan: LaunchPlan,
        /// How it is shown, if that can be chosen.
        frame: Option<Frame>,
    },
    /// To play music, beginning with `item`.
    Listen {
        item: KeptItem,
        listening: Listening,
    },
    /// To open a player by itself, which is called this.
    Open {
        name: String,
        plan: LaunchPlan,
        /// How it is shown, if that can be chosen.
        frame: Option<Frame>,
    },
    /// To open the file-explorer.
    Explore(LaunchPlan),
    /// To show photos while nobody is there.
    Idle(LaunchPlan),
    /// To open the overlay over what has the screen, or to close it.
    Overlay,
    /// To stop what is playing.
    Stop,
    /// To do something about the music that goes on.
    Music(MusicAction),
    /// To add this to it, after the current track or last. Where nothing plays, it is played,
    /// beginning with `item`.
    Add {
        item: KeptItem,
        next: bool,
        listening: Listening,
    },
    /// To let the music-player know that these files are favorites.
    Favorites(Vec<PathBuf>),
    /// To have the music go on at this one, or on the usual device.
    Output(Option<Output>),
}

/// Does the handoffs, one at a time, and follows the music.
pub struct Handoff {
    supervisor: Rc<dyn Supervisor>,
    /// `None` if the desktop shows every window by itself.
    screen: Option<Rc<OwnScreen>>,
    session: Rc<Session>,
    frontend: Rc<Frontend>,
    storage: Rc<Storage>,
    input: SharedInput,
    combo: Rc<ShownCombo>,
    /// Reads gamepads, and goes on with the music.
    devices_timer: Rc<slint::Timer>,
    playing: RefCell<Option<Playing>>,
    /// What mpv shows, while that has the screen.
    viewing: RefCell<Option<Viewed>>,
    /// Looks for reports.
    timer: slint::Timer,
    music: Music,
    /// What the music began with, and whether its player runs, so that this is stored.
    listening: RefCell<(Option<KeptItem>, bool)>,
    music_timer: slint::Timer,
    /// Looks at the buttons that are shown around a game.
    buttons_timer: slint::Timer,
    over: Over,
    this: Weak<Self>,
}

/// The mpv that has the screen.
struct Viewed {
    viewing: Viewing,
    /// The video that it shows now, and how far that is.
    shown: ItemId,
    reached: Option<Reached>,
    /// Whether it is one of the library's videos, of which that is kept.
    is_kept: bool,
    /// Whether it was near its end, if that is known.
    is_finished: Option<bool>,
}

/// What takes the screen once a player is gone.
enum Next {
    /// The video at this `path`, which the photos came to.
    Clip {
        path: PathBuf,
        /// The order of their slideshow, if there is one.
        order: Option<Vec<usize>>,
    },
    /// The photos again, from that video on.
    Photos {
        path: PathBuf,
        order: Option<Vec<usize>>,
    },
}

/// The player that has the screen.
pub struct Playing {
    /// What it is called.
    title: String,
    /// What it plays, unless it was opened by itself.
    item: Option<KeptItem>,
    /// The type whose player it is, if it plays something.
    player: Option<ContentKind>,
    next: Option<Next>,
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// Whether it runs, and is stored as what is played.
    runs: bool,
    /// Whether it may have changed what is in the library.
    changes_files: bool,
    /// The item it shows now, which may be one after that.
    shown: Option<ItemId>,
    /// How it is shown, if that is not up to the desktop.
    framed: Option<Framed>,
    /// The mode of what has the whole screen and can have another one all the same: comics, which
    /// have what is around in their own window.
    own_mode: Option<Mode>,
    /// Whether it was counted that the item was played.
    is_counted: bool,
    /// For as long as photos go on by themselves.
    awake: Option<Awake>,
}

pub(crate) fn reporter() -> (Reporter, Receiver<Report>) {
    let (sender, reports) = channel();
    let report = move |report| {
        // Nobody is left to tell once Hub has ended.
        let _ = sender.send(report);
    };
    (Box::new(report), reports)
}

impl Handoff {
    /// Does what the user asks for in `session` from now on, with `supervisor`, on the `screen` of
    /// Hub.
    pub fn new(
        (supervisor, screen): (Rc<dyn Supervisor>, Option<Rc<OwnScreen>>),
        (session, frontend, storage): (Rc<Session>, Rc<Frontend>, Rc<Storage>),
        (input, combo, devices_timer): (SharedInput, Rc<ShownCombo>, Rc<slint::Timer>),
    ) -> Rc<Self> {
        let handoff = Rc::new_cyclic(|this: &Weak<Self>| Self {
            music: Music::new(supervisor.clone()),
            listening: RefCell::default(),
            supervisor,
            screen,
            session,
            frontend,
            storage,
            input,
            combo,
            devices_timer,
            playing: RefCell::default(),
            viewing: RefCell::default(),
            timer: slint::Timer::default(),
            music_timer: slint::Timer::default(),
            buttons_timer: slint::Timer::default(),
            over: Over::default(),
            this: this.clone(),
        });
        let this = handoff.this.clone();
        handoff.session.on_player(move |request| {
            let this = this.clone();
            // Later, as this is running in the very timer or callback that has the input.
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(handoff) = this.upgrade() {
                    handoff.handle(request);
                }
            });
        });
        let favorites = handoff.session.favorite_tracks();
        handoff.music.set_favorites(favorites);
        let this = handoff.this.clone();
        let follow = move || {
            if let Some(handoff) = this.upgrade() {
                handoff.follow_music();
            }
        };
        let every = FOLLOW_MUSIC_EVERY;
        handoff
            .music_timer
            .start(slint::TimerMode::Repeated, every, follow);
        handoff
    }

    fn handle(&self, request: PlayerRequest) {
        let music = &self.music;
        match request {
            PlayerRequest::Favorites(paths) => music.set_favorites(paths),
            PlayerRequest::Output(output) => music.play_on(output.as_ref()),
            PlayerRequest::Add {
                next, listening, ..
            } if music.add(&listening.opening.tracks, next) => {}
            PlayerRequest::Start { .. }
            | PlayerRequest::Open { .. }
            | PlayerRequest::Idle(_)
            | PlayerRequest::Listen { .. }
            | PlayerRequest::Add { .. }
                if self.playing.borrow().is_some() => {}
            PlayerRequest::Listen { item, listening }
            | PlayerRequest::Add {
                item, listening, ..
            } => {
                self.release(&item.title, Some(item.id), Some(ContentKind::Music));
                music.play(item.title.clone(), listening);
                self.store_music(item);
            }
            PlayerRequest::Start {
                item,
                player,
                plan,
                frame,
            } => {
                // Reading and looking at photos go well with music.
                if !matches!(player, ContentKind::Comic | ContentKind::Photo) {
                    music.interrupt();
                }
                let title = item.title.clone();
                self.start(title, (Some(item), Some(player)), plan, frame);
            }
            // Without an item: Hub stays where it is, whichever photo shows.
            PlayerRequest::Idle(plan) => {
                let title = self.storage.texts().settings.screensaver;
                self.start(title.into(), (None, Some(ContentKind::Photo)), plan, None);
                self.session.set_idle();
            }
            PlayerRequest::Open { name, plan, frame } => {
                music.interrupt();
                self.start(name, (None, None), plan, frame);
            }
            // It makes no sound, so the music goes on.
            PlayerRequest::Explore(plan) => {
                let title = self.storage.texts().settings.files;
                self.start(title.into(), (None, None), plan, None);
                if let Some(playing) = &mut *self.playing.borrow_mut() {
                    playing.changes_files = true;
                }
            }
            PlayerRequest::Overlay => self.toggle_overlay(),
            PlayerRequest::Stop => {
                if let Some(playing) = &*self.playing.borrow() {
                    tracing::info!(title = playing.title, "stopping the player");
                    self.end(playing);
                } else {
                    tracing::info!("stopping the music");
                    music.stop();
                }
            }
            PlayerRequest::Music(action) => match action {
                MusicAction::Previous => music.ask(&Ask::Previous),
                MusicAction::Toggle => music.ask(&Ask::Toggle),
                MusicAction::Next => music.ask(&Ask::Next),
                MusicAction::Open => {
                    let track = music.track().unwrap_or_default();
                    self.release(&track.title, None, Some(ContentKind::Music));
                    music.show();
                }
            },
        }
    }

    /// Stores that the music began with `item`, by the player that there is or that comes.
    fn store_music(&self, item: KeptItem) {
        let mut listening = self.listening.borrow_mut();
        let store = &self.storage.store;
        if let (Some(before), true) = &*listening {
            store.end_session(before.id, now());
            store.begin_session(item.clone(), now());
        }
        listening.0 = Some(item);
    }

    /// Stores that the player of the music is gone.
    fn end_music(&self) {
        let mut listening = self.listening.borrow_mut();
        if let (Some(item), true) = &*listening {
            self.storage.store.end_session(item.id, now());
        }
        listening.1 = false;
    }

    /// Has the player of `plan` take the screen, or a part of it if the `frame` says so. The `player`
    /// is the type whose player that is.
    fn start(
        &self,
        title: String,
        (item, player): (Option<KeptItem>, Option<ContentKind>),
        plan: LaunchPlan,
        frame: Option<Frame>,
    ) {
        let id = item.as_ref().map(|item| item.id);
        self.release(&title, id, player);
        let (plan, framed) = match &self.screen {
            Some(screen) => {
                let (plan, framed) = around::frame(&title, plan, frame);
                screen.say(compositor::region(framed.part()));
                screen.say(framed.filtered());
                self.decorate(&framed);
                (plan, Some(framed))
            }
            None => (plan, None),
        };
        let own_mode = player.zip(id).and_then(|(player, id)| match player {
            ContentKind::Comic => Some(self.session.mode_of_comic(id)),
            ContentKind::Photo => Some(self.session.mode_of_photos()),
            _ => None,
        });
        let (report, reports) = reporter();
        let running = self.supervisor.start(&plan, report);
        self.follow(Playing {
            title,
            shown: id,
            item,
            player,
            next: None,
            running,
            reports,
            runs: false,
            changes_files: false,
            framed,
            own_mode,
            is_counted: false,
            awake: None,
        });
    }

    /// Takes in what the music does, and lets its player have the screen while that is seen.
    fn follow_music(&self) {
        if self.playing.borrow().is_none() {
            // Else that is looked for with the other player.
            self.surround_early();
            self.follow_screen();
            self.follow_buttons();
            self.follow_overlay();
        }
        let over = self.take_music();
        // What has the screen now keeps it.
        let turn = self.playing.borrow().is_none().then(|| self.music.turn());
        match turn.flatten() {
            Some(Turn::Away) => {
                let track = self.music.track().unwrap_or_default();
                self.release(&track.title, None, Some(ContentKind::Music));
            }
            Some(Turn::Back) => {
                self.drop_overlay();
                self.restore();
            }
            None => {}
        }
        if let Some(over) = over {
            self.tell(&over.title, None, over.report);
        }
    }

    /// Takes in what the music did since the last time. Returns how its player ended, if it did.
    fn take_music(&self) -> Option<music::Over> {
        let update = self.music.update();
        if update.changed {
            self.session.set_now_playing(self.music.track());
        }
        for (path, on) in update.marked {
            self.session.mark(ContentKind::Music, &path, on);
        }
        for path in update.heard {
            self.session.add_heard(&path, now());
        }
        if update.began {
            let mut listening = self.listening.borrow_mut();
            if let Some(item) = &listening.0 {
                self.storage.store.begin_session(item.clone(), now());
            }
            listening.1 = true;
        }
        if update.over.is_some() {
            self.end_music();
        }
        update.over
    }

    /// Asks a player to end. What it opens from now on is not to be seen.
    fn end(&self, playing: &Playing) {
        if let Some(screen) = &self.screen {
            screen.say(compositor::ends());
        }
        playing.running.stop();
    }

    /// Ends all that is played, and takes in what it did until then. To be called when Hub ends.
    pub fn close(&self) {
        if self.has_overlay() {
            self.drop_overlay();
            self.set_aside(false);
            // Those who follow the programs hear it on threads of their own, which end with Hub.
            std::thread::sleep(overlay::LET_GO_WITHIN);
        }
        self.music_timer.stop();
        self.take_music();
        self.end_all();
        self.end_music();
        self.end_around();
    }

    /// Ends all that is played, and waits for that: Hub and what it opened end together (ADR-0104).
    fn end_all(&self) {
        let until = Instant::now() + ENDS_WITHIN;
        if let Some(mut playing) = self.playing.take() {
            tracing::info!(title = playing.title, "ending the player with Credenza");
            self.timer.stop();
            self.end(&playing);
            let mut lines = Vec::new();
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match playing.reports.recv_timeout(left) {
                    Ok(Report::Said(line)) => lines.push(line),
                    Ok(Report::Running { .. }) => {}
                    Ok(Report::Ended(_) | Report::Failed(_)) => break,
                    Err(error) => {
                        tracing::warn!(%error, "the player does not end");
                        break;
                    }
                }
            }
            self.follow_lines(&mut playing, &lines);
            self.end_session(&playing);
            self.finish_viewing();
        }
        if self.music.has_player() {
            self.music.stop();
            while self.take_music().is_none() && Instant::now() < until {
                std::thread::sleep(POLL_EVERY);
            }
        }
    }

    /// Stores that what is `playing` has ended.
    fn end_session(&self, playing: &Playing) {
        if let (Some(item), true) = (&playing.item, playing.runs)
            && item.kind != ContentKind::Photo
        {
            self.storage.store.end_session(item.id, now());
        }
    }

    /// Keeps how far videos were watched, once their player is gone. Returns whether that is known
    /// to be before the end of the last one.
    fn finish_viewing(&self) -> bool {
        let Some(viewed) = self.viewing.take() else {
            return false;
        };
        let mut is_finished = viewed.is_finished;
        for watched in viewed.viewing.finish() {
            is_finished = Some(watched.finished);
            if viewed.is_kept {
                self.keep(&watched);
            }
        }
        is_finished == Some(false)
    }

    /// Waits for what is reported of `playing`.
    fn follow(&self, playing: Playing) {
        if let Some(item) = &playing.item
            && playing.player == Some(ContentKind::Video)
        {
            let viewing = self.session.players().video.follow();
            self.viewing.replace(viewing.map(|viewing| Viewed {
                viewing,
                shown: item.id,
                reached: None,
                is_kept: item.kind == ContentKind::Video,
                is_finished: None,
            }));
        }
        self.playing.replace(Some(playing));
        let this = self.this.clone();
        let poll = move || {
            if let Some(handoff) = this.upgrade() {
                handoff.poll();
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, POLL_EVERY, poll);
    }

    /// Keeps how far videos were watched, and says which one is on the screen now. Returns whether
    /// there was anything new.
    fn follow_video(&self) -> bool {
        let mut viewed = self.viewing.borrow_mut();
        let Some(viewed) = &mut *viewed else {
            return false;
        };
        let news = viewed.viewing.take();
        viewed.is_finished = news.last().map(|it| it.finished).or(viewed.is_finished);
        if !viewed.is_kept {
            return false;
        }
        for watched in &news {
            let item = self.keep(watched);
            viewed.reached = Some(watched.reached());
            if item.id != viewed.shown {
                viewed.shown = item.id;
                self.session.set_playing(&item.title, Some(item.id));
            }
        }
        !news.is_empty()
    }

    fn keep(&self, watched: &Watched) -> KeptItem {
        self.session.set_watched(watched, now())
    }

    /// Ends the player that has the screen if the user asks for it on a gamepad (ADR-0080): it is
    /// asked to exit, and ended if it does not, as one that hangs cannot see to it itself.
    fn follow_buttons(&self) {
        // Asked only while a player has the devices, or it would be for the next one.
        let playing = self.playing.borrow();
        if playing.is_none() && !self.music.has_screen() {
            return;
        }
        if !self.input.take_left() {
            return;
        }
        if let Some(playing) = &*playing {
            tracing::info!(title = playing.title, "stopping the player from a gamepad");
            self.end(playing);
        } else {
            tracing::info!("stopping the music from a gamepad");
            self.music.stop();
        }
    }

    /// Takes in these `lines` that one of Hub's own programs said.
    fn follow_lines(&self, playing: &mut Playing, lines: &[String]) {
        match playing.player {
            Some(ContentKind::Comic) => self.follow_comic(playing, lines),
            Some(ContentKind::Photo) => self.follow_photo(playing, lines),
            _ => {}
        }
    }

    /// Has Hub be where the user is among the photos.
    fn follow_photo(&self, playing: &mut Playing, lines: &[String]) {
        for said in photo::said(lines.iter().map(|line| &**line)) {
            match said {
                photo::Said::Showing { .. } if playing.item.is_none() => {}
                photo::Said::Showing { path } => {
                    let item = self.session.follow_photo(&path);
                    if playing.shown != Some(item.id) {
                        playing.shown = Some(item.id);
                        self.session.set_playing(&item.title, Some(item.id));
                        playing.title = item.title;
                    }
                }
                photo::Said::Marked { path, on } => {
                    self.session.mark(ContentKind::Photo, &path, on);
                }
                photo::Said::Play { path, order } => {
                    playing.next = Some(Next::Clip { path, order });
                }
                // Without a desktop nobody turns the screen off.
                photo::Said::Slideshow { on } => {
                    let keeps = on && !own_screen::is_all_there_is();
                    playing.awake = keeps.then(|| Awake::keep(&playing.title));
                }
            }
        }
    }

    /// Keeps how far comics were read, as these `lines` of the comic-reader say, and says which
    /// one is on the screen now.
    fn follow_comic(&self, playing: &mut Playing, lines: &[String]) {
        for read in comic::read(lines.iter().map(|line| &**line)) {
            tracing::debug!(?read, "comic read");
            let item = self.session.set_read(&read);
            if playing.shown != Some(item.id) {
                playing.shown = Some(item.id);
                self.session.set_playing(&item.title, Some(item.id));
            }
        }
    }

    fn poll(&self) {
        let is_further = self.follow_video();
        self.follow_screen();
        self.follow_buttons();
        self.follow_overlay();
        let mut current = self.playing.borrow_mut();
        let Some(playing) = &mut *current else { return };
        if let Some(framed) = playing.framed.as_ref().filter(|_| is_further) {
            self.decorate(framed);
        }
        let mut lines = Vec::new();
        let report = loop {
            match playing.reports.try_recv() {
                Ok(Report::Said(line)) => lines.push(line),
                report => break report,
            }
        };
        self.follow_lines(playing, &lines);
        if goes_with_music(playing.player) {
            self.session.play_music_for(Some(ContentKind::Photo));
            self.session.sounds().update();
        }
        let report = match report {
            Err(TryRecvError::Empty) => return,
            Ok(Report::Running { .. }) => {
                tracing::info!("the player has the screen");
                if let (Some(item), false) = (&playing.item, playing.runs) {
                    // Which photos somebody looked at is for nobody to know.
                    if item.kind != ContentKind::Photo {
                        self.storage.store.begin_session(item.clone(), now());
                    }
                    // The other players say themselves how far it came.
                    let was_counted = std::mem::replace(&mut playing.is_counted, true);
                    if item.kind == ContentKind::Game && !was_counted {
                        self.session.count(item.clone(), now());
                    }
                    playing.runs = true;
                }
                return;
            }
            Ok(report) => report,
            Err(TryRecvError::Disconnected) => {
                tracing::error!("nobody follows the player any more");
                Report::Ended(Ended::Unknown)
            }
        };
        self.end_session(playing);
        playing.runs = false;
        let plan = playing.framed.take().and_then(|it| it.end(&report));
        // Without a desktop there is nothing else to be seen on.
        if let Some(plan) = plan.filter(|_| !own_screen::is_all_there_is()) {
            tracing::warn!(?report, "it could not be shown here, so the desktop has to");
            let (tell, reports) = reporter();
            let plan = own_screen::on_desktop(plan);
            playing.running = self.supervisor.start(&plan, tell);
            playing.reports = reports;
            return;
        }
        self.timer.stop();
        let (player, next) = (playing.player, playing.next.take());
        let is_whole = !self.finish_viewing() && !matches!(report, Report::Ended(Ended::Stopped));
        self.drop_overlay();
        let title = std::mem::take(&mut playing.title);
        let changes_files = playing.changes_files;
        *current = None;
        drop(current);
        self.restore();
        self.music.resume();
        if changes_files {
            self.frontend.scan_anew();
        }
        let is_broken = self.tell(&title, player, report);
        if let Some(next) = next {
            self.go_on(next, is_whole, is_broken);
        }
    }

    /// Has what is `next` take the screen. The one before `is_whole` unless the user left it, and may
    /// be broken.
    fn go_on(&self, next: Next, is_whole: bool, is_broken: bool) {
        match next {
            Next::Clip { path, order } if is_whole && !is_broken => {
                let (item, plan) = self.session.play_clip(&path);
                self.music.interrupt();
                let title = item.title.clone();
                let item = (Some(item), Some(ContentKind::Video));
                self.start(title, item, plan, Some(Frame::whole()));
                if let Some(playing) = &mut *self.playing.borrow_mut() {
                    playing.next = Some(Next::Photos { path, order });
                }
            }
            Next::Clip { .. } => {}
            Next::Photos { path, order } => {
                let order = order.filter(|_| is_whole);
                // They may be gone.
                if let Some((item, plan)) = self.session.look_again((&path, is_broken), order) {
                    let title = item.title.clone();
                    let item = (Some(item), Some(ContentKind::Photo));
                    self.start(title, item, plan, None);
                }
            }
        }
    }

    /// Says what went wrong with the player of the item called `title`, if anything did. Returns
    /// whether it did.
    fn tell(&self, title: &str, kind: Option<ContentKind>, report: Report) -> bool {
        let failure = match report {
            Report::Running { .. } | Report::Said(_) => None,
            Report::Ended(ended) => {
                tracing::info!(?ended, "the player is gone");
                Failure::of(ended, kind)
            }
            Report::Failed(error) => {
                tracing::error!(%error, "nothing was started");
                Some(Failure::NotStarted(error))
            }
        };
        if let Some(failure) = &failure {
            let notice = failure.message(title, &self.storage.texts().messages);
            self.session.fail(&notice);
        }
        failure.is_some()
    }

    /// Lets go of everything needed by the player, which is that of this type if it plays something.
    fn release(&self, title: &str, item: Option<ItemId>, player: Option<ContentKind>) {
        // Nobody is there: every button is to wake Hub, and nothing has to wait.
        let is_idle = item.is_none() && player == Some(ContentKind::Photo);
        // The overlay is for what is played.
        let has_overlay = player.is_some() && !is_idle;
        // A display may wait for the frames of these.
        let own_pace = matches!(player, Some(ContentKind::Game | ContentKind::Video));
        if let Some(screen) = &self.screen {
            self.surround();
            let key = has_overlay && self.storage.settings.borrow().overlay_key();
            screen.say(compositor::plays(key, own_pace));
        }
        self.session.set_playing(title, item);
        if !is_idle {
            self.frontend.pause_installs();
        }
        if own_pace {
            self.frontend.thumbnails().pause(true);
        }
        self.devices_timer.stop();
        // Showing an edited theme opens a window, which would be over that of the player.
        self.frontend.appearance().watch_edits(false);
        self.input.release(self.session.gamepads());
        self.combo.set(self.input.active());
        if !goes_with_music(player) {
            self.session.sounds().release();
        }
        tracing::info!(title, "input and sound released");
    }

    /// Takes it all back, and leaves the user where they were.
    fn restore(&self) {
        self.over.key.take();
        if let Some(screen) = &self.screen {
            screen.say(compositor::is_over());
            self.clear_around();
        }
        self.session.sounds().restore();
        self.input.connect(self.session.gamepads());
        self.combo.set(self.input.active());
        self.frontend.appearance().watch_edits(true);
        self.devices_timer.restart();
        self.frontend.resume_installs();
        self.frontend.thumbnails().pause(false);
        self.session.end_playing();
        tracing::info!("input and sound taken back");
    }
}

/// Whether the background music goes on while the player of this type has the screen: the viewer
/// of photos makes no sound.
fn goes_with_music(player: Option<ContentKind>) -> bool {
    player == Some(ContentKind::Photo)
}

/// The time, in seconds since the Unix epoch.
pub fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs().cast_signed())
}

/// What the user has to know about a player that is gone.
enum Failure {
    NotStarted(LaunchError),
    NoPicture,
    EndedBadly,
}

impl Failure {
    /// What is wrong with the player of this `kind` having `ended`, if anything is.
    fn of(ended: Ended, kind: Option<ContentKind>) -> Option<Self> {
        match ended {
            Ended::Exited(NO_PICTURE) if kind == Some(ContentKind::Video) => Some(Self::NoPicture),
            Ended::Exited(0) | Ended::Stopped | Ended::Unknown => None,
            Ended::Exited(_) | Ended::Crashed(_) => Some(Self::EndedBadly),
        }
    }

    /// The text for it, about the item called `title`.
    fn message(&self, title: &str, texts: &MessageTexts) -> String {
        match self {
            Self::NotStarted(LaunchError::NotFound(player)) => (texts.no_player)(&player.display()),
            Self::NotStarted(LaunchError::Spawn(error)) => (texts.not_started)(title, error),
            Self::NotStarted(LaunchError::Script) => (texts.script_failed)(title),
            Self::NoPicture => (texts.no_picture)(title),
            Self::EndedBadly => (texts.ended_badly)(title),
        }
    }
}

#[cfg(test)]
mod tests {
    use hub_core::Language;

    use super::*;

    #[test]
    fn only_what_went_wrong_is_told() {
        let texts = &Language::English.texts().messages;
        let about = |ended, kind| {
            let failure = Failure::of(ended, Some(kind));
            failure.map(|failure| failure.message("Zelda", texts))
        };
        let told = |ended| about(ended, ContentKind::Game);
        for fine in [Ended::Exited(0), Ended::Stopped, Ended::Unknown] {
            assert_eq!(told(fine), None);
        }
        for bad in [Ended::Exited(1), Ended::Crashed(11)] {
            assert!(told(bad).unwrap().contains("Zelda"));
        }
        let unseen = Ended::Exited(NO_PICTURE);
        assert_ne!(told(unseen), about(unseen, ContentKind::Video));
        let missing = Failure::NotStarted(LaunchError::NotFound("retroarch".into()));
        assert!(missing.message("Zelda", texts).starts_with("retroarch"));
    }
}
