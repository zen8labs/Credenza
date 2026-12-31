//! Viewing: which photo shows, and where that puts it on the screen.
//!
//! Nothing here knows of files or windows. Everything is in pixels of the screen, but for a
//! [`Region`], which is in those of the photo once it is upright.

use std::collections::HashMap;

use hub_picture::{Glide, Region};

use crate::menu::Row;
use crate::photo::Facts;
use crate::press::Press;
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
    count: usize,
    at: usize,
    facts: HashMap<usize, Facts>,
    /// The quarters by which the user turned some, until the viewer is closed.
    turned: HashMap<usize, u8>,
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
            count,
            at,
            facts: HashMap::new(),
            turned: HashMap::new(),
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
        self.at
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The photos to have ready, the one that shows first.
    pub fn wanted(&self) -> impl Iterator<Item = usize> + use<> {
        let (at, count) = (Some(self.at), self.count);
        let after = |far: usize| at.map(|at| at + far).filter(|at| *at < count);
        let before = self.at.checked_sub(1);
        [at, after(1), before, after(2)].into_iter().flatten()
    }

    pub fn facts(&self, photo: usize) -> Option<&Facts> {
        self.facts.get(&photo)
    }

    pub fn set_facts(&mut self, photo: usize, facts: Facts) {
        self.facts.insert(photo, facts);
    }

    /// The quarters by which the user turned the one that shows.
    pub fn quarters(&self) -> u8 {
        self.turned.get(&self.at).copied().unwrap_or(0)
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
            Press::Left | Press::Previous => self.show(self.at.saturating_sub(1)),
            Press::Right | Press::Next => self.show(self.at + 1),
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => self.jump(press),
            Press::ZoomIn => {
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
            Press::Up | Press::Down | Press::Confirm | Press::Pick(_) | Press::Step { .. } => {}
        }
        false
    }

    fn press_in_menu(&mut self, row: usize, press: Press) {
        let (row, ahead) = match press {
            Press::Up => return self.menu = Some(row.saturating_sub(1)),
            Press::Down => return self.menu = Some((row + 1).min(Row::ALL.len() - 1)),
            Press::Back | Press::Menu => return self.menu = None,
            Press::JumpBack | Press::JumpAhead | Press::First | Press::Last => {
                return self.jump(press);
            }
            Press::Left => (row, false),
            Press::Right => (row, true),
            Press::Confirm if Row::ALL.get(row) == Some(&Row::Photo) => return self.menu = None,
            Press::Confirm => (row, true),
            Press::Pick(row) => (row, true),
            Press::Step { row, ahead } => (row, ahead),
            Press::Previous | Press::Next | Press::ZoomIn | Press::ZoomOut => return,
        };
        let Some(chosen) = Row::ALL.get(row) else {
            return;
        };
        self.menu = Some(row);
        match chosen {
            Row::Photo if ahead => self.show(self.at + 1),
            Row::Photo => self.show(self.at.saturating_sub(1)),
            Row::Rotate => {
                let quarters = (self.quarters() + if ahead { 1 } else { 3 }) % 4;
                self.turned.insert(self.at, quarters);
                self.rest();
            }
        }
    }

    fn jump(&mut self, press: Press) {
        self.show(match press {
            Press::JumpBack => self.at.saturating_sub(JUMP),
            Press::JumpAhead => self.at + JUMP,
            Press::Last => self.count - 1,
            _ => 0,
        });
    }

    /// Shows the photo that is this share of the way through.
    pub fn go_to_share(&mut self, share: f32) {
        let last = (self.count - 1) as f32;
        self.show((share.clamp(0.0, 1.0) * last).round() as usize);
    }

    /// Shows a `photo`, or the last one if there are not so many.
    fn show(&mut self, photo: usize) {
        let photo = photo.min(self.count - 1);
        if photo != self.at {
            self.at = photo;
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
            Press::ZoomIn => self.zoom_to(self.zoom * (HOLD_ZOOMS * time).exp()),
            Press::ZoomOut => self.zoom_to(self.zoom * (-HOLD_ZOOMS * time).exp()),
            _ => {}
        }
    }

    pub fn is_moving(&self) -> bool {
        self.is_zooming() || !self.glide.0.is_over() || !self.glide.1.is_over()
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoom > 1.0
    }

    fn is_zooming(&self) -> bool {
        self.scale != self.zoom
    }

    /// Where the photo is, once its size is known.
    pub fn placed(&self) -> Option<Placed> {
        let (width, height) = self.fitted(self.at)?;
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

    /// The part of the photo that is in view and so much `around` it, as a share of the screen,
    /// and how many pixels of the screen one of the photo has. Nothing if all of it is in view, or
    /// while it becomes larger or smaller.
    fn part(&self, around: f32) -> Option<(Region, f32)> {
        if !self.is_zoomed() || self.is_zooming() || self.zooming_is_held() {
            return None;
        }
        let (placed, size) = (self.placed()?, self.size(self.at)?);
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
        let (width, height) = self.fitted(self.at).unwrap_or_default();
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
        let old = self.fitted(self.at).unwrap_or_default();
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
