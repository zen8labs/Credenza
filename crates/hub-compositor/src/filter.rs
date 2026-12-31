//! What a player shows, as if it was on another screen: a tube, or that of a handheld (ADR-0109).
//!
//! Emulators hand over pictures that they have enlarged. So the window of the player is drawn into a texture
//! first that has as many pixels as the console had, which finds them again. That is made into what is
//! seen by one shader, in the same frame. A texture that small also makes it little work: from one as
//! large as the screen, it took an integrated graphics card four times as long.

use anyhow::{Result, anyhow};
use hub_pipe::compositor::Filter;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{Id, Kind, RenderElement};
use smithay::backend::renderer::gles::element::TextureShaderElement;
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::{Offscreen, Renderer, Texture as _};
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};

use crate::glow;
use crate::region::Fitted;

/// How many pixels of the screen a line of a tube takes at least, to be seen as one.
const LEAST_LINE: i32 = 3;
/// How many lines a tube has if nobody says, where there is room for them.
const USUAL_LINES: i32 = 270;
/// How many pixels are kept along each line, for as many lines, if nobody says how many there were.
const MOST_ALONG_LINE: i32 = 4;
/// How far the glass bends.
const BEND: (f32, f32) = (0.03, 0.045);

/// How to show what is played.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    pub filter: Filter,
    /// The shape of the picture, how wide for how high, if there is something beside it in the window.
    pub shape: Option<(u16, u16)>,
    /// How many pixels the console had each way, as far as that is known.
    pub columns: Option<u16>,
    pub lines: Option<u16>,
}

/// How a shader does it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Way {
    /// How many pixels its texture has.
    texture: (i32, i32),
    /// How many the one has that this is made of. Every pixel of a film counts then, or lines would flicker
    /// as it moves: a graphics card takes in two at a time each way.
    before: Option<(i32, i32)>,
    beams: bool,
    bend: (f32, f32),
}

impl Look {
    /// The way to have a picture so that has this `size` on the screen. None if nobody knows the pixels it is
    /// about.
    fn way(self, size: Size<i32, Physical>) -> Option<Way> {
        let columns = self.columns.map(i32::from);
        let lines = self.lines.map(i32::from);
        let (texture, beams) = match self.filter {
            Filter::Crt | Filter::CurvedCrt => {
                let lines = lines.unwrap_or(USUAL_LINES.min(size.h / LEAST_LINE)).max(1);
                let beams = size.h / lines >= LEAST_LINE;
                // Along a line there is no end to what a beam can show.
                let columns = columns.unwrap_or(lines * MOST_ALONG_LINE).min(size.w);
                let lines = if beams { lines } else { lines.min(size.h) };
                ((columns, lines), beams)
            }
            Filter::Lcd | Filter::Sharp => ((columns?, lines?), false),
        };
        let before = beams.then_some(((texture.0 * 2).min(size.w), texture.1 * 2));
        let bend = match self.filter {
            Filter::CurvedCrt => BEND,
            _ => (0.0, 0.0),
        };
        Some(Way {
            texture,
            before,
            beams,
            bend,
        })
    }

    /// The part of a `frame` that has the picture.
    pub fn picture(self, frame: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let Some((wide, high)) = self.shape else {
            return frame;
        };
        let shape = Rectangle::from_size((wide.into(), high.into()).into());
        Fitted::new(shape, frame, false).area(shape)
    }

    /// What of the picture is seen at this `place` of the screen, where the picture has this `area`.
    /// As in `crt.frag`.
    pub fn under(
        self,
        area: Rectangle<f64, Logical>,
        place: Point<f64, Logical>,
    ) -> Point<f64, Logical> {
        if self.filter != Filter::CurvedCrt || !area.contains(place) {
            return place;
        }
        let from_middle =
            |place: f64, start: f64, length: f64| (place - start) / length * 2.0 - 1.0;
        let x = from_middle(place.x, area.loc.x, area.size.w);
        let y = from_middle(place.y, area.loc.y, area.size.h);
        let bent = |own: f64, other: f64, bend: f32| own * (1.0 + f64::from(bend) * other * other);
        let back = |from: f64, start: f64, length: f64| {
            // Beside the glass is what is closest.
            start + (from.clamp(-1.0, 1.0) + 1.0) / 2.0 * length
        };
        Point::from((
            back(bent(x, y, BEND.0), area.loc.x, area.size.w),
            back(bent(y, x, BEND.1), area.loc.y, area.size.h),
        ))
    }
}

/// Something to draw into, of the size it had last.
#[derive(Default)]
pub(crate) struct Texture(Option<((i32, i32), GlesTexture)>);

impl Texture {
    /// It with this `size`.
    fn of(&mut self, renderer: &mut GlesRenderer, size: (i32, i32)) -> Result<&mut GlesTexture> {
        self.with_colors(renderer, size, Fourcc::Abgr8888)
    }

    /// The same, for which a pixel is always written with these `colors`.
    pub fn with_colors(
        &mut self,
        renderer: &mut GlesRenderer,
        size: (i32, i32),
        colors: Fourcc,
    ) -> Result<&mut GlesTexture> {
        let texture = match self.0.take() {
            Some((had, texture)) if had == size => texture,
            _ => {
                let made = Offscreen::create_buffer(renderer, colors, size.into());
                made.map_err(|error| anyhow!("there is no room for it: {error}"))?
            }
        };
        Ok(&mut self.0.insert((size, texture)).1)
    }
}

/// All of a `texture`, as large as `size`.
pub(crate) fn plain(
    renderer: &GlesRenderer,
    texture: &GlesTexture,
    size: (i32, i32),
) -> TextureRenderElement<GlesTexture> {
    // Without saying so, it would be as much of it as is asked for.
    let all = texture.size().to_logical(1, Transform::Normal).to_f64();
    TextureRenderElement::from_static_texture(
        Id::new(),
        renderer.context_id(),
        (0.0, 0.0),
        texture.clone(),
        1,
        Transform::Normal,
        None,
        Some(Rectangle::from_size(all)),
        Some(size.into()),
        None,
        Kind::Unspecified,
    )
}

/// What shows pictures so.
pub struct Filters {
    beams: GlesTexProgram,
    crt: GlesTexProgram,
    lcd: GlesTexProgram,
    sharp: GlesTexProgram,
    before: Texture,
    /// What the player shows, in the pixels of the console.
    picture: Texture,
    /// The same as the beams of a tube draw it: with all pixels of the screen from top to bottom.
    drawn: Texture,
}

impl Filters {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Self> {
        let names = [
            UniformName::new("size", UniformType::_2f),
            UniformName::new("shown", UniformType::_2f),
        ];
        let of_glass = [UniformName::new("bend", UniformType::_2f)];
        let mut program = |shader: &str, names: &[UniformName<'_>]| {
            let program = renderer.compile_custom_texture_shader(shader, names);
            program.map_err(|error| anyhow!("the graphics card cannot do it: {error}"))
        };
        let crt = [&names[..], &of_glass].concat();
        Ok(Self {
            beams: program(
                concat!(
                    include_str!("filter/start.frag"),
                    include_str!("filter/beams.frag")
                ),
                &names,
            )?,
            crt: program(
                concat!(
                    include_str!("filter/start.frag"),
                    include_str!("filter/crt.frag")
                ),
                &crt,
            )?,
            lcd: program(
                concat!(
                    include_str!("filter/start.frag"),
                    include_str!("filter/lcd.frag")
                ),
                &names,
            )?,
            sharp: program(
                concat!(
                    include_str!("filter/start.frag"),
                    include_str!("filter/sharp.frag")
                ),
                &names,
            )?,
            before: Texture::default(),
            picture: Texture::default(),
            drawn: Texture::default(),
        })
    }

    /// Returns how what the player shows is seen in this `area` with this `look`, or nothing if there is
    /// no way to. `elements` says what there is to draw of it for a texture of the size it is given.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        look: Look,
        area: Rectangle<i32, Physical>,
        elements: impl FnOnce(&mut GlesRenderer, (i32, i32)) -> Vec<E>,
    ) -> Result<Option<TextureShaderElement>> {
        let Some(way) = look.way(area.size).filter(|_| !area.is_empty()) else {
            return Ok(None);
        };
        let size = way.texture;
        let first = way.before.unwrap_or(size);
        let elements = elements(renderer, first);
        let picture = if way.before.is_some() {
            let before = self.before.of(renderer, first)?;
            glow::draw(renderer, before, first, &elements)?;
            let smaller = plain(renderer, before, size);
            let picture = self.picture.of(renderer, size)?;
            glow::draw(renderer, picture, size, &[smaller])?;
            picture
        } else {
            let picture = self.picture.of(renderer, size)?;
            glow::draw(renderer, picture, size, &elements)?;
            picture
        };
        let shown =
            |(width, height): (i32, i32)| Uniform::new("shown", (width as f32, height as f32));
        let on_screen = shown((area.size.w, area.size.h));
        let mut uniforms = vec![on_screen];
        let program = match look.filter {
            Filter::Crt | Filter::CurvedCrt => {
                uniforms.push(Uniform::new("bend", way.bend));
                &self.crt
            }
            Filter::Lcd => &self.lcd,
            Filter::Sharp => &self.sharp,
        };
        if !way.beams {
            let element = glow::whole(renderer, picture, size, area, program, uniforms);
            return Ok(Some(element));
        }
        // They are soft from left to right, so that this is a small part of the screen.
        let high = (size.0, area.size.h);
        let whole = Rectangle::from_size(high.into());
        let beams = glow::whole(
            renderer,
            picture,
            size,
            whole,
            &self.beams,
            vec![shown(high)],
        );
        let drawn = self.drawn.of(renderer, high)?;
        glow::draw(renderer, drawn, high, &[beams])?;
        let element = glow::whole(renderer, drawn, high, area, program, uniforms);
        Ok(Some(element))
    }
}

#[cfg(test)]
pub(crate) mod tests;
