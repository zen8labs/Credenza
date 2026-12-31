//! The command line (ADR-0069): what is typed, and doing it. A running Hub is asked to do it; what
//! can be done without one is done here.

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use hub_core::{ContentKind, Tab};
use hub_display::theme::ui::slot;
use hub_store::OpenError;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::{Config, ConfigCommand, Setting, absolute};
use crate::dirs::Dirs;
use crate::own_screen;
use crate::remote::{self, Asked};
use crate::storage::Storage;
use crate::system_sound::SystemSound;

/// How to use it.
pub const USAGE: &str = "\
Usage: credenza [--data-dir <dir>] [--windowed | --fullscreen] [<command>]

Without a command, Credenza is started, or shown if it runs already.

  open <tab>                       show a tab: home, games, video, music, comics, photos,
                                   captures, settings
  play <file> [--wait]             play something from the library, and wait until that is over
  scan                             look for new content, and wait until that is done
  status [--json]                  say whether Credenza runs, and what plays
  overlay                          open the overlay over what is played, or close it
  quit                             end Credenza

  config list [--json]             say what everything is set to
  config get <name>                say what one thing is set to
  config set <name> <value>...     set it; a key for a service is read from the input instead
  config unset <name>              set it back to what is usual
  config export [<file>]           write what is not as usual, without keys
  config import <file>             set everything in such a file; - is the input

  theme new | check | preview | pack
                                   make a theme; \"theme\" alone says more

  --data-dir <dir>                 use the Credenza that keeps its data there
  --windowed, --fullscreen         how to start, whatever is set
  --version, --help
";

/// What a running Hub can be asked for. Not to be logged: there can be a key in it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug))]
pub enum Command {
    /// Bring the window to the front.
    Show {
        token: Option<String>,
    },
    /// Show this tab, too.
    Open {
        tab: String,
        token: Option<String>,
    },
    /// Play this file, and answer once it runs or, if asked to wait, once it is over.
    Play {
        file: PathBuf,
        wait: bool,
    },
    Scan,
    /// Open or close the overlay over what is played.
    Overlay,
    Status {
        json: bool,
    },
    Quit,
    Config(ConfigCommand),
}

/// How Hub is started.
#[derive(Default, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub struct Start {
    /// Whether to fill the screen, whatever is set.
    pub fullscreen: Option<bool>,
    /// What to do first.
    pub first: Option<Command>,
}

/// What was typed.
#[derive(PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Action {
    /// Print this.
    Say(String),
    /// Ask the running Hub, or be it.
    Start(Start),
    /// Ask the running Hub, or do without one.
    Do(Command),
    /// Write what comes of exporting to this file.
    Export(PathBuf),
    /// Set the key called this to what is typed or piped in.
    Key(String),
    /// Set what is in this file, or in the input.
    Import(Option<PathBuf>),
    /// Work on a theme.
    Theme(Vec<String>),
    /// Show what is around a game, and the overlay over it. Only for Hub itself.
    Surround,
}

/// The tabs, by the names they have here.
pub fn tab_named(name: &str) -> Option<Tab> {
    let mut kinds = ContentKind::ALL.into_iter();
    match name {
        "home" => Some(Tab::Home),
        "captures" => Some(Tab::Captures),
        "settings" => Some(Tab::Settings),
        _ => kinds.find(|kind| slot(*kind) == name).map(Tab::Kind),
    }
}

/// What a tab is called here.
pub fn name_of_tab(tab: Tab) -> &'static str {
    match tab {
        Tab::Home => "home",
        Tab::Captures => "captures",
        Tab::Settings => "settings",
        Tab::Kind(kind) => slot(kind),
    }
}

/// Reads `arguments`. Returns the data folder that was named, and what to do. `token` is what the
/// system gave for bringing a window to the front.
pub fn parse(arguments: &[String], token: Option<String>) -> Result<(Option<PathBuf>, Action)> {
    let (mut data, mut fullscreen) = (None, None);
    let mut rest = arguments;
    while let Some((option, after)) = rest.split_first() {
        rest = after;
        match option.as_str() {
            "--data-dir" => {
                let (dir, after) = rest.split_first().context("--data-dir needs a folder")?;
                data = Some(std::path::absolute(dir).context("--data-dir needs a folder")?);
                rest = after;
            }
            "--windowed" | "--fullscreen" => {
                let fills = option == "--fullscreen";
                ensure!(
                    fullscreen.is_none_or(|before| before == fills),
                    "--windowed and --fullscreen are not for both at once"
                );
                fullscreen = Some(fills);
            }
            "--help" | "-h" | "help" => return Ok((data, Action::Say(USAGE.into()))),
            "--version" | "-V" => {
                let version = concat!("credenza ", env!("CARGO_PKG_VERSION"), "\n");
                return Ok((data, Action::Say(version.into())));
            }
            option if option.starts_with('-') => bail!("unknown option {option}\n\n{USAGE}"),
            command => {
                let action = action(command, rest, token)?;
                let action = match action {
                    Action::Start(start) => Action::Start(Start {
                        fullscreen,
                        ..start
                    }),
                    _ if fullscreen.is_some() => {
                        bail!("--windowed and --fullscreen are for starting Credenza")
                    }
                    action => action,
                };
                return Ok((data, action));
            }
        }
    }
    let start = Start {
        fullscreen,
        first: None,
    };
    Ok((data, Action::Start(start)))
}

fn action(command: &str, rest: &[String], token: Option<String>) -> Result<Action> {
    let rest: Vec<_> = rest.iter().map(String::as_str).collect();
    let first = |command| {
        Action::Start(Start {
            first: Some(command),
            ..Start::default()
        })
    };
    Ok(match (command, &*rest) {
        ("open", [tab]) => {
            ensure!(
                tab_named(tab).is_some(),
                "there is no tab {tab:?}\n\n{USAGE}"
            );
            first(Command::Open {
                tab: tab.to_string(),
                token,
            })
        }
        ("play", [file]) => first(play(file, false)?),
        ("play", [file, "--wait"] | ["--wait", file]) => first(play(file, true)?),
        ("scan", []) => Action::Do(Command::Scan),
        ("overlay", []) => Action::Do(Command::Overlay),
        ("status", []) => Action::Do(Command::Status { json: false }),
        ("status", ["--json"]) => Action::Do(Command::Status { json: true }),
        ("quit", []) => Action::Do(Command::Quit),
        ("theme", _) => Action::Theme(rest.into_iter().map(String::from).collect()),
        ("surround", []) => Action::Surround,
        ("config", [command, rest @ ..]) => config(command, rest)?,
        _ => bail!("{command:?} is not used like that\n\n{USAGE}"),
    })
}

fn play(file: &str, wait: bool) -> Result<Command> {
    let file = std::path::absolute(file).with_context(|| format!("{file:?} is no file"))?;
    Ok(Command::Play { file, wait })
}

fn config(command: &str, rest: &[&str]) -> Result<Action> {
    let command = match (command, rest) {
        ("list", []) => ConfigCommand::List { json: false },
        ("list", ["--json"]) => ConfigCommand::List { json: true },
        ("get", [name]) => ConfigCommand::Get(name.to_string()),
        ("unset", [name]) => ConfigCommand::Unset(name.to_string()),
        ("export", []) => ConfigCommand::Export,
        ("export", [file]) => return Ok(Action::Export(file.into())),
        ("import", ["-"]) => return Ok(Action::Import(None)),
        ("import", [file]) => return Ok(Action::Import(Some(file.into()))),
        ("set", [name, values @ ..]) => {
            let setting = Setting::named(name)?;
            if setting.is_secret() {
                // On the command line others could see it, and the shell would remember it.
                ensure!(
                    values.is_empty(),
                    "{name} is read from the input, not from here"
                );
                return Ok(Action::Key(name.to_string()));
            }
            ensure!(!values.is_empty(), "{name} needs a value");
            let values = values.iter().map(|value| match setting.is_path() {
                true => absolute(value),
                false => Ok(value.to_string()),
            });
            ConfigCommand::Set(name.to_string(), values.collect::<Result<_>>()?)
        }
        _ => bail!("\"config {command}\" is not used like that\n\n{USAGE}"),
    };
    Ok(Action::Do(Command::Config(command)))
}

/// Does what does not start Hub, for the Hub with its folders in `dirs`.
pub fn run(action: Action, dirs: &Dirs) -> Result<()> {
    match action {
        Action::Do(command) => {
            say(&ask_or_do(&command, dirs)?)?;
            for missing in missing(&command) {
                // It may be on a disk that is not there now.
                eprintln!("Note: there is no {missing} now");
            }
            Ok(())
        }
        Action::Export(file) => {
            let text = ask_or_do(&Command::Config(ConfigCommand::Export), dirs)?;
            std::fs::write(&file, text).with_context(|| format!("writing {}", file.display()))
        }
        Action::Key(name) => {
            if std::io::stdin().is_terminal() {
                eprint!("{name}: ");
            }
            let mut key = String::new();
            let read = std::io::stdin().read_line(&mut key);
            read.context("reading the key")?;
            let set = ConfigCommand::Set(name, vec![key.trim().into()]);
            ask_or_do(&Command::Config(set), dirs).map(drop)
        }
        Action::Import(file) => {
            let text = match &file {
                Some(file) => std::fs::read_to_string(file),
                None => {
                    let mut text = String::new();
                    let read = std::io::stdin().read_to_string(&mut text);
                    read.map(|_| text)
                }
            };
            let name = file.map_or("the input".into(), |file| file.display().to_string());
            let text = text.with_context(|| format!("reading {name}"))?;
            ask_or_do(&Command::Config(ConfigCommand::Import(text)), dirs).map(drop)
        }
        Action::Say(_) | Action::Start(_) | Action::Theme(_) | Action::Surround => Ok(()),
    }
}

/// The files and folders that `command` sets and that are not there.
fn missing(command: &Command) -> Vec<&str> {
    match command {
        Command::Config(ConfigCommand::Set(name, values))
            if Setting::named(name).is_ok_and(|setting| setting.is_path()) =>
        {
            let paths = values.iter().map(String::as_str);
            let is_missing =
                |path: &&str| Path::new(path).is_absolute() && !Path::new(path).exists();
            paths.filter(is_missing).collect()
        }
        _ => Vec::new(),
    }
}

/// Prints `text` as it is.
pub fn say(text: &str) -> Result<()> {
    let written = std::io::stdout().write_all(text.as_bytes());
    match written {
        // Whoever read it has enough.
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        written => written.context("printing"),
    }
}

/// Has the running Hub do `command`, or does what there is to do without one. Returns what to
/// print.
fn ask_or_do(command: &Command, dirs: &Dirs) -> Result<String> {
    if let Asked::Answer(answer) = remote::ask(&dirs.bus_name, command)? {
        return answer;
    }
    match command {
        Command::Config(command) => {
            let storage = open(dirs)?;
            let sound = SystemSound::open(!own_screen::has_desktop(), || {});
            sound.wait();
            let config = Config {
                storage: &storage,
                dirs,
                sound: &sound,
            };
            let done = config.run(command);
            sound.finish();
            storage.store.close();
            if let Some(error) = storage.failure() {
                bail!("nothing was kept: {error}");
            }
            Ok(done?.text)
        }
        Command::Status { json: true } => Ok(format!("{}\n", json!({ "running": false }))),
        Command::Status { json: false } => Ok("Credenza is not running\n".into()),
        // As it is to be, or will be when it starts.
        Command::Quit | Command::Scan => Ok(String::new()),
        Command::Overlay | Command::Show { .. } | Command::Open { .. } | Command::Play { .. } => {
            bail!("Credenza is not running")
        }
    }
}

/// How often, and how many times, to look again whether the database is free.
const LOOK_EVERY: Duration = Duration::from_millis(50);
const LOOK_TIMES: u32 = 30;

/// Opens the database once no other command has it, which does not take long.
fn open(dirs: &Dirs) -> Result<Storage> {
    let opened = patiently(|| Storage::open(&dirs.database, &dirs.own_images));
    opened.map_err(|error| match error {
        OpenError::InUse => anyhow::anyhow!("Credenza is running, but cannot be asked"),
        error => {
            anyhow::Error::new(error).context(format!("cannot use {}", dirs.database.display()))
        }
    })
}

/// Does `open` again for a moment while another has the database.
pub fn patiently<T>(open: impl Fn() -> Result<T, OpenError>) -> Result<T, OpenError> {
    for _ in 0..LOOK_TIMES {
        match open() {
            Err(OpenError::InUse) => std::thread::sleep(LOOK_EVERY),
            opened => return opened,
        }
    }
    open()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Result<(Option<PathBuf>, Action)> {
        let arguments: Vec<_> = text.split_whitespace().map(String::from).collect();
        parse(&arguments, None)
    }

    fn first(text: &str) -> Command {
        match typed(text).unwrap().1 {
            Action::Start(Start {
                first: Some(command),
                ..
            }) => command,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn starting_is_told_from_commands() {
        let start = |fullscreen| {
            Action::Start(Start {
                fullscreen,
                first: None,
            })
        };
        assert_eq!(typed("").unwrap(), (None, start(None)));
        assert_eq!(typed("--windowed").unwrap().1, start(Some(false)));
        let (data, action) = typed("--data-dir /mnt/hub --fullscreen").unwrap();
        assert_eq!((data, action), (Some("/mnt/hub".into()), start(Some(true))));
        let open = Command::Open {
            tab: "games".into(),
            token: None,
        };
        assert_eq!(first("--windowed open games"), open);
        let play = |file: &str| Command::Play {
            file: file.into(),
            wait: true,
        };
        assert_eq!(first("play /a.sfc --wait"), play("/a.sfc"));
        assert_eq!(first("play --wait /a.sfc"), play("/a.sfc"));
        let scan = Action::Do(Command::Scan);
        assert_eq!(typed("--data-dir /d scan").unwrap().1, scan);
        assert!(matches!(typed("--version").unwrap().1, Action::Say(_)));
        assert!(
            matches!(typed("theme check /t").unwrap().1, Action::Theme(rest) if rest.len() == 2)
        );
    }

    #[test]
    fn what_is_typed_wrong_is_refused() {
        for wrong in [
            "--what",
            "what",
            "--data-dir",
            "--windowed --fullscreen",
            "--windowed scan",
            "open",
            "open radio",
            "play",
            "play /a /b",
            "status --yaml",
            "config",
            "config set",
            "config set size",
            "config set color red",
            "config get",
        ] {
            assert!(typed(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn keys_are_never_typed_on_the_command_line() {
        assert!(typed("config set key.tmdb 123").is_err());
        let key = Action::Key("key.tmdb".into());
        assert_eq!(typed("config set key.tmdb").unwrap().1, key);
    }

    #[test]
    fn folders_are_sent_as_they_are_from_anywhere() {
        let here = std::env::current_dir().unwrap();
        let (_, action) = typed("config set folders.games roms /mnt/roms").unwrap();
        let folders = vec![
            here.join("roms").to_str().unwrap().to_string(),
            "/mnt/roms".into(),
        ];
        let set = ConfigCommand::Set("folders.games".into(), folders);
        assert_eq!(action, Action::Do(Command::Config(set)));
        let (_, action) = typed("config set folders.games none").unwrap();
        let set = ConfigCommand::Set("folders.games".into(), vec!["none".into()]);
        assert_eq!(action, Action::Do(Command::Config(set)));
    }

    #[test]
    fn what_is_not_there_is_known() {
        let set = |name: &str, values: &[&str]| {
            let values = values.iter().map(|value| value.to_string()).collect();
            Command::Config(ConfigCommand::Set(name.into(), values))
        };
        assert_eq!(
            missing(&set("folders.games", &["/", "/no/such"])),
            ["/no/such"]
        );
        assert!(missing(&set("folders.games", &["none"])).is_empty());
        assert!(missing(&set("size", &["90"])).is_empty());
    }

    #[test]
    fn every_tab_has_a_name() {
        let kinds = ContentKind::ALL.map(Tab::Kind);
        for tab in [Tab::Home, Tab::Captures, Tab::Settings]
            .into_iter()
            .chain(kinds)
        {
            assert_eq!(tab_named(name_of_tab(tab)), Some(tab));
            assert!(USAGE.contains(name_of_tab(tab)));
        }
    }
}
