//! Runtime `Terrain3D` heightfield component, 4-layer splat textures, foliage scatter,
//! quadtree LOD selection, live sculpting brushes, and world-space queries/raycasts.

mod brush;
mod extract;
mod quadtree;
#[cfg(test)]
mod tests;

pub use brush::{TerrainBrush3D, TerrainBrushMode, apply_terrain_brush};
pub use extract::ExtractedTerrain3D;
pub(crate) use extract::{extract_terrains, fbm2, intersect_aabb, normalize_splat_f32, smoothstep};
pub use quadtree::{TerrainChunkInstance, build_terrain_patch_mesh, select_terrain_chunks};

use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Component, LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const MIN_TERRAIN_RESOLUTION: u32 = 9;
pub const MAX_TERRAIN_RESOLUTION: u32 = 257;
pub const DEFAULT_TERRAIN_RESOLUTION: u32 = 65;
pub const TERRAIN_LAYER_COUNT: usize = 4;
pub const MAX_TERRAIN_FOLIAGE_INSTANCES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct TerrainLayer3D {
    pub name: String,
    pub albedo_color: [f32; 3],
    pub albedo_path: String,
    pub albedo_guid: Option<AssetGuid>,
    pub normal_path: String,
    pub normal_guid: Option<AssetGuid>,
    pub roughness: f32,
    pub metallic: f32,
    pub tiling: [f32; 2],
    pub height_blend_sharpness: f32,
}

impl TerrainLayer3D {
    pub fn preset(name: &str, albedo_color: [f32; 3], roughness: f32, tiling: f32) -> Self {
        Self {
            name: name.to_string(),
            albedo_color,
            albedo_path: String::new(),
            albedo_guid: None,
            normal_path: String::new(),
            normal_guid: None,
            roughness,
            metallic: 0.0,
            tiling: [tiling, tiling],
            height_blend_sharpness: 0.25,
        }
    }
}

impl Default for TerrainLayer3D {
    fn default() -> Self {
        Self::preset("Grass", [0.24, 0.42, 0.18], 0.88, 16.0)
    }
}

/// Runtime-only resolved GPU material texture array layers for a `Terrain3D`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerrainRuntimeTextures3D {
    pub albedo_layers: [u32; TERRAIN_LAYER_COUNT],
    pub normal_layers: [u32; TERRAIN_LAYER_COUNT],
}

/// Runtime-only resolved mesh IDs for a `Terrain3D`'s foliage prototypes.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainFoliageMeshes3D {
    pub mesh_ids: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct TerrainFoliagePrototype3D {
    pub name: String,
    pub mesh_path: String,
    pub mesh_guid: Option<AssetGuid>,
    pub base_color: [f32; 3],
    pub bend_amplitude: f32,
    pub flutter_amplitude: f32,
    pub min_scale: f32,
    pub max_scale: f32,
    pub max_slope_deg: f32,
    pub align_to_normal: bool,
    pub builtin_mesh_id: u32,
}

impl Default for TerrainFoliagePrototype3D {
    fn default() -> Self {
        Self {
            name: "Shrub".to_string(),
            mesh_path: String::new(),
            mesh_guid: None,
            base_color: [0.22, 0.48, 0.19],
            bend_amplitude: 0.08,
            flutter_amplitude: 0.03,
            min_scale: 0.75,
            max_scale: 1.35,
            max_slope_deg: 38.0,
            align_to_normal: false,
            builtin_mesh_id: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct TerrainFoliageInstance3D {
    pub prototype_index: u16,
    pub local_xz: [f32; 2],
    pub yaw_rad: f32,
    pub scale: f32,
    pub wind_phase: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainRayHit {
    pub world_pos: Vec3,
    pub local_xz: [f32; 2],
    pub normal: Vec3,
    pub distance: f32,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
pub struct Terrain3D {
    pub enabled: bool,
    pub size_x: f32,
    pub size_z: f32,
    pub max_height: f32,
    pub resolution: u32,
    pub max_lod_depth: u32,
    pub lod_distance_scale: f32,
    pub skirt_depth: f32,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
    pub collision_enabled: bool,
    pub revision: u64,
    pub layers: [TerrainLayer3D; TERRAIN_LAYER_COUNT],
    pub heights: Vec<f32>,
    pub splat_weights: Vec<[u8; 4]>,
    pub foliage_prototypes: Vec<TerrainFoliagePrototype3D>,
    pub foliage_instances: Vec<TerrainFoliageInstance3D>,
}

impl Default for Terrain3D {
    fn default() -> Self {
        Self {
            enabled: true,
            size_x: 64.0,
            size_z: 64.0,
            max_height: 24.0,
            resolution: DEFAULT_TERRAIN_RESOLUTION,
            max_lod_depth: 3,
            lod_distance_scale: 1.6,
            skirt_depth: 1.5,
            cast_shadows: true,
            receive_shadows: true,
            collision_enabled: true,
            revision: 1,
            layers: [
                TerrainLayer3D::preset("Grass", [0.24, 0.42, 0.18], 0.88, 16.0),
                TerrainLayer3D::preset("Rock", [0.38, 0.36, 0.34], 0.90, 12.0),
                TerrainLayer3D::preset("Dirt", [0.40, 0.29, 0.19], 0.92, 14.0),
                TerrainLayer3D::preset("Snow", [0.84, 0.88, 0.92], 0.72, 10.0),
            ],
            heights: Vec::new(),
            splat_weights: Vec::new(),
            foliage_prototypes: Vec::new(),
            foliage_instances: Vec::new(),
        }
    }
}

impl Terrain3D {
    pub fn sanitized(&self) -> Self {
        let mut out = self.clone();
        out.size_x = if out.size_x.is_finite() { out.size_x.clamp(4.0, 2048.0) } else { 64.0 };
        out.size_z = if out.size_z.is_finite() { out.size_z.clamp(4.0, 2048.0) } else { 64.0 };
        out.max_height = if out.max_height.is_finite() { out.max_height.clamp(0.1, 512.0) } else { 24.0 };
        out.resolution = out.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        out.max_lod_depth = out.max_lod_depth.min(5);
        out.lod_distance_scale = if out.lod_distance_scale.is_finite() { out.lod_distance_scale.clamp(0.25, 16.0) } else { 1.6 };
        out.skirt_depth = if out.skirt_depth.is_finite() { out.skirt_depth.clamp(0.0, 16.0) } else { 1.5 };
        for layer in &mut out.layers {
            layer.roughness = if layer.roughness.is_finite() { layer.roughness.clamp(0.04, 1.0) } else { 0.85 };
            layer.metallic = if layer.metallic.is_finite() { layer.metallic.clamp(0.0, 1.0) } else { 0.0 };
            layer.tiling[0] = if layer.tiling[0].is_finite() { layer.tiling[0].clamp(0.1, 512.0) } else { 16.0 };
            layer.tiling[1] = if layer.tiling[1].is_finite() { layer.tiling[1].clamp(0.1, 512.0) } else { 16.0 };
            layer.height_blend_sharpness = if layer.height_blend_sharpness.is_finite() {
                layer.height_blend_sharpness.clamp(0.01, 1.0)
            } else {
                0.25
            };
        }
        out.foliage_instances.truncate(MAX_TERRAIN_FOLIAGE_INSTANCES);
        out.revision = out.revision.max(1);
        out
    }

    pub fn grid_len(&self) -> usize {
        let r = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION) as usize;
        r * r
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.saturating_add(1).max(1);
    }

    pub fn ensure_buffers(&mut self) {
        self.resolution = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        let len = self.grid_len();
        if self.heights.len() != len {
            self.heights.resize(len, 0.0);
        }
        if self.splat_weights.len() != len {
            self.splat_weights.resize(len, [255, 0, 0, 0]);
        }
    }

    pub fn resize_resolution(&mut self, new_res: u32) {
        let target = new_res.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        if target == self.resolution && self.heights.len() == (target * target) as usize {
            return;
        }
        let old = self.sanitized();
        let mut next_h = vec![0.0f32; (target * target) as usize];
        let mut next_s = vec![[255u8, 0, 0, 0]; (target * target) as usize];
        let denom = (target - 1).max(1) as f32;
        for iz in 0..target {
            let lz = (iz as f32 / denom - 0.5) * old.size_z;
            for ix in 0..target {
                let lx = (ix as f32 / denom - 0.5) * old.size_x;
                let idx = (iz * target + ix) as usize;
                next_h[idx] = old.sample_height_local(lx, lz).clamp(0.0, old.max_height);
                next_s[idx] = normalize_splat_f32(old.sample_splat_local(lx, lz));
            }
        }
        self.resolution = target;
        self.heights = next_h;
        self.splat_weights = next_s;
        self.bump_revision();
    }

    pub fn generate_rolling_hills(&mut self, amplitude: f32, seed: u32) {
        self.ensure_buffers();
        let res = self.resolution as usize;
        let denom = (res - 1).max(1) as f32;
        let amp = amplitude.clamp(0.0, self.max_height);
        let sx = (seed.wrapping_mul(1664525).wrapping_add(1013904223) & 0xFFFF) as f32 * 0.001;
        let sz = (seed.wrapping_mul(22695477).wrapping_add(1) & 0xFFFF) as f32 * 0.001;
        for iz in 0..res {
            let v = iz as f32 / denom;
            for ix in 0..res {
                let u = ix as f32 / denom;
                let h = (fbm2(u * 3.0 + sx, v * 3.0 + sz) * 0.5 + 0.5).powf(1.25) * amp;
                self.heights[iz * res + ix] = h.clamp(0.0, self.max_height);
            }
        }
        // Slope/elevation-based auto splat (grass, rock, dirt, snow)
        let max_h = self.max_height.max(0.1);
        for iz in 0..res {
            let lz = (iz as f32 / denom - 0.5) * self.size_z;
            for ix in 0..res {
                let lx = (ix as f32 / denom - 0.5) * self.size_x;
                let h = self.heights[iz * res + ix];
                let n = self.sample_normal_local(lx, lz);
                let slope = (1.0 - n.y).clamp(0.0, 1.0);
                let rel_h = (h / max_h).clamp(0.0, 1.0);
                let snow = smoothstep(0.62, 0.85, rel_h) * (1.0 - smoothstep(0.28, 0.55, slope));
                let rock = smoothstep(0.16, 0.42, slope);
                let dirt = smoothstep(0.45, 0.65, rel_h) * (1.0 - snow) * 0.35;
                let grass = (1.0 - rock - snow - dirt).max(0.0);
                self.splat_weights[iz * res + ix] = normalize_splat_f32([grass, rock, dirt, snow]);
            }
        }
        self.bump_revision();
    }

    #[inline]
    pub fn height_at_index(&self, ix: u32, iz: u32) -> f32 {
        let r = self.resolution.max(2);
        let idx = (iz.min(r - 1) * r + ix.min(r - 1)) as usize;
        self.heights.get(idx).copied().unwrap_or(0.0).clamp(0.0, self.max_height.max(0.1))
    }

    #[inline]
    pub fn splat_at_index(&self, ix: u32, iz: u32) -> [f32; 4] {
        let r = self.resolution.max(2);
        let idx = (iz.min(r - 1) * r + ix.min(r - 1)) as usize;
        match self.splat_weights.get(idx) {
            Some(&w) => {
                let f = [w[0] as f32, w[1] as f32, w[2] as f32, w[3] as f32];
                let sum = f[0] + f[1] + f[2] + f[3];
                if sum > 1e-4 { f.map(|c| c / sum) } else { [1.0, 0.0, 0.0, 0.0] }
            }
            None => [1.0, 0.0, 0.0, 0.0],
        }
    }

    pub fn sample_height_local(&self, lx: f32, lz: f32) -> f32 {
        if self.heights.is_empty() {
            return 0.0;
        }
        let r = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        let u = (lx / self.size_x.max(1e-3) + 0.5).clamp(0.0, 1.0) * (r - 1) as f32;
        let v = (lz / self.size_z.max(1e-3) + 0.5).clamp(0.0, 1.0) * (r - 1) as f32;
        let x0 = u.floor() as u32;
        let z0 = v.floor() as u32;
        let x1 = (x0 + 1).min(r - 1);
        let z1 = (z0 + 1).min(r - 1);
        let fx = u - x0 as f32;
        let fz = v - z0 as f32;
        let h00 = self.height_at_index(x0, z0);
        let h10 = self.height_at_index(x1, z0);
        let h01 = self.height_at_index(x0, z1);
        let h11 = self.height_at_index(x1, z1);
        let a = h00 + (h10 - h00) * fx;
        let b = h01 + (h11 - h01) * fx;
        a + (b - a) * fz
    }

    pub fn sample_normal_local(&self, lx: f32, lz: f32) -> Vec3 {
        let r = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION) as f32;
        let dx = self.size_x.max(1e-3) / (r - 1.0);
        let dz = self.size_z.max(1e-3) / (r - 1.0);
        let hl = self.sample_height_local(lx - dx, lz);
        let hr = self.sample_height_local(lx + dx, lz);
        let hd = self.sample_height_local(lx, lz - dz);
        let hu = self.sample_height_local(lx, lz + dz);
        let n = Vec3::new((hl - hr) / (2.0 * dx).max(1e-4), 1.0, (hd - hu) / (2.0 * dz).max(1e-4)).normalize_or_zero();
        if n.length_squared() > 1e-6 { n } else { Vec3::Y }
    }

    pub fn sample_splat_local(&self, lx: f32, lz: f32) -> [f32; 4] {
        if self.splat_weights.is_empty() {
            return [1.0, 0.0, 0.0, 0.0];
        }
        let r = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        let u = (lx / self.size_x.max(1e-3) + 0.5).clamp(0.0, 1.0) * (r - 1) as f32;
        let v = (lz / self.size_z.max(1e-3) + 0.5).clamp(0.0, 1.0) * (r - 1) as f32;
        let x0 = u.floor() as u32;
        let z0 = v.floor() as u32;
        let x1 = (x0 + 1).min(r - 1);
        let z1 = (z0 + 1).min(r - 1);
        let fx = u - x0 as f32;
        let fz = v - z0 as f32;
        let s00 = self.splat_at_index(x0, z0);
        let s10 = self.splat_at_index(x1, z0);
        let s01 = self.splat_at_index(x0, z1);
        let s11 = self.splat_at_index(x1, z1);
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let a = s00[i] + (s10[i] - s00[i]) * fx;
            let b = s01[i] + (s11[i] - s01[i]) * fx;
            out[i] = a + (b - a) * fz;
        }
        out
    }

    pub fn sample_height_world(&self, world_mat: Mat4, wx: f32, wz: f32) -> Option<f32> {
        let inv = world_mat.inverse();
        if !inv.is_finite() { return None; }
        let local = inv.transform_point3(Vec3::new(wx, world_mat.w_axis.y, wz));
        let hx = self.size_x * 0.5;
        let hz = self.size_z * 0.5;
        if local.x < -hx || local.x > hx || local.z < -hz || local.z > hz {
            return None;
        }
        let lh = self.sample_height_local(local.x, local.z);
        Some(world_mat.transform_point3(Vec3::new(local.x, lh, local.z)).y)
    }

    pub fn sample_normal_world(&self, world_mat: Mat4, wx: f32, wz: f32) -> Option<Vec3> {
        let inv = world_mat.inverse();
        if !inv.is_finite() { return None; }
        let local = inv.transform_point3(Vec3::new(wx, world_mat.w_axis.y, wz));
        let hx = self.size_x * 0.5;
        let hz = self.size_z * 0.5;
        if local.x < -hx || local.x > hx || local.z < -hz || local.z > hz {
            return None;
        }
        let ln = self.sample_normal_local(local.x, local.z);
        let wn = inv.transpose().transform_vector3(ln).normalize_or_zero();
        Some(if wn.length_squared() > 1e-6 { wn } else { Vec3::Y })
    }

    pub fn raycast_world(&self, world_mat: Mat4, ray_origin: Vec3, ray_dir: Vec3, max_dist: f32) -> Option<TerrainRayHit> {
        let dir = ray_dir.normalize_or_zero();
        if dir.length_squared() < 1e-6 || max_dist <= 0.0 { return None; }
        let inv = world_mat.inverse();
        if !inv.is_finite() { return None; }
        let ro = inv.transform_point3(ray_origin);
        let rd = inv.transform_vector3(dir);
        let hx = self.size_x * 0.5;
        let hz = self.size_z * 0.5;
        let (t0, t1) = intersect_aabb(ro, rd, Vec3::new(-hx, -0.5, -hz), Vec3::new(hx, self.max_height + 0.5, hz))?;
        let t_start = t0.max(0.0);
        let t_end = t1.min(max_dist);
        if t_end < t_start { return None; }
        let cell = (self.size_x.min(self.size_z) / (self.resolution.max(2) - 1) as f32).max(0.25);
        let step = (cell * 0.5).max((t_end - t_start) / 256.0);
        let mut prev_t = t_start;
        let mut prev_d = {
            let p = ro + rd * prev_t;
            p.y - self.sample_height_local(p.x, p.z)
        };
        if prev_d <= 0.0 && t_start <= 1e-4 {
            let p = ro + rd * prev_t;
            let world_pos = world_mat.transform_point3(p);
            let normal = inv.transpose().transform_vector3(self.sample_normal_local(p.x, p.z)).normalize_or_zero();
            return Some(TerrainRayHit { world_pos, local_xz: [p.x, p.z], normal: if normal.length_squared() > 1e-6 { normal } else { Vec3::Y }, distance: prev_t });
        }
        let mut t = t_start + step;
        while t <= t_end + step {
            let tc = t.min(t_end);
            let p = ro + rd * tc;
            let d = p.y - self.sample_height_local(p.x, p.z);
            if prev_d > 0.0 && d <= 0.0 {
                let (mut lo, mut hi) = (prev_t, tc);
                for _ in 0..10 {
                    let mid = (lo + hi) * 0.5;
                    let mp = ro + rd * mid;
                    if mp.y - self.sample_height_local(mp.x, mp.z) <= 0.0 { hi = mid; } else { lo = mid; }
                }
                let hit_l = ro + rd * hi;
                let world_pos = world_mat.transform_point3(hit_l);
                let normal = inv.transpose().transform_vector3(self.sample_normal_local(hit_l.x, hit_l.z)).normalize_or_zero();
                return Some(TerrainRayHit {
                    world_pos,
                    local_xz: [hit_l.x.clamp(-hx, hx), hit_l.z.clamp(-hz, hz)],
                    normal: if normal.length_squared() > 1e-6 { normal } else { Vec3::Y },
                    distance: world_pos.distance(ray_origin),
                });
            }
            if tc >= t_end { break; }
            prev_t = tc;
            prev_d = d;
            t += step;
        }
        None
    }

    /// Returns `(nrows, ncols, heights_row_major, scale)` matching `ColliderGeometry3D::HeightField`.
    pub fn collider_heightfield_data(&self) -> (u32, u32, Vec<f32>, [f32; 3]) {
        let r = self.resolution.clamp(MIN_TERRAIN_RESOLUTION, MAX_TERRAIN_RESOLUTION);
        let size_x = if self.size_x.is_finite() { self.size_x.clamp(4.0, 2048.0) } else { 64.0 };
        let size_z = if self.size_z.is_finite() { self.size_z.clamp(4.0, 2048.0) } else { 64.0 };
        let max_h = if self.max_height.is_finite() { self.max_height.clamp(0.1, 512.0) } else { 24.0 };
        let len = (r * r) as usize;
        let heights = if self.heights.len() == len {
            self.heights.iter().map(|&h| if h.is_finite() { h.clamp(0.0, max_h) } else { 0.0 }).collect()
        } else {
            vec![0.0; len]
        };
        (r, r, heights, [size_x, 1.0, size_z])
    }
}
