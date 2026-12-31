use super::downsample_box_2x2;
use crate::{AssetError, cooker::{CookCache, CookKey, CookedTexture, CookedTextureFormat, CookedTextureHeader, MipSlice, load_cooked_texture}};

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
    if cache.contains(key) {
        return load_cooked_texture(&cache.path_for(key));
    }

    let format = if srgb {
        CookedTextureFormat::Bc7RgbaSrgb
    } else {
        CookedTextureFormat::Bc7RgbaUnorm
    };
    let (mips, data) = encode_bc7_mip_chain(width, height, rgba, generate_mips);
    let header = CookedTextureHeader {
        width,
        height,
        format,
        mips: mips.clone(),
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook(key, &hdr_bytes, &data)?;

    Ok(CookedTexture {
        width,
        height,
        format,
        mips,
        data,
    })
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
    if cache.contains(key) {
        return load_cooked_texture(&cache.path_for(key));
    }

    let mut cur_w = width.max(4).next_multiple_of(4);
    let mut cur_h = height.max(4).next_multiple_of(4);
    let mut cur_rgba = pad_to_multiple_of_4(width, height, rgba);
    let mut data = Vec::new();
    let mut mips = Vec::new();

    loop {
        let mut rg = Vec::with_capacity((cur_w * cur_h * 2) as usize);
        for px in cur_rgba.as_chunks::<4>().0 {
            rg.push(px[0]);
            rg.push(px[1]);
        }
        let surface = intel_tex_2::RgSurface {
            data: &rg,
            width: cur_w,
            height: cur_h,
            stride: cur_w * 2,
        };
        let block_bytes = intel_tex_2::bc5::compress_blocks(&surface);
        let offset = data.len() as u32;
        let byte_len = block_bytes.len() as u32;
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
        cur_rgba = downsample_box_2x2(cur_w, cur_h, &cur_rgba, next_w, next_h);
        cur_w = next_w;
        cur_h = next_h;
    }

    let header = CookedTextureHeader {
        width: mips[0].width,
        height: mips[0].height,
        format: CookedTextureFormat::Bc5RgUnorm,
        mips: mips.clone(),
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook(key, &hdr_bytes, &data)?;

    Ok(CookedTexture {
        width: header.width,
        height: header.height,
        format: header.format,
        mips,
        data,
    })
}

fn encode_bc7_mip_chain(
    width: u32,
    height: u32,
    rgba: &[u8],
    generate_mips: bool,
) -> (Vec<MipSlice>, Vec<u8>) {
    let mut cur_w = width.max(4).next_multiple_of(4);
    let mut cur_h = height.max(4).next_multiple_of(4);
    let mut cur_rgba = pad_to_multiple_of_4(width, height, rgba);
    let mut data = Vec::new();
    let mut mips = Vec::new();
    let settings = intel_tex_2::bc7::alpha_ultra_fast_settings();

    loop {
        let surface = intel_tex_2::RgbaSurface {
            data: &cur_rgba,
            width: cur_w,
            height: cur_h,
            stride: cur_w * 4,
        };
        let block_bytes = intel_tex_2::bc7::compress_blocks(&settings, &surface);
        let offset = data.len() as u32;
        let byte_len = block_bytes.len() as u32;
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
        cur_rgba = downsample_box_2x2(cur_w, cur_h, &cur_rgba, next_w, next_h);
        cur_w = next_w;
        cur_h = next_h;
    }
    (mips, data)
}

fn pad_to_multiple_of_4(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let tw = width.max(4).next_multiple_of(4);
    let th = height.max(4).next_multiple_of(4);
    if tw == width && th == height && rgba.len() == (width * height * 4) as usize {
        return rgba.to_vec();
    }
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        let sy = y.min(height.saturating_sub(1));
        for x in 0..tw {
            let sx = x.min(width.saturating_sub(1));
            let src = ((sy * width + sx) * 4) as usize;
            let dst = ((y * tw + x) * 4) as usize;
            if src + 4 <= rgba.len() {
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    out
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
