use super::*;

/// Presses `inputs`, carrying out the last request for a layout.
fn arrange(pages: &mut SettingsPages, inputs: &[NavInput]) {
    let Some(SettingsRequest::Layout(layout)) = press(pages, inputs) else {
        panic!("no layout asked for");
    };
    pages.set_preferences(Preferences {
        layout,
        ..preferences()
    });
}

#[test]
fn tabs_and_shelves_are_arranged() {
    let mut pages = pages(Preferences {
        layout: Layout::standard(),
        ..preferences()
    });
    open(&mut pages, &["Video", "Customize theme"]);
    assert_eq!(labels(&pages), ["Layout Grid"]);
    arrange(
        &mut pages,
        &[&[Confirm][..], &[Down; 9], &[Confirm]].concat(),
    );
    let changed = ["Layout Carousel", "Reset to the theme's own "];
    assert_eq!(labels(&pages), changed);
    assert_eq!(
        press(&mut pages, &[Down, Confirm]),
        Some(SettingsRequest::ResetTheme(ContentKind::Video))
    );
    arrange(
        &mut pages,
        &[&[Up, Confirm][..], &[Up; 9], &[Confirm]].concat(),
    );
    assert_eq!(labels(&pages), ["Layout Grid"], "as it was");
    open(&mut pages, &["Games", "Customize theme"]);
    arrange(&mut pages, &[Confirm, Down, Confirm]);
    assert_eq!(labels(&pages)[0], "Layout List");
    assert_eq!(pages.view().focused, 0);

    open(&mut pages, &["Interface"]);
    assert_eq!(labels(&pages)[5], "Home shelves 10 shelves");
    open(&mut pages, &["Interface", "Home shelves"]);
    assert_eq!(press(&mut pages, &[Left]), None, "already at the top");
    arrange(&mut pages, &[Right]);
    assert_eq!(pages.view().focused, 1, "focus stays on what moved");
    press(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages), ["On the home tab On", "Title Continue"]);
    arrange(&mut pages, &[Confirm]);
    press(&mut pages, &[Back]);
    assert_eq!(
        labels(&pages),
        [
            "Favorites Shown",
            "Continue Hidden",
            "Recently played Shown",
            "Most played Shown",
            "Consoles Shown",
            "Shows Shown",
            "Playlists Shown",
            "Albums Shown",
            "Comics Shown",
            "Collections Shown",
            "Movies Hidden",
            "Artists Hidden",
            "Photo albums Hidden",
        ]
    );
}

#[test]
fn a_shelf_has_a_title_and_can_go() {
    let mut layout = Layout::standard();
    layout.toggle_shelf(&Group::Show("Firefly".into()));
    let mut pages = pages(Preferences {
        layout,
        ..preferences()
    });
    open(&mut pages, &["Interface", "Home shelves"]);
    press(&mut pages, &[Down; 10]);
    press(&mut pages, &[Confirm, Down, Confirm]);
    assert_eq!(pages.typing().map(|typing| typing.secret), Some(false));
    let mut submit = |text: &str| {
        let Some(SettingsRequest::Layout(layout)) = pages.submit(text) else {
            panic!("no layout asked for");
        };
        pages.set_preferences(Preferences {
            layout,
            ..preferences()
        });
        let shown = labels(&pages)[1].clone();
        press(&mut pages, &[Confirm]);
        let text = pages.typing().unwrap().text.0;
        (shown, text)
    };
    assert_eq!(
        submit(" Keep watching "),
        ("Title Keep watching".into(), "Keep watching".into())
    );
    assert_eq!(submit(""), ("Title Firefly".into(), String::new()));

    press(&mut pages, &[Back]);
    arrange(&mut pages, &[Down, Confirm]);
    assert_eq!(pages.view().page, "Shelves");
    assert!(!labels(&pages).iter().any(|label| label.contains("Firefly")));
}
