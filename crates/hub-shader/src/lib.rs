//! The backdrops of Hub's themes as shaders: everything behind the cards in one pass over
//! the window (ADR-0032).
//!
//! In Slint the same picture takes a layer for each picture and gradient, each as large as
//! the window, which is more than an integrated GPU can do in time at 4K. A [`Backdrop`] is
//! one of the shaders here, and a [`Painter`] draws it below the scene.
//!
//! The music player draws what moves with the music the same way, with a [`Visualizer`].

mod gl;
mod painter;
mod visualizer;

pub use gl::{Error, Picture, Shape};
pub use painter::{Layer, Painter, Uniforms};
pub use visualizer::{BANDS, ROWS, Scene, Sound, Visual, Visualizer, WAVE};

/// A backdrop drawn by a shader. It looks the same as the `backdrop.slint` of its theme.
#[derive(Debug)]
pub struct Backdrop {
    name: &'static str,
    source: &'static str,
    drawing: Option<Drawing>,
}

/// An SVG file that is part of a backdrop.
#[derive(Debug)]
pub struct Drawing {
    /// Its name in the directory of the theme.
    pub file: &'static str,
    /// Whether it keeps its shape and is cut to that of the window, instead of being
    /// stretched to it.
    cut: bool,
    /// How strongly it is hidden while something is over it.
    cover: f32,
}

const DRAWING: &str = include_str!("../shaders/drawing.glsl");

static BACKDROPS: [Backdrop; 13] = [
    pictures("default", include_str!("../shaders/default.glsl")),
    pictures("netflix", include_str!("../shaders/netflix.glsl")),
    pictures("plex", include_str!("../shaders/plex.glsl")),
    pictures("spotify", include_str!("../shaders/spotify.glsl")),
    pictures("cover-flow", include_str!("../shaders/plain.glsl")),
    pictures("gallery", include_str!("../shaders/plain.glsl")),
    drawn(
        "ps4",
        include_str!("../shaders/ps4.glsl"),
        "waves.svg",
        false,
        0.0,
    ),
    drawn(
        "xbox360",
        include_str!("../shaders/xbox360.glsl"),
        "floor.svg",
        false,
        0.0,
    ),
    drawn("cinema", DRAWING, "stage.svg", false, 0.7),
    drawn("vinyl", DRAWING, "wood.svg", false, 0.6),
    drawn("bookshelf", DRAWING, "case.svg", false, 0.6),
    drawn("manga", DRAWING, "page.svg", true, 0.6),
    drawn("pop-art", DRAWING, "burst.svg", true, 0.6),
];

const fn pictures(name: &'static str, source: &'static str) -> Backdrop {
    Backdrop {
        name,
        source,
        drawing: None,
    }
}

const fn drawn(
    name: &'static str,
    source: &'static str,
    file: &'static str,
    cut: bool,
    cover: f32,
) -> Backdrop {
    Backdrop {
        name,
        source,
        drawing: Some(Drawing { file, cut, cover }),
    }
}

impl Backdrop {
    /// Those there are.
    pub fn all() -> &'static [Backdrop] {
        &BACKDROPS
    }

    /// The backdrop of the theme called `theme` that comes with Hub.
    pub fn of(theme: &str) -> Option<&'static Backdrop> {
        BACKDROPS.iter().find(|backdrop| backdrop.name == theme)
    }

    /// What the theme is called.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The drawing it needs.
    pub fn drawing(&self) -> Option<&Drawing> {
        self.drawing.as_ref()
    }
}
