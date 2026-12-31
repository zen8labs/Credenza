//! A slideshow: which photo comes next and when, and how much larger the one that shows becomes
//! meanwhile.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// How many seconds a photo may stay.
const SECONDS: [u32; 6] = [3, 5, 8, 15, 30, 60];
/// How many seconds one takes to fade into the next.
pub const FADE: f32 = 1.2;
/// How much larger a photo becomes while it shows, or smaller, one after the other.
const GROWS: f32 = 0.06;
/// How fast it goes back to its size at the end.
const SETTLES: f32 = 5.0;

/// What the user chose, which stays.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Choices {
    /// How many seconds each photo stays.
    pub seconds: u32,
    pub shuffle: bool,
    /// Whether it begins anew at the end.
    pub repeat: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            seconds: 8,
            shuffle: false,
            repeat: true,
        }
    }
}

impl Choices {
    /// Has photos stay a step longer or shorter.
    pub fn step_seconds(&mut self, longer: bool) {
        let next = if longer {
            SECONDS.iter().find(|seconds| **seconds > self.seconds)
        } else {
            SECONDS.iter().rfind(|seconds| **seconds < self.seconds)
        };
        self.seconds = next.copied().unwrap_or(self.seconds);
    }
}

/// How large a photo is meanwhile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Growth {
    /// How many times larger than otherwise.
    pub by: f32,
    is_growing: bool,
}

impl Growth {
    pub const NONE: Self = Self {
        by: 1.0,
        is_growing: true,
    };

    /// That of the photo after one with this.
    fn next(self) -> Self {
        Self {
            by: if self.is_growing { 1.0 + GROWS } else { 1.0 },
            is_growing: !self.is_growing,
        }
    }

    fn go_on(&mut self, time: f32, choices: Choices) {
        let way = GROWS * time / (choices.seconds as f32 + FADE);
        let way = if self.is_growing { way } else { -way };
        self.by = (self.by + way).clamp(1.0, 1.0 + GROWS);
    }

    fn settle(&mut self, time: f32) {
        self.by = 1.0 + (self.by - 1.0) * (-SETTLES * time).exp();
        if self.by < 1.0005 {
            *self = Self::NONE;
        }
    }
}

/// The photo before, while it fades.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Before {
    pub photo: usize,
    pub growth: Growth,
    /// For how many seconds it has been fading.
    time: f32,
}

impl Before {
    /// How far the next one is there, from 0 to 1.
    pub fn share(&self) -> f32 {
        let share = (self.time / FADE).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    }
}

/// The slideshow of some photos, whether it runs or not.
pub struct Slides {
    pub count: usize,
    /// The photo that shows.
    pub at: usize,
    pub choices: Choices,
    is_on: bool,
    /// The photos in the order they come in, if that is not their own, and where that one is.
    order: Vec<usize>,
    place: usize,
    /// What cannot be shown.
    left_out: HashSet<usize>,
    /// For how many seconds the photo has been there.
    time: f32,
    pub growth: Growth,
    pub before: Option<Before>,
}

impl Slides {
    pub fn new(count: usize, at: usize) -> Self {
        Self {
            count,
            at,
            choices: Choices::default(),
            is_on: false,
            order: Vec::new(),
            place: at,
            left_out: HashSet::new(),
            time: 0.0,
            growth: Growth::NONE,
            before: None,
        }
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// Begins with the photo that shows.
    pub fn start(&mut self) {
        self.is_on = true;
        self.time = 0.0;
        self.arrange();
    }

    pub fn stop(&mut self) {
        self.is_on = false;
    }

    /// The photos in the order they come in, or nothing if that is their own.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// Begins with the one that comes after the one that shows, in an `order` that there was
    /// before. Without such a one it does not begin.
    pub fn go_on(&mut self, order: Vec<usize>) {
        self.start();
        let mut places = order.clone();
        places.sort_unstable();
        // Unless the user wants it otherwise since.
        if self.choices.shuffle && places.into_iter().eq(0..self.count) {
            self.order = order;
            self.find();
        }
        match self.beside(true) {
            Some(next) => self.go_to(next),
            None => self.stop(),
        }
    }

    /// Takes in that the user went to another photo.
    pub fn go_to(&mut self, photo: usize) {
        self.at = photo;
        self.time = 0.0;
        self.growth = Growth::NONE;
        self.before = None;
        self.find();
    }

    /// Fades into `photo`.
    pub fn fade_to(&mut self, photo: usize) {
        let (before, growth) = (self.at, self.growth);
        self.go_to(photo);
        self.growth = growth.next();
        self.before = Some(Before {
            photo: before,
            growth,
            time: 0.0,
        });
    }

    /// Makes the order anew, in which the photo that shows is the first if it is another one.
    pub fn arrange(&mut self) {
        self.order.clear();
        if self.choices.shuffle {
            self.order
                .extend((0..self.count).filter(|photo| *photo != self.at));
            fastrand::shuffle(&mut self.order);
            self.order.insert(0, self.at);
        }
        self.find();
    }

    fn find(&mut self) {
        let mut order = self.order.iter();
        let place = order.position(|photo| *photo == self.at);
        self.place = place.unwrap_or(self.at);
    }

    /// The photo that comes `ahead` or before, if there is one that can be shown.
    pub fn beside(&self, ahead: bool) -> Option<usize> {
        let (place, count) = (self.place, self.count);
        let mut places = (1..count).map_while(|far| {
            let place = if ahead {
                place + far
            } else {
                place + count - far
            };
            // Before the first or after the last one.
            let is_beyond = (place >= count) == ahead;
            (!is_beyond || self.choices.repeat).then_some(place % count)
        });
        places.find_map(|place| {
            let photo = self.order.get(place).copied().unwrap_or(place);
            (!self.left_out.contains(&photo)).then_some(photo)
        })
    }

    /// The photo that began it.
    pub fn first(&self) -> usize {
        self.order.first().copied().unwrap_or(0)
    }

    /// Never shows this one.
    pub fn leave_out(&mut self, photo: usize) {
        self.left_out.insert(photo);
    }

    /// Whether it is time for the next one.
    pub fn is_due(&self) -> bool {
        self.is_on && self.time >= self.choices.seconds as f32
    }

    /// Whether something still moves that is not up to it running.
    pub fn is_settling(&self) -> bool {
        self.before.is_some() || (!self.is_on && self.growth.by > 1.0)
    }

    /// Goes on for so many seconds. While it `is_held`, only what has begun comes to its end.
    pub fn tick(&mut self, time: f32, is_held: bool) {
        if !self.is_on {
            self.growth.settle(time);
        } else if !is_held {
            self.time += time;
            self.growth.go_on(time, self.choices);
        }
        if let Some(before) = &mut self.before {
            before.time += time;
            before.growth.go_on(time, self.choices);
            if before.time >= FADE {
                self.before = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The photos that come after the one that shows, at most `most`.
    fn following(slides: &mut Slides, most: usize) -> Vec<usize> {
        let mut photos = Vec::new();
        while photos.len() < most
            && let Some(next) = slides.beside(true)
        {
            slides.fade_to(next);
            photos.push(next);
        }
        photos
    }

    #[test]
    fn they_come_in_their_order_and_again() {
        let mut slides = Slides::new(4, 2);
        slides.start();
        assert_eq!(slides.beside(false), Some(1));
        assert_eq!(following(&mut slides, 5), [3, 0, 1, 2, 3]);
        slides.choices.repeat = false;
        assert_eq!(slides.beside(true), None);
        slides.go_to(0);
        assert_eq!(slides.beside(false), None);
        assert_eq!(following(&mut slides, 9), [1, 2, 3]);
        let mut alone = Slides::new(1, 0);
        alone.start();
        assert_eq!((alone.beside(true), alone.beside(false)), (None, None));
    }

    #[test]
    fn each_comes_once_if_they_are_shuffled() {
        let mut slides = Slides::new(50, 7);
        slides.choices.shuffle = true;
        slides.start();
        let mut photos = following(&mut slides, 49);
        assert_ne!(photos, Vec::from_iter((0..50).filter(|it| *it != 7)));
        assert_eq!(slides.beside(true), Some(7), "then it begins anew");
        assert_eq!(slides.first(), 7);
        photos.push(7);
        photos.sort_unstable();
        assert_eq!(photos, Vec::from_iter(0..50));
    }

    #[test]
    fn it_goes_on_where_it_was() {
        let mut slides = Slides::new(4, 1);
        slides.choices.shuffle = true;
        slides.go_on(vec![3, 1, 0, 2]);
        assert!(slides.is_on());
        assert_eq!((slides.at, slides.beside(true)), (0, Some(2)));
        assert_eq!(slides.order(), [3, 1, 0, 2]);
        // This is of other photos.
        slides.go_on(vec![0, 9]);
        assert_eq!(slides.order().len(), 4);
        slides.choices = Choices {
            shuffle: false,
            repeat: false,
            ..slides.choices
        };
        slides.go_to(3);
        slides.go_on(Vec::new());
        assert_eq!((slides.at, slides.is_on()), (3, false));
    }

    #[test]
    fn what_cannot_be_shown_is_left_out() {
        let mut slides = Slides::new(4, 0);
        slides.leave_out(1);
        slides.leave_out(3);
        assert_eq!(following(&mut slides, 3), [2, 0, 2]);
        slides.leave_out(0);
        assert_eq!(slides.beside(true), None);
    }

    #[test]
    fn a_photo_grows_until_the_next_one_is_there() {
        let mut slides = Slides::new(3, 0);
        slides.start();
        slides.tick(7.9, false);
        slides.tick(9.0, true);
        assert!(!slides.is_due());
        assert!((1.04..1.06).contains(&slides.growth.by));
        slides.tick(0.2, false);
        assert!(slides.is_due());
        slides.fade_to(1);
        assert!(!slides.is_due());
        assert_eq!(slides.growth.by, 1.0 + GROWS, "the next one shrinks");
        slides.tick(FADE / 2.0, false);
        assert!((slides.before.unwrap().share() - 0.5).abs() < 0.01);
        slides.tick(FADE / 2.0 + 0.01, false);
        assert_eq!(slides.before, None);
        // However long it takes until the one after it is there.
        slides.tick(100.0, false);
        assert_eq!(slides.growth.by, 1.0);
    }

    #[test]
    fn it_ends_as_if_there_had_been_none() {
        let mut slides = Slides::new(3, 0);
        slides.start();
        slides.tick(4.0, false);
        slides.stop();
        assert!(slides.is_settling());
        for _ in 0..200 {
            slides.tick(0.016, false);
        }
        assert!(!slides.is_settling() && !slides.is_due());
        assert_eq!(slides.growth, Growth::NONE);
    }

    #[test]
    fn a_photo_stays_as_long_as_the_user_likes() {
        let mut choices = Choices::default();
        choices.step_seconds(true);
        assert_eq!(choices.seconds, 15);
        for _ in 0..9 {
            choices.step_seconds(false);
        }
        assert_eq!(choices.seconds, 3);
        // As another version may have written it.
        let read: Choices = serde_json::from_str(r#"{"seconds":20,"new":1}"#).unwrap();
        assert_eq!((read.seconds, read.repeat), (20, true));
    }
}
