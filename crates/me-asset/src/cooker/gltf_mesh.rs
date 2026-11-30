use super::{CookCache, CookKey, CookedMesh, CookedVertex, read_mcook_parts};
use crate::AssetError;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use std::path::Path;

mod skin_cache;
pub use skin_cache::{cook_gltf_mesh_with_skin, cook_gltf_mesh_with_skin_uncached, gltf_mesh_cook_key, invalidate_gltf_mesh, reimport_gltf_mesh_with_skin};

const _: () = assert!(std::mem::size_of::<CookedVertex>() == 48);

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedMeshHeader {
    vertex_count: u32,
    index_count: u32,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    sphere_center: [f32; 3],
    sphere_radius: f32,
}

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
    let header = CookedMeshHeader::from_mesh(&cooked);
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;

    let payload = skin_cache::mesh_bytes(&cooked, 0);
    cache.write_mcook(key, &hdr_bytes, &payload)?;

    Ok(cooked)
}

/// Cook a glTF/GLB file directly into a `CookedMesh` with smooth welded OpenGL-Y UV tangents.
pub fn cook_gltf_mesh_uncached(gltf_path: &Path) -> Result<CookedMesh, AssetError> {
    let (doc, buffers, _) =
        gltf::import(gltf_path).map_err(|e| AssetError::Gltf(e.to_string()))?;
    Ok(cook_mesh_geometry(&doc, &buffers, |_| true, |_, _, _, _| {}))
}

fn cook_mesh_geometry(
    doc: &gltf::Document, buffers: &[gltf::buffer::Data], include_mesh: impl Fn(usize) -> bool,
    mut visit_primitive: impl FnMut(usize, &gltf::Primitive<'_>, usize, usize),
) -> CookedMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for mesh in doc.meshes().filter(|mesh| include_mesh(mesh.index())) {
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = vertices.len() as u32;
            let pos_vec: Vec<[f32; 3]> = positions.collect();
            visit_primitive(mesh.index(), &prim, vertices.len(), pos_vec.len());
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

fn compute_uv_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    out_tangents: &mut [[f32; 4]],
) {
    use std::collections::HashMap;
    let n_verts = positions.len();
    // Weld tangent accumulation across unwelded duplicate vertices sharing the same (pos, normal,
    // UV-handedness) so smooth curved metals (e.g., Winged Victory) have zero polygonal seams.
    let mut vert_group: Vec<u32> = vec![u32::MAX; n_verts];
    let mut group_map: HashMap<([i32; 3], [i16; 3], i8), u32> = HashMap::with_capacity(n_verts / 2 + 1);
    let mut tan1: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);
    let mut tan2: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);

    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n_verts || i1 >= n_verts || i2 >= n_verts {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let uv0 = uvs.get(i0).copied().unwrap_or([0.0, 0.0]);
        let uv1 = uvs.get(i1).copied().unwrap_or([0.0, 0.0]);
        let uv2 = uvs.get(i2).copied().unwrap_or([0.0, 0.0]);
        let (x1, y1, z1) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
        let (x2, y2, z2) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
        let (s1, t1) = (uv1[0] - uv0[0], uv1[1] - uv0[1]);
        let (s2, t2) = (uv2[0] - uv0[0], uv2[1] - uv0[1]);
        let denom = s1 * t2 - s2 * t1;
        if denom.abs() < 1e-10 {
            continue;
        }
        let sign = if denom < 0.0 { -1.0f32 } else { 1.0f32 };
        let handed: i8 = if denom < 0.0 { -1 } else { 1 };
        // Area-weighted tangent (+u) and OpenGL +Y bitangent (-v, pointing UP in image space)
        let sdir = [
            (t2 * x1 - t1 * x2) * sign,
            (t2 * y1 - t1 * y2) * sign,
            (t2 * z1 - t1 * z2) * sign,
        ];
        let tdir = [
            (s2 * x1 - s1 * x2) * sign,
            (s2 * y1 - s1 * y2) * sign,
            (s2 * z1 - s1 * z2) * sign,
        ];
        for idx in [i0, i1, i2] {
            let p = positions[idx];
            let n = normals.get(idx).copied().unwrap_or([0.0, 1.0, 0.0]);
            let key = (
                [
                    (p[0] * 10_000.0).round() as i32,
                    (p[1] * 10_000.0).round() as i32,
                    (p[2] * 10_000.0).round() as i32,
                ],
                [
                    (n[0] * 256.0).round() as i16,
                    (n[1] * 256.0).round() as i16,
                    (n[2] * 256.0).round() as i16,
                ],
                handed,
            );
            let gid = *group_map.entry(key).or_insert_with(|| {
                let id = tan1.len() as u32;
                tan1.push([0.0; 3]);
                tan2.push([0.0; 3]);
                id
            });
            vert_group[idx] = gid;
            let g = gid as usize;
            tan1[g][0] += sdir[0];
            tan1[g][1] += sdir[1];
            tan1[g][2] += sdir[2];
            tan2[g][0] += tdir[0];
            tan2[g][1] += tdir[1];
            tan2[g][2] += tdir[2];
        }
    }

    for i in 0..n_verts {
        let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
        let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        let (nx, ny, nz) = (n[0] / n_len, n[1] / n_len, n[2] / n_len);
        let gid = vert_group[i];
        let (t, b) = if gid != u32::MAX {
            (tan1[gid as usize], tan2[gid as usize])
        } else {
            ([0.0; 3], [0.0; 3])
        };
        let dot = nx * t[0] + ny * t[1] + nz * t[2];
        let (mut tx, mut ty, mut tz) = (t[0] - nx * dot, t[1] - ny * dot, t[2] - nz * dot);
        let t_len = (tx * tx + ty * ty + tz * tz).sqrt();
        if t_len > 1e-6 {
            tx /= t_len;
            ty /= t_len;
            tz /= t_len;
            let cx = ny * tz - nz * ty;
            let cy = nz * tx - nx * tz;
            let cz = nx * ty - ny * tx;
            let w = if cx * b[0] + cy * b[1] + cz * b[2] < 0.0 { -1.0 } else { 1.0 };
            out_tangents[i] = [tx, ty, tz, w];
        } else {
            let (ux, uy, uz) = if ny.abs() < 0.9 { (0.0, 1.0, 0.0) } else { (1.0, 0.0, 0.0) };
            let mut fx = uy * nz - uz * ny;
            let mut fy = uz * nx - ux * nz;
            let mut fz = ux * ny - uy * nx;
            let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-6);
            fx /= fl;
            fy /= fl;
            fz /= fl;
            out_tangents[i] = [fx, fy, fz, 1.0];
        }
    }
}

pub fn load_cooked_mesh(path: &Path) -> Result<CookedMesh, AssetError> {
    let (hdr_bytes, payload) = read_mcook_parts(path)?;
    let archived = rkyv::access::<ArchivedCookedMeshHeader, rkyv::rancor::Error>(&hdr_bytes)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    let header: CookedMeshHeader =
        rkyv::deserialize::<CookedMeshHeader, rkyv::rancor::Error>(archived)
            .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;

    header.read_payload(&payload, 0).map(|(mesh, _)| mesh)
}
