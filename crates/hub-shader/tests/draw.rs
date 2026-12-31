//! Draws every backdrop and every visual with the OpenGL of this computer, without a window. Where there is
//! none, as on a server without Mesa, the tests say so and pass.
#![cfg(target_os = "linux")]

use std::ffi::{CStr, c_void};

use glow::HasContext;
use glutin::api::egl::{context::PossiblyCurrentContext, device::Device, display::Display};
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, Version};
use glutin::prelude::*;
use hub_shader::{
    BANDS, Backdrop, Layer, Painter, Picture, ROWS, Scene, Shape, Sound, Uniforms, Visual,
    Visualizer, WAVE,
};

const SIZE: (u32, u32) = (160, 90);
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
    <rect width="100" height="100" fill="#00ff00"/></svg>"##;

/// OpenGL drawing into a texture.
struct Canvas {
    gl: glow::Context,
    display: Display,
    _context: PossiblyCurrentContext,
}

impl Canvas {
    fn new() -> Option<Self> {
        Self::with(ContextApi::Gles(Some(Version::new(3, 0))))
    }

    fn with(api: ContextApi) -> Option<Self> {
        let devices = Device::query_devices().ok()?;
        let found = devices.into_iter().find_map(|device| {
            // SAFETY: no native display is passed that could be wrong.
            let display = unsafe { Display::with_device(&device, None) }.ok()?;
            let attributes = ContextAttributesBuilder::new()
                .with_context_api(api)
                .build(None);
            let template = ConfigTemplateBuilder::new()
                .with_surface_type(glutin::config::ConfigSurfaceTypes::empty())
                .build();
            // SAFETY: the configuration is from this display, and there is no window.
            let context = unsafe {
                let config = display.find_configs(template).ok()?.next()?;
                display.create_context(&config, &attributes).ok()?
            };
            Some((display, context.make_current_surfaceless().ok()?))
        });
        let Some((display, context)) = found else {
            eprintln!("skipped: there is no OpenGL without a window here");
            return None;
        };
        // SAFETY: the context was just made current, and stays so on this thread.
        let gl = unsafe {
            let load = |name: &CStr| display.get_proc_address(name);
            let gl = glow::Context::from_loader_function_cstr(load);
            let texture = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let (width, height) = (SIZE.0 as i32, SIZE.1 as i32);
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::RGBA8, width, height);
            let target = gl.create_framebuffer().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            gl
        };
        Some(Self {
            gl,
            display,
            _context: context,
        })
    }

    fn painter(&self) -> Painter {
        let load = |name: &CStr| -> *const c_void { self.display.get_proc_address(name) };
        // SAFETY: the context is current for as long as `self` exists.
        unsafe { Painter::new(load) }.unwrap()
    }

    fn visualizer(&self) -> Visualizer {
        let load = |name: &CStr| -> *const c_void { self.display.get_proc_address(name) };
        // SAFETY: the context is current for as long as `self` exists.
        unsafe { Visualizer::new(load) }.unwrap()
    }

    /// The color at a place given from the top left, each from 0 to 1.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let mut pixel = [0; 4];
        let across = (x * SIZE.0 as f32) as i32;
        let up = ((1.0 - y) * SIZE.1 as f32) as i32;
        // SAFETY: the context is current, and there is room for the one pixel.
        unsafe {
            let to = glow::PixelPackData::Slice(Some(&mut pixel));
            let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
            self.gl.read_pixels(across, up, 1, 1, format, kind, to);
            assert_eq!(self.gl.get_error(), glow::NO_ERROR);
        }
        [pixel[0], pixel[1], pixel[2]]
    }
}

/// A blue theme with the first picture showing.
fn uniforms() -> Uniforms {
    Uniforms {
        pixels: SIZE,
        scale: 1.0,
        background: [0.0, 0.0, 1.0],
        surface: [0.0, 0.0, 1.0],
        zoom_first: 1.0,
        zoom_second: 1.0,
        presence: 1.0,
        ..Uniforms::default()
    }
}

/// Fills `layer` with one color.
fn fill(painter: &mut Painter, layer: Layer, color: [u8; 3]) {
    let picture = Picture {
        width: 3,
        height: 3,
        bytes: &color.repeat(9),
    };
    painter.set_picture(layer, picture).unwrap();
}

fn draw(canvas: &Canvas, painter: &mut Painter, backdrop: &str, uniforms: &Uniforms) -> [u8; 3] {
    let backdrop = Backdrop::of(backdrop).unwrap();
    painter.prepare(backdrop, Some(SVG)).unwrap();
    painter.draw(backdrop, uniforms).unwrap();
    canvas.at(0.7, 0.4)
}

#[test]
fn every_backdrop_can_be_drawn() {
    every_backdrop(ContextApi::Gles(Some(Version::new(3, 0))));
}

#[test]
fn every_backdrop_can_be_drawn_with_desktop_opengl() {
    every_backdrop(ContextApi::OpenGl(Some(Version::new(3, 3))));
}

fn every_backdrop(api: ContextApi) {
    let Some(canvas) = Canvas::with(api) else {
        return;
    };
    let mut painter = canvas.painter();
    fill(&mut painter, Layer::First, [255, 0, 0]);
    for backdrop in Backdrop::all() {
        let color = draw(&canvas, &mut painter, backdrop.name(), &uniforms());
        let drawing = backdrop.drawing().is_some();
        let picture = !matches!(
            backdrop.name(),
            "cover-flow"
                | "gallery"
                | "cinema"
                | "vinyl"
                | "bookshelf"
                | "manga"
                | "pop-art"
                | "ps4"
        );
        assert_eq!(color[1] > 200, drawing, "{}: {color:?}", backdrop.name());
        assert_eq!(color[0] > 20, picture, "{}: {color:?}", backdrop.name());
    }
    painter.release();
    // SAFETY: the context is current.
    assert_eq!(unsafe { canvas.gl.get_error() }, glow::NO_ERROR);
}

#[test]
fn pictures_fade_and_go_under_what_covers_them() {
    let Some(canvas) = Canvas::new() else { return };
    let mut painter = canvas.painter();
    fill(&mut painter, Layer::First, [255, 0, 0]);
    fill(&mut painter, Layer::Second, [0, 255, 0]);
    let mut frame = uniforms();
    frame.blend = 0.5;
    let [red, green, _] = draw(&canvas, &mut painter, "default", &frame);
    assert!(red > 100 && red.abs_diff(green) < 2, "{red} {green}");
    frame.blend = 1.0;
    assert_eq!(draw(&canvas, &mut painter, "default", &frame)[0], 0);
    frame.covered = 1.0;
    let covered = draw(&canvas, &mut painter, "netflix", &frame);
    assert_eq!(covered, [0, 0, 255]);
    painter.release();
}

#[test]
fn the_backdrop_is_blurred_behind_the_glass() {
    let Some(canvas) = Canvas::new() else { return };
    let mut painter = canvas.painter();
    fill(&mut painter, Layer::First, [255, 0, 0]);
    fill(&mut painter, Layer::FrostFirst, [0, 255, 0]);
    let mut frame = Uniforms {
        top: 45.0,
        glass: [
            Shape {
                x: 16.0,
                y: 9.0,
                width: 128.0,
                height: 18.0,
            },
            Shape {
                x: 120.0,
                y: 60.0,
                width: 40.0,
                height: 30.0,
            },
        ],
        ..uniforms()
    };
    draw(&canvas, &mut painter, "default", &frame);
    let sharp = |[red, green, _]: [u8; 3]| red > 0 && green == 0;
    let [red, green, _] = canvas.at(0.5, 0.2);
    assert!(red == 0 && green > 0, "in the glass: {red} {green}");
    assert!(sharp(canvas.at(0.5, 0.45)), "below it");
    let [red, green, _] = canvas.at(0.9, 0.8);
    assert!(red == 0 && green > 0, "in the other: {red} {green}");
    // A theme without pictures has none there either.
    draw(&canvas, &mut painter, "cover-flow", &frame);
    assert_eq!(canvas.at(0.5, 0.2), [0, 0, 255]);

    frame.veil = 1.0;
    draw(&canvas, &mut painter, "default", &frame);
    assert_eq!(canvas.at(0.5, 0.2), [0, 0, 255], "the veil is over it");
    assert!(sharp(canvas.at(0.5, 0.8)), "and ends at the top");
    painter.release();
}

#[test]
fn a_drawing_is_blurred_behind_the_glass() {
    let Some(canvas) = Canvas::new() else { return };
    let mut painter = canvas.painter();
    // Green at the left and red at the right.
    let halves = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90">
        <rect width="80" height="90" fill="#00ff00"/>
        <rect x="80" width="80" height="90" fill="#ff0000"/></svg>"##;
    let backdrop = Backdrop::of("pop-art").unwrap();
    painter.prepare(backdrop, Some(halves)).unwrap();
    let glass = Shape {
        x: 0.0,
        y: 0.0,
        width: 160.0,
        height: 40.0,
    };
    let frame = Uniforms {
        glass: [glass, Shape::default()],
        ..uniforms()
    };
    painter.draw(backdrop, &frame).unwrap();
    assert_eq!(canvas.at(0.48, 0.8), [0, 255, 0], "sharp below it");
    let [red, green, _] = canvas.at(0.48, 0.2);
    assert!(red > 60 && green > 60, "{red} {green}");
    painter.release();
}

#[test]
fn the_state_of_opengl_is_left_alone() {
    let Some(canvas) = Canvas::new() else { return };
    let mut painter = canvas.painter();
    let gl = &canvas.gl;
    // SAFETY: the context is current.
    let state = || unsafe {
        let mut viewport = [0; 4];
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
        (
            viewport,
            gl.is_enabled(glow::BLEND),
            gl.is_enabled(glow::DEPTH_TEST),
            gl.get_parameter_i32(glow::ACTIVE_TEXTURE),
            gl.get_parameter_i32(glow::TEXTURE_BINDING_2D),
            gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
            gl.get_parameter_i32(glow::CURRENT_PROGRAM),
            gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING),
        )
    };
    // SAFETY: the context is current.
    unsafe {
        gl.viewport(1, 2, 3, 4);
        gl.enable(glow::BLEND);
        gl.active_texture(glow::TEXTURE2);
        gl.bind_texture(glow::TEXTURE_2D, Some(gl.create_texture().unwrap()));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 8);
    }
    let before = state();
    fill(&mut painter, Layer::First, [255, 0, 0]);
    draw(&canvas, &mut painter, "ps4", &uniforms());
    assert_eq!(state(), before);
    painter.release();
    let mut visualizer = canvas.visualizer();
    assert_eq!(state(), before);
    // SAFETY: the context is current.
    let target = || unsafe { gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) };
    let drawn_into = target();
    for visual in Visual::ALL {
        visualizer.draw(visual, silence(), &scene()).unwrap();
        assert_eq!((state(), target()), (before, drawn_into), "{visual:?}");
    }
    visualizer.release();
}

#[test]
fn a_missing_or_broken_drawing_is_an_error() {
    let Some(canvas) = Canvas::new() else { return };
    let mut painter = canvas.painter();
    let backdrop = Backdrop::of("vinyl").unwrap();
    assert!(painter.prepare(backdrop, None).is_err());
    assert!(painter.prepare(backdrop, Some("<svg")).is_err());
    assert!(painter.draw(backdrop, &uniforms()).is_err());
    painter.release();
}

/// A cover in the middle, on dark blue, with red for what is quiet and green for what is loud.
fn scene() -> Scene {
    Scene {
        pixels: SIZE,
        scale: 1.0,
        background: [0.0, 0.0, 0.2],
        low: [1.0, 0.0, 0.0],
        high: [0.0, 1.0, 0.0],
        cover: Shape {
            x: 60.0,
            y: 16.0,
            width: 40.0,
            height: 40.0,
        },
        shown: 1.0,
        ..Scene::default()
    }
}

fn silence() -> Sound<'static> {
    Sound {
        spectrum: &[0.0; BANDS],
        wave: &[0.0; WAVE],
        peaks: &[0.0; BANDS],
        history: &[[0.0; BANDS]; ROWS],
        written: 0.0,
    }
}

#[test]
fn every_visual_shows_what_is_heard() {
    for api in [
        ContextApi::Gles(Some(Version::new(3, 0))),
        ContextApi::OpenGl(Some(Version::new(3, 3))),
    ] {
        let Some(canvas) = Canvas::with(api) else {
            return;
        };
        let mut visualizer = canvas.visualizer();
        let scene = scene();
        let brightness = |canvas: &Canvas, x, y| {
            let [red, green, _] = canvas.at(x, y);
            u32::from(red) + u32::from(green)
        };
        // Only the lowest quarter of the spectrum, or a wave that is high up on the left.
        let spectrum = std::array::from_fn(|band| if band < BANDS / 4 { 1.0 } else { 0.0 });
        let wave = std::array::from_fn(|point| if point < WAVE / 2 { 0.5 } else { 0.0 });
        // It has been so for half of the time that is remembered.
        let history = std::array::from_fn(|row| match row {
            0..=127 => spectrum,
            _ => [0.0; BANDS],
        });
        let loud = Sound {
            spectrum: &spectrum,
            wave: &wave,
            peaks: &spectrum,
            history: &history,
            written: 0.0,
        };
        let silent = silence();
        let up = 0.4 - 0.5 * 0.4 * 0.8 * (0.25_f32 * std::f32::consts::PI).sin();
        for (visual, lit, dark) in [
            (Visual::Bars, (0.15, 0.7), (0.8, 0.7)),
            (Visual::Ring, (0.5, 0.72), (0.5, 0.05)),
            (Visual::Wave, (0.25, up), (0.75, up)),
            (Visual::Mirror, (0.695, 0.25), (0.9, 0.25)),
            (Visual::Fire, (0.12, 0.9), (0.8, 0.5)),
            // Between two of the lines on the wall.
            (Visual::Tunnel, (0.516, 0.8), (0.516, 0.02)),
            (Visual::Spectrogram, (0.9, 0.9), (0.9, 0.3)),
            (Visual::Spectrogram, (0.6, 0.9), (0.4, 0.9)),
        ] {
            visualizer.draw(visual, loud, &scene).unwrap();
            let (lit, dark) = (
                brightness(&canvas, lit.0, lit.1),
                brightness(&canvas, dark.0, dark.1),
            );
            assert!(lit > 150 && dark < 100, "{visual:?}: {lit} {dark}");
        }
        // The room of a cover that is not shown is used.
        for visual in [Visual::Mirror, Visual::Tunnel] {
            let mut beside_the_middle = |shown| {
                let scene = Scene { shown, ..scene };
                visualizer.draw(visual, loud, &scene).unwrap();
                let places = (0..20).map(|at| 0.52 + at as f32 * 0.004);
                places.map(|x| brightness(&canvas, x, 0.5)).sum::<u32>()
            };
            let (with, without) = (beside_the_middle(1.0), beside_the_middle(0.0));
            assert!(without > with + 200, "{visual:?}: {with} {without}");
        }
        visualizer.draw(Visual::Bars, silent, &scene).unwrap();
        assert!(brightness(&canvas, 0.15, 0.9) < 3, "silence is dark");
        let beating = Scene {
            beat: 1.0,
            passed: 0.02,
            ..scene
        };
        // Their parts are small or move, so they are looked at as a whole.
        let light = |canvas: &Canvas| -> u32 {
            let places = (0..1600).map(|at| ((at % 40) as f32 / 40.0, (at / 40) as f32 / 40.0));
            places.map(|(x, y)| brightness(canvas, x, y)).sum()
        };
        for visual in Visual::ALL {
            let mut shown = |sound, scene| {
                // Some build up from one frame to the next.
                for _ in 0..5 {
                    visualizer.draw(visual, sound, scene).unwrap();
                }
                light(&canvas)
            };
            let (calm, lively) = (shown(silent, &scene), shown(loud, &beating));
            assert!(lively > calm + 1600, "{visual:?}: {calm} {lively}");
        }
        // On a large screen, of which this shows a corner, some are drawn smaller first.
        let large = Scene {
            pixels: (3840, 2160),
            scale: 24.0,
            ..beating
        };
        visualizer.draw(Visual::Fire, loud, &large).unwrap();
        assert!(brightness(&canvas, 0.9, 0.5) > 150);
        visualizer.draw(Visual::Fire, silent, &large).unwrap();
        assert!(brightness(&canvas, 0.9, 0.5) < 100);
        visualizer.release();
        // SAFETY: the context is current.
        assert_eq!(unsafe { canvas.gl.get_error() }, glow::NO_ERROR);
    }
}
