//! Pure-Rust general UV2 unwrapper, flat triangle BVH, multi-bounce indirect GI
//! lightmap baker, and `MELM01` binary atlas codec.

pub mod bvh;
mod gi_post;
pub mod gi_trace;
pub mod uv2_unwrap;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Magic header for serialized `MELM01` lightmap atlas binaries.
pub const MELM01_MAGIC: [u8; 8] = *b"MELM01\0\0";

/// Maximum atlas resolution accepted by `decode_melm01`.
pub const MAX_LIGHTMAP_RESOLUTION: u32 = 2048;

/// Maximum atlas slices accepted by `decode_melm01`.
pub const MAX_LIGHTMAP_SLICES: usize = 16;

/// Lighting terms stored inside a baked lightmap atlas.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Default,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum LightmapBakeMode {
    /// Stores sky occlusion, direct emissive gather, and multi-bounce indirect GI.
    #[default]
    IndirectOnly,
    /// Stores direct lighting plus all indirect GI terms.
    FullBaked,
}

/// Configuration for `bake_scene_lightmaps`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightmapBakeSettings {
    pub resolution: u32,
    pub max_slices: u32,
    pub texels_per_unit: f32,
    pub chart_padding: u32,
    pub bounces: u32,
    pub hemisphere_samples: u32,
    pub indirect_boost: f32,
    pub sky_intensity: f32,
    pub denoise: bool,
    pub mode: LightmapBakeMode,
}

impl Default for LightmapBakeSettings {
    fn default() -> Self {
        Self {
            resolution: 256,
            max_slices: 4,
            texels_per_unit: 8.0,
            chart_padding: 3,
            bounces: 2,
            hemisphere_samples: 64,
            indirect_boost: 1.0,
            sky_intensity: 1.0,
            denoise: true,
            mode: LightmapBakeMode::IndirectOnly,
        }
    }
}

impl LightmapBakeSettings {
    /// Returns a copy with all fields clamped to supported bounds.
    pub fn sanitized(&self) -> Self {
        let clamped_res = self.resolution.clamp(32, 1024);
        let resolution = if clamped_res.is_power_of_two() {
            clamped_res
        } else {
            clamped_res.next_power_of_two().min(1024)
        };
        let texels_per_unit = if self.texels_per_unit.is_finite() {
            self.texels_per_unit.clamp(0.5, 64.0)
        } else {
            8.0
        };
        let indirect_boost = if self.indirect_boost.is_finite() {
            self.indirect_boost.clamp(0.0, 8.0)
        } else {
            1.0
        };
        let sky_intensity = if self.sky_intensity.is_finite() {
            self.sky_intensity.clamp(0.0, 8.0)
        } else {
            1.0
        };
        Self {
            resolution,
            max_slices: self.max_slices.clamp(1, 16),
            texels_per_unit,
            chart_padding: self.chart_padding.clamp(1, 8),
            bounces: self.bounces.clamp(0, 4),
            hemisphere_samples: self.hemisphere_samples.clamp(8, 512),
            indirect_boost,
            sky_intensity,
            denoise: self.denoise,
            mode: self.mode,
        }
    }
}

/// Static mesh geometry and material properties supplied to the lightmap baker.
#[derive(Clone, Debug)]
pub struct BakeMeshInput {
    pub stable_id: u64,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub world_matrix: glam::Mat4,
    pub albedo: [f32; 3],
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub receive_lightmap: bool,
}

/// Light primitive types evaluated during baking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BakeLightKind {
    Directional {
        direction: [f32; 3],
    },
    Point {
        position: [f32; 3],
        range: f32,
    },
    Spot {
        position: [f32; 3],
        direction: [f32; 3],
        range: f32,
        inner_cos: f32,
        outer_cos: f32,
    },
}

/// Analytic light description for direct and bounce lighting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BakeLightInput {
    pub kind: BakeLightKind,
    pub color: [f32; 3],
    pub intensity: f32,
    pub cast_shadows: bool,
}

/// Sky and ambient environment lighting for miss rays.
#[derive(Clone, Debug)]
pub struct BakeSkyInput {
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,
    pub procedural: Option<crate::sky::ProceduralSkySettings>,
    pub sun_direction: [f32; 3],
}

/// Full static scene snapshot consumed by `bake_scene_lightmaps`.
#[derive(Clone, Debug)]
pub struct BakeSceneInput {
    pub meshes: Vec<BakeMeshInput>,
    pub lights: Vec<BakeLightInput>,
    pub sky: BakeSkyInput,
}

/// Shared progress and cooperative cancellation handle for a bake job.
#[derive(Debug)]
pub struct BakeProgress {
    pub completed_steps: AtomicU32,
    pub total_steps: AtomicU32,
    pub cancelled: AtomicBool,
}

impl Default for BakeProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl BakeProgress {
    pub fn new() -> Self {
        Self {
            completed_steps: AtomicU32::new(0),
            total_steps: AtomicU32::new(0),
            cancelled: AtomicBool::new(false),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn fraction(&self) -> f32 {
        let total = self.total_steps.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        let completed = self.completed_steps.load(Ordering::Relaxed);
        (completed as f32 / total as f32).clamp(0.0, 1.0)
    }

    pub(crate) fn set_total(&self, total: u32) {
        self.total_steps.store(total, Ordering::Relaxed);
        self.completed_steps.store(0, Ordering::Relaxed);
    }

    pub(crate) fn advance(&self, delta: u32) {
        self.completed_steps.fetch_add(delta, Ordering::Relaxed);
    }
}

/// Per-entity UV2 remapping and slice assignment inside a `BakedLightmapAtlas`.
#[derive(
    Clone, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct BakedEntityLightmap {
    pub stable_id: u64,
    pub slice: u32,
    pub uv_scale_offset: [f32; 4],
    pub source_vertex_count: u32,
    pub remap_source_vertices: Vec<u32>,
    pub indices: Vec<u32>,
    pub uv2: Vec<[f32; 2]>,
}

/// Baked multi-slice `Rgba16Float` lightmap atlas with entity UV2 mappings.
#[derive(
    Clone, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct BakedLightmapAtlas {
    pub resolution: u32,
    pub mode: LightmapBakeMode,
    pub slices_rgba16f: Vec<Vec<u16>>,
    pub entities: Vec<BakedEntityLightmap>,
}

/// Converts an IEEE-754 `f32` to IEEE-754 binary16 (`u16`) with round-to-nearest-even.
#[inline]
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;

    if exp == 0xff {
        return if mant != 0 { sign | 0x7e00 } else { sign | 0x7c00 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let mant_full = mant | 0x0080_0000;
        let shift = (14 - half_exp) as u32;
        let mut half_mant = mant_full >> shift;
        let rem = mant_full & ((1u32 << shift) - 1);
        let half = 1u32 << (shift - 1);
        if rem > half || (rem == half && (half_mant & 1) != 0) {
            half_mant += 1;
        }
        return sign | (half_mant as u16);
    }
    let round_bit = mant & 0x1000;
    let sticky = mant & 0x0fff;
    let mut half = ((half_exp as u32) << 10) | (mant >> 13);
    if round_bit != 0 && (sticky != 0 || (half & 1) != 0) {
        half += 1;
    }
    sign | (half as u16)
}

/// Converts an IEEE-754 binary16 (`u16`) value back to `f32`.
#[inline]
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let mant = (bits & 0x03ff) as u32;

    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut e: i32 = -14;
        let mut m = mant;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03ff;
        let f_exp = ((e + 127) as u32) << 23;
        return f32::from_bits(sign | f_exp | (m << 13));
    }
    if exp == 31 {
        let f_mant = if mant == 0 { 0 } else { (mant << 13) | 0x0040_0000 };
        return f32::from_bits(sign | 0x7f80_0000 | f_mant);
    }
    f32::from_bits(sign | ((exp + 112) << 23) | (mant << 13))
}

fn validate_atlas(atlas: &BakedLightmapAtlas) -> Result<(), String> {
    let res = atlas.resolution;
    if res == 0 || !res.is_power_of_two() || res > MAX_LIGHTMAP_RESOLUTION {
        return Err(format!("invalid lightmap resolution {res}: expected power of two in 1..={MAX_LIGHTMAP_RESOLUTION}"));
    }
    if atlas.slices_rgba16f.len() > MAX_LIGHTMAP_SLICES {
        return Err(format!("too many lightmap slices: {} > {MAX_LIGHTMAP_SLICES}", atlas.slices_rgba16f.len()));
    }
    let expected_len = (res as usize)
        .checked_mul(res as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "lightmap slice byte size overflow".to_owned())?;
    for (idx, slice) in atlas.slices_rgba16f.iter().enumerate() {
        if slice.len() != expected_len {
            return Err(format!(
                "lightmap slice {idx} has {} half-floats, expected {expected_len}",
                slice.len()
            ));
        }
    }
    let slice_count = atlas.slices_rgba16f.len();
    for (idx, entity) in atlas.entities.iter().enumerate() {
        if (entity.slice as usize) >= slice_count {
            return Err(format!(
                "entity {idx} references slice {} outside 0..{slice_count}",
                entity.slice
            ));
        }
        if entity.uv_scale_offset.iter().any(|v| !v.is_finite()) {
            return Err(format!("entity {idx} has non-finite uv_scale_offset"));
        }
        if entity.remap_source_vertices.len() != entity.uv2.len() {
            return Err(format!(
                "entity {idx} remap length ({}) does not match uv2 length ({})",
                entity.remap_source_vertices.len(),
                entity.uv2.len()
            ));
        }
        for (v_idx, uv) in entity.uv2.iter().enumerate() {
            if !uv[0].is_finite() || !uv[1].is_finite() {
                return Err(format!("entity {idx} uv2[{v_idx}] contains non-finite value"));
            }
        }
        let src_count = entity.source_vertex_count;
        for (v_idx, &src) in entity.remap_source_vertices.iter().enumerate() {
            if src >= src_count {
                return Err(format!(
                    "entity {idx} remap vertex {v_idx} points to {src} >= source_vertex_count {src_count}"
                ));
            }
        }
        if entity.indices.len() % 3 != 0 {
            return Err(format!("entity {idx} index count {} is not divisible by 3", entity.indices.len()));
        }
        let out_count = entity.remap_source_vertices.len();
        for (i_idx, &v) in entity.indices.iter().enumerate() {
            if (v as usize) >= out_count {
                return Err(format!(
                    "entity {idx} index {i_idx} points to {v} >= output vertex count {out_count}"
                ));
            }
        }
    }
    Ok(())
}

/// Encodes a `BakedLightmapAtlas` into the validated `MELM01` binary format.
pub fn encode_melm01(atlas: &BakedLightmapAtlas) -> Result<Vec<u8>, String> {
    validate_atlas(atlas)?;
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(atlas)
        .map_err(|err| format!("failed to serialize MELM01 payload: {err}"))?;
    let mut out = Vec::with_capacity(MELM01_MAGIC.len() + payload.len());
    out.extend_from_slice(&MELM01_MAGIC);
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decodes and strictly validates a `MELM01` binary buffer.
pub fn decode_melm01(bytes: &[u8]) -> Result<BakedLightmapAtlas, String> {
    if bytes.len() < MELM01_MAGIC.len() {
        return Err("MELM01 buffer too short for header".to_owned());
    }
    if bytes[..MELM01_MAGIC.len()] != MELM01_MAGIC {
        return Err("invalid MELM01 magic header".to_owned());
    }
    let payload = &bytes[MELM01_MAGIC.len()..];
    if payload.is_empty() {
        return Err("MELM01 payload is empty".to_owned());
    }
    let mut aligned = rkyv::util::AlignedVec::<16>::with_capacity(payload.len());
    aligned.extend_from_slice(payload);
    let archived = rkyv::access::<ArchivedBakedLightmapAtlas, rkyv::rancor::Error>(&aligned)
        .map_err(|err| format!("invalid MELM01 archive: {err}"))?;
    let atlas = rkyv::deserialize::<BakedLightmapAtlas, rkyv::rancor::Error>(archived)
        .map_err(|err| format!("failed to deserialize MELM01 atlas: {err}"))?;
    validate_atlas(&atlas)?;
    Ok(atlas)
}

fn validate_mesh_input(mesh_idx: usize, mesh: &BakeMeshInput) -> Result<(), String> {
    if mesh.indices.len() % 3 != 0 {
        return Err(format!("mesh {mesh_idx} index count {} is not a multiple of 3", mesh.indices.len()));
    }
    if !mesh.normals.is_empty() && mesh.normals.len() != mesh.positions.len() {
        return Err(format!(
            "mesh {mesh_idx} normal count ({}) does not match position count ({})",
            mesh.normals.len(),
            mesh.positions.len()
        ));
    }
    let v_count = mesh.positions.len();
    for (i, &vi) in mesh.indices.iter().enumerate() {
        if (vi as usize) >= v_count {
            return Err(format!("mesh {mesh_idx} index {i} ({vi}) out of bounds for {v_count} vertices"));
        }
    }
    Ok(())
}

/// Unwraps UV2 charts, builds the static triangle BVH, and bakes direct + multi-bounce GI.
pub fn bake_scene_lightmaps(
    scene: &BakeSceneInput,
    settings: &LightmapBakeSettings,
    progress: Option<&BakeProgress>,
) -> Result<BakedLightmapAtlas, String> {
    let settings = settings.sanitized();
    if progress.is_some_and(BakeProgress::is_cancelled) {
        return Err("lightmap bake cancelled".to_owned());
    }
    for (idx, mesh) in scene.meshes.iter().enumerate() {
        validate_mesh_input(idx, mesh)?;
    }

    let receiver_indices: Vec<usize> = scene
        .meshes
        .iter()
        .enumerate()
        .filter(|(_, m)| m.receive_lightmap && !m.indices.is_empty() && !m.positions.is_empty())
        .map(|(i, _)| i)
        .collect();

    if receiver_indices.is_empty() {
        return Ok(BakedLightmapAtlas {
            resolution: settings.resolution,
            mode: settings.mode,
            slices_rgba16f: Vec::new(),
            entities: Vec::new(),
        });
    }

    let unwrap_inputs: Vec<uv2_unwrap::SceneMeshRef<'_>> = receiver_indices
        .iter()
        .map(|&idx| {
            let m = &scene.meshes[idx];
            uv2_unwrap::SceneMeshRef {
                positions: &m.positions,
                indices: &m.indices,
                world_matrix: m.world_matrix,
            }
        })
        .collect();

    let unwrapped = uv2_unwrap::unwrap_scene_uv2(
        &unwrap_inputs,
        settings.resolution,
        settings.max_slices,
        settings.texels_per_unit,
        settings.chart_padding,
    )?;

    if progress.is_some_and(BakeProgress::is_cancelled) {
        return Err("lightmap bake cancelled".to_owned());
    }

    let mut receiver_map = vec![None::<usize>; scene.meshes.len()];
    let mut slice_count: usize = 1;
    let mut entities = Vec::with_capacity(receiver_indices.len());
    for (u_idx, (&mesh_idx, uw)) in receiver_indices.iter().zip(unwrapped.into_iter()).enumerate() {
        receiver_map[mesh_idx] = Some(u_idx);
        slice_count = slice_count.max(uw.slice as usize + 1);
        let mesh = &scene.meshes[mesh_idx];
        entities.push(BakedEntityLightmap {
            stable_id: mesh.stable_id,
            slice: uw.slice,
            uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
            source_vertex_count: mesh.positions.len() as u32,
            remap_source_vertices: uw.remap_source_vertices,
            indices: uw.indices,
            uv2: uw.uv2,
        });
    }

    let triangles = gi_post::build_bake_triangles(scene, &receiver_map, &entities);
    let bvh = bvh::BakeBvh::build(triangles);

    let total_steps = (1 + settings.bounces) * (slice_count as u32) * settings.resolution;
    if let Some(p) = progress {
        p.set_total(total_steps.max(1));
    }

    let slices_rgba16f = gi_trace::trace_scene_lightmaps(
        &bvh,
        slice_count,
        &scene.lights,
        &scene.sky,
        &settings,
        progress,
    )?;

    Ok(BakedLightmapAtlas {
        resolution: settings.resolution,
        mode: settings.mode,
        slices_rgba16f,
        entities,
    })
}
