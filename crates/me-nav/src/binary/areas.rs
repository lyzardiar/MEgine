//! Version 2 envelopes store the complete version 1 geometry followed by one byte per polygon.
use super::{HEADER_LEN, NavMeshArchiveV1, NavMeshFormatError, corrupt, decode_navmesh, encode_navmesh};
use crate::NAV_AREA_COUNT_3D;

const AREA_MAGIC: &[u8; 8] = b"MENAVM02";
const GEOMETRY_LENGTH_BYTES: usize = size_of::<u64>();

pub fn encode_navmesh_with_areas(archive: &NavMeshArchiveV1, areas: &[u8]) -> Result<Vec<u8>, NavMeshFormatError> {
    validate_areas(archive, areas)?;
    let geometry = encode_navmesh(archive)?;
    if areas.iter().all(|&area| area == 0) { return Ok(geometry); }

    let length_error = || corrupt("navigation area archive length overflow");
    let geometry_len = u64::try_from(geometry.len()).map_err(|_| length_error())?;
    let length = (HEADER_LEN + GEOMETRY_LENGTH_BYTES).checked_add(geometry.len())
        .and_then(|length| length.checked_add(areas.len())).ok_or_else(length_error)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(corrupt)?;
    bytes.extend_from_slice(AREA_MAGIC);
    bytes.extend_from_slice(&[0; 32]);
    bytes.extend_from_slice(&geometry_len.to_le_bytes());
    bytes.extend_from_slice(&geometry);
    bytes.extend_from_slice(areas);
    let checksum = blake3::hash(&bytes[HEADER_LEN..]);
    bytes[AREA_MAGIC.len()..HEADER_LEN].copy_from_slice(checksum.as_bytes());
    Ok(bytes)
}

pub fn decode_navmesh_with_areas(bytes: &[u8]) -> Result<(NavMeshArchiveV1, Vec<u8>), NavMeshFormatError> {
    if !bytes.starts_with(AREA_MAGIC) {
        let archive = decode_navmesh(bytes)?;
        let areas = vec![0; archive.polygons.len()];
        return Ok((archive, areas));
    }
    let payload = bytes.get(HEADER_LEN..).ok_or_else(|| corrupt("truncated navmesh header"))?;
    if &bytes[AREA_MAGIC.len()..HEADER_LEN] != blake3::hash(payload).as_bytes() {
        return Err(corrupt("BLAKE3 checksum mismatch"));
    }
    let (length, body) = payload.split_first_chunk::<GEOMETRY_LENGTH_BYTES>()
        .ok_or_else(|| corrupt("missing navigation geometry length"))?;
    let geometry_len = usize::try_from(u64::from_le_bytes(*length)).map_err(|_| corrupt("navigation geometry length overflow"))?;
    let (geometry, areas) = body.split_at_checked(geometry_len).ok_or_else(|| corrupt("navigation geometry length exceeds payload"))?;
    let archive = decode_navmesh(geometry)?;
    validate_areas(&archive, areas)?;
    if areas.iter().all(|&area| area == 0) { return Err(corrupt("version 2 requires a nonzero navigation area")); }
    Ok((archive, areas.to_vec()))
}

fn validate_areas(archive: &NavMeshArchiveV1, areas: &[u8]) -> Result<(), NavMeshFormatError> {
    if areas.len() != archive.polygons.len() { return Err(corrupt("navigation area count does not match polygon count")); }
    if areas.iter().any(|&area| usize::from(area) >= NAV_AREA_COUNT_3D) { return Err(corrupt("navigation area ID must be less than 32")); }
    Ok(())
}
