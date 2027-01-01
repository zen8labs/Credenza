//! The rows that set up players.

use crate::emulator::RETROARCH;
use crate::filter::Filter;
use crate::hardware::GraphicsCard;
use crate::library::ContentKind;
use crate::player::{
    Aspect, ComicSettings, Core, FAST_FORWARD, GameSettings, Graphics, Installed, LANGUAGES,
    MOST_RUN_AHEAD, Mode, MusicSettings, PageBackground, PageFit, Picture, ReadingDirection,
    ReplayGain, SAMPLES, SCALES, Scope, Shader, VIDEO_TRACKS, VideoSettings, VideoShape,
    subtitle_delays, subtitle_sizes, track_volumes,
};
use crate::query::Group;
use crate::system::System;

use super::{Action, Browse, Page, Row, SettingsPages, SettingsRequest, Spoken};

/// A setting among those of a player.
type Field<S, T> = fn(&mut S) -> &mut Option<T>;

/// What the settings are for on the page of each type.
static ALL_GAMES: [Scope; 1] = [Scope::Kind(ContentKind::Game)];
static ALL_COMICS: [Scope; 1] = [Scope::Kind(ContentKind::Comic)];
static ALL_MUSIC: [Scope; 1] = [Scope::Kind(ContentKind::Music)];
static ALL_VIDEOS: [Scope; 1] = [Scope::Kind(ContentKind::Video)];

/// What a row changes: the settings made here and those that count, and what asks for others.
struct Changes<'a, S> {
    own: S,
    counts: S,
    request: &'a dyn Fn(S) -> SettingsRequest,
}

impl SettingsPages {
    /// What the settings for games on the open page are for, and what else counts for that;
    /// the closest first.
    pub(super) fn scopes(&self) -> &[Scope] {
        let subject = self.subject.as_ref();
        subject.map_or(&ALL_GAMES, |subject| &subject.scopes)
    }

    /// The settings in the menu of an item, or of several.
    pub(super) fn player_rows(&self) -> Vec<Row> {
        match self.subject.as_ref().and_then(|subject| subject.kind) {
            Some(ContentKind::Comic) => self.comic_rows(),
            Some(ContentKind::Music) => self.track_rows(),
            Some(ContentKind::Video) => self.video_rows(),
            _ => self.game_rows(),
        }
    }

    /// The settings for the comic-reader.
    pub(super) fn comic_rows(&self) -> Vec<Row> {
        let names = &self.texts().reader;
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_COMICS[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let players = &self.preferences.players;
        let set = Changes {
            own: players.comics(&scopes[0]),
            counts: players.comics_in(scopes),
            request: &|settings| {
                let scopes = std::iter::once(&scopes[0]).chain(twins);
                SettingsRequest::Comic(scopes.cloned().collect(), settings)
            },
        };
        let switch = |label, field: Field<ComicSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional(label, &[true, false], &set, field, name)
        };
        vec![
            self.optional(
                names.direction,
                &ReadingDirection::ALL,
                &set,
                |settings| &mut settings.direction,
                |direction| (names.way)(direction).into(),
            ),
            switch(names.two_pages, |settings| &mut settings.two_pages),
            switch(names.cover_alone, |settings| &mut settings.cover_alone),
            self.optional(
                names.fit,
                &PageFit::ALL,
                &set,
                |settings| &mut settings.fit,
                |fit| (names.size)(fit).into(),
            ),
            switch(names.split_wide, |settings| &mut settings.split_wide),
            switch(names.crop, |settings| &mut settings.crop),
            self.optional(
                names.background,
                &PageBackground::ALL,
                &set,
                |settings| &mut settings.background,
                |background| (names.color)(background).into(),
            ),
            self.mode_of(&set, |settings| &mut settings.mode),
        ]
    }

    /// The settings for the music-player.
    pub(super) fn track_rows(&self) -> Vec<Row> {
        let names = &self.texts().listening;
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_MUSIC[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let players = &self.preferences.players;
        let set = Changes {
            own: players.music(&scopes[0]),
            counts: players.music_in(scopes),
            request: &|settings| {
                let scopes = std::iter::once(&scopes[0]).chain(twins);
                SettingsRequest::Listening(scopes.cloned().collect(), settings)
            },
        };
        let switch = |label, field: Field<MusicSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional(label, &[true, false], &set, field, name)
        };
        let mut rows = vec![
            self.optional(
                names.replay_gain,
                &ReplayGain::ALL,
                &set,
                |settings| &mut settings.replay_gain,
                |gain| (names.gain)(gain).into(),
            ),
            switch(names.gapless, |settings| &mut settings.gapless),
        ];
        if let Scope::Item(_) = scopes[0] {
            rows.extend([
                self.optional_number(
                    names.volume,
                    (&track_volumes(), 100),
                    &set,
                    |settings| &mut settings.volume,
                    |percent| format!("{percent}%"),
                ),
                switch(names.unshuffled, |settings| &mut settings.unshuffled),
                switch(names.resume, |settings| &mut settings.resume),
            ]);
        }
        rows.push(self.mode_of(&set, |settings| &mut settings.mode));
        rows
    }

    /// What the settings for videos on the open page are for, and what else counts for that,
    /// the closest first; and what asks for others.
    fn videos(&self) -> (&[Scope], impl Fn(VideoSettings) -> SettingsRequest) {
        let subject = self.subject.as_ref();
        let scopes = subject.map_or(&ALL_VIDEOS[..], |subject| &subject.scopes);
        let twins = subject.map_or(&[][..], |subject| &subject.twins);
        let request = move |settings| {
            let scopes = std::iter::once(&scopes[0]).chain(twins);
            SettingsRequest::Watching(scopes.cloned().collect(), settings)
        };
        (scopes, request)
    }

    /// The settings for mpv.
    pub(super) fn video_rows(&self) -> Vec<Row> {
        let names = &self.texts().watching;
        let (scopes, request) = self.videos();
        let players = &self.preferences.players;
        let set = Changes {
            own: players.videos(&scopes[0]),
            counts: players.videos_in(scopes),
            request: &request,
        };
        let language = |label, of, get: fn(&VideoSettings) -> &Option<String>| {
            let name =
                |set: &VideoSettings| get(set).as_deref().map(names.language).map(Into::into);
            let value = self.own_or_counting(name(&set.own), name(&set.counts));
            Row::new(label, Action::Open(Page::Languages(of))).value(value)
        };
        let switch = |label, field: Field<VideoSettings, bool>| {
            let name = |on| self.on_off(on);
            self.optional(label, &[true, false], &set, field, name)
        };
        let mut rows = vec![
            language(names.audio_language, Spoken::Audio, |set| {
                &set.audio_language
            }),
            language(names.subtitle_language, Spoken::Subtitles, |set| {
                &set.subtitle_language
            }),
            switch(names.subtitles, |settings| &mut settings.subtitles),
            self.optional_number(
                names.subtitle_size,
                (&subtitle_sizes(), 100),
                &set,
                |settings| &mut settings.subtitle_size,
                |percent| format!("{percent}%"),
            ),
            self.optional(
                names.shape,
                &VideoShape::ALL,
                &set,
                |settings| &mut settings.shape,
                |shape| (names.shapes)(shape).into(),
            ),
            switch(names.fill, |settings| &mut settings.fill),
            switch(names.deinterlace, |settings| &mut settings.deinterlace),
            switch(names.resume, |settings| &mut settings.resume),
        ];
        let track = |label, field: Field<VideoSettings, u8>| {
            let name = |track: u8| track.to_string();
            self.optional(label, &VIDEO_TRACKS, &set, field, name)
        };
        let delay = |label, field: Field<VideoSettings, i32>| {
            self.optional_number(label, (&subtitle_delays(), 0), &set, field, names.delay)
        };
        match scopes[0] {
            Scope::Kind(_) => rows.extend([
                switch(names.hardware_decoding, |settings| {
                    &mut settings.hardware_decoding
                }),
                switch(names.passthrough, |settings| &mut settings.passthrough),
            ]),
            Scope::Item(_) => rows.extend([
                track(names.video_track, |settings| &mut settings.video_track),
                track(names.audio_track, |settings| &mut settings.audio_track),
                track(names.subtitle_track, |settings| {
                    &mut settings.subtitle_track
                }),
                delay(names.audio_delay, |settings| &mut settings.audio_delay),
                delay(names.subtitle_delay, |settings| {
                    &mut settings.subtitle_delay
                }),
            ]),
            Scope::Group(_) => {}
        }
        rows.push(self.mode_of(&set, |settings| &mut settings.mode));
        if self.preferences.decorates {
            let names = &self.texts().player;
            rows.push(self.optional(
                names.filter,
                &Filter::PLAIN,
                &set,
                |settings| &mut settings.filter,
                |filter| (names.filter_name)(filter).into(),
            ));
        }
        rows
    }

    /// The languages to choose from for what is in one, by name.
    pub(super) fn language_rows(&self, of: Spoken) -> Vec<Row> {
        let texts = self.texts();
        let (scopes, request) = self.videos();
        let own = self.preferences.players.videos(&scopes[0]);
        let choice = |label: &str, language: Option<&str>| {
            let mut settings = own.clone();
            let field = match of {
                Spoken::Audio => &mut settings.audio_language,
                Spoken::Subtitles => &mut settings.subtitle_language,
            };
            let in_use = field.as_deref() == language;
            *field = language.map(Into::into);
            Row::new(label, Action::Finish(request(settings))).chosen(in_use)
        };
        let named = LANGUAGES.map(|code| ((texts.watching.language)(code), code));
        let mut named = named.to_vec();
        named.sort_unstable();
        let languages = named
            .into_iter()
            .map(|(name, code)| choice(name, Some(code)));
        std::iter::once(choice(texts.settings.not_set, None))
            .chain(languages)
            .collect()
    }

    pub(super) fn on_off(&self, on: bool) -> String {
        let texts = &self.texts().settings;
        if on { texts.on } else { texts.off }.into()
    }

    /// The settings for RetroArch, which are the first rows of their page.
    pub(super) fn game_rows(&self) -> Vec<Row> {
        let texts = self.texts();
        let names = &texts.player;
        let scopes = self.scopes();
        let own = self.preferences.players.games(&scopes[0]);
        let is_there = |chosen: &Installed| !self.preferences.gone.contains(chosen);
        let (counts, _) = self.preferences.players.games_in(scopes, is_there);

        let mut rows = Vec::new();
        // For all games, there may be some for any core.
        let mut graphics = Graphics {
            most_scale: u8::MAX,
            antialiasing: true,
            ..Graphics::PLAIN
        };
        if !matches!(scopes[0], Scope::Kind(_)) {
            if !self.preferences.emulators.is_empty() {
                let name = |id: &String| self.emulator_name(id);
                let usual = || self.usual_core().map(|_| self.emulator_name(RETROARCH));
                let counts = counts.emulator.as_ref().map(name).or_else(usual);
                let value = self.own_or_counting(own.emulator.as_ref().map(name), counts);
                rows.push(Row::new(names.emulator, Action::Open(Page::PlayedBy)).value(value));
            }
            let system = self.console().and_then(System::from_label);
            let controls = texts.settings.controls;
            let with_buttons = system.filter(|system| system.has_buttons());
            rows.extend(with_buttons.map(|system| self.controls_row(controls, system)));
            if self.is_for_pc() {
                let set = Changes {
                    own,
                    counts,
                    request: &|settings| self.request(settings),
                };
                rows.extend(self.mode_row(&set));
                rows.extend(self.filter_row(&set));
                rows.extend(self.card_row(&set));
                // What is left is for emulators.
                return rows;
            }
            let on_console = |graphics: Graphics| system.map_or(graphics, |on| graphics.on(on));
            if let Some(other) = counts.emulator.clone().filter(|id| id != RETROARCH) {
                // The rest is for RetroArch.
                let graphics = on_console(self.graphics_of(&other));
                let set = Changes {
                    own,
                    counts,
                    request: &|settings| self.request(settings),
                };
                rows.extend(self.mode_row(&set));
                rows.extend(self.filter_row(&set));
                rows.extend(self.card_row(&set));
                self.add_picture_rows(&mut rows, &set, graphics);
                return rows;
            }
            let mut cores = self.preferences.cores.iter();
            let core = match &counts.core {
                Some(id) => cores.find(|core| core.id == *id),
                None => self.usual_core(),
            };
            graphics = on_console(core.map_or(Graphics::PLAIN, |core| core.graphics));
            let name = |id: &String| {
                let name = self.core_name(id);
                if is_there(&Installed::Core(id.clone())) {
                    name
                } else {
                    (names.not_installed)(&name)
                }
            };
            let counts = counts.core.as_ref().map(name);
            // Without any, it is the one Hub would choose.
            let counts = counts.or_else(|| self.usual_core().map(|core| core.name.clone()));
            let value = self.own_or_counting(own.core.as_ref().map(name), counts);
            rows.push(Row::new(names.core, Action::Open(Page::Cores)).value(value));
        }
        let aspect = |aspect| (names.aspect)(aspect).to_string();
        let set = Changes {
            own,
            counts,
            request: &|settings| self.request(settings),
        };
        if !matches!(scopes[0], Scope::Kind(_)) {
            rows.extend(self.mode_row(&set));
            rows.push(self.browsed_filter());
            rows.extend(self.card_row(&set));
        }
        rows.push(self.optional(
            names.aspect_ratio,
            &Aspect::ALL,
            &set,
            |settings| &mut settings.aspect,
            aspect,
        ));
        let switch = |rows: &mut Vec<Row>, label, field: Field<GameSettings, bool>| {
            let name = |on| self.on_off(on);
            let row = self.optional(label, &[true, false], &set, field, name);
            rows.push(row);
        };
        switch(&mut rows, names.integer_scale, |settings| {
            &mut settings.integer_scale
        });
        switch(&mut rows, names.smooth, |settings| &mut settings.smooth);
        self.add_picture_rows(&mut rows, &set, graphics);
        switch(&mut rows, names.resume, |settings| &mut settings.resume);
        switch(&mut rows, names.rewind, |settings| &mut settings.rewind);
        rows.push(self.optional(
            names.fast_forward,
            &FAST_FORWARD,
            &set,
            |settings| &mut settings.fast_forward,
            names.times,
        ));
        let frames: Vec<u8> = (0..=MOST_RUN_AHEAD).collect();
        rows.push(self.optional(
            names.run_ahead,
            &frames,
            &set,
            |settings| &mut settings.run_ahead,
            |frames| (names.frames)(frames),
        ));
        rows
    }

    /// The row for how much of the screen all games have, whatever plays them.
    pub(super) fn mode_for_all(&self) -> Option<Row> {
        self.mode_row(&self.changes_for_all())
    }

    /// The same for the graphics card that draws them.
    pub(super) fn card_for_all(&self) -> Option<Row> {
        self.card_row(&self.changes_for_all())
    }

    fn changes_for_all(&self) -> Changes<'_, GameSettings> {
        let own = self.preferences.players.games(&ALL_GAMES[0]);
        Changes {
            counts: own.clone(),
            own,
            request: &|settings| SettingsRequest::Game(ALL_GAMES[0].clone(), settings),
        }
    }

    /// The same for photos.
    pub(super) fn photo_mode(&self) -> Option<Row> {
        let own = self.preferences.players.photo_mode;
        let set = Changes {
            own,
            counts: own,
            request: &SettingsRequest::PhotoMode,
        };
        let row = || self.mode_of(&set, |mode| mode);
        self.preferences.decorates.then(row)
    }

    /// The row for how much of the screen a game has, if that can be chosen.
    fn mode_row(&self, set: &Changes<'_, GameSettings>) -> Option<Row> {
        let row = || self.mode_of(set, |settings| &mut settings.mode);
        self.preferences.decorates.then(row)
    }

    /// The row for how much of the screen something has, in this `field`.
    fn mode_of<S: Clone>(&self, set: &Changes<'_, S>, field: Field<S, Mode>) -> Row {
        let names = &self.texts().player;
        let mut counts = set.counts.clone();
        // Hub decides it where nobody else does.
        field(&mut counts).get_or_insert_default();
        let set = Changes {
            own: set.own.clone(),
            counts,
            request: set.request,
        };
        self.optional(names.mode, &Mode::ALL, &set, field, |mode| {
            (names.mode_name)(mode).into()
        })
    }

    /// The row for the filter of what RetroArch plays, or may play: it has some of its own, in files.
    pub(super) fn browsed_filter(&self) -> Row {
        let names = &self.texts().player;
        let scopes = self.scopes();
        let is_there = |chosen: &Installed| !self.preferences.gone.contains(chosen);
        let (counts, _) = self.preferences.players.games_in(scopes, is_there);
        let own = self.preferences.players.games(&scopes[0]);
        let name = |shader: &Shader| match shader {
            Shader::Filter(filter) => (names.filter_name)(*filter).into(),
            Shader::Preset(path) => {
                let name = path.file_stem().unwrap_or(path.as_os_str());
                if is_there(&Installed::Shader(path.clone())) {
                    name.to_string_lossy().into()
                } else {
                    (names.not_installed)(&name.to_string_lossy())
                }
            }
        };
        let value = self.own_or_counting(
            own.shader.as_ref().map(name),
            counts.shader.as_ref().map(name),
        );
        Row::new(names.filter, Action::Browse(Browse::Shader)).value(value)
    }

    /// The same for what something else plays. One of RetroArch does nothing there.
    fn filter_row(&self, set: &Changes<'_, GameSettings>) -> Option<Row> {
        let names = &self.texts().player;
        let not_set = self.texts().settings.not_set;
        let of = |settings: &GameSettings| match &settings.shader {
            Some(Shader::Filter(filter)) => Some(*filter),
            Some(Shader::Preset(_)) | None => None,
        };
        let name = |filter: Filter| String::from((names.filter_name)(filter));
        let choices = self.filters().iter().copied().map(Some);
        let choices: Vec<_> = std::iter::once(None).chain(choices).collect();
        let value = self.own_or_counting(of(&set.own).map(name), of(&set.counts).map(name));
        let row = || {
            let row = self.choice(
                names.filter,
                &choices,
                of(&set.own),
                |filter| filter.map_or(not_set.into(), name),
                |filter| {
                    (set.request)(GameSettings {
                        shader: filter.map(Shader::Filter),
                        ..set.own.clone()
                    })
                },
            );
            row.value(value)
        };
        self.preferences.decorates.then(row)
    }

    /// The row for the graphics card, if there are several.
    fn card_row(&self, set: &Changes<'_, GameSettings>) -> Option<Row> {
        let not_set = self.texts().settings.not_set;
        let cards = &self.preferences.graphics_cards;
        let of = |settings: &GameSettings| {
            let id = settings.card.as_ref()?;
            cards.iter().find(|card| card.id == *id)
        };
        let name = |card: &GraphicsCard| card.name.clone();
        let value = self.own_or_counting(of(&set.own).map(name), of(&set.counts).map(name));
        let choices: Vec<_> = std::iter::once(None)
            .chain(cards.iter().map(Some))
            .collect();
        let row = || {
            let row = self.choice(
                self.texts().player.graphics_card,
                &choices,
                of(&set.own),
                |card| card.map_or(not_set.into(), name),
                |card| {
                    (set.request)(GameSettings {
                        card: card.map(|card| card.id.clone()),
                        ..set.own.clone()
                    })
                },
            );
            row.value(value)
        };
        (cards.len() > 1).then(row)
    }

    /// The filters of Hub there are for the games that the open page is for.
    fn filters(&self) -> &'static [Filter] {
        if self.is_for_pc() {
            return Filter::of(Some(System::Pc));
        }
        Filter::of(self.console().and_then(System::from_label))
    }

    /// How the emulator with this id can draw 3D. That is known of those Hub installed.
    fn graphics_of(&self, id: &str) -> Graphics {
        let is_ours = self.emulator(id).is_some_and(|own| own.version.is_some());
        let mut offers = self.preferences.offers.iter();
        let offer = offers.find(|offer| is_ours && offer.id == id);
        offer.map_or(Graphics::PLAIN, |offer| offer.graphics)
    }

    /// Adds a row for each way of drawing 3D that what plays can do.
    fn add_picture_rows(
        &self,
        rows: &mut Vec<Row>,
        set: &Changes<'_, GameSettings>,
        graphics: Graphics,
    ) {
        let names = &self.texts().player;
        let usual = Picture::default();
        let counts = &set.counts;
        let set = &Changes {
            own: set.own.clone(),
            // Without any, it is as on the console.
            counts: GameSettings {
                scale: counts.scale.or(Some(usual.scale)),
                antialiasing: counts.antialiasing.or(Some(usual.samples)),
                widescreen: counts.widescreen.or(Some(usual.wide)),
                ..counts.clone()
            },
            request: set.request,
        };
        let scales = SCALES.iter().copied();
        let scales: Vec<_> = scales
            .take_while(|all| *all <= graphics.most_scale)
            .collect();
        if scales.len() > 1 {
            rows.push(self.optional(
                names.scale,
                &scales,
                set,
                |settings| &mut settings.scale,
                |scale| (names.times)(scale.min(graphics.most_scale)),
            ));
        }
        if graphics.antialiasing {
            rows.push(self.optional(
                names.antialiasing,
                &SAMPLES,
                set,
                |settings| &mut settings.antialiasing,
                |samples| match samples {
                    0 => self.on_off(false),
                    _ => (names.times)(samples),
                },
            ));
        }
        if graphics.widescreen {
            rows.push(self.optional(
                names.widescreen,
                &[true, false],
                set,
                |settings| &mut settings.widescreen,
                |on| self.on_off(on),
            ));
        }
    }

    /// A row to choose one of `all` with, or that none is set.
    fn optional<S: Clone, T: Copy + PartialEq>(
        &self,
        label: &str,
        all: &[T],
        set: &Changes<'_, S>,
        field: Field<S, T>,
        name: impl Fn(T) -> String,
    ) -> Row {
        let all = all.iter().copied().map(Some);
        let choices: Vec<_> = std::iter::once(None).chain(all).collect();
        self.optional_among(label, &choices, set, field, name)
    }

    /// The same where `all` are numbers from the least to the most. Not being set is in the place
    /// of the `usual` one, so that a little more and a little less are next to it.
    fn optional_number<S: Clone, T: Copy + PartialEq>(
        &self,
        label: &str,
        (all, usual): (&[T], T),
        set: &Changes<'_, S>,
        field: Field<S, T>,
        name: impl Fn(T) -> String,
    ) -> Row {
        let choices = all.iter().map(|&value| (value != usual).then_some(value));
        self.optional_among(label, &choices.collect::<Vec<_>>(), set, field, name)
    }

    fn optional_among<S: Clone, T: Copy + PartialEq>(
        &self,
        label: &str,
        choices: &[Option<T>],
        set: &Changes<'_, S>,
        field: Field<S, T>,
        name: impl Fn(T) -> String,
    ) -> Row {
        let get = |settings: &S| *field(&mut settings.clone());
        let value = self.own_or_counting(get(&set.own).map(&name), get(&set.counts).map(&name));
        let not_set = self.texts().settings.not_set;
        self.choice(
            label,
            choices,
            get(&set.own),
            |value| value.map_or(not_set.into(), &name),
            |value| {
                let mut settings = set.own.clone();
                *field(&mut settings) = value;
                (set.request)(settings)
            },
        )
        .value(value)
    }

    /// What a row shows: what is set here, or that nothing is and what counts then.
    fn own_or_counting(&self, own: Option<String>, counts: Option<String>) -> String {
        let not_set = self.texts().settings.not_set;
        match (own, counts) {
            (Some(own), _) => own,
            (None, Some(counts)) => format!("{not_set} · {counts}"),
            (None, None) => not_set.into(),
        }
    }

    pub(super) fn request(&self, settings: GameSettings) -> SettingsRequest {
        SettingsRequest::Game(self.scopes()[0].clone(), settings)
    }

    /// The console the settings are for, if they are not for all.
    fn console(&self) -> Option<&str> {
        self.scopes().iter().find_map(|scope| match scope {
            Scope::Group(Group::System(name)) => Some(name.as_str()),
            _ => None,
        })
    }

    /// Whether the menu is for games that are programs themselves.
    pub(super) fn is_for_pc(&self) -> bool {
        self.console() == Some(System::Pc.label())
    }

    fn core_name(&self, id: &str) -> String {
        let mut cores = self.preferences.cores.iter();
        let core = cores.find(|core| core.id == id);
        core.map_or(id, |core| &core.name).into()
    }

    /// The installed core that Hub uses for the console where none is chosen.
    fn usual_core(&self) -> Option<&Core> {
        let console = self.console()?;
        let mut cores = self.preferences.cores.iter();
        cores.find(|core| core.usual_for.iter().any(|name| name == console))
    }

    /// The cores to choose from: those for the console, or all if none is known to be.
    pub(super) fn core_rows(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let own = self.preferences.players.games(&self.scopes()[0]);
        let choice = |label: &str, core: Option<&String>| {
            let in_use = own.core.as_ref() == core;
            let request = self.request(GameSettings {
                core: core.cloned(),
                ..own.clone()
            });
            Row::new(label, Action::Finish(request)).chosen(in_use)
        };
        let console = self.console().unwrap_or_default();
        let cores = &self.preferences.cores;
        let plays = |core: &&Core| core.systems.iter().any(|name| name == console);
        let mut fitting: Vec<_> = cores.iter().filter(plays).collect();
        if fitting.is_empty() {
            fitting = cores.iter().collect();
        }
        let cores = fitting
            .into_iter()
            .map(|core| choice(&core.name, Some(&core.id)));
        std::iter::once(choice(texts.not_set, None))
            .chain(cores)
            .collect()
    }

    /// The filters there are to choose from besides those in the folder that is shown.
    pub(super) fn shader_rows(&self) -> Vec<Row> {
        let texts = self.texts();
        let own = self.preferences.players.games(&self.scopes()[0]).shader;
        // Without the screen of Hub there is nobody else to do it.
        let filters = match self.preferences.decorates {
            true => self.filters(),
            false => &[Filter::Off],
        };
        let filters = filters.iter().map(|filter| {
            let name = (texts.player.filter_name)(*filter);
            (name, Some(Shader::Filter(*filter)))
        });
        let choices = std::iter::once((texts.settings.not_set, None)).chain(filters);
        let rows = choices.map(|(label, shader)| {
            let in_use = own == shader;
            Row::new(label, self.choose_shader(shader)).chosen(in_use)
        });
        rows.collect()
    }

    pub(super) fn choose_shader(&self, shader: Option<Shader>) -> Action {
        let own = self.preferences.players.games(&self.scopes()[0]);
        Action::Finish(self.request(GameSettings { shader, ..own }))
    }
}
