//! Convert parsed FBX AST nodes into `CookedGltfModel` (geometry, materials, skin, animations).

use super::FbxNode;
use crate::AssetError;
use crate::cooker::{compute_mesh_bounds, compute_uv_tangents};
use crate::gltf_skin::{
    CookedGltfModel, GltfMaterialSection, GltfMaterialSummary, ModelMaterial, valid_mesh,
};
use me_base::{CookedMesh, CookedVertex, Mat4};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub(super) struct FbxIndex<'a> {
    geometries: Vec<(i64, &'a FbxNode)>,
    materials: HashMap<i64, ModelMaterial>,
    material_order: Vec<i64>,
    pub(super) models: HashMap<i64, ModelInfo>,
    pub(super) clusters: HashMap<i64, ClusterInfo>,
    pub(super) anim_stacks: Vec<(i64, String)>,
    anim_curve_nodes: HashMap<i64, String>,
    pub(super) anim_curves: HashMap<i64, (Vec<i64>, Vec<f64>)>,
    pub(super) oo_children: HashMap<i64, Vec<i64>>,
    pub(super) oo_parents: HashMap<i64, Vec<i64>>,
    pub(super) op_links: Vec<(i64, i64, String)>,
}

pub(super) struct ModelInfo {
    pub(super) name: String,
    pub(super) translation: [f32; 3],
    pub(super) rotation_deg: [f32; 3],
    pub(super) scale: [f32; 3],
}

pub(super) struct ClusterInfo {
    pub(super) indexes: Vec<i32>,
    pub(super) weights: Vec<f64>,
    pub(super) transform_link: Mat4,
}

pub(super) fn material_summaries(nodes: &[FbxNode]) -> Vec<GltfMaterialSummary> {
    let idx = index_nodes(nodes);
    idx.material_order
        .iter()
        .filter_map(|id| idx.materials.get(id))
        .map(|m| GltfMaterialSummary {
            name: m.name.clone(),
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            double_sided: m.double_sided,
            transparent: m.blend,
            alpha_cutoff: m.alpha_cutoff,
            normal_scale: 1.0,
            textures: Vec::new(),
        })
        .collect()
}

pub(super) fn build_model(nodes: &[FbxNode]) -> Result<CookedGltfModel, AssetError> {
    let idx = index_nodes(nodes);
    let mut vertices: Vec<CookedVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut ctrl_of_vert: Vec<(i64, usize)> = Vec::new();
    let mut sections: Vec<GltfMaterialSection> = Vec::new();
    let mut mat_list: Vec<ModelMaterial> = Vec::new();
    let mut mat_slot_by_id: HashMap<i64, u32> = HashMap::new();

    for &(geom_id, geom) in &idx.geometries {
        let model_id = idx
            .oo_parents
            .get(&geom_id)
            .and_then(|ps| ps.iter().copied().find(|p| idx.models.contains_key(p)));
        let bound_mats: Vec<i64> = model_id
            .and_then(|mid| idx.oo_children.get(&mid))
            .map(|kids| kids.iter().copied().filter(|k| idx.materials.contains_key(k)).collect())
            .unwrap_or_default();
        extract_geometry(
            geom_id, geom, &bound_mats, &idx.materials,
            &mut vertices, &mut indices, &mut ctrl_of_vert,
            &mut sections, &mut mat_list, &mut mat_slot_by_id,
        )?;
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(AssetError::Gltf("FBX contains no triangle geometry".into()));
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
    let mesh = CookedMesh { vertices, indices, aabb_min, aabb_max, sphere_center, sphere_radius };
    if !valid_mesh(&mesh) {
        return Err(AssetError::Gltf("invalid FBX geometry or bounds".into()));
    }

    let skin = super::skin::build_skin(&idx, &ctrl_of_vert);
    let (material, materials, sections) = if mat_list.len() <= 1 {
        (mat_list.pop().unwrap_or_default(), Vec::new(), Vec::new())
    } else {
        (mat_list[0].clone(), mat_list, sections)
    };

    Ok(CookedGltfModel {
        material,
        materials,
        sections,
        mesh,
        skin,
        warnings: Vec::new(),
        morph_targets: Vec::new(),
        morph_default_weights: Vec::new(),
    })
}

fn index_nodes(nodes: &[FbxNode]) -> FbxIndex<'_> {
    let mut idx = FbxIndex::default();
    if let Some(objects) = nodes.iter().find(|n| n.name == "Objects") {
        for obj in &objects.children {
            let id = obj.props.first().and_then(|p| p.as_i64()).unwrap_or(0);
            let raw_name = obj.props.get(1).and_then(|p| p.as_str()).unwrap_or("");
            let name = strip_fbx_name(raw_name);
            let kind = obj.props.get(2).and_then(|p| p.as_str()).unwrap_or("");
            match obj.name.as_str() {
                "Geometry" => idx.geometries.push((id, obj)),
                "Material" => {
                    idx.materials.insert(id, parse_material(name, obj));
                    idx.material_order.push(id);
                }
                "Model" => {
                    let (t, r, s) = parse_model_trs(obj);
                    idx.models.insert(id, ModelInfo { name, translation: t, rotation_deg: r, scale: s });
                }
                "Deformer" if kind.eq_ignore_ascii_case("Cluster") => {
                    let indexes = obj.child("Indexes").and_then(|n| n.props.first()).and_then(|p| p.to_i32_vec()).unwrap_or_default();
                    let weights = obj.child("Weights").and_then(|n| n.props.first()).and_then(|p| p.to_f64_vec()).unwrap_or_default();
                    let mat_vals = obj.child("TransformLink").and_then(|n| n.props.first()).and_then(|p| p.to_f64_vec()).unwrap_or_default();
                    let transform_link = if mat_vals.len() == 16 {
                        Mat4::from_cols_array(&std::array::from_fn(|i| mat_vals[i] as f32))
                    } else {
                        Mat4::IDENTITY
                    };
                    idx.clusters.insert(id, ClusterInfo { indexes, weights, transform_link });
                }
                "AnimationStack" => idx.anim_stacks.push((id, name)),
                "AnimationCurveNode" => { idx.anim_curve_nodes.insert(id, name); }
                "AnimationCurve" => {
                    let times = obj.child("KeyTime").and_then(|n| n.props.first()).and_then(|p| p.to_i64_vec()).unwrap_or_default();
                    let vals = obj.child("KeyValueFloat").and_then(|n| n.props.first()).and_then(|p| p.to_f64_vec()).unwrap_or_default();
                    idx.anim_curves.insert(id, (times, vals));
                }
                _ => {}
            }
        }
    }
    if let Some(conns) = nodes.iter().find(|n| n.name == "Connections") {
        for c in conns.children_named("C") {
            let ctype = c.props.first().and_then(|p| p.as_str()).unwrap_or("");
            let (Some(child), Some(parent)) = (
                c.props.get(1).and_then(|p| p.as_i64()),
                c.props.get(2).and_then(|p| p.as_i64()),
            ) else { continue };
            if ctype == "OO" {
                idx.oo_children.entry(parent).or_default().push(child);
                idx.oo_parents.entry(child).or_default().push(parent);
            } else if ctype == "OP" {
                let prop = c.props.get(3).and_then(|p| p.as_str()).unwrap_or("").to_owned();
                idx.op_links.push((child, parent, prop));
            }
        }
    }
    idx
}

#[allow(clippy::too_many_arguments)]
fn extract_geometry(
    geom_id: i64,
    geom: &FbxNode,
    bound_mats: &[i64],
    materials: &HashMap<i64, ModelMaterial>,
    out_verts: &mut Vec<CookedVertex>,
    out_indices: &mut Vec<u32>,
    out_ctrl: &mut Vec<(i64, usize)>,
    sections: &mut Vec<GltfMaterialSection>,
    mat_list: &mut Vec<ModelMaterial>,
    mat_slot_by_id: &mut HashMap<i64, u32>,
) -> Result<(), AssetError> {
    let raw_verts = geom.child("Vertices").and_then(|n| n.props.first()).and_then(|p| p.to_f64_vec()).unwrap_or_default();
    let poly_idx = geom.child("PolygonVertexIndex").and_then(|n| n.props.first()).and_then(|p| p.to_i32_vec()).unwrap_or_default();
    if raw_verts.len() < 3 || poly_idx.is_empty() {
        return Ok(());
    }
    let positions: Vec<[f32; 3]> = raw_verts.chunks_exact(3).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect();
    let nrm_layer = read_vec_layer(geom.child("LayerElementNormal"), "Normals", "NormalsIndex", 3);
    let uv_layer = read_vec_layer(geom.child("LayerElementUV"), "UV", "UVIndex", 2);
    let mat_layer = read_mat_layer(geom.child("LayerElementMaterial"));

    let mut tris_by_mat: BTreeMap<i64, Vec<[(usize, usize); 3]>> = BTreeMap::new();
    let mut poly: Vec<(usize, usize)> = Vec::new();
    let mut poly_id = 0usize;
    for (pv, &raw_i) in poly_idx.iter().enumerate() {
        let end_poly = raw_i < 0;
        let ctrl = if end_poly { (!raw_i) as usize } else { raw_i as usize };
        if ctrl < positions.len() {
            poly.push((ctrl, pv));
        }
        if end_poly {
            let local_mat = mat_layer.as_ref().map(|m| m.get(poly_id)).unwrap_or(0).max(0) as usize;
            let mat_id = bound_mats.get(local_mat).copied().unwrap_or(0);
            if poly.len() >= 3 {
                let bucket = tris_by_mat.entry(mat_id).or_default();
                for k in 1..poly.len() - 1 {
                    bucket.push([poly[0], poly[k], poly[k + 1]]);
                }
            }
            poly.clear();
            poly_id += 1;
        }
    }

    let smooth = if nrm_layer.is_none() {
        let mut acc = vec![[0.0f32; 3]; positions.len()];
        for tris in tris_by_mat.values() {
            for t in tris {
                let (p0, p1, p2) = (positions[t[0].0], positions[t[1].0], positions[t[2].0]);
                let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                for &(c, _) in t {
                    acc[c][0] += n[0]; acc[c][1] += n[1]; acc[c][2] += n[2];
                }
            }
        }
        acc.into_iter().map(norm3).collect()
    } else {
        Vec::new()
    };

    for (mat_id, tris) in tris_by_mat {
        if tris.is_empty() { continue; }
        let slot = *mat_slot_by_id.entry(mat_id).or_insert_with(|| {
            let s = mat_list.len() as u32;
            let mat = materials.get(&mat_id).cloned().unwrap_or_else(|| ModelMaterial {
                name: "Default FBX material".into(), metallic: 0.0, roughness: 0.8, ..ModelMaterial::default()
            });
            mat_list.push(mat);
            s
        });
        let first_index = out_indices.len() as u32;
        for tri in tris {
            for (ctrl, pv) in tri {
                let normal = nrm_layer
                    .as_ref()
                    .and_then(|l| l.sample(ctrl, pv))
                    .map(|v| norm3([v[0] as f32, v[1] as f32, v[2] as f32]))
                    .unwrap_or_else(|| smooth.get(ctrl).copied().unwrap_or([0.0, 1.0, 0.0]));
                let uv = uv_layer
                    .as_ref()
                    .and_then(|l| l.sample(ctrl, pv))
                    .map(|v| [v[0] as f32, v[1] as f32])
                    .unwrap_or([0.0, 0.0]);
                let id = u32::try_from(out_verts.len()).map_err(|_| AssetError::Gltf("FBX vertex overflow".into()))?;
                out_verts.push(CookedVertex { position: positions[ctrl], normal, uv, tangent: [1.0, 0.0, 0.0, 1.0] });
                out_ctrl.push((geom_id, ctrl));
                out_indices.push(id);
            }
        }
        sections.push(GltfMaterialSection { first_index, index_count: out_indices.len() as u32 - first_index, material_slot: slot });
    }
    Ok(())
}

struct VecLayer {
    mapping: String,
    data: Vec<f64>,
    indices: Option<Vec<i32>>,
    stride: usize,
}

impl VecLayer {
    fn sample(&self, ctrl: usize, pv: usize) -> Option<&[f64]> {
        let raw_idx = if self.mapping == "ByControlPoint" { ctrl } else if self.mapping == "AllSame" { 0 } else { pv };
        let idx = match &self.indices {
            Some(map) => usize::try_from(*map.get(raw_idx)?).ok()?,
            None => raw_idx,
        };
        let start = idx.checked_mul(self.stride)?;
        let end = start.checked_add(self.stride)?;
        self.data.get(start..end)
    }
}

fn read_vec_layer(node: Option<&FbxNode>, data_name: &str, idx_name: &str, stride: usize) -> Option<VecLayer> {
    let n = node?;
    let mapping = n.child("MappingInformationType").and_then(|c| c.props.first()).and_then(|p| p.as_str()).unwrap_or("ByPolygonVertex").to_owned();
    let reference = n.child("ReferenceInformationType").and_then(|c| c.props.first()).and_then(|p| p.as_str()).unwrap_or("Direct");
    let data = n.child(data_name)?.props.first()?.to_f64_vec()?;
    let indices = if reference == "IndexToDirect" {
        n.child(idx_name).and_then(|c| c.props.first()).and_then(|p| p.to_i32_vec())
    } else { None };
    Some(VecLayer { mapping, data, indices, stride })
}

struct MatLayer {
    all_same: bool,
    data: Vec<i32>,
}

impl MatLayer {
    fn get(&self, poly_id: usize) -> i32 {
        if self.all_same { self.data.first().copied().unwrap_or(0) } else { self.data.get(poly_id).copied().unwrap_or(0) }
    }
}

fn read_mat_layer(node: Option<&FbxNode>) -> Option<MatLayer> {
    let n = node?;
    let mapping = n.child("MappingInformationType").and_then(|c| c.props.first()).and_then(|p| p.as_str()).unwrap_or("AllSame");
    let data = n.child("Materials")?.props.first()?.to_i32_vec()?;
    Some(MatLayer { all_same: mapping == "AllSame", data })
}

fn parse_material(name: String, node: &FbxNode) -> ModelMaterial {
    let mut mat = ModelMaterial { name, metallic: 0.0, roughness: 0.8, ..ModelMaterial::default() };
    let Some(props) = node.child("Properties70") else { return mat };
    for p in props.children_named("P") {
        let key = p.props.first().and_then(|v| v.as_str()).unwrap_or("");
        let f = |i: usize| p.props.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        match key {
            "DiffuseColor" | "Diffuse" => mat.base_color = [f(4).clamp(0.0, 1.0), f(5).clamp(0.0, 1.0), f(6).clamp(0.0, 1.0), mat.base_color[3]],
            "EmissiveColor" | "Emissive" => mat.emissive = [f(4).max(0.0), f(5).max(0.0), f(6).max(0.0)],
            "Roughness" => mat.roughness = f(4).clamp(0.04, 1.0),
            "Metallic" | "ReflectionFactor" => mat.metallic = f(4).clamp(0.0, 1.0),
            "Opacity" => { let a = f(4).clamp(0.0, 1.0); mat.base_color[3] = a; mat.blend = a < 0.999; }
            "TransparencyFactor" => { let a = (1.0 - f(4)).clamp(0.0, 1.0); mat.base_color[3] = a; mat.blend = a < 0.999; }
            _ => {}
        }
    }
    mat
}

fn parse_model_trs(node: &FbxNode) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (mut t, mut r, mut s) = ([0.0; 3], [0.0; 3], [1.0; 3]);
    let Some(props) = node.child("Properties70") else { return (t, r, s) };
    for p in props.children_named("P") {
        let key = p.props.first().and_then(|v| v.as_str()).unwrap_or("");
        let f = |i: usize| p.props.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        match key {
            "Lcl Translation" => t = [f(4), f(5), f(6)],
            "Lcl Rotation" => r = [f(4), f(5), f(6)],
            "Lcl Scaling" => s = [f(4), f(5), f(6)],
            _ => {}
        }
    }
    (t, r, s)
}

fn strip_fbx_name(raw: &str) -> String {
    raw.split("\x00\x01").next().unwrap_or(raw).split("::").last().unwrap_or(raw).to_owned()
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-6 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0, 1.0, 0.0] }
}
