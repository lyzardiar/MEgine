use super::*;

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x03ff) as u32;
    if exp == 0 {
        if frac == 0 {
            return f32::from_bits(sign);
        }
        let mut m = frac;
        let mut e = -14i32;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        let f = (m & 0x03ff) << 13;
        let new_exp = ((e + 127) as u32) << 23;
        f32::from_bits(sign | new_exp | f)
    } else if exp == 31 {
        f32::from_bits(sign | 0x7f80_0000 | (frac << 13))
    } else {
        let new_exp = ((exp - 15 + 127) as u32) << 23;
        f32::from_bits(sign | new_exp | (frac << 13))
    }
}

fn env_mip_offset(target_mip: u32) -> (usize, u32, u32) {
    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    let mut off = 0usize;
    for _ in 0..target_mip {
        off += (lw * lh * 8) as usize;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    (off, lw, lh)
}

fn sample_f16_rgb(blob: &[u8], off: usize, w: u32, x: u32, y: u32) -> [f32; 3] {
    let i = off + ((y * w + x) * 8) as usize;
    [
        f16_bits_to_f32(u16::from_le_bytes([blob[i], blob[i + 1]])),
        f16_bits_to_f32(u16::from_le_bytes([blob[i + 2], blob[i + 3]])),
        f16_bits_to_f32(u16::from_le_bytes([blob[i + 4], blob[i + 5]])),
    ]
}

#[test]
fn alpha_dilation_and_weighted_srgb_mips_preserve_foliage_color() {
    const SIZE: u32 = 8;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..4 {
            let i = ((y * SIZE + x) * 4) as usize;
            rgba[i] = 20;
            rgba[i + 1] = 220;
            rgba[i + 2] = 30;
            rgba[i + 3] = 255;
        }
    }
    let mips = prepare_texture_mips_rgba(SIZE, SIZE, &rgba, SIZE, true, false);
    let adj = ((3 * SIZE + 4) * 4) as usize;
    assert_eq!(mips[adj + 3], 0, "transparent alpha must remain 0");
    assert!(mips[adj + 1] >= 200, "expected dilated green RGB, got {}", mips[adj + 1]);
    assert!(mips[adj] <= 40 && mips[adj + 2] <= 50, "expected green hue, got {:?}", &mips[adj..adj + 3]);

    let mip1_off = (SIZE * SIZE * 4) as usize;
    for y in 0..4u32 {
        for x in 0..4u32 {
            let i = mip1_off + ((y * 4 + x) * 4) as usize;
            assert!(
                mips[i + 1] >= 200,
                "mip 1 texel ({x},{y}) green channel darkened to {}",
                mips[i + 1]
            );
        }
    }
}

#[test]
fn sh9_energy_conservation_uniform_and_upper_hemisphere() {
    const W: u32 = 128;
    const H: u32 = 64;

    let uniform = vec![1.0f32; (W * H * 4) as usize];
    let blob_u = prepare_environment_hdr_f16(W, H, &uniform).expect("uniform HDR pyramid");
    let (off7, w7, h7) = env_mip_offset(7);
    assert_eq!((w7, h7), (16, 8));
    for y in 0..h7 {
        for x in 0..w7 {
            let rgb = sample_f16_rgb(&blob_u, off7, w7, x, y);
            for (c, &v) in rgb.iter().enumerate() {
                assert!(
                    (0.98..=1.02).contains(&v),
                    "uniform mip7 ({x},{y}) ch{c} = {v} out of [0.98, 1.02]"
                );
            }
        }
    }

    let mut hemi = vec![0.0f32; (W * H * 4) as usize];
    for y in 0..H {
        let theta = (y as f32 + 0.5) / H as f32 * std::f32::consts::PI;
        let val = if theta.cos() > 0.0 { 1.0 } else { 0.0 };
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            hemi[i] = val;
            hemi[i + 1] = val;
            hemi[i + 2] = val;
            hemi[i + 3] = 1.0;
        }
    }
    let blob_h = prepare_environment_hdr_f16(W, H, &hemi).expect("hemisphere HDR pyramid");
    let zenith = sample_f16_rgb(&blob_h, off7, w7, 4, 0);
    let eq_top = sample_f16_rgb(&blob_h, off7, w7, 4, 3);
    let eq_bot = sample_f16_rgb(&blob_h, off7, w7, 4, 4);
    let eq_avg = (eq_top[0] + eq_bot[0]) * 0.5;
    let nadir = sample_f16_rgb(&blob_h, off7, w7, 4, h7 - 1);

    assert!((0.94..=1.02).contains(&zenith[0]), "zenith = {}", zenith[0]);
    assert!((0.46..=0.54).contains(&eq_avg), "equator avg = {}", eq_avg);
    assert!(nadir[0] <= 0.04, "nadir = {}", nadir[0]);
}
