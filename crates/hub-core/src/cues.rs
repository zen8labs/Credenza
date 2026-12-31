//! What an input is heard as: told from where the user is before and after it.

use hub_traits::{Cue, NavInput};

use crate::app::Effect;
use crate::query::Query;
use crate::view::Zone;

/// Where the user is, as far as an input can change it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    pub(crate) tab: usize,
    /// How many things are open on top of each other.
    pub(crate) depth: usize,
    pub(crate) zone: Zone,
    /// The shelf, card, row and answer in focus.
    pub(crate) focus: [usize; 4],
    /// What the open list is of.
    pub(crate) query: Option<Query>,
    /// The keyboard on the screen, if it is there.
    pub(crate) typing: Option<(String, [usize; 3])>,
}

/// What it is heard as that `input` led from `before` to `after` and had `effect`. Nothing if
/// it did nothing.
pub(crate) fn cue(
    before: &Place,
    after: &Place,
    input: NavInput,
    effect: Option<&Effect>,
) -> Option<Cue> {
    let chooses = matches!(input, NavInput::Confirm | NavInput::Pick(_));
    match effect {
        Some(
            Effect::Activate(_)
            | Effect::StartOver(_)
            | Effect::Listen(_)
            | Effect::Slideshow(_)
            | Effect::Watch(_),
        ) => Some(Cue::Launch),
        Some(Effect::SaveFavorites) => Some(Cue::Favorite),
        Some(Effect::Quit) => None,
        // Out of a tab, to the first one.
        _ if after.tab != before.tab && input == NavInput::Back => Some(Cue::Back),
        _ if after.tab != before.tab => Some(Cue::Tab),
        // Even if that closes the page it was chosen on.
        Some(_) if chooses => Some(Cue::Open),
        _ if after.depth > before.depth => Some(Cue::Open),
        _ if after.depth < before.depth => Some(Cue::Back),
        effect => (effect.is_some() || after != before).then_some(Cue::Move),
    }
}
