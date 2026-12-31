//! Reading: where one is in a comic, and what that puts where on the screen.
//!
//! Nothing here knows of files or windows. Everything is in pixels of the screen.

use std::collections::HashMap;

use hub_picture::{Glide, Region};

use crate::book::Size;
use crate::crop::{half_of, whole};
use crate::menu::{self, Row};
use crate::press::Press;
use crate::settings::{Choices, Direction, Fit, Settings};
use crate::spreads::{Half, Leaf, Spread, spreads};

/// How many times larger pages can be made, step by step.
const ZOOMS: [f32; 7] = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0];
/// How far a direction scrolls, as a share of the screen.
const STEP: f32 = 0.2;
/// How far reading on scrolls. What was at the bottom is still in view, to go on from.
const READ_ON: f32 = 0.85;
/// How many pages to jump at once.
const JUMP: usize = 10;
/// How far turning the wheel by a pixel scrolls, as a share of the screen. A notch is 60.
const WHEEL: f32 = STEP / 60.0;
/// How long something is held, in seconds, before it goes on evenly instead of a step.
const HOLD_AFTER: f32 = 0.15;
/// How much of the screen is scrolled in a second then, how much faster that gets with every
/// second, and how fast at most.
const HOLD_SCROLLS: (f32, f32, f32) = (1.2, 0.6, 3.0);
/// The same for zooming, which stays as fast as it is: 1 is about 2.7 times larger.
const HOLD_ZOOMS: f32 = 1.1;
/// What is less than this much larger is not zoomed in.
const NEARLY: f32 = 1.05;
/// How many spreads after the one showing to have ready, and how many before it.
const AHEAD: usize = 3;
const BEHIND: usize = 2;
/// How many pictures there is a place for on the screen.
pub const SLOTS: usize = 32;

/// Where something is and how large.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    pub leaf: Leaf,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Placed {
    /// Its slot among [`SLOTS`]. It keeps that while it moves, and what is next to it has
    /// another.
    pub fn slot(&self) -> usize {
        (2 * self.leaf.page + usize::from(self.leaf.half == Some(Half::Right))) % SLOTS
    }
}

/// What the reader cannot do by itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Request {
    /// To end.
    Leave,
    /// To open the next comic.
    NextComic,
    /// To set something.
    Change(Choices),
}

/// What is over the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    /// The menu, with this row in focus.
    Menu(usize),
    /// The question what to do at the end, with this answer in focus.
    End(usize),
}

/// The answers at the end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Next,
    Close,
}

pub struct Reader {
    sizes: Vec<Size>,
    /// The pages without their borders, where those are known.
    crops: HashMap<usize, Region>,
    settings: Settings,
    screen: (f32, f32),
    has_next: bool,
    spreads: Vec<Spread>,
    /// The spread showing; in a strip, the one at the top of the screen.
    at: usize,
    /// How far its left and top are out of view.
    offset: (f32, f32),
    /// How far there is still to scroll.
    glide: (Glide, Glide),
    /// How many times larger pages are to be...
    zoom: f32,
    /// ...and are now, on the way there. That is even in powers.
    scale: f32,
    zooming: Glide,
    /// How many times larger pictures are made. Not for every moment on the way.
    sharp: f32,
    /// What is held, and for how many seconds.
    held: Option<(Press, f32)>,
    overlay: Option<Overlay>,
}

impl Reader {
    /// Opens a comic with pages of these `sizes` at a `page`. `has_next` says whether there is
    /// another one after it.
    pub fn new(
        sizes: Vec<Size>,
        page: usize,
        settings: Settings,
        screen: (f32, f32),
        has_next: bool,
    ) -> Self {
        let mut reader = Self {
            sizes,
            crops: HashMap::new(),
            settings,
            screen,
            has_next,
            spreads: Vec::new(),
            at: 0,
            offset: (0.0, 0.0),
            glide: Default::default(),
            zoom: 1.0,
            scale: 1.0,
            zooming: Glide::default(),
            sharp: 1.0,
            held: None,
            overlay: None,
        };
        reader.arrange(page);
        reader
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Shows pages by other `settings`, at the page that is showing.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
        self.arrange(self.page());
        if let Some(Overlay::Menu(row)) = &mut self.overlay {
            *row = (*row).min(menu::rows(&settings).len() - 1);
        }
    }

    /// Shows them on a screen of another size.
    pub fn set_screen(&mut self, screen: (f32, f32)) {
        if self.screen != screen {
            self.screen = screen;
            self.arrange(self.page());
        }
    }

    /// Takes in what is left of a `page` without its borders.
    pub fn set_crop(&mut self, page: usize, region: Region) {
        self.crops.insert(page, region);
        self.stay_inside();
    }

    /// The page showing, counted from 0: the first one, if there are several.
    pub fn page(&self) -> usize {
        self.spread().first().map_or(0, |leaf| leaf.page)
    }

    /// The last page showing beside it.
    pub fn last_page(&self) -> usize {
        let is_strip = self.is_strip();
        let last = self.spread().last().filter(|_| !is_strip);
        last.map_or(self.page(), |leaf| leaf.page)
    }

    /// Whether the end is in view.
    pub fn is_finished(&self) -> bool {
        if self.is_strip() {
            self.ways().1.1 < 1.0
        } else {
            self.at + 1 >= self.spreads.len()
        }
    }

    pub fn overlay(&self) -> Option<Overlay> {
        self.overlay
    }

    /// The answers to choose from at the end.
    pub fn answers(&self) -> &'static [Answer] {
        if self.has_next {
            &[Answer::Next, Answer::Close]
        } else {
            &[Answer::Close]
        }
    }

    /// Does what the user pressed.
    pub fn press(&mut self, press: Press) -> Option<Request> {
        match self.overlay {
            None => self.press_on_page(press),
            Some(Overlay::Menu(row)) => self.press_in_menu(row, press),
            Some(Overlay::End(focused)) => {
                let last = self.answers().len() - 1;
                let answer = match press {
                    Press::Left | Press::Up => {
                        self.overlay = Some(Overlay::End(focused.saturating_sub(1)));
                        return None;
                    }
                    Press::Right | Press::Down => {
                        self.overlay = Some(Overlay::End((focused + 1).min(last)));
                        return None;
                    }
                    Press::Back => {
                        self.overlay = None;
                        return None;
                    }
                    Press::Forward => focused,
                    Press::Pick(answer) => answer,
                    _ => return None,
                };
                Some(match self.answers().get(answer)? {
                    Answer::Next => Request::NextComic,
                    Answer::Close => Request::Leave,
                })
            }
        }
    }

    /// The same for something that is held and comes again. What moves meanwhile is up to
    /// [`tick`](Self::tick).
    pub fn repeat(&mut self, press: Press) -> Option<Request> {
        let ((left, right), (up, down)) = self.ways();
        let moves = match press {
            Press::Up => up <= -1.0,
            Press::Down => down >= 1.0,
            Press::Left | Press::Right => right - left >= 1.0,
            Press::ZoomIn | Press::ZoomOut => true,
            _ => false,
        };
        if moves && self.overlay.is_none() {
            return None;
        }
        self.press(press)
    }

    /// Scrolls by so many pixels of turning the wheel, right and down being positive. Returns
    /// whether there is anything that way.
    pub fn turn_wheel(&mut self, x: f32, y: f32) -> bool {
        let ((left, right), (up, down)) = self.ways();
        let (way, back, ahead) = if x.abs() > y.abs() {
            (x, left, right)
        } else {
            (y, up, down)
        };
        let room = if way < 0.0 { -back } else { ahead };
        if self.overlay.is_some() || room < 1.0 {
            return false;
        }
        let far = WHEEL * self.screen.1;
        self.scroll(x * far, y * far);
        true
    }

    fn press_on_page(&mut self, press: Press) -> Option<Request> {
        let (width, height) = self.screen;
        let is_rtl = self.settings.direction == Direction::RightToLeft;
        let is_zoomed = self.zoom > 1.0;
        match press {
            Press::Up | Press::Down => {
                let sign = if press == Press::Down { 1.0 } else { -1.0 };
                let moved = self.scroll(0.0, sign * STEP * height);
                // Beyond the edge is the next page, but not when looking around in this one.
                if !moved && !is_zoomed && !self.is_strip() {
                    self.turn(sign > 0.0);
                } else if !moved && sign > 0.0 && self.is_strip() {
                    self.overlay = Some(Overlay::End(0));
                }
            }
            Press::Left | Press::Right => {
                let right = press == Press::Right;
                let (left_way, right_way) = self.ways().0;
                if right_way - left_way >= 1.0 {
                    let sign = if right { 1.0 } else { -1.0 };
                    self.scroll(sign * STEP * width, 0.0);
                } else {
                    self.turn(right != is_rtl);
                }
            }
            Press::TurnLeft => self.turn(is_rtl),
            Press::TurnRight => self.turn(!is_rtl),
            Press::Forward => {
                if !self.scroll(0.0, READ_ON * height) {
                    self.turn(true);
                }
            }
            Press::ZoomIn => {
                let larger = ZOOMS.iter().find(|zoom| **zoom > self.zoom * 1.01);
                self.zoom_to(larger.map_or(self.zoom, |zoom| *zoom));
            }
            Press::ZoomOut => {
                let smaller = ZOOMS.iter().rfind(|zoom| **zoom < self.zoom * 0.99);
                self.zoom_to(smaller.map_or(self.zoom, |zoom| *zoom));
            }
            Press::Back if is_zoomed => self.zoom_to(1.0),
            Press::Back => return Some(Request::Leave),
            Press::Menu => self.overlay = Some(Overlay::Menu(0)),
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => self.jump(press),
            Press::Pick(_) | Press::Step { .. } => {}
        }
        None
    }

    fn press_in_menu(&mut self, row: usize, press: Press) -> Option<Request> {
        let rows = menu::rows(&self.settings);
        let (row, ahead) = match press {
            Press::Up => {
                self.overlay = Some(Overlay::Menu(row.saturating_sub(1)));
                return None;
            }
            Press::Down => {
                self.overlay = Some(Overlay::Menu((row + 1).min(rows.len() - 1)));
                return None;
            }
            Press::Back | Press::Menu => {
                self.overlay = None;
                return None;
            }
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => {
                self.jump(press);
                return None;
            }
            Press::Left => (row, false),
            Press::Right => (row, true),
            Press::Forward if rows.get(row) == Some(&Row::Page) => {
                self.overlay = None;
                return None;
            }
            Press::Forward => (row, true),
            Press::Pick(row) => (row, true),
            Press::Step { row, ahead } => (row, ahead),
            Press::TurnLeft | Press::TurnRight | Press::ZoomIn | Press::ZoomOut => return None,
        };
        let chosen = *rows.get(row)?;
        self.overlay = Some(Overlay::Menu(row));
        if chosen == Row::Page {
            // To the right is always ahead, as on the bar that shows it.
            let at = if ahead {
                (self.at + 1).min(self.spreads.len().saturating_sub(1))
            } else {
                self.at.saturating_sub(1)
            };
            self.enter(at, true);
            return None;
        }
        Some(Request::Change(chosen.step(&self.settings, ahead)))
    }

    fn jump(&mut self, press: Press) {
        let last = self.sizes.len().saturating_sub(1);
        let page = match press {
            Press::JumpBack => self.page().saturating_sub(JUMP),
            Press::JumpAhead => (self.page() + JUMP).min(last),
            Press::Last => last,
            _ => 0,
        };
        self.go_to(page);
    }

    /// Shows the page that is this share of the way through.
    pub fn go_to_share(&mut self, share: f32) {
        let last = self.sizes.len().saturating_sub(1);
        self.go_to((share.clamp(0.0, 1.0) * last as f32).round() as usize);
    }

    /// Goes on scrolling and zooming for so many seconds, while `held` is. To be called for
    /// every frame, as long as something [moves](Self::is_moving) or is held.
    pub fn tick(&mut self, time: f32, held: Option<Press>) {
        self.hold(time, held.filter(|_| self.overlay.is_none()));
        if self.is_zooming() {
            let step = self.zooming.go_on(time, 0.0005);
            self.set_scale(if self.zooming.is_over() {
                self.zoom
            } else {
                self.scale * step.exp()
            });
        }
        let ((left, right), (up, down)) = self.ways();
        let go_on = |glide: &mut Glide, offset: &mut f32, (back, ahead): (f32, f32)| {
            let step = glide.go_on(time, 0.5);
            let possible = step.clamp(back.min(ahead), ahead);
            if possible != step {
                *glide = Glide::default();
            }
            *offset += possible;
        };
        go_on(&mut self.glide.0, &mut self.offset.0, (left, right));
        go_on(&mut self.glide.1, &mut self.offset.1, (up, down));
        self.normalize();
    }

    /// Has what is held go on, and what is no longer held come to rest.
    fn hold(&mut self, time: f32, held: Option<Press>) {
        if self.held.map(|(press, _)| press) != held {
            let before = self.held.take().filter(|(_, time)| *time > HOLD_AFTER);
            match before.map(|(press, _)| press) {
                Some(Press::ZoomIn | Press::ZoomOut) => {
                    self.zooming.slow_down();
                    let zoom = self.scale * self.zooming.way.exp();
                    self.zoom_to(if zoom < NEARLY { 1.0 } else { zoom });
                }
                Some(_) => {
                    self.glide.0.slow_down();
                    self.glide.1.slow_down();
                }
                None => {}
            }
            self.held = held.map(|press| (press, 0.0));
        }
        let Some((press, so_far)) = &mut self.held else {
            return;
        };
        *so_far += time;
        let (press, so_far) = (*press, *so_far - HOLD_AFTER);
        if so_far <= 0.0 {
            return;
        }
        let (slow, faster, most) = HOLD_SCROLLS;
        let way = (slow + faster * so_far).min(most) * time * self.screen.1;
        match press {
            Press::Up => self.scroll(0.0, -way),
            Press::Down => self.scroll(0.0, way),
            Press::Left => self.scroll(-way, 0.0),
            Press::Right => self.scroll(way, 0.0),
            Press::ZoomIn | Press::ZoomOut => {
                let sign = if press == Press::ZoomIn { 1.0 } else { -1.0 };
                let sharp = self.sharp;
                self.zoom_to(self.zoom * (sign * HOLD_ZOOMS * time).exp());
                // Where it ends is not known yet.
                self.sharp = sharp;
                true
            }
            _ => false,
        };
    }

    pub fn is_moving(&self) -> bool {
        self.is_zooming() || !self.glide.0.is_over() || !self.glide.1.is_over()
    }

    pub fn is_zooming(&self) -> bool {
        self.scale != self.zoom
    }

    /// What is on the screen, and where.
    pub fn visible(&self) -> Vec<Placed> {
        let (width, height) = self.screen;
        if !self.is_strip() {
            return self.placed_spread(self.at, self.offset, self.scale);
        }
        let mut placed = Vec::new();
        let mut y = -self.offset.1;
        for spread in self.at..self.spreads.len() {
            if y >= height || placed.len() == SLOTS / 2 {
                break;
            }
            let size = self.size_of(spread);
            let x = self.even(lead(size.0, width, self.offset.0), self.scale);
            for leaf in &self.spreads[spread] {
                placed.push(Placed {
                    leaf: *leaf,
                    x,
                    y: self.even(y, self.scale),
                    width: size.0,
                    height: size.1,
                });
            }
            y += size.1;
        }
        placed
    }

    /// Everything to have ready, what is needed first before the rest, in the size it will have.
    pub fn wanted(&self) -> Vec<Placed> {
        let shown = if self.is_strip() {
            self.visible().len().max(1)
        } else {
            1
        };
        let first_after = self.at + shown;
        let after = first_after..(first_after + AHEAD).min(self.spreads.len());
        let before = self.at.saturating_sub(BEHIND)..self.at;
        let wanted = (self.at..first_after).chain(after).chain(before.rev());
        let place = |spread| self.placed_spread(spread, (0.0, 0.0), self.sharp);
        wanted.flat_map(place).collect()
    }

    /// The part of its page a `leaf` shows.
    pub fn region(&self, leaf: Leaf) -> Region {
        let crop = self.crops.get(&leaf.page).filter(|_| self.settings.crop);
        let whole = || whole(self.sizes[leaf.page]);
        half_of(crop.copied().unwrap_or_else(whole), leaf.half)
    }

    /// Whether the borders of `page` are to be cut off but not known yet.
    pub fn lacks_crop(&self, page: usize) -> bool {
        self.settings.crop && !self.crops.contains_key(&page)
    }

    fn is_strip(&self) -> bool {
        self.settings.direction == Direction::Strip
    }

    fn spread(&self) -> &[Leaf] {
        self.spreads.get(self.at).map_or(&[], Vec::as_slice)
    }

    /// Works out the spreads anew, and shows the one with this `page`.
    fn arrange(&mut self, page: usize) {
        let room = self.screen.0 > self.screen.1;
        self.spreads = spreads(&self.sizes, &self.settings, room);
        self.go_to(page);
    }

    fn go_to(&mut self, page: usize) {
        let has = |spread: &Spread| spread.iter().any(|leaf| leaf.page == page);
        let at = self.spreads.iter().position(has).unwrap_or(0);
        self.enter(at, true);
    }

    /// Shows a spread from where reading it begins, or from its end.
    fn enter(&mut self, at: usize, from_start: bool) {
        self.at = at;
        self.glide = Default::default();
        self.zooming = Glide::default();
        self.scale = self.zoom;
        self.sharp = self.zoom;
        self.offset = (0.0, 0.0);
        if self.is_strip() {
            // As it was, so that a column wider than the screen is not lost sight of.
            let (width, _) = self.size_of(at);
            self.offset.0 = ((width - self.screen.0) / 2.0).max(0.0);
        } else {
            let (_, (_, below)) = self.ways();
            let ((_, right), _) = self.ways();
            let is_rtl = self.settings.direction == Direction::RightToLeft;
            self.offset.0 = if is_rtl == from_start { right } else { 0.0 };
            self.offset.1 = if from_start { 0.0 } else { below };
        }
        self.stay_inside();
    }

    /// Shows the next spread or the one before, or what comes at the end.
    fn turn(&mut self, ahead: bool) {
        let at_end = if ahead {
            self.is_finished()
        } else {
            self.at == 0
        };
        match (ahead, at_end) {
            (true, true) => self.overlay = Some(Overlay::End(0)),
            (true, false) => self.enter(self.at + 1, true),
            // In a strip, the top of the page comes before the page before.
            (false, _) if self.is_strip() && self.offset.1 >= 1.0 => self.enter(self.at, true),
            (false, true) => {}
            (false, false) => self.enter(self.at - 1, self.is_strip()),
        }
    }

    /// Begins to scroll as far as possible of what is asked for. Returns whether that is
    /// anywhere.
    fn scroll(&mut self, x: f32, y: f32) -> bool {
        let ((left, right), (up, down)) = self.ways();
        let before = (self.glide.0.way, self.glide.1.way);
        self.glide.0.way = (before.0 + x).clamp(left.min(right), right);
        self.glide.1.way = (before.1 + y).clamp(up.min(down), down);
        let moved = |before: f32, after: f32| (before - after).abs() >= 1.0;
        moved(before.0, self.glide.0.way) || moved(before.1, self.glide.1.way)
    }

    /// How far there is to scroll from here: to the left and right, and up and down. Left and
    /// up are negative.
    fn ways(&self) -> ((f32, f32), (f32, f32)) {
        let (width, height) = self.screen;
        let size = self.size_of(self.at);
        let way = |size: f32, screen: f32, offset: f32| {
            let most = (size - screen).max(0.0);
            (-offset, most - offset)
        };
        let sideways = way(size.0, width, self.offset.0);
        if !self.is_strip() {
            return (sideways, way(size.1, height, self.offset.1));
        }
        let heights = |range: std::ops::Range<usize>| -> f32 {
            range.map(|spread| self.size_of(spread).1).sum()
        };
        let above = heights(0..self.at) + self.offset.1;
        let below = heights(self.at..self.spreads.len()) - self.offset.1 - height;
        (sideways, (-above, below.max(-above)))
    }

    /// Puts the offset back where there is something to see.
    fn stay_inside(&mut self) {
        let ((left, right), (up, down)) = self.ways();
        self.offset.0 += 0f32.clamp(left.min(right), right);
        self.offset.1 += 0f32.clamp(up.min(down), down);
        self.normalize();
        // Not further than there is something, either.
        self.scroll(0.0, 0.0);
    }

    /// In a strip, has the offset count from the page at the top of the screen.
    fn normalize(&mut self) {
        if !self.is_strip() {
            return;
        }
        while self.offset.1 < 0.0 && self.at > 0 {
            self.at -= 1;
            self.offset.1 += self.size_of(self.at).1;
        }
        while self.at + 1 < self.spreads.len() && self.offset.1 >= self.size_of(self.at).1 {
            self.offset.1 -= self.size_of(self.at).1;
            self.at += 1;
        }
    }

    /// Begins to make pages this many times larger.
    fn zoom_to(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        self.sharp = self.zoom;
        self.zooming.way = (self.zoom / self.scale).ln();
    }

    /// Makes pages this many times larger, keeping the middle of the screen where it is.
    fn set_scale(&mut self, scale: f32) {
        let ratio = scale / self.scale;
        let old = self.size_of(self.at);
        self.scale = scale;
        self.glide.0.way *= ratio;
        self.glide.1.way *= ratio;
        let middle = |size: f32, screen: f32, offset: f32| {
            let offset = if size > screen {
                offset
            } else {
                -lead(size, screen, offset)
            };
            (offset + screen / 2.0) * ratio - screen / 2.0
        };
        self.offset.0 = middle(old.0, self.screen.0, self.offset.0);
        self.offset.1 = if self.is_strip() {
            (self.offset.1 + self.screen.1 / 2.0) * ratio - self.screen.1 / 2.0
        } else {
            middle(old.1, self.screen.1, self.offset.1)
        };
        self.stay_inside();
    }

    /// A place or size in whole pixels, so that pictures are as sharp as they can be. Not on the
    /// way to another size, where it would tremble.
    fn even(&self, pixels: f32, scale: f32) -> f32 {
        if self.is_zooming() && scale == self.scale {
            pixels
        } else {
            pixels.round()
        }
    }

    /// How large a spread is.
    fn size_of(&self, spread: usize) -> (f32, f32) {
        self.size_at(spread, self.scale)
    }

    /// How large it is if it is made this many times larger.
    fn size_at(&self, spread: usize, scale: f32) -> (f32, f32) {
        let leaves = self.spreads.get(spread).map_or(&[][..], Vec::as_slice);
        let widths = self.widths_at_height_1(leaves);
        let shape: f32 = widths.iter().sum();
        if shape <= 0.0 {
            return (0.0, 0.0);
        }
        let (width, height) = self.screen;
        let base = match (self.is_strip(), self.settings.fit) {
            (true, Fit::Screen) => width.min(height) / shape,
            (false, Fit::Screen) => height.min(width / shape),
            (_, Fit::Width) => width / shape,
        };
        let height = self.even(base * scale, scale).max(1.0);
        let width = widths.iter().map(|width| self.even(width * height, scale));
        let width = width.sum();
        (width, height)
    }

    /// How wide each of these leaves is for its height.
    fn widths_at_height_1(&self, leaves: &[Leaf]) -> Vec<f32> {
        let shapes = leaves.iter().map(|leaf| {
            let region = self.region(*leaf);
            region.width as f32 / region.height as f32
        });
        shapes.collect()
    }

    /// The leaves of a spread on the screen, if it is scrolled by `offset` and this many times
    /// larger.
    fn placed_spread(&self, spread: usize, offset: (f32, f32), scale: f32) -> Vec<Placed> {
        let leaves = self.spreads.get(spread).map_or(&[][..], Vec::as_slice);
        let size = self.size_at(spread, scale);
        let mut x = self.even(lead(size.0, self.screen.0, offset.0), scale);
        let y = self.even(lead(size.1, self.screen.1, offset.1), scale);
        let widths = self.widths_at_height_1(leaves);
        let mut leaves: Vec<_> = leaves.iter().zip(widths).collect();
        if self.settings.direction == Direction::RightToLeft {
            leaves.reverse();
        }
        let place = |(leaf, width): (&Leaf, f32)| {
            let placed = Placed {
                leaf: *leaf,
                x,
                y,
                width: self.even(width * size.1, scale),
                height: size.1,
            };
            x += placed.width;
            placed
        };
        leaves.into_iter().map(place).collect()
    }
}

/// Where something of a `size` begins on a screen: in the middle, or before it if it is too
/// large and scrolled.
fn lead(size: f32, screen: f32, offset: f32) -> f32 {
    if size <= screen {
        (screen - size) / 2.0
    } else {
        -offset
    }
}

#[cfg(test)]
mod tests {
    use Press::{
        Back, Down, First, Forward, JumpAhead, Last, Left, Menu, Right, TurnLeft, Up, ZoomIn,
        ZoomOut,
    };

    use super::*;

    const TALL: Size = Size {
        width: 200,
        height: 300,
    };
    const SCREEN: (f32, f32) = (1600.0, 900.0);

    fn reader(count: usize, settings: Settings) -> Reader {
        Reader::new(vec![TALL; count], 0, settings, SCREEN, true)
    }

    fn one_page() -> Settings {
        Settings {
            two_pages: false,
            ..Settings::default()
        }
    }

    fn strip() -> Settings {
        Settings {
            direction: Direction::Strip,
            ..Settings::default()
        }
    }

    const FRAME: f32 = 1.0 / 60.0;

    fn settle(reader: &mut Reader) {
        while reader.is_moving() {
            reader.tick(FRAME, None);
        }
    }

    /// Presses these and lets everything come to rest.
    fn press(reader: &mut Reader, presses: &[Press]) -> Option<Request> {
        let mut request = None;
        for one in presses {
            request = reader.press(*one);
            settle(reader);
        }
        request
    }

    /// Where everything on the screen is: page, x, y, width and height.
    fn shown(reader: &Reader) -> Vec<(usize, i32, i32, i32, i32)> {
        let visible = reader.visible().into_iter();
        let shown = visible.map(|placed| {
            let [x, y, width, height] =
                [placed.x, placed.y, placed.width, placed.height].map(|n| n as i32);
            (placed.leaf.page, x, y, width, height)
        });
        shown.collect()
    }

    #[test]
    fn two_pages_lie_side_by_side_in_the_middle() {
        let mut reader = reader(5, Settings::default());
        assert_eq!(shown(&reader), [(0, 500, 0, 600, 900)]);
        press(&mut reader, &[Right]);
        let both = [(1, 200, 0, 600, 900), (2, 800, 0, 600, 900)];
        assert_eq!(shown(&reader), both);
        assert_eq!((reader.page(), reader.last_page()), (1, 2));

        reader.set_settings(Settings {
            direction: Direction::RightToLeft,
            ..Settings::default()
        });
        let both = [(2, 200, 0, 600, 900), (1, 800, 0, 600, 900)];
        assert_eq!(shown(&reader), both);
        press(&mut reader, &[Left]);
        assert_eq!(reader.page(), 3);
        press(&mut reader, &[Right, TurnLeft]);
        assert_eq!(reader.page(), 3);
    }

    #[test]
    fn a_screen_that_is_upright_has_room_for_one_page() {
        let mut reader = reader(5, Settings::default());
        press(&mut reader, &[Right]);
        reader.set_screen((800.0, 1200.0));
        assert_eq!(shown(&reader), [(1, 0, 0, 800, 1200)]);
        reader.set_screen(SCREEN);
        assert_eq!(shown(&reader).len(), 2);
    }

    #[test]
    fn a_page_as_wide_as_the_screen_is_scrolled_through() {
        let mut reader = reader(
            3,
            Settings {
                fit: Fit::Width,
                ..one_page()
            },
        );
        assert_eq!(shown(&reader), [(0, 0, 0, 1600, 2400)]);
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader)[0].2, -765);
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader)[0], (0, 0, -1500, 1600, 2400));
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader)[0], (1, 0, 0, 1600, 2400));
        // Going back shows where the page before ends.
        press(&mut reader, &[Up]);
        assert_eq!(shown(&reader)[0], (0, 0, -1500, 1600, 2400));
        press(&mut reader, &[Up, Down, Down]);
        assert_eq!(reader.page(), 1);
    }

    #[test]
    fn scrolling_glides_and_can_be_hurried() {
        let mut reader = reader(
            2,
            Settings {
                fit: Fit::Width,
                ..one_page()
            },
        );
        reader.press(Down);
        assert_eq!(shown(&reader)[0].2, 0);
        reader.tick(FRAME, None);
        assert!(reader.is_moving());
        let begun = shown(&reader)[0].2;
        assert!(begun < 0 && begun > -180);
        reader.press(Down);
        settle(&mut reader);
        assert_eq!(shown(&reader)[0].2, -360);
    }

    /// How far a value changes in each frame while `held` is, for so many of them.
    fn steps(
        reader: &mut Reader,
        held: Press,
        frames: usize,
        value: impl Fn(&Reader) -> f32,
    ) -> Vec<f32> {
        reader.press(held);
        let mut step = |_| {
            let before = value(reader);
            reader.tick(FRAME, Some(held));
            assert_eq!(reader.repeat(held), None);
            value(reader) - before
        };
        (0..frames).map(&mut step).collect()
    }

    #[test]
    fn what_is_held_goes_on_evenly() {
        let mut reader = reader(9, strip());
        let top = |reader: &Reader| {
            let above: f32 = (0..reader.at).map(|at| reader.size_of(at).1).sum();
            above + reader.offset.1
        };
        let steps = steps(&mut reader, Down, 90, top);
        // It never stops in between, and gets neither faster nor slower at once.
        assert!(steps.iter().all(|step| *step > 0.0), "{steps:?}");
        let jolt = steps.windows(2).map(|two| (two[1] - two[0]).abs());
        assert!(jolt.fold(0.0, f32::max) < 8.0, "{steps:?}");
        // Let go, it soon rests.
        let before = top(&reader);
        reader.tick(FRAME, None);
        settle(&mut reader);
        let after = top(&reader) - before;
        assert!(after > 0.0 && after < 0.2 * SCREEN.1, "{after}");
    }

    #[test]
    fn holding_goes_to_the_edge_and_then_turns() {
        let mut reader = reader(
            2,
            Settings {
                fit: Fit::Width,
                ..one_page()
            },
        );
        reader.press(Down);
        let mut frames = 0;
        while reader.page() == 0 {
            assert!(shown(&reader)[0].2 >= -1500);
            reader.tick(FRAME, Some(Down));
            reader.repeat(Down);
            frames += 1;
        }
        assert!((60..120).contains(&frames), "{frames} frames");
        assert_eq!(shown(&reader)[0], (1, 0, 0, 1600, 2400));
    }

    #[test]
    fn a_wheel_scrolls_by_the_pixel() {
        let settings = Settings {
            fit: Fit::Width,
            ..one_page()
        };
        let mut reader = reader(2, settings);
        assert!(!reader.turn_wheel(0.0, -5.0), "there is nothing above");
        for _ in 0..4 {
            assert!(reader.turn_wheel(0.0, 5.0));
        }
        settle(&mut reader);
        assert_eq!(shown(&reader)[0].2, -60);
        assert!(reader.turn_wheel(0.0, 6000.0));
        settle(&mut reader);
        assert_eq!(shown(&reader)[0].2, -1500);
        assert!(!reader.turn_wheel(0.0, 60.0));
    }

    #[test]
    fn zooming_glides_and_pictures_are_made_for_its_end() {
        let mut reader = reader(3, one_page());
        reader.press(ZoomIn);
        reader.tick(FRAME, None);
        let width = reader.visible()[0].width;
        assert!(width > 600.0 && width < 750.0);
        assert_eq!(reader.wanted()[0].width, 750.0);
        // The middle stays where it is all the time.
        while reader.is_moving() {
            let page = reader.visible()[0];
            assert!((page.x + page.width / 2.0 - 800.0).abs() < 0.1);
            assert!((page.y + page.height / 2.0 - 450.0).abs() < 0.1);
            reader.tick(FRAME, None);
        }
        assert_eq!(shown(&reader), [(0, 425, -113, 750, 1125)]);

        // Held, it goes on evenly, and stays at any size.
        let scale = |reader: &Reader| reader.scale.ln();
        let steps = steps(&mut reader, ZoomIn, 40, scale);
        assert!(steps.iter().all(|step| *step > 0.0), "{steps:?}");
        assert_eq!(reader.wanted()[0].width, 900.0, "none on the way");
        reader.tick(FRAME, None);
        settle(&mut reader);
        assert!(!ZOOMS.contains(&reader.scale));
        assert_eq!(reader.wanted()[0].width, reader.visible()[0].width);
        press(&mut reader, &[Back]);
        assert_eq!(shown(&reader), [(0, 500, 0, 600, 900)]);
    }

    #[test]
    fn zooming_keeps_the_middle_and_directions_look_around() {
        let mut reader = reader(3, one_page());
        press(&mut reader, &[ZoomIn, ZoomIn, ZoomIn]);
        assert_eq!(shown(&reader), [(0, 200, -450, 1200, 1800)]);
        press(&mut reader, &[ZoomIn, ZoomIn]);
        assert_eq!(shown(&reader), [(0, -100, -900, 1800, 2700)]);
        press(
            &mut reader,
            &[Right, Right, Down, Down, Down, Down, Down, Down],
        );
        assert_eq!(shown(&reader), [(0, -200, -1800, 1800, 2700)]);
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader), [(1, 0, 0, 1800, 2700)]);
        assert_eq!(press(&mut reader, &[Back]), None);
        assert_eq!(shown(&reader), [(1, 500, 0, 600, 900)]);
        assert_eq!(press(&mut reader, &[ZoomOut, Back]), Some(Request::Leave));
    }

    #[test]
    fn a_strip_goes_on_from_page_to_page() {
        let mut reader = reader(3, strip());
        assert_eq!(shown(&reader), [(0, 350, 0, 900, 1350)]);
        press(&mut reader, &[Forward]);
        let both = [(0, 350, -765, 900, 1350), (1, 350, 585, 900, 1350)];
        assert_eq!(shown(&reader), both);
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader)[0], (1, 350, -180, 900, 1350));
        press(&mut reader, &[Left]);
        assert_eq!(shown(&reader)[0], (1, 350, 0, 900, 1350));
        press(&mut reader, &[Left]);
        assert_eq!(shown(&reader)[0], (0, 350, 0, 900, 1350));
        press(&mut reader, &[Last]);
        assert_eq!(shown(&reader)[0], (2, 350, 0, 900, 1350));
        assert!(!reader.is_finished());
        press(&mut reader, &[Forward]);
        assert_eq!(shown(&reader)[0], (2, 350, -450, 900, 1350));
        assert!(reader.is_finished());
        press(&mut reader, &[Up]);
        assert!(!reader.is_finished());
        press(&mut reader, &[Down, Down]);
        assert_eq!(reader.overlay(), Some(Overlay::End(0)));
        press(&mut reader, &[Back, First, Up, Up]);
        assert_eq!(shown(&reader)[0], (0, 350, 0, 900, 1350));
    }

    #[test]
    fn a_strip_shorter_than_the_screen_stays_put() {
        let mut reader = Reader::new(
            vec![Size {
                width: 300,
                height: 100,
            }],
            0,
            strip(),
            SCREEN,
            false,
        );
        assert!(reader.is_finished());
        press(&mut reader, &[Up]);
        assert_eq!(shown(&reader), [(0, 350, 0, 900, 300)]);
        press(&mut reader, &[Down]);
        assert_eq!(reader.overlay(), Some(Overlay::End(0)));
    }

    #[test]
    fn at_the_end_there_is_the_next_comic() {
        let mut reader = reader(3, Settings::default());
        press(&mut reader, &[Right]);
        assert!(reader.is_finished());
        // Holding a direction neither opens nor closes anything.
        assert_eq!(press(&mut reader, &[Right, Right, Right, Right]), None);
        assert_eq!(reader.overlay(), Some(Overlay::End(1)));
        assert_eq!(press(&mut reader, &[Forward]), Some(Request::Leave));
        let next = press(&mut reader, &[Left, Forward]);
        assert_eq!(next, Some(Request::NextComic));
        assert_eq!(press(&mut reader, &[Back]), None);
        assert_eq!((reader.overlay(), reader.page()), (None, 1));

        let mut last = Reader::new(vec![TALL], 0, one_page(), SCREEN, false);
        let request = press(&mut last, &[Forward, Forward]);
        assert_eq!(request, Some(Request::Leave));
    }

    #[test]
    fn the_menu_goes_to_pages_and_asks_for_changes() {
        let mut reader = reader(30, Settings::default());
        press(&mut reader, &[Menu, Right, Right]);
        assert_eq!(reader.page(), 3);
        press(&mut reader, &[JumpAhead]);
        assert_eq!(reader.page(), 13);
        let Some(Request::Change(change)) = press(&mut reader, &[Down, Right]) else {
            panic!("nothing to change");
        };
        assert_eq!(change.direction, Some(Direction::RightToLeft));
        reader.set_settings(change.settings());
        assert_eq!(reader.page(), 13);
        // The row in focus is gone with this.
        press(
            &mut reader,
            &[Down, Down, Down, Down, Down, Down, Down, Down],
        );
        reader.set_settings(strip());
        assert_eq!(reader.overlay(), Some(Overlay::Menu(5)));
        press(&mut reader, &[Back]);
        assert_eq!(reader.overlay(), None);
        reader.go_to_share(1.0);
        assert_eq!(reader.page(), 29);
        reader.go_to_share(0.5);
        assert_eq!(reader.page(), 15);
    }

    #[test]
    fn cropped_pages_are_shown_larger() {
        let settings = Settings {
            crop: true,
            ..one_page()
        };
        let mut reader = reader(3, settings);
        assert!(reader.lacks_crop(0));
        reader.set_crop(
            0,
            Region {
                x: 50,
                y: 0,
                width: 100,
                height: 300,
            },
        );
        assert!(!reader.lacks_crop(0));
        assert_eq!(shown(&reader), [(0, 650, 0, 300, 900)]);
        reader.set_settings(one_page());
        assert_eq!(shown(&reader), [(0, 500, 0, 600, 900)]);
    }

    #[test]
    fn what_is_seen_first_is_wanted_first() {
        let mut reader = reader(12, Settings::default());
        press(&mut reader, &[Right]);
        let wanted = |reader: &Reader| -> Vec<_> {
            let wanted = reader.wanted().into_iter();
            wanted.map(|placed| placed.leaf.page).collect()
        };
        assert_eq!(wanted(&reader), [1, 2, 3, 4, 5, 6, 7, 8, 0]);
        reader.set_settings(strip());
        assert_eq!(wanted(&reader), [1, 2, 3, 4, 0]);
        let slots: Vec<_> = reader.wanted().iter().map(Placed::slot).collect();
        assert_eq!(slots, [2, 4, 6, 8, 0]);
    }
}
