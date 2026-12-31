//! Putting artwork on screen: the grid's model, the detail cover, the backdrop.
//!
//! Everything here asks the [`ImageStore`] for what is visible and shows a
//! placeholder until it arrives. A timer collects finished images, and runs only
//! while some are on their way.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

use hub_core::{View, ViewEntry, ViewShelf, ViewType};
use slint::{Model, ModelNotify, ModelRc, ModelTracker, TimerMode};
use slint_interpreter::{ComponentInstance, Value};

use crate::images::store::{ImageStore, Key, Purpose};
use crate::theme::ui::{LOOKS, place, tokens_of};
use crate::window::render::{model, number, record, set, shared};
use crate::window::screen::Screen;

/// How often to look for finished images while some are loading.
const COLLECT_EVERY: Duration = Duration::from_millis(16);
/// How long focus must rest before the backdrop follows it, so that scrolling
/// through a list does not strobe.
const BACKDROP_DELAY: Duration = Duration::from_millis(150);

/// How many cards of each shelf or list to load before the window opens: about as many
/// as are in view at first.
const PRELOADED: usize = 12;

/// The scale above which images are kept larger. At that of a screen of 1080p they are
/// sharp as they are.
const FINE_ABOVE: f32 = 1.85;

/// The artwork on screen.
pub struct Artwork {
    screen: Rc<Screen>,
    store: Rc<ImageStore>,
    grid: Rc<Grid>,
    row: Rc<Row>,
    shelves: RefCell<Vec<Rc<Row>>>,
    detail: RefCell<Option<PathBuf>>,
    /// The picture on all of the screen.
    picture: RefCell<Option<PathBuf>>,
    /// The cover of the music that plays.
    music: RefCell<Option<PathBuf>>,
    backdrop: RefCell<Backdrop>,
    /// Whether each of the [`LOOKS`] wants pictures behind the screen to be sharp.
    sharp: Cell<[bool; LOOKS.len()]>,
    collect_timer: slint::Timer,
    backdrop_timer: slint::Timer,
    /// Handed to the timers, which must not keep this alive.
    this: Weak<Artwork>,
}

/// The two layers the backdrop fades between.
#[derive(Default)]
struct Backdrop {
    wanted: Option<Key>,
    shown: Option<Key>,
    second_layer: bool,
}

impl Artwork {
    /// Shows on `screen` the images `store` loads. Call [`attach`](Self::attach)
    /// once it has a window.
    pub fn new(screen: Rc<Screen>, store: ImageStore) -> Rc<Self> {
        let store = Rc::new(store);
        let artwork = Rc::new_cyclic(|this: &Weak<Self>| Self {
            screen,
            grid: Rc::new(Grid::new(store.clone())),
            row: Rc::new(Row::new(store.clone(), 0)),
            shelves: RefCell::default(),
            store,
            detail: RefCell::default(),
            picture: RefCell::default(),
            music: RefCell::default(),
            backdrop: RefCell::default(),
            sharp: Cell::default(),
            collect_timer: slint::Timer::default(),
            backdrop_timer: slint::Timer::default(),
            this: this.clone(),
        });
        let this = artwork.this.clone();
        artwork.store.on_request(move || {
            if let Some(this) = this.upgrade() {
                this.await_images();
            }
        });
        artwork
    }

    /// Binds the models to a new window, which has nothing on it yet.
    pub fn attach(&self, window: &ComponentInstance) {
        let grid = ModelRc::from(self.grid.clone() as Rc<dyn Model<Data = Value>>);
        set(window, "rows", Value::Model(grid));
        set(window, "cards", self.row.model());
        self.shelves.borrow_mut().clear();
        *self.backdrop.borrow_mut() = Backdrop::default();
        self.follow_theme(window);
    }

    /// Goes by what the themes in `window` say about pictures now.
    pub fn follow_theme(&self, window: &ComponentInstance) {
        self.sharp.set(LOOKS.map(|look| {
            let blurred = window.get_global_property(tokens_of(look), "backdrop-blur");
            blurred == Ok(Value::Bool(false))
        }));
    }

    /// Has images loaded for an interface drawn at `scale`, and again if they were for
    /// another.
    pub fn set_scale(&self, scale: f32) {
        if !self.store.set_fine(scale > FINE_ABOVE) {
            return;
        }
        for row in 0..self.grid.row_count() {
            self.grid.notify.row_changed(row);
        }
        for row in self.shelves.borrow().iter().chain([&self.row]) {
            (0..SLOTS).for_each(|slot| row.notify.row_changed(slot));
        }
        self.backdrop.borrow_mut().shown = None;
        if let Some(window) = self.screen.window() {
            self.show_detail(&window);
            self.show_picture(&window);
            self.show_music(&window);
        }
        self.show_backdrop();
    }

    /// Shows the artwork of `view`.
    pub fn present(&self, instance: &ComponentInstance, view: &View) {
        // Only what is showing gets the cards, so nothing else asks for covers.
        let nothing = Rc::default();
        let (rows, row) = match view.view_type {
            _ if !view.shelves.is_empty() => (&nothing, &nothing),
            ViewType::Grid => (&view.entries, &nothing),
            ViewType::List | ViewType::Shelf | ViewType::Carousel => (&nothing, &view.entries),
        };
        self.row.show(row, view.focused);
        self.show_shelves(instance, &view.shelves);
        if self.grid.show(rows, view.columns) {
            // Tell the UI the list is another one, so it scrolls to the focus
            // even if that is on the same row as before.
            let revision = number(self.grid.revision.get());
            set(instance, "list-revision", revision);
        }
        // What plays is over the page, and the pictures are of that then.
        let (cover, backdrop) = match (&view.playing, &view.detail) {
            (Some(playing), _) => (&playing.cover, &playing.backdrop),
            (None, Some(detail)) => (&detail.cover, &detail.backdrop),
            (None, None) => (&None, &None),
        };
        self.detail.borrow_mut().clone_from(cover);
        self.show_detail(instance);
        let picture = view.picture.as_ref();
        *self.picture.borrow_mut() = picture.map(|picture| picture.path.clone());
        // What is asked for last is loaded first.
        for path in picture.map_or(&[][..], |picture| &picture.beside) {
            self.store.get(path, Purpose::Scene);
        }
        self.show_picture(instance);
        let music = view.now_playing.as_ref();
        *self.music.borrow_mut() = music.and_then(|music| music.cover.clone());
        self.show_music(instance);

        let wanted = backdrop.clone().map(|path| {
            // A cover, standing in for a missing background, is too small and of
            // the wrong shape to fill the screen with.
            let wants_sharp = view.playing.is_some() || self.sharp.get()[place(view.theme)];
            let sharp = wants_sharp && cover.as_ref() != Some(&path);
            let purpose = if sharp {
                Purpose::Scene
            } else {
                Purpose::Backdrop
            };
            (path, purpose)
        });
        if self.backdrop.borrow().wanted != wanted {
            self.backdrop.borrow_mut().wanted = wanted;
            let this = self.this.clone();
            self.backdrop_timer
                .start(TimerMode::SingleShot, BACKDROP_DELAY, move || {
                    if let Some(this) = this.upgrade() {
                        this.show_backdrop();
                    }
                });
        }
    }

    /// Loads the covers that will be in view once the window opens, which only then
    /// asks for them itself.
    pub fn preload(&self) {
        let shelves = self.shelves.borrow();
        for row in shelves.iter().chain([&self.row]) {
            // Nothing has moved yet, so the first cards are in the first slots.
            for slot in 0..PRELOADED {
                row.row_data(slot);
            }
        }
        for row in 0..PRELOADED.div_ceil(self.grid.columns.get()) {
            self.grid.row_data(row);
        }
    }

    /// Sets what is told of each image whose file is not there; see [`ImageStore::on_absent`].
    pub fn on_absent(&self, handler: impl Fn(&Path) -> bool + 'static) {
        self.store.on_absent(handler);
    }

    /// Shows the image at `path`, which was made now, or never if it `is_there` not.
    pub fn arrived(&self, path: &Path, is_there: bool) {
        self.store.arrived(path, is_there);
    }

    /// Asks for the image at `path` anew when it is wanted again.
    pub fn forget(&self, path: &Path) {
        self.store.forget(path);
    }

    /// Whether images are still on their way.
    pub fn is_loading(&self) -> bool {
        self.store.is_loading()
    }

    /// Shows the shelves of the home tab.
    fn show_shelves(&self, window: &ComponentInstance, shown: &[ViewShelf]) {
        let mut shelves = self.shelves.borrow_mut();
        let same = |(old, new): (&Rc<Row>, &ViewShelf)| old.is_shelf(new);
        let unchanged = shelves.len() == shown.len() && shelves.iter().zip(shown).all(same);
        if !unchanged {
            shelves.clear();
            shelves.extend(shown.iter().enumerate().map(|(place, shelf)| {
                let row = Row::new(self.store.clone(), place);
                row.title.replace(shelf.title.clone());
                Rc::new(row)
            }));
        }
        for (row, shelf) in shelves.iter().zip(shown) {
            row.show(&shelf.entries, shelf.focused);
        }
        if !unchanged {
            let data = shelves.iter().zip(shown).map(|(row, shelf)| {
                record([
                    ("title", shared(&shelf.title)),
                    ("cards", row.model()),
                    ("count", number(shelf.entries.len())),
                    ("square-covers", Value::Bool(shelf.square_covers)),
                ])
            });
            set(window, "shelves", model(data));
        }
        // Apart from the shelves, so that moving focus leaves those alone.
        let positions = shown.iter().map(|shelf| number(shelf.focused));
        set(window, "shelf-positions", model(positions));
    }

    /// Shows the detail cover: the large one, or the card's until that loads.
    fn show_detail(&self, instance: &ComponentInstance) {
        let path = self.detail.borrow();
        let image = path.as_ref().and_then(|path| {
            let large = self.store.get(path, Purpose::Detail);
            large.or_else(|| self.store.get(path, Purpose::Card))
        });
        set(instance, "has-detail-cover", Value::Bool(image.is_some()));
        set(
            instance,
            "detail-cover",
            Value::Image(image.unwrap_or_default()),
        );
    }

    /// Shows the picture on all of the screen. Until it is loaded, the one before stays.
    fn show_picture(&self, instance: &ComponentInstance) {
        let path = self.picture.borrow();
        let image = match &*path {
            Some(path) => self.store.get(path, Purpose::Scene),
            None => Some(slint::Image::default()),
        };
        if let Some(image) = image {
            set(instance, "picture", Value::Image(image));
        }
    }

    /// Shows the cover of the music that plays.
    fn show_music(&self, instance: &ComponentInstance) {
        let path = self.music.borrow();
        let image = path
            .as_ref()
            .and_then(|path| self.store.get(path, Purpose::Card));
        set(instance, "has-music-cover", Value::Bool(image.is_some()));
        let image = Value::Image(image.unwrap_or_default());
        set(instance, "music-cover", image);
    }

    /// Fades to the wanted backdrop once it is loaded.
    fn show_backdrop(&self) {
        let Some(instance) = self.screen.window() else {
            return;
        };
        let mut backdrop = self.backdrop.borrow_mut();
        if backdrop.wanted == backdrop.shown {
            return;
        }
        if let Some((path, purpose)) = &backdrop.wanted {
            let Some(image) = self.store.get(path, *purpose) else {
                return; // This is called again when it is there.
            };
            // A blurred one as well, for what looks like glass.
            let Some(frost) = self.store.get(path, Purpose::Backdrop) else {
                return; // This is called again when it is there.
            };
            backdrop.second_layer = !backdrop.second_layer;
            let layer = if backdrop.second_layer {
                "backdrop-b"
            } else {
                "backdrop-a"
            };
            set(&instance, layer, Value::Image(image));
            let layer = if backdrop.second_layer {
                "second"
            } else {
                "first"
            };
            set_scene(&instance, layer, Value::Image(frost));
            let second = Value::Bool(backdrop.second_layer);
            set(&instance, "backdrop-second", second.clone());
            set_scene(&instance, "show-second", second);
        }
        backdrop.shown = backdrop.wanted.clone();
        let shown = Value::Bool(backdrop.shown.is_some());
        set(&instance, "has-backdrop", shown.clone());
        set_scene(&instance, "has-image", shown);
    }

    /// Runs the collecting timer until no more images are loading.
    fn await_images(&self) {
        if self.collect_timer.running() {
            return;
        }
        let this = self.this.clone();
        self.collect_timer
            .start(TimerMode::Repeated, COLLECT_EVERY, move || {
                if let Some(this) = this.upgrade() {
                    this.collect();
                }
            });
    }

    fn collect(&self) {
        let arrived = self.store.collect();
        if let Some(instance) = self.screen.window() {
            for (path, purpose) in arrived {
                match purpose {
                    Purpose::Card => {
                        self.grid.cover_loaded(&path);
                        self.row.cover_loaded(&path);
                        for shelf in self.shelves.borrow().iter() {
                            shelf.cover_loaded(&path);
                        }
                    }
                    Purpose::Detail => {}
                    // Only if focus is still resting on it.
                    Purpose::Backdrop | Purpose::Scene if self.backdrop_timer.running() => {}
                    Purpose::Backdrop | Purpose::Scene => self.show_backdrop(),
                }
                if self.detail.borrow().as_ref() == Some(&path) {
                    self.show_detail(&instance);
                }
                if self.picture.borrow().as_ref() == Some(&path) {
                    self.show_picture(&instance);
                }
                if self.music.borrow().as_ref() == Some(&path) {
                    self.show_music(&instance);
                }
            }
        }
        if !self.store.is_loading() {
            self.collect_timer.stop();
        }
    }
}

/// Sets a property of the `Scene` global, which describes the backdrop to surfaces.
fn set_scene(instance: &ComponentInstance, name: &str, value: Value) {
    if let Err(error) = instance.set_global_property("Scene", name, value) {
        tracing::warn!(?error, property = name, "failed to describe the backdrop");
    }
}

/// The cards, as rows of cells. The UI only asks for the rows it is showing, so
/// only their covers are loaded.
struct Grid {
    store: Rc<ImageStore>,
    entries: RefCell<Rc<Vec<ViewEntry>>>,
    columns: Cell<usize>,
    /// Counts the lists shown.
    revision: Cell<usize>,
    /// The rows the UI asked for last, among which are all in view.
    asked: RefCell<VecDeque<usize>>,
    notify: ModelNotify,
}

/// How many rows the grid remembers: more than any screen has.
const MAX_ASKED: usize = 64;

impl Grid {
    fn new(store: Rc<ImageStore>) -> Self {
        Self {
            store,
            entries: RefCell::default(),
            columns: Cell::new(1),
            revision: Cell::new(0),
            asked: RefCell::default(),
            notify: ModelNotify::default(),
        }
    }

    /// Shows `entries`, and returns whether they are a different list. When only
    /// some cards changed, as when metadata arrives, only their rows are redrawn
    /// and the scroll position stays put.
    fn show(&self, entries: &Rc<Vec<ViewEntry>>, columns: usize) -> bool {
        let columns = columns.max(1);
        let old = self.entries.replace(entries.clone());
        let same_columns = self.columns.replace(columns) == columns;
        if same_columns && Rc::ptr_eq(&old, entries) {
            return false;
        }
        let titles = |list: &[ViewEntry], other: &[ViewEntry]| {
            list.iter().zip(other).all(|(a, b)| a.title == b.title)
        };
        if same_columns && old.len() == entries.len() && titles(&old, entries) {
            let rows = old.chunks(columns).zip(entries.chunks(columns));
            for (row, (before, after)) in rows.enumerate() {
                if before != after {
                    self.notify.row_changed(row);
                }
            }
            return false;
        }
        self.revision.set(self.revision.get() + 1);
        self.notify.reset();
        true
    }

    /// Redraws the rows with a card whose cover is `path`. Those that are out of view get it
    /// when they are asked for.
    fn cover_loaded(&self, path: &PathBuf) {
        let entries = self.entries.borrow().clone();
        // The UI asks for them anew.
        let asked = self.asked.borrow().clone();
        for row in asked {
            let Some(cells) = entries.chunks(self.columns.get()).nth(row) else {
                continue;
            };
            if cells.iter().any(|entry| entry.cover.as_ref() == Some(path)) {
                self.notify.row_changed(row);
            }
        }
    }
}

/// A card for the UI: the one at `index` of a list, or a blank for `None`.
///
/// `shelf` is the shelf it is on, if there are several.
fn card(store: &ImageStore, shelf: usize, index: usize, entry: Option<&ViewEntry>) -> Value {
    let cover = entry.and_then(|entry| store.get(entry.cover.as_ref()?, Purpose::Card));
    let text = |field: fn(&ViewEntry) -> &str| shared(entry.map_or("", field));
    let progress = entry.map_or(0, |entry| entry.progress);
    record([
        ("index", number(index)),
        ("shelf", number(shelf)),
        ("title", text(|entry| &entry.title)),
        ("badge", text(|entry| entry.badge)),
        ("subtitle", text(|entry| &entry.subtitle)),
        ("hue", number(entry.map_or(0, |entry| hue(&entry.title)))),
        ("has-cover", Value::Bool(cover.is_some())),
        ("cover", Value::Image(cover.unwrap_or_default())),
        ("progress", Value::Number(f64::from(progress) / 100.0)),
        (
            "finished",
            Value::Bool(entry.is_some_and(|entry| entry.finished)),
        ),
        (
            "collection",
            Value::Bool(entry.is_some_and(|entry| entry.is_collection)),
        ),
        (
            "favorite",
            Value::Bool(entry.is_some_and(|entry| entry.favorite)),
        ),
        (
            "clip",
            Value::Bool(entry.is_some_and(|entry| entry.is_clip)),
        ),
        ("blank", Value::Bool(entry.is_none())),
    ])
}

impl Model for Grid {
    type Data = Value;

    fn row_count(&self) -> usize {
        self.entries.borrow().len().div_ceil(self.columns.get())
    }

    fn row_data(&self, row: usize) -> Option<Value> {
        let columns = self.columns.get();
        let entries = self.entries.borrow().clone();
        let cells = entries.chunks(columns).nth(row)?;
        let mut asked = self.asked.borrow_mut();
        asked.retain(|other| *other != row);
        asked.push_back(row);
        if asked.len() > MAX_ASKED {
            asked.pop_front();
        }
        drop(asked);
        // Padding a partial last row keeps card widths uniform.
        let padded = (0..columns)
            .map(|column| card(&self.store, 0, row * columns + column, cells.get(column)));
        Some(model(padded))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// How many cards of a [`Row`] exist at a time: enough to fill a wide screen on
/// either side of the focused one.
const SLOTS: usize = 41;

/// A single row of cards, of which only those near focus exist.
///
/// Each slot keeps its card for as long as that is near: the card at `index` is
/// always in slot `index % SLOTS`. So when focus moves by one, a single slot
/// changes, far from the focused card, and the others can glide.
struct Row {
    store: Rc<ImageStore>,
    /// Which of the shelves this is, and its title, if there are several.
    shelf: usize,
    title: RefCell<String>,
    entries: RefCell<Rc<Vec<ViewEntry>>>,
    focused: Cell<usize>,
    notify: ModelNotify,
}

impl Row {
    fn new(store: Rc<ImageStore>, shelf: usize) -> Self {
        Self {
            store,
            shelf,
            title: RefCell::default(),
            entries: RefCell::default(),
            focused: Cell::new(0),
            notify: ModelNotify::default(),
        }
    }

    fn model(self: &Rc<Self>) -> Value {
        Value::Model(ModelRc::from(self.clone() as Rc<dyn Model<Data = Value>>))
    }

    /// Whether this row can go on to show `shelf`.
    fn is_shelf(&self, shelf: &ViewShelf) -> bool {
        *self.title.borrow() == shelf.title && self.entries.borrow().len() == shelf.entries.len()
    }

    /// Shows the part of `entries` near `focused`, redrawing what changed.
    fn show(&self, entries: &Rc<Vec<ViewEntry>>, focused: usize) {
        let old_entries = self.entries.replace(entries.clone());
        let old_focused = self.focused.replace(focused);
        let same_entries = Rc::ptr_eq(&old_entries, entries);
        if same_entries && old_focused == focused {
            return;
        }
        for slot in 0..SLOTS {
            let (old, new) = (index_in(slot, old_focused), index_in(slot, focused));
            let card = |entries: &Rc<Vec<ViewEntry>>, index: Option<usize>| {
                index.and_then(|index| entries.get(index).cloned())
            };
            if old != new || (!same_entries && card(&old_entries, old) != card(entries, new)) {
                self.notify.row_changed(slot);
            }
        }
    }

    /// Redraws the cards whose cover is `path`.
    fn cover_loaded(&self, path: &PathBuf) {
        let entries = self.entries.borrow().clone();
        for slot in 0..SLOTS {
            let index = index_in(slot, self.focused.get());
            let entry = index.and_then(|index| entries.get(index));
            if entry.is_some_and(|entry| entry.cover.as_ref() == Some(path)) {
                self.notify.row_changed(slot);
            }
        }
    }
}

/// The index of the card in `slot` when `focused` has focus, or `None` for one
/// before the first.
fn index_in(slot: usize, focused: usize) -> Option<usize> {
    let first = focused as isize - (SLOTS / 2) as isize;
    let ahead = (slot as isize - first).rem_euclid(SLOTS as isize);
    usize::try_from(first + ahead).ok()
}

impl Model for Row {
    type Data = Value;

    fn row_count(&self) -> usize {
        SLOTS
    }

    fn row_data(&self, slot: usize) -> Option<Value> {
        if slot >= SLOTS {
            return None;
        }
        let index = index_in(slot, self.focused.get());
        let entries = self.entries.borrow().clone();
        let entry = index.and_then(|index| entries.get(index));
        Some(card(&self.store, self.shelf, index.unwrap_or(0), entry))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// A color wheel angle for a title, so that a card without a cover always has
/// the same color and neighbours usually differ.
fn hue(title: &str) -> usize {
    let hash = title.bytes().fold(7_usize, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(usize::from(byte))
    });
    hash % 360
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_keeps_its_slot_while_it_is_near() {
        for focused in [0, 1, 20, 21, 500] {
            let shown: Vec<_> = (0..SLOTS).map(|slot| index_in(slot, focused)).collect();
            for index in focused.saturating_sub(20)..=focused + 20 {
                assert_eq!(shown[index % SLOTS], Some(index), "focused {focused}");
            }
            let moved = (0..SLOTS).filter(|&slot| index_in(slot, focused + 1) != shown[slot]);
            assert_eq!(moved.count(), 1);
        }
    }
}
