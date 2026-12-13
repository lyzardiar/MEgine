//! Source format detection shared by Sprite import, texture cooking and editor tools.
use image::{
    DynamicImage, ImageError, ImageFormat, ImageReader, ImageResult, error::DecodingError,
};
use std::{
    io::{Cursor, Read, Seek},
    path::Path,
};

// Match the Project preview limits, including the eventual RGBA8 conversion.
const MAX_EDGE: u32 = 16_384;
const MAX_RGBA_BYTES: u64 = 128 << 20;
const HEADER_LEN: usize = 18;

/// Decode a source image by signature, using the path only for signatureless TGA.
pub fn decode_source_image(path: &Path, bytes: &[u8]) -> ImageResult<DynamicImage> {
    reader(path, bytes)?.decode()
}

/// Probe dimensions under the same format and TGA size checks, without allocating pixels.
pub fn source_image_dimensions(path: &Path, bytes: &[u8]) -> ImageResult<(u32, u32)> {
    reader(path, bytes)?.into_dimensions()
}

// Keep the index's file probe streaming, even for very large sprites.
pub(crate) fn file_dimensions(path: &Path) -> ImageResult<(u32, u32)> {
    let input = ImageReader::open(path)?.with_guessed_format()?;
    if input.format() != Some(ImageFormat::Tga) {
        return input.into_dimensions();
    }
    let mut file = input.into_inner();
    let mut header = [0; HEADER_LEN];
    file.read_exact(&mut header)?;
    tga_layout(&header, file.get_ref().metadata()?.len())?;
    file.rewind()?;
    ImageReader::with_format(file, ImageFormat::Tga).into_dimensions()
}

// The cache key deliberately omits the filename. Call this before a cache hit
// can authorize previously decoded TGA bytes under an unrelated extension.
pub(crate) fn reader<'a>(
    path: &Path,
    bytes: &'a [u8],
) -> ImageResult<ImageReader<Cursor<&'a [u8]>>> {
    match image::guess_format(bytes) {
        Ok(format) => return Ok(ImageReader::with_format(Cursor::new(bytes), format)),
        Err(error)
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tga")) =>
        {
            return Err(error);
        }
        Err(_) => {}
    }

    let (start, pixels, stride) = tga_layout(bytes, bytes.len() as u64)?;
    if bytes[2] >= 9 {
        check_rle(&bytes[start..], pixels, stride)?;
    }
    let mut input = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Tga);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_RGBA_BYTES);
    input.limits(limits);
    Ok(input)
}

fn invalid(reason: &'static str) -> ImageError {
    ImageError::Decoding(DecodingError::new(ImageFormat::Tga.into(), reason))
}

// The decoder accepts unknown image types as grayscale. Check the type, map,
// reserved descriptor bits and available input before allocating the destination.
fn tga_layout(header: &[u8], len: u64) -> ImageResult<(usize, usize, usize)> {
    if header.len() < HEADER_LEN {
        return Err(invalid("truncated TGA header"));
    }
    let word = |i: usize| u32::from(u16::from_le_bytes([header[i], header[i + 1]]));
    let (w, h) = (word(12), word(14));
    let pixels = u64::from(w) * u64::from(h);
    if pixels == 0 || w > MAX_EDGE || h > MAX_EDGE || pixels * 4 > MAX_RGBA_BYTES {
        return Err(invalid("invalid or oversized TGA dimensions"));
    }
    let depth = header[16];
    let valid = match header[2] {
        1 | 9 => header[1] == 1 && matches!(depth, 8 | 16),
        2 | 10 => matches!(depth, 15 | 16 | 24 | 32),
        3 | 11 => matches!(depth, 8 | 16),
        _ => false,
    };
    if !valid || header[17] & 0xc0 != 0 {
        return Err(invalid("unsupported TGA image type or pixel layout"));
    }
    let map_bytes = match header[1] {
        0 => 0,
        1 if word(5) != 0 && matches!(header[7], 15 | 16 | 24 | 32) => {
            u64::from(word(5)) * u64::from(header[7].div_ceil(8))
        }
        _ => return Err(invalid("invalid TGA color map")),
    };
    let start = HEADER_LEN as u64 + u64::from(header[0]) + map_bytes;
    let stride = u64::from(depth.div_ceil(8));
    let minimum = if header[2] >= 9 {
        pixels.div_ceil(128) * (1 + stride)
    } else {
        pixels * stride
    };
    if start + minimum > len {
        return Err(invalid("truncated TGA pixel data"));
    }
    Ok((start as usize, pixels as usize, stride as usize))
}

// The decoder clamps overlong packets. Reject them and short packets before
// allocation, allowing a TGA footer and optional extension data after the pixels.
fn check_rle(mut data: &[u8], mut remaining: usize, stride: usize) -> ImageResult<()> {
    while remaining > 0 {
        let (&packet, rest) = data
            .split_first()
            .ok_or_else(|| invalid("missing TGA packet"))?;
        let count = usize::from(packet & 0x7f) + 1;
        remaining = remaining
            .checked_sub(count)
            .ok_or_else(|| invalid("overlong TGA packet"))?;
        let stored = if packet & 0x80 != 0 { 1 } else { count };
        data = rest
            .get(stored * stride..)
            .ok_or_else(|| invalid("truncated TGA packet"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    #[test]
    fn tga_preserves_alpha_and_normalizes_bottom_right_origin() {
        // Bottom right, bottom left, top right, top left in BGRA order.
        let bytes = [
            0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 0x18, 30, 20, 10, 0, 60, 50, 40,
            128, 90, 80, 70, 255, 120, 110, 100, 42,
        ];
        let path = Path::new("hero.TgA");
        assert_eq!(source_image_dimensions(path, &bytes).unwrap(), (2, 2));
        let image = decode_source_image(path, &bytes).unwrap().into_rgba8();
        assert_eq!(
            image.into_raw(),
            [
                100, 110, 120, 42, 70, 80, 90, 255, 40, 50, 60, 128, 10, 20, 30, 0
            ]
        );
        for name in ["hero.png", "hero", "hero.tga.bin", "hero.targa"] {
            assert!(source_image_dimensions(Path::new(name), &bytes).is_err());
            assert!(decode_source_image(Path::new(name), &bytes).is_err());
        }
    }

    #[test]
    fn png_signature_wins_over_tga_extension() {
        let path = Path::new("legacy.tga");
        let mut bytes = Vec::new();
        let pixel = [2, 31, 80, 254];
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&pixel, 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        assert_eq!(source_image_dimensions(path, &bytes).unwrap(), (1, 1));
        assert_eq!(
            decode_source_image(path, &bytes)
                .unwrap()
                .into_rgba8()
                .into_raw(),
            pixel
        );
        assert_eq!(
            crate::decode_sprite_texture(&bytes, true).unwrap().data,
            pixel
        );
    }

    #[test]
    fn tga_rejects_bad_headers_and_packets_before_decode() {
        let path = Path::new("bad.tga");
        let bytes = [
            0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 24, 0x20, 0x81, 4, 5, 6,
        ];
        assert_eq!(
            decode_source_image(path, &bytes)
                .unwrap()
                .into_rgba8()
                .into_raw(),
            [6, 5, 4, 255, 6, 5, 4, 255]
        );
        let reject = |input: &[u8]| {
            assert!(source_image_dimensions(path, input).is_err());
            assert!(decode_source_image(path, input).is_err());
        };
        for n in 0..bytes.len() {
            reject(&bytes[..n]);
        }
        for (offset, bad) in [
            (0, 255),
            (1, 2),
            (2, 0),
            (12, 0),
            (16, 0),
            (17, 0x80),
            (18, 0x82),
            (18, 1),
        ] {
            let mut broken = bytes;
            broken[offset] = bad;
            reject(&broken);
        }
        for (w, h) in [(16_385u16, 1u16), (8192, 4097), (u16::MAX, u16::MAX)] {
            let mut broken = bytes;
            broken[12..14].copy_from_slice(&w.to_le_bytes());
            broken[14..16].copy_from_slice(&h.to_le_bytes());
            assert!(
                source_image_dimensions(path, &broken)
                    .unwrap_err()
                    .to_string()
                    .contains("oversized")
            );
            reject(&broken);
        }
    }
}
