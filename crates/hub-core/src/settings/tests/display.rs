use super::*;
use crate::display::tests::{displays, mode};
use crate::display::{DisplayChoice, DisplayRequest, Displays};

fn with(displays: Displays) -> Preferences {
    Preferences {
        displays: Some(displays),
        fullscreen: true,
        ..preferences()
    }
}

fn has_page(pages: &SettingsPages) -> bool {
    let mut sections = pages.view().sections.into_iter();
    sections.any(|section| section.label == "Display")
}

#[test]
fn a_display_is_chosen_by_its_name() {
    let mut pages = pages(with(displays(mode(3840, 2160, 60_000))));
    open(&mut pages, &["Display"]);
    let expected = [
        "Display Automatic",
        "Resolution 3840 × 2160",
        "Refresh rate 60 Hz",
        "Variable refresh rate Off",
        "HDR Off",
    ];
    assert_eq!(labels(&pages), expected);
    press(&mut pages, &[Confirm]);
    let names = ["Automatic ✓", "BRAVIA ", "Built-in display "];
    assert_eq!(labels(&pages), names);
    let tried = press(&mut pages, &[Down, Down, Confirm]);
    let panel = DisplayChoice {
        display: Some("panel".into()),
        ..DisplayChoice::default()
    };
    let expected = SettingsRequest::Display(DisplayRequest::Try(panel));
    assert_eq!(tried, Some(expected));
}

#[test]
fn rates_are_those_of_the_resolution() {
    let mut pages = pages(with(displays(mode(1920, 1080, 119_880))));
    open(&mut pages, &["Display"]);
    assert_eq!(labels(&pages)[2], "Refresh rate 119.88 Hz");
    press(&mut pages, &[Down, Down, Confirm]);
    assert_eq!(labels(&pages), ["119.88 Hz ✓", "60 Hz ", "50 Hz "]);
}

#[test]
fn only_a_display_that_can_wait_for_frames_is_asked_to() {
    let mut there = displays(mode(3840, 2160, 60_000));
    let mut pages = pages(with(there.clone()));
    open(&mut pages, &["Display"]);
    let tried = press(&mut pages, &[Down, Down, Down, Confirm]);
    let on = DisplayChoice {
        variable: ["tv".into()].into(),
        ..DisplayChoice::default()
    };
    let expected = SettingsRequest::Display(DisplayRequest::Try(on));
    assert_eq!(tried, Some(expected));

    there.all[0].is_variable = false;
    pages.set_preferences(with(there));
    assert!(!labels(&pages).contains(&"Variable refresh rate Off".into()));
}

#[test]
fn only_a_display_that_can_show_hdr_is_asked_to() {
    let mut there = displays(mode(3840, 2160, 60_000));
    let mut pages = pages(with(there.clone()));
    open(&mut pages, &["Display"]);
    let tried = press(&mut pages, &[Down, Down, Down, Down, Confirm]);
    let on = DisplayChoice {
        hdr: ["tv".into()].into(),
        ..DisplayChoice::default()
    };
    let expected = SettingsRequest::Display(DisplayRequest::Try(on));
    assert_eq!(tried, Some(expected));

    there.all[0].has_hdr = false;
    pages.set_preferences(with(there));
    assert!(!labels(&pages).contains(&"HDR Off".into()));
}

#[test]
fn two_that_are_called_the_same_can_be_told_apart() {
    let mut two = displays(mode(3840, 2160, 60_000));
    two.all[1] = two.all[0].clone();
    two.all[1].id = "tv@DP-2".into();
    two.all[1].port = "DP-2".into();
    // One that is chosen but not there is called what is known of it.
    two.choice.display = Some("gone".into());
    let mut pages = pages(with(two));
    open(&mut pages, &["Display"]);
    assert_eq!(labels(&pages)[0], "Display gone");
    press(&mut pages, &[Confirm]);
    assert_eq!(
        labels(&pages)[1..],
        ["BRAVIA (HDMI-A-1) ", "BRAVIA (DP-2) "]
    );
}

#[test]
fn on_a_desktop_only_the_display_is_ours() {
    let mut desktop = displays(mode(3840, 2160, 60_000));
    desktop.shown = None;
    let mut pages = pages(with(desktop.clone()));
    open(&mut pages, &["Display"]);
    assert_eq!(labels(&pages), ["Display Automatic"]);
    // Not in a window, nor with nothing to choose from.
    pages.set_preferences(Preferences {
        fullscreen: false,
        ..with(desktop.clone())
    });
    assert!(!has_page(&pages));
    desktop.all.truncate(1);
    pages.set_preferences(with(desktop));
    assert!(!has_page(&pages));
}
