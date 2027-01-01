//! Binary FBX parser supporting v7100..=v7700, 32/64-bit headers, raw and zlib arrays.

use super::{FBX_BINARY_MAGIC, FbxNode, FbxProp};
use crate::AssetError;
use flate2::read::ZlibDecoder;
use std::io::Read;

const MAX_DECOMPRESSED_BYTES: usize = 64 << 20;
const MAX_DEPTH: usize = 128;

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<FbxNode>, AssetError> {
    if bytes.len() < 27 || &bytes[..23] != FBX_BINARY_MAGIC {
        return Err(err("invalid binary FBX magic"));
    }
    let version = u32::from_le_bytes(bytes[23..27].try_into().unwrap());
    if !(7100..=7700).contains(&version) {
        return Err(err(format!("unsupported binary FBX version {version}")));
    }
    let is_64 = version >= 7500;
    let mut cursor = 27usize;
    let mut total_decompressed = 0usize;
    let mut nodes = Vec::new();
    while let Some(node) = read_node(bytes, bytes.len(), &mut cursor, is_64, 0, &mut total_decompressed)? {
        nodes.push(node);
    }
    Ok(nodes)
}

fn read_node(
    bytes: &[u8],
    parent_end: usize,
    cursor: &mut usize,
    is_64: bool,
    depth: usize,
    total_decompressed: &mut usize,
) -> Result<Option<FbxNode>, AssetError> {
    if depth > MAX_DEPTH {
        return Err(err("FBX nesting depth limit exceeded"));
    }
    let bounded = &bytes[..parent_end];
    let (end_offset, num_props, _prop_list_len) = if is_64 {
        if *cursor + 25 > parent_end {
            return Err(err("truncated 64-bit FBX node header"));
        }
        let end = usize::try_from(read_u64(bounded, cursor)?).map_err(|_| err("FBX 64-bit offset overflow"))?;
        let np = usize::try_from(read_u64(bounded, cursor)?).map_err(|_| err("FBX property count overflow"))?;
        let pl = usize::try_from(read_u64(bounded, cursor)?).map_err(|_| err("FBX property list length overflow"))?;
        (end, np, pl)
    } else {
        if *cursor + 13 > parent_end {
            return Err(err("truncated 32-bit FBX node header"));
        }
        let end = read_u32(bounded, cursor)? as usize;
        let np = read_u32(bounded, cursor)? as usize;
        let pl = read_u32(bounded, cursor)? as usize;
        (end, np, pl)
    };
    let name_len = read_u8(bounded, cursor)? as usize;
    if end_offset == 0 && num_props == 0 && name_len == 0 {
        return Ok(None);
    }
    let name_end = cursor.checked_add(name_len).ok_or_else(|| err("FBX node name overflow"))?;
    if end_offset > parent_end || end_offset < name_end {
        return Err(err("invalid FBX node end offset"));
    }
    let name = std::str::from_utf8(&bytes[*cursor..name_end])
        .map_err(|_| err("non-UTF8 FBX node name"))?
        .to_owned();
    *cursor = name_end;

    let node_slice = &bytes[..end_offset];
    let mut props = Vec::with_capacity(num_props.min(1024));
    for _ in 0..num_props {
        props.push(read_prop(node_slice, cursor, total_decompressed)?);
    }

    let mut children = Vec::new();
    let sentinel_size = if is_64 { 25 } else { 13 };
    if *cursor < end_offset && end_offset - *cursor >= sentinel_size {
        while *cursor < end_offset {
            match read_node(bytes, end_offset, cursor, is_64, depth + 1, total_decompressed)? {
                Some(child) => children.push(child),
                None => break,
            }
        }
    }
    *cursor = end_offset;
    Ok(Some(FbxNode { name, props, children }))
}

fn read_prop(bytes: &[u8], cursor: &mut usize, total_decompressed: &mut usize) -> Result<FbxProp, AssetError> {
    if *cursor >= bytes.len() {
        return Err(err("truncated FBX property type"));
    }
    let code = read_u8(bytes, cursor)?;
    match code {
        b'Y' => Ok(FbxProp::I16(read_i16(bytes, cursor)?)),
        b'C' => Ok(FbxProp::Bool(read_u8(bytes, cursor)? != 0)),
        b'I' => Ok(FbxProp::I32(read_i32(bytes, cursor)?)),
        b'F' => Ok(FbxProp::F32(read_f32(bytes, cursor)?)),
        b'D' => Ok(FbxProp::F64(read_f64(bytes, cursor)?)),
        b'L' => Ok(FbxProp::I64(read_i64(bytes, cursor)?)),
        b'S' => {
            let len = read_u32(bytes, cursor)? as usize;
            let raw = take_slice(bytes, cursor, len)?;
            let s = String::from_utf8_lossy(raw).into_owned();
            Ok(FbxProp::Str(s))
        }
        b'R' => {
            let len = read_u32(bytes, cursor)? as usize;
            let raw = take_slice(bytes, cursor, len)?;
            Ok(FbxProp::Raw(raw.to_vec()))
        }
        b'f' => {
            let (raw, count) = read_array_bytes(bytes, cursor, 4, total_decompressed)?;
            let mut out = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(4) {
                out.push(f32::from_le_bytes(chunk.try_into().unwrap()));
            }
            Ok(FbxProp::F32Array(out))
        }
        b'd' => {
            let (raw, count) = read_array_bytes(bytes, cursor, 8, total_decompressed)?;
            let mut out = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(8) {
                out.push(f64::from_le_bytes(chunk.try_into().unwrap()));
            }
            Ok(FbxProp::F64Array(out))
        }
        b'i' => {
            let (raw, count) = read_array_bytes(bytes, cursor, 4, total_decompressed)?;
            let mut out = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(4) {
                out.push(i32::from_le_bytes(chunk.try_into().unwrap()));
            }
            Ok(FbxProp::I32Array(out))
        }
        b'l' => {
            let (raw, count) = read_array_bytes(bytes, cursor, 8, total_decompressed)?;
            let mut out = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(8) {
                out.push(i64::from_le_bytes(chunk.try_into().unwrap()));
            }
            Ok(FbxProp::I64Array(out))
        }
        b'b' | b'c' => {
            let (raw, _count) = read_array_bytes(bytes, cursor, 1, total_decompressed)?;
            Ok(FbxProp::BoolArray(raw.iter().map(|&v| v != 0).collect()))
        }
        other => Err(err(format!("unknown FBX property type byte 0x{other:02x}"))),
    }
}

fn read_array_bytes(
    bytes: &[u8],
    cursor: &mut usize,
    elem_size: usize,
    total_decompressed: &mut usize,
) -> Result<(Vec<u8>, usize), AssetError> {
    let count = read_u32(bytes, cursor)? as usize;
    let encoding = read_u32(bytes, cursor)?;
    let comp_len = read_u32(bytes, cursor)? as usize;
    let expected = count
        .checked_mul(elem_size)
        .ok_or_else(|| err("FBX array byte size overflow"))?;
    let remaining = MAX_DECOMPRESSED_BYTES.saturating_sub(*total_decompressed);
    if expected > remaining {
        return Err(err("FBX array exceeds 64 MiB cumulative decode limit"));
    }
    let payload = take_slice(bytes, cursor, comp_len)?;
    match encoding {
        0 => {
            if payload.len() < expected {
                return Err(err("truncated raw FBX array"));
            }
            *total_decompressed += expected;
            Ok((payload[..expected].to_vec(), count))
        }
        1 => {
            let mut decoder = ZlibDecoder::new(payload).take((remaining + 1) as u64);
            let mut out = Vec::with_capacity(expected.min(1 << 20));
            decoder
                .read_to_end(&mut out)
                .map_err(|e| err(format!("FBX zlib decode error: {e}")))?;
            if out.len() > remaining {
                return Err(err("decompressed FBX array exceeds 64 MiB cumulative decode limit"));
            }
            if out.len() < expected {
                return Err(err("decompressed FBX array shorter than element count"));
            }
            out.truncate(expected);
            *total_decompressed += expected;
            Ok((out, count))
        }
        other => Err(err(format!("unsupported FBX array encoding {other}"))),
    }
}

fn take_slice<'a>(bytes: &'a [u8], cursor: &mut usize, len: usize) -> Result<&'a [u8], AssetError> {
    let end = cursor.checked_add(len).ok_or_else(|| err("FBX offset overflow"))?;
    if end > bytes.len() {
        return Err(err("unexpected EOF in binary FBX"));
    }
    let s = &bytes[*cursor..end];
    *cursor = end;
    Ok(s)
}

fn read_u8(bytes: &[u8], c: &mut usize) -> Result<u8, AssetError> {
    Ok(take_slice(bytes, c, 1)?[0])
}
fn read_i16(bytes: &[u8], c: &mut usize) -> Result<i16, AssetError> {
    Ok(i16::from_le_bytes(take_slice(bytes, c, 2)?.try_into().unwrap()))
}
fn read_u32(bytes: &[u8], c: &mut usize) -> Result<u32, AssetError> {
    Ok(u32::from_le_bytes(take_slice(bytes, c, 4)?.try_into().unwrap()))
}
fn read_i32(bytes: &[u8], c: &mut usize) -> Result<i32, AssetError> {
    Ok(i32::from_le_bytes(take_slice(bytes, c, 4)?.try_into().unwrap()))
}
fn read_u64(bytes: &[u8], c: &mut usize) -> Result<u64, AssetError> {
    Ok(u64::from_le_bytes(take_slice(bytes, c, 8)?.try_into().unwrap()))
}
fn read_i64(bytes: &[u8], c: &mut usize) -> Result<i64, AssetError> {
    Ok(i64::from_le_bytes(take_slice(bytes, c, 8)?.try_into().unwrap()))
}
fn read_f32(bytes: &[u8], c: &mut usize) -> Result<f32, AssetError> {
    Ok(f32::from_le_bytes(take_slice(bytes, c, 4)?.try_into().unwrap()))
}
fn read_f64(bytes: &[u8], c: &mut usize) -> Result<f64, AssetError> {
    Ok(f64::from_le_bytes(take_slice(bytes, c, 8)?.try_into().unwrap()))
}

fn err(msg: impl Into<String>) -> AssetError {
    AssetError::Gltf(msg.into())
}
