use super::downsample_box_2x2;
use crate::{AssetError, cooker::{CookCache, CookKey, CookedTexture, CookedTextureFormat, CookedTextureHeader, MipSlice, load_cooked_texture}};
use std::borrow::Cow;

// intel_tex_2 bundles a C++ ASTC object but does not link its exception runtime.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg_attr(target_os = "linux", link(name = "stdc++"))]
#[cfg_attr(target_os = "macos", link(name = "c++"))]
unsafe extern "C" {}

/// Cook raw RGBA8 image into BC7 (ultra-fast ISPC SIMD profile) with full mipmap chain.
pub fn cook_texture_bc7(
    cache: &CookCache,
    key: CookKey,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
    generate_mips: bool,
) -> Result<CookedTexture, AssetError> {
    let target = cache.path_for(key);
    if target.is_file() {
        return load_cooked_texture(&target);
    }

    let format = if srgb {
        CookedTextureFormat::Bc7RgbaSrgb
    } else {
        CookedTextureFormat::Bc7RgbaUnorm
    };
    let settings = intel_tex_2::bc7::alpha_ultra_fast_settings();
    let (mips, data) = encode_bc_mip_chain(width, height, rgba, generate_mips, |cur_rgba, w, h| {
        let surface = intel_tex_2::RgbaSurface {
            data: cur_rgba,
            width: w,
            height: h,
            stride: w * 4,
        };
        intel_tex_2::bc7::compress_blocks(&settings, &surface)
    })?;
    write_and_return_bc_texture(cache, &target, width, height, format, mips, data)
}

/// Cook tangent-space normal map RGBA8 into BC5 (RG two-channel high-precision normal compression).
pub fn cook_texture_bc5_normal(
    cache: &CookCache,
    key: CookKey,
    width: u32,
    height: u32,
    rgba: &[u8],
    generate_mips: bool,
) -> Result<CookedTexture, AssetError> {
    let target = cache.path_for(key);
    if target.is_file() {
        return load_cooked_texture(&target);
    }

    let (mips, data) = encode_bc_mip_chain(width, height, rgba, generate_mips, |cur_rgba, w, h| {
        let rg_len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|px| px.checked_mul(2))
            .expect("padded texture dimensions fit in usize");
        let mut rg = Vec::with_capacity(rg_len);
        for px in cur_rgba.as_chunks::<4>().0 {
            rg.push(px[0]);
            rg.push(px[1]);
        }
        let surface = intel_tex_2::RgSurface {
            data: &rg,
            width: w,
            height: h,
            stride: w * 2,
        };
        intel_tex_2::bc5::compress_blocks(&surface)
    })?;
    write_and_return_bc_texture(cache, &target, mips[0].width, mips[0].height, CookedTextureFormat::Bc5RgUnorm, mips, data)
}

fn write_and_return_bc_texture(
    cache: &CookCache,
    target: &std::path::Path,
    width: u32,
    height: u32,
    format: CookedTextureFormat,
    mips: Vec<MipSlice>,
    data: Vec<u8>,
) -> Result<CookedTexture, AssetError> {
    let header = CookedTextureHeader {
        width,
        height,
        format,
        mips: mips.clone(),
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook_at(target, &hdr_bytes, &data)?;
    Ok(CookedTexture { width, height, format, mips, data })
}

fn encode_bc_mip_chain(
    width: u32,
    height: u32,
    rgba: &[u8],
    generate_mips: bool,
    compress: impl Fn(&[u8], u32, u32) -> Vec<u8>,
) -> Result<(Vec<MipSlice>, Vec<u8>), AssetError> {
    let mut cur_w = width.max(4).next_multiple_of(4);
    let mut cur_h = height.max(4).next_multiple_of(4);
    let mut cur_rgba = pad_to_multiple_of_4(width, height, rgba)?;
    let mut data = Vec::new();
    let mut mips = Vec::new();

    loop {
        let block_bytes = compress(&cur_rgba, cur_w, cur_h);
        let offset = u32::try_from(data.len()).map_err(|_| AssetError::CorruptCooked("texture mip offset exceeds u32".into()))?;
        let byte_len = u32::try_from(block_bytes.len()).map_err(|_| AssetError::CorruptCooked("texture mip size exceeds u32".into()))?;
        data.extend_from_slice(&block_bytes);
        mips.push(MipSlice {
            width: cur_w,
            height: cur_h,
            offset,
            byte_len,
        });
        if !generate_mips || (cur_w <= 4 && cur_h <= 4) {
            break;
        }
        let next_w = (cur_w / 2).max(4).next_multiple_of(4);
        let next_h = (cur_h / 2).max(4).next_multiple_of(4);
        cur_rgba = Cow::Owned(downsample_box_2x2(cur_w, cur_h, &cur_rgba, next_w, next_h));
        cur_w = next_w;
        cur_h = next_h;
    }
    Ok((mips, data))
}

fn checked_rgba_len(width: u32, height: u32) -> Result<usize, AssetError> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| AssetError::CorruptCooked(format!("texture dimensions overflow buffer size: {width}x{height}")))
}

fn pad_to_multiple_of_4<'a>(width: u32, height: u32, rgba: &'a [u8]) -> Result<Cow<'a, [u8]>, AssetError> {
    let tw = width.max(4).next_multiple_of(4);
    let th = height.max(4).next_multiple_of(4);
    let src_len = checked_rgba_len(width, height)?;
    if tw == width && th == height && rgba.len() == src_len {
        return Ok(Cow::Borrowed(rgba));
    }
    let dst_len = checked_rgba_len(tw, th)?;
    let mut out = vec![0u8; dst_len];
    let w_usize = width as usize;
    let tw_usize = tw as usize;
    for y in 0..th {
        let sy = y.min(height.saturating_sub(1)) as usize;
        for x in 0..tw {
            let sx = x.min(width.saturating_sub(1)) as usize;
            let src = (sy * w_usize + sx) * 4;
            let dst = (y as usize * tw_usize + x as usize) * 4;
            if src + 4 <= rgba.len() {
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc7_cook_and_warm_rkyv_mmap_roundtrip() {
        let tmp = std::env::temp_dir().join("me_asset_bc7_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let cache = CookCache::new(&tmp, 64 * 1024 * 1024).unwrap();

        let rgba = vec![180u8; 64 * 64 * 4];
        let key = CookKey::compute(&rgba, &[], b"bc7_srgb_mips");
        let cooked = cook_texture_bc7(&cache, key, 64, 64, &rgba, true, true).unwrap();
        assert_eq!(cooked.format, CookedTextureFormat::Bc7RgbaSrgb);
        assert_eq!(cooked.mips.len(), 5); // 64 -> 32 -> 16 -> 8 -> 4

        let warm = load_cooked_texture(&cache.path_for(key)).unwrap();
        assert_eq!(warm.data, cooked.data);
        assert_eq!(warm.mips.len(), cooked.mips.len());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
