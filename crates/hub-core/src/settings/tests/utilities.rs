use super::*;
use crate::browser::Browser;
use crate::drivers::{Driver, DriverRequest, Drivers};
use crate::drives::Drive;
use crate::hardware::{Part, PartKind, PartState};
use crate::system_update::{SystemUpdate, UpdateRequest, UpdateState, UpdateStep};

fn with(browser: Option<Browser>) -> SettingsPages {
    pages(Preferences {
        browser,
        ..preferences()
    })
}

#[test]
fn the_browser_is_installed_and_then_opened() {
    for (browser, row, request) in [
        (
            Browser::NotInstalled,
            "Browser Not installed",
            SettingsRequest::InstallBrowser,
        ),
        (
            Browser::Installing(40),
            "Browser 40%",
            SettingsRequest::Refresh,
        ),
    ] {
        let mut pages = with(Some(browser));
        open(&mut pages, &["Utilities"]);
        assert_eq!(labels(&pages), [row, "Files "]);
        assert_eq!(press(&mut pages, &[Confirm]), Some(request));
    }
    let mut pages = with(Some(Browser::Ready));
    open(&mut pages, &["Utilities"]);
    assert_eq!(labels(&pages), ["Browser ", "Files ", "Remove browser "]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::OpenBrowser));
}

#[test]
fn what_the_browser_keeps_goes_only_if_that_is_wanted() {
    let mut pages = with(Some(Browser::Ready));
    open(&mut pages, &["Utilities", "Remove browser"]);
    let with_data = |with_data| Some(SettingsRequest::RemoveBrowser { with_data });
    assert_eq!(press(&mut pages, &[Confirm]), with_data(false));
    assert_eq!(press(&mut pages, &[Down, Confirm]), with_data(true));
    // Its page goes with it.
    pages.set_preferences(Preferences {
        browser: Some(Browser::NotInstalled),
        ..preferences()
    });
    assert_eq!(pages.view().page, "Utilities");
}

#[test]
fn a_drive_can_be_taken_out_once_it_is_ready() {
    let drive = Drive {
        id: "stick".into(),
        name: "FILMS".into(),
        folders: vec!["/run/media/me/FILMS".into()],
        is_leaving: false,
    };
    let with = |drive| {
        let mut pages = pages(Preferences {
            drives: vec![drive],
            ..preferences()
        });
        open(&mut pages, &["Utilities"]);
        press(&mut pages, &[Down]);
        pages
    };
    let mut pages = with(drive.clone());
    assert_eq!(labels(&pages), ["Files ", "Take out FILMS "]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::TakeOut("stick".into())));
    let mut pages = with(Drive {
        is_leaving: true,
        ..drive
    });
    assert_eq!(labels(&pages), ["Files ", "Take out FILMS Finishing"]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::Refresh));
}

#[test]
fn the_hardware_that_does_not_work_is_counted() {
    let part = |kind, name: &str, state| Part {
        kind,
        name: name.into(),
        state,
    };
    let with = |wifi| {
        pages(Preferences {
            hardware: vec![
                part(PartKind::Graphics, "Intel UHD", PartState::Works),
                part(PartKind::Wifi, "Acme 1", wifi),
            ],
            ..preferences()
        })
    };
    let mut fine = with(PartState::Works);
    open(&mut fine, &["Utilities"]);
    assert_eq!(labels(&fine), ["Files ", "Hardware "]);
    let mut lacking = with(PartState::NoDriver);
    open(&mut lacking, &["Utilities"]);
    assert_eq!(labels(&lacking)[1], "Hardware 1 needs a driver");
    let mut pages = with(PartState::NoDriver);
    open(&mut pages, &["Utilities", "Hardware"]);
    let shown = ["Graphics Intel UHD", "Wi-Fi No driver · Acme 1"];
    assert_eq!(labels(&pages), shown);
}

#[test]
fn what_secure_boot_keeps_from_running_is_said_and_not_offered() {
    let mut pages = pages(Preferences {
        hardware: vec![Part {
            kind: PartKind::Graphics,
            name: "NVIDIA Quadro T2000".into(),
            state: PartState::NoDriver,
        }],
        drivers: Drivers {
            is_locked_out: true,
            ..Drivers::default()
        },
        ..preferences()
    });
    open(&mut pages, &["Utilities", "Hardware"]);
    let shown = [
        "Graphics No driver · NVIDIA Quadro T2000",
        "Drivers NVIDIA needs Secure Boot turned off",
    ];
    assert_eq!(labels(&pages), shown);
    assert_eq!(press(&mut pages, &[Down, Confirm]), None);
}

#[test]
fn missing_drivers_are_installed_from_the_list_of_hardware() {
    let row = |state, is_asked_for| {
        let mut pages = pages(Preferences {
            hardware: vec![Part {
                kind: PartKind::Graphics,
                name: "Intel UHD".into(),
                state: PartState::Works,
            }],
            drivers: Drivers {
                missing: vec![Driver::IntelVideo],
                records: Some(false),
                is_asked_for,
                ..Drivers::default()
            },
            system_update: Some(SystemUpdate {
                state,
                has_earlier: false,
            }),
            ..preferences()
        });
        open(&mut pages, &["Utilities", "Hardware"]);
        let shown = labels(&pages);
        assert_eq!(shown[1], "Recording the screen Not possible");
        (shown[2].clone(), press(&mut pages, &[Down, Down, Confirm]))
    };
    let ask = Some(SettingsRequest::Drivers(DriverRequest::Ask));
    let missing = || ("Drivers Not installed · 10 MB".to_owned(), ask.clone());
    assert_eq!(row(UpdateState::Unknown, false), missing());
    let (shown, asked) = row(UpdateState::Downloading(40), true);
    assert_eq!(
        (&*shown, asked),
        ("Drivers Downloading 40%", Some(SettingsRequest::Refresh))
    );
    let failed = UpdateState::Failed(UpdateStep::Download);
    let (shown, asked) = row(failed.clone(), true);
    assert_eq!(
        (&*shown, asked),
        ("Drivers Could not be downloaded", ask.clone())
    );
    // That was an update.
    assert_eq!(row(failed, false), missing());
    let restart = SettingsRequest::EndComputer(Ending::Restart);
    let (shown, asked) = row(UpdateState::Ready, true);
    assert_eq!(
        (&*shown, asked),
        ("Drivers Restart to finish", Some(restart))
    );
}

#[test]
fn a_system_is_looked_for_then_installed_then_started() {
    let row = |state, has_earlier| {
        let update = SystemUpdate { state, has_earlier };
        let mut pages = pages(Preferences {
            system_update: Some(update),
            ..preferences()
        });
        open(&mut pages, &["Utilities"]);
        let shown = labels(&pages)[1..].join(", ");
        (shown, press(&mut pages, &[Down, Confirm]))
    };
    let ask = SettingsRequest::UpdateSystem;
    let (shown, asked) = row(UpdateState::Unknown, true);
    assert_eq!(shown, "Update the system , Undo the last update ");
    assert_eq!(asked, Some(ask(UpdateRequest::Look)));
    let found = UpdateState::Found {
        packages: 35,
        hub: Some("0.2.0".into()),
    };
    let (shown, asked) = row(found, false);
    assert_eq!(shown, "Update the system Credenza 0.2.0 · 35 packages");
    assert_eq!(asked, Some(ask(UpdateRequest::Install)));
    // What is before that is what runs now.
    let (shown, asked) = row(UpdateState::Ready, true);
    assert_eq!(shown, "Update the system Restart to finish");
    assert_eq!(asked, Some(SettingsRequest::EndComputer(Ending::Restart)));
}

#[test]
fn files_are_looked_after_by_another_program() {
    // Not every machine can have the browser.
    let mut pages = with(None);
    open(&mut pages, &["Utilities"]);
    assert_eq!(labels(&pages), ["Files "]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::OpenFiles));
}
