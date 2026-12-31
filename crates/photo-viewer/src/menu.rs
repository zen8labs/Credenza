//! The menu over a photo: where one is, what can be done, and how the photo was taken.

use crate::photo::Facts;
use crate::texts;

/// A row of the menu that something can be done with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    /// The photo, to go to another.
    Photo,
    Favorite,
    Rotate,
    Slideshow,
    Seconds,
    Shuffle,
    Repeat,
}

impl Row {
    const ALL: [Self; 7] = [
        Self::Photo,
        Self::Favorite,
        Self::Rotate,
        Self::Slideshow,
        Self::Seconds,
        Self::Shuffle,
        Self::Repeat,
    ];

    /// Those there are now. Not everybody keeps favorites.
    pub fn all(keeps_favorites: bool) -> impl Iterator<Item = Self> {
        let all = Self::ALL.into_iter();
        all.filter(move |row| *row != Self::Favorite || keeps_favorites)
    }

    pub fn label(self) -> &'static str {
        match self {
            Row::Photo => texts::PHOTO,
            Row::Favorite => texts::FAVORITE,
            Row::Rotate => texts::ROTATE,
            Row::Slideshow => texts::SLIDESHOW,
            Row::Seconds => texts::TIME_PER_PHOTO,
            Row::Shuffle => texts::SHUFFLE,
            Row::Repeat => texts::REPEAT,
        }
    }
}

/// What there is to say about a photo, each with what it is. What is not known is left out.
pub fn about(facts: &Facts) -> Vec<(&'static str, String)> {
    let about = &facts.about;
    let said = [
        (texts::TAKEN, about.taken.clone()),
        (texts::CAMERA, about.camera.clone()),
        (texts::LENS, about.lens.clone()),
        (texts::EXPOSURE, about.exposure.clone()),
        (texts::SIZE, Some(texts::size(facts.turn.size(facts.size)))),
    ];
    let said = said.into_iter();
    said.filter_map(|(label, value)| Some((label, value?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo::About;
    use crate::turn::Turn;

    #[test]
    fn only_what_is_known_is_said() {
        let facts = Facts {
            size: (4000, 3000),
            turn: Turn::of_exif(6),
            about: About {
                camera: Some("X-T5".into()),
                ..About::default()
            },
        };
        let said = [("Camera", "X-T5"), ("Size", "3000 × 4000")];
        assert_eq!(about(&facts), said.map(|(what, it)| (what, it.to_string())));
    }
}
