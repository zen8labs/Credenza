//! The fields of a theme: the values in the `[fields]` of its `theme.toml` (ADR-0045).
//!
//! Most set a design token, a property of `Theme`. The defaults in `tokens.slint` are the only
//! list of those, so a name and a type are checked against the compiled UI. Two say how cards are
//! laid out, which is up to `hub-core`. All others are a theme's own: Hub writes a file with a
//! global `Fields` for it, which has them as properties.
//!
//! The user can change what is marked as `configurable`, among the options each of those has.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use hub_core::{ContentKind, FieldOption, ThemeField, ThemeViews, ViewType, Views};
use serde::Deserialize;
use slint::{Brush, Color};
use slint_interpreter::{ComponentDefinition, ComponentInstance, Value as SlintValue, ValueType};

use crate::theme::ui;

/// The most options of one field, and the most fields of a theme.
const MAX_OPTIONS: usize = 200;
const MAX_FIELDS: usize = 200;

/// How a tab shows its collections, and an opened collection its items.
const COLLECTIONS_VIEW: &str = "collections-view";
const ITEMS_VIEW: &str = "items-view";

/// What a view type is called in a theme.
const VIEW_TYPES: [(&str, ViewType); 4] = [
    ("grid", ViewType::Grid),
    ("list", ViewType::List),
    ("shelf", ViewType::Shelf),
    ("carousel", ViewType::Carousel),
];

/// The colors to choose from for a field that names none: white to black, then around the wheel.
const PALETTE: [&str; 20] = [
    "#ffffff", "#c4c7cc", "#7d828a", "#3b3f46", "#111214", "#e5262f", "#ff5a4f", "#ff8a3d",
    "#ffb454", "#ffd84a", "#b7dd45", "#57c04f", "#1ed760", "#1fb5a0", "#35c6e8", "#3d9bff",
    "#2b6fff", "#6b5cff", "#a45cff", "#ff5fa8",
];

/// The fields of a theme, by name, as its maker set them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(try_from = "toml::Table")]
pub struct Fields(BTreeMap<String, Field>);

/// What the user has instead of the theme's values, by name.
pub type Changes = BTreeMap<String, String>;

#[derive(Clone, Debug)]
struct Field {
    value: Value,
    /// What the user can choose from, if they can.
    configurable: Option<Configurable>,
}

/// The value of a field.
#[derive(Clone, PartialEq, Debug)]
enum Value {
    Color(Color),
    Number(f64),
    Bool(bool),
    Text(String),
}

#[derive(Clone, Debug)]
struct Configurable {
    label: String,
    /// The values, each with what to call it if the theme says so.
    options: Vec<(Value, Option<String>)>,
    is_range: bool,
}

/// A field as it is written in full. A plain value is short for one that is not configurable.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    #[serde(rename = "type")]
    kind: Kind,
    value: toml::Value,
    #[serde(default)]
    configurable: bool,
    label: Option<String>,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    options: Option<Vec<toml::Value>>,
    option_labels: Option<Vec<String>>,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Color,
    Number,
    Bool,
    Choice,
    Font,
}

impl Kind {
    /// `value` as one of this kind.
    fn read(self, value: &toml::Value) -> Result<Value> {
        let read = match (self, value) {
            (Kind::Color, toml::Value::String(text)) => color(text).map(Value::Color),
            (Kind::Number, toml::Value::Integer(number)) => Some(Value::Number(*number as f64)),
            (Kind::Number, toml::Value::Float(number)) => {
                number.is_finite().then_some(Value::Number(*number))
            }
            (Kind::Bool, toml::Value::Boolean(on)) => Some(Value::Bool(*on)),
            (Kind::Choice | Kind::Font, toml::Value::String(text)) => {
                Some(Value::Text(text.clone()))
            }
            _ => None,
        };
        read.with_context(|| format!("{value} is no {self:?}").to_lowercase())
    }
}

impl Value {
    /// A value without its type: text is a color if it looks like one.
    fn plain(value: &toml::Value) -> Result<Self> {
        let kind = match value {
            toml::Value::String(text) if text.starts_with('#') => Kind::Color,
            toml::Value::String(_) => Kind::Choice,
            toml::Value::Integer(_) | toml::Value::Float(_) => Kind::Number,
            toml::Value::Boolean(_) => Kind::Bool,
            _ => bail!("{value} cannot be the value of a field"),
        };
        kind.read(value)
    }

    /// As it is kept for the user.
    fn text(&self) -> String {
        match self {
            Value::Color(color) => {
                let (red, green, blue) = (color.red(), color.green(), color.blue());
                match color.alpha() {
                    255 => format!("#{red:02x}{green:02x}{blue:02x}"),
                    alpha => format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}"),
                }
            }
            Value::Number(number) => number.to_string(),
            Value::Bool(on) => on.to_string(),
            Value::Text(text) => text.clone(),
        }
    }

    /// The type of a property for it, and the value in Slint's language.
    fn declared(&self) -> (&'static str, String) {
        match self {
            Value::Color(_) => ("color", self.text()),
            Value::Number(_) => ("float", self.text()),
            Value::Bool(_) => ("bool", self.text()),
            // Set once there is a window, so that no text of a theme gets into the source.
            Value::Text(_) => ("string", "\"\"".into()),
        }
    }

    fn for_slint(&self) -> SlintValue {
        match self {
            Value::Color(color) => SlintValue::Brush(Brush::SolidColor(*color)),
            Value::Number(number) => SlintValue::Number(*number),
            Value::Bool(on) => SlintValue::Bool(*on),
            Value::Text(text) => SlintValue::String(text.as_str().into()),
        }
    }

    fn fits(&self, kind: &ValueType) -> bool {
        matches!(
            (self, kind),
            (Value::Color(_), ValueType::Brush)
                | (Value::Number(_), ValueType::Number)
                | (Value::Bool(_), ValueType::Bool)
                | (Value::Text(_), ValueType::String)
        )
    }
}

impl Field {
    /// The value, or what the user has instead if that is still an option.
    fn value<'a>(&'a self, changed: Option<&String>) -> &'a Value {
        let options = self.configurable.iter().flat_map(|field| &field.options);
        let mut options = options.map(|(value, _)| value);
        let changed = changed.and_then(|text| options.find(|value| value.text() == *text));
        changed.unwrap_or(&self.value)
    }
}

impl TryFrom<toml::Table> for Fields {
    type Error = String;

    fn try_from(table: toml::Table) -> Result<Self, String> {
        Self::read(&table).map_err(|error| format!("{error:#}"))
    }
}

impl Fields {
    /// Reads and checks the `[fields]` of a manifest.
    fn read(table: &toml::Table) -> Result<Self> {
        ensure!(table.len() <= MAX_FIELDS, "the theme has too many fields");
        let fields = table.iter().map(|(name, value)| {
            let field = field(name, value).with_context(|| format!("the field {name:?}"))?;
            Ok((name.clone(), field))
        });
        fields.collect::<Result<_>>().map(Self)
    }

    /// How a tab shows its collections, and an opened collection its items, with what the
    /// user can choose instead.
    pub fn views(&self) -> ThemeViews {
        let views = |name| {
            let of = |value: &Value| {
                let mut types = VIEW_TYPES.into_iter();
                types.find_map(|(name, view)| (value.text() == name).then_some(view))
            };
            let field: Option<&Field> = self.0.get(name);
            let usual = field.and_then(|field| of(&field.value)).unwrap_or_default();
            let options = field.and_then(|field| field.configurable.as_ref());
            let options = options.map(|field| field.options.iter());
            let allowed = options.map_or_else(
                || vec![usual],
                |options| options.filter_map(|(value, _)| of(value)).collect(),
            );
            Views { usual, allowed }
        };
        ThemeViews {
            collections: views(COLLECTIONS_VIEW),
            items: views(ITEMS_VIEW),
        }
    }

    /// Whether `value` is what the theme has for the field called `name`.
    pub fn has(&self, name: &str, value: &str) -> bool {
        let field = self.0.get(name);
        field.is_some_and(|field| field.value.text() == value)
    }

    /// What the user can change besides those, with what `changes` say. `on` and `off` are what
    /// a switch is set to, and `system` is the font without a name.
    pub fn configurable(&self, changes: &Changes, texts: [&str; 3]) -> Vec<ThemeField> {
        let [off, on, system] = texts;
        let fields = self.0.iter().filter(|(name, _)| !is_view(name));
        let fields = fields.filter_map(|(name, field)| {
            let configurable = field.configurable.as_ref()?;
            let options = configurable.options.iter().map(|(value, label)| {
                let text = value.text();
                let color = match value {
                    Value::Color(color) => Some([color.red(), color.green(), color.blue()]),
                    _ => None,
                };
                FieldOption {
                    label: match (value, label) {
                        (_, Some(label)) => label.clone(),
                        (Value::Bool(set), _) => if *set { on } else { off }.into(),
                        (Value::Text(text), _) if text.is_empty() => system.into(),
                        // It is seen.
                        (Value::Color(_), _) => String::new(),
                        _ => text.clone(),
                    },
                    value: text,
                    color,
                }
            });
            Some(ThemeField {
                name: name.clone(),
                label: configurable.label.clone(),
                options: options.collect(),
                is_range: configurable.is_range,
                value: field.value(changes.get(name)).text(),
                original: field.value.text(),
            })
        });
        fields.collect()
    }

    /// The names of all fields.
    #[cfg(test)]
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The names of the fields that are the theme's own, as they are not among `tokens`.
    pub fn own<'a>(&'a self, tokens: &'a BTreeSet<String>) -> impl Iterator<Item = &'a str> {
        let names = self.0.keys().map(String::as_str);
        names.filter(|name| !tokens.contains(*name) && !is_view(name))
    }

    /// The source of the file with those fields, for the theme to import.
    pub fn source(&self, tokens: &BTreeSet<String>) -> String {
        let mut source = String::from("export global Fields {\n");
        for name in self.own(tokens) {
            let (kind, value) = self.0[name].value.declared();
            // Writing to a string cannot fail.
            let _ = writeln!(source, "    in-out property <{kind}> {name}: {value};");
        }
        source + "}\n"
    }

    /// What to set in the window for the theme to be that of `kind`, with `changes` made. A wrong
    /// type is an error.
    pub fn resolve(
        &self,
        definition: &ComponentDefinition,
        kind: ContentKind,
        changes: &Changes,
    ) -> Result<Vec<Set>> {
        let (theme, own) = (ui::tokens_of(Some(kind)), ui::own_fields_of(kind));
        let known: BTreeMap<_, _> = definition
            .global_properties(theme)
            .context("the UI has no tokens")?
            .collect();
        let fields = self.0.iter().filter(|(name, _)| !is_view(name));
        let set = fields.map(|(name, field)| {
            let global = match known.get(name) {
                Some(kind) if !field.value.fits(kind) => {
                    bail!(
                        "the field {name:?} cannot be {}: it is a {kind:?}",
                        field.value.text()
                    )
                }
                Some(_) => theme,
                None => own,
            };
            Ok(Set {
                global,
                name: name.clone(),
                value: field.value(changes.get(name)).for_slint(),
            })
        });
        set.collect()
    }
}

/// A property of a global, and what it is to be.
#[derive(Clone, Debug)]
pub struct Set {
    global: &'static str,
    name: String,
    value: SlintValue,
}

impl Set {
    pub fn apply(self, window: &ComponentInstance) -> Result<()> {
        let Self {
            global,
            name,
            value,
        } = self;
        window
            .set_global_property(global, &name, value)
            .map_err(|error| anyhow!("setting the field {name:?}: {error:?}"))
    }
}

fn is_view(name: &str) -> bool {
    [COLLECTIONS_VIEW, ITEMS_VIEW].contains(&name)
}

/// The names of the tokens, which `tokens.slint` in Hub's `ui` directory declares.
pub fn tokens(ui: &Path) -> Result<BTreeSet<String>> {
    let source = std::fs::read_to_string(ui.join("tokens.slint")).context("reading the tokens")?;
    let names = source.lines().filter_map(|line| {
        let (_, declared) = line
            .trim()
            .strip_prefix("in-out property <")?
            .split_once('>')?;
        Some(declared.split_once(':')?.0.trim().to_string())
    });
    Ok(names.collect())
}

/// Reads and checks the field called `name`.
fn field(name: &str, value: &toml::Value) -> Result<Field> {
    let is_name = name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ensure!(
        is_name && name.len() <= 40,
        "a name has small letters, digits and -, and begins with a letter"
    );
    let field = if value.is_table() {
        let stored: Stored = value.clone().try_into()?;
        stored.check(name)?
    } else {
        Field {
            value: Value::plain(value)?,
            configurable: None,
        }
    };
    if is_view(name) {
        let options = field.configurable.iter().flat_map(|field| &field.options);
        for value in options.map(|(value, _)| value).chain([&field.value]) {
            let is_type = VIEW_TYPES.iter().any(|(name, _)| value.text() == *name);
            let types = VIEW_TYPES.map(|(name, _)| name).join(", ");
            ensure!(
                is_type,
                "{} is no view type; there are: {types}",
                value.text()
            );
        }
    }
    Ok(field)
}

impl Stored {
    fn check(self, name: &str) -> Result<Field> {
        let kind = self.kind;
        let value = kind.read(&self.value)?;
        let has_range = self.min.is_some() || self.max.is_some() || self.step.is_some();
        ensure!(
            !has_range || kind == Kind::Number,
            "only a number has `min`, `max` and `step`"
        );
        ensure!(
            self.options.is_none() || [Kind::Color, Kind::Choice, Kind::Font].contains(&kind),
            "only a color, a choice and a font have `options`"
        );
        ensure!(
            self.option_labels.is_none() || self.options.is_some(),
            "`option_labels` are for `options`"
        );
        if !self.configurable {
            return Ok(Field {
                value,
                configurable: None,
            });
        }
        let label = match self.label {
            Some(label) if !label.trim().is_empty() => label,
            // Hub has words for those.
            _ if is_view(name) => String::new(),
            _ => bail!("what users can change needs a `label`"),
        };
        let given = |options: Vec<toml::Value>| {
            let options: Vec<_> = options
                .iter()
                .map(|value| kind.read(value))
                .collect::<Result<_>>()?;
            let labels = self.option_labels.map_or_else(
                || vec![None; options.len()],
                |labels| labels.into_iter().map(Some).collect(),
            );
            ensure!(
                labels.len() == options.len(),
                "there must be as many `option_labels` as `options`"
            );
            Ok(options.into_iter().zip(labels).collect::<Vec<_>>())
        };
        let mut options = match (kind, self.options) {
            (_, Some(options)) => given(options)?,
            (Kind::Number, _) => {
                let (Some(min), Some(max)) = (self.min, self.max) else {
                    bail!("a number that users can change needs `min` and `max`");
                };
                numbers(min, max, self.step.unwrap_or(1.0))?
            }
            (Kind::Bool, _) => vec![(Value::Bool(false), None), (Value::Bool(true), None)],
            (Kind::Color, _) => {
                let palette = PALETTE.iter().filter_map(|text| color(text));
                palette.map(|color| (Value::Color(color), None)).collect()
            }
            _ if is_view(name) => {
                let types = VIEW_TYPES.iter();
                types
                    .map(|(name, _)| (Value::Text((*name).into()), None))
                    .collect()
            }
            _ => bail!("what users can choose needs `options`"),
        };
        if !options.iter().any(|(option, _)| *option == value) {
            match &value {
                // The theme's own is there first, or where it belongs.
                Value::Color(_) => options.insert(0, (value.clone(), None)),
                Value::Number(number) => {
                    let (min, max) = (self.min.unwrap_or(*number), self.max.unwrap_or(*number));
                    ensure!(
                        (min..=max).contains(number),
                        "{number} is not from {min} to {max}"
                    );
                    let less = |(option, _): &(Value, _)| matches!(option, Value::Number(option) if option < number);
                    options.insert(options.partition_point(less), (value.clone(), None));
                }
                _ => bail!("{:?} is not among its `options`", value.text()),
            }
        }
        ensure!(options.len() <= MAX_OPTIONS, "there are too many options");
        Ok(Field {
            value,
            configurable: Some(Configurable {
                label,
                options,
                is_range: kind == Kind::Number,
            }),
        })
    }
}

/// The numbers from `min` to `max`, `step` apart.
fn numbers(min: f64, max: f64, step: f64) -> Result<Vec<(Value, Option<String>)>> {
    ensure!(
        [min, max, step].iter().all(|number| number.is_finite()) && min < max && step > 0.0,
        "`min` must be less than `max`, and `step` more than 0"
    );
    let count = ((max - min) / step + 1e-6).floor();
    ensure!(
        count < MAX_OPTIONS as f64,
        "there are too many steps from {min} to {max}"
    );
    let numbers = (0..=count as usize).map(|index| {
        // 0.1 + 0.2 is to be 0.3.
        let number = ((min + index as f64 * step) * 1e6).round() / 1e6;
        (Value::Number(number), None)
    });
    Ok(numbers.collect())
}

/// Parses `#rrggbb` or `#rrggbbaa`.
fn color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [red, green, blue, alpha] = match digits.len() {
        6 => (number << 8 | 0xff).to_be_bytes(),
        8 => number.to_be_bytes(),
        _ => return None,
    };
    Some(Color::from_argb_u8(alpha, red, green, blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Fields> {
        Fields::read(&toml::from_str(text).unwrap())
    }

    fn error(text: &str) -> String {
        format!("{:#}", read(text).unwrap_err())
    }

    /// The values of the options of the only field in `text`.
    fn options(text: &str) -> Vec<String> {
        let fields = read(text).unwrap();
        let fields = fields.configurable(&Changes::new(), ["Off", "On", "System"]);
        fields[0]
            .options
            .iter()
            .map(|option| option.value.clone())
            .collect()
    }

    #[test]
    fn colors_are_parsed() {
        assert_eq!(color("#0f1014"), Some(Color::from_rgb_u8(15, 16, 20)));
        let half = Color::from_argb_u8(128, 15, 16, 20);
        assert_eq!(color("#0f101480"), Some(half));
        assert_eq!(Value::Color(half).text(), "#0f101480");
        for wrong in ["0f1014", "#0f1", "#+f1014", "#gggggg", "red", "#"] {
            assert_eq!(color(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn fields_are_checked() {
        for (text, wrong) in [
            ("Gap = 1", "small letters"),
            ("gap = [1]", "cannot be the value"),
            ("gap = nan", "no number"),
            ("[gap]\ntype = 'number'\nvalue = '1'", "no number"),
            ("[gap]\ntype = 'size'\nvalue = 1", "unknown variant"),
            (
                "[gap]\ntype = 'number'\nvalue = 1\nhint = 'x'",
                "unknown field",
            ),
            (
                "[gap]\ntype = 'number'\nvalue = 1\nconfigurable = true",
                "label",
            ),
            (
                "[a]\ntype = 'number'\nvalue = 1\nconfigurable = true\nlabel = 'A'",
                "`min`",
            ),
            (
                "[a]\ntype = 'number'\nvalue = 9\nconfigurable = true\nlabel = 'A'\nmin = 1\nmax = 5",
                "not from 1 to 5",
            ),
            (
                "[a]\ntype = 'number'\nvalue = 1\nconfigurable = true\nlabel = 'A'\nmin = 1\nmax = 5\nstep = 0",
                "more than 0",
            ),
            (
                "[a]\ntype = 'number'\nvalue = 1\nconfigurable = true\nlabel = 'A'\nmin = 1\nmax = 5000",
                "too many steps",
            ),
            (
                "[a]\ntype = 'choice'\nvalue = 'x'\nconfigurable = true\nlabel = 'A'",
                "`options`",
            ),
            (
                "[a]\ntype = 'choice'\nvalue = 'x'\nconfigurable = true\nlabel = 'A'\noptions = ['y']",
                "not among",
            ),
            ("[a]\ntype = 'bool'\nvalue = true\nmin = 1", "only a number"),
            ("items-view = 'spiral'", "no view type"),
        ] {
            let error = error(text);
            assert!(error.contains(wrong), "{text}: {error}");
        }
    }

    #[test]
    fn what_can_be_chosen_has_the_themes_value() {
        let number = "[a]\ntype = 'number'\nconfigurable = true\nlabel = 'A'\nmin = 0\nmax = 0.5\nstep = 0.1\n";
        let all = ["0", "0.1", "0.2", "0.3", "0.4", "0.5"];
        assert_eq!(options(&format!("{number}value = 0.3")), all);
        let own = options(&format!("{number}value = 0.25"));
        assert_eq!(own[2..4], ["0.2", "0.25"]);
        let color = "[a]\ntype = 'color'\nconfigurable = true\nlabel = 'A'\nvalue = '#123456'";
        assert_eq!(options(color)[..2], ["#123456", "#ffffff"]);
        let few = format!("{color}\noptions = ['#000000', '#123456']");
        assert_eq!(options(&few), ["#000000", "#123456"]);
        assert_eq!(
            options("[a]\ntype = 'bool'\nconfigurable = true\nlabel = 'A'\nvalue = true"),
            ["false", "true"]
        );
    }

    #[test]
    fn a_change_counts_while_it_is_an_option() {
        let fields = "[a]\ntype = 'choice'\nvalue = 'x'\nconfigurable = true\nlabel = 'A'\noptions = ['x', 'y']\noption-labels = ['X', 'Y']";
        assert!(read(fields).is_err(), "it is `option_labels`");
        let fields = read(&fields.replace("option-labels", "option_labels")).unwrap();
        let value = |change: &str| {
            let changes = Changes::from([("a".into(), change.into()), ("gone".into(), "1".into())]);
            let fields = fields.configurable(&changes, ["Off", "On", "System"]);
            assert_eq!(fields[0].options[1].label, "Y");
            assert_eq!(fields[0].original, "x");
            fields[0].value.clone()
        };
        assert_eq!(value("y"), "y");
        assert_eq!(value("z"), "x");
        // Nor one of a field that is not for users.
        let fixed = read("a = 'x'").unwrap();
        assert_eq!(
            fixed.0["a"].value(Some(&"y".into())),
            &Value::Text("x".into())
        );
    }

    #[test]
    fn the_view_types_are_for_the_core() {
        let views = |text: &str| read(text).unwrap().views();
        let ThemeViews { collections, items } = views("collections-view = 'list'");
        assert_eq!(
            (collections.usual, collections.allowed),
            (ViewType::List, vec![ViewType::List])
        );
        assert_eq!(
            (items.usual, items.allowed),
            (ViewType::Grid, vec![ViewType::Grid])
        );
        let free = "[items-view]\ntype = 'choice'\nvalue = 'shelf'\nconfigurable = true";
        let ThemeViews { items, .. } = views(free);
        assert_eq!(
            (items.usual, items.allowed),
            (ViewType::Shelf, ViewType::ALL.to_vec())
        );
        let ThemeViews { items, .. } = views(&format!("{free}\noptions = ['shelf', 'grid']"));
        assert_eq!(items.allowed, [ViewType::Shelf, ViewType::Grid]);
        assert!(
            read(free)
                .unwrap()
                .configurable(&Changes::new(), [""; 3])
                .is_empty()
        );
    }

    #[test]
    fn fields_are_checked_against_the_ui() {
        let ui = ui::source();
        let tokens = tokens(&ui).unwrap();
        let definition = ui::compile_plain(&ui, [&ui::built_in(&ui); 5]).unwrap();
        let declared = definition.global_properties("MusicTheme").unwrap();
        let declared: BTreeSet<_> = declared.map(|(name, _)| name).collect();
        assert_eq!(tokens, declared);
        let resolve = |text: &str| {
            let fields = read(text)?;
            fields.resolve(&definition, ContentKind::Music, &Changes::new())
        };
        let good =
            resolve("text = '#ffffff'\ntext-dim = '#ffffff80'\ngap = 20\nscrim = 0.5\nglow = 1");
        let good = good.unwrap();
        let of = |name: &str| good.iter().find(|set| set.name == name).unwrap().global;
        assert_eq!((of("gap"), of("glow")), ("MusicTheme", "MusicFields"));
        for wrong in ["text = 'white'", "gap = '20px'", "backdrop-blur = 1"] {
            let error = resolve(wrong).unwrap_err().to_string();
            assert!(error.contains("cannot be"), "{error}");
        }
    }
}
