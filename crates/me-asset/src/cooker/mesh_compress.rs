//! Compact `MEQM01` quantized mesh payload encoding and decoding (pure Rust, zero zstd/ECS).

use super::{CookedMesh, CookedVertex, envelope};
use crate::{AssetError, meta::MeshCompression};

pub(super) const QUANTIZED_MESH_MAGIC: &[u8; 6] = b"MEQM01";
const HEADER_LEN: usize = 56;
const FLAG_INDICES_U16: u8 = 0x01;
const LEVEL_LOW: u8 = 1;
const LEVEL_MEDIUM: u8 = 2;
const LEVEL_HIGH: u8 = 3;
const MAX_U16_VERTICES: u32 = u16::MAX as u32;

const LOW_VERTEX_STRIDE: usize = 18; // [u16;3] pos + [i16;2] nrm + [i16;2] tan + [u16;2] uv
const MEDIUM_VERTEX_STRIDE: usize = 14; // [u16;3] pos + [i8;2] nrm + [i8;2] tan + [u16;2] uv
const HIGH_VERTEX_STRIDE: usize = 12; // u32 11-11-10 pos + [i8;2] nrm + [i8;2] tan + [u16;2] uv

const FALLBACK_NORMAL: [f32; 3] = [0.0, 1.0, 0.0];
const FALLBACK_TANGENT: [f32; 3] = [1.0, 0.0, 0.0];

#[cfg(test)]
mod tests;

pub(super) fn is_quantized_header(header: &[u8]) -> bool {
    header.starts_with(QUANTIZED_MESH_MAGIC)
}

pub(super) fn encode_quantized_parts(
    mesh: &CookedMesh,
    level: MeshCompression,
) -> Result<(Vec<u8>, Vec<u8>), AssetError> {
    let level_code = match level {
        MeshCompression::Off => return Err(envelope::corrupt("MEQM01 requires a compressed tier")),
        MeshCompression::Low => LEVEL_LOW,
        MeshCompression::Medium => LEVEL_MEDIUM,
        MeshCompression::High => LEVEL_HIGH,
    };
    let vertex_count = u32::try_from(mesh.vertices.len())
        .map_err(|_| envelope::corrupt("too many mesh vertices"))?;
    let index_count = u32::try_from(mesh.indices.len())
        .map_err(|_| envelope::corrupt("too many mesh indices"))?;

    let (aabb_min, aabb_max) = sanitize_bounds(mesh);
    let sphere_center = sanitize_vec3(mesh.sphere_center);
    let sphere_radius = if mesh.sphere_radius.is_finite() && mesh.sphere_radius >= 0.0 {
        mesh.sphere_radius
    } else {
        0.0
    };
    let indices_u16 = vertex_count <= MAX_U16_VERTICES;
    let flags = if indices_u16 { FLAG_INDICES_U16 } else { 0 };

    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(QUANTIZED_MESH_MAGIC);
    header.extend_from_slice(&[level_code, flags]);
    header.extend_from_slice(&vertex_count.to_le_bytes());
    header.extend_from_slice(&index_count.to_le_bytes());
    for axis in aabb_min.into_iter().chain(aabb_max).chain(sphere_center).chain([sphere_radius]) {
        header.extend_from_slice(&axis.to_le_bytes());
    }

    let stride = vertex_stride(level_code);
    let sign_bytes = mesh.vertices.len().div_ceil(8);
    let index_bytes = mesh.indices.len() * if indices_u16 { 2 } else { 4 };
    let payload_len = mesh.vertices.len() * stride + sign_bytes + index_bytes;
    let mut payload = Vec::with_capacity(payload_len);
    let mut signs = vec![0u8; sign_bytes];

    for (i, v) in mesh.vertices.iter().enumerate() {
        if v.tangent[3] < 0.0 {
            signs[i >> 3] |= 1u8 << (i & 7);
        }
        let nrm = encode_oct(normalize_or(v.normal, FALLBACK_NORMAL));
        let tan = encode_oct(normalize_or([v.tangent[0], v.tangent[1], v.tangent[2]], FALLBACK_TANGENT));
        let uv0 = f32_to_f16(v.uv[0]);
        let uv1 = f32_to_f16(v.uv[1]);

        match level_code {
            LEVEL_LOW => {
                for axis in 0..3 { payload.extend_from_slice(&quantize_u16(v.position[axis], aabb_min[axis], aabb_max[axis]).to_le_bytes()); }
                for c in nrm.into_iter().chain(tan) { payload.extend_from_slice(&quantize_i16(c).to_le_bytes()); }
            }
            LEVEL_MEDIUM => {
                for axis in 0..3 { payload.extend_from_slice(&quantize_u16(v.position[axis], aabb_min[axis], aabb_max[axis]).to_le_bytes()); }
                for c in nrm.into_iter().chain(tan) { payload.push(quantize_i8(c) as u8); }
            }
            LEVEL_HIGH => {
                payload.extend_from_slice(&pack_pos_11_11_10(v.position, aabb_min, aabb_max).to_le_bytes());
                for c in nrm.into_iter().chain(tan) { payload.push(quantize_i8(c) as u8); }
            }
            _ => unreachable!(),
        }
        payload.extend_from_slice(&uv0.to_le_bytes());
        payload.extend_from_slice(&uv1.to_le_bytes());
    }

    payload.extend_from_slice(&signs);
    for &idx in &mesh.indices {
        if idx >= vertex_count { return Err(envelope::corrupt("mesh index is outside the vertex array")); }
        if indices_u16 {
            payload.extend_from_slice(&(idx as u16).to_le_bytes());
        } else {
            payload.extend_from_slice(&idx.to_le_bytes());
        }
    }

    debug_assert_eq!(header.len(), HEADER_LEN);
    debug_assert_eq!(payload.len(), payload_len);
    Ok((header, payload))
}

pub(super) fn decode_quantized_parts(header: &[u8], payload: &[u8]) -> Result<CookedMesh, AssetError> {
    if header.len() != HEADER_LEN || &header[..6] != QUANTIZED_MESH_MAGIC {
        return Err(envelope::corrupt("invalid MEQM01 mesh header length or magic"));
    }
    let level_code = header[6];
    if !matches!(level_code, LEVEL_LOW | LEVEL_MEDIUM | LEVEL_HIGH) {
        return Err(envelope::corrupt("unsupported MEQM01 compression level"));
    }
    let flags = header[7];
    if flags & !FLAG_INDICES_U16 != 0 {
        return Err(envelope::corrupt("unsupported MEQM01 header flags"));
    }
    let indices_u16 = flags & FLAG_INDICES_U16 != 0;
    let vertex_count = read_u32(header, 8);
    let index_count = read_u32(header, 12);
    if indices_u16 && vertex_count > MAX_U16_VERTICES {
        return Err(envelope::corrupt("MEQM01 u16 index flag exceeds 65535 vertices"));
    }

    let aabb_min = [read_f32(header, 16), read_f32(header, 20), read_f32(header, 24)];
    let aabb_max = [read_f32(header, 28), read_f32(header, 32), read_f32(header, 36)];
    let sphere_center = [read_f32(header, 40), read_f32(header, 44), read_f32(header, 48)];
    let sphere_radius = read_f32(header, 52);

    if aabb_min.into_iter().chain(aabb_max).chain(sphere_center).any(|v| !v.is_finite())
        || !sphere_radius.is_finite()
        || sphere_radius < 0.0
    {
        return Err(envelope::corrupt("MEQM01 header contains non-finite bounds"));
    }
    for axis in 0..3 {
        if aabb_min[axis] > aabb_max[axis] {
            return Err(envelope::corrupt("MEQM01 header has inverted AABB bounds"));
        }
    }

    let v_count = vertex_count as usize;
    let i_count = index_count as usize;
    let stride = vertex_stride(level_code);
    let sign_bytes = v_count.div_ceil(8);
    let index_elem_size = if indices_u16 { 2usize } else { 4usize };

    let vertex_bytes = v_count.checked_mul(stride).ok_or_else(|| envelope::corrupt("MEQM01 vertex byte overflow"))?;
    let index_bytes = i_count.checked_mul(index_elem_size).ok_or_else(|| envelope::corrupt("MEQM01 index byte overflow"))?;
    let expected_len = vertex_bytes
        .checked_add(sign_bytes)
        .and_then(|n| n.checked_add(index_bytes))
        .ok_or_else(|| envelope::corrupt("MEQM01 payload size overflow"))?;
    if payload.len() != expected_len {
        return Err(envelope::corrupt("MEQM01 payload byte count mismatch"));
    }

    let vertex_data = &payload[..vertex_bytes];
    let sign_data = &payload[vertex_bytes..vertex_bytes + sign_bytes];
    let index_data = &payload[vertex_bytes + sign_bytes..];

    let rem_bits = v_count & 7;
    if rem_bits != 0 && let Some(&last) = sign_data.last() && (last & !((1u8 << rem_bits) - 1)) != 0 {
        return Err(envelope::corrupt("MEQM01 tangent sign bitset has non-zero padding bits"));
    }

    let mut vertices = Vec::with_capacity(v_count);
    for i in 0..v_count {
        let base = i * stride;
        let (position, normal, tangent_xyz, uv_offset) = match level_code {
            LEVEL_LOW => (
                [0, 2, 4].map(|o| dequantize_u16(read_u16(vertex_data, base + o), aabb_min[o / 2], aabb_max[o / 2])),
                decode_oct(dequantize_i16(read_i16(vertex_data, base + 6)), dequantize_i16(read_i16(vertex_data, base + 8)), FALLBACK_NORMAL),
                decode_oct(dequantize_i16(read_i16(vertex_data, base + 10)), dequantize_i16(read_i16(vertex_data, base + 12)), FALLBACK_TANGENT),
                base + 14,
            ),
            LEVEL_MEDIUM => (
                [0, 2, 4].map(|o| dequantize_u16(read_u16(vertex_data, base + o), aabb_min[o / 2], aabb_max[o / 2])),
                decode_oct(dequantize_i8(vertex_data[base + 6] as i8), dequantize_i8(vertex_data[base + 7] as i8), FALLBACK_NORMAL),
                decode_oct(dequantize_i8(vertex_data[base + 8] as i8), dequantize_i8(vertex_data[base + 9] as i8), FALLBACK_TANGENT),
                base + 10,
            ),
            LEVEL_HIGH => (
                unpack_pos_11_11_10(read_u32(vertex_data, base), aabb_min, aabb_max),
                decode_oct(dequantize_i8(vertex_data[base + 4] as i8), dequantize_i8(vertex_data[base + 5] as i8), FALLBACK_NORMAL),
                decode_oct(dequantize_i8(vertex_data[base + 6] as i8), dequantize_i8(vertex_data[base + 7] as i8), FALLBACK_TANGENT),
                base + 8,
            ),
            _ => unreachable!(),
        };
        let uv = [f16_to_f32(read_u16(vertex_data, uv_offset))?, f16_to_f32(read_u16(vertex_data, uv_offset + 2))?];
        let handedness = if (sign_data[i >> 3] & (1u8 << (i & 7))) != 0 { -1.0 } else { 1.0 };
        vertices.push(CookedVertex { position, normal, uv, tangent: [tangent_xyz[0], tangent_xyz[1], tangent_xyz[2], handedness] });
    }

    let mut indices = Vec::with_capacity(i_count);
    for i in 0..i_count {
        let idx = if indices_u16 { u32::from(read_u16(index_data, i * 2)) } else { read_u32(index_data, i * 4) };
        if idx >= vertex_count { return Err(envelope::corrupt("MEQM01 index is outside the vertex array")); }
        indices.push(idx);
    }

    Ok(CookedMesh { vertices, indices, aabb_min, aabb_max, sphere_center, sphere_radius })
}

fn vertex_stride(level_code: u8) -> usize {
    match level_code {
        LEVEL_LOW => LOW_VERTEX_STRIDE,
        LEVEL_MEDIUM => MEDIUM_VERTEX_STRIDE,
        LEVEL_HIGH => HIGH_VERTEX_STRIDE,
        _ => unreachable!(),
    }
}

fn sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    v.map(|c| if c.is_finite() { c } else { 0.0 })
}

fn sanitize_bounds(mesh: &CookedMesh) -> ([f32; 3], [f32; 3]) {
    let mut min = sanitize_vec3(mesh.aabb_min);
    let mut max = sanitize_vec3(mesh.aabb_max);
    for axis in 0..3 {
        if min[axis] > max[axis] {
            std::mem::swap(&mut min[axis], &mut max[axis]);
        }
    }
    (min, max)
}

fn quantize_unorm(value: f32, min: f32, max: f32, scale: f32) -> u32 {
    let extent = max - min;
    if !value.is_finite() || !extent.is_finite() || extent <= 0.0 {
        return 0;
    }
    let t = ((value - min) / extent).clamp(0.0, 1.0);
    (t * scale).round() as u32
}

fn quantize_u16(value: f32, min: f32, max: f32) -> u16 {
    quantize_unorm(value, min, max, 65_535.0) as u16
}

fn dequantize_u16(q: u16, min: f32, max: f32) -> f32 {
    let extent = max - min;
    if !extent.is_finite() || extent <= 0.0 {
        return min;
    }
    min + (f32::from(q) / 65_535.0) * extent
}

fn pack_pos_11_11_10(pos: [f32; 3], min: [f32; 3], max: [f32; 3]) -> u32 {
    let x = quantize_unorm(pos[0], min[0], max[0], 2047.0);
    let y = quantize_unorm(pos[1], min[1], max[1], 2047.0);
    let z = quantize_unorm(pos[2], min[2], max[2], 1023.0);
    x | (y << 11) | (z << 22)
}

fn unpack_pos_11_11_10(packed: u32, min: [f32; 3], max: [f32; 3]) -> [f32; 3] {
    let dequant = |q: u32, scale: f32, axis: usize| {
        let extent = max[axis] - min[axis];
        if !extent.is_finite() || extent <= 0.0 {
            min[axis]
        } else {
            min[axis] + (q as f32 / scale) * extent
        }
    };
    [
        dequant(packed & 0x7FF, 2047.0, 0),
        dequant((packed >> 11) & 0x7FF, 2047.0, 1),
        dequant((packed >> 22) & 0x3FF, 1023.0, 2),
    ]
}

fn normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq <= 1e-20 {
        return fallback;
    }
    let inv = len_sq.sqrt().recip();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

fn encode_oct(n: [f32; 3]) -> [f32; 2] {
    let inv_l1 = (n[0].abs() + n[1].abs() + n[2].abs()).recip();
    let mut ox = n[0] * inv_l1;
    let mut oy = n[1] * inv_l1;
    if n[2] < 0.0 {
        let tx = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
        let ty = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
        ox = tx;
        oy = ty;
    }
    [ox.clamp(-1.0, 1.0), oy.clamp(-1.0, 1.0)]
}

fn decode_oct(ox: f32, oy: f32, fallback: [f32; 3]) -> [f32; 3] {
    let mut x = ox;
    let mut y = oy;
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        let tx = (1.0 - y.abs()) * if x >= 0.0 { 1.0 } else { -1.0 };
        let ty = (1.0 - x.abs()) * if y >= 0.0 { 1.0 } else { -1.0 };
        x = tx;
        y = ty;
    }
    normalize_or([x, y, z], fallback)
}

fn quantize_i16(v: f32) -> i16 { (v.clamp(-1.0, 1.0) * 32_767.0).round() as i16 }
fn dequantize_i16(q: i16) -> f32 { (f32::from(q) / 32_767.0).clamp(-1.0, 1.0) }
fn quantize_i8(v: f32) -> i8 { (v.clamp(-1.0, 1.0) * 127.0).round() as i8 }
fn dequantize_i8(q: i8) -> f32 { (f32::from(q) / 127.0).clamp(-1.0, 1.0) }

fn f32_to_f16(v: f32) -> u16 {
    if !v.is_finite() {
        return 0;
    }
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let abs_bits = bits & 0x7FFF_FFFF;
    if abs_bits >= 0x477F_E000 {
        return sign | 0x7BFF; // Clamp to +/-65504.0 (max finite fp16).
    }
    if abs_bits < 0x3880_0000 {
        if abs_bits < 0x3300_0000 {
            return sign;
        }
        let exp = ((abs_bits >> 23) as i32) - 127;
        let mant = (abs_bits & 0x007F_FFFF) | 0x0080_0000;
        let shift = (-1 - exp) as u32;
        let half = 1u32 << (shift - 1);
        let rem = mant & ((1u32 << shift) - 1);
        let mut q = mant >> shift;
        if rem > half || (rem == half && (q & 1) == 1) {
            q += 1;
        }
        return sign | q as u16;
    }
    let exp = ((abs_bits >> 23) as i32) - 127 + 15;
    let mant = abs_bits & 0x007F_FFFF;
    let rem = mant & 0x1FFF;
    let mut q = ((exp as u32) << 10) | (mant >> 13);
    if rem > 0x1000 || (rem == 0x1000 && (q & 1) == 1) {
        q += 1;
    }
    if q >= 0x7C00 {
        q = 0x7BFF;
    }
    sign | q as u16
}

fn f16_to_f32(h: u16) -> Result<f32, AssetError> {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = (h >> 10) & 0x1F;
    let mant = (h & 0x03FF) as u32;
    if exp == 0x1F {
        return Err(envelope::corrupt("MEQM01 contains non-finite fp16 UV"));
    }
    if exp == 0 {
        if mant == 0 {
            return Ok(f32::from_bits(sign));
        }
        let mut e = -14i32;
        let mut m = mant;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03FF;
        let fexp = ((e + 127) as u32) << 23;
        return Ok(f32::from_bits(sign | fexp | (m << 13)));
    }
    let fexp = ((u32::from(exp)) + (127 - 15)) << 23;
    Ok(f32::from_bits(sign | fexp | (mant << 13)))
}

fn read_u16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes(b[o..o + 2].try_into().unwrap()) }
fn read_i16(b: &[u8], o: usize) -> i16 { i16::from_le_bytes(b[o..o + 2].try_into().unwrap()) }
fn read_u32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn read_f32(b: &[u8], o: usize) -> f32 { f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
