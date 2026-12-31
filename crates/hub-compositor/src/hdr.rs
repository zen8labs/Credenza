//! Usual colors and those with a high dynamic range on one screen (ADR-0112).
//!
//! While the display has HDR, the frames of a film go to it as they are. All that is behind or over them is
//! drawn as always, into one texture for each of the two, and that is written as HDR once. The other way
//! around, a film with HDR is made usual for whatever has none: a recording, the light around it, or the
//! display while it does not have HDR.

use anyhow::{Result, anyhow};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Id, RenderElement};
use smithay::backend::renderer::gles::element::TextureShaderElement;
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexProgram, GlesTexture, UniformName, UniformType,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::{Physical, Rectangle};

use crate::filter::{Texture, plain};
use crate::glow;

/// How bright white is that is not HDR, in nits, by ITU-R BT.2408. As in `start.frag`.
pub const WHITE: u32 = 203;

/// How bright a display with HDR gets.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Brightness {
    /// The most, in nits, if it says that.
    pub most: Option<u32>,
    /// The least, in ten thousandths of a nit.
    pub least: u32,
}

/// What a display is told of what it shows, as `hdr_output_metadata` of the kernel, by CTA-861-G: that it is PQ,
/// and gets as bright as the display itself, so that this has nothing left to adapt.
#[cfg(any(feature = "direct", test))]
pub fn metadata(Brightness { most, least }: Brightness) -> [u8; 32] {
    const PQ: u8 = 2;
    // Red, green, blue and white of BT.2020, as (x, y) in steps of 0.00002.
    const PLACES: [u16; 8] = [35_400, 14_600, 8_500, 39_850, 6_550, 2_300, 15_635, 16_450];
    // One that does not say is told that nobody knows.
    let most = most.map_or(0, |most| most.try_into().unwrap_or(u16::MAX));
    let least = least.try_into().unwrap_or(u16::MAX);
    // The kind of it, once for the kernel and once for the display, is 0. The last two are how bright the brightest
    // pixel and the brightest picture are.
    let numbers = PLACES.into_iter().chain([most, least, most, 0]);
    let mut told = [0; 32];
    told[4] = PQ;
    for (place, number) in told[6..].as_chunks_mut::<2>().0.iter_mut().zip(numbers) {
        *place = number.to_ne_bytes();
    }
    told
}

/// What something was drawn from: it is as it was if this is the same.
type Drawn = (
    (i32, i32),
    Vec<(Id, CommitCounter, Rectangle<i32, Physical>)>,
);

/// What is behind the film or over it, with usual colors.
#[derive(Default)]
struct Part {
    texture: Texture,
    of: Option<Drawn>,
}

impl Part {
    /// Has it be these `elements`. Returns whether it is anything else than before.
    fn draw<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        elements: &[E],
    ) -> Result<bool> {
        let of = elements.iter().map(|element| {
            let area = element.geometry(1.0.into());
            (element.id().clone(), element.current_commit(), area)
        });
        let of = Some((size, of.collect()));
        if self.of == of {
            return Ok(false);
        }
        self.of = None;
        let texture = self.texture.with_colors(renderer, size, Fourcc::Abgr8888)?;
        glow::draw(renderer, texture, size, elements)?;
        self.of = of;
        Ok(true)
    }

    fn texture(&mut self, renderer: &mut GlesRenderer, size: (i32, i32)) -> Result<&GlesTexture> {
        let texture = self.texture.with_colors(renderer, size, Fourcc::Abgr8888);
        texture.map(|texture| &*texture)
    }
}

/// What makes one of the other.
pub struct Hdr {
    to_hdr: GlesTexProgram,
    to_usual: GlesTexProgram,
    behind: Part,
    over: Part,
    /// What is behind, written as HDR. Mostly it stays as it is, so that each frame of the film has one thing
    /// less to do.
    written: Texture,
    film: Texture,
    /// The film, as small as it is for the light around it.
    small: Texture,
}

impl Hdr {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Self> {
        let mut program = |shader: &str| {
            let size = UniformName::new("size", UniformType::_2f);
            let program = renderer.compile_custom_texture_shader(shader, &[size]);
            program.map_err(|error| anyhow!("the graphics card cannot do it: {error}"))
        };
        Ok(Self {
            to_hdr: program(concat!(
                include_str!("hdr/start.frag"),
                include_str!("hdr/to_hdr.frag")
            ))?,
            to_usual: program(concat!(
                include_str!("hdr/start.frag"),
                include_str!("hdr/to_usual.frag")
            ))?,
            behind: Part::default(),
            over: Part::default(),
            written: Texture::default(),
            film: Texture::default(),
            small: Texture::default(),
        })
    }

    /// These `elements`, which are over the film on a screen of this `size` and have usual colors, written as HDR.
    pub fn over<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        elements: &[E],
    ) -> Result<TextureShaderElement> {
        self.over.draw(renderer, size, elements)?;
        let texture = self.over.texture(renderer, size)?;
        Ok(all(renderer, texture, size, &self.to_hdr))
    }

    /// The same for what is behind it.
    pub fn behind<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        elements: &[E],
    ) -> Result<TextureRenderElement<GlesTexture>> {
        let is_other = self.behind.draw(renderer, size, elements)?;
        // Nothing is seen through it, so it needs no more of that than there is with 10 bits.
        let written = self
            .written
            .with_colors(renderer, size, Fourcc::Abgr2101010)?;
        if is_other {
            let texture = self.behind.texture(renderer, size)?;
            let shown = all(renderer, texture, size, &self.to_hdr);
            glow::draw(renderer, written, size, &[shown])?;
        }
        Ok(plain(renderer, written, size))
    }

    /// What was over the film last, and what was behind it, with usual colors.
    pub fn usual(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
    ) -> Result<[TextureRenderElement<GlesTexture>; 2]> {
        let over = self.over.texture(renderer, size)?;
        let over = plain(renderer, over, size);
        let behind = self.behind.texture(renderer, size)?;
        Ok([over, plain(renderer, behind, size)])
    }

    /// The film that these `elements` of a screen of this `size` are, with usual colors.
    pub fn soften<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        elements: &[E],
    ) -> Result<TextureShaderElement> {
        let texture = self.film.with_colors(renderer, size, Fourcc::Abgr2101010)?;
        glow::draw(renderer, texture, size, elements)?;
        Ok(all(renderer, texture, size, &self.to_usual))
    }

    /// The same for the light around it.
    pub fn soften_small<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        elements: &[E],
    ) -> Result<TextureShaderElement> {
        let texture = self
            .small
            .with_colors(renderer, size, Fourcc::Abgr2101010)?;
        glow::draw(renderer, texture, size, elements)?;
        Ok(all(renderer, texture, size, &self.to_usual))
    }
}

fn all(
    renderer: &GlesRenderer,
    texture: &GlesTexture,
    size: (i32, i32),
    program: &GlesTexProgram,
) -> TextureShaderElement {
    let area = Rectangle::from_size(size.into());
    glow::whole(renderer, texture, size, area, program, Vec::new())
}

#[cfg(test)]
mod tests;
