//! Small previews of straight-alpha sprites, sampled inside a single source rectangle.

use image::{Rgba, RgbaImage};

/// Downsample RGBA8 without allowing the hidden color of transparent texels to leak
/// into an edge. Input and output use straight alpha in the source color space.
/// Each source pixel contributes once. Only the output image is allocated.
pub fn rgba8(
    source: &RgbaImage,
    [x, y, width, height]: [u32; 4],
    max_edge: u32,
) -> Option<RgbaImage> {
    if max_edge == 0
        || width == 0
        || height == 0
        || x.checked_add(width)? > source.width()
        || y.checked_add(height)? > source.height()
    {
        return None;
    }
    let largest = width.max(height);
    if largest <= max_edge {
        return Some(image::imageops::crop_imm(source, x, y, width, height).to_image());
    }
    let scale = |n: u32| {
        ((u64::from(n) * u64::from(max_edge) + u64::from(largest / 2)) / u64::from(largest)).max(1)
            as u32
    };
    let (w, h) = (scale(width), scale(height));
    let boundary = |i: u32, extent: u32, count: u32| {
        (u64::from(i) * u64::from(extent)).div_ceil(u64::from(count)) as u32
    };
    let stride = source.width() as usize * 4;
    let bytes = source.as_raw();
    let mut out = RgbaImage::new(w, h);
    for (oy, row) in out.rows_mut().enumerate() {
        let top = y + boundary(oy as u32, height, h);
        let bottom = y + boundary(oy as u32 + 1, height, h);
        let mut left = x;
        for (ox, pixel) in row.enumerate() {
            let right = x + boundary(ox as u32 + 1, width, w);
            let count = u64::from(right - left) * u64::from(bottom - top);
            let mut alpha = 0u64;
            let (mut r, mut g, mut b) = (0u64, 0u64, 0u64);
            for sy in top..bottom {
                let base = sy as usize * stride;
                let span = &bytes[base + left as usize * 4..base + right as usize * 4];
                for texel in span.chunks_exact(4) {
                    let a = u64::from(texel[3]);
                    r += u64::from(texel[0]) * a;
                    g += u64::from(texel[1]) * a;
                    b += u64::from(texel[2]) * a;
                    alpha += a;
                }
            }
            let coverage = ((alpha + count / 2) / count) as u8;
            if coverage != 0 {
                let straight = |c| ((c + alpha / 2) / alpha) as u8;
                *pixel = Rgba([straight(r), straight(g), straight(b), coverage]);
            }
            left = right;
        }
    }
    Some(out)
}

/// Copy a preview with a straight-alpha frame tint, without modifying shared
/// decoded pixels. Keep the inner loop with the other optimized image kernels.
pub fn tinted_rgba8(source: &RgbaImage, tint: [u8; 4]) -> RgbaImage {
    let mut output = source.clone();
    if tint != [255; 4] {
        for pixel in output.pixels_mut() {
            for (value, factor) in pixel.0.iter_mut().zip(tint) {
                *value = ((u16::from(*value) * u16::from(factor) + 127) / 255) as u8;
            }
        }
    }
    output
}

/// Fast path for a full opaque RGB8 Project tile. Return None outside the
/// bounded downsample case so callers can keep their normal resize policy.
/// Preserve the sample windows and rounding of image 0.25's thumbnail filter:
/// existing disk cache entries must match the newly decoded pixels exactly.
pub fn rgb8_downsample(source: &image::RgbImage, edge: u32) -> Option<RgbaImage> {
    const MAX_EDGE: usize = 160;
    let (width, height) = source.dimensions();
    let major = width.max(height);
    if edge == 0 || edge > MAX_EDGE as u32 || width.min(height) == 0 || major <= edge || major > 16_384 {
        return None;
    }

    let scale = f64::from(edge) / f64::from(major);
    let scaled = |size| ((f64::from(size) * scale).round() as u32).max(1);
    let (w, h) = (scaled(width), scaled(height));
    // The end is start + step, not (index + 1) * step. A floating-point
    // boundary near an integer can otherwise change a whole source column.
    let window = |index: usize, extent: u32, output: u32| {
        let step = extent as f32 / output as f32;
        let start = index as f32 * step;
        let first = (start.ceil() as u32).min(extent - 1);
        let end = ((start + step).ceil() as u32).min(extent);
        (first as usize, end as usize)
    };
    let mut columns = [(0, 0); MAX_EDGE];
    let columns = &mut columns[..w as usize];
    for (x, span) in columns.iter_mut().enumerate() {
        *span = window(x, width, w);
    }

    let input = source.as_raw().as_chunks::<3>().0;
    let mut out = RgbaImage::new(w, h);
    out.set_color_space(source.color_space()).ok()?;
    for (y, row) in out.rows_mut().enumerate() {
        let (top, bottom) = window(y, height, h);
        for (pixel, &(left, right)) in row.zip(columns.iter()) {
            let count = ((right - left) * (bottom - top)) as u32;
            if count == 0 || count > u32::MAX / 256 {
                return None;
            }
            // The count bound includes rounding headroom. Sum packed source
            // rows directly, without per-sample image lookups or an RGB output.
            let (mut r, mut g, mut b) = (count / 2, count / 2, count / 2);
            for sy in top..bottom {
                let base = sy * width as usize;
                for &[red, green, blue] in &input[base + left..base + right] {
                    r = r.wrapping_add(u32::from(red));
                    g = g.wrapping_add(u32::from(green));
                    b = b.wrapping_add(u32::from(blue));
                }
            }
            *pixel = Rgba([(r / count) as u8, (g / count) as u8, (b / count) as u8, 255]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgb, RgbImage};

    #[test]
    fn tinted_rgba8_preserves_source_and_rounds_all_channel_pairs() {
        let input = RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8; 4]));
        for f in 0..=u8::MAX {
            let output = tinted_rgba8(&input, [255, 0, f, 255 - f]);
            for (x, px) in output.pixels().enumerate() {
                let expected = |c| (x as f64 * f64::from(c) / 255.0).round() as u8;
                assert_eq!(px.0, [x as u8, 0, expected(f), expected(255 - f)]);
            }
        }
        assert_eq!(input, tinted_rgba8(&input, [255; 4]));
    }

    #[test]
    fn rgb8_downsample_matches_image_thumbnail_exactly() {
        for (width, height, edge) in [
            (1024, 1024, 160), (641, 321, 160), (161, 163, 160), (200, 100, 81),
            (163, 577, 80), (29, 997, 40), (1, 8192, 160), (16_384, 1, 48), (257, 255, 1),
        ] {
            let source = DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
                Rgb([(x * 151 + y * 91) as u8, (y ^ x) as u8, 255])
            }));
            let expected = source.thumbnail(edge, edge).into_rgba8();
            let actual = rgb8_downsample(source.as_rgb8().unwrap(), edge).unwrap();
            assert_eq!(actual.dimensions(), expected.dimensions());
            assert!(actual.as_raw() == expected.as_raw(), "{width}x{height}, edge {edge}");
        }
        let tiny = RgbImage::new(8, 16);
        assert!(rgb8_downsample(&tiny, 0).is_none());
        assert!(rgb8_downsample(&tiny, 16).is_none());
        assert!(rgb8_downsample(&RgbImage::new(1024, 1), 512).is_none());
        assert!(rgb8_downsample(&RgbImage::new(0, 1024), 160).is_none());
    }

    #[test]
    #[ignore = "explicit CPU comparison on the local Sun Temple JPEG textures"]
    fn rgb8_downsample_sun_temple_comparison() {
        use std::time::{Duration, Instant};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/orca-suntemple/Textures");
        let mut files = std::fs::read_dir(root).unwrap().map(|entry| entry.unwrap().path())
            .filter(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jpg")))
            .collect::<Vec<_>>();
        files.sort();
        let mut count = 0;
        let mut pixels = 0_u64;
        let (mut original, mut direct) = (Duration::ZERO, Duration::ZERO);
        for path in files {
            // Decode once outside the timing. Alternate order to share any
            // benefit from hot input pages. Keep only one source in memory.
            let image = image::open(&path).unwrap();
            let Some(rgb) = image.as_rgb8() else { continue };
            if rgb.width().max(rgb.height()) <= 160 { continue; }
            let reference = || {
                let start = Instant::now();
                let out = image.thumbnail(160, 160).into_rgba8();
                (out, start.elapsed())
            };
            let candidate = || {
                let start = Instant::now();
                let out = rgb8_downsample(rgb, 160).unwrap();
                (out, start.elapsed())
            };
            let ((expected, before), (actual, after)) = if count % 2 == 0 {
                (reference(), candidate())
            } else {
                let second = candidate();
                (reference(), second)
            };
            assert_eq!(expected.dimensions(), actual.dimensions());
            assert!(expected.as_raw() == actual.as_raw(), "{path:?}");
            original += before;
            direct += after;
            count += 1;
            pixels += u64::from(rgb.width()) * u64::from(rgb.height());
        }
        assert!(count > 0, "expected large RGB8 textures");
        eprintln!("Sun Temple RGB8 identical={count} pixels={pixels} image={original:?} direct={direct:?}");
    }
}
