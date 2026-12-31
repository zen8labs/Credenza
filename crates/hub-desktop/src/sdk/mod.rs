//! `hub-desktop theme …`: making themes, by hand or with an AI agent (ADR-0027).
//!
//! Everything goes through the loader and the compiler Hub itself uses, so what works here
//! works there.

mod sample;
mod screenshots;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use hub_audio::Audio;
use hub_core::ContentKind;
use hub_display::theme::look::BUILT_IN_THEME;
use hub_display::theme::making::{self, Scratch, create, pack};
use hub_display::theme::package::{self, Themes};
use hub_display::theme::ui;

use crate::app::App;
use crate::dirs::Dirs;
use crate::input::SharedInput;
use crate::programs;
use crate::session::Scan;
use crate::setup::Setup;
use crate::storage::Storage;

/// How to use the commands.
pub const USAGE: &str = "\
Usage:
  credenza theme new <name> [--content games,video,music,comics,photos] [--from <theme>] [--in <dir>]
                                   create a theme, with a guide for AI agents; in Credenza's own
                                   themes directory unless --in says where
  credenza theme check <dir or .zip>
                                   say what is wrong with a theme
  credenza theme preview <dir>     show a theme with a sample library, and edits as they are saved
  credenza theme preview <dir> --screenshots [--size 1920x1080]
                                   write pictures of it to <dir>/screenshots instead
  credenza theme pack <dir> [--out <file>]
                                   write a theme to a .zip, by default beside the directory";

/// Runs the command in `arguments`, which are those after `theme`. `data` is the data folder, if
/// it was named.
pub fn run(arguments: &[String], data: Option<PathBuf>) -> Result<()> {
    let Some((command, rest)) = arguments.split_first() else {
        bail!("{USAGE}");
    };
    match command.as_str() {
        "new" => {
            let ([name], options) = parse(rest, &["--content", "--from", "--in"], &[])?;
            let new = create::New {
                name,
                content: options.value("--content").map(contents).transpose()?,
                from: options.value("--from"),
            };
            let dirs = Dirs::resolve(data)?;
            let parent = options.value("--in").map(PathBuf::from);
            let parent = parent.unwrap_or_else(|| dirs.themes.clone());
            let ui = programs::ui_folder();
            let installed = Themes::installed(dirs.themes.clone(), &ui, dirs.unpacked.clone());
            let dir = create::create(&new, &parent, &installed, &ui)?;
            println!("{}", dir.display());
        }
        "check" => {
            let ([path], _) = parse(rest, &[], &[])?;
            let manifest = making::check(Path::new(path), &programs::ui_folder())?;
            println!("{} works", manifest.name);
        }
        "preview" => {
            let ([dir], options) = parse(rest, &["--size"], &["--screenshots"])?;
            let dir = Path::new(dir);
            if options.has("--screenshots") {
                let size = options.value("--size").map(size).transpose()?;
                screenshots::write(dir, size.unwrap_or((1920, 1080)))?;
            } else {
                ensure!(!options.has("--size"), "--size is for --screenshots");
                preview(dir)?;
            }
        }
        "pack" => {
            let ([dir], options) = parse(rest, &["--out"], &[])?;
            let file = {
                let out = options.value("--out").map(Path::new);
                pack::pack(Path::new(dir), out, &programs::ui_folder())?
            };
            println!("{}", file.display());
        }
        _ => bail!("unknown command {command:?}\n\n{USAGE}"),
    }
    Ok(())
}

/// The options given, with their values; empty for one that has none.
struct Options<'a>(Vec<(&'a str, &'a str)>);

impl<'a> Options<'a> {
    fn value(&self, name: &str) -> Option<&'a str> {
        let mut options = self.0.iter();
        options.find(|(option, _)| *option == name).map(|o| o.1)
    }

    fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }
}

/// Splits `arguments` into `N` plain ones and options: `valued` are followed by a value,
/// `flags` are not.
fn parse<'a, const N: usize>(
    arguments: &'a [String],
    valued: &[&str],
    flags: &[&str],
) -> Result<([&'a str; N], Options<'a>)> {
    let (mut plain, mut options) = (Vec::new(), Vec::new());
    let mut rest = arguments.iter().map(String::as_str);
    while let Some(argument) = rest.next() {
        if valued.contains(&argument) {
            let value = rest.next().filter(|value| !value.starts_with("--"));
            options.push((
                argument,
                value.with_context(|| format!("{argument} needs a value\n\n{USAGE}"))?,
            ));
        } else if flags.contains(&argument) {
            options.push((argument, ""));
        } else {
            ensure!(
                !argument.starts_with("--"),
                "unknown option {argument}\n\n{USAGE}"
            );
            plain.push(argument);
        }
    }
    match plain.try_into() {
        Ok(plain) => Ok((plain, Options(options))),
        Err(_) => bail!("{USAGE}"),
    }
}

/// Reads `games,video`.
fn contents(text: &str) -> Result<Vec<ContentKind>> {
    let kind = |name: &str| {
        let mut kinds = ContentKind::ALL.into_iter();
        let kind = kinds.find(|&kind| ui::slot(kind) == name.trim());
        kind.with_context(|| {
            format!("no content type {name:?}; there are: games, video, music, comics, photos")
        })
    };
    text.split(',').map(kind).collect()
}

/// Reads `1920x1080`.
fn size(text: &str) -> Result<(u32, u32)> {
    let size = text.split_once('x');
    let size = size.and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    let sensible = 320..=7680;
    size.filter(|(width, height)| sensible.contains(width) && sensible.contains(height))
        .with_context(|| format!("{text:?} is not a size like 1920x1080"))
}

/// Hub with the theme in `dir` and a sample library, keeping what it writes to itself.
struct Preview {
    app: App,
    _scratch: Scratch,
}

impl Preview {
    /// Opens the window.
    fn open(dir: &Path, input: SharedInput, audio: fn() -> Audio) -> Result<Self> {
        ensure!(
            dir.is_dir(),
            "{} is not a directory; to try an archive, put it in Credenza's themes directory",
            dir.display()
        );
        let dir = dir.canonicalize()?;
        let name = dir.file_name().and_then(|name| name.to_str());
        let name = name.context("the directory has no usable name")?;
        ensure!(
            name != BUILT_IN_THEME && !name.contains(','),
            "a theme's directory cannot be called {name:?}"
        );
        let parent = dir.parent().context("a theme cannot be a whole disk")?;
        let scratch = Scratch::new()?;
        let sample = sample::library(&scratch.0.join("artwork"))?;
        let dirs = Dirs::for_sample(&scratch.0, parent.into(), sample);
        let storage = Storage::in_memory()?;
        let mut setup = Setup::new(&storage.settings.borrow(), &dirs.default_roots);
        // Beside the editor.
        setup.display.fullscreen = false;
        let scan = Scan::start(&dirs, setup.roots.clone(), storage.store.clone())?;
        let opened = (storage, setup, scan);
        let app = App::start(
            dirs,
            opened,
            (input, None),
            audio,
            Rc::default(),
            Instant::now(),
            name,
        )?;
        Ok(Self {
            app,
            _scratch: scratch,
        })
    }
}

/// Shows the theme in `dir`, and edits to it, until the window is closed.
fn preview(dir: &Path) -> Result<()> {
    // Mistakes are for the log here: the window stays open while they are corrected.
    package::about(dir)?;
    let input = SharedInput::new();
    input.connect(Vec::new());
    let preview = Preview::open(dir, input, crate::audio)?;
    slint::run_event_loop().context("running the Slint event loop")?;
    let window = preview.app.frontend.appearance().window();
    slint_interpreter::ComponentHandle::hide(&window).context("closing the window")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(text: &str) -> Vec<String> {
        text.split(' ').map(String::from).collect()
    }

    #[test]
    fn arguments_are_told_apart() {
        let arguments = strings("a --in x --flag");
        let ([name], options) = parse(&arguments, &["--in"], &["--flag"]).unwrap();
        assert_eq!((name, options.value("--in")), ("a", Some("x")));
        assert!(options.has("--flag") && !options.has("--other"));
        for wrong in ["a b", "--in x", "a --in", "a --in --flag", "a --what"] {
            let arguments = strings(wrong);
            assert!(
                parse::<1>(&arguments, &["--in"], &["--flag"]).is_err(),
                "{wrong}"
            );
        }
        let both = [ContentKind::Game, ContentKind::Comic];
        assert_eq!(contents("games,comics").unwrap(), both);
        assert!(contents("radio").is_err());
        assert_eq!(size("1280x800").unwrap(), (1280, 800));
        assert!(size("1280").is_err() && size("1x1").is_err());
    }
}
