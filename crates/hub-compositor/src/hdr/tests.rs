use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};

use super::*;
use crate::filter::tests::cards;

const SIZE: (i32, i32) = (16, 16);

/// What PQ writes for so many nits.
fn pq(nits: f64) -> f32 {
    let root = (nits / 10_000.0).powf(0.159_301_757_812_5);
    let written = (0.835_937_5 + 18.851_562_5 * root) / (1.0 + 18.687_5 * root);
    written.powf(78.843_75) as f32
}

fn fill(color: [f32; 4]) -> SolidColorRenderElement {
    let area = Rectangle::from_size(SIZE.into());
    let commit = CommitCounter::default();
    SolidColorRenderElement::new(Id::new(), area, commit, color, Kind::Unspecified)
}

/// What is seen of this `element`, from 0 to 1.
fn seen<E: RenderElement<GlesRenderer>>(renderer: &mut GlesRenderer, element: E) -> [f32; 4] {
    let mut screen: GlesTexture =
        Offscreen::create_buffer(renderer, Fourcc::Abgr8888, SIZE.into()).unwrap();
    glow::draw(renderer, &mut screen, SIZE, &[element]).unwrap();
    let target = renderer.bind(&mut screen).unwrap();
    let whole = Rectangle::from_size(SIZE.into());
    let pixels = renderer
        .copy_framebuffer(&target, whole, Fourcc::Abgr8888)
        .unwrap();
    let pixels = renderer.map_texture(&pixels).unwrap();
    let middle = 4 * (8 * 16 + 8);
    [0, 1, 2, 3].map(|at| f32::from(pixels[middle + at]) / 255.0)
}

fn is_near(seen: [f32; 4], expected: [f32; 4]) -> bool {
    let far = seen.iter().zip(expected).map(|(one, other)| one - other);
    far.into_iter().all(|far| far.abs() < 0.012)
}

#[test]
fn white_is_as_bright_as_the_standard_says() {
    assert!((pq(203.0) - 0.5807).abs() < 0.0005);
    for (name, mut renderer) in cards() {
        let mut hdr = Hdr::new(&mut renderer).unwrap();
        let mut write = |color| {
            let element = hdr.over(&mut renderer, SIZE, &[fill(color)]);
            seen(&mut renderer, element.unwrap())
        };
        let white = pq(203.0);
        let shown = write([1.0; 4]);
        assert!(
            is_near(shown, [white, white, white, 1.0]),
            "{name}: {shown:?}"
        );
        let grey = pq(203.0 * 0.5_f64.powf(2.2));
        let shown = write([0.5, 0.5, 0.5, 1.0]);
        assert!(is_near(shown, [grey, grey, grey, 1.0]), "{name}: {shown:?}");
        // The red of BT.709 is not all of that of BT.2020.
        let red = [0.6274, 0.0691, 0.0164].map(|part| pq(203.0 * part));
        let shown = write([1.0, 0.0, 0.0, 1.0]);
        assert!(
            is_near(shown, [red[0], red[1], red[2], 1.0]),
            "{name}: {shown:?}"
        );
        // Half of it is seen, and nothing where there is nothing.
        let half = write([0.5; 4]);
        assert!(
            is_near(half, [white / 2.0, white / 2.0, white / 2.0, 0.5]),
            "{name}: {half:?}"
        );
        assert!(is_near(write([0.0; 4]), [0.0; 4]), "{name}");
    }
}

#[test]
fn a_film_is_made_usual_without_losing_what_is_bright() {
    for (name, mut renderer) in cards() {
        let mut hdr = Hdr::new(&mut renderer).unwrap();
        let mut soften = |nits: f64| {
            let level = pq(nits);
            let film = fill([level, level, level, 1.0]);
            let element = hdr.soften(&mut renderer, SIZE, &[film]);
            seen(&mut renderer, element.unwrap())[0]
        };
        // What is dark stays as it is.
        let dark = (50.0_f32 / 203.0).powf(1.0 / 2.2);
        let shown = soften(50.0);
        assert!((shown - dark).abs() < 0.02, "{name}: {shown} for {dark}");
        let levels = [0.0, 100.0, 203.0, 400.0, 1000.0, 4000.0].map(soften);
        assert!(
            levels.is_sorted_by(|one, next| one < next),
            "{name}: {levels:?}"
        );
        assert!(levels[0] < 0.01 && levels[5] > 0.95, "{name}: {levels:?}");
    }
}

#[test]
fn a_display_is_told_what_the_kernel_expects() {
    let told = metadata(Brightness {
        most: Some(800),
        least: 50,
    });
    let number = |at: usize| u16::from_ne_bytes([told[at], told[at + 1]]);
    assert_eq!(told[..6], [0, 0, 0, 0, 2, 0]);
    // As in `struct hdr_metadata_infoframe`: red, white, and how bright it gets.
    assert_eq!((number(6), number(8)), (35_400, 14_600));
    assert_eq!((number(18), number(20)), (15_635, 16_450));
    assert_eq!([22, 24, 26, 28].map(number), [800, 50, 800, 0]);
}

#[test]
fn what_is_behind_is_only_written_when_it_changes() {
    for (name, mut renderer) in cards() {
        let mut hdr = Hdr::new(&mut renderer).unwrap();
        let (white, grey) = (pq(203.0), pq(203.0 * 0.5_f64.powf(2.2)));
        let (one, other) = (fill([1.0; 4]), fill([0.5, 0.5, 0.5, 1.0]));
        for (element, level) in [(&one, white), (&one, white), (&other, grey)] {
            let elements = std::slice::from_ref(element);
            let shown = hdr.behind(&mut renderer, SIZE, elements).unwrap();
            let shown = seen(&mut renderer, shown);
            assert!(
                is_near(shown, [level, level, level, 1.0]),
                "{name}: {shown:?}"
            );
        }
        let mut draw = |element| hdr.behind.draw(&mut renderer, SIZE, &[element]).unwrap();
        assert!(!draw(other));
        assert!(draw(one));
    }
}
