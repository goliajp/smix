use image::{DynamicImage, Rgba, RgbaImage};

use super::*;

fn blank_png() -> Vec<u8> {
    let img: RgbaImage = image::ImageBuffer::from_pixel(100, 100, Rgba([0, 0, 0, 255]));
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn circle_pixels_written() {
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(
            Annotation::circle(Position::pixel(50, 50))
                .color(Color::RED)
                .radius(20),
        )
        .compression(Compression::Fast)
        .render()
        .unwrap();
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    // The circle passes through (50+20, 50) = (70, 50). Check that
    // pixel is red-ish (dominant R channel).
    let px = img.get_pixel(70, 50);
    assert!(px[0] > 100, "expected red-dominant, got {px:?}");
}

#[test]
fn arrow_pixels_written() {
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(Annotation::arrow(
            Position::pixel(10, 10),
            Position::pixel(90, 90),
        ))
        .compression(Compression::Fast)
        .render()
        .unwrap();
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    // Midpoint (50, 50) should be blue-dominant.
    let px = img.get_pixel(50, 50);
    assert!(px[2] > 100, "expected blue-dominant midpoint, got {px:?}");
}

#[test]
fn box_pixels_written() {
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(Annotation::box_(Position::pixel(20, 20), 60, 60).color(Color::YELLOW))
        .compression(Compression::Fast)
        .render()
        .unwrap();
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    // Top edge of the box: (25, 20) should be yellow (R + G high).
    let px = img.get_pixel(25, 20);
    assert!(
        px[0] > 100 && px[1] > 100,
        "expected yellow edge, got {px:?}"
    );
}

#[test]
fn line_pixels_written() {
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(Annotation::line(
            Position::pixel(0, 50),
            Position::pixel(99, 50),
        ))
        .compression(Compression::Fast)
        .render()
        .unwrap();
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    // Middle of the line: (50, 50) should be cyan (G + B high).
    let px = img.get_pixel(50, 50);
    assert!(
        px[1] > 100 && px[2] > 100,
        "expected cyan midpoint, got {px:?}"
    );
}

#[test]
fn text_without_explicit_font_uses_bundled_inter() {
    // The bundled Inter font renders text without any .font()
    // call, so MissingFont is unreachable here.
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(
            Annotation::text(Position::pixel(10, 30), "hello")
                .color(Color::WHITE)
                .size(20.0),
        )
        .compression(Compression::Fast)
        .render()
        .expect("bundled font renders ASCII text");
    // Verify some pixel got written (text at (10-30, 20-50)).
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    let mut has_white = false;
    for x in 10..50u32 {
        for y in 20..50u32 {
            let px = img.get_pixel(x, y);
            if px[0] > 128 && px[1] > 128 && px[2] > 128 {
                has_white = true;
            }
        }
    }
    assert!(has_white, "bundled font should render visible pixels");
}

#[test]
fn cjk_char_renders_via_bundled_noto_sc() {
    // U+767B (in the Noto SC subset).
    let png = blank_png();
    let out = Annotator::new(&png)
        .unwrap()
        .add(
            Annotation::text(Position::pixel(10, 30), "登录")
                .color(Color::WHITE)
                .size(20.0),
        )
        .compression(Compression::Fast)
        .render()
        .expect("bundled Noto SC subset renders CJK");
    let img = image::load_from_memory(&out).unwrap().to_rgba8();
    let mut has_white = false;
    for x in 10..80u32 {
        for y in 20..55u32 {
            let px = img.get_pixel(x, y);
            if px[0] > 128 && px[1] > 128 && px[2] > 128 {
                has_white = true;
            }
        }
    }
    assert!(has_white, "bundled Noto SC should render CJK pixels");
}

#[test]
fn compression_presets_all_encode() {
    for preset in [
        Compression::Fast,
        Compression::Balanced,
        Compression::Aggressive,
    ] {
        let png = blank_png();
        let out = Annotator::new(&png)
            .unwrap()
            .add(
                Annotation::circle(Position::pixel(50, 50))
                    .color(Color::RED)
                    .radius(20),
            )
            .compression(preset)
            .render()
            .unwrap();
        assert!(!out.is_empty(), "preset {preset:?} produced empty output");
        // Verify it's valid PNG.
        let _ = image::load_from_memory(&out).unwrap();
    }
}

#[test]
fn normalized_position_resolves() {
    let (x, y) = Position::normalized(0.5, 0.5).resolve(100, 100);
    assert_eq!((x, y), (50, 50));
}

#[test]
fn compression_default_is_balanced() {
    assert_eq!(Compression::default(), Compression::Balanced);
}
