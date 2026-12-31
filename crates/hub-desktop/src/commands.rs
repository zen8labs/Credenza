//! Doing what is asked of the running Hub on a command line (ADR-0069), over D-Bus or as it was
//! started.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use hub_core::ItemId;
use serde_json::json;

use crate::LOOK_EVERY;
use crate::app::Booting;
use crate::cli::{Command, name_of_tab, tab_named};
use crate::config::ConfigCommand;
use crate::frontend::Frontend;
use crate::remote::{Answer, Remote};
use crate::session::Session;

/// How long a player has to be there to say that it runs. One that is missing is gone by then.
const RUNS_AFTER: Duration = Duration::from_millis(500);
/// How long starting one can take, until it is said that it did not.
const STARTS_WITHIN: Duration = Duration::from_secs(1);
/// How long an answer has to be on its way before Hub ends.
const END_AFTER: Duration = Duration::from_millis(100);

/// Who wants to know what came of something.
enum Asker {
    Other(Answer),
    /// Whoever started this Hub with the command, and whether Hub is to end with it.
    Start {
        ends: bool,
    },
}

/// Something that takes a while.
enum Waiting {
    /// Playing the file, which was asked for at that time.
    Play {
        file: PathBuf,
        wait: bool,
        started: Option<Started>,
    },
    Scan,
}

/// A player that was started.
#[derive(Clone, Copy)]
struct Started {
    item: ItemId,
    at: Instant,
    /// How many had been before.
    before: u32,
}

/// Does what is asked for, one thing after the other as it comes.
pub struct Commands {
    session: Rc<Session>,
    frontend: Rc<Frontend>,
    remote: RefCell<Option<Remote>>,
    waiting: RefCell<Vec<(Waiting, Asker)>>,
    first: Cell<Option<Command>>,
    /// Why what Hub was started for did not work, once it is to end for that.
    failure: RefCell<Option<String>>,
    timer: slint::Timer,
}

impl Commands {
    /// Does `first`, and what `remote` hears, once Hub is no longer `booting`.
    pub fn new(
        (session, frontend): (Rc<Session>, Rc<Frontend>),
        remote: Option<Remote>,
        first: Option<Command>,
        booting: Booting,
    ) -> Rc<Self> {
        let commands = Rc::new(Self {
            session,
            frontend,
            remote: RefCell::new(remote),
            waiting: RefCell::default(),
            first: Cell::new(first),
            failure: RefCell::default(),
            timer: slint::Timer::default(),
        });
        let this = Rc::downgrade(&commands);
        let look = move || {
            if let Some(commands) = this.upgrade()
                && booting.borrow().is_none()
            {
                commands.look();
            }
        };
        let timer = &commands.timer;
        timer.start(slint::TimerMode::Repeated, LOOK_EVERY, look);
        commands
    }

    /// Lets everybody know who still waits that Hub ends. Returns why what it was started for did
    /// not work, if so.
    pub fn close(&self) -> Option<String> {
        self.timer.stop();
        self.waiting.take();
        if let Some(remote) = self.remote.take() {
            remote.close();
        }
        self.failure.take()
    }

    fn look(&self) {
        if let Some(first) = self.first.take() {
            let ends = matches!(first, Command::Play { wait: true, .. });
            self.begin(first, Asker::Start { ends });
        }
        let requests = self.remote.borrow().as_ref().map(Remote::take);
        for request in requests.into_iter().flatten() {
            self.begin(request.command, Asker::Other(request.answer));
        }
        let waiting = self.waiting.take();
        for (mut waiting, asker) in waiting {
            match self.follow(&mut waiting) {
                None => self.waiting.borrow_mut().push((waiting, asker)),
                Some(answer) => self.answer(asker, answer),
            }
        }
    }

    fn begin(&self, command: Command, asker: Asker) {
        let done = match command {
            // What is being played is not to be covered.
            Command::Show { token } => self.is_free().map(|()| {
                self.session.wake();
                self.frontend.appearance().bring_up(token);
                String::new()
            }),
            Command::Open { tab, token } => self.open(&tab).map(|()| {
                self.session.wake();
                self.frontend.appearance().bring_up(token);
                String::new()
            }),
            Command::Status { json } => Ok(self.status(json)),
            Command::Config(command) => self.configure(&command),
            Command::Quit => {
                slint::Timer::single_shot(END_AFTER, || {
                    let _ = slint::quit_event_loop();
                });
                Ok(String::new())
            }
            Command::Overlay => {
                self.session.ask_for_overlay();
                Ok(String::new())
            }
            Command::Scan => match self.frontend.scan() {
                Ok(()) => return self.wait(Waiting::Scan, asker),
                Err(error) => Err(error),
            },
            Command::Play { file, wait } => {
                let play = Waiting::Play {
                    file,
                    wait,
                    started: None,
                };
                return self.wait(play, asker);
            }
        };
        self.answer(asker, done);
    }

    fn wait(&self, waiting: Waiting, asker: Asker) {
        self.waiting.borrow_mut().push((waiting, asker));
    }

    fn answer(&self, asker: Asker, answer: Result<String, String>) {
        match asker {
            Asker::Other(other) => other.give(answer),
            Asker::Start { ends: true } => {
                self.failure.replace(answer.err());
                let _ = slint::quit_event_loop();
            }
            Asker::Start { ends: false } => {
                if let Err(error) = answer {
                    tracing::warn!(error, "cannot do what Credenza was started for");
                    self.session.set_notice(&error);
                }
            }
        }
    }

    fn configure(&self, command: &ConfigCommand) -> Result<String, String> {
        let done = self.frontend.configure(command);
        done.map_err(|error| format!("{error:#}"))
    }

    fn open(&self, tab: &str) -> Result<(), String> {
        self.is_free()?;
        let tab = tab_named(tab).filter(|tab| self.session.open_tab(*tab));
        tab.map(drop)
            .ok_or_else(|| "there is no such tab now".into())
    }

    /// Whether nothing has the screen that would be in the way.
    fn is_free(&self) -> Result<(), String> {
        match self.session.on_screen() {
            Some((_, title)) => Err(format!("{title} is being played")),
            None => Ok(()),
        }
    }

    /// What came of `waiting`, if anything has.
    fn follow(&self, waiting: &mut Waiting) -> Option<Result<String, String>> {
        let session = &self.session;
        let (file, wait, started) = match waiting {
            Waiting::Scan if self.frontend.scans().is_running() => return None,
            Waiting::Scan => return Some(Ok(String::new())),
            Waiting::Play {
                file,
                wait,
                started,
            } => (file, *wait, started),
        };
        let Some(begun) = *started else {
            if let Err(error) = self.is_free() {
                return Some(Err(error));
            }
            let Some(item) = self.find(file) else {
                // It may be new.
                let is_scanning = self.frontend.scans().is_running();
                let shown = file.display();
                let missing = || Err(format!("{shown} is not in the library"));
                return (!is_scanning).then(missing);
            };
            if session.is_idle() {
                session.wake();
                return None;
            }
            *started = Some(Started {
                item,
                at: Instant::now(),
                before: session.handoffs(),
            });
            session.play(item, false);
            return None;
        };
        if session.is_playing() {
            let runs = !wait && begun.at.elapsed() >= RUNS_AFTER;
            return runs.then(|| Ok(String::new()));
        }
        if session.handoffs() != begun.before {
            // It is over.
            return Some(session.failure().map_or(Ok(String::new()), Err));
        }
        if session.waits_for_bios(begun.item) {
            // Which can be found, and then it starts.
            return None;
        }
        let is_late = begun.at.elapsed() >= STARTS_WITHIN || session.failure().is_some();
        is_late.then(|| {
            let why = session.failure();
            Err(why.unwrap_or_else(|| "it was not started; Credenza says why".into()))
        })
    }

    /// The item with this file, which may be named by another way to it.
    fn find(&self, file: &Path) -> Option<ItemId> {
        self.session.item_at(file).or_else(|| {
            let real = file.canonicalize().ok()?;
            self.session.item_at(&real)
        })
    }

    fn status(&self, json: bool) -> String {
        let session = &self.session;
        let playing = session.on_screen();
        let music = session.now_playing();
        let is_scanning = self.frontend.scans().is_running();
        let tab = name_of_tab(session.tab());
        if json {
            let playing = playing.map(|(kind, title)| {
                let kind = kind.map(hub_display::theme::ui::slot);
                json!({ "kind": kind, "title": title })
            });
            let music = music.map(|music| {
                json!({ "title": music.title, "artist": music.artist, "paused": !music.plays })
            });
            let status = json!({
                "running": true,
                "version": env!("CARGO_PKG_VERSION"),
                "tab": tab,
                "playing": playing,
                "music": music,
                "scanning": is_scanning,
            });
            return format!("{status}\n");
        }
        let mut text = format!("Credenza is running, with the tab {tab}\n");
        if let Some((_, title)) = playing {
            text += &format!("Playing: {title}\n");
        }
        if let Some(music) = music {
            let by = match &*music.artist {
                "" => String::new(),
                artist => format!(" by {artist}"),
            };
            let paused = if music.plays { "" } else { " (paused)" };
            text += &format!("Music: {}{by}{paused}\n", music.title);
        }
        if is_scanning {
            text += "Looking for new content\n";
        }
        text
    }
}
