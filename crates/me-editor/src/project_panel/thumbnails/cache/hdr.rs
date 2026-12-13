//! Radiance RGBE previews retain linear scene values until after downsampling.
use super::MAX_ENCODED_INPUT;
use image::{DynamicImage, ImageDecoder, Rgb32FImage, Rgba, RgbaImage, codecs::hdr::HdrDecoder};
use std::{
    fs::File,
    io::{BufRead, BufReader, Chain, Cursor, Read},
    path::Path,
};

const MAX_HEADER_BYTES: u64 = 64 * 1024;
const MAX_SOURCE_EDGE: u32 = 16_384;
const MAX_RGB_BYTES: u64 = 128 * 1024 * 1024;

pub(in super::super) fn supports(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("hdr"))
}

pub(super) fn open(path: &Path, edge: u32, cancelled: impl Fn() -> bool) -> Option<RgbaImage> {
    if cancelled() {
        return None;
    }
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || !super::disk::eligible_size(metadata.len()) {
        return None;
    }
    decode(
        BufReader::new(file.take(MAX_ENCODED_INPUT)),
        edge,
        cancelled,
    )
}

pub(super) fn dimensions(input: impl BufRead) -> Option<(u32, u32)> {
    Some(bounded_decoder(input)?.dimensions())
}

// The codec consumes its header before it exposes dimensions or accepts limits.
// Read only the header through a byte cap, then replay it into the decoder along
// with the original pixel stream. Keep the large allocation behind both checks.
fn bounded_decoder<R: BufRead>(mut input: R) -> Option<HdrDecoder<Chain<Cursor<Vec<u8>>, R>>> {
    let mut header = Vec::new();
    let mut capped = (&mut input).take(MAX_HEADER_BYTES);
    capped.read_until(b'\n', &mut header).ok()?;
    if header.as_slice() != b"#?RADIANCE\n" {
        return None;
    }
    loop {
        let start = header.len();
        capped.read_until(b'\n', &mut header).ok()?;
        let line = &header[start..];
        if line.last() != Some(&b'\n') {
            return None;
        }
        if line == b"\n" {
            break;
        }
    }
    let count = capped.read_until(b'\n', &mut header).ok()?;
    if count < 2 || header.last() != Some(&b'\n') {
        return None;
    }

    let decoder = HdrDecoder::new(Cursor::new(header).chain(input)).ok()?;
    let (width, height) = decoder.dimensions();
    if width.min(height) == 0
        || width.max(height) > MAX_SOURCE_EDGE
        || decoder.total_bytes() > MAX_RGB_BYTES
    {
        return None;
    }
    Some(decoder)
}

pub(super) fn decode(
    input: impl BufRead,
    edge: u32,
    cancelled: impl Fn() -> bool,
) -> Option<RgbaImage> {
    if edge == 0 || edge > super::super::DETAIL_EDGE || cancelled() {
        return None;
    }
    let decoder = bounded_decoder(input)?;
    if cancelled() {
        return None;
    }
    let DynamicImage::ImageRgb32F(rgb) = DynamicImage::from_decoder(decoder).ok()? else {
        return None;
    };
    rasterize(&rgb, edge, cancelled)
}

fn rasterize(rgb: &Rgb32FImage, edge: u32, cancelled: impl Fn() -> bool) -> Option<RgbaImage> {
    let (width, height) = rgb.dimensions();
    let largest = width.max(height);
    let scale = |n: u32| ((n * edge + largest / 2) / largest).max(1);
    let (out_width, out_height) = if largest > edge {
        (scale(width), scale(height))
    } else {
        (width, height)
    };
    let boundary = |i: u32, extent: u32, count: u32| (i * extent).div_ceil(count);
    let mut out = RgbaImage::new(out_width, out_height);
    let stride = width as usize * 3;
    let source = rgb.as_raw();
    for (y, row) in out.rows_mut().enumerate() {
        if cancelled() {
            return None;
        }
        let top = boundary(y as u32, height, out_height);
        let bottom = boundary(y as u32 + 1, height, out_height);
        let mut left = 0;
        for (x, pixel) in row.enumerate() {
            let right = boundary(x as u32 + 1, width, out_width);
            let mut sum = [0.0_f64; 3];
            for source_y in top..bottom {
                let start = source_y as usize * stride + left as usize * 3;
                let end = source_y as usize * stride + right as usize * 3;
                for &[r, g, b] in source[start..end].as_chunks::<3>().0 {
                    sum[0] += f64::from(r);
                    sum[1] += f64::from(g);
                    sum[2] += f64::from(b);
                }
            }
            let count = f64::from((right - left) * (bottom - top));
            *pixel = display_pixel(sum.map(|channel| channel / count));
            left = right;
        }
    }
    Some(out)
}

fn display_pixel(rgb: [f64; 3]) -> Rgba<u8> {
    // RGBE stores finite nonnegative values. Guard the display conversion as well.
    let [r, g, b] = rgb.map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
    // Apply a shared Reinhard scale using the brightest channel to preserve hue
    // and roll off highlights before applying the display transfer function.
    let scale = 1.0 / (1.0 + r.max(g).max(b));
    let encode = |c: f64| {
        let linear = c * scale;
        let srgb = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (srgb * 255.0).round() as u8
    };
    Rgba([encode(r), encode(g), encode(b), 255])
}

#[cfg(test)]
mod tests;
