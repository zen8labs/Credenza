//! The players as they are on this machine: where each keeps its files, and the gamepads they
//! are told about. What to start is up to `hub-players`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use hub_core::{
    AppState, ContentKind, GamepadStyle, ItemDetails, ItemId, LibraryItem, Mode, Output,
    Players as Chosen, Scope, Status, Texts, VideoSettings,
};
use hub_players::comic::{self, ComicReader};
use hub_players::emulator::Emulators;
use hub_players::files;
use hub_players::graphics::{Card, draw_on};
use hub_players::mpv::{self, Begin, VideoPlayer};
use hub_players::music::{self, Listening, MusicPlayer, Track};
use hub_players::photo::{self, PhotoViewer};
use hub_players::retroarch::Install;
use hub_traits::LaunchPlan;

use crate::dirs::Dirs;
use crate::graphics;
use crate::input::SharedInput;
use crate::own_screen;
use crate::programs::own_program;

/// What plays each type of content.
pub struct Players {
    pub retroarch: Install,
    pub emulators: Emulators,
    pub video: VideoPlayer,
    pub music: MusicPlayer,
    pub comics: ComicReader,
    pub photos: PhotoViewer,
    /// What games can be drawn by.
    pub graphics_cards: Vec<Card>,
    /// The file with those it is to show.
    photo_list: PathBuf,
    /// Where what mpv lacks is.
    codecs: PathBuf,
    /// Knows the gamepads.
    input: SharedInput,
}

impl Players {
    /// Those with their files in `dirs`, for the gamepads of `input`.
    pub fn new(dirs: &Dirs, input: SharedInput) -> Self {
        let socket = dirs.mpv_socket.clone();
        // Its own go where those of Hub do.
        let screenshots = dirs.captures.as_ref().map_or_else(
            || dirs.games.join("screenshots"),
            |folders| folders.pictures.join("Games"),
        );
        let retroarch = Install::new(&dirs.retroarch, &dirs.games, &screenshots);
        Self {
            emulators: Emulators::new(&dirs.emulators, retroarch.bios_folder()),
            retroarch,
            video: VideoPlayer::new(dirs.mpv_script.clone(), dirs.mpv_about.clone(), socket),
            music: MusicPlayer::new(own_program(music::PROGRAM)),
            comics: ComicReader::new(own_program(comic::PROGRAM)),
            photos: PhotoViewer::new(own_program(photo::PROGRAM)),
            graphics_cards: graphics::cards(Path::new("/")),
            photo_list: dirs.photo_list.clone(),
            codecs: dirs.codecs.clone(),
            input,
        }
    }

    /// Has a game drawn by the card with the id `chosen`, if that is there.
    pub fn drawn_by(&self, chosen: Option<&String>, plan: LaunchPlan) -> LaunchPlan {
        let mut cards = self.graphics_cards.iter();
        match cards.find(|card| Some(&card.shown.id) == chosen) {
            Some(card) => draw_on(plan, card),
            None => plan,
        }
    }

    /// Where the buttons of gamepads are, as SDL writes it, for what plays `kind`. The user
    /// `assigned` some, each after the model.
    pub fn gamepad_mappings(
        &self,
        kind: ContentKind,
        assigned: Vec<(String, String)>,
    ) -> Vec<String> {
        match kind {
            ContentKind::Game | ContentKind::Video => {
                self.input.mappings_for_player(kind, assigned)
            }
            // The players of Hub's own know as much about gamepads as Hub.
            ContentKind::Music | ContentKind::Comic | ContentKind::Photo => {
                assigned.into_iter().map(|(_, mapping)| mapping).collect()
            }
        }
    }

    /// The largest dead zone that `style` has for a gamepad that is connected.
    pub fn dead_zone(&self, style: &GamepadStyle) -> u32 {
        self.input.dead_zone(style)
    }

    /// The names of the gamepads that are connected and can be used, in order.
    pub fn gamepad_names(&self) -> Vec<String> {
        self.input.names()
    }

    /// How to open the file-explorer, which offers `places` to begin at.
    pub fn explore(&self, places: Vec<PathBuf>, assigned: Vec<(String, String)>) -> LaunchPlan {
        // One of Hub's own, too.
        let mappings: Vec<_> = assigned.into_iter().map(|(_, mapping)| mapping).collect();
        files::launch_plan(&own_program(files::PROGRAM), places, &mappings)
    }

    /// How to read `comic` as is `chosen` for it. If `anew`, it does not go on where it was left.
    pub fn read(
        &self,
        (comic, anew): (&LibraryItem, bool),
        (state, chosen): (&AppState, &Chosen),
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        let settings = state.comic_settings(comic, chosen);
        // The reader may still remember a page of one that the user is through with, or says so.
        let reached = state.progress().of(comic.id);
        let anew = anew || reached.is_some_and(|reached| reached.status() != Status::Begun);
        self.comics
            .launch_plan((comic, anew), settings, gamepad_mappings)
    }

    /// How to show `photos` in this `way`, from the one at the place `start` on. The `broken` ones
    /// are videos that could not be played.
    pub fn look_at(
        &self,
        (photos, start): (Vec<&LibraryItem>, usize),
        broken: &HashSet<ItemId>,
        way: photo::Way,
        gamepad_mappings: &[String],
    ) -> LaunchPlan {
        let photos = photos.iter().map(|photo| photo::Shown {
            path: photo.source.clone(),
            favorite: photo.favorite,
            clip: photo
                .is_clip()
                .then(|| photo.metadata.cover.clone())
                .flatten(),
            broken: broken.contains(&photo.id),
        });
        let photos = (photos.collect(), start);
        self.photos
            .launch_plan(photos, way, &self.photo_list, gamepad_mappings)
    }

    /// How to play `track`, and those around it, as is `chosen` for each, on the device
    /// `output`.
    pub fn listen(
        &self,
        track: &LibraryItem,
        (state, chosen): (&AppState, &Chosen),
        output: Option<&Output>,
        gamepad_mappings: &[String],
    ) -> Listening {
        let (tracks, start) = state.tracks_around(track.id);
        let tracks = Self::tracks(tracks, (state, chosen));
        let mut listening = self.play(tracks, start, (chosen, output), gamepad_mappings);
        // That of the one it begins with goes for the others, too.
        listening.opening.decorated = state.track_mode(track, chosen) == Mode::Decorated;
        listening
    }

    /// The tracks that these `items` are for the music-player, as is `chosen` for each.
    pub fn tracks(items: Vec<&LibraryItem>, (state, chosen): (&AppState, &Chosen)) -> Vec<Track> {
        let items = items.into_iter();
        let tracks = items.map(|item| music::track(item, &state.track_settings(item, chosen)));
        tracks.collect()
    }

    /// How to play `tracks` from the one at the place `start` on, on the device `output`, as is
    /// `chosen` for all music.
    pub fn play(
        &self,
        tracks: Vec<Track>,
        start: usize,
        (chosen, output): (&Chosen, Option<&Output>),
        gamepad_mappings: &[String],
    ) -> Listening {
        let all = chosen.music(&Scope::Kind(ContentKind::Music));
        self.music
            .listening(tracks, start, (&all, output), gamepad_mappings)
    }

    /// How to play `video`, and the episodes around it, as is `chosen` for each. The controls
    /// are in the words of `texts`.
    pub fn watch(
        &self,
        (video, begin): (&LibraryItem, &Begin),
        (state, chosen): (&AppState, &Chosen),
        texts: &Texts,
        gamepad_mappings: Vec<String>,
    ) -> LaunchPlan {
        let (episodes, start) = state.episodes_around(video.id);
        let episodes = episodes.into_iter().map(|video| {
            let settings = state.video_settings(video, chosen);
            (video, settings, state.progress().of(video.id))
        });
        let all = chosen.videos(&Scope::Kind(ContentKind::Video));
        let plan =
            self.video
                .launch_plan(episodes, (start, begin), (&all, texts), gamepad_mappings);
        self.fitted(plan)
    }

    /// How to play the short video at `path`, called `title`, which is none of the library's
    /// videos: as is `chosen` for all of those.
    pub fn watch_short(
        &self,
        (title, path): (&str, &Path),
        chosen: &Chosen,
        texts: &Texts,
        gamepad_mappings: Vec<String>,
    ) -> LaunchPlan {
        let details = ItemDetails::Video {
            show: None,
            season: None,
            episode: None,
        };
        let video = LibraryItem::new(title, path, None, details);
        let all = VideoSettings {
            // It is short.
            resume: Some(false),
            ..chosen.videos(&Scope::Kind(ContentKind::Video))
        };
        let videos = std::iter::once((&video, VideoSettings::default(), None));
        self.fitted(self.video.launch_plan(
            videos,
            (0, &Begin::default()),
            (&all, texts),
            gamepad_mappings,
        ))
    }

    /// How mpv starts by its `plan` on this machine: with what it lacks, and where no graphics card
    /// draws, without that.
    fn fitted(&self, plan: LaunchPlan) -> LaunchPlan {
        let plan = mpv::with_codec(plan, &self.codecs);
        match own_screen::is_by_processor() {
            true => mpv::may_draw_by_processor(plan),
            false => plan,
        }
    }
}
