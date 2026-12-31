//! What Hub plays: a sound for what an input did, and music for what is showing.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use hub_audio::{Audio, Speaker};
use hub_core::{ContentKind, Soundtrack, Volumes};
use hub_traits::Cue;

/// Everything that can be heard, on the thread of the event loop.
pub struct Sounds {
    audio: RefCell<Audio>,
    /// Gets ready to play.
    open: fn() -> Audio,
    volumes: Cell<Volumes>,
    /// What to play on, unless that is the default device.
    speaker: RefCell<Option<Speaker>>,
    /// The music the user chose.
    music: RefCell<Soundtrack>,
    is_released: Cell<bool>,
}

impl Sounds {
    /// Plays through what `open` returns.
    pub fn new(open: fn() -> Audio) -> Self {
        Self {
            audio: RefCell::new(open()),
            open,
            volumes: Cell::default(),
            speaker: RefCell::default(),
            music: RefCell::default(),
            is_released: Cell::default(),
        }
    }

    /// Plays everything as loud as `volumes` says.
    pub fn set_volumes(&self, volumes: Volumes) {
        self.volumes.set(volumes);
        let mut audio = self.audio.borrow_mut();
        audio.set_volumes(volumes.sounds, volumes.music);
    }

    /// Plays on `speaker`, or on the default device.
    pub fn set_speaker(&self, speaker: Option<Speaker>) {
        self.speaker.replace(speaker.clone());
        self.audio.borrow_mut().set_speaker(speaker);
    }

    /// Lets go of sound devices, once the sound that is playing is over. Nothing is heard
    /// until [`restore`](Self::restore).
    pub fn release(&self) {
        self.audio.replace(Audio::silent()).close();
        self.is_released.set(true);
    }

    pub fn is_released(&self) -> bool {
        self.is_released.get()
    }

    /// Plays again, after a [`release`](Self::release).
    pub fn restore(&self) {
        if !self.is_released.take() {
            return;
        }
        self.audio.replace((self.open)());
        self.set_volumes(self.volumes.get());
        let speaker = self.speaker.borrow().clone();
        self.audio.borrow_mut().set_speaker(speaker);
    }

    /// Goes by `music` in the choice of background music.
    pub fn set_music(&self, music: Soundtrack) {
        self.music.replace(music);
    }

    /// Plays the sound for `cue`.
    pub fn play(&self, cue: Cue) {
        self.audio.borrow_mut().play(cue, Instant::now());
    }

    /// Plays the music for the tab of a content type, or for another tab, or none at all if
    /// there `is_other` music. Does nothing if that is playing.
    pub fn play_music(&self, tab: Option<ContentKind>, is_other: bool) {
        let music = self.music.borrow();
        let source = music.on(tab, None).filter(|_| !is_other);
        self.audio.borrow_mut().set_music(source, Instant::now());
    }

    /// Goes on with what is playing. To be called many times a second.
    pub fn update(&self) {
        self.audio.borrow_mut().update(Instant::now());
    }
}
