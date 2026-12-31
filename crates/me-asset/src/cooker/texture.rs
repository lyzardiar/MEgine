use super::{ArchivedCookedTextureHeader, CookCache, CookKey, CookedTexture, CookedTextureFormat, CookedTextureHeader, MipSlice, envelope};
use crate::AssetError;
use std::path::Path;

#[cfg(feature = "ktx2")]
mod ktx2;
#[cfg(feature = "ktx2")]
pub use ktx2::{KTX2_IDENTIFIER, Ktx2Target, transcode_ktx2};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod native;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use native::{cook_texture_bc5_normal, cook_texture_bc7};

pub fn load_cooked_texture(path: &Path) -> Result<CookedTexture, AssetError> {
    envelope::read_file(path, decode_cooked_texture_bytes)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn is_cached_texture(path: &Path) -> bool {
    use CookedTextureFormat::{Rgba8Srgb, Rgba8Unorm};

    let Ok(bytes) = envelope::read_header_for_classification(path, 1024) else { return false; };
    let Ok(header) = rkyv::from_bytes::<CookedTextureHeader, rkyv::rancor::Error>(&bytes) else { return false; };
    if header.width == 0 || header.height == 0 || header.mips.is_empty() || header.mips.len() > 32 { return false; }
    // BC7 keeps the logical image size in the header and the padded block extent in each level.
    let rgba = matches!(header.format, Rgba8Srgb | Rgba8Unorm);
    let extent = |size: u32| if rgba { Some(size) } else { size.checked_next_multiple_of(4) };
    let first = &header.mips[0];
    if extent(header.width) != Some(first.width) || extent(header.height) != Some(first.height) { return false; }
    let mut offset = 0u32;
    for mip in &header.mips {
        let size = if rgba { rgba_bytes(mip.width, mip.height) }
            else { mip.width.div_ceil(4).checked_mul(mip.height.div_ceil(4)).and_then(|blocks| blocks.checked_mul(16)) };
        if mip.offset != offset || mip.byte_len == 0 || size != Some(mip.byte_len) { return false; }
        let Some(next) = offset.checked_add(mip.byte_len) else { return false; };
        offset = next;
    }
    rkyv::to_bytes::<rkyv::rancor::Error>(&header).is_ok_and(|encoded| encoded.as_slice() == bytes.as_slice())
}

/// Decode a verified texture directly from VFS bytes. The browser accepts raw RGBA8 frames.
pub fn decode_cooked_texture_bytes(bytes: &[u8]) -> Result<CookedTexture, AssetError> {
    let parts = envelope::decode(bytes)?;
    let aligned = envelope::aligned_header(parts.header);
    let archived = rkyv::access::<ArchivedCookedTextureHeader, rkyv::rancor::Error>(&aligned).map_err(envelope::corrupt)?;
    let header = rkyv::deserialize::<CookedTextureHeader, rkyv::rancor::Error>(archived).map_err(envelope::corrupt)?;
    if parts.raw { validate_raw_mips(&header, parts.payload.len())?; }
    Ok(CookedTexture { width: header.width, height: header.height, format: header.format, mips: header.mips, data: parts.payload.into_owned() })
}

/// Bake uncompressed RGBA8 using the caller's format-specific cache key.
pub fn cook_texture_rgba8(cache: &CookCache, key: CookKey, width: u32, height: u32, rgba: &[u8], srgb: bool, generate_mips: bool) -> Result<CookedTexture, AssetError> {
    if width == 0 || height == 0 || rgba_bytes(width, height).map(|bytes| bytes as usize) != Some(rgba.len()) {
        return Err(envelope::corrupt("RGBA8 input size does not match dimensions"));
    }
    let target = cache.path_for(key);
    if cache.contains(key) { return load_cooked_texture(&target); }
    let format = if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
    let (mut w, mut h) = (width, height);
    let mut mips = vec![MipSlice { width, height, offset: 0, byte_len: rgba.len() as u32 }];
    let mut data = rgba.to_vec();
    while generate_mips && (w > 1 || h > 1) {
        let (next_w, next_h) = ((w / 2).max(1), (h / 2).max(1));
        let offset = u32::try_from(data.len()).map_err(|_| envelope::corrupt("RGBA8 mip chain exceeds u32 size"))?;
        let prev = mips.last().unwrap().offset as usize;
        let mip = downsample_box_2x2(w, h, &data[prev..], next_w, next_h);
        mips.push(MipSlice { width: next_w, height: next_h, offset, byte_len: mip.len() as u32 });
        data.extend_from_slice(&mip);
        (w, h) = (next_w, next_h);
    }
    let header = CookedTextureHeader { width, height, format, mips };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(envelope::corrupt)?;
    cache.write_encoded(key, &envelope::encode_raw(&bytes, &data)?)?;
    Ok(CookedTexture { width, height, format, mips: header.mips, data })
}

fn rgba_bytes(width: u32, height: u32) -> Option<u32> { width.checked_mul(height)?.checked_mul(4) }

fn validate_raw_mips(header: &CookedTextureHeader, data_len: usize) -> Result<(), AssetError> {
    use CookedTextureFormat::{Rgba8Srgb, Rgba8Unorm};
    if !matches!(header.format, Rgba8Srgb | Rgba8Unorm) || header.width == 0 || header.height == 0 || header.mips.is_empty() {
        return Err(envelope::corrupt("invalid raw RGBA8 texture header"));
    }
    let mut end = 0usize;
    let (mut w, mut h) = (header.width, header.height);
    let last = header.mips.len() - 1;
    for (index, mip) in header.mips.iter().enumerate() {
        if (mip.width, mip.height) != (w, h) || rgba_bytes(w, h) != Some(mip.byte_len)
            || mip.offset as usize != end || ((w, h) == (1, 1) && index != last)
        {
            return Err(envelope::corrupt("invalid raw RGBA8 mip layout"));
        }
        end = end.checked_add(mip.byte_len as usize).ok_or_else(|| envelope::corrupt("mip extent overflow"))?;
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    if end != data_len { return Err(envelope::corrupt("RGBA8 mip payload byte count mismatch")); }
    Ok(())
}

fn downsample_box_2x2(sw: u32, sh: u32, src: &[u8], dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (sy0 + 1).min(sh - 1);
        for x in 0..dw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (sx0 + 1).min(sw - 1);
            let mut acc = [0u32; 4];
            for (px, py) in [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                let idx = ((py * sw + px) * 4) as usize;
                for c in 0..4 {
                    acc[c] += src[idx + c] as u32;
                }
            }
            let dst = ((y * dw + x) * 4) as usize;
            for c in 0..4 {
                out[dst + c] = (acc[c] >> 2) as u8;
            }
        }
    }
    out
}
