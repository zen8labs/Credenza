//! Making themes: a new one with a guide for an AI agent, checking one, and packing it
//! (ADR-0027).
//!
//! Everything goes through the loader and the compiler Hub itself uses, so what works here
//! works there.

pub mod create;
pub mod pack;

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, ensure};
use hub_core::ContentKind;

use crate::theme::fields;
use crate::theme::look;
use crate::theme::package::{self, Manifest, Theme};
use crate::theme::ui;

/// A directory of our own for the time of a command.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Result<Self> {
        let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let name = format!("hub-theme-{}-{}", std::process::id(), started.as_nanos());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, dir = %self.0.display(), "cannot delete a temporary directory");
        }
    }
}

/// The files of the theme in `dir`, relative to it and in order, without what is there for
/// its author alone.
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(inner) = pending.pop() {
        let entries = fs::read_dir(&inner).with_context(|| format!("reading {}", inner.display()));
        for entry in entries? {
            let path = entry?.path();
            if inner == dir && package::is_authoring(&path) {
                continue;
            }
            let kind = fs::symlink_metadata(&path)?.file_type();
            let name = path.strip_prefix(dir)?.to_path_buf();
            ensure!(!kind.is_symlink(), "{} is a link", name.display());
            if kind.is_dir() {
                pending.push(path);
            } else {
                files.push(name);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Checks everything about the theme at `path` that can be checked without looking at it. `ui`
/// is Hub's directory with the shell.
pub fn check(path: &Path, ui: &Path) -> Result<Manifest> {
    let scratch = Scratch::new()?;
    let theme = package::open(path, &scratch.0)?;
    let manifest = package::about(&theme.dir)?;
    let made_for: Vec<_> = kinds(&manifest).collect();
    ensure!(
        !made_for.is_empty(),
        "`content` in theme.toml names no type of content"
    );
    let warnings = check_files(&theme.dir)?;
    for warning in warnings.into_iter().chain(check_fields(&theme, ui)?) {
        eprintln!("warning: {warning}");
    }
    let themes = ContentKind::ALL.map(|kind| {
        if manifest.is_for(kind) {
            package::read(theme.dir.clone())
        } else {
            look::read_default(ui, kind)
        }
    });
    let [games, video, music, comics, photos] = themes;
    ui::check(ui, &[games?, video?, music?, comics?, photos?])?;
    Ok(manifest)
}

/// The types the theme with `manifest` is made for.
pub fn kinds(manifest: &Manifest) -> impl Iterator<Item = ContentKind> {
    ContentKind::ALL
        .into_iter()
        .filter(|&kind| manifest.is_for(kind))
}

/// Finds mistakes with files the compiler does not see: images that are missing, or outside
/// the theme, where others will not have them, are errors; files that do nothing are returned as warnings.
fn check_files(dir: &Path) -> Result<Vec<String>> {
    let files = files(dir)?;
    let is_slint = |file: &&PathBuf| file.extension().is_some_and(|end| end == "slint");
    let mut sources = Vec::new();
    for file in files.iter().filter(is_slint) {
        let source = fs::read_to_string(dir.join(file));
        let source = source.with_context(|| format!("reading {}", file.display()))?;
        for asset in ui::assets(&source) {
            if asset.starts_with("data:") || asset.starts_with('@') {
                continue;
            }
            let place = file.parent().unwrap_or(Path::new("")).join(&asset);
            ensure!(
                stays_inside(&place),
                "{}: {asset:?} is outside the theme; copy it into the theme's directory",
                file.display()
            );
            ensure!(
                dir.join(place).is_file(),
                "{}: there is no file {asset:?}",
                file.display()
            );
        }
        sources.push((file, source));
    }
    let used = |file: &Path| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let mut others = sources.iter().filter(|(other, _)| *other != file);
        others.any(|(_, source)| source.contains(&*name))
    };
    let unused = files.iter().filter(is_slint).filter(|file| {
        let is_surface = ui::SURFACES.iter().any(|name| ***file == *Path::new(name));
        !is_surface && !used(file)
    });
    let warn = |file: &PathBuf| {
        format!(
            "{} is not used: it is not a surface ({}), and no other file imports it",
            file.display(),
            ui::SURFACES.join(", ")
        )
    };
    Ok(unused.map(warn).collect())
}

/// Finds fields that do nothing: they are no design tokens, and no file reads them.
fn check_fields(theme: &Theme, ui: &Path) -> Result<Vec<String>> {
    let tokens = fields::tokens(ui)?;
    let mut sources = String::new();
    for file in files(&theme.dir)? {
        if file.extension().is_some_and(|end| end == "slint") {
            sources += &fs::read_to_string(theme.dir.join(file))?;
        }
    }
    let used = |name: &str| {
        let end = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-');
        let name = format!("Fields.{name}");
        sources.split(&name).skip(1).any(end)
    };
    let unused = theme.fields.own(&tokens).filter(|name| !used(name));
    let warn = |name| {
        format!(
            "the field {name:?} does nothing: it is no design token, and no file uses `Fields.{name}`"
        )
    };
    Ok(unused.map(warn).collect())
}

/// Whether a relative `path` leads nowhere above where it starts.
fn stays_inside(path: &Path) -> bool {
    let mut depth = 0;
    path.components().all(|part| {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => depth -= 1,
            Component::RootDir | Component::Prefix(_) => return false,
        }
        depth >= 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A theme with these files besides its manifest.
    fn theme(files: &[(&str, &str)]) -> Scratch {
        let theme = Scratch::new().unwrap();
        let manifest = format!(
            "name = 'T'\nversion = '1'\ncontent = ['music']\ncontract_version = {}",
            hub_core::BINDING_CONTRACT_VERSION
        );
        fs::write(theme.0.join(package::MANIFEST), manifest).unwrap();
        for (name, contents) in files {
            fs::write(theme.0.join(name), contents).unwrap();
        }
        theme
    }

    #[test]
    fn mistakes_are_reported_with_their_place() {
        let error = |files: &[(&str, &str)]| {
            let theme = theme(files);
            format!("{:#}", check(&theme.0, &ui::source()).unwrap_err())
        };
        let syntax = error(&[("backdrop.slint", "\nexport component {")]);
        assert!(syntax.contains("backdrop.slint:2"), "{syntax}");
        let card = fs::read_to_string(ui::source().join("surfaces/item-card.slint")).unwrap();
        let image = "\nexport component Extra { Image { source: @image-url(\"no.svg\"); } }";
        let card = card + image;
        let missing = error(&[("item-card.slint", &card)]);
        assert!(missing.contains("no.svg"), "{missing}");
        // The mistake is in the theme, but shows in a surface of Hub's.
        let bare = error(&[("item-card.slint", "export component ItemCard { }")]);
        assert!(bare.contains("surfaces/carousel.slint"), "{bare}");
        for path in ["/etc/x.svg", "../x.svg"] {
            let outside = error(&[("item-card.slint", &card.replace("no.svg", path))]);
            assert!(outside.contains("outside the theme"), "{outside}");
        }
    }

    #[test]
    fn a_field_that_does_nothing_is_noticed() {
        let files = theme(&[("item-card.slint", "Fields.glow-more Fields.shine;")]);
        let fields = "gap = 3\nglow = 1\nshine = 2\nbackgruond = '#ffffff'";
        let theme = Theme {
            dir: files.0.clone(),
            fields: toml::from_str(fields).unwrap(),
            changes: Default::default(),
        };
        let warnings = check_fields(&theme, &ui::source()).unwrap();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("\"backgruond\"") && warnings[1].contains("\"glow\""));
    }

    #[test]
    fn a_file_that_does_nothing_is_noticed() {
        let theme = theme(&[
            ("item_card.slint", ""),
            ("list.slint", "import { A } from \"part.slint\";"),
            ("part.slint", ""),
        ]);
        fs::create_dir(theme.0.join("reference")).unwrap();
        fs::write(theme.0.join("reference/x.slint"), "").unwrap();
        let warnings = check_files(&theme.0).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("item_card.slint"));
    }
}
