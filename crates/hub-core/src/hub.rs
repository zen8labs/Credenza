//! The orchestration core: drives [`AppState`] through the platform ports.
//!
//! [`Hub`] is the side-effecting half of the frontend. Where [`AppState`] is a
//! pure state machine, `Hub` owns it together with the platform ports it needs
//! and runs the per-frame loop: drain input, apply it, present the new view.
//! It is generic over the ports, so the composition root (the adapter) binds
//! them to concrete types and tests bind them to fakes — the whole loop is
//! exercised without any real platform.
//!
//! Handoff is only *reported* here, not performed: letting go of input and sound for
//! an external player is up to the adapter, which has them. So [`tick`](Hub::tick)
//! surfaces activations in its [`TickOutcome`], and is told what is playing. Persisting favorites is reported the same way, because the
//! storage format is `hub-library`'s concern, not the core's.

use std::collections::HashMap;
use std::path::PathBuf;

use hub_traits::{Cue, InputSource, Pressed, Renderer};

use crate::app::{AppState, Effect, Slides, Tab};
use crate::asking::BiosQuestion;
use crate::captures::Capture;
use crate::collections::{CollectionChange, Collections};
use crate::cues::cue;
use crate::edits::{Edits, Target};
use crate::favorites::Favorites;
use crate::hidden::Hidden;
use crate::layout::Layout;
use crate::library::{ContentKind, ItemId, KeptItem, Library, Metadata};
use crate::matches::{Candidate, Matches, Question};
use crate::music::{Adding, MusicAction, NowPlaying};
use crate::progress::{Progress, Reached};
use crate::query::Group;
use crate::settings::{Listing, Preferences, SettingsRequest};
use crate::taken::Taken;
use crate::view::View;

/// Whether the frontend should keep running after a [`tick`](Hub::tick).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    /// Keep running.
    Continue,
    /// The user asked to leave; the adapter should shut the frontend down.
    Quit,
}

/// What one [`tick`](Hub::tick) produced for the caller to act on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TickOutcome {
    /// Whether to keep running.
    pub flow: Flow,
    /// Items the user activated this tick, in order. Handing them off is the
    /// adapter's job (see the module docs).
    pub activated: Vec<ItemId>,
    /// Those that should begin anew, in order.
    pub started_over: Vec<ItemId>,
    /// The music to play all of, in order.
    pub listened: Vec<Target>,
    /// The photos to show one after the other, in order.
    pub slideshows: Vec<Slides>,
    /// Videos of the screen that the user wants to see.
    pub watched: Vec<Capture>,
    /// Whether to stop the player that has the screen.
    pub stop: bool,
    /// What the user wants of the music that plays, in order.
    pub music: Vec<MusicAction>,
    /// What is to be added to it, in order.
    pub added: Vec<(Target, Adding)>,
    /// Whether the favorites changed and need persisting.
    pub favorites_changed: bool,
    /// What the settings tab needs done, in order.
    pub settings: Vec<SettingsRequest>,
    /// What is to be heard: the most important of what the inputs led to.
    pub cue: Option<Cue>,
}

/// The frontend application, bound to its platform ports.
///
/// `R` presents the view (the desktop adapter's Slint renderer); `I` supplies
/// abstract navigation input (the adapter's gamepad/keyboard mapping). The
/// renderer's [`Frame`](Renderer::Frame) is this core's [`View`], which is how
/// the core hands the adapter exactly the view model it computed.
pub struct Hub<R, I>
where
    R: Renderer<Frame = View>,
    I: InputSource,
{
    state: AppState,
    renderer: R,
    input: I,
}

impl<R, I> Hub<R, I>
where
    R: Renderer<Frame = View>,
    I: InputSource,
{
    /// Builds the frontend over `library`, presenting with `renderer` and
    /// reading navigation from `input`.
    pub fn new(library: Library, renderer: R, input: I) -> Self {
        Self {
            state: AppState::new(library),
            renderer,
            input,
        }
    }

    /// Borrows the application state, e.g. for inspection in tests or devtools.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// Arranges the frontend by `layout`.
    pub fn set_layout(&mut self, layout: Layout) {
        self.state.set_layout(layout);
    }

    /// Arranges the frontend by `layout`, leaving the user where they are.
    pub fn rearrange(&mut self, layout: Layout) {
        self.state.rearrange(layout);
        self.renderer.present(&self.state.view());
    }

    /// Restores the favorites, e.g. from disk at startup.
    pub fn set_favorites(&mut self, favorites: Favorites) {
        self.state.set_favorites(favorites);
    }

    /// Restores the collections the user made, e.g. from disk at startup.
    pub fn set_own(&mut self, own: Collections) {
        self.state.set_own(own);
    }

    /// Changes the user's collections, and presents it. Returns whether that changed anything.
    pub fn change_own(&mut self, change: &CollectionChange) -> bool {
        let is_new = self.state.change_own(change);
        if is_new {
            self.renderer.present(&self.state.view());
        }
        is_new
    }

    /// Supplies what the settings tab shows, and presents it.
    pub fn set_preferences(&mut self, preferences: Preferences) {
        self.state.set_preferences(preferences);
        self.renderer.present(&self.state.view());
    }

    /// Says what an external player has on the screen now; see [`AppState::set_playing`].
    pub fn set_playing(&mut self, title: String, item: Option<ItemId>) {
        self.state.set_playing(title, item);
        self.renderer.present(&self.state.view());
    }

    /// Has focus go along with what is shown in an external player; see [`AppState::go_to`].
    pub fn go_to(&mut self, id: ItemId) {
        self.state.go_to(id);
        self.renderer.present(&self.state.view());
    }

    /// Says that no external player has the screen any more.
    pub fn end_playing(&mut self) {
        self.state.end_playing();
        self.renderer.present(&self.state.view());
    }

    /// Says what the music-player plays, or that it plays nothing.
    pub fn set_now_playing(&mut self, music: Option<NowPlaying>) {
        self.state.set_now_playing(music);
        self.renderer.present(&self.state.view());
    }

    /// Takes the pictures and videos of the screen there are, the newest first, and presents
    /// them.
    pub fn set_captures(&mut self, captures: Vec<Capture>) {
        self.state.set_captures(captures);
        self.renderer.present(&self.state.view());
    }

    /// Says whether a video of the screen is being made.
    pub fn set_recording(&mut self, recording: bool) {
        self.state.set_recording(recording);
        self.renderer.present(&self.state.view());
    }

    /// Takes what is typed so far where a text is being entered.
    pub fn edit_text(&mut self, text: &str) {
        self.state.edit_text(text);
        self.renderer.present(&self.state.view());
    }

    /// Takes the text that was entered, and returns what the settings tab needs done
    /// with it.
    pub fn submit_text(&mut self, text: &str) -> Option<SettingsRequest> {
        let request = self.state.submit_text(text);
        self.renderer.present(&self.state.view());
        request
    }

    /// Shows a folder in the settings tab's folder browser.
    pub fn set_listing(&mut self, listing: Listing) {
        self.state.set_listing(listing);
        self.renderer.present(&self.state.view());
    }

    /// Tells the user, on the settings tab, what came of a request.
    pub fn set_settings_message(&mut self, message: String) {
        self.state.set_settings_message(message);
        self.renderer.present(&self.state.view());
    }

    /// Opens a tab; see [`AppState::open_tab`].
    pub fn open_tab(&mut self, tab: Tab) -> bool {
        let is_there = self.state.open_tab(tab);
        self.renderer.present(&self.state.view());
        is_there
    }

    /// Shows what can be set up at the first start; see [`AppState::open_first_start`].
    pub fn open_first_start(&mut self) {
        self.state.open_first_start();
        self.renderer.present(&self.state.view());
    }

    /// Shows the emulators there are in the settings; see [`AppState::show_emulators`].
    pub fn show_emulators(&mut self) {
        self.state.show_emulators();
        self.renderer.present(&self.state.view());
    }

    /// Says or asks something about BIOS files; see [`AppState::ask_for_bios`].
    pub fn ask_for_bios(&mut self, question: BiosQuestion) {
        self.state.ask_for_bios(question);
        self.renderer.present(&self.state.view());
    }

    /// Asks whether to install drivers; see [`AppState::ask_for_drivers`].
    pub fn ask_for_drivers(&mut self) {
        self.state.ask_for_drivers();
        self.renderer.present(&self.state.view());
    }

    /// Asks nothing any more.
    pub fn stop_asking(&mut self) {
        self.state.stop_asking();
        self.renderer.present(&self.state.view());
    }

    /// Notes that a library scan has started, so an empty library is presented
    /// as "not yet" rather than "nothing found".
    pub fn begin_scan(&mut self) {
        self.state.set_scanning(true);
    }

    /// Takes the result of a finished scan and presents it, leaving the user
    /// where they were browsing.
    pub fn finish_scan(&mut self, library: Library) {
        self.state.set_scanning(false);
        self.state.replace_library(library);
        self.renderer.present(&self.state.view());
    }

    /// Restores how far the user is with each item.
    pub fn set_progress(&mut self, progress: Progress) {
        self.state.set_progress(progress);
    }

    /// Notes how far an item was gone through, and presents it; see [`AppState::note`].
    pub fn note(&mut self, id: ItemId, kind: ContentKind, reached: Reached, time: i64) -> bool {
        let is_news = self.state.note(id, kind, reached, time);
        if is_news {
            self.renderer.present(&self.state.view());
        }
        is_news
    }

    /// Takes the user's word for how far an item is, and presents it; see
    /// [`AppState::mark_finished`].
    pub fn mark_finished(&mut self, id: ItemId, finished: bool, time: i64) -> Reached {
        let reached = self.state.mark_finished(id, finished, time);
        self.renderer.present(&self.state.view());
        reached
    }

    /// Notes that an item was played or heard once more, and presents it; see
    /// [`AppState::count`].
    pub fn count(&mut self, id: ItemId, time: i64) -> Reached {
        let reached = self.state.count(id, time);
        self.renderer.present(&self.state.view());
        reached
    }

    /// Has the collection `group` be no favorite any more. Returns whether it was one.
    pub fn forget_favorite(&mut self, group: &Group) -> bool {
        self.state.forget_favorite(group)
    }

    /// Marks `item` as a favorite, or no longer, and presents it. Returns whether that is new.
    pub fn mark(&mut self, item: KeptItem, on: bool) -> bool {
        let is_new = self.state.mark(item, on);
        if is_new {
            self.renderer.present(&self.state.view());
        }
        is_new
    }

    /// Takes covers of items that had none, and presents them.
    pub fn add_covers(&mut self, covers: HashMap<ItemId, PathBuf>) {
        self.state.add_covers(covers);
        self.renderer.present(&self.state.view());
    }

    /// Takes in when photos were taken, which was read in them, and presents the result.
    pub fn set_taken(&mut self, read: &HashMap<ItemId, Taken>) {
        self.state.set_taken(read);
        self.renderer.present(&self.state.view());
    }

    /// Takes what services have answered: all of it if `anew`, else more. Presents the
    /// result.
    pub fn found(&mut self, found: HashMap<ItemId, Metadata>, anew: bool) {
        if anew {
            self.state.set_found(found);
        } else {
            self.state.add_found(found);
        }
        self.renderer.present(&self.state.view());
    }

    /// Takes everything the user entered about items, and presents the result.
    pub fn set_edits(&mut self, edits: Edits) {
        self.state.set_edits(edits);
        self.renderer.present(&self.state.view());
    }

    /// Takes everything the user said about entries of services, and presents the result.
    pub fn set_matches(&mut self, matches: Matches) {
        self.state.set_matches(matches);
        self.renderer.present(&self.state.view());
    }

    /// Takes the items the user does not want to see, and presents the result.
    pub fn set_hidden(&mut self, hidden: Hidden) {
        self.state.set_hidden(hidden);
        self.renderer.present(&self.state.view());
    }

    /// Shows, in a menu, what a service answered.
    pub fn set_candidates(&mut self, question: &Question, answer: Result<Vec<Candidate>, String>) {
        self.state.set_candidates(question, answer);
        self.renderer.present(&self.state.view());
    }

    /// Shows how far asking for the buttons of a gamepad is; see [`AppState::set_assigning`].
    pub fn set_assigning(&mut self, given: Option<Vec<bool>>) {
        self.state.set_assigning(given);
        self.renderer.present(&self.state.view());
    }

    /// Shows whether something is to be pressed for the button of a console that has focus.
    pub fn set_hearing(&mut self, hearing: bool) {
        self.state.set_hearing(hearing);
        self.renderer.present(&self.state.view());
    }

    /// What there is to do as this was `pressed` for the button of a console that has focus.
    pub fn heard(&self, pressed: Pressed) -> Option<SettingsRequest> {
        self.state.heard(pressed)
    }

    /// Runs one frame: drains all pending input, applies it, then presents the
    /// resulting view exactly once.
    ///
    /// Presenting after the whole input batch (rather than per event) means one
    /// frame reflects the final state, never an intermediate one. The returned
    /// [`TickOutcome`] reports whether to keep running and which items were
    /// activated. `Quit` stops there: inputs queued behind it in
    /// the same batch are left unread for the adapter to discard on shutdown.
    pub fn tick(&mut self) -> TickOutcome {
        let mut flow = Flow::Continue;
        let mut activated = Vec::new();
        let mut started_over = Vec::new();
        let mut listened = Vec::new();
        let mut slideshows = Vec::new();
        let mut watched = Vec::new();
        let mut stop = false;
        let mut music = Vec::new();
        let mut added = Vec::new();
        let mut favorites_changed = false;
        let mut settings = Vec::new();
        let mut heard = None;

        while let Some(input) = self.input.poll() {
            let before = self.state.place();
            let effect = self.state.handle_input(input);
            heard = heard.max(cue(&before, &self.state.place(), input, effect.as_ref()));
            match effect {
                Some(Effect::Activate(id)) => activated.push(id),
                Some(Effect::StartOver(id)) => started_over.push(id),
                Some(Effect::Listen(target)) => listened.push(target),
                Some(Effect::Slideshow(slides)) => slideshows.push(slides),
                Some(Effect::Watch(capture)) => watched.push(capture),
                Some(Effect::Stop) => stop = true,
                Some(Effect::Music(action)) => music.push(action),
                Some(Effect::Add(target, place)) => added.push((target, place)),
                Some(Effect::SaveFavorites) => favorites_changed = true,
                Some(Effect::Settings(request)) => settings.push(request),
                Some(Effect::Quit) => {
                    flow = Flow::Quit;
                    break;
                }
                None => {}
            }
        }

        self.renderer.present(&self.state.view());
        TickOutcome {
            flow,
            activated,
            started_over,
            listened,
            slideshows,
            watched,
            stop,
            music,
            added,
            favorites_changed,
            settings,
            cue: heard,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use hub_traits::NavInput;

    use super::*;
    use crate::library::{ItemDetails, LibraryItem};
    use crate::view::Empty;

    /// A renderer that records the frames it was asked to present.
    #[derive(Default)]
    struct SpyRenderer {
        frames: Vec<View>,
    }

    impl Renderer for SpyRenderer {
        type Frame = View;

        fn present(&mut self, frame: &View) {
            self.frames.push(frame.clone());
        }
    }

    /// An input source backed by a fixed queue of events.
    struct ScriptedInput {
        events: VecDeque<NavInput>,
    }

    impl ScriptedInput {
        fn new(events: impl IntoIterator<Item = NavInput>) -> Self {
            Self {
                events: events.into_iter().collect(),
            }
        }
    }

    impl InputSource for ScriptedInput {
        fn poll(&mut self) -> Option<NavInput> {
            self.events.pop_front()
        }
    }

    /// Three games of one system, so `All Games` lists A, B, C.
    fn library() -> Library {
        let game = |title: &str| {
            let details = ItemDetails::Game {
                system: "SNES".into(),
                region: None,
            };
            LibraryItem::new(title, format!("/roms/{title}"), None, details)
        };
        Library::from_items(vec![game("A"), game("B"), game("C")])
    }

    fn hub(events: &[NavInput]) -> Hub<SpyRenderer, ScriptedInput> {
        let input = ScriptedInput::new(events.iter().copied());
        Hub::new(library(), SpyRenderer::default(), input)
    }

    #[test]
    fn a_tick_presents_the_final_view_once() {
        let mut hub = hub(&[NavInput::Confirm, NavInput::Right, NavInput::Right]);
        let outcome = hub.tick();

        assert_eq!(outcome.flow, Flow::Continue);
        assert!(outcome.activated.is_empty());
        // One present for the batch, reflecting the final focus.
        assert_eq!(hub.renderer.frames.len(), 1);
        assert_eq!(hub.renderer.frames[0].focused, 2);
        assert_eq!(
            outcome.cue,
            Some(Cue::Open),
            "not that focus moved after it"
        );
        assert_eq!(hub.tick().cue, None);
    }

    #[test]
    fn confirm_reports_the_activated_item() {
        let mut hub = hub(&[NavInput::Confirm, NavInput::Right, NavInput::Confirm]);
        let outcome = hub.tick();
        assert_eq!(outcome.activated, vec![library().items()[1].id]);
    }

    #[test]
    fn saving_a_filter_is_asked_for() {
        let down = NavInput::Down;
        let mut hub = hub(&[
            NavInput::Filter,
            down,
            down,
            down,
            down,
            down,
            NavInput::Confirm,
        ]);
        assert_eq!(hub.tick().settings, [], "it needs a name");
        let settings = [hub.submit_text("NES").unwrap()];
        let [SettingsRequest::Collection(change)] = &settings[..] else {
            panic!("nothing is saved");
        };
        assert!(hub.change_own(change));
        assert_eq!(hub.state().own().as_slice().len(), 1);
    }

    #[test]
    fn quitting_stops_the_batch() {
        // The inputs after it must not be processed once Quit is seen.
        use NavInput::{Back, Confirm, Right};
        let mut hub = hub(&[Back, Right, Confirm, Confirm, Confirm]);
        let outcome = hub.tick();
        assert_eq!(outcome.flow, Flow::Quit);
        assert!(outcome.activated.is_empty());
        // Still presented once so the adapter can draw a final frame.
        assert_eq!(hub.renderer.frames.len(), 1);
    }

    #[test]
    fn a_finished_scan_is_presented_without_input() {
        let mut hub = Hub::new(
            Library::new(),
            SpyRenderer::default(),
            ScriptedInput::new([]),
        );
        hub.begin_scan();
        hub.tick();
        hub.finish_scan(library());

        let frames = &hub.renderer.frames;
        assert_eq!(frames[0].empty, Some(Empty::Scanning));
        assert_eq!(frames[1].empty, None);
    }
}
