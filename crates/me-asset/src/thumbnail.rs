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
