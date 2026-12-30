use super::*;
use crate::asking::Ending;
use crate::drivers::{Driver, DriverRequest, Drivers};
use crate::network::Network;
use crate::system_update::{SystemUpdate, UpdateState};

fn preferences(is_connected: bool, drivers: Drivers, state: UpdateState) -> Preferences {
    Preferences {
        network: Some(Network {
            cable: Some(is_connected),
            wifi: None,
            sign_in: None,
        }),
        drivers,
        system_update: Some(SystemUpdate {
            state,
            has_earlier: false,
        }),
        ..Preferences::default()
    }
}

fn lacks(driver: Driver) -> Drivers {
    Drivers {
        missing: vec![driver],
        records: Some(false),
        ..Drivers::default()
    }
}

fn question(app: &AppState) -> String {
    app.view()
        .dialog
        .map(|dialog| dialog.title)
        .unwrap_or_default()
}

fn asked(request: DriverRequest) -> Option<Effect> {
    Some(Effect::Settings(SettingsRequest::Drivers(request)))
}

#[test]
fn missing_drivers_are_asked_for_once_they_can_be_had() {
    let mut app = AppState::new(library());
    let with = |is_connected| {
        preferences(
            is_connected,
            lacks(Driver::IntelVideo),
            UpdateState::Unknown,
        )
    };
    app.set_preferences(with(false));
    assert_eq!(question(&app), "");
    app.set_preferences(with(true));
    let shown = question(&app);
    assert!(shown.contains("Intel") && shown.contains("10 MB") && shown.contains("RPM Fusion"));
    assert_eq!(
        press(&mut app, &[Right, Confirm]),
        asked(DriverRequest::Install)
    );
    app.set_preferences(with(true));
    assert_eq!(question(&app), "", "it was asked");
    // The user can want it later, and then not.
    app.ask_for_drivers();
    assert_eq!(press(&mut app, &[Back]), asked(DriverRequest::Refuse));
}

#[test]
fn the_driver_of_nvidia_says_what_it_is() {
    let mut app = AppState::new(library());
    let state = UpdateState::Unknown;
    app.set_preferences(preferences(true, lacks(Driver::Nvidia), state.clone()));
    let shown = "Install NVIDIA drivers?\n580 MB · RPM Fusion · proprietary";
    assert_eq!(question(&app), shown);
    let both = Drivers {
        missing: vec![Driver::IntelVideo, Driver::Nvidia],
        ..lacks(Driver::Nvidia)
    };
    let mut app = AppState::new(library());
    app.set_preferences(preferences(true, both, state));
    assert!(question(&app).starts_with("Install Intel and NVIDIA drivers?\n590 MB"));
}

#[test]
fn drivers_are_not_asked_for_in_the_way_of_something_else() {
    let lacking = || lacks(Driver::AmdVideo);
    let refused = Drivers {
        is_refused: true,
        ..lacking()
    };
    let mut app = AppState::new(library());
    app.set_preferences(preferences(true, refused, UpdateState::Unknown));
    assert_eq!(question(&app), "");
    // Another system is being made.
    let mut app = AppState::new(library());
    app.set_preferences(preferences(true, lacking(), UpdateState::Installing(3)));
    assert_eq!(question(&app), "");
    // At the first start they are in the list, and are asked for after that.
    let mut app = AppState::new(library());
    app.open_first_start();
    app.set_preferences(preferences(true, lacking(), UpdateState::Unknown));
    assert_eq!(question(&app), "");
    app.handle_input(NavInput::Menu);
    app.set_preferences(preferences(true, lacking(), UpdateState::Unknown));
    assert!(question(&app).contains("AMD"));
}

#[test]
fn the_computer_restarts_for_drivers_if_the_user_wants_that() {
    let mut app = AppState::new(library());
    let drivers = Drivers {
        is_asked_for: true,
        ..lacks(Driver::IntelVideo)
    };
    app.set_preferences(preferences(
        true,
        drivers.clone(),
        UpdateState::Installing(90),
    ));
    app.set_preferences(preferences(true, drivers.clone(), UpdateState::Ready));
    assert!(question(&app).starts_with("Restart"));
    let restart = SettingsRequest::EndComputer(Ending::Restart);
    let done = press(&mut app, &[Right, Confirm]);
    assert_eq!(done, Some(Effect::Settings(restart)));
    // An update that the user asked for says so in its own place.
    let mut app = AppState::new(library());
    app.set_preferences(preferences(true, Drivers::default(), UpdateState::Ready));
    assert_eq!(question(&app), "");
}
