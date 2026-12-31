//! Viewing: which photo shows, and where that puts it on the screen.
//!
//! Nothing here knows of files or windows. Everything is in pixels of the screen, but for a
//! [`Region`], which is in those of the photo once it is upright.

use std::collections::{HashMap, HashSet};

use hub_picture::{Glide, Region};

use crate::menu::Row;
use crate::photo::Facts;
use crate::press::Press;
use crate::slides::{Choices, Growth, Slides};
use crate::turn::Turn;

/// How many times larger photos can be made, step by step.
const ZOOMS: [f32; 7] = [1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
/// A photo smaller than the screen fills it, but its pixels do not become larger than this.
const MOST_ENLARGED: f32 = 3.0;
/// How far a direction moves, as a share of the screen.
const STEP: f32 = 0.2;
/// How many photos to jump at once.
const JUMP: usize = 10;
/// How long something is held, in seconds, before it goes on evenly instead of a step.
const HOLD_AFTER: f32 = 0.15;
/// How much of the screen is moved in a second then, how much faster that gets with every
/// second, and how fast at most.
const HOLD_MOVES: (f32, f32, f32) = (1.2, 0.6, 3.0);
/// The same for zooming, which stays as fast as it is: 1 is about 2.7 times larger.
const HOLD_ZOOMS: f32 = 1.1;
/// What is less than this much larger is not zoomed in.
const NEARLY: f32 = 1.05;
/// How much around what is in view to have in detail, as a share of the screen on each side.
const AROUND: f32 = 0.25;

/// Where something is and how large.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub struct Viewer {
    /// Which photo shows, and which one is next.
    slides: Slides,
    facts: HashMap<usize, Facts>,
    /// The quarters by which the user turned some, until the viewer is closed.
    turned: HashMap<usize, u8>,
    /// Those that the user likes, if anybody keeps that.
    favorites: Option<HashSet<usize>>,
    /// Those that are videos, of which only a picture shows here.
    clips: HashSet<usize>,
    /// Whether the user wants the one that shows played.
    wants_clip: bool,
    screen: (f32, f32),
    /// How far the left and top of the photo are out of view.
    offset: (f32, f32),
    /// How far there is still to move.
    glide: (Glide, Glide),
    /// How many times larger than the screen the photo is to be...
    zoom: f32,
    /// ...and is now, on the way there. That is even in powers.
    scale: f32,
    zooming: Glide,
    /// What is held, and for how many seconds.
    held: Option<(Press, f32)>,
    /// The row of the menu that has focus, while that is open.
    menu: Option<usize>,
}

impl Viewer {
    /// Shows `count` photos, of which there is at least one, beginning with the one `at`.
    pub fn new(count: usize, at: usize, screen: (f32, f32)) -> Self {
        Self {
            slides: Slides::new(count, at),
            facts: HashMap::new(),
            turned: HashMap::new(),
            favorites: None,
            clips: HashSet::new(),
            wants_clip: false,
            screen,
            offset: (0.0, 0.0),
            glide: Default::default(),
            zoom: 1.0,
            scale: 1.0,
            zooming: Glide::default(),
            held: None,
            menu: None,
        }
    }

    /// The photo that shows, counted from 0.
    pub fn at(&self) -> usize {
        self.slides.at
    }

    pub fn count(&self) -> usize {
        self.slides.count
    }

    /// The photos to have ready, the one that shows first.
    pub fn wanted(&self) -> impl Iterator<Item = usize> + use<> {
        let (at, count) = (Some(self.slides.at), self.slides.count);
        let after = |far: usize| at.map(|at| at + far).filter(|at| *at < count);
        let before = self.slides.at.checked_sub(1);
        // One may still fade while the next is due.
        let fading = self.slides.before.map(|before| before.photo);
        let next = self.slides.beside(true).filter(|_| self.is_running());
        let wanted = [at, fading, next, after(1), before, after(2)];
        let has_been = move |index: usize| wanted[..index].contains(&wanted[index]);
        let wanted = wanted.into_iter().enumerate();
        wanted.filter_map(move |(index, photo)| photo.filter(|_| !has_been(index)))
    }

    /// Whether there is a slideshow.
    pub fn is_running(&self) -> bool {
        self.slides.is_on()
    }

    /// Takes in which photos are favorites, if anybody keeps them.
    pub fn set_favorites(&mut self, favorites: Option<HashSet<usize>>) {
        self.favorites = favorites;
    }

    /// Whether the photo that shows is one, if anybody knows.
    pub fn is_favorite(&self) -> Option<bool> {
        Some(self.favorites.as_ref()?.contains(&self.slides.at))
    }

    /// Takes in which photos are videos.
    pub fn set_clips(&mut self, clips: HashSet<usize>) {
        self.clips = clips;
    }

    pub fn is_clip(&self, photo: usize) -> bool {
        self.clips.contains(&photo)
    }

    /// Whether the video that shows is to be played now: the user wants it, or a slideshow came to
    /// it, which has its photos in this order then.
    pub fn clip_to_play(&self) -> Option<Option<Vec<usize>>> {
        if !self.is_clip(self.slides.at) {
            return None;
        }
        if self.wants_clip {
            return Some(None);
        }
        let is_there = self.is_running() && self.slides.before.is_none() && self.menu.is_none();
        is_there.then(|| Some(self.slides.order().to_vec()))
    }

    /// Goes on with a slideshow after the video that shows, which was played.
    pub fn go_on(&mut self, order: Vec<usize>) {
        self.slides.go_on(order);
    }

    fn toggle_favorite(&mut self) {
        let at = self.slides.at;
        if let Some(favorites) = &mut self.favorites
            && !favorites.remove(&at)
        {
            favorites.insert(at);
        }
    }

    /// The rows of the menu there are.
    pub fn rows(&self) -> impl Iterator<Item = Row> + use<> {
        Row::all(self.favorites.is_some())
    }

    /// How the user likes it.
    pub fn choices(&self) -> Choices {
        self.slides.choices
    }

    pub fn set_choices(&mut self, choices: Choices) {
        self.slides.choices = choices;
    }

    /// Begins a slideshow with the photo that shows, or from the first one on if that is the last.
    pub fn start(&mut self) {
        self.zoom_to(1.0);
        self.slides.start();
        if self.slides.beside(true).is_none() {
            self.show(self.slides.first());
        }
    }

    /// Never shows this one in a slideshow.
    pub fn leave_out(&mut self, photo: usize) {
        self.slides.leave_out(photo);
    }

    /// The photo that comes next in the slideshow.
    pub fn upcoming(&self) -> Option<usize> {
        self.slides.beside(true).filter(|_| self.is_running())
    }

    /// Goes on with the slideshow for so many seconds, and with what is left of it after its end.
    /// It waits while it `is_held`, or for the menu.
    pub fn play(&mut self, time: f32, is_held: bool) {
        let is_held = is_held || self.menu.is_some() || self.is_zooming();
        self.slides.tick(time, is_held);
    }

    /// Whether it is time for the next photo.
    pub fn is_due(&self) -> bool {
        self.slides.is_due()
    }

    /// Fades into the next photo, or ends the slideshow if there is none.
    pub fn go_ahead(&mut self) {
        match self.upcoming() {
            Some(next) => {
                self.rest();
                self.slides.fade_to(next);
            }
            None => self.slides.stop(),
        }
    }

    /// Where the frame is around the photo that shows: what is outside of it is not seen. A photo
    /// that grows does so in its frame.
    pub fn frame(&self) -> Option<Placed> {
        if self.grows() {
            return self.in_the_middle(self.slides.at, 1.0);
        }
        let placed = self.placed()?;
        let inside = |at: f32, size: f32, screen: f32| {
            let from = at.max(0.0);
            (from, (at + size).min(screen) - from)
        };
        let (x, width) = inside(placed.x, placed.width, self.screen.0);
        let (y, height) = inside(placed.y, placed.height, self.screen.1);
        Some(Placed {
            x,
            y,
            width,
            height,
        })
    }

    /// The photo that fades: where it is and its frame, and how far the next one is there, from 0
    /// to 1.
    pub fn fading(&self) -> Option<(Option<(Placed, Placed)>, f32)> {
        let before = self.slides.before?;
        let placed = self.in_the_middle(before.photo, before.growth.by);
        let frame = self.in_the_middle(before.photo, 1.0);
        Some((placed.zip(frame), before.share()))
    }

    pub fn facts(&self, photo: usize) -> Option<&Facts> {
        self.facts.get(&photo)
    }

    pub fn set_facts(&mut self, photo: usize, facts: Facts) {
        self.facts.insert(photo, facts);
    }

    /// The quarters by which the user turned the one that shows.
    pub fn quarters(&self) -> u8 {
        self.turned.get(&self.slides.at).copied().unwrap_or(0)
    }

    /// What brings a `photo` to how it is shown, once there are facts about it.
    pub fn turn(&self, photo: usize) -> Option<Turn> {
        let quarters = self.turned.get(&photo).copied().unwrap_or(0);
        Some(self.facts.get(&photo)?.turn.and(quarters))
    }

    /// The size of a `photo` as it is shown, in its own pixels.
    pub fn size(&self, photo: usize) -> Option<(u32, u32)> {
        Some(self.turn(photo)?.size(self.facts.get(&photo)?.size))
    }

    /// The size of a `photo` on the screen without any zoom.
    pub fn fitted(&self, photo: usize) -> Option<(f32, f32)> {
        let (width, height) = self.size(photo)?;
        let (width, height) = (width as f32, height as f32);
        let by = (self.screen.0 / width).min(self.screen.1 / height);
        let by = by.min(MOST_ENLARGED);
        let side = |side: f32| (side * by).round().max(1.0);
        Some((side(width), side(height)))
    }

    /// Shows them on a screen of another size.
    pub fn set_screen(&mut self, screen: (f32, f32)) {
        if self.screen != screen {
            self.screen = screen;
            self.stay_inside();
        }
    }

    /// The row of the menu that has focus, if that is open.
    pub fn menu(&self) -> Option<usize> {
        self.menu
    }

    /// Does what the user pressed. Returns whether they want to leave.
    pub fn press(&mut self, press: Press) -> bool {
        match self.menu {
            Some(row) => self.press_in_menu(row, press),
            None => return self.press_on_photo(press),
        }
        false
    }

    /// The same for something that is held and comes again. What moves meanwhile is up to
    /// [`tick`](Self::tick).
    pub fn repeat(&mut self, press: Press) -> bool {
        let moves = match press {
            Press::ZoomIn | Press::ZoomOut => true,
            Press::Up | Press::Down | Press::Left | Press::Right => self.is_zoomed(),
            _ => false,
        };
        if moves && self.menu.is_none() {
            return false;
        }
        self.press(press)
    }

    fn press_on_photo(&mut self, press: Press) -> bool {
        let (width, height) = self.screen;
        match press {
            Press::Up if self.is_zoomed() => self.shift(0.0, -STEP * height),
            Press::Down if self.is_zoomed() => self.shift(0.0, STEP * height),
            Press::Left if self.is_zoomed() => self.shift(-STEP * width, 0.0),
            Press::Right if self.is_zoomed() => self.shift(STEP * width, 0.0),
            Press::Left | Press::Previous => self.show_beside(false),
            Press::Right | Press::Next => self.show_beside(true),
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => self.jump(press),
            // There is only a small picture of it.
            Press::ZoomIn if self.is_clip(self.slides.at) => {}
            Press::ZoomIn => {
                self.slides.stop();
                // From the size it has just now.
                let growth = std::mem::replace(&mut self.slides.growth, Growth::NONE);
                self.scale *= growth.by;
                let larger = ZOOMS.iter().find(|zoom| **zoom > self.zoom * 1.01);
                self.zoom_to(larger.map_or(self.zoom, |zoom| *zoom));
            }
            Press::ZoomOut => {
                let smaller = ZOOMS.iter().rfind(|zoom| **zoom < self.zoom * 0.99);
                self.zoom_to(smaller.map_or(self.zoom, |zoom| *zoom));
            }
            Press::Back if self.is_zoomed() => self.zoom_to(1.0),
            Press::Back => return true,
            Press::Menu => self.menu = Some(0),
            Press::Favorite => self.toggle_favorite(),
            Press::Confirm if self.is_running() => self.slides.stop(),
            Press::Confirm if self.is_clip(self.slides.at) => self.wants_clip = true,
            Press::Confirm => self.start(),
            Press::Up | Press::Down | Press::Pick(_) | Press::Step { .. } => {}
        }
        false
    }

    fn press_in_menu(&mut self, row: usize, press: Press) {
        let (row, ahead) = match press {
            Press::Up => return self.menu = Some(row.saturating_sub(1)),
            Press::Down => return self.menu = Some((row + 1).min(self.rows().count() - 1)),
            Press::Back | Press::Menu => return self.menu = None,
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => {
                return self.jump(press);
            }
            Press::Left => (row, false),
            Press::Right => (row, true),
            Press::Favorite => return self.toggle_favorite(),
            Press::Confirm if self.rows().nth(row) == Some(Row::Photo) => return self.menu = None,
            Press::Confirm => (row, true),
            Press::Pick(row) => (row, true),
            Press::Step { row, ahead } => (row, ahead),
            Press::Previous | Press::Next | Press::ZoomIn | Press::ZoomOut => return,
        };
        let Some(chosen) = self.rows().nth(row) else {
            return;
        };
        self.menu = Some(row);
        match chosen {
            Row::Photo => self.show_beside(ahead),
            Row::Favorite => self.toggle_favorite(),
            Row::Rotate => {
                let quarters = (self.quarters() + if ahead { 1 } else { 3 }) % 4;
                self.turned.insert(self.slides.at, quarters);
                self.rest();
            }
            Row::Slideshow if self.is_running() => self.slides.stop(),
            Row::Slideshow => {
                self.menu = None;
                self.start();
            }
            Row::Seconds => self.slides.choices.step_seconds(ahead),
            Row::Shuffle => {
                self.slides.choices.shuffle ^= true;
                self.slides.arrange();
            }
            Row::Repeat => self.slides.choices.repeat ^= true,
        }
    }

    fn jump(&mut self, press: Press) {
        self.show(match press {
            Press::JumpBack => self.slides.at.saturating_sub(JUMP),
            Press::JumpAhead => self.slides.at + JUMP,
            Press::Last => self.slides.count - 1,
            _ => 0,
        });
    }

    /// Shows the photo that is this share of the way through.
    pub fn go_to_share(&mut self, share: f32) {
        let last = (self.slides.count - 1) as f32;
        self.show((share.clamp(0.0, 1.0) * last).round() as usize);
    }

    /// Shows the photo after this one or before it, as the slideshow has them if there is one.
    fn show_beside(&mut self, ahead: bool) {
        if self.is_running() {
            if let Some(photo) = self.slides.beside(ahead) {
                self.show(photo);
            }
        } else if ahead {
            self.show(self.slides.at + 1);
        } else {
            self.show(self.slides.at.saturating_sub(1));
        }
    }

    /// Shows a `photo`, or the last one if there are not so many.
    fn show(&mut self, photo: usize) {
        let photo = photo.min(self.slides.count - 1);
        if photo != self.slides.at {
            self.slides.go_to(photo);
            self.rest();
        }
    }

    /// Shows all of the photo, at once.
    fn rest(&mut self) {
        self.offset = (0.0, 0.0);
        self.glide = Default::default();
        self.zooming = Glide::default();
        self.zoom = 1.0;
        self.scale = 1.0;
    }

    /// Moves what is in view by so many pixels at once, as with a mouse that is dragged.
    pub fn drag(&mut self, x: f32, y: f32) {
        self.glide = Default::default();
        self.offset.0 -= x;
        self.offset.1 -= y;
        self.stay_inside();
    }

    /// Goes on moving and zooming for so many seconds, while `held` is. To be called for every
    /// frame, as long as something [moves](Self::is_moving) or is held.
    pub fn tick(&mut self, time: f32, held: Option<Press>) {
        self.hold(time, held.filter(|_| self.menu.is_none()));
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
        let (slow, faster, most) = HOLD_MOVES;
        let way = (slow + faster * so_far).min(most) * time * self.screen.1;
        match press {
            Press::Up => self.shift(0.0, -way),
            Press::Down => self.shift(0.0, way),
            Press::Left => self.shift(-way, 0.0),
            Press::Right => self.shift(way, 0.0),
            Press::ZoomIn if self.is_clip(self.slides.at) => {}
            Press::ZoomIn => self.zoom_to(self.zoom * (HOLD_ZOOMS * time).exp()),
            Press::ZoomOut => self.zoom_to(self.zoom * (-HOLD_ZOOMS * time).exp()),
            _ => {}
        }
    }

    pub fn is_moving(&self) -> bool {
        self.is_settling() || (self.is_running() && self.menu.is_none())
    }

    /// Whether something moves that comes to rest by itself.
    pub fn is_settling(&self) -> bool {
        self.slides.is_settling()
            || self.is_zooming()
            || !self.glide.0.is_over()
            || !self.glide.1.is_over()
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoom > 1.0
    }

    fn is_zooming(&self) -> bool {
        self.scale != self.zoom
    }

    /// Whether the photo is as large as a slideshow has it.
    fn grows(&self) -> bool {
        self.slides.growth != Growth::NONE
    }

    /// Where the photo is, once its size is known.
    pub fn placed(&self) -> Option<Placed> {
        if self.grows() {
            return self.in_the_middle(self.slides.at, self.slides.growth.by);
        }
        let (width, height) = self.fitted(self.slides.at)?;
        let (width, height) = (width * self.scale, height * self.scale);
        // In whole pixels, so that it is as sharp as it can be. Not on the way to another size,
        // where it would tremble.
        let even = |pixels: f32| {
            if self.is_zooming() {
                pixels
            } else {
                pixels.round()
            }
        };
        Some(Placed {
            x: even(lead(width, self.screen.0, self.offset.0)),
            y: even(lead(height, self.screen.1, self.offset.1)),
            width: even(width),
            height: even(height),
        })
    }

    /// Where all of a `photo` is that is so many times larger than it fits.
    fn in_the_middle(&self, photo: usize, by: f32) -> Option<Placed> {
        let (width, height) = self.fitted(photo)?;
        let (width, height) = (width * by, height * by);
        Some(Placed {
            x: (self.screen.0 - width) / 2.0,
            y: (self.screen.1 - height) / 2.0,
            width,
            height,
        })
    }

    /// The part of the photo that is in view and so much `around` it, as a share of the screen,
    /// and how many pixels of the screen one of the photo has. Nothing if all of it is in view, or
    /// while it becomes larger or smaller.
    fn part(&self, around: f32) -> Option<(Region, f32)> {
        if !self.is_zoomed() || self.is_zooming() || self.zooming_is_held() {
            return None;
        }
        let (placed, size) = (self.placed()?, self.size(self.slides.at)?);
        let by = placed.width / size.0 as f32;
        let side = |at: f32, screen: f32, size: u32| {
            let from = ((-at - around * screen) / by).floor().max(0.0) as u32;
            let to = ((screen - at + around * screen) / by).ceil().max(1.0) as u32;
            let to = to.min(size);
            let from = from.min(to.saturating_sub(1));
            (from, to - from)
        };
        let (x, width) = side(placed.x, self.screen.0, size.0);
        let (y, height) = side(placed.y, self.screen.1, size.1);
        let region = Region {
            x,
            y,
            width,
            height,
        };
        Some((region, by))
    }

    fn zooming_is_held(&self) -> bool {
        matches!(self.held, Some((Press::ZoomIn | Press::ZoomOut, time)) if time > HOLD_AFTER)
    }

    /// What is to be there in detail: the part of the photo in view, and how many pixels of the
    /// screen one of the photo has.
    pub fn in_view(&self) -> Option<(Region, f32)> {
        self.part(0.0)
    }

    /// The part to make for that, which is larger, so that it does for some way.
    pub fn to_make(&self) -> Option<(Region, f32)> {
        self.part(AROUND)
    }

    /// Begins to move as far as possible of what is asked for.
    fn shift(&mut self, x: f32, y: f32) {
        let ((left, right), (up, down)) = self.ways();
        self.glide.0.way = (self.glide.0.way + x).clamp(left.min(right), right);
        self.glide.1.way = (self.glide.1.way + y).clamp(up.min(down), down);
    }

    /// How far there is to move from here: to the left and right, and up and down. Left and up
    /// are negative.
    fn ways(&self) -> ((f32, f32), (f32, f32)) {
        let (width, height) = self.fitted(self.slides.at).unwrap_or_default();
        let way = |size: f32, screen: f32, offset: f32| {
            let most = (size * self.scale - screen).max(0.0);
            (-offset, most - offset)
        };
        (
            way(width, self.screen.0, self.offset.0),
            way(height, self.screen.1, self.offset.1),
        )
    }

    /// Puts the offset back where there is something to see.
    fn stay_inside(&mut self) {
        let ((left, right), (up, down)) = self.ways();
        self.offset.0 += 0f32.clamp(left.min(right), right);
        self.offset.1 += 0f32.clamp(up.min(down), down);
        // Not further than there is something, either.
        self.shift(0.0, 0.0);
    }

    /// Begins to make the photo this many times larger.
    fn zoom_to(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        self.zooming.way = (self.zoom / self.scale).ln();
    }

    /// Makes the photo this many times larger, keeping the middle of the screen where it is.
    fn set_scale(&mut self, scale: f32) {
        let ratio = scale / self.scale;
        let old = self.fitted(self.slides.at).unwrap_or_default();
        let old = (old.0 * self.scale, old.1 * self.scale);
        self.scale = scale;
        self.glide.0.way *= ratio;
        self.glide.1.way *= ratio;
        let middle = |size: f32, screen: f32, offset: f32| {
            (screen / 2.0 - lead(size, screen, offset)) * ratio - screen / 2.0
        };
        self.offset.0 = middle(old.0, self.screen.0, self.offset.0);
        self.offset.1 = middle(old.1, self.screen.1, self.offset.1);
        self.stay_inside();
    }
}

/// Where something of this `size` begins on the `screen`: in the middle, if there is room.
fn lead(size: f32, screen: f32, offset: f32) -> f32 {
    if size > screen {
        -offset
    } else {
        (screen - size) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo::About;

    const FRAME: f32 = 1.0 / 60.0;

    fn facts(width: u32, height: u32, orientation: u8) -> Facts {
        Facts {
            size: (width, height),
            turn: Turn::of_exif(orientation),
            about: About::default(),
        }
    }

    /// Photos of 4000x3000 on a screen of 1200x600.
    fn viewer(count: usize) -> Viewer {
        let mut viewer = Viewer::new(count, 0, (1200.0, 600.0));
        (0..count).for_each(|photo| viewer.set_facts(photo, facts(4000, 3000, 1)));
        viewer
    }

    fn settle(viewer: &mut Viewer) {
        for _ in 0..600 {
            viewer.tick(FRAME, None);
        }
        assert!(!viewer.is_moving());
    }

    fn placed(viewer: &Viewer) -> (f32, f32, f32, f32) {
        let placed = viewer.placed().unwrap();
        (placed.x, placed.y, placed.width, placed.height)
    }

    #[test]
    fn a_photo_fits_the_screen_upright() {
        let mut viewer = viewer(1);
        assert_eq!(placed(&viewer), (200.0, 0.0, 800.0, 600.0));
        viewer.set_facts(0, facts(4000, 3000, 6));
        assert_eq!(placed(&viewer), (375.0, 0.0, 450.0, 600.0));
        // A tiny one is not blown up to the whole screen.
        viewer.set_facts(0, facts(32, 24, 1));
        assert_eq!(placed(&viewer), (552.0, 264.0, 96.0, 72.0));
    }

    #[test]
    fn left_and_right_go_through_the_photos_and_end_there() {
        let mut viewer = viewer(25);
        let mut go = |press, at| {
            assert!(!viewer.press(press));
            assert_eq!(viewer.at(), at, "{press:?}");
        };
        go(Press::Left, 0);
        go(Press::Right, 1);
        go(Press::JumpAhead, 11);
        go(Press::JumpAhead, 21);
        go(Press::JumpAhead, 24);
        go(Press::Right, 24);
        go(Press::JumpBack, 14);
        go(Press::First, 0);
        go(Press::Last, 24);
        assert_eq!(viewer.wanted().collect::<Vec<_>>(), [24, 23]);
        viewer.go_to_share(0.5);
        assert_eq!(viewer.wanted().collect::<Vec<_>>(), [12, 13, 11, 14]);
        assert!(viewer.press(Press::Back));
    }

    #[test]
    fn zoomed_in_directions_look_around_in_the_photo() {
        let mut viewer = viewer(3);
        viewer.press(Press::ZoomIn);
        viewer.press(Press::ZoomIn);
        settle(&mut viewer);
        // In the middle still.
        assert_eq!(placed(&viewer), (-200.0, -300.0, 1600.0, 1200.0));
        viewer.press(Press::Right);
        settle(&mut viewer);
        assert_eq!(placed(&viewer).0, -400.0);
        viewer.press(Press::Right);
        settle(&mut viewer);
        assert_eq!(
            (viewer.at(), placed(&viewer).0),
            (0, -400.0),
            "that is the edge"
        );
        // Back is out of the zoom first, and another photo is whole.
        assert!(!viewer.press(Press::Back));
        settle(&mut viewer);
        assert_eq!(placed(&viewer), (200.0, 0.0, 800.0, 600.0));
        viewer.press(Press::ZoomIn);
        viewer.press(Press::Next);
        assert_eq!((viewer.at(), viewer.is_zoomed()), (1, false));
    }

    #[test]
    fn what_is_in_view_is_made_in_detail() {
        let mut viewer = viewer(1);
        assert_eq!(viewer.to_make(), None);
        viewer.press(Press::ZoomIn);
        viewer.press(Press::ZoomIn);
        assert_eq!(viewer.to_make(), None, "not on the way there");
        settle(&mut viewer);
        let region = |x, y, width, height| Region {
            x,
            y,
            width,
            height,
        };
        let (seen, by) = viewer.in_view().unwrap();
        assert_eq!((seen, by), (region(500, 750, 3000, 1500), 0.4));
        let (made, _) = viewer.to_make().unwrap();
        assert_eq!(made, region(0, 375, 4000, 2250));
    }

    #[test]
    fn the_menu_turns_the_photo_for_as_long_as_it_is_open() {
        let mut viewer = viewer(2);
        for press in [Press::Menu, Press::Down, Press::Right] {
            viewer.press(press);
        }
        assert_eq!((viewer.menu(), viewer.quarters()), (Some(1), 1));
        assert_eq!(placed(&viewer).2, 450.0);
        viewer.press(Press::Left);
        viewer.press(Press::Left);
        assert_eq!(viewer.quarters(), 3);
        // On the row with the photo they go to another one, which is as it was.
        viewer.press(Press::Up);
        viewer.press(Press::Right);
        assert_eq!((viewer.at(), viewer.quarters()), (1, 0));
        viewer.press(Press::Confirm);
        assert_eq!(viewer.menu(), None);
        viewer.press(Press::Left);
        assert_eq!(viewer.quarters(), 3);
        for press in [Press::Menu, Press::Pick(3), Press::Pick(4)] {
            viewer.press(press);
        }
        let choices = viewer.choices();
        assert_eq!((choices.seconds, choices.shuffle), (15, true));
        viewer.press(Press::Pick(2));
        assert!(viewer.is_running() && viewer.menu().is_none());
    }

    #[test]
    fn favorites_can_be_changed_where_somebody_keeps_them() {
        let mut viewer = viewer(2);
        viewer.press(Press::Favorite);
        assert_eq!(viewer.is_favorite(), None);
        assert!(viewer.rows().all(|row| row != Row::Favorite));
        viewer.set_favorites(Some(HashSet::from([1])));
        assert_eq!(viewer.is_favorite(), Some(false));
        viewer.press(Press::Favorite);
        assert_eq!(viewer.is_favorite(), Some(true));
        for press in [Press::Right, Press::Menu, Press::Down, Press::Confirm] {
            viewer.press(press);
        }
        assert_eq!(
            (viewer.is_favorite(), viewer.menu()),
            (Some(false), Some(1))
        );
        viewer.press(Press::Favorite);
        assert_eq!(viewer.is_favorite(), Some(true), "in the menu as well");
    }

    #[test]
    fn a_frame_is_around_what_is_seen_of_a_photo() {
        let mut viewer = viewer(2);
        let placed = viewer.placed().unwrap();
        assert_eq!(viewer.frame(), Some(placed));
        // One that grows does so in its frame.
        viewer.press(Press::Confirm);
        (0..100).for_each(|_| viewer.play(0.02, false));
        assert!(viewer.placed().unwrap().width > placed.width);
        assert_eq!(viewer.frame().unwrap().width, placed.width);
        // Zoomed in, there is one around all there is room for.
        viewer.press(Press::Confirm);
        (0..100).for_each(|_| viewer.play(0.02, false));
        for _ in 0..3 {
            viewer.press(Press::ZoomIn);
            (0..200).for_each(|_| viewer.tick(0.02, None));
        }
        let frame = viewer.frame().unwrap();
        assert_eq!((frame.x, frame.y), (0.0, 0.0));
        assert_eq!((frame.width, frame.height), viewer.screen);
    }

    #[test]
    fn a_slideshow_goes_on_by_itself() {
        let mut viewer = viewer(3);
        viewer.press(Press::Right);
        viewer.press(Press::Confirm);
        assert!(viewer.is_running() && viewer.is_moving());
        assert_eq!(viewer.wanted().collect::<Vec<_>>(), [1, 2, 0]);
        // It waits for the overlay of Hub, and for the menu.
        viewer.play(60.0, true);
        viewer.press(Press::Menu);
        viewer.play(60.0, false);
        assert!(!viewer.is_due() && !viewer.is_moving());
        viewer.press(Press::Back);
        viewer.play(8.0, false);
        assert!(viewer.is_due());
        // In the middle, and a little larger.
        let (x, _, width, _) = placed(&viewer);
        assert!(width > 840.0 && (x + width / 2.0 - 600.0).abs() < 0.01);
        viewer.go_ahead();
        viewer.play(0.6, false);
        let (before, share) = viewer.fading().unwrap();
        assert!(before.unwrap().0.width >= width && (0.4..0.6).contains(&share));
        assert_eq!((viewer.at(), viewer.upcoming()), (2, Some(0)));
        // Going through them by hand goes on from there, at once.
        viewer.press(Press::Right);
        assert_eq!((viewer.at(), viewer.fading()), (0, None));
        assert!(viewer.is_running());
        viewer.press(Press::Confirm);
        assert!(!viewer.is_running());
        viewer.play(1.0, false);
        assert_eq!(placed(&viewer), (200.0, 0.0, 800.0, 600.0));
    }

    #[test]
    fn a_video_is_played_by_somebody_else() {
        let mut viewer = viewer(3);
        viewer.set_clips(HashSet::from([1]));
        viewer.press(Press::Next);
        assert_eq!(viewer.clip_to_play(), None, "only once it is wanted");
        viewer.press(Press::ZoomIn);
        assert!(!viewer.is_zoomed());
        viewer.press(Press::Confirm);
        assert_eq!(viewer.clip_to_play(), Some(None));
        assert!(!viewer.is_running());

        let mut viewer = self::viewer(3);
        viewer.set_clips(HashSet::from([1]));
        viewer.start();
        assert_eq!(viewer.clip_to_play(), None);
        viewer.go_ahead();
        assert_eq!(viewer.clip_to_play(), None, "it fades in first");
        viewer.play(9.0, false);
        assert_eq!(viewer.clip_to_play(), Some(Some(Vec::new())));
        viewer.go_on(Vec::new());
        assert_eq!((viewer.at(), viewer.is_running()), (2, true));
    }

    #[test]
    fn a_slideshow_ends_after_the_last_photo_or_when_the_user_looks_closer() {
        let mut viewer = viewer(2);
        viewer.set_choices(Choices {
            repeat: false,
            ..Choices::default()
        });
        viewer.press(Press::Last);
        viewer.start();
        assert_eq!(viewer.at(), 0, "there is nothing after the last one");
        viewer.go_ahead();
        assert_eq!(viewer.at(), 1);
        viewer.go_ahead();
        assert!(!viewer.is_running());
        viewer.press(Press::Confirm);
        viewer.play(5.0, false);
        let before = placed(&viewer).2;
        viewer.press(Press::ZoomIn);
        assert!(!viewer.is_running());
        assert!(
            (placed(&viewer).2 - before).abs() < 0.01,
            "it does not jump"
        );
        settle(&mut viewer);
        assert_eq!(placed(&viewer).2, 1200.0);
    }

    #[test]
    fn held_buttons_go_on_and_never_leave_the_photo() {
        let mut viewer = viewer(1);
        for _ in 0..60 {
            viewer.tick(FRAME, Some(Press::ZoomIn));
        }
        assert!(viewer.is_zoomed() && viewer.to_make().is_none());
        for _ in 0..600 {
            viewer.tick(FRAME, Some(Press::Down));
        }
        settle(&mut viewer);
        let (_, y, _, height) = placed(&viewer);
        assert!((y + height - 600.0).abs() <= 1.0);
        assert!(!viewer.repeat(Press::Down) && !viewer.is_moving());
        viewer.drag(0.0, -5000.0);
        assert!((placed(&viewer).1 + height - 600.0).abs() <= 1.0);
        for _ in 0..600 {
            viewer.tick(FRAME, Some(Press::ZoomOut));
        }
        settle(&mut viewer);
        assert_eq!(placed(&viewer), (200.0, 0.0, 800.0, 600.0));
    }
}
