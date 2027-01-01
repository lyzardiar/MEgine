//! ECS extraction and small math helpers for `Terrain3D`.

use super::{Terrain3D, TerrainFoliageMeshes3D, TerrainRuntimeTextures3D};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Entity, SceneHierarchy, WorldTransform};

#[derive(Clone, Debug)]
pub struct ExtractedTerrain3D {
    pub entity: Entity,
    pub model: Mat4,
    pub terrain: Terrain3D,
    pub runtime_textures: TerrainRuntimeTextures3D,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_terrains(
    out: &mut crate::ExtractedScene,
    mut authority: Option<&mut crate::ExtractedScene>,
    query: &me_ecs::Query<'_, '_, (Entity, &'static Terrain3D, &'static WorldTransform, Option<&'static TerrainRuntimeTextures3D>, Option<&'static TerrainFoliageMeshes3D>)>,
    hierarchy: &SceneHierarchy,
    display: Option<&RuntimeDisplayTransforms>,
) {
    out.terrains.clear();
    if let Some(scene) = authority.as_mut() { scene.terrains.clear(); }
    for (entity, terrain, wt, tex, foliage_meshes) in query.iter() {
        if !terrain.enabled || !hierarchy.is_active(entity) { continue; }
        let sanitized = terrain.sanitized();
        let disp_mat = crate::display_transform(display, entity, wt).to_mat4();
        let auth_mat = wt.to_mat4();
        let rt = tex.copied().unwrap_or_default();
        if !sanitized.foliage_instances.is_empty() && !sanitized.foliage_prototypes.is_empty() {
            for inst in &sanitized.foliage_instances {
                let Some(proto) = sanitized.foliage_prototypes.get(inst.prototype_index as usize) else { continue; };
                let mesh_id = foliage_meshes
                    .and_then(|fm| fm.mesh_ids.get(inst.prototype_index as usize).copied())
                    .filter(|&id| id != u32::MAX)
                    .unwrap_or(proto.builtin_mesh_id);
                let [lx, lz] = inst.local_xz;
                if !lx.is_finite() || !lz.is_finite() || !inst.scale.is_finite() || !inst.yaw_rad.is_finite() || !inst.wind_phase.is_finite() {
                    continue;
                }
                let ly = sanitized.sample_height_local(lx, lz);
                let rot = if proto.align_to_normal {
                    Quat::from_rotation_arc(Vec3::Y, sanitized.sample_normal_local(lx, lz)) * Quat::from_rotation_y(inst.yaw_rad)
                } else {
                    Quat::from_rotation_y(inst.yaw_rad)
                };
                let s = inst.scale.clamp(0.05, 32.0);
                let local = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, Vec3::new(lx, ly, lz));
                let draw = crate::ExtractedMeshDraw {
                    entity,
                    stable_id: None,
                    dynamic_occlusion: false,
                    static_occlusion: false,
                    mesh_id,
                    model: disp_mat * local,
                    base_color: [proto.base_color[0], proto.base_color[1], proto.base_color[2], 1.0],
                    metallic_roughness_model: [0.0, 0.82, 0.0, 0.0],
                    emissive: [0.0; 4],
                    uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
                    render_flags: [if sanitized.receive_shadows { 1.0 } else { 0.0 }, 1.0, if sanitized.cast_shadows { 1.0 } else { 0.0 }, 0.0],
                    tex_extra: [0.0; 4],
                    wind_sway: [proto.bend_amplitude, proto.flutter_amplitude, 0.0, inst.wind_phase],
                    clearcoat_aniso: [0.0; 4],
                    subsurface_color: [0.0; 4],
                    subsurface_params: [0.0; 4],
                    #[cfg(all(feature = "anim", feature = "assets"))]
                    skin: None,
                    morph_weights: Vec::new(),
                    custom_params: [[0.0; 4]; 4],
                };
                if let Some(scene) = authority.as_mut() {
                    scene.draws.push(crate::ExtractedMeshDraw { model: auth_mat * local, ..draw.clone() });
                }
                out.draws.push(draw);
            }
        }
        if let Some(scene) = authority.as_mut() {
            scene.terrains.push(ExtractedTerrain3D { entity, model: auth_mat, terrain: sanitized.clone(), runtime_textures: rt });
        }
        out.terrains.push(ExtractedTerrain3D { entity, model: disp_mat, terrain: sanitized, runtime_textures: rt });
    }
}

pub(crate) fn normalize_splat_f32(w: [f32; 4]) -> [u8; 4] {
    let clamped = w.map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 });
    let sum = clamped[0] + clamped[1] + clamped[2] + clamped[3];
    if sum <= 1e-6 { return [255, 0, 0, 0]; }
    let mut bytes = [0u8; 4];
    let mut rem = 255i32;
    let mut max_i = 0usize;
    for i in 0..4 {
        let v = ((clamped[i] / sum) * 255.0).round() as i32;
        bytes[i] = v.clamp(0, 255) as u8;
        rem -= bytes[i] as i32;
        if clamped[i] > clamped[max_i] { max_i = i; }
    }
    bytes[max_i] = (bytes[max_i] as i32 + rem).clamp(0, 255) as u8;
    bytes
}

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash2(ix: i32, iz: i32) -> f32 {
    let mut n = (ix.wrapping_mul(374761393) ^ iz.wrapping_mul(668265263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 32767.5 - 1.0
}

fn value_noise(x: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2(ix, iz);
    let b = hash2(ix + 1, iz);
    let c = hash2(ix, iz + 1);
    let d = hash2(ix + 1, iz + 1);
    (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v
}

pub(crate) fn fbm2(x: f32, z: f32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    for _ in 0..4 {
        sum += value_noise(x * freq, z * freq) * amp;
        freq *= 2.03;
        amp *= 0.5;
    }
    sum
}

pub(crate) fn intersect_aabb(ro: Vec3, rd: Vec3, bmin: Vec3, bmax: Vec3) -> Option<(f32, f32)> {
    let mut tmin = 0.0f32;
    let mut tmax = f32::INFINITY;
    for axis in 0..3 {
        let o = ro[axis];
        let d = rd[axis];
        if d.abs() < 1e-6 {
            if o < bmin[axis] || o > bmax[axis] { return None; }
        } else {
            let inv_d = 1.0 / d;
            let mut t1 = (bmin[axis] - o) * inv_d;
            let mut t2 = (bmax[axis] - o) * inv_d;
            if t1 > t2 { std::mem::swap(&mut t1, &mut t2); }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax { return None; }
        }
    }
    Some((tmin, tmax))
}
