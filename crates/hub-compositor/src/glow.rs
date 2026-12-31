//! The colors of the player around it, as if it shone on the wall (ADR-0090).
//!
//! What it shows is made as small as a few fields of color, and these are drawn all over the screen,
//! each going over into the next. That is little work for any graphics card.

use anyhow::{Result, anyhow};
use hub_pipe::compositor::Light;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Id, Kind, RenderElement};
use smithay::backend::renderer::gles::element::TextureShaderElement;
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::{Bind, Offscreen, Renderer};
use smithay::utils::{Physical, Rectangle, Size, Transform};

/// How large it is at first, and then a quarter of that twice: as much as one step can take in.
const SIZES: [(i32, i32); 3] = [(256, 144), (64, 36), (16, 9)];

pub struct Glow {
    steps: [GlesTexture; 3],
    /// Makes something a quarter as large.
    shrink: GlesTexProgram,
    /// Makes something small large.
    spread: GlesTexProgram,
}

impl Glow {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Self> {
        let mut step = |size: (i32, i32)| {
            let step =
                Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, size.into());
            step.map_err(|error| anyhow!("there is no room for it: {error}"))
        };
        let steps = [step(SIZES[0])?, step(SIZES[1])?, step(SIZES[2])?];
        let mut program = |shader: &str| {
            let size = UniformName::new("size", UniformType::_2f);
            let bright = UniformName::new("bright", UniformType::_1f);
            let program = renderer.compile_custom_texture_shader(shader, &[size, bright]);
            program.map_err(|error| anyhow!("the graphics card cannot do it: {error}"))
        };
        Ok(Self {
            steps,
            shrink: program(include_str!("glow/shrink.frag"))?,
            spread: program(include_str!("glow/spread.frag"))?,
        })
    }

    /// How large what is given to [`take`](Self::take) has to be.
    pub fn size() -> Size<i32, Physical> {
        SIZES[0].into()
    }

    /// Takes in what the player shows: these `elements`, which fill [`size`](Self::size).
    pub fn take<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        elements: &[E],
    ) -> Result<()> {
        draw(renderer, &mut self.steps[0], SIZES[0], elements)?;
        for to in 1..SIZES.len() {
            let from = &self.steps[to - 1];
            let element = whole(
                renderer,
                from,
                SIZES[to - 1],
                Rectangle::from_size(SIZES[to].into()),
                &self.shrink,
                Vec::new(),
            );
            draw(renderer, &mut self.steps[to], SIZES[to], &[element])?;
        }
        Ok(())
    }

    /// It all over a screen of this `size`, in this `light`.
    pub fn element(
        &self,
        renderer: &GlesRenderer,
        size: Size<i32, Physical>,
        light: Light,
    ) -> TextureShaderElement {
        let bright = match light {
            Light::Soft => 0.45,
            Light::Bright => 0.85,
        };
        let screen = Rectangle::from_size(size);
        let spread = &self.spread;
        whole(
            renderer,
            &self.steps[2],
            SIZES[2],
            screen,
            spread,
            vec![Uniform::new("bright", bright)],
        )
    }
}

/// Draws the `elements` into a texture of this `size`.
pub(crate) fn draw<E: RenderElement<GlesRenderer>>(
    renderer: &mut GlesRenderer,
    into: &mut GlesTexture,
    size: (i32, i32),
    elements: &[E],
) -> Result<()> {
    let mut target = renderer.bind(into)?;
    let mut damage = OutputDamageTracker::new(size, 1.0, Transform::Normal);
    damage
        .render_output(renderer, &mut target, 0, elements, [0.0; 4])
        .map_err(|error| anyhow!("it cannot be drawn: {error}"))?;
    Ok(())
}

/// All of a texture of the size `own`, drawn all over `area` by `program`, which is told that size and
/// these `uniforms`.
pub(crate) fn whole(
    renderer: &GlesRenderer,
    texture: &GlesTexture,
    own: (i32, i32),
    area: Rectangle<i32, Physical>,
    program: &GlesTexProgram,
    mut uniforms: Vec<Uniform<'static>>,
) -> TextureShaderElement {
    let element = TextureRenderElement::from_static_texture(
        Id::new(),
        renderer.context_id(),
        area.loc.to_f64(),
        texture.clone(),
        1,
        Transform::Normal,
        None,
        Some(Rectangle::from_size(
            (f64::from(own.0), f64::from(own.1)).into(),
        )),
        Some((area.size.w, area.size.h).into()),
        None,
        Kind::Unspecified,
    );
    uniforms.push(Uniform::new("size", (own.0 as f32, own.1 as f32)));
    TextureShaderElement::new(element, program.clone(), uniforms)
}
