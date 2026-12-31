use super::files::listing;
use super::*;
use crate::output::{Level, Microphone};

#[test]
fn volumes_stop_at_their_ends() {
    let with = |music| Preferences {
        volumes: Volumes { sounds: 50, music },
        ..preferences()
    };
    let request = |music| Some(SettingsRequest::Volumes(Volumes { sounds: 50, music }));
    let mut pages = pages(with(90));
    open(&mut pages, &["Sound"]);
    assert_eq!(press(&mut pages, &[Down, Down]), None);
    assert_eq!(pages.view().rows[1].value, "50%");
    assert_eq!(press(&mut pages, &[Right]), request(100));
    assert_eq!(press(&mut pages, &[Left]), request(80));
    pages.set_preferences(with(100));
    assert_eq!(press(&mut pages, &[Right]), request(100));
    assert_eq!(press(&mut pages, &[Confirm]), request(0));
    pages.set_preferences(with(0));
    assert_eq!(pages.view().rows[2].value, "Off");
    assert_eq!(press(&mut pages, &[Left]), request(0));
}

fn output(name: &str, port: Option<&str>) -> Output {
    Output {
        name: name.into(),
        node: Some(format!("node.{name}")),
        port: port.map(|port| ("card".into(), port.into())),
    }
}

#[test]
fn one_output_is_for_everything() {
    let mut preferences = Preferences {
        outputs: vec![output("Headphones", Some("a")), output("Television", None)],
        ..preferences()
    };
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Sound"]);
    assert_eq!(labels(&pages)[0], "Sound output Same as the system");
    press(&mut pages, &[Confirm]);
    let expected = ["Same as the system ✓", "Headphones ", "Television "];
    assert_eq!(labels(&pages), expected);
    let chosen = press(&mut pages, &[Down, Down, Confirm]);
    let television = Some(output("Television", None));
    assert_eq!(chosen, Some(SettingsRequest::Output(television.clone())));
    preferences.output = television;
    pages.set_preferences(preferences);
    assert_eq!(labels(&pages)[0], "Sound output Television");
}

#[test]
fn an_output_is_known_by_where_it_is_plugged_in() {
    let known = output("Speakers", Some("a"));
    let mut other = output("Lautsprecher", Some("a"));
    assert!(known.is(&other));
    other.port = Some(("card".into(), "b".into()));
    assert!(!known.is(&other));
    // From before there were ports.
    other.port = None;
    assert!(!known.is(&other));
    other.node = known.node.clone();
    assert!(known.is(&other));
    other.node = None;
    assert!(!known.is(&other));
    other.name = "Speakers".into();
    assert!(known.is(&other));
}

#[test]
fn the_sound_of_the_system_is_only_there_if_it_can_be_changed() {
    let mut preferences = Preferences {
        volumes: Volumes {
            sounds: 50,
            music: 30,
        },
        ..preferences()
    };
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Sound"]);
    assert_eq!(labels(&pages).len(), 4);
    preferences.sound = SystemSound {
        level: Some(Level {
            volume: 95,
            is_muted: false,
        }),
        microphone: Some(Microphone {
            all: vec![
                ("Camera".into(), "usb".into()),
                ("Built-in".into(), "pci".into()),
            ],
            chosen: "pci".into(),
            volume: 20,
        }),
    };
    pages.set_preferences(preferences);
    let expected = [
        "Sound output Same as the system",
        "Volume 95%",
        "Mute Off",
        "Microphone Built-in",
        "Microphone volume 20%",
        "Interface sounds 50%",
        "Background music volume 30%",
        "Background music Default",
    ];
    assert_eq!(labels(&pages), expected);
    let louder = press(&mut pages, &[Down, Right]);
    assert_eq!(louder, Some(SettingsRequest::SystemVolume(100)));
    assert_eq!(pages.view().focused, 1);
    let mute = press(&mut pages, &[Down, Confirm]);
    assert_eq!(mute, Some(SettingsRequest::SystemMuted(true)));
    press(&mut pages, &[Down, Confirm]);
    let camera = press(&mut pages, &[Up, Confirm]);
    let expected = SettingsRequest::Microphone("usb".into());
    assert_eq!(camera, Some(expected));
    let louder = press(&mut pages, &[Down, Right]);
    assert_eq!(louder, Some(SettingsRequest::MicrophoneVolume(30)));
    let sounds = press(&mut pages, &[Down, Left]);
    let volumes = Volumes {
        sounds: 40,
        music: 30,
    };
    assert_eq!(sounds, Some(SettingsRequest::Volumes(volumes)));
}

#[test]
fn music_is_a_file_or_a_folder() {
    let choose = |music| Some(SettingsRequest::Music(MusicPlace::Games, music));
    let mut pages = pages(preferences());
    open(&mut pages, &["Sound", "Background music"]);
    // There is none to choose for the music tab.
    let places = [
        "Everywhere Default",
        "Games Default",
        "Video Default",
        "Comics Default",
        "Photos Default",
    ];
    assert_eq!(labels(&pages), places);
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(labels(&pages), ["Default ✓", "Off ", "File or folder "]);
    assert_eq!(press(&mut pages, &[Down, Confirm]), choose(Music::Off));
    let browse = press(&mut pages, &[Down, Confirm]);
    assert_eq!(browse, Some(SettingsRequest::Browse(Files::Music, None)));
    let music = Listing {
        files: vec!["/m/a.ogg".into()],
        ..listing("/m", Some("/"), &["/m/calm"])
    };
    pages.set_listing(music.clone());
    assert_eq!(
        labels(&pages),
        ["Use this folder ", "Up ", "calm ", "a.ogg "]
    );
    let file = press(&mut pages, &[Down, Confirm]);
    assert_eq!(file, choose(Music::Own("/m/a.ogg".into())));
    assert_eq!(pages.view().page, "Music(Games)");
    press(&mut pages, &[Confirm]);
    pages.set_listing(music);
    let folder = press(&mut pages, &[Up, Up, Confirm]);
    assert_eq!(folder, choose(Music::Own("/m".into())));

    let mut preferences = preferences();
    let own = Music::Own("/m/a.ogg".into());
    preferences.music.set(MusicPlace::Games, own);
    pages.set_preferences(preferences);
    assert_eq!(labels(&pages)[2], "File or folder /m/a.ogg");
    press(&mut pages, &[Back]);
    assert_eq!(labels(&pages)[1], "Games a.ogg");
}
