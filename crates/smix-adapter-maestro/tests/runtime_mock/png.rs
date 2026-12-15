//! The PNGs the flow mock answers screenshots with.

/// A flat grayscale PNG, standing in for a device screenshot.
pub(crate) fn mock_png(shade: u8) -> Vec<u8> {
    mock_png_sized(64, 64, |_, _| shade)
}

/// A grayscale PNG built from a pixel callback — the frame fixtures for
/// quiescence, where what matters is which samples differ between frames.
pub(crate) fn mock_png_sized(
    width: u32,
    height: u32,
    mut pixel: impl FnMut(u32, u32) -> u8,
) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let mut data = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                data.push(pixel(x, y));
            }
        }
        writer.write_image_data(&data).unwrap();
    }
    out
}
