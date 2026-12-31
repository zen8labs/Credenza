//! What the user presses, as what it does here.

use hub_input::{NavInput, Way};

/// Something the user wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    /// Chooses what has focus.
    Confirm,
    /// The photo before or after, whether this one is zoomed in or not.
    Previous,
    Next,
    /// Several photos at once.
    JumpBack,
    JumpAhead,
    First,
    Last,
    ZoomOut,
    ZoomIn,
    Favorite,
    Menu,
    Back,
    /// A row of the menu, by its place.
    Pick(usize),
    /// A step in a row of the menu, back or ahead.
    Step {
        row: usize,
        ahead: bool,
    },
}

impl Press {
    /// Whether it goes on for as long as it is held.
    pub fn goes_on(self) -> bool {
        use Press::{Down, Left, Right, Up, ZoomIn, ZoomOut};
        matches!(self, Up | Down | Left | Right | ZoomIn | ZoomOut)
    }
}

/// What something on a gamepad does, or what does the same on the keyboard.
pub fn of(nav: NavInput) -> Option<Press> {
    Some(match nav {
        NavInput::Up | NavInput::Scroll(Way::Up) => Press::Up,
        NavInput::Down | NavInput::Scroll(Way::Down) => Press::Down,
        NavInput::Left | NavInput::Scroll(Way::Left) => Press::Left,
        NavInput::Right | NavInput::Scroll(Way::Right) => Press::Right,
        NavInput::Confirm => Press::Confirm,
        NavInput::Back => Press::Back,
        NavInput::PrevTab => Press::JumpBack,
        NavInput::NextTab => Press::JumpAhead,
        NavInput::PrevSection => Press::ZoomOut,
        NavInput::NextSection => Press::ZoomIn,
        NavInput::Menu => Press::Menu,
        NavInput::Favorite => Press::Favorite,
        // They mean something else in Hub, and nothing here (ADR-0077).
        NavInput::Filter | NavInput::Search | NavInput::Pick(_) => return None,
    })
}

/// What a key does here and nowhere else.
pub fn of_char(char: char) -> Option<Press> {
    Some(match char {
        '+' | '=' => Press::ZoomIn,
        '-' => Press::ZoomOut,
        _ => return None,
    })
}

/// What a click does at this share of the width of the screen, where there is only a photo.
pub fn of_click(x: f32) -> Press {
    match x {
        ..0.3 => Press::Previous,
        0.7.. => Press::Next,
        _ => Press::Menu,
    }
}

/// The one called `name`, for trying the viewer without a person.
pub fn named(name: &str) -> Option<Press> {
    Some(match name {
        "up" => Press::Up,
        "down" => Press::Down,
        "left" => Press::Left,
        "right" => Press::Right,
        "confirm" => Press::Confirm,
        "back" => Press::Back,
        "prev-tab" => Press::JumpBack,
        "next-tab" => Press::JumpAhead,
        "prev-section" => Press::ZoomOut,
        "next-section" => Press::ZoomIn,
        "menu" => Press::Menu,
        "favorite" => Press::Favorite,
        "first" => Press::First,
        "last" => Press::Last,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_button_for_the_menu_opens_it() {
        assert_eq!(of(NavInput::Menu), Some(Press::Menu));
        for other in [NavInput::Filter, NavInput::Search] {
            assert_eq!(of(other), None);
        }
    }

    #[test]
    fn a_click_depends_on_where_it_is() {
        assert_eq!(of_click(0.1), Press::Previous);
        assert_eq!(of_click(0.5), Press::Menu);
        assert_eq!(of_click(0.9), Press::Next);
    }
}
