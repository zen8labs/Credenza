//! Updates of the whole machine (ADR-0103). What does the work is `update-system`, as root and as a service of
//! the system, and it says in a file how far it is.

use std::fs;
use std::path::Path;

use hub_core::{Driver, SystemUpdate, UpdateRequest, UpdateState, UpdateStep};
use serde::Deserialize;

/// What `update-system` writes. It is there from the start of the machine on.
const SAYS: &str = "/run/credenza/update.json";

/// Where Hub says what draws, below the folder of the session. An update after which no graphics card does that
/// any more is undone.
const DRAWS: &str = "credenza-graphics";

/// Says whether the processor has to draw, where the machine is updated from here.
pub fn say_what_draws(by_processor: bool) {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").filter(|_| Path::new(SAYS).exists());
    let Some(folder) = folder else { return };
    let what = if by_processor { "processor" } else { "card" };
    if let Err(error) = fs::write(Path::new(&folder).join(DRAWS), what) {
        tracing::warn!(%error, "an update could take the driver of the graphics card away unnoticed");
    }
}

/// What the machine says about its updates.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct News {
    pub update: SystemUpdate,
    /// Whether the last one was undone, as Hub did not run with it.
    pub went_back: bool,
}

/// How it is now. `None` where nothing updates the machine from here.
pub fn look() -> Option<News> {
    let says = fs::read(Path::new(SAYS)).ok()?;
    let news = read(&says);
    if let Err(error) = &news {
        tracing::warn!(%error, "it is not known how far the update of the system is");
    }
    news.ok()
}

/// Has the machine do so. Returns why not.
pub fn ask(request: UpdateRequest) -> Result<(), String> {
    let what = match request {
        UpdateRequest::Look => "check",
        UpdateRequest::Install => "install",
        UpdateRequest::GoBack => "back",
    };
    system::start(&format!("credenza-update@{what}.service"))
}

/// Has the machine install these drivers, in the way of an update. Returns why not.
pub fn ask_for_drivers(drivers: &[Driver]) -> Result<(), String> {
    system::start(&unit_of(drivers))
}

fn unit_of(drivers: &[Driver]) -> String {
    let ids: String = drivers.iter().map(|it| format!("-{}", it.id())).collect();
    format!("credenza-update@drivers{ids}.service")
}

#[derive(Deserialize)]
struct Says {
    state: String,
    #[serde(default)]
    earlier: bool,
    #[serde(default)]
    done: u32,
    #[serde(default)]
    of: u32,
    #[serde(default)]
    during: String,
    #[serde(default)]
    packages: Packages,
}

/// As dnf5 lists them.
#[derive(Deserialize, Default)]
struct Packages {
    #[serde(default)]
    upgrades: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    /// Its version, and after a dash which build of it.
    evr: String,
}

fn read(says: &[u8]) -> Result<News, serde_json::Error> {
    let says: Says = serde_json::from_slice(says)?;
    let percent = says.done.saturating_mul(100).checked_div(says.of);
    let percent = u8::try_from(percent.unwrap_or(0).min(100)).unwrap_or(100);
    let state = match &*says.state {
        "checking" => UpdateState::Looking,
        "newest" => UpdateState::Newest,
        "found" => {
            let packages = says.packages.upgrades;
            let hub = packages.iter().find(|it| it.name == "credenza");
            let version = |package: &Package| {
                let version = package.evr.split('-').next();
                version.unwrap_or_default().to_owned()
            };
            UpdateState::Found {
                packages: packages.len(),
                hub: hub.map(version),
            }
        }
        "downloading" => UpdateState::Downloading(percent),
        "installing" => UpdateState::Installing(percent),
        "ready" => UpdateState::Ready,
        "failed" => UpdateState::Failed(match &*says.during {
            "check" => UpdateStep::Look,
            "download" => UpdateStep::Download,
            "match" => UpdateStep::Match,
            "space" => UpdateStep::Space,
            "back" => UpdateStep::GoBack,
            _ => UpdateStep::Install,
        }),
        _ => UpdateState::Unknown,
    };
    Ok(News {
        went_back: says.state == "returned",
        update: SystemUpdate {
            state,
            has_earlier: says.earlier,
        },
    })
}

#[cfg(target_os = "linux")]
mod system {
    use std::time::Duration;

    use zbus::blocking::{Proxy, connection};
    use zbus::zvariant::OwnedObjectPath;

    /// How long systemd has to answer.
    const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

    /// Has systemd start the `unit`, without waiting for more. A rule of polkit allows these to the user of the machine.
    pub fn start(unit: &str) -> Result<(), String> {
        let ask = || -> zbus::Result<OwnedObjectPath> {
            let system = connection::Builder::system()?;
            let system = system.method_timeout(ANSWERS_WITHIN).build()?;
            let systemd = Proxy::new_owned(
                system,
                "org.freedesktop.systemd1",
                "/org/freedesktop/systemd1",
                "org.freedesktop.systemd1.Manager",
            )?;
            systemd.call("StartUnit", &(unit, "replace"))
        };
        let asked = ask().map_err(|error| match error {
            zbus::Error::MethodError(_, Some(why), _) => why,
            error => error.to_string(),
        });
        asked.map(|_| tracing::info!(unit, "started"))
    }
}

#[cfg(not(target_os = "linux"))]
mod system {
    pub fn start(_: &str) -> Result<(), String> {
        Err("there is no systemd here".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(says: &str) -> UpdateState {
        read(says.as_bytes()).unwrap().update.state
    }

    #[test]
    fn what_is_found_is_counted_and_hub_named() {
        let found = state(
            r#"{"state":"found","packages":{"upgrades":[
                {"name":"kernel-core","arch":"x86_64","evr":"7.3.12-200.fc44","repository":"updates"},
                {"name":"credenza","arch":"x86_64","evr":"0.2.0-1.fc44","repository":"credenza"}]}}"#,
        );
        let expected = UpdateState::Found {
            packages: 2,
            hub: Some("0.2.0".into()),
        };
        assert_eq!(found, expected);
    }

    #[test]
    fn how_far_it_is_can_be_unknown() {
        let state_of = |rest: &str| state(&format!(r#"{{"state":"downloading"{rest}}}"#));
        assert_eq!(state_of(""), UpdateState::Downloading(0));
        assert_eq!(
            state_of(r#","done":7,"of":14"#),
            UpdateState::Downloading(50)
        );
        assert_eq!(state_of(r#","done":7,"of":0"#), UpdateState::Downloading(0));
    }

    #[test]
    fn drivers_are_asked_for_by_their_names_in_order() {
        // The rule of polkit knows no others.
        let all = "credenza-update@drivers-intel-amd-nvidia.service";
        assert_eq!(unit_of(&Driver::ALL), all);
        let one = unit_of(&[Driver::AmdVideo]);
        assert_eq!(one, "credenza-update@drivers-amd.service");
    }

    #[test]
    fn a_failure_says_where() {
        let failed = state(r#"{"state":"failed","during":"download"}"#);
        assert_eq!(failed, UpdateState::Failed(UpdateStep::Download));
        let failed = state(r#"{"state":"failed","during":"match"}"#);
        assert_eq!(failed, UpdateState::Failed(UpdateStep::Match));
    }

    #[test]
    fn going_back_is_told_once_and_there_is_something_to_go_back_to() {
        let news = read(br#"{"state":"returned","earlier":true}"#).unwrap();
        assert!(news.went_back && news.update.has_earlier);
        assert_eq!(news.update.state, UpdateState::Unknown);
        assert!(read(b"half of").is_err());
    }
}
