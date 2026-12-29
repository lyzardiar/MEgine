use super::{CookedTexture, CookedTextureFormat, MipSlice, envelope};
use crate::AssetError;
use basisu::{DecodeFlags, SourceFormat, Supercompression, TargetFormat, Transcoder};

pub const KTX2_IDENTIFIER: &[u8; 12] = b"\xABKTX 20\xBB\r\n\x1A\n";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ktx2Target { Bc7, Etc2, Astc4x4, Rgba8 }

/// Transcode one packaged 2D UASTC texture into the device's upload format.
pub fn transcode_ktx2(bytes: &[u8], target: Ktx2Target, max_dimension: u32) -> Result<CookedTexture, AssetError> {
    if !bytes.starts_with(KTX2_IDENTIFIER) { return Err(envelope::corrupt("invalid KTX2 identifier")); }
    let read_u32 = |offset| bytes.get(offset..offset + 4).and_then(|word| word.try_into().ok()).map(u32::from_le_bytes);
    let dfd_offset = read_u32(48).ok_or_else(|| envelope::corrupt("missing KTX2 data format descriptor"))? as usize;
    let transfer = dfd_offset.checked_add(14).and_then(|offset| bytes.get(offset));
    let srgb = match transfer {
        Some(1) => false,
        Some(2) => true,
        _ => return Err(envelope::corrupt("KTX2 texture must use a linear or sRGB transfer function")),
    };
    if read_u32(32) != Some(0) || read_u32(36) != Some(1) || read_u32(44) != Some(0) {
        return Err(envelope::corrupt("expected a single KTX2 2D image without supercompression"));
    }
    let transcoder = Transcoder::new(bytes).map_err(|error| envelope::corrupt(format!("invalid KTX2 texture: {error:?}")))?;
    if transcoder.source_format() != SourceFormat::UastcLdr || transcoder.supercompression() != Supercompression::None || transcoder.is_video() {
        return Err(envelope::corrupt("expected a KTX2 UASTC LDR texture"));
    }
    let (width, height) = transcoder.base_dimensions();
    if width.max(height) > max_dimension {
        return Err(envelope::corrupt(format!("KTX2 texture {width}x{height} exceeds device limit {max_dimension}")));
    }
    let target = if width.is_multiple_of(4) && height.is_multiple_of(4) { target } else { Ktx2Target::Rgba8 };
    use CookedTextureFormat::*;
    let (target, format) = match target {
        Ktx2Target::Bc7 => (TargetFormat::Bc7Rgba, if srgb { Bc7RgbaSrgb } else { Bc7RgbaUnorm }),
        Ktx2Target::Etc2 => (TargetFormat::Etc2Rgba, if srgb { Etc2Rgba8Srgb } else { Etc2Rgba8Unorm }),
        Ktx2Target::Astc4x4 => (TargetFormat::Astc4x4Rgba, if srgb { Astc4x4RgbaSrgb } else { Astc4x4RgbaUnorm }),
        Ktx2Target::Rgba8 => (TargetFormat::Rgba32, if srgb { Rgba8Srgb } else { Rgba8Unorm }),
    };
    let mut mips = Vec::with_capacity(transcoder.level_count() as usize);
    let mut data = Vec::new();
    let mip_error = |error| envelope::corrupt(format!("KTX2 mip transcode: {error:?}"));
    for level in 0..transcoder.level_count() {
        let level_info = transcoder.image_level_info(level).map_err(mip_error)?;
        let byte_len = transcoder.output_size(level, target).map_err(mip_error)?;
        let end = data.len().checked_add(byte_len).filter(|&end| u32::try_from(end).is_ok())
            .ok_or_else(|| envelope::corrupt("KTX2 mip chain exceeds u32 size"))?;
        let offset = data.len();
        data.try_reserve(byte_len).map_err(|error| envelope::corrupt(format!("KTX2 mip allocation: {error}")))?;
        data.resize(end, 0);
        transcoder.transcode_into(level, target, DecodeFlags::NONE, &mut data[offset..]).map_err(mip_error)?;
        mips.push(MipSlice { width: level_info.width, height: level_info.height, offset: offset as u32, byte_len: byte_len as u32 });
    }
    Ok(CookedTexture { width, height, format, mips, data })
}

#[cfg(test)]
mod tests {
    use super::*;
    use CookedTextureFormat::*;

    // Encoded from generated RGBA pixels with upstream basisu 2.50.0.
    const SRGB: &[u8] = include_bytes!("../../../tests/fixtures/ktx2/rgba-8x8.ktx2");
    const LINEAR: &[u8] = include_bytes!("../../../tests/fixtures/ktx2/rgba-3x5.ktx2");

    #[test]
    fn transcodes_srgb_mips_for_all_targets() {
        for (target, format, lengths) in [
            (Ktx2Target::Bc7, Bc7RgbaSrgb, [64, 16, 16, 16]),
            (Ktx2Target::Etc2, Etc2Rgba8Srgb, [64, 16, 16, 16]),
            (Ktx2Target::Astc4x4, Astc4x4RgbaSrgb, [64, 16, 16, 16]),
            (Ktx2Target::Rgba8, Rgba8Srgb, [256, 64, 16, 4]),
        ] {
            let cooked = transcode_ktx2(SRGB, target, 8).unwrap();
            assert_eq!(cooked.format, format);
            assert_eq!((cooked.width, cooked.height, cooked.mips.len()), (8, 8, 4));
            let mut offset = 0;
            for ((mip, dim), len) in cooked.mips.iter().zip([8, 4, 2, 1]).zip(lengths) {
                assert_eq!((mip.width, mip.height, mip.offset, mip.byte_len), (dim, dim, offset, len));
                offset += len;
            }
            assert_eq!(cooked.data.len(), offset as usize);
        }
    }

    #[test]
    fn odd_dimensions_fall_back_to_linear_rgba_with_alpha() {
        let cooked = transcode_ktx2(LINEAR, Ktx2Target::Bc7, 5).unwrap();
        assert_eq!((cooked.width, cooked.height, cooked.format), (3, 5, Rgba8Unorm));
        assert_eq!(cooked.data.len(), 3 * 5 * 4);
        assert!(cooked.data[3] >= 180 && cooked.data[7] <= 100);
        assert!(transcode_ktx2(LINEAR, Ktx2Target::Rgba8, 4).is_err());
        assert!(transcode_ktx2(&LINEAR[..LINEAR.len() - 1], Ktx2Target::Rgba8, 5).is_err());
    }
}
