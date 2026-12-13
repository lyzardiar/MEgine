//! Platform-independent material table. All integers and IEEE 754 values are little-endian.
//! Header: magic[8], BLAKE3(count and rows)[32], count:u32. Rows are sorted by GUID.
use me_base::{AssetGuid, PhysicsMaterial2DData, PhysicsMaterialCombine2D};
use std::collections::BTreeMap;

pub const TABLE_PATH: &str = "physics_materials_2d/index.bin";
const MAGIC: &[u8; 8] = b"MEPMAT01";
const HEADER: usize = 44;
const ROW: usize = 16 + 4 + 4 + 1 + 1;

pub fn encode_table(entries: &BTreeMap<AssetGuid, PhysicsMaterial2DData>) -> Result<Vec<u8>, String> {
    let count = u32::try_from(entries.len()).map_err(|_| "material table exceeds u32 count")?;
    let mut bytes = Vec::with_capacity(table_size(count)?);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&[0; 32]);
    bytes.extend_from_slice(&count.to_le_bytes());
    for (guid, value) in entries {
        if guid.is_zero() { return Err("zero GUID in material table".into()); }
        value.validate().map_err(|error| format!("{guid}: {error}"))?;
        bytes.extend_from_slice(guid.as_bytes());
        bytes.extend_from_slice(&value.friction.abs().to_le_bytes());
        bytes.extend_from_slice(&value.restitution.abs().to_le_bytes());
        bytes.push(value.friction_combine as u8);
        bytes.push(value.restitution_combine as u8);
    }
    let digest = blake3::hash(&bytes[40..]);
    bytes[8..40].copy_from_slice(digest.as_bytes());
    Ok(bytes)
}

pub fn decode_table(bytes: &[u8]) -> Result<BTreeMap<AssetGuid, PhysicsMaterial2DData>, String> {
    if bytes.len() < HEADER || &bytes[..8] != MAGIC { return Err("invalid PhysicsMaterial2D table header".into()); }
    let count = u32::from_le_bytes(bytes[40..HEADER].try_into().unwrap());
    if table_size(count)? != bytes.len() { return Err("invalid PhysicsMaterial2D table length".into()); }
    if blake3::hash(&bytes[40..]).as_bytes() != &bytes[8..40] { return Err("PhysicsMaterial2D table checksum mismatch".into()); }

    let mut entries = BTreeMap::new();
    let mut previous = AssetGuid::ZERO;
    for row in bytes[HEADER..].chunks_exact(ROW) {
        let guid = AssetGuid::from_bytes(row[..16].try_into().unwrap());
        if guid <= previous { return Err(format!("zero, duplicate or unsorted PhysicsMaterial2D GUID {guid}")); }
        let mut data = PhysicsMaterial2DData {
            friction: f32::from_le_bytes(row[16..20].try_into().unwrap()),
            restitution: f32::from_le_bytes(row[20..24].try_into().unwrap()),
            friction_combine: combine(row[24])?,
            restitution_combine: combine(row[25])?,
        };
        data.validate().map_err(|error| format!("{guid}: {error}"))?;
        data.friction = data.friction.abs();
        data.restitution = data.restitution.abs();
        entries.insert(guid, data);
        previous = guid;
    }
    Ok(entries)
}

fn table_size(count: u32) -> Result<usize, String> {
    (count as usize).checked_mul(ROW).and_then(|size| HEADER.checked_add(size))
        .ok_or_else(|| "PhysicsMaterial2D table size overflow".into())
}

fn combine(value: u8) -> Result<PhysicsMaterialCombine2D, String> {
    match value {
        0 => Ok(PhysicsMaterialCombine2D::Average),
        1 => Ok(PhysicsMaterialCombine2D::Minimum),
        2 => Ok(PhysicsMaterialCombine2D::Multiply),
        3 => Ok(PhysicsMaterialCombine2D::Maximum),
        _ => Err(format!("unknown PhysicsMaterial2D combine mode {value}")),
    }
}
