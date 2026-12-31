//! Installed themes (ADR-0016, ADR-0019).
//!
//! A theme is a directory, or a `.zip` of one, with a `theme.toml` and whatever
//! surfaces, images and fonts it brings. Themes come from strangers, so an
//! archive is checked while it is unpacked, and everything that can be wrong
//! with a theme is an error for the caller to fall back from.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use hub_core::{BINDING_CONTRACT_VERSION, ContentKind};
use serde::Deserialize;
use zip::ZipArchive;

use crate::theme::fields::{Changes, Fields};

/// What every theme has at its top.
pub const MANIFEST: &str = "theme.toml";
/// The largest archive to open, and the most to unpack from one.
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;
const MAX_FILES: usize = 2_000;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// What a theme's directory can have at its top that is for its author alone: the guide for
/// AI agents, what that refers to, and screenshots (see [`making`](crate::theme::making)).
const AUTHORING: [&str; 4] = ["AGENTS.md", "CLAUDE.md", "reference", "screenshots"];

/// Whether `path`, at the top of a theme's directory, is not part of the theme: something
/// for its author, or hidden.
pub fn is_authoring(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.starts_with('.') || AUTHORING.contains(&name))
}

/// A theme ready to be compiled.
#[derive(Debug)]
pub struct Theme {
    /// Where its files are.
    pub dir: PathBuf,
    /// The values it sets, for design tokens and for itself.
    pub fields: Fields,
    /// What the user has instead of some.
    pub changes: Changes,
}

/// `theme.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// What to call the theme.
    pub name: String,
    /// The theme's own version.
    pub version: String,
    /// Who made it.
    pub author: Option<String>,
    #[serde(rename = "contract_version")]
    _contract_version: i32,
    /// The content types it is made for; `None` for all.
    content: Option<Vec<StoredKind>>,
    /// The values it sets.
    #[serde(default)]
    pub fields: Fields,
}

impl Manifest {
    /// Whether the theme is made for `kind`.
    pub fn is_for(&self, kind: ContentKind) -> bool {
        let content = self.content.as_ref();
        content.is_none_or(|content| content.iter().any(|other| other.kind() == kind))
    }
}

/// A content type as it is written in a manifest.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum StoredKind {
    Games,
    Video,
    Music,
    Comics,
    Photos,
}

impl StoredKind {
    fn kind(self) -> ContentKind {
        match self {
            StoredKind::Games => ContentKind::Game,
            StoredKind::Video => ContentKind::Video,
            StoredKind::Music => ContentKind::Music,
            StoredKind::Comics => ContentKind::Comic,
            StoredKind::Photos => ContentKind::Photo,
        }
    }
}

/// The one field that says whether the rest can be understood.
#[derive(Deserialize)]
struct Contract {
    contract_version: i32,
}

/// Where one theme is.
enum Place {
    Directory(PathBuf),
    Archive(PathBuf),
}

/// Where themes are.
#[derive(Clone)]
pub struct Themes {
    /// Directories to look in; an earlier one wins.
    pub sources: Vec<PathBuf>,
    /// Where to unpack archives. Everything in it is ours.
    pub unpacked: PathBuf,
}

impl Themes {
    /// Those in the user's `own` directory, and those that come with Hub in its `ui`
    /// directory. Archives are unpacked to `unpacked`.
    pub fn installed(own: PathBuf, ui: &Path, unpacked: PathBuf) -> Self {
        Self {
            sources: vec![own, ui.join("themes")],
            unpacked,
        }
    }

    /// The names of the installed themes, whether or not they work.
    pub fn names(&self) -> BTreeSet<String> {
        let entries = self.sources.iter().flat_map(fs::read_dir).flatten();
        entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let is_archive = path.extension().is_some_and(|extension| extension == "zip");
                let name = if is_archive {
                    path.file_stem()?
                } else if path.join(MANIFEST).is_file() {
                    path.file_name()?
                } else {
                    return None;
                };
                Some(name.to_str()?.to_string())
            })
            .collect()
    }

    /// Finds the theme called `name`. In one place, a directory wins over an
    /// archive.
    fn find(&self, name: &str) -> Result<Place> {
        let mut parts = Path::new(name).components();
        let one_name = matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        );
        ensure!(one_name, "a theme is chosen by name, not by path");
        for source in &self.sources {
            let dir = source.join(name);
            if dir.join(MANIFEST).is_file() {
                return Ok(Place::Directory(dir));
            }
            let archive = source.join(format!("{name}.zip"));
            if archive.is_file() {
                return Ok(Place::Archive(archive));
            }
        }
        let installed: Vec<_> = self.names().into_iter().collect();
        bail!("no such theme; installed: {}", installed.join(", "))
    }

    /// Checks the theme called `name`, unpacking it if need be.
    pub fn load(&self, name: &str) -> Result<Theme> {
        match self.find(name)? {
            Place::Directory(dir) => read(dir),
            Place::Archive(archive) => {
                let unpacked = self.unpack(name, &archive);
                read(unpacked.context("unpacking the theme")?)
            }
        }
    }

    /// What the theme called `name` says about itself. Its surfaces can still
    /// turn out not to work; an archive is not unpacked for this.
    pub fn about(&self, name: &str) -> Result<Manifest> {
        let text = match self.find(name)? {
            Place::Directory(dir) => return about(&dir),
            Place::Archive(archive) => manifest_in(&archive)?,
        };
        parse(&text)
    }

    /// Where the theme called `name` is: a directory or an archive.
    pub fn path(&self, name: &str) -> Result<PathBuf> {
        let (Place::Directory(path) | Place::Archive(path)) = self.find(name)?;
        Ok(path)
    }

    /// Where the theme called `name` can be edited: its directory, unless it is
    /// an archive. The theme need not work.
    pub fn directory(&self, name: &str) -> Option<PathBuf> {
        let mut dirs = self.sources.iter().map(|source| source.join(name));
        dirs.find(|dir| dir.join(MANIFEST).is_file())
    }

    /// Unpacks `archive`, unless that has been done before, and
    /// returns the directory with the theme.
    fn unpack(&self, name: &str, archive: &Path) -> Result<PathBuf> {
        let file = File::open(archive)?;
        let size = file.metadata()?.len();
        ensure!(size <= MAX_ARCHIVE_BYTES, "the archive is too large");
        let mut hasher = DefaultHasher::new();
        (size, file.metadata()?.modified()?).hash(&mut hasher);
        let target = self
            .unpacked
            .join(format!("{name}-{:016x}", hasher.finish()));

        if !target.is_dir() {
            self.forget(name);
            // Unpack beside it and rename, so that `target` is never half done.
            let partial = self.unpacked.join(format!("{name}.partial"));
            if partial.exists() {
                fs::remove_dir_all(&partial)?;
            }
            fs::create_dir_all(&partial)?;
            if let Err(error) = extract(file, &partial, MAX_UNPACKED_BYTES) {
                // The next attempt clears it too; this only saves the space.
                let _ = fs::remove_dir_all(&partial);
                return Err(error);
            }
            fs::rename(&partial, &target)?;
        }
        Ok(theme_root(target))
    }

    /// Deletes what earlier versions of a theme were unpacked to.
    fn forget(&self, name: &str) {
        let Ok(entries) = fs::read_dir(&self.unpacked) else {
            return; // Never created.
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let hash = file_name
                .to_str()
                .and_then(|file| file.strip_prefix(name)?.strip_prefix('-'));
            // `name` can itself start the name of another theme.
            let ours = |hash: &str| hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit());
            if hash.is_some_and(ours)
                && let Err(error) = fs::remove_dir_all(entry.path())
            {
                tracing::warn!(path = %entry.path().display(), %error, "cannot delete an old theme");
            }
        }
    }
}

/// Reads the theme at `path`: a directory, or an archive, which is unpacked into the empty
/// directory `scratch`.
pub fn open(path: &Path, scratch: &Path) -> Result<Theme> {
    if path.is_dir() {
        return read(path.into());
    }
    let archive = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    ensure!(
        archive.metadata()?.len() <= MAX_ARCHIVE_BYTES,
        "the archive is too large"
    );
    extract(archive, scratch, MAX_UNPACKED_BYTES).context("unpacking the theme")?;
    read(theme_root(scratch.into()))
}

/// Reads and checks the manifest of the theme in `dir`.
pub fn about(dir: &Path) -> Result<Manifest> {
    let manifest = File::open(dir.join(MANIFEST)).context("reading theme.toml")?;
    parse(&read_manifest(manifest)?)
}

/// Reads the theme in `dir`.
pub fn read(dir: PathBuf) -> Result<Theme> {
    let manifest = about(&dir)?;
    tracing::info!(
        name = manifest.name,
        version = manifest.version,
        author = manifest.author,
        dir = %dir.display(),
        "theme"
    );
    Ok(Theme {
        dir,
        fields: manifest.fields,
        changes: Changes::new(),
    })
}

/// Checks the text of a manifest.
fn parse(text: &str) -> Result<Manifest> {
    // First, because a manifest for another version may have other fields.
    let Contract { contract_version } = toml::from_str(text).context("reading theme.toml")?;
    ensure!(
        contract_version == BINDING_CONTRACT_VERSION,
        "the theme is made for contract version {contract_version}, but this Credenza has \
         {BINDING_CONTRACT_VERSION}"
    );
    toml::from_str(text).context("reading theme.toml")
}

/// Reads a manifest, which cannot be so large as to be something else.
fn read_manifest(file: impl Read) -> Result<String> {
    let mut text = String::new();
    let mut limited = file.take(MAX_MANIFEST_BYTES + 1);
    limited
        .read_to_string(&mut text)
        .context("reading theme.toml")?;
    ensure!(
        text.len() as u64 <= MAX_MANIFEST_BYTES,
        "theme.toml is too large"
    );
    Ok(text)
}

/// The text of the manifest in an archive: at the top, or in the only directory
/// that has one, as in [`theme_root`].
fn manifest_in(archive: &Path) -> Result<String> {
    let file = File::open(archive)?;
    ensure!(
        file.metadata()?.len() <= MAX_ARCHIVE_BYTES,
        "the archive is too large"
    );
    let mut archive = ZipArchive::new(file)?;
    if let Some(index) = archive.index_for_name(MANIFEST) {
        return read_manifest(archive.by_index(index)?);
    }
    let mut inner = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index)?;
        let name = entry.name()?;
        if let Some((_, MANIFEST)) = name.split_once('/') {
            inner.push(index);
        }
    }
    match inner[..] {
        [index] => read_manifest(archive.by_index(index)?),
        _ => bail!("the archive has no theme.toml"),
    }
}

/// Unpacks an archive into the empty directory `target`. Paths that lead out of
/// it, links, and archives that unpack to more than `max_bytes` are errors.
fn extract(archive: File, target: &Path, max_bytes: u64) -> Result<()> {
    let mut archive = ZipArchive::new(archive)?;
    ensure!(archive.len() <= MAX_FILES, "the archive has too many files");
    let mut left = max_bytes;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name()?.into_owned();
        let Some(path) = entry.enclosed_name() else {
            bail!("the archive has an unsafe path: {name:?}");
        };
        ensure!(!entry.is_symlink(), "the archive has a link: {name:?}");
        let path = target.join(path);
        if entry.is_dir() {
            fs::create_dir_all(path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Count what comes out: the size an archive declares can be a lie.
        let mut file = File::create_new(&path).with_context(|| format!("unpacking {name:?}"))?;
        let written = std::io::copy(&mut entry.by_ref().take(left + 1), &mut file)?;
        ensure!(written <= left, "the archive unpacks to too much");
        left -= written;
    }
    Ok(())
}

/// The directory with the manifest: `dir`, or the only one in it, since zipping
/// a folder usually puts the folder itself into the archive.
fn theme_root(dir: PathBuf) -> PathBuf {
    if dir.join(MANIFEST).is_file() {
        return dir;
    }
    let inner = fs::read_dir(&dir).into_iter().flatten().flatten();
    let mut themes = inner
        .map(|entry| entry.path())
        .filter(|path| path.join(MANIFEST).is_file());
    match (themes.next(), themes.next()) {
        (Some(only), None) => only,
        _ => dir,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    /// A directory of themes that deletes itself.
    struct Fixture(Themes);

    impl Fixture {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("hub-themes-{}-{name}", std::process::id()));
            fs::create_dir_all(root.join("themes")).unwrap();
            Self(Themes {
                sources: vec![root.join("themes")],
                unpacked: root.join("unpacked"),
            })
        }

        fn zip(&self, name: &str, files: &[(&str, &str)]) {
            let path = self.0.sources[0].join(format!("{name}.zip"));
            let mut zip = ZipWriter::new(File::create(path).unwrap());
            for (file, contents) in files {
                let options = SimpleFileOptions::default();
                match contents.strip_prefix("-> ") {
                    Some(target) => zip.add_symlink(*file, target, options).unwrap(),
                    None => {
                        zip.start_file(*file, options).unwrap();
                        zip.write_all(contents.as_bytes()).unwrap();
                    }
                }
            }
            zip.finish().unwrap();
        }

        fn error(&self, name: &str) -> String {
            format!("{:#}", self.0.load(name).unwrap_err())
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(self.0.unpacked.parent().unwrap()).unwrap();
        }
    }

    fn manifest(contract: i32) -> String {
        format!("name = 'T'\nversion = '1'\ncontract_version = {contract}\n[fields]\ngap = 20")
    }

    #[test]
    fn archives_and_directories_are_found_by_name() {
        let themes = Fixture::new("found");
        let manifest = manifest(BINDING_CONTRACT_VERSION);
        themes.zip(
            "flat",
            &[("theme.toml", &manifest), ("img/a.svg", "<svg/>")],
        );
        themes.zip("folder", &[("My Theme/theme.toml", &manifest)]);
        let dir = themes.0.sources[0].join("dir");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(MANIFEST), &manifest).unwrap();
        fs::create_dir(themes.0.sources[0].join("not a theme")).unwrap();

        assert_eq!(Vec::from_iter(themes.0.names()), ["dir", "flat", "folder"]);
        let flat = themes.0.load("flat").unwrap();
        assert!(flat.dir.join("img/a.svg").is_file());
        assert!(flat.fields.names().eq(["gap"]));
        assert_eq!(themes.0.load("flat").unwrap().dir, flat.dir);
        assert!(themes.0.load("folder").unwrap().dir.ends_with("My Theme"));
        assert_eq!(themes.0.load("dir").unwrap().dir, dir);
        assert_eq!(themes.0.directory("dir"), Some(dir));
        assert_eq!(themes.0.directory("flat"), None);
        for name in ["dir", "flat", "folder"] {
            assert_eq!(themes.0.about(name).unwrap().name, "T");
        }
    }

    #[test]
    fn a_wrong_field_is_named() {
        let text = manifest(BINDING_CONTRACT_VERSION) + "\nitems-view = 'spiral'";
        let error = format!("{:#}", parse(&text).unwrap_err());
        assert!(
            error.contains("items-view") && error.contains("spiral"),
            "{error}"
        );
    }

    #[test]
    fn a_changed_archive_replaces_what_was_unpacked() {
        let themes = Fixture::new("changed");
        let manifest = manifest(BINDING_CONTRACT_VERSION);
        themes.zip("a", &[("theme.toml", &manifest)]);
        themes.zip("a-b", &[("theme.toml", &manifest)]);
        let (old, other) = (themes.0.load("a").unwrap(), themes.0.load("a-b").unwrap());
        themes.zip("a", &[("theme.toml", &manifest), ("new.svg", "")]);
        let new = themes.0.load("a").unwrap();
        assert!(new.dir.join("new.svg").is_file());
        assert!(!old.dir.exists());
        assert!(other.dir.exists());
    }

    #[test]
    fn hostile_archives_are_refused() {
        let themes = Fixture::new("hostile");
        themes.zip("up", &[("../../escaped.txt", "x")]);
        // The writer would drop a leading slash, so put it in afterwards.
        themes.zip("root", &[("!tmp/hub-escaped.txt", "x")]);
        let path = themes.0.sources[0].join("root.zip");
        let mut bytes = fs::read(&path).unwrap();
        for start in 0..bytes.len() - 4 {
            if &bytes[start..start + 4] == b"!tmp" {
                bytes[start] = b'/';
            }
        }
        fs::write(&path, bytes).unwrap();
        themes.zip("link", &[("a", "-> /etc/passwd")]);
        assert!(themes.error("up").contains("unsafe path"));
        // An absolute path is taken as relative, and there is no theme in that.
        assert!(themes.error("root").contains("theme.toml"));
        assert!(!Path::new("/tmp/hub-escaped.txt").exists());
        assert!(themes.error("link").contains("a link"));
        let left: Vec<_> = fs::read_dir(&themes.0.unpacked).unwrap().collect();
        assert_eq!(left.len(), 1, "only the harmless one: {left:?}");

        themes.zip("big", &[("a", "12345"), ("b", "67890")]);
        let open = || File::open(themes.0.sources[0].join("big.zip")).unwrap();
        for (max, fits) in [(9, false), (10, true)] {
            let target = themes.0.unpacked.join(max.to_string());
            fs::create_dir(&target).unwrap();
            assert_eq!(extract(open(), &target, max).is_ok(), fits);
        }
        fs::write(themes.0.sources[0].join("junk.zip"), "junk").unwrap();
        assert!(themes.0.load("junk").is_err());
    }

    #[test]
    fn unusable_themes_say_why() {
        let themes = Fixture::new("unusable");
        let newer = manifest(BINDING_CONTRACT_VERSION + 1) + "\n[from-the-future]";
        themes.zip("newer", &[("theme.toml", &newer)]);
        themes.zip(
            "typo",
            &[(
                "theme.toml",
                &(manifest(BINDING_CONTRACT_VERSION) + "\n[token]"),
            )],
        );
        themes.zip("none", &[("readme.txt", "")]);
        assert!(themes.error("newer").contains("contract version"));
        // Without unpacking, too.
        for (name, reason) in [
            ("newer", "contract version"),
            ("typo", "token"),
            ("none", "theme.toml"),
        ] {
            let error = format!("{:#}", themes.0.about(name).unwrap_err());
            assert!(error.contains(reason), "{error}");
        }
        assert!(themes.error("typo").contains("token"));
        assert!(themes.error("none").contains("theme.toml"));
        assert!(
            themes
                .error("missing")
                .contains("installed: newer, none, typo")
        );
        assert!(themes.error("../themes").contains("by name"));
        assert!(themes.error("").contains("by name"));
    }
}
