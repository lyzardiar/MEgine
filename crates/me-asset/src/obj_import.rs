//! Pure-Rust Wavefront OBJ (+ sibling MTL) model importer.

use crate::AssetError;
use crate::cooker::{compute_mesh_bounds, compute_uv_tangents};
use crate::gltf_skin::{
    CookedGltfModel, GltfMaterialSection, GltfMaterialSummary, ModelMaterial, valid_mesh,
};
use me_base::CookedVertex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod mtl;
use mtl::{MAX_MTL_BYTES, MtlDef, load_mtl_map, parse_f32, parse_mtl, read_bounded, resolve_contained};

/// Cook an OBJ file and any contained sibling `.mtl` / diffuse textures into `CookedGltfModel`.
pub fn cook_obj_model(path: &Path) -> Result<CookedGltfModel, AssetError> {
    let bytes = std::fs::read(path)?;
    let base_dir = path.parent();
    cook_obj_bytes(&bytes, base_dir)
}

/// Cook raw OBJ bytes, resolving `mtllib` and `map_Kd` strictly inside `base_dir` if provided.
pub fn cook_obj_bytes(bytes: &[u8], base_dir: Option<&Path>) -> Result<CookedGltfModel, AssetError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| AssetError::Gltf(format!("OBJ is not valid UTF-8: {e}")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut mtl_libs: Vec<String> = Vec::new();
    let mut active_mtl = String::new();
    let mut groups: HashMap<String, Vec<[(usize, Option<usize>, Option<usize>); 3]>> = HashMap::new();
    let mut group_order: Vec<String> = Vec::new();
    let mut any_missing_normal = false;

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else { continue };
        match cmd {
            "v" => {
                let (Some(x), Some(y), Some(z)) = (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts)) else {
                    return Err(AssetError::Gltf(format!("invalid OBJ vertex: {line}")));
                };
                positions.push([x, y, z]);
            }
            "vt" => {
                let (Some(u), Some(v)) = (parse_f32(&mut parts), parse_f32(&mut parts)) else {
                    continue;
                };
                uvs.push([u, v]);
            }
            "vn" => {
                let (Some(x), Some(y), Some(z)) = (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts)) else {
                    continue;
                };
                normals.push([x, y, z]);
            }
            "mtllib" => {
                let rest = line["mtllib".len()..].trim();
                if !rest.is_empty() {
                    mtl_libs.push(rest.to_owned());
                }
            }
            "usemtl" => {
                active_mtl = line["usemtl".len()..].trim().to_owned();
            }
            "f" => {
                let mut corners = Vec::new();
                for tok in parts {
                    corners.push(parse_face_corner(tok, positions.len(), uvs.len(), normals.len())?);
                }
                if corners.len() < 3 {
                    continue;
                }
                if corners.iter().any(|c| c.2.is_none()) {
                    any_missing_normal = true;
                }
                if !groups.contains_key(&active_mtl) {
                    group_order.push(active_mtl.clone());
                }
                let tris = groups.entry(active_mtl.clone()).or_default();
                for k in 1..corners.len() - 1 {
                    tris.push([corners[0], corners[k], corners[k + 1]]);
                }
            }
            _ => {}
        }
    }

    if positions.is_empty() || group_order.is_empty() {
        return Err(AssetError::Gltf("OBJ contains no triangle geometry".into()));
    }

    let mtl_map = load_mtl_map(&mtl_libs, base_dir, true);

    // Smooth vertex normals per OBJ position index when any corner lacks `vn`.
    let smooth_normals = if any_missing_normal {
        compute_smooth_normals(&positions, &groups)
    } else {
        Vec::new()
    };

    let mut vertices: Vec<CookedVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut vert_cache: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut sections: Vec<GltfMaterialSection> = Vec::new();
    let mut materials: Vec<ModelMaterial> = Vec::new();

    for (slot_idx, mtl_name) in group_order.iter().enumerate() {
        let tris = &groups[mtl_name];
        if tris.is_empty() {
            continue;
        }
        let first_index = u32::try_from(indices.len())
            .map_err(|_| AssetError::Gltf("OBJ index count overflow".into()))?;
        let material_slot = materials.len() as u32;
        let mat = mtl_map
            .get(mtl_name)
            .map(|d| d.material.clone())
            .unwrap_or_else(|| {
                let mut m = MtlDef::default().material;
                if !mtl_name.is_empty() {
                    m.name = mtl_name.clone();
                } else {
                    m.name = format!("Material #{slot_idx}");
                }
                m
            });
        materials.push(mat);

        for tri in tris {
            for &(pi, ti, ni) in tri {
                let key = (pi, ti.unwrap_or(usize::MAX), ni.unwrap_or(usize::MAX));
                let idx = if let Some(&existing) = vert_cache.get(&key) {
                    existing
                } else {
                    let pos = positions[pi];
                    let uv = ti.and_then(|i| uvs.get(i).copied()).unwrap_or([0.0, 0.0]);
                    let normal = ni
                        .and_then(|i| normals.get(i).copied())
                        .map(normalize3)
                        .unwrap_or_else(|| smooth_normals.get(pi).copied().unwrap_or([0.0, 1.0, 0.0]));
                    let id = u32::try_from(vertices.len())
                        .map_err(|_| AssetError::Gltf("OBJ vertex count overflow".into()))?;
                    vertices.push(CookedVertex {
                        position: pos,
                        normal,
                        uv,
                        tangent: [1.0, 0.0, 0.0, 1.0],
                    });
                    vert_cache.insert(key, id);
                    id
                };
                indices.push(idx);
            }
        }
        let index_count = u32::try_from(indices.len())
            .map_err(|_| AssetError::Gltf("OBJ index count overflow".into()))?
            - first_index;
        sections.push(GltfMaterialSection {
            first_index,
            index_count,
            material_slot,
        });
    }

    let pos_slice: Vec<[f32; 3]> = vertices.iter().map(|v| v.position).collect();
    let nrm_slice: Vec<[f32; 3]> = vertices.iter().map(|v| v.normal).collect();
    let uv_slice: Vec<[f32; 2]> = vertices.iter().map(|v| v.uv).collect();
    let mut tangents = vec![[0.0; 4]; vertices.len()];
    compute_uv_tangents(&pos_slice, &nrm_slice, &uv_slice, &indices, &mut tangents);
    for (v, t) in vertices.iter_mut().zip(tangents) {
        v.tangent = t;
    }

    let (aabb_min, aabb_max, sphere_center, sphere_radius) = compute_mesh_bounds(&vertices);
    let mesh = me_base::CookedMesh {
        vertices,
        indices,
        aabb_min,
        aabb_max,
        sphere_center,
        sphere_radius,
    };
    if !valid_mesh(&mesh) {
        return Err(AssetError::Gltf("invalid OBJ geometry or bounds".into()));
    }

    let (material, materials, sections) = if materials.len() <= 1 {
        (materials.pop().unwrap_or_default(), Vec::new(), Vec::new())
    } else {
        (materials[0].clone(), materials, sections)
    };

    Ok(CookedGltfModel {
        material,
        materials,
        sections,
        mesh,
        skin: None,
        warnings: Vec::new(),
        morph_targets: Vec::new(),
        morph_default_weights: Vec::new(),
    })
}

fn obj_directive_arg<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let mut parts = line.split_whitespace();
    let head = parts.next()?;
    if head != keyword {
        return None;
    }
    let rest = line[head.len()..].trim();
    (!rest.is_empty()).then_some(rest)
}

/// Reload `.mtl` albedo textures onto a cached OBJ model (since `albedo` is skipped in rkyv).
pub(crate) fn reload_obj_materials(path: &Path, model: &mut CookedGltfModel) {
    let Ok(bytes) = std::fs::read(path) else { return };
    let Ok(raw_text) = std::str::from_utf8(&bytes) else { return };
    let text = raw_text.strip_prefix('\u{feff}').unwrap_or(raw_text);
    let mtl_libs: Vec<String> = text
        .lines()
        .filter_map(|l| obj_directive_arg(l.split('#').next().unwrap_or("").trim(), "mtllib"))
        .map(str::to_owned)
        .collect();
    let map = load_mtl_map(&mtl_libs, path.parent(), true);
    if model.materials.is_empty() {
        if let Some(def) = map.get(&model.material.name) {
            model.material = def.material.clone();
        }
    } else {
        for mat in &mut model.materials {
            if let Some(def) = map.get(&mat.name) {
                *mat = def.material.clone();
            }
        }
        model.material = model.materials[0].clone();
    }
}

/// Return authoring material summaries from an OBJ's sibling `.mtl` files without decoding textures.
pub fn obj_material_summaries(path: &Path) -> Result<Vec<GltfMaterialSummary>, AssetError> {
    let bytes = std::fs::read(path)?;
    let raw_text = std::str::from_utf8(&bytes)
        .map_err(|e| AssetError::Gltf(format!("OBJ is not valid UTF-8: {e}")))?;
    let text = raw_text.strip_prefix('\u{feff}').unwrap_or(raw_text);
    let mut mtl_libs = Vec::new();
    let mut order = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if let Some(rest) = obj_directive_arg(line, "mtllib") {
            mtl_libs.push(rest.to_owned());
        } else if let Some(rest) = obj_directive_arg(line, "usemtl")
            && !order.iter().any(|n: &String| n == rest)
        {
            order.push(rest.to_owned());
        }
    }
    let map = load_mtl_map(&mtl_libs, path.parent(), false);
    if order.is_empty() {
        order.extend(map.keys().cloned());
    }
    Ok(order
        .into_iter()
        .map(|name| {
            let def = map.get(&name).cloned().unwrap_or_else(|| MtlDef {
                material: ModelMaterial { name: name.clone(), ..MtlDef::default().material },
                texture_rel: None,
            });
            let mut textures = Vec::new();
            if def.texture_rel.is_some() {
                textures.push(("Base Color", 0));
            }
            GltfMaterialSummary {
                name: def.material.name,
                base_color: def.material.base_color,
                metallic: def.material.metallic,
                roughness: def.material.roughness,
                emissive: def.material.emissive,
                double_sided: def.material.double_sided,
                transparent: def.material.blend,
                alpha_cutoff: def.material.alpha_cutoff,
                normal_scale: 1.0,
                textures,
            }
        })
        .collect())
}

/// Return validated sibling `.mtl` and `map_Kd` files strictly contained inside the OBJ's directory.
pub fn obj_companion_files(path: &Path) -> Vec<PathBuf> {
    let Some(base_dir) = path.parent() else { return Vec::new() };
    let Ok(bytes) = std::fs::read(path) else { return Vec::new() };
    let Ok(raw_text) = std::str::from_utf8(&bytes) else { return Vec::new() };
    let text = raw_text.strip_prefix('\u{feff}').unwrap_or(raw_text);
    let mut out: Vec<PathBuf> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        let Some(mtl_rel) = obj_directive_arg(line, "mtllib") else { continue };
        let Some(mtl_path) = resolve_contained(base_dir, mtl_rel) else { continue };
        if !out.contains(&mtl_path) {
            out.push(mtl_path.clone());
        }
        if let Ok(mtl_bytes) = read_bounded(&mtl_path, MAX_MTL_BYTES)
            && let Ok(mtl_text) = std::str::from_utf8(&mtl_bytes)
        {
            for def in parse_mtl(mtl_text, Some(base_dir), false).into_values() {
                if let Some(tex_rel) = def.texture_rel
                    && let Some(tex_path) = resolve_contained(base_dir, &tex_rel)
                    && !out.contains(&tex_path)
                {
                    out.push(tex_path);
                }
            }
        }
    }
    out
}

fn resolve_index(raw: isize, len: usize) -> Option<usize> {
    if raw > 0 {
        let idx = (raw as usize).checked_sub(1)?;
        (idx < len).then_some(idx)
    } else if raw < 0 {
        let idx = (len as isize).checked_add(raw)?;
        (idx >= 0 && (idx as usize) < len).then_some(idx as usize)
    } else {
        None
    }
}

fn parse_face_corner(
    token: &str,
    pos_len: usize,
    uv_len: usize,
    nrm_len: usize,
) -> Result<(usize, Option<usize>, Option<usize>), AssetError> {
    let mut fields = token.split('/');
    let p_str = fields.next().unwrap_or("");
    let p_raw: isize = p_str.parse().map_err(|_| AssetError::Gltf(format!("invalid OBJ index: {token}")))?;
    let p = resolve_index(p_raw, pos_len)
        .ok_or_else(|| AssetError::Gltf(format!("OBJ vertex index out of bounds: {token}")))?;
    let t = match fields.next() {
        Some(s) if !s.is_empty() => {
            let raw: isize = s.parse().map_err(|_| AssetError::Gltf(format!("invalid OBJ UV index: {token}")))?;
            resolve_index(raw, uv_len)
        }
        _ => None,
    };
    let n = match fields.next() {
        Some(s) if !s.is_empty() => {
            let raw: isize = s.parse().map_err(|_| AssetError::Gltf(format!("invalid OBJ normal index: {token}")))?;
            resolve_index(raw, nrm_len)
        }
        _ => None,
    };
    Ok((p, t, n))
}

fn compute_smooth_normals(
    positions: &[[f32; 3]],
    groups: &HashMap<String, Vec<[(usize, Option<usize>, Option<usize>); 3]>>,
) -> Vec<[f32; 3]> {
    let mut accum = vec![[0.0f32; 3]; positions.len()];
    for tris in groups.values() {
        for tri in tris {
            let (p0, p1, p2) = (positions[tri[0].0], positions[tri[1].0], positions[tri[2].0]);
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let fnrm = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            for corner in tri {
                accum[corner.0][0] += fnrm[0];
                accum[corner.0][1] += fnrm[1];
                accum[corner.0][2] += fnrm[2];
            }
        }
    }
    accum.into_iter().map(normalize3).collect()
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 { [v[0] / len, v[1] / len, v[2] / len] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooks_obj_with_mtl_quad_negative_indices_and_missing_normals() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts")
            .join(format!("obj-import-{}", crate::file::unique_name()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut png = Vec::new();
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut png),
            &[200, 100, 50, 255], 1, 1, image::ExtendedColorType::Rgba8,
        ).unwrap();
        std::fs::write(dir.join("albedo.png"), &png).unwrap();

        std::fs::write(
            dir.join("test.mtl"),
            "newmtl Red\nKd 1.0 0.2 0.1\nNs 50.0\nmap_Kd albedo.png\n\nnewmtl Glass\nKd 0.2 0.6 1.0\nTr 0.5\nKe 0.1 0.2 0.3\n",
        ).unwrap();

        let obj_path = dir.join("mesh.obj");
        std::fs::write(
            &obj_path,
            "mtllib test.mtl\nmtllib ../escape.mtl\n\
             v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 2 0 0\n\
             vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
             usemtl Red\nf 1/1 2/2 3/3 4/4\n\
             usemtl Glass\nf -4/-3 -1/-2 -2/-4\n",
        ).unwrap();

        let model = cook_obj_model(&obj_path).unwrap();
        assert_eq!(model.mesh.indices.len(), 9);
        assert_eq!(model.sections.len(), 2);
        assert_eq!(model.materials.len(), 2);
        assert_eq!(model.materials[0].name, "Red");
        assert_eq!(model.materials[0].base_color[0], 1.0);
        assert!((model.materials[0].roughness - (2.0f32 / 52.0).sqrt()).abs() < 1e-5);
        assert!(model.materials[0].albedo.is_some());
        assert_eq!(model.materials[1].name, "Glass");
        assert!(model.materials[1].blend);
        assert!((model.materials[1].base_color[3] - 0.5).abs() < 1e-5);
        assert_eq!(model.materials[1].emissive, [0.1, 0.2, 0.3]);
        assert!(model.mesh.vertices.iter().all(|v| (v.normal[2].abs() - 1.0).abs() < 1e-4));

        // Companion files must include test.mtl and albedo.png, never ../escape.mtl.
        let companions = obj_companion_files(&obj_path);
        assert_eq!(companions.len(), 2);
        assert!(companions.iter().any(|p| p.ends_with("test.mtl")));
        assert!(companions.iter().any(|p| p.ends_with("albedo.png")));

        // Traversal check directly.
        assert!(resolve_contained(&dir, "../escape.mtl").is_none());
        assert!(resolve_contained(&dir, "/etc/passwd").is_none());
        assert!(resolve_contained(&dir, "C:\\Windows\\win.ini").is_none());

        let summaries = obj_material_summaries(&obj_path).unwrap();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].textures, [("Base Color", 0)]);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
