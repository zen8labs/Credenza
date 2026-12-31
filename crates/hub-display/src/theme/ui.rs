//! Compiling the window at runtime: Hub's shell around the surfaces of one theme
//! per content type (invariant #4, ADR-0019, ADR-0022).
//!
//! The shell and the surfaces are compiled together, so the Slint compiler
//! itself checks a theme against the contract. A theme supplies the surfaces it
//! wants to change; the built-in ones stand in for the rest.
//!
//! In Slint a global exists once per window, and a file is compiled once. For each
//! content type to have its own `Theme` and surfaces, the compiler is shown a copy of
//! Hub's files and of the theme's for each type, in directories that do not exist
//! (`Files`). There is one more copy for Hub's own pages, always with the built-in surfaces.

use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use hub_core::{BINDING_CONTRACT_VERSION, ContentKind};
use slint_interpreter::{Compiler, ComponentDefinition, ComponentInstance, Value};

use crate::theme::fields::{self, Fields, Set};
use crate::theme::package::Theme;
use crate::theme::shading::Shading;

/// The window component `shell.slint` exports.
const WINDOW: &str = "HubWindow";

/// The files a theme can supply. The built-in ones are in `ui/surfaces/`.
pub const SURFACES: [&str; 7] = [
    "backdrop.slint",
    "carousel.slint",
    "detail-pane.slint",
    "item-card.slint",
    "library-view.slint",
    "list.slint",
    "shelf-row.slint",
];

/// The directory of the shell and the built-in surfaces in the source, for a Hub that Cargo has
/// built.
pub fn source() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui")
}

/// Where the built-in theme is, in the `ui` directory.
pub fn built_in(ui: &Path) -> PathBuf {
    ui.join("surfaces")
}

/// Whose files there is a copy of: Hub's own look, which no theme changes (ADR-0045), and that
/// of each content type.
pub const LOOKS: [Option<ContentKind>; 6] = [
    None,
    Some(ContentKind::Game),
    Some(ContentKind::Video),
    Some(ContentKind::Music),
    Some(ContentKind::Comic),
    Some(ContentKind::Photo),
];

/// The place of `look` among the [`LOOKS`].
pub fn place(look: Option<ContentKind>) -> usize {
    look.map_or(0, |kind| 1 + kind as usize)
}

/// What the files of `kind` are called in the UI: the library `@games` and so on.
pub fn slot(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Game => "games",
        ContentKind::Video => "video",
        ContentKind::Music => "music",
        ContentKind::Comic => "comics",
        ContentKind::Photo => "photos",
    }
}

/// The same for one of the [`LOOKS`].
pub fn slot_of(look: Option<ContentKind>) -> &'static str {
    look.map_or("shell", slot)
}

/// The global with the design tokens of one of the [`LOOKS`].
pub fn tokens_of(look: Option<ContentKind>) -> &'static str {
    match look {
        None => "ShellTheme",
        Some(ContentKind::Game) => "GamesTheme",
        Some(ContentKind::Video) => "VideoTheme",
        Some(ContentKind::Music) => "MusicTheme",
        Some(ContentKind::Comic) => "ComicsTheme",
        Some(ContentKind::Photo) => "PhotosTheme",
    }
}

/// The global with the fields a theme for `kind` has of its own.
pub fn own_fields_of(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Game => "GamesFields",
        ContentKind::Video => "VideoFields",
        ContentKind::Music => "MusicFields",
        ContentKind::Comic => "ComicsFields",
        ContentKind::Photo => "PhotosFields",
    }
}

/// A window that is ready to be created.
pub struct Checked {
    definition: ComponentDefinition,
    /// What the themes set.
    fields: Vec<Set>,
    shading: Shading,
}

/// Compiles the window with the theme of each type in `themes`, which are in the
/// order of [`ContentKind::ALL`], and checks their fields.
pub fn check(ui: &Path, themes: &[Theme; 5]) -> Result<Checked> {
    let files = themes.each_ref();
    let files = files.map(|theme| (theme.dir.as_path(), &theme.fields));
    let definition = compile(ui, files)?;
    let mut fields = Vec::new();
    for (&kind, theme) in ContentKind::ALL.iter().zip(themes) {
        fields.extend(theme.fields.resolve(&definition, kind, &theme.changes)?);
    }
    Ok(Checked {
        definition,
        fields,
        shading: Shading::new(ui, themes),
    })
}

impl Checked {
    /// Creates the window.
    pub fn open(self) -> Result<ComponentInstance> {
        let window = self.definition.create().context("creating the window")?;
        verify_contract(&window)?;
        for field in self.fields {
            field.apply(&window)?;
        }
        self.shading.attach(&window);
        Ok(window)
    }
}

/// Checks that the shell on disk speaks this core's version of the contract: a
/// packaged build can bring the wrong one.
fn verify_contract(window: &ComponentInstance) -> Result<()> {
    let version = window
        .get_global_property("Contract", "version")
        .map_err(|error| anyhow!("the UI has no Contract.version: {error:?}"))?;
    ensure!(
        version == Value::Number(BINDING_CONTRACT_VERSION.into()),
        "the UI has contract version {version:?}, the core {BINDING_CONTRACT_VERSION}"
    );
    Ok(())
}

/// The same for themes without fields.
#[cfg(test)]
pub fn compile_plain(ui: &Path, themes: [&Path; 5]) -> Result<ComponentDefinition> {
    let fields = Fields::default();
    compile(ui, themes.map(|dir| (dir, &fields)))
}

/// Compiles the window from the `ui` directory with the theme of each type in
/// `themes`: its directory, and its fields. The error lists what is wrong and where.
fn compile(ui: &Path, themes: [(&Path, &Fields); 5]) -> Result<ComponentDefinition> {
    let tokens = fields::tokens(ui)?;
    let [games, video, music, comics, photos] = themes;
    let hub = Fields::default();
    let built_in = built_in(ui);
    let looks = [
        (built_in.as_path(), &hub),
        games,
        video,
        music,
        comics,
        photos,
    ];
    let files = Files {
        ui: ui.to_path_buf(),
        themes: looks.map(|(dir, _)| dir.to_path_buf()),
        fields: looks.map(|(_, fields)| fields.source(&tokens)),
    };
    let mut compiler = Compiler::default();
    // Pin the language edition so behavior matches the pinned Slint and the
    // compiler does not warn about an unset edition.
    compiler.set_edition((1, 19));
    let slots = LOOKS.map(slot_of).into_iter();
    let libraries = slots.map(|slot| (slot.to_string(), Path::new(COPIES).join(slot)));
    let shared = ("shared".to_string(), ui.to_path_buf());
    compiler.set_library_paths(libraries.chain([shared]).collect());
    let loader = files.clone();
    compiler.set_file_loader(move |path| {
        let source = loader.load(path);
        Box::pin(async move { Some(source) })
    });

    // The loader never waits, so a minimal executor drives the async build.
    let compiled = spin_on::spin_on(compiler.build_from_path(ui.join("shell.slint")));
    if compiled.has_errors() {
        let errors = compiled
            .diagnostics()
            .filter(|diagnostic| diagnostic.level() == slint_interpreter::DiagnosticLevel::Error);
        let errors: Vec<_> = errors.map(|error| error.to_string()).collect();
        bail!("{}", files.real_names(&errors.join("\n")));
    }
    for warning in compiled.diagnostics() {
        tracing::warn!("{}", files.real_names(&warning.to_string()));
    }
    match compiled.component(WINDOW) {
        Some(window) => Ok(window),
        None => bail!("shell.slint does not export {WINDOW}"),
    }
}

/// The file with what a theme has of its own in its `[fields]`.
pub const FIELDS: &str = "fields.slint";

/// Where the copies seem to be. Nothing is ever there.
const COPIES: &str = "/hub-copies";

/// The files the compiler can see: for each of the [`LOOKS`] `<slot>/credenza/`, which is
/// Hub's `ui` directory, and `<slot>/theme/`, which is the theme's. In that there is
/// `fields.slint` too, made from its manifest.
#[derive(Clone)]
struct Files {
    ui: PathBuf,
    themes: [PathBuf; 6],
    /// The sources with the fields of each theme.
    fields: [String; 6],
}

impl Files {
    /// Reads the file the compiler asks for as `path`, with the built-in surface for
    /// one the theme lacks. A theme may import only its own files and Hub's.
    fn load(&self, path: &Path) -> io::Result<String> {
        if let Ok(shared) = path.strip_prefix(&self.ui)
            && shared.components().count() == 1
        {
            return std::fs::read_to_string(path);
        }
        let of_theme = LOOKS.iter().position(|&look| {
            let theme = Path::new(COPIES).join(slot_of(look)).join("theme");
            path == theme.join(FIELDS)
        });
        if let Some(place) = of_theme {
            return Ok(self.fields[place].clone());
        }
        let Some((slot, real)) = self.real(path) else {
            let message = "a theme can only import its own files";
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, message));
        };
        let source = std::fs::read_to_string(&real)?;
        // Images and fonts are not read through this.
        let dir = real.parent().unwrap_or(&self.ui);
        let slot = Path::new(slot);
        Ok(rewrite(&source, |link, name| {
            match link {
                Link::Import => {
                    let library = ["@credenza/", "@theme/"];
                    let library = library.iter().any(|library| name.starts_with(library));
                    library.then(|| format!("@{}/{}", slot.display(), &name[1..]))
                }
                Link::Asset if name.starts_with("data:") => None,
                Link::Asset => {
                    let file = match name.strip_prefix('@') {
                        Some(name) => self.real(&Path::new(COPIES).join(slot).join(name))?.1,
                        None => dir.join(name),
                    };
                    // As in a Slint string.
                    Some(file.to_str()?.replace('\\', "\\\\"))
                }
            }
        }))
    }

    /// The slot and the actual place of `path` in the copies.
    fn real(&self, path: &Path) -> Option<(&'static str, PathBuf)> {
        let path = path.strip_prefix(COPIES).ok()?;
        LOOKS.iter().zip(&self.themes).find_map(|(&look, theme)| {
            let slot = slot_of(look);
            let path = path.strip_prefix(slot).ok()?;
            if let Ok(file) = path.strip_prefix("credenza") {
                return Some((slot, self.ui.join(file)));
            }
            let file = path.strip_prefix("theme").ok()?;
            let own = theme.join(file);
            let stand_in = SURFACES.iter().any(|name| file == Path::new(name)) && !own.exists();
            let real = if stand_in {
                built_in(&self.ui).join(file)
            } else {
                own
            };
            Some((slot, real))
        })
    }

    /// `message` with the places of the files it mentions, which it has once for
    /// each type that uses the same theme.
    fn real_names(&self, message: &str) -> String {
        let mut message = message.to_string();
        for (&look, theme) in LOOKS.iter().zip(&self.themes) {
            let copy = format!("{COPIES}/{}", slot_of(look));
            message = message.replace(&format!("{copy}/hub"), &self.ui.display().to_string());
            for surface in SURFACES.iter().filter(|name| !theme.join(name).exists()) {
                let stand_in = built_in(&self.ui).join(surface).display().to_string();
                message = message.replace(&format!("{copy}/theme/{surface}"), &stand_in);
            }
            message = message.replace(&format!("{copy}/theme"), &theme.display().to_string());
        }
        let mut lines: Vec<_> = message.lines().collect();
        lines.dedup();
        lines.join("\n")
    }
}

/// What a string in a `.slint` file refers to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Link {
    /// Another `.slint` file.
    Import,
    /// An image or a font.
    Asset,
}

/// The images and fonts `source` names.
pub fn assets(source: &str) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::new());
    rewrite(source, |link, name| {
        if link == Link::Asset {
            found.borrow_mut().push(name.to_string());
        }
        None
    });
    found.into_inner()
}

/// Replaces the names of files in `source` by what `replace` returns for them.
fn rewrite(source: &str, replace: impl Fn(Link, &str) -> Option<String>) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(['"', '/']) {
        let comment_end = match &rest[at..] {
            comment if comment.starts_with("//") => comment.find('\n'),
            comment if comment.starts_with("/*") => comment.find("*/").map(|end| end + 2),
            slash if slash.starts_with('/') => Some(1),
            _ => None,
        };
        if rest[at..].starts_with('/') {
            let end = comment_end.map_or(rest.len(), |end| at + end);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let start = at + 1;
        let mut escaped = false;
        let end = rest[start..].find(|letter| {
            let end = letter == '"' && !escaped;
            escaped = letter == '\\' && !escaped;
            end
        });
        let Some(end) = end else { break };
        let text = &rest[start..start + end];
        out.push_str(&rest[..start]);
        let before = out[..out.len() - 1].trim_end();
        let word = |word: &str| {
            let before = before.strip_suffix(word);
            before
                .is_some_and(|before| !before.ends_with(|c: char| c.is_alphanumeric() || c == '-'))
        };
        let extension = Path::new(text).extension().and_then(|text| text.to_str());
        let font = matches!(extension, Some("ttf" | "ttc" | "otf"));
        let link = if before.ends_with("@image-url(") || (word("import") && font) {
            Some(Link::Asset)
        } else if word("import") || word("from") {
            Some(Link::Import)
        } else {
            None
        };
        match link.and_then(|link| replace(link, text)) {
            Some(text) => out.push_str(&text),
            None => out.push_str(text),
        }
        out.push('"');
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::package::Themes;

    /// Compiles a theme of these files.
    fn compile_theme(name: &str, files: &[(&str, &str)]) -> Result<()> {
        let dir = std::env::temp_dir().join(format!("hub-ui-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, source) in files {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let result = compile_plain(&source(), [&dir; 5]).map(|_| ());
        std::fs::remove_dir_all(&dir).unwrap();
        result
    }

    const CARD: &str = r#"import { CardData, Theme } from "@credenza/contract.slint";
        export component ItemCard inherits Rectangle {
            in property <CardData> data;
            in property <bool> focused;
            in property <bool> active;
        }"#;

    #[test]
    fn built_in_surfaces_stand_in_for_missing_ones() {
        compile_plain(&source(), [&built_in(&source()); 5]).unwrap();
        compile_theme("empty", &[]).unwrap();
        compile_theme("card", &[("item-card.slint", CARD)]).unwrap();
    }

    /// Writes the themes of `wiki/Example-Themes.md` to `dir`: `##` is a theme, `###` a file of it.
    fn write_examples(dir: &Path) {
        let page = include_str!("../../../../wiki/Example-Themes.md");
        for theme in page.split("\n## ").skip(1) {
            let mut files = theme.split("\n### ");
            let name = files.next().unwrap().lines().next().unwrap();
            let dir = dir.join(name.to_lowercase());
            std::fs::create_dir_all(&dir).unwrap();
            for file in files {
                let (name, rest) = file.split_once("\n\n```").unwrap();
                let (_, code) = rest.split_once('\n').unwrap();
                let (code, _) = code.split_once("\n```").unwrap();
                std::fs::write(dir.join(name), code).unwrap();
            }
        }
    }

    #[test]
    fn the_themes_that_come_with_hub_work() {
        let examples = std::env::temp_dir().join(format!("hub-ui-{}-wiki", std::process::id()));
        write_examples(&examples);
        let themes = Themes {
            sources: vec![source().join("themes"), examples.clone()],
            unpacked: PathBuf::new(),
        };
        let names = themes.names();
        assert_eq!(
            Vec::from_iter(&names),
            [
                "bookshelf",
                "carousel",
                "cinema",
                "cover-flow",
                "gallery",
                "light",
                "manga",
                "netflix",
                "plex",
                "pop-art",
                "ps4",
                "spotify",
                "vinyl",
                "xbox360",
            ]
        );
        // Five to a window, each window on a thread of its own.
        let names: Vec<_> = names.into_iter().collect();
        std::thread::scope(|scope| {
            for names in names.chunks(5) {
                let themes = &themes;
                scope.spawn(move || {
                    let of = |index: usize| themes.load(&names[index % names.len()]).unwrap();
                    check(&source(), &[of(0), of(1), of(2), of(3), of(4)])
                        .map(|_| ())
                        .unwrap();
                });
            }
        });
        std::fs::remove_dir_all(&examples).unwrap();
    }

    #[test]
    fn a_surface_that_breaks_the_contract_is_an_error() {
        let wrong = CARD.replace("in property <CardData> data;", "in property <int> data;");
        let error = compile_theme("wrong", &[("item-card.slint", &wrong)]).unwrap_err();
        assert!(error.to_string().contains("CardData to int"), "{error}");
        let error = compile_theme("syntax", &[("item-card.slint", "component {")]).unwrap_err();
        assert!(error.to_string().contains("item-card.slint"), "{error}");
    }

    #[test]
    fn file_names_are_found_and_replaced() {
        let source = r#"// import "a.slint";
            import { A } from "@credenza/a.slint"; /* from "b" */ import "font.ttf";
            export * from "c.slint";
            Text { text: "from \" 1/2" + " from"; }
            Image { source: @image-url( "d.svg"); }"#;
        let expected = source
            .replace("@credenza/a.slint", "import")
            .replace("c.slint", "import")
            .replace("font.ttf", "asset")
            .replace("d.svg", "asset");
        let found = rewrite(source, |link, _| Some(format!("{link:?}").to_lowercase()));
        assert_eq!(found, expected);
    }

    #[test]
    fn the_window_has_the_current_icon() {
        let original = source().join("../../../assets/logo/icon.svg");
        let original = std::fs::read_to_string(original).unwrap();
        let copy = std::fs::read_to_string(source().join("icon.svg")).unwrap();
        assert_eq!(copy, original);
    }

    #[test]
    fn no_theme_supplies_the_shell() {
        let theme = source().join("themes/netflix");
        let [ui, built_in] = [source(), built_in(&source())];
        let files = Files {
            ui: ui.clone(),
            themes: [&built_in, &theme, &theme, &theme, &theme, &theme].map(PathBuf::clone),
            fields: Default::default(),
        };
        let of = |slot: &str| {
            let card = Path::new(COPIES).join(slot).join("theme/item-card.slint");
            files.real(&card).unwrap().1
        };
        assert_eq!(of("shell"), built_in.join("item-card.slint"));
        assert_eq!(of("games"), theme.join("item-card.slint"));
        let window = compile_plain(&ui, [&theme; 5]).unwrap();
        assert!(window.global_properties("ShellTheme").is_some());
    }

    #[test]
    fn a_theme_has_fields_of_its_own() {
        let dir = std::env::temp_dir().join(format!("hub-ui-{}-own", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let card = CARD.replace(
            "in property <bool> active;",
            "in property <bool> active; opacity: Fields.glow; Text { text: Fields.motto; }",
        );
        let card = format!("import {{ Fields }} from \"@theme/fields.slint\";\n{card}");
        std::fs::write(dir.join("item-card.slint"), card).unwrap();
        let theme = |fields: &str| Theme {
            dir: dir.clone(),
            fields: toml::from_str(fields).unwrap(),
            changes: Default::default(),
        };
        let own = || theme("glow = 0.5\nmotto = 'Hi'\ngap = 3");
        let other = || theme("glow = 1\nmotto = 'Ho'");
        let checked = check(&source(), &[own(), other(), other(), other(), other()]).unwrap();
        let of = |global| {
            let properties = checked.definition.global_properties(global).unwrap();
            properties.map(|(name, _)| name).collect::<Vec<_>>()
        };
        assert_eq!(of("GamesFields"), ["glow", "motto"]);
        // What it does not have, it cannot use.
        let error = check(
            &source(),
            &[own(), theme("glow = 1"), other(), other(), other()],
        );
        let error = error.err().unwrap().to_string();
        assert!(error.contains("motto"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_theme_cannot_import_from_elsewhere() {
        let outside = format!("import {{ X }} from \"/etc/passwd\";\n{CARD}");
        let error = compile_theme("outside", &[("item-card.slint", &outside)]).unwrap_err();
        assert!(error.to_string().contains("own files"), "{error}");
    }
}
