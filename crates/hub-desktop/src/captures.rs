//! Pictures and videos of the screen of Hub, of whatever is on it (ADR-0064, ADR-0091).
//!
//! What is asked for on a gamepad counts while a player has the screen, too. There is nothing to
//! see of it then, so it is heard whether it worked. The files are the user's own, in folders
//! named after what they show; nothing else is kept about them.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use hub_core::{Capture as Captured, ContentKind, Language, TimeStyle};
use hub_input::Capture;
use hub_players::compositor::Layer;
use hub_recorder::{Event, RecordError, Recorder, Video};
use hub_traits::Cue;

use crate::LOOK_EVERY;
use crate::gallery;
use crate::input::SharedInput;
use crate::own_screen;
use crate::session::Session;
use crate::storage::Storage;
use crate::system_sound;

/// The folder for these files, among the pictures and among the videos of the user.
pub const FOLDER: &str = "Credenza";
/// The folder in there for what shows Hub itself.
const OF_HUB: &str = "Credenza";
/// The folders for each type of content. Not in the language of the interface, which can change.
pub const KINDS: [&str; 5] = ["Games", "Video", "Music", "Comics", "Photos"];
/// The longest name a folder gets, in characters. File systems allow 255 bytes.
const LONGEST_NAME: usize = 60;
/// How long the sound that a video begins takes, which is not to be in it.
const BEGIN_AFTER: Duration = Duration::from_millis(300);

/// Where the files go.
#[derive(Clone, Debug)]
pub struct Folders {
    pub pictures: PathBuf,
    pub videos: PathBuf,
    /// Where a small picture of each video is kept, for its card. These are not the user's.
    pub covers: PathBuf,
}

/// How far a video is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Stage {
    #[default]
    None,
    /// It was asked for.
    Begins,
    Runs,
    /// It is being saved.
    Ends,
}

/// What takes the pictures and makes the videos.
pub struct Captures {
    session: Rc<Session>,
    storage: Rc<Storage>,
    input: SharedInput,
    /// `None` where nothing is to be written.
    folders: Option<Folders>,
    recorder: RefCell<Option<Recorder>>,
    events: Receiver<Event>,
    stage: Cell<Stage>,
    /// Whether the last notice was about this, and so is over once something works.
    noticed: Cell<bool>,
    /// The files there are, once they were looked for.
    listing: RefCell<Option<Receiver<Vec<Captured>>>>,
    /// How dates and times are written in them.
    style: Cell<(TimeStyle, Language)>,
    /// Whether a player had the screen just now.
    was_away: Cell<bool>,
    timer: slint::Timer,
    this: Weak<Self>,
}

impl Captures {
    /// Does what is asked for on `input` from now on, with files in `folders`.
    pub fn new(
        session: Rc<Session>,
        storage: Rc<Storage>,
        input: SharedInput,
        folders: Option<Folders>,
    ) -> Rc<Self> {
        let (sender, events) = channel();
        let recorder = folders.as_ref().map(|folders| {
            hub_recorder::recover(&folders.videos);
            Recorder::start(own_screen::socket(Layer::Hub), move |event| {
                // Nobody is left to tell once Hub has ended.
                let _ = sender.send(event);
            })
        });
        let captures = Rc::new_cyclic(|this: &Weak<Self>| Self {
            session,
            storage,
            input,
            folders,
            recorder: RefCell::new(recorder),
            events,
            stage: Cell::default(),
            noticed: Cell::default(),
            listing: RefCell::default(),
            style: Cell::default(),
            was_away: Cell::default(),
            timer: slint::Timer::default(),
            this: this.clone(),
        });
        captures.style.set(captures.style_set());
        captures.list();
        let this = captures.this.clone();
        captures
            .timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, move || {
                if let Some(captures) = this.upgrade() {
                    captures.look();
                }
            });
        captures
    }

    /// Ends a video, and waits until it is saved. To be called when Hub ends.
    pub fn close(&self) {
        self.timer.stop();
        self.recorder.take();
    }

    fn look(&self) {
        while let Some(capture) = self.input.take_capture() {
            self.begin(capture);
        }
        while let Ok(event) = self.events.try_recv() {
            self.follow(event);
        }
        let is_away = self.session.is_playing();
        if self.was_away.replace(is_away) && !is_away {
            // RetroArch takes pictures by itself, too.
            self.list();
        }
        let listed = self.listing.borrow().as_ref().map(Receiver::try_recv);
        if let Some(Ok(listed)) = listed {
            self.listing.replace(None);
            self.session.set_captures(listed);
        }
    }

    /// Shows them again if dates and times are to be written in another way now.
    pub fn follow_style(&self) {
        let style = self.style_set();
        if self.style.replace(style) != style {
            self.list();
        }
    }

    fn style_set(&self) -> (TimeStyle, Language) {
        let settings = self.storage.settings.borrow();
        (settings.time(), settings.language().unwrap_or_default())
    }

    /// Looks for the files there are now, and shows them. This can take a while on a slow disk.
    fn list(&self) {
        let Some(folders) = self.folders.clone() else {
            return;
        };
        let (sender, listed) = channel();
        // Whatever an earlier one still finds is outdated.
        self.listing.replace(Some(listed));
        let (style, language) = self.style.get();
        std::thread::spawn(move || {
            let _ = sender.send(gallery::list(&folders, style, language.texts()));
        });
    }

    /// Ends a video, as the picture has another size from now on.
    pub fn end_video(&self) {
        if self.stage.get() == Stage::Runs {
            self.begin(Capture::Video);
        }
    }

    /// Deletes the file at `path` for good.
    pub fn delete(&self, path: &Path) -> std::io::Result<()> {
        let Some(folders) = &self.folders else {
            return Ok(());
        };
        let deleted = gallery::delete(folders, path);
        self.list();
        deleted
    }

    fn begin(&self, capture: Capture) {
        let recorder = self.recorder.borrow();
        let (Some(recorder), Some(folders)) = (&*recorder, &self.folders) else {
            return;
        };
        match (capture, self.stage.get()) {
            (Capture::Video, Stage::Runs) => {
                self.stage.set(Stage::Ends);
                return recorder.stop();
            }
            (Capture::Video, Stage::Begins | Stage::Ends) => return,
            _ => {}
        }
        let shown = self.session.on_screen();
        match capture {
            Capture::Picture => {
                recorder.take_picture(new_file(&folders.pictures, shown.as_ref(), "png"));
            }
            Capture::Video => {
                self.stage.set(Stage::Begins);
                self.play(Cue::Recording);
                let output = system_sound::told(&self.storage);
                let to = new_file(&folders.videos, shown.as_ref(), "mkv");
                let video = Video {
                    cover: gallery::cover(folders, &to),
                    to,
                    speaker: output.and_then(|output| output.node),
                };
                let this = self.this.clone();
                slint::Timer::single_shot(BEGIN_AFTER, move || {
                    let Some(captures) = this.upgrade() else {
                        return;
                    };
                    if let Some(recorder) = &*captures.recorder.borrow() {
                        recorder.record(video);
                    }
                });
            }
        }
    }

    fn follow(&self, event: Event) {
        match event {
            Event::Taken(file) => {
                tracing::info!(file = %file.display(), "picture taken");
                self.worked();
                self.list();
                // It would be heard in the video.
                if self.stage.get() == Stage::None {
                    self.play(Cue::Picture);
                }
            }
            Event::NotTaken(error) => self.failed(&error),
            Event::Recording => {
                self.stage.set(Stage::Runs);
                self.session.set_recording(true);
                self.worked();
            }
            Event::Saved(file) => {
                tracing::info!(file = %file.display(), "video saved");
                self.ended();
                self.list();
                self.play(Cue::Saved);
            }
            Event::NotRecorded(error) => {
                self.ended();
                self.failed(&error);
            }
        }
    }

    fn ended(&self) {
        self.stage.set(Stage::None);
        self.session.set_recording(false);
    }

    /// Lets the user hear that nothing came of it, and says why, for when they are back.
    fn failed(&self, error: &RecordError) {
        if self.stage.get() == Stage::None {
            self.play(Cue::Back);
        }
        self.notice(error);
    }

    fn notice(&self, error: &RecordError) {
        tracing::warn!(%error, "nothing was captured");
        let texts = &self.storage.texts().messages;
        self.session.set_notice(&(texts.not_captured)(error));
        self.noticed.set(true);
    }

    /// What was wrong before is not any more.
    fn worked(&self) {
        if self.noticed.take() {
            self.session.set_notice("");
        }
    }

    /// Plays the sound for `cue`, even while a player has the speakers.
    fn play(&self, cue: Cue) {
        let sounds = self.session.sounds();
        let is_away = self.session.is_playing();
        if is_away {
            sounds.restore();
        }
        sounds.play(cue);
        if is_away {
            sounds.release();
        }
    }
}

/// The folder for what shows an item of this type that is called so, or Hub itself.
fn folder(shown: Option<&(Option<ContentKind>, String)>) -> PathBuf {
    let Some((kind, title)) = shown else {
        return OF_HUB.into();
    };
    let [games, video, music, comics, photos] = KINDS;
    let kind = kind.map_or("", |kind| match kind {
        ContentKind::Game => games,
        ContentKind::Video => video,
        ContentKind::Music => music,
        ContentKind::Comic => comics,
        ContentKind::Photo => photos,
    });
    Path::new(kind).join(name(title))
}

/// `title` as the name of a folder, on any system.
fn name(title: &str) -> String {
    let allowed = title.chars().map(|char| match char {
        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
        char if char.is_control() => ' ',
        char => char,
    });
    let allowed: String = allowed.collect();
    let words: Vec<_> = allowed.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(LONGEST_NAME).collect();
    // One that begins with a dot is hidden, and Windows allows none at the end.
    let name = short.trim_matches([' ', '.']);
    if name.is_empty() { OF_HUB } else { name }.into()
}

/// A file in `root` that is not there yet, named after what is `shown` and the time.
fn new_file(root: &Path, shown: Option<&(Option<ContentKind>, String)>, ending: &str) -> PathBuf {
    let folder = root.join(folder(shown));
    let time = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let names = (1..).map(|count| match count {
        1 => format!("{time}.{ending}"),
        _ => format!("{time} ({count}).{ending}"),
    });
    let mut files = names.map(|name| folder.join(name));
    let free = files.find(|file| !file.exists());
    free.unwrap_or_else(|| folder.join(format!("{time}.{ending}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_named_after_what_is_shown() {
        let of = |kind, title: &str| folder(Some(&(kind, title.into())));
        let game = Some(ContentKind::Game);
        assert_eq!(of(game, "Zelda: Oracle"), Path::new("Games/Zelda Oracle"));
        assert_eq!(of(None, "Dolphin"), Path::new("Dolphin"));
        assert_eq!(folder(None), Path::new("Credenza"));
        assert_eq!(of(game, "../../etc"), Path::new("Games/etc"));
        assert_eq!(of(game, " ./.. "), Path::new("Games/Credenza"));
        assert_eq!(of(game, "a\n/b..."), Path::new("Games/a b"));
        let long = name(&"đ".repeat(200));
        assert_eq!(long.chars().count(), LONGEST_NAME);
    }

    #[test]
    fn a_file_never_takes_the_place_of_another() {
        let root = std::env::temp_dir().join(format!("hub-captures-{}", std::process::id()));
        let first = new_file(&root, None, "png");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::write(&first, "").unwrap();
        let second = new_file(&root, None, "png");
        assert!(!second.exists() && second != first);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
