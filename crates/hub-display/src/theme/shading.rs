//! Connects the shaders of `hub-shader` to the window (ADR-0032).
//!
//! Slint tells when it is about to draw a frame. What is drawn then is below its scene, so
//! the backdrop goes there, as `shell.slint` describes it. Whatever goes wrong with a
//! shader, the UI draws the `Backdrop` of the theme instead.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use hub_shader::{Backdrop, Layer, Painter, Picture, Shape, Uniforms};
use slint::{Brush, GraphicsAPI, Image, RenderingState};
use slint_interpreter::{ComponentHandle, ComponentInstance, Struct, Value};

use crate::theme::look::BUILT_IN_THEME;
use crate::theme::package::Theme;
use crate::theme::ui::{self, LOOKS};

/// Turns the shaders off when it is "0", to compare with what Slint draws.
const VARIABLE: &str = "CREDENZA_SHADERS";

/// The pictures, as `shell.slint` calls them.
const LAYERS: [(&str, Layer); 4] = [
    ("first", Layer::First),
    ("second", Layer::Second),
    ("frost-first", Layer::FrostFirst),
    ("frost-second", Layer::FrostSecond),
];

/// The shaders for a window, in the order of the [`LOOKS`].
pub struct Shading([Option<Shader>; 6]);

/// The shader for one theme.
struct Shader {
    backdrop: &'static Backdrop,
    /// The text of the drawing it needs.
    drawing: Option<String>,
}

impl Shading {
    /// Finds the shaders for `themes`. Those that come with Hub have one, unless their
    /// Backdrop is replaced; a theme without a Backdrop has that of the built-in theme.
    pub fn new(ui: &Path, themes: &[Theme; 5]) -> Self {
        if std::env::var_os(VARIABLE).is_some_and(|value| value == "0") {
            return Self(Default::default());
        }
        let [games, video, music, comics, photos] =
            themes.each_ref().map(|theme| shader(ui, &theme.dir));
        let own = shader(ui, &ui::built_in(ui));
        Self([own, games, video, music, comics, photos])
    }

    /// Draws the backdrops of `window` with the shaders from its first frame on.
    pub fn attach(self, window: &ComponentInstance) {
        if self.0.iter().all(Option::is_none) {
            return;
        }
        let weak = window.as_weak();
        let mut stage = None;
        let attached = window
            .window()
            .set_rendering_notifier(move |state, api| match state {
                RenderingState::RenderingSetup => {
                    let Some(window) = weak.upgrade() else { return };
                    match Stage::new(&self, api) {
                        Ok(new) => {
                            new.tell(&window);
                            stage = Some(new);
                        }
                        Err(error) => tracing::warn!("no shaders for the backdrop: {error:#}"),
                    }
                }
                RenderingState::BeforeRendering => {
                    let (Some(window), Some(on)) = (weak.upgrade(), &mut stage) else {
                        return;
                    };
                    if let Err(error) = on.draw(&window) {
                        tracing::warn!("no more shaders for the backdrop: {error:#}");
                        if let Some(mut broken) = stage.take() {
                            broken.ready = Default::default();
                            broken.tell(&window);
                            broken.painter.release();
                        }
                    }
                }
                RenderingState::RenderingTeardown => {
                    if let Some(stage) = stage.take() {
                        stage.painter.release();
                    }
                }
                _ => {}
            });
        if let Err(error) = attached {
            // As with the software renderer.
            tracing::info!("no shaders for the backdrop: {error}");
        }
    }
}

/// The shader for the theme in `dir`.
fn shader(ui: &Path, dir: &Path) -> Option<Shader> {
    let own = dir.join("backdrop.slint").is_file();
    let name = if !own || dir == ui::built_in(ui) {
        BUILT_IN_THEME
    } else if dir.parent() == Some(&ui.join("themes")) {
        dir.file_name()?.to_str()?
    } else {
        return None;
    };
    let backdrop = Backdrop::of(name)?;
    // One that cannot be read is reported when the shader is prepared.
    let drawing = backdrop.drawing();
    let drawing = drawing.and_then(|drawing| std::fs::read_to_string(dir.join(drawing.file)).ok());
    Some(Shader { backdrop, drawing })
}

/// What draws the backdrops of an open window.
struct Stage {
    painter: Painter,
    ready: [Option<&'static Backdrop>; 6],
    /// The pictures the painter has.
    shown: [Image; 4],
}

impl Stage {
    fn new(shading: &Shading, api: &GraphicsAPI) -> Result<Self> {
        let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
            bail!("Slint does not draw with OpenGL");
        };
        // SAFETY: Slint calls this with its context current and gives the functions of it,
        // and the painter is only used while Slint says the same again.
        let mut painter = unsafe { Painter::new(|name| get_proc_address(name))? };
        let ready = shading.0.each_ref().map(|shader| {
            let Shader { backdrop, drawing } = shader.as_ref()?;
            match painter.prepare(backdrop, drawing.as_deref()) {
                Ok(()) => Some(*backdrop),
                Err(error) => {
                    tracing::warn!("{error}");
                    None
                }
            }
        });
        Ok(Self {
            painter,
            ready,
            shown: Default::default(),
        })
    }

    /// Tells the UI which backdrops it need not draw.
    fn tell(&self, window: &ComponentInstance) {
        for (look, backdrop) in LOOKS.into_iter().zip(self.ready) {
            let ready = Value::Bool(backdrop.is_some());
            if let Err(error) = window.set_global_property("Shading", ui::slot_of(look), ready) {
                tracing::warn!(?error, "the UI does not know of shaders");
            }
        }
    }

    /// Draws the backdrop of the theme that is showing, if that has a shader.
    fn draw(&mut self, window: &ComponentInstance) -> Result<()> {
        let shade = match window.get_property("shade") {
            Ok(Value::Struct(shade)) => shade,
            other => bail!("the UI does not describe its backdrop: {other:?}"),
        };
        let theme = match field(&shade, "theme")? {
            Value::String(theme) => theme,
            other => bail!("`theme` is {other:?}"),
        };
        let mut looks = LOOKS.into_iter().zip(self.ready);
        let showing = looks.find(|(look, _)| ui::slot_of(*look) == theme.as_str());
        let Some((_, Some(backdrop))) = showing else {
            return Ok(());
        };
        for ((name, layer), shown) in LAYERS.into_iter().zip(&mut self.shown) {
            let Value::Image(image) = field(&shade, name)? else {
                bail!("`{name}` is not an image");
            };
            if *image != *shown && image.size().width > 0 {
                upload(&mut self.painter, layer, image)?;
                *shown = image.clone();
            }
        }
        let size = window.window().size();
        let uniforms = Uniforms {
            pixels: (size.width, size.height),
            scale: window.window().scale_factor(),
            background: color(&shade, "background")?,
            surface: color(&shade, "surface")?,
            scrim: number(&shade, "scrim")?,
            blend: number(&shade, "blend")?,
            zoom_first: number(&shade, "zoom-first")?,
            zoom_second: number(&shade, "zoom-second")?,
            presence: number(&shade, "presence")?,
            covered: number(&shade, "covered")?,
            veil: number(&shade, "veil")?,
            top: number(&shade, "top")?,
            glass: [pane(&shade, "bar")?, pane(&shade, "sheet")?],
        };
        Ok(self.painter.draw(backdrop, &uniforms)?)
    }
}

fn upload(painter: &mut Painter, layer: Layer, image: &Image) -> Result<()> {
    let size = image.size();
    let mut set = |bytes| {
        let picture = Picture {
            width: size.width,
            height: size.height,
            bytes,
        };
        painter.set_picture(layer, picture)
    };
    // As it is, if it has no transparency.
    if let Some(pixels) = image.to_rgb8() {
        return Ok(set(pixels.as_bytes())?);
    }
    let pixels = image.to_rgba8_premultiplied();
    let pixels = pixels.context("a picture has no pixels")?;
    Ok(set(pixels.as_bytes())?)
}

fn field<'a>(shade: &'a Struct, name: &str) -> Result<&'a Value> {
    shade
        .get_field(name)
        .ok_or_else(|| anyhow!("the UI leaves out `{name}`"))
}

fn number(shade: &Struct, name: &str) -> Result<f32> {
    match field(shade, name)? {
        Value::Number(number) => Ok(*number as f32),
        other => bail!("`{name}` is {other:?}"),
    }
}

/// The pane of glass that `name` is.
fn pane(shade: &Struct, name: &str) -> Result<Shape> {
    let Value::Struct(pane) = field(shade, name)? else {
        bail!("`{name}` is no pane");
    };
    Ok(Shape {
        x: number(pane, "x")?,
        y: number(pane, "y")?,
        width: number(pane, "width")?,
        height: number(pane, "height")?,
    })
}

fn color(shade: &Struct, name: &str) -> Result<[f32; 3]> {
    match field(shade, name)? {
        Value::Brush(Brush::SolidColor(color)) => {
            Ok([color.red(), color.green(), color.blue()].map(|part| f32::from(part) / 255.0))
        }
        other => bail!("`{name}` is {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_themes_that_come_with_hub_have_shaders() {
        let ui = ui::source();
        let themes = std::fs::read_dir(ui.join("themes")).unwrap();
        let mut dirs: Vec<_> = themes.map(|entry| entry.unwrap().path()).collect();
        dirs.push(ui::built_in(&ui));
        assert_eq!(dirs.len(), Backdrop::all().len());
        for dir in dirs {
            let shader = shader(&ui, &dir).unwrap_or_else(|| panic!("{}", dir.display()));
            let needs = shader.backdrop.drawing().is_some();
            assert_eq!(shader.drawing.is_some(), needs, "{}", dir.display());
        }
    }

    #[test]
    fn a_theme_with_a_backdrop_of_its_own_keeps_it() {
        let ui = ui::source();
        let dir = std::env::temp_dir().join(format!("hub-shading-{}", std::process::id()));
        // Even under the name of one that comes with Hub.
        let theme = dir.join("netflix");
        std::fs::create_dir_all(&theme).unwrap();
        let without = shader(&ui, &theme).unwrap();
        assert_eq!(without.backdrop.name(), "default");
        std::fs::write(theme.join("backdrop.slint"), "").unwrap();
        assert!(shader(&ui, &theme).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
