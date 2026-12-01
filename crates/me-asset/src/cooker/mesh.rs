use super::{ArchivedCookedMeshHeader, CookCache, CookKey, CookedMesh, CookedMeshHeader, CookedVertex, envelope};
use crate::AssetError;
use bytemuck::Zeroable;
use std::path::Path;

mod tangents;
use tangents::compute_uv_tangents;

/// Cook a glTF/GLB file into a flat indexed `CookedMesh` with AABB & bounding sphere.
pub fn cook_gltf_mesh(
    cache: &CookCache,
    key: CookKey,
    gltf_path: &Path,
) -> Result<CookedMesh, AssetError> {
    if cache.contains(key) {
        return load_cooked_mesh(&cache.path_for(key));
    }

    let cooked = cook_gltf_mesh_uncached(gltf_path)?;
    let (hdr_bytes, payload) = encode_parts(&cooked)?;
    cache.write_mcook(key, &hdr_bytes, &payload)?;

    Ok(cooked)
}

/// Cook a glTF/GLB file directly into a `CookedMesh` with smooth welded OpenGL-Y UV tangents.
pub fn cook_gltf_mesh_uncached(gltf_path: &Path) -> Result<CookedMesh, AssetError> {
    let (doc, buffers, _) =
        gltf::import(gltf_path).map_err(|e| AssetError::Gltf(e.to_string()))?;
    Ok(cook_gltf_geometry(doc.meshes(), &buffers, |_, _| {}))
}

pub(crate) fn cook_gltf_geometry<'a>(
    meshes: impl Iterator<Item = gltf::Mesh<'a>>,
    buffers: &[gltf::buffer::Data],
    mut record_vertices: impl FnMut(usize, usize),
) -> CookedMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for mesh in meshes {
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = vertices.len() as u32;
            let pos_vec: Vec<[f32; 3]> = positions.collect();
            record_vertices(vertices.len(), pos_vec.len());
            let norm_vec: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos_vec.len()]);
            let uv_vec: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; pos_vec.len()]);
            let has_tangents = reader.read_tangents().is_some();
            let mut tan_vec: Vec<[f32; 4]> = reader
                .read_tangents()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0]; pos_vec.len()]);
            let prim_indices: Vec<u32> = if let Some(read_idx) = reader.read_indices() {
                read_idx.into_u32().collect()
            } else {
                (0..pos_vec.len() as u32).collect()
            };
            if !has_tangents {
                compute_uv_tangents(&pos_vec, &norm_vec, &uv_vec, &prim_indices, &mut tan_vec);
            }

            for (i, &p) in pos_vec.iter().enumerate() {
                for axis in 0..3 {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
                vertices.push(CookedVertex {
                    position: p,
                    normal: *norm_vec.get(i).unwrap_or(&[0.0, 1.0, 0.0]),
                    uv: *uv_vec.get(i).unwrap_or(&[0.0, 0.0]),
                    tangent: *tan_vec.get(i).unwrap_or(&[1.0, 0.0, 0.0, 1.0]),
                });
            }
            for idx in prim_indices {
                indices.push(base + idx);
            }
        }
    }

    if vertices.is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let mut radius_sq = 0.0f32;
    for v in &vertices {
        let dx = v.position[0] - center[0];
        let dy = v.position[1] - center[1];
        let dz = v.position[2] - center[2];
        radius_sq = radius_sq.max(dx * dx + dy * dy + dz * dz);
    }

    CookedMesh {
        vertices,
        indices,
        aabb_min: min,
        aabb_max: max,
        sphere_center: center,
        sphere_radius: radius_sq.sqrt(),
    }
}

fn encode_parts(mesh: &CookedMesh) -> Result<(rkyv::util::AlignedVec, Vec<u8>), AssetError> {
    let header = CookedMeshHeader {
        vertex_count: mesh.vertices.len().try_into().map_err(|_| envelope::corrupt("too many mesh vertices"))?,
        index_count: mesh.indices.len().try_into().map_err(|_| envelope::corrupt("too many mesh indices"))?,
        aabb_min: mesh.aabb_min, aabb_max: mesh.aabb_max, sphere_center: mesh.sphere_center, sphere_radius: mesh.sphere_radius,
    };
    let header = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(envelope::corrupt)?;
    let vertices: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    let indices: &[u8] = bytemuck::cast_slice(&mesh.indices);
    let mut payload = Vec::with_capacity(vertices.len() + indices.len());
    payload.extend_from_slice(vertices);
    payload.extend_from_slice(indices);
    Ok((header, payload))
}

/// Encode an uncompressed Web mesh using the same archive as its desktop cook.
pub fn encode_cooked_mesh_bytes(mesh: &CookedMesh) -> Result<Vec<u8>, AssetError> {
    let (header, payload) = encode_parts(mesh)?;
    envelope::encode_raw(&header, &payload)
}

pub fn load_cooked_mesh(path: &Path) -> Result<CookedMesh, AssetError> {
    envelope::read_file(path, decode_cooked_mesh_bytes)
}

pub fn decode_cooked_mesh_bytes(bytes: &[u8]) -> Result<CookedMesh, AssetError> {
    let parts = envelope::decode(bytes)?;
    let aligned = envelope::aligned_header(parts.header);
    let archived = rkyv::access::<ArchivedCookedMeshHeader, rkyv::rancor::Error>(&aligned).map_err(envelope::corrupt)?;
    let header = rkyv::deserialize::<CookedMeshHeader, rkyv::rancor::Error>(archived).map_err(envelope::corrupt)?;
    let vertex_bytes = (header.vertex_count as usize).checked_mul(size_of::<CookedVertex>());
    let index_bytes = (header.index_count as usize).checked_mul(size_of::<u32>());
    let (Some(vertex_bytes), Some(index_bytes)) = (vertex_bytes, index_bytes) else { return Err(envelope::corrupt("mesh payload size overflow")); };
    if vertex_bytes.checked_add(index_bytes) != Some(parts.payload.len()) {
        return Err(envelope::corrupt("mesh payload byte count mismatch"));
    }

    // Serialized payload bytes may start on an unaligned address.
    let mut vertices = vec![CookedVertex::zeroed(); header.vertex_count as usize];
    let mut indices = vec![0; header.index_count as usize];
    bytemuck::cast_slice_mut(&mut vertices).copy_from_slice(&parts.payload[..vertex_bytes]);
    bytemuck::cast_slice_mut(&mut indices).copy_from_slice(&parts.payload[vertex_bytes..]);
    if parts.raw && indices.iter().any(|&index| index >= header.vertex_count) {
        return Err(envelope::corrupt("mesh index is outside the vertex array"));
    }
    Ok(CookedMesh { vertices, indices, aabb_min: header.aabb_min, aabb_max: header.aabb_max, sphere_center: header.sphere_center, sphere_radius: header.sphere_radius })
}
