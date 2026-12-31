//! `theme new`: a theme to start from, and what an AI agent needs to go on with it.
//!
//! A theme is made far from Hub's source, so the guide says everything there is to know,
//! and the contract and the built-in surfaces are put beside it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use hub_core::{BINDING_CONTRACT_VERSION, ContentKind};
use toml_edit::{Array, DocumentMut, value};

use super::{Scratch, check, files, kinds};
use crate::theme::look::BUILT_IN_THEME;
use crate::theme::package::{self, MANIFEST, Manifest, Themes};
use crate::theme::ui;

/// The guide, but for what depends on the theme. It is not called `AGENTS.md` here, as agents
/// working on Hub would take it as meant for them.
const GUIDE: &str = include_str!("guide.md");
/// What Claude Code reads; it has the guide included.
const CLAUDE: &str = "@AGENTS.md\n";
/// The documentation for people, part of which is the reference in the guide.
const THEMES: &str = include_str!("../../../../../wiki/Making-a-Theme.md");
/// Around that part.
const REFERENCE: [&str; 2] = ["<!-- reference -->\n", "<!-- /reference -->"];
/// The files of the contract, in Hub's `ui` directory.
const CONTRACT: [&str; 4] = [
    "contract.slint",
    "shared.slint",
    "texts.slint",
    "tokens.slint",
];

/// What to create.
pub struct New<'a> {
    pub name: &'a str,
    /// What it is for; `None` for the same as the theme it is made from, or for all.
    pub content: Option<Vec<ContentKind>>,
    /// The installed theme to start with a copy of.
    pub from: Option<&'a str>,
}

/// Creates a theme in `parent` and returns its directory. It is not called like one of those
/// `installed`. `ui` is Hub's directory with the shell.
pub fn create(new: &New, parent: &Path, installed: &Themes, ui: &Path) -> Result<PathBuf> {
    let name = new.name.trim();
    let harmless = |c: char| c.is_alphanumeric() || " -_.".contains(c);
    ensure!(
        name.starts_with(char::is_alphanumeric) && name.chars().all(harmless),
        "a theme's name has letters, digits, spaces, dots, - and _, and begins with a letter or \
         digit"
    );
    ensure!(
        name != BUILT_IN_THEME && !installed.names().contains(name),
        "there is a theme called {name:?} already"
    );
    fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let target = parent.canonicalize()?.join(name);
    fs::create_dir(&target).with_context(|| format!("creating {}", target.display()))?;
    let filled = fill(&target, name, new, installed, ui);
    if filled.is_err() {
        // Nothing is in it but what was just put there.
        let _ = fs::remove_dir_all(&target);
    }
    filled.map(|()| target)
}

/// Puts everything into the empty directory `target`.
fn fill(target: &Path, name: &str, new: &New, installed: &Themes, ui: &Path) -> Result<()> {
    let manifest = match new.from {
        Some(from) => {
            copy_theme(from, target, installed, ui)?;
            let text = fs::read_to_string(target.join(MANIFEST))?;
            renamed(&text, name, new.content.as_deref())?
        }
        None => blank(name, new.content.as_deref()),
    };
    fs::write(target.join(MANIFEST), manifest)?;
    let manifest = check(target, ui).context("the new theme does not work")?;
    write_guide(target, &manifest, ui)
}

/// Copies the theme called `from` to `target`.
fn copy_theme(from: &str, target: &Path, installed: &Themes, ui: &Path) -> Result<()> {
    if from == BUILT_IN_THEME {
        // The rest of that directory is Hub's, for every theme to import.
        let surfaces = ui::built_in(ui);
        for file in ui::SURFACES.iter().chain([&MANIFEST]) {
            fs::copy(surfaces.join(file), target.join(file))?;
        }
        return Ok(());
    }
    let scratch = Scratch::new()?;
    let source = installed.path(from)?;
    let source = package::open(&source, &scratch.0)?.dir;
    for file in files(&source)? {
        let to = target.join(&file);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source.join(&file), to)?;
    }
    Ok(())
}

/// A manifest with nothing special in it.
fn blank(name: &str, content: Option<&[ContentKind]>) -> String {
    let content = content.unwrap_or(&ContentKind::ALL);
    format!(
        "name = {}\nversion = \"0.1\"\ncontract_version = {BINDING_CONTRACT_VERSION}\n\
         content = {}\n\n\
         # These are the defaults, to start from; AGENTS.md lists them all.\n\
         [fields]\n\
         background = \"#0b0b0d\"\n\
         surface = \"#1a1a1e\"\n\
         surface-focused = \"#c80813\"\n\
         text = \"#ffffff\"\n\
         text-dim = \"#a6a6ad\"\n\
         accent = \"#ff4a53\"\n\n\
         # What users can choose in the settings: how lists are laid out.\n\
         [fields.collections-view]\n\
         type = \"choice\"\n\
         value = \"grid\"\n\
         configurable = true\n\n\
         [fields.items-view]\n\
         type = \"choice\"\n\
         value = \"grid\"\n\
         configurable = true\n",
        value(name).to_string().trim(),
        names(content),
    )
}

/// `manifest`, with its comments, for a theme of another name.
fn renamed(manifest: &str, name: &str, content: Option<&[ContentKind]>) -> Result<String> {
    let mut manifest: DocumentMut = manifest.parse()?;
    manifest["name"] = value(name);
    manifest["version"] = value("0.1");
    if let Some(content) = content {
        manifest["content"] = value(names(content));
    }
    Ok(manifest.to_string())
}

fn names(content: &[ContentKind]) -> Array {
    content.iter().map(|&kind| ui::slot(kind)).collect()
}

/// Writes the guide, and what it refers to.
fn write_guide(target: &Path, manifest: &Manifest, ui: &Path) -> Result<()> {
    let hub = std::env::current_exe().context("finding out where Credenza is")?;
    let made_for: Vec<_> = kinds(manifest).map(ui::slot).collect();
    let guide = GUIDE
        .replace("{{name}}", &manifest.name)
        .replace("{{content}}", &made_for.join(", "))
        .replace("{{hub}}", &format!("\"{}\"", hub.display()))
        .replace("{{reference}}", reference());
    fs::write(target.join("AGENTS.md"), guide)?;
    fs::write(target.join("CLAUDE.md"), CLAUDE)?;

    let reference = target.join("reference");
    let hub = reference.join("credenza");
    fs::create_dir_all(&hub)?;
    for file in CONTRACT {
        fs::copy(ui.join(file), hub.join(file))?;
    }
    copy_dir(&ui::built_in(ui), &hub.join("surfaces"))?;
    for kind in kinds(manifest) {
        let example = example(kind);
        let to = reference.join("themes").join(example);
        copy_dir(&ui.join("themes").join(example), &to)?;
    }
    Ok(())
}

/// A theme that comes with Hub and shows well what a theme for `kind` can do.
fn example(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Game => "ps4",
        ContentKind::Video => "netflix",
        ContentKind::Music => "spotify",
        ContentKind::Comic => "bookshelf",
        ContentKind::Photo => "gallery",
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for file in files(from)? {
        fs::copy(from.join(&file), to.join(&file))?;
    }
    Ok(())
}

/// What `wiki/Making-a-Theme.md` says about the contract.
fn reference() -> &'static str {
    let [begin, end] = REFERENCE;
    let after = THEMES.split_once(begin).map_or("", |(_, after)| after);
    after.split_once(end).map_or("", |(part, _)| part).trim()
}

#[cfg(test)]
mod tests {
    use super::super::Scratch;
    use super::*;

    fn create(new: &New, parent: &Path) -> Result<PathBuf> {
        let ui = ui::source();
        let own = parent.join("installed");
        let installed = Themes::installed(own, &ui, parent.join("unpacked"));
        super::create(new, parent, &installed, &ui)
    }

    #[test]
    fn a_new_theme_works_and_has_a_guide() {
        let scratch = Scratch::new().unwrap();
        let new = New {
            name: "Mine \u{e9}",
            content: Some(vec![ContentKind::Music, ContentKind::Comic]),
            from: None,
        };
        // As this checks it, too.
        let dir = create(&new, &scratch.0).unwrap();
        let manifest = package::about(&dir).unwrap();
        assert_eq!(manifest.name, "Mine \u{e9}");
        let made_for: Vec<_> = kinds(&manifest).collect();
        assert_eq!(made_for, [ContentKind::Music, ContentKind::Comic]);
        let guide = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(guide.contains("music, comics") && !guide.contains("{{"));
        assert!(
            dir.join("reference/credenza/surfaces/cover.slint")
                .is_file()
        );
        assert!(dir.join("reference/themes/spotify/theme.toml").is_file());
        assert_eq!(files(&dir).unwrap(), [Path::new(MANIFEST)]);
        assert!(create(&new, &scratch.0).is_err(), "it is there");
        for name in ["", "../up", ".hidden", "a,b", "default", "netflix"] {
            let new = New {
                name,
                content: None,
                from: None,
            };
            assert!(create(&new, &scratch.0).is_err(), "{name}");
        }
    }

    #[test]
    fn a_theme_can_start_as_a_copy() {
        let scratch = Scratch::new().unwrap();
        let copy = |name, from| {
            let new = New {
                name,
                content: None,
                from: Some(from),
            };
            create(&new, &scratch.0)
        };
        let films = copy("films", "cinema").unwrap();
        assert!(films.join("stage.svg").is_file());
        let text = fs::read_to_string(films.join(MANIFEST)).unwrap();
        assert!(
            text.contains("name = \"films\"") && text.contains("# "),
            "{text}"
        );
        let games = copy("games", BUILT_IN_THEME).unwrap();
        assert_eq!(files(&games).unwrap().len(), ui::SURFACES.len() + 1);
        assert!(copy("nothing", "no such theme").is_err());
        assert!(!scratch.0.join("nothing").exists());
    }

    /// The reference is all an agent has, so nothing may be missing from it, and it cannot
    /// point at places in this repository.
    #[test]
    fn the_reference_is_complete() {
        let reference = reference();
        let ui = ui::source();
        let window = ui::compile_plain(&ui, [&ui::built_in(&ui); 5]).unwrap();
        let tokens = window.global_properties("GamesTheme").unwrap();
        for (token, _) in tokens {
            assert!(reference.contains(&format!("`{token}`")), "{token}");
        }
        for surface in ui::SURFACES {
            assert!(reference.contains(&format!("`{surface}`")), "{surface}");
        }
        for place in ["crates/", "wiki/"] {
            assert!(!reference.contains(place), "{place}");
        }
    }
}
