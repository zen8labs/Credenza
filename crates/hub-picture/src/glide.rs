//! Getting somewhere without a jolt.

/// How fast something gets there: after 1 / `PULL` seconds it is at its fastest, and after six
/// times that it is there.
const PULL: f32 = 16.0;

/// How far something still has to go, and how fast it goes. It is pulled there like by a spring
/// that does not swing, so its speed never changes at once, wherever it is sent meanwhile.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Glide {
    pub way: f32,
    /// By the second.
    speed: f32,
}

impl Glide {
    /// Goes on for `time` seconds, and returns how far that is. It is there once less than
    /// `least` is missing.
    pub fn go_on(&mut self, time: f32, least: f32) -> f32 {
        let before = self.way;
        let fade = (-PULL * time).exp();
        let push = self.speed - PULL * self.way;
        self.way = (self.way - push * time) * fade;
        self.speed = (self.speed - PULL * push * time) * fade;
        if self.way.abs() < least && self.speed.abs() < least * PULL {
            *self = Self::default();
        }
        before - self.way
    }

    /// Has it come to rest from the speed it has, instead of going all the way.
    pub fn slow_down(&mut self) {
        let way = self.speed / PULL;
        if way * self.way > 0.0 && way.abs() < self.way.abs() {
            self.way = way;
        }
    }

    pub fn is_over(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    /// How far it goes in each frame until it is there.
    fn steps(glide: &mut Glide) -> Vec<f32> {
        let mut steps = Vec::new();
        while !glide.is_over() {
            steps.push(glide.go_on(FRAME, 0.5));
        }
        steps
    }

    #[test]
    fn it_speeds_up_and_slows_down_and_gets_there() {
        let mut glide = Glide {
            way: 200.0,
            ..Glide::default()
        };
        let steps = steps(&mut glide);
        assert!((steps.iter().sum::<f32>() - 200.0).abs() < 0.01);
        assert!(steps.len() < 35, "{} frames", steps.len());
        assert!(steps.iter().all(|step| *step > 0.0 && *step < 25.0));
        let jolt = steps.windows(2).map(|two| (two[1] - two[0]).abs());
        assert!(jolt.fold(steps[0], f32::max) < 12.0);
    }

    #[test]
    fn it_takes_the_same_time_however_often_it_is_drawn() {
        let after = |frames: u8| {
            let mut glide = Glide {
                way: 200.0,
                ..Glide::default()
            };
            for _ in 0..frames {
                glide.go_on(0.1 / f32::from(frames), 0.5);
            }
            glide.way
        };
        assert!((after(3) - after(24)).abs() < 0.01);
    }

    #[test]
    fn slowing_down_ends_sooner_and_never_goes_back() {
        let mut glide = Glide {
            way: 1000.0,
            ..Glide::default()
        };
        for _ in 0..4 {
            glide.go_on(FRAME, 0.5);
        }
        let left = glide.way;
        glide.slow_down();
        assert!(glide.way < left);
        assert!(steps(&mut glide).iter().all(|step| *step > 0.0));
    }
}
