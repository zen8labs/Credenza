use super::*;

fn with_games(paths: &[&str]) -> Preferences {
    Preferences {
        folders: vec![Folders {
            of: FolderUse::Content(ContentKind::Game),
            paths: paths.iter().map(PathBuf::from).collect(),
            default: false,
        }],
        ..preferences()
    }
}

pub(super) fn listing(path: &str, parent: Option<&str>, folders: &[&str]) -> Listing {
    Listing {
        path: path.into(),
        parent: parent.map(PathBuf::from),
        folders: folders.iter().map(PathBuf::from).collect(),
        files: Vec::new(),
    }
}

fn games(paths: &[&str]) -> Option<SettingsRequest> {
    let paths = paths.iter().map(PathBuf::from).collect();
    Some(SettingsRequest::Folders(
        FolderUse::Content(ContentKind::Game),
        Some(paths),
    ))
}

#[test]
fn folders_are_found_by_browsing() {
    let mut pages = pages(with_games(&["/a"]));
    let start = open(&mut pages, &["Library", "Games", "Add a folder"]);
    assert_eq!(start, Some(SettingsRequest::Browse(Files::None, None)));
    // Nothing can go wrong before the answer is there.
    assert_eq!(press(&mut pages, &[Down, Confirm]), None);

    pages.set_listing(listing("/h", Some("/"), &["/h/x", "/h/y"]));
    assert_eq!(pages.view().focused, 2, "the first folder");
    let into = press(&mut pages, &[Down, Confirm]);
    assert_eq!(
        into,
        Some(SettingsRequest::Browse(Files::None, Some("/h/y".into())))
    );
    pages.set_listing(listing("/h/y", Some("/h"), &[]));
    assert_eq!(pages.view().focused, 0);
    let up = press(&mut pages, &[Down, Confirm]);
    assert_eq!(
        up,
        Some(SettingsRequest::Browse(Files::None, Some("/h".into())))
    );
    pages.set_listing(listing("/h", Some("/"), &["/h/x", "/h/y"]));
    assert_eq!(pages.view().focused, 3, "the folder just left");

    assert_eq!(
        press(&mut pages, &[Up, Up, Up, Confirm]),
        games(&["/a", "/h"])
    );
    assert_eq!(pages.view().page, "Folders(Content(Game))");
    // A late answer has nowhere to go.
    pages.set_listing(listing("/", None, &["/h"]));
    assert_eq!(
        labels(&pages),
        [
            "/a Remove",
            "Add a folder ",
            "Use the usual places ",
            "RetroArch playlists No folders",
            "RetroArch thumbnails No folders",
        ]
    );
    open(&mut pages, &["Library", "Comics"]);
    assert_eq!(pages.view().rows.len(), 2);
}

#[test]
fn folders_are_removed_and_reset() {
    let mut pages = pages(with_games(&["/a", "/b"]));
    open(&mut pages, &["Library", "Games"]);
    assert_eq!(press(&mut pages, &[Confirm]), games(&["/b"]));
    assert_eq!(
        press(&mut pages, &[Down, Down, Down, Confirm]),
        Some(SettingsRequest::Folders(
            FolderUse::Content(ContentKind::Game),
            None
        ))
    );
    press(&mut pages, &[Up, Confirm]);
    pages.set_listing(listing("/a", None, &[]));
    assert_eq!(press(&mut pages, &[Confirm]), None);
    assert!(pages.view().note.contains("already"));
}

#[test]
fn a_filter_is_one_of_hub_or_from_files() {
    let mut pages = pages(Preferences {
        decorates: true,
        ..preferences()
    });
    open(&mut pages, &["Games"]);
    let at = labels(&pages)
        .iter()
        .position(|row| row == "Filter Not set");
    let at = at.expect("a row for the filter");
    let mut browse = press(&mut pages, &vec![Down; at]);
    assert_eq!(browse, None);
    browse = press(&mut pages, &[Confirm]);
    assert_eq!(browse, Some(SettingsRequest::Browse(Files::Shaders, None)));
    let shaders = Listing {
        files: vec!["/s/crt.slangp".into()],
        ..listing("/s", Some("/"), &["/s/lcd"])
    };
    pages.set_listing(shaders.clone());
    assert_eq!(
        labels(&pages),
        [
            "Not set ✓",
            "Off ",
            "CRT ",
            "Curved CRT ",
            "LCD ",
            "Sharp pixels ",
            "Up ",
            "lcd ",
            "crt.slangp "
        ]
    );
    let crt = Shader::Preset("/s/crt.slangp".into());
    assert_eq!(
        set_up(&mut pages, &[Down, Confirm]).shader,
        Some(crt.clone())
    );
    assert_eq!(labels(&pages)[at], "Filter crt");
    let mut gone = pages.preferences.clone();
    gone.gone = gone.players.chosen();
    pages.set_preferences(gone);
    assert_eq!(labels(&pages)[at], "Filter crt (not installed)");
    press(&mut pages, &[Confirm, Down, Down]);
    assert_eq!(
        set_up(&mut pages, &[Confirm]).shader,
        Some(Shader::Filter(Filter::Crt)),
        "without waiting for the files"
    );
}

#[test]
fn a_shorter_list_keeps_focus_inside() {
    let mut pages = pages(preferences());
    open(&mut pages, &["Games", "Theme"]);
    press(&mut pages, &[Down, Down]);
    pages.set_preferences(Preferences {
        themes: Vec::new(),
        ..preferences()
    });
    assert_eq!(pages.view().focused, 0);
    pages.set_preferences(Preferences::default());
    assert_eq!(pages.view().focused, 0);
}
