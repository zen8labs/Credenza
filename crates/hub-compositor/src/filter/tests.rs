use std::time::{Duration, Instant};

use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::gles::ffi;
use smithay::backend::renderer::utils::CommitCounter;
use smithay::backend::renderer::{Bind, ExportMem};

use super::*;

fn look(filter: Filter, size: Option<(u16, u16)>) -> Look {
    Look {
        filter,
        shape: None,
        columns: size.map(|size| size.0),
        lines: size.map(|size| size.1),
    }
}

fn way(look: Look, height: i32) -> Option<Way> {
    look.way((height * 4 / 3, height).into())
}

#[test]
fn a_tube_has_lines_where_there_is_room_for_them() {
    let snes = way(look(Filter::Crt, Some((256, 224))), 1080).unwrap();
    assert!(snes.beams);
    assert_eq!(snes.texture, (256, 224));
    assert_eq!(snes.before, Some((512, 448)));
    let ps2 = Look {
        columns: None,
        ..look(Filter::Crt, Some((640, 480)))
    };
    let small = way(ps2, 1080).unwrap();
    assert!(!small.beams);
    assert_eq!(small.texture, (1440, 480));
    let large = way(ps2, 2160).unwrap();
    assert!(large.beams);
    assert_eq!(large.texture, (1920, 480));
}

#[test]
fn what_nobody_knows_the_lines_of_has_as_many_as_can_be_seen() {
    let lines = |height| {
        let way = way(look(Filter::Crt, None), height).unwrap();
        assert!(way.beams, "{height}");
        way.texture.1
    };
    assert_eq!([360, 783, 1080, 2160].map(lines), [120, 261, 270, 270]);
    // However small it is.
    assert_eq!(way(look(Filter::Crt, None), 1).unwrap().texture, (1, 1));
}

#[test]
fn what_is_about_pixels_needs_to_know_them() {
    for filter in [Filter::Lcd, Filter::Sharp] {
        assert!(way(look(filter, None), 1080).is_none());
        let way = way(look(filter, Some((160, 144))), 1080).unwrap();
        assert_eq!((way.texture, way.before), ((160, 144), None));
    }
}

#[test]
fn what_is_beside_the_picture_is_no_part_of_it() {
    let part = |shape, size: (i32, i32)| {
        let look = Look {
            shape,
            ..look(Filter::Crt, None)
        };
        let part = look.picture(Rectangle::from_size(size.into()));
        (part.loc.x, part.loc.y, part.size.w, part.size.h)
    };
    assert_eq!(part(None, (1920, 1080)), (0, 0, 1920, 1080));
    assert_eq!(part(Some((4, 3)), (1920, 1080)), (240, 0, 1440, 1080));
    assert_eq!(part(Some((16, 9)), (1920, 1200)), (0, 60, 1920, 1080));
    assert_eq!(part(Some((4, 3)), (1440, 1080)), (0, 0, 1440, 1080));
}

#[test]
fn the_pointer_is_at_what_is_seen_under_it() {
    let area = Rectangle::new((240.0, 0.0).into(), (1440.0, 1080.0).into());
    let under = |filter, x, y| {
        let place = look(filter, None).under(area, (x, y).into());
        (place.x.round(), place.y.round())
    };
    assert_eq!(under(Filter::Crt, 300.0, 40.0), (300.0, 40.0));
    let curved = |x, y| under(Filter::CurvedCrt, x, y);
    // The middle stays, and so do the middles of the edges.
    assert_eq!(curved(960.0, 540.0), (960.0, 540.0));
    assert_eq!(curved(240.0, 540.0), (240.0, 540.0));
    // Towards the corners the picture is smaller, so what is seen there is further out.
    let (x, y) = curved(300.0, 100.0);
    assert!(x < 300.0 && y < 100.0, "{x} {y}");
    // In the corner is nothing, and beside the picture is something else.
    assert_eq!(curved(240.0, 0.0), (240.0, 0.0));
    assert_eq!(curved(100.0, 100.0), (100.0, 100.0));
}

render_elements! {
    Drawn<=GlesRenderer>;
    Plain=SolidColorRenderElement,
    Filtered=TextureShaderElement,
    Window=TextureRenderElement<GlesTexture>,
}

/// Draws without a screen, with each graphics card there is.
#[allow(unsafe_code, reason = "OpenGL is only there in C")]
pub(crate) fn cards() -> Vec<(String, GlesRenderer)> {
    let devices = EGLDevice::enumerate().into_iter().flatten();
    let open = |device: EGLDevice| {
        // SAFETY: nothing else in the tests has a display.
        let display = unsafe { EGLDisplay::new(device) }.ok()?;
        let context = EGLContext::new(&display).ok()?;
        // SAFETY: the context is not current anywhere else.
        let mut renderer = unsafe { GlesRenderer::new(context) }.ok()?;
        // SAFETY: what OpenGL returns is a text that ends with a zero and stays.
        let name = renderer.with_context(|gl| unsafe {
            let name = gl.GetString(ffi::RENDERER);
            std::ffi::CStr::from_ptr(name.cast())
                .to_string_lossy()
                .into_owned()
        });
        Some((name.ok()?, renderer))
    };
    devices.filter_map(open).collect()
}

/// What a console with these pixels could show, enlarged to `size` as an emulator does it: colors, and
/// a pattern of single pixels.
fn picture((columns, lines): (i32, i32), size: (i32, i32)) -> Vec<Drawn> {
    let mut elements = Vec::new();
    let at = |x: i32, y: i32| (x * size.0 / columns, y * size.1 / lines);
    let mut fill = |x, y, width, height, color: [f32; 4]| {
        let (left, top) = at(x, y);
        let (right, bottom) = at(x + width, y + height);
        elements.push(Drawn::Plain(SolidColorRenderElement::new(
            Id::new(),
            Rectangle::new((left, top).into(), (right - left, bottom - top).into()),
            CommitCounter::default(),
            color,
            Kind::Unspecified,
        )));
    };
    for x in (20..60).step_by(2) {
        for y in (20..60).step_by(2) {
            fill(x, y, 1, 1, [1.0, 1.0, 1.0, 1.0]);
        }
    }
    let colors = [
        [1.0, 1.0, 1.0, 1.0],
        [1.0, 0.1, 0.1, 1.0],
        [0.1, 1.0, 0.1, 1.0],
        [0.1, 0.1, 1.0, 1.0],
        [0.5, 0.5, 0.5, 1.0],
        [0.9, 0.8, 0.2, 1.0],
    ];
    for (index, color) in (0..).zip(colors) {
        let wide = columns / 6;
        fill(index * wide + 4, lines / 2, wide - 8, lines / 3, color);
    }
    fill(0, 0, columns, lines, [0.05, 0.1, 0.25, 1.0]);
    elements
}

/// How long the graphics card takes, and what it shows if `keep` names a folder:
/// `cargo test --release -p hub-compositor -- --ignored --nocapture how_long`.
#[test]
#[ignore = "measures the graphics cards of this machine"]
#[allow(unsafe_code, reason = "OpenGL is only there in C")]
fn how_long_filters_take() {
    let keep = std::env::var_os("HUB_FILTER_PICTURES");
    for (name, mut renderer) in cards() {
        // The processor takes long, and tells nothing about graphics cards.
        if name.contains("llvmpipe") {
            continue;
        }
        println!("{name}");
        let mut filters = Filters::new(&mut renderer).unwrap();
        for size in [(1920, 1080), (3840, 2160)] {
            let own = (320, 240);
            let area = Rectangle::from_size(size.into());
            let mut screen = Offscreen::<GlesTexture>::create_buffer(
                &mut renderer,
                Fourcc::Abgr8888,
                size.into(),
            )
            .unwrap();
            let mut ready = Offscreen::<GlesTexture>::create_buffer(
                &mut renderer,
                Fourcc::Abgr8888,
                size.into(),
            )
            .unwrap();
            glow::draw(&mut renderer, &mut ready, size, &picture(own, size)).unwrap();
            // As a window of a player is drawn: one texture.
            let window = |renderer: &mut GlesRenderer, size| vec![plain(renderer, &ready, size)];
            let all = [
                None,
                Some(Filter::Crt),
                Some(Filter::CurvedCrt),
                Some(Filter::Lcd),
                Some(Filter::Sharp),
            ];
            for filter in all {
                let mut frame = |renderer: &mut GlesRenderer| {
                    let shown = match filter {
                        None => Drawn::Window(plain(renderer, &ready, size)),
                        Some(filter) => {
                            let look = look(filter, Some((320, 240)));
                            let shown = filters.show(renderer, look, area, window);
                            Drawn::Filtered(shown.unwrap().unwrap())
                        }
                    };
                    glow::draw(renderer, &mut screen, size, &[shown]).unwrap();
                    // SAFETY: it only waits.
                    renderer.with_context(|gl| unsafe { gl.Finish() }).unwrap();
                };
                let warm = Instant::now();
                while warm.elapsed() < Duration::from_millis(200) {
                    frame(&mut renderer);
                }
                let mut times: Vec<_> = (0..100)
                    .map(|_| {
                        let start = Instant::now();
                        frame(&mut renderer);
                        start.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                println!(
                    "  {size:?} {filter:?}: {:.2} ms, at most {:.2}",
                    times[50], times[98]
                );
                if let Some(folder) = &keep {
                    let whole = Rectangle::from_size(size.into());
                    let target = renderer.bind(&mut screen).unwrap();
                    let read = renderer
                        .copy_framebuffer(&target, whole, Fourcc::Abgr8888)
                        .unwrap();
                    let pixels = renderer.map_texture(&read).unwrap();
                    let name = format!("{filter:?}-{}x{}.rgba", size.0, size.1);
                    std::fs::write(std::path::Path::new(folder).join(name), pixels).unwrap();
                }
            }
        }
    }
}
