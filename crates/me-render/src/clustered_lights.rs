//! Clustered Forward+ lighting grid math, backend selection, and CPU fallback culler.

use crate::pbr_resources::GpuLocalLight;
use me_base::{Mat4, Vec3, Vec4};
use me_gpu::{wgpu, GpuDevice};

mod gpu;
pub(crate) use gpu::ClusteredLightBuffers;

pub(crate) const CLUSTER_GRID_X: u32 = 16;
pub(crate) const CLUSTER_GRID_Y: u32 = 9;
pub(crate) const CLUSTER_GRID_Z: u32 = 24;
pub(crate) const TOTAL_CLUSTERS: usize = (CLUSTER_GRID_X * CLUSTER_GRID_Y * CLUSTER_GRID_Z) as usize;
pub(crate) const MAX_LIGHTS_PER_CLUSTER: u32 = 64;
pub(crate) const CLUSTER_MIN_LIGHTS: usize = 16;
pub(crate) const CLUSTER_INDICES_LEN: usize = TOTAL_CLUSTERS * MAX_LIGHTS_PER_CLUSTER as usize;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ClusteredLightBackend {
    GpuCompute,
    CpuFallback,
    Disabled,
}

impl ClusteredLightBackend {
    pub(crate) fn select(gpu: &GpuDevice, enabled: bool) -> Self {
        if !enabled {
            return Self::Disabled;
        }
        let downlevel = gpu.adapter.get_downlevel_capabilities().flags;
        let limits = gpu.device.limits();
        let compute_ok = !gpu.caps.is_software
            && gpu.caps.backend != wgpu::Backend::Gl
            && downlevel.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && limits.max_compute_workgroup_size_x >= 4
            && limits.max_compute_workgroup_size_y >= 3
            && limits.max_compute_workgroup_size_z >= 4
            && limits.max_compute_invocations_per_workgroup >= 48
            && limits.max_storage_buffers_per_shader_stage >= 3;
        if compute_ok {
            Self::GpuCompute
        } else {
            Self::CpuFallback
        }
    }
}

/// Extracts `(near, far)` positive view distances from a RH DirectX `[0, 1]` perspective projection.
pub(crate) fn extract_perspective_near_far(proj: Mat4) -> Option<(f32, f32)> {
    // DirectX RH perspective: proj[2][3] == -1, proj[3][3] == 0, proj[2][2] == far/(near-far), proj[3][2] == near*far/(near-far)
    if proj.z_axis.w.abs() < 0.5 || proj.w_axis.w.abs() > 1e-4 {
        return None;
    }
    let a = proj.z_axis.z;
    let b = proj.w_axis.z;
    if a.abs() < 1e-6 || (a + 1.0).abs() < 1e-7 {
        return None;
    }
    let near = (b / a).abs();
    let far = (b / (a + 1.0)).abs();
    if !near.is_finite() || !far.is_finite() || near <= 1e-5 || far <= near * 1.01 {
        return None;
    }
    Some((near, far))
}

/// Returns `(log_z_scale, log_z_bias)` matching `tz = clamp(floor(log(view_z) * scale + bias), 0, gz - 1)`.
pub(crate) fn cluster_log_z_params(near: f32, far: f32) -> (f32, f32) {
    let scale = CLUSTER_GRID_Z as f32 / (far / near).ln();
    let bias = -near.ln() * scale;
    (scale, bias)
}

/// Maps a positive view-space depth and pixel position to a flat cluster index.
#[cfg(test)]
pub(crate) fn cluster_index_for_point(
    px: f32,
    py: f32,
    width: u32,
    height: u32,
    view_z_pos: f32,
    near: f32,
    far: f32,
) -> usize {
    let (scale, bias) = cluster_log_z_params(near, far);
    let tx = ((px.max(0.0) / width.max(1) as f32) * CLUSTER_GRID_X as f32)
        .floor()
        .clamp(0.0, (CLUSTER_GRID_X - 1) as f32) as usize;
    let ty = ((py.max(0.0) / height.max(1) as f32) * CLUSTER_GRID_Y as f32)
        .floor()
        .clamp(0.0, (CLUSTER_GRID_Y - 1) as f32) as usize;
    let tz = (view_z_pos.max(near).ln() * scale + bias)
        .floor()
        .clamp(0.0, (CLUSTER_GRID_Z - 1) as f32) as usize;
    (tz * CLUSTER_GRID_Y as usize + ty) * CLUSTER_GRID_X as usize + tx
}

fn corner_ray_view(inv_proj: Mat4, ndc_x: f32, ndc_y: f32) -> Vec3 {
    let p = inv_proj * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let sign = if p.w < 0.0 { -1.0 } else { 1.0 };
    let r = p.truncate() / p.w.abs().max(1e-6) * sign;
    let rz = r.z.min(-1e-5);
    r / (-rz)
}

fn mat4_bits(m: Mat4) -> [u32; 16] {
    m.to_cols_array().map(f32::to_bits)
}

pub(crate) fn hash_words_u64(raw: &[u64]) -> [u64; 2] {
    let mut h0: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h1: u64 = 0x9e37_79b9_7f4a_7c15;
    for &word in raw {
        h0 = (h0 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        h1 = (h1.rotate_left(13) ^ word).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    [h0, h1]
}

pub(crate) fn valid_cluster_projection(proj: Mat4, near: f32, far: f32) -> Option<(Mat4, f32, f32)> {
    if !proj.is_finite() || !near.is_finite() || !far.is_finite() || near <= 0.0 || far <= near * 1.0001 {
        return None;
    }
    let det = proj.determinant();
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let inv_proj = proj.inverse();
    if !inv_proj.is_finite() {
        return None;
    }
    let near = near.max(1e-4);
    let far = far.max(near * 1.01);
    Some((inv_proj, near, far))
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct ClusterDirtyKey {
    view_bits: [u32; 16],
    proj_bits: [u32; 16],
    near_bits: u32,
    far_bits: u32,
    lights_hash: [u64; 2],
    lights_len: usize,
}

#[derive(Default)]
pub(crate) struct ClusterCullScratch {
    pub(crate) grid: Vec<[u32; 2]>,
    pub(crate) indices: Vec<u32>,
    cluster_aabbs: Vec<(Vec3, Vec3)>,
    tile_rays: Vec<[Vec3; 4]>,
    tile_ray_bounds: Vec<(f32, f32, f32, f32)>,
    z_slices: Vec<f32>,
    col_rx_min: Vec<f32>,
    col_rx_max: Vec<f32>,
    row_ry_min: Vec<f32>,
    row_ry_max: Vec<f32>,
    proj_key: Option<([u32; 16], u32, u32)>,
    dirty_key: Option<ClusterDirtyKey>,
}

impl ClusterCullScratch {
    pub(crate) fn invalidate(&mut self) {
        self.proj_key = None;
        self.dirty_key = None;
    }

    fn reset_grid(&mut self) {
        if self.grid.len() != TOTAL_CLUSTERS {
            self.grid.resize(TOTAL_CLUSTERS, [0, 0]);
        }
        for (cluster_idx, entry) in self.grid.iter_mut().enumerate() {
            *entry = [(cluster_idx * MAX_LIGHTS_PER_CLUSTER as usize) as u32, 0];
        }
        if self.indices.len() != CLUSTER_INDICES_LEN {
            self.indices.resize(CLUSTER_INDICES_LEN, 0);
        }
    }

    fn ensure_projection_tables(&mut self, proj: Mat4, near: f32, far: f32, inv_proj: Mat4) {
        let proj_key = (mat4_bits(proj), near.to_bits(), far.to_bits());
        if self.proj_key == Some(proj_key) {
            return;
        }
        let gx = CLUSTER_GRID_X as usize;
        let gy = CLUSTER_GRID_Y as usize;
        let gz = CLUSTER_GRID_Z as usize;
        let ratio = far / near;

        self.z_slices.resize(gz + 1, 0.0);
        for tz in 0..=gz {
            self.z_slices[tz] = near * ratio.powf(tz as f32 / gz as f32);
        }

        self.tile_rays.resize(gx * gy, [Vec3::ZERO; 4]);
        self.tile_ray_bounds.resize(gx * gy, (0.0, 0.0, 0.0, 0.0));
        self.col_rx_min.clear();
        self.col_rx_min.resize(gx, f32::INFINITY);
        self.col_rx_max.clear();
        self.col_rx_max.resize(gx, f32::NEG_INFINITY);
        self.row_ry_min.clear();
        self.row_ry_min.resize(gy, f32::INFINITY);
        self.row_ry_max.clear();
        self.row_ry_max.resize(gy, f32::NEG_INFINITY);

        for ty in 0..gy {
            let v0 = ty as f32 / gy as f32;
            let v1 = (ty + 1) as f32 / gy as f32;
            let ndc_y_min = 1.0 - v1 * 2.0;
            let ndc_y_max = 1.0 - v0 * 2.0;
            for tx in 0..gx {
                let u0 = tx as f32 / gx as f32;
                let u1 = (tx + 1) as f32 / gx as f32;
                let ndc_x0 = u0 * 2.0 - 1.0;
                let ndc_x1 = u1 * 2.0 - 1.0;
                let rays = [
                    corner_ray_view(inv_proj, ndc_x0, ndc_y_min),
                    corner_ray_view(inv_proj, ndc_x1, ndc_y_min),
                    corner_ray_view(inv_proj, ndc_x0, ndc_y_max),
                    corner_ray_view(inv_proj, ndc_x1, ndc_y_max),
                ];
                let t = ty * gx + tx;
                self.tile_rays[t] = rays;
                let mut min_rx = f32::INFINITY;
                let mut max_rx = f32::NEG_INFINITY;
                let mut min_ry = f32::INFINITY;
                let mut max_ry = f32::NEG_INFINITY;
                for r in rays {
                    min_rx = min_rx.min(r.x);
                    max_rx = max_rx.max(r.x);
                    min_ry = min_ry.min(r.y);
                    max_ry = max_ry.max(r.y);
                    self.col_rx_min[tx] = self.col_rx_min[tx].min(r.x);
                    self.col_rx_max[tx] = self.col_rx_max[tx].max(r.x);
                    self.row_ry_min[ty] = self.row_ry_min[ty].min(r.y);
                    self.row_ry_max[ty] = self.row_ry_max[ty].max(r.y);
                }
                self.tile_ray_bounds[t] = (min_rx, max_rx, min_ry, max_ry);
            }
        }

        self.cluster_aabbs.resize(TOTAL_CLUSTERS, (Vec3::ZERO, Vec3::ZERO));
        for tz in 0..gz {
            let z_near = self.z_slices[tz];
            let z_far = self.z_slices[tz + 1];
            let slice_base = tz * gx * gy;
            for t in 0..(gx * gy) {
                let (min_rx, max_rx, min_ry, max_ry) = self.tile_ray_bounds[t];
                let min_x = (min_rx * z_near).min(min_rx * z_far);
                let max_x = (max_rx * z_near).max(max_rx * z_far);
                let min_y = (min_ry * z_near).min(min_ry * z_far);
                let max_y = (max_ry * z_near).max(max_ry * z_far);
                self.cluster_aabbs[slice_base + t] = (
                    Vec3::new(min_x, min_y, -z_far),
                    Vec3::new(max_x, max_y, -z_near),
                );
            }
        }
        self.proj_key = Some(proj_key);
    }

    /// Updates `grid` and `indices` when camera or lights change.
    /// Returns `true` if buffers changed and must be uploaded to the GPU.
    pub(crate) fn update(
        &mut self,
        view: Mat4,
        proj: Mat4,
        near: f32,
        far: f32,
        lights: &[GpuLocalLight],
    ) -> bool {
        let lights_hash = hash_words_u64(bytemuck::cast_slice(lights));
        let key = ClusterDirtyKey {
            view_bits: mat4_bits(view),
            proj_bits: mat4_bits(proj),
            near_bits: near.to_bits(),
            far_bits: far.to_bits(),
            lights_hash,
            lights_len: lights.len(),
        };
        if self.dirty_key == Some(key) {
            return false;
        }
        self.dirty_key = Some(key);
        self.cull_unchecked_dirty(view, proj, near, far, lights);
        true
    }

    fn cull_unchecked_dirty(
        &mut self,
        view: Mat4,
        proj: Mat4,
        near: f32,
        far: f32,
        lights: &[GpuLocalLight],
    ) {
        // Reset only the 27 KiB grid header; `pbr_forward.wgsl` reads only `base_offset..base_offset + count`.
        self.reset_grid();
        let Some((inv_proj, near, far)) = valid_cluster_projection(proj, near, far) else {
            self.proj_key = None;
            return;
        };
        if !view.is_finite() {
            return;
        }
        self.ensure_projection_tables(proj, near, far, inv_proj);

        let ratio = far / near;
        let ln_near = near.ln();
        let gx = CLUSTER_GRID_X as usize;
        let gy = CLUSTER_GRID_Y as usize;
        let gz = CLUSTER_GRID_Z as usize;
        let inv_log_ratio = gz as f32 / ratio.ln();

        // Invert the loop: project each active light onto only the conservative slice/tile bounds.
        // Iterating lights in ascending index order preserves exact brute-force index ordering.
        for (light_idx, l) in lights.iter().enumerate() {
            let range = l.pos_range[3];
            if range <= 0.0 || !range.is_finite() {
                continue;
            }
            let pos_v = (view * Vec4::new(l.pos_range[0], l.pos_range[1], l.pos_range[2], 1.0)).truncate();
            if !pos_v.is_finite() {
                continue;
            }
            let range2 = range * range;
            let d_min = -pos_v.z - range;
            let d_max = -pos_v.z + range;
            if d_max < near || d_min > far {
                continue;
            }

            let tz0 = ((d_min.max(near).ln() - ln_near) * inv_log_ratio)
                .floor()
                .clamp(0.0, (gz - 1) as f32) as usize;
            let tz1 = ((d_max.min(far).max(near).ln() - ln_near) * inv_log_ratio)
                .floor()
                .clamp(0.0, (gz - 1) as f32) as usize;
            let tz_start = tz0.saturating_sub(1);
            let tz_end = (tz1 + 1).min(gz - 1);

            let lx0 = pos_v.x - range;
            let lx1 = pos_v.x + range;
            let ly0 = pos_v.y - range;
            let ly1 = pos_v.y + range;

            for tz in tz_start..=tz_end {
                let z_near = self.z_slices[tz];
                let z_far = self.z_slices[tz + 1];
                let (tx0, tx1, ty0, ty1) = if pos_v.z + range >= -near {
                    (0, gx - 1, 0, gy - 1)
                } else {
                    let rx_lo = (lx0 / z_near).min(lx0 / z_far);
                    let rx_hi = (lx1 / z_near).max(lx1 / z_far);
                    let ry_lo = (ly0 / z_near).min(ly0 / z_far);
                    let ry_hi = (ly1 / z_near).max(ly1 / z_far);

                    let mut x0 = gx;
                    let mut x1 = 0usize;
                    for tx in 0..gx {
                        if self.col_rx_max[tx] >= rx_lo && self.col_rx_min[tx] <= rx_hi {
                            if x0 == gx { x0 = tx; }
                            x1 = tx;
                        }
                    }
                    if x0 == gx { continue; }

                    let mut y0 = gy;
                    let mut y1 = 0usize;
                    for ty in 0..gy {
                        if self.row_ry_max[ty] >= ry_lo && self.row_ry_min[ty] <= ry_hi {
                            if y0 == gy { y0 = ty; }
                            y1 = ty;
                        }
                    }
                    if y0 == gy { continue; }
                    (x0, x1, y0, y1)
                };

                let slice_base = tz * gy * gx;
                for ty in ty0..=ty1 {
                    let row_base = slice_base + ty * gx;
                    for tx in tx0..=tx1 {
                        let cluster_idx = row_base + tx;
                        let count = self.grid[cluster_idx][1];
                        if count >= MAX_LIGHTS_PER_CLUSTER {
                            continue;
                        }
                        let (aabb_min, aabb_max) = self.cluster_aabbs[cluster_idx];
                        let closest = pos_v.clamp(aabb_min, aabb_max);
                        if (pos_v - closest).length_squared() <= range2 {
                            let base_offset = cluster_idx * MAX_LIGHTS_PER_CLUSTER as usize;
                            self.indices[base_offset + count as usize] = light_idx as u32;
                            self.grid[cluster_idx][1] = count + 1;
                        }
                    }
                }
            }
        }
    }
}

/// CPU fallback cluster assignment matching `shaders/cluster_lights.wgsl` bit-for-bit.
/// Uses inverted light-to-cluster projection bounds so only clusters overlapping each
/// light's bounding sphere are tested.
#[cfg(test)]
pub(crate) fn cull_clusters_cpu(
    view: Mat4,
    proj: Mat4,
    near: f32,
    far: f32,
    lights: &[GpuLocalLight],
    grid_out: &mut Vec<[u32; 2]>,
    indices_out: &mut Vec<u32>,
) {
    let mut scratch = ClusterCullScratch::default();
    scratch.grid = std::mem::take(grid_out);
    scratch.indices = std::mem::take(indices_out);
    scratch.indices.clear();
    scratch.cull_unchecked_dirty(view, proj, near, far, lights);
    *grid_out = scratch.grid;
    *indices_out = scratch.indices;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbr_resources::FrameGlobals;
    use wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn cluster_lights_wgsl_validates() {
        let src = include_str!("shaders/cluster_lights.wgsl");
        let module = wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
        let cs = module.entry_points.iter().find(|e| e.name == "cs_cluster_lights").expect("cs_cluster_lights entry");
        assert_eq!(cs.workgroup_size, [4, 3, 4]);
    }

    #[test]
    fn perspective_near_far_and_cpu_cluster_assignment_match() {
        let near = 0.25_f32;
        let far = 250.0_f32;
        let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let (en, ef) = extract_perspective_near_far(proj).expect("perspective near/far");
        assert!((en - near).abs() < 1e-4, "near {en}");
        assert!((ef - far).abs() < 1e-2, "far {ef}");

        let ortho = glam::camera::rh::proj::directx::orthographic(-10.0, 10.0, -10.0, 10.0, near, far);
        assert!(extract_perspective_near_far(ortho).is_none());

        // Spawn 400 lights distributed across depth slices.
        let mut lights = Vec::with_capacity(400);
        for i in 0..400 {
            let t = i as f32 / 399.0;
            let z = -(near * 1.5 + t * 180.0);
            let x = ((i % 20) as f32 - 9.5) * 4.0;
            let y = (((i / 20) % 20) as f32 - 9.5) * 3.0;
            lights.push(GpuLocalLight {
                pos_range: [x, y, z, 2.0],
                color_intensity: [1.0, 1.0, 1.0, 5.0],
                dir_scale: [0.0; 4],
                offset_shadow: [1.0, -1.0, 1.0, 0.0],
                layers: [u32::MAX, 0, 0, 0],
            });
        }
        // Known center light at (0, 0, -10).
        lights[0].pos_range = [0.0, 0.0, -10.0, 1.0];

        let mut grid = Vec::new();
        let mut indices = Vec::new();
        cull_clusters_cpu(view, proj, near, far, &lights, &mut grid, &mut indices);
        assert_eq!(grid.len(), TOTAL_CLUSTERS);
        assert_eq!(indices.len(), CLUSTER_INDICES_LEN);

        let center_cluster = cluster_index_for_point(640.0, 360.0, 1280, 720, 10.0, near, far);
        let [offset, count] = grid[center_cluster];
        assert!(count >= 1, "center cluster must include light 0");
        let slice = &indices[offset as usize..(offset + count) as usize];
        assert!(slice.contains(&0), "center cluster must contain light index 0, got {slice:?}");

        // Far corner far away from light 0 must not include light 0.
        let corner_cluster = cluster_index_for_point(10.0, 10.0, 1280, 720, 200.0, near, far);
        let [co, cc] = grid[corner_cluster];
        let cslice = &indices[co as usize..(co + cc) as usize];
        assert!(!cslice.contains(&0), "distant corner cluster must reject light 0");
    }

    #[test]
    fn wave9_frame_globals_and_draw_object_offsets_match_wgsl() {
        let src = crate::pbr_resources::pbr_forward_wgsl(wgpu::Backend::Vulkan);
        let module = wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        let (_, fg) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals")).unwrap();
        let wgpu::naga::TypeInner::Struct { members, span } = &fg.inner else { panic!("FrameGlobals"); };
        assert_eq!(*span as usize, std::mem::size_of::<FrameGlobals>());
        assert_eq!(*span as usize, 4384);
        let off = |f: &str| members.iter().find(|m| m.name.as_deref() == Some(f)).unwrap().offset as usize;
        assert_eq!(off("cluster_params_0"), std::mem::offset_of!(FrameGlobals, cluster_params_0));
        assert_eq!(off("cluster_params_1"), std::mem::offset_of!(FrameGlobals, cluster_params_1));
        assert_eq!(off("unjittered_view_proj"), std::mem::offset_of!(FrameGlobals, unjittered_view_proj));
        assert_eq!(off("taa_jitter_params"), std::mem::offset_of!(FrameGlobals, taa_jitter_params));
        assert_eq!(off("taa_params"), std::mem::offset_of!(FrameGlobals, taa_params));
        assert_eq!(off("ssr_params_0"), std::mem::offset_of!(FrameGlobals, ssr_params_0));
        assert_eq!(off("ssr_params_1"), std::mem::offset_of!(FrameGlobals, ssr_params_1));
        assert_eq!(off("vol_fog_params_0"), std::mem::offset_of!(FrameGlobals, vol_fog_params_0));
        assert_eq!(off("vol_fog_params_1"), std::mem::offset_of!(FrameGlobals, vol_fog_params_1));
        assert_eq!(off("vol_fog_scatter"), std::mem::offset_of!(FrameGlobals, vol_fog_scatter));
    }

    /// Exhaustive O(TOTAL_CLUSTERS * lights) reference using the exact same cluster AABB math.
    fn cull_clusters_brute_force(
        view: Mat4,
        proj: Mat4,
        near: f32,
        far: f32,
        lights: &[GpuLocalLight],
    ) -> (Vec<[u32; 2]>, Vec<u32>) {
        let mut grid = vec![[0u32, 0u32]; TOTAL_CLUSTERS];
        let mut indices = vec![0u32; CLUSTER_INDICES_LEN];
        let inv_proj = proj.inverse();
        let near = near.max(1e-4);
        let far = far.max(near * 1.01);
        let ratio = far / near;
        let (gx, gy, gz) = (CLUSTER_GRID_X as usize, CLUSTER_GRID_Y as usize, CLUSTER_GRID_Z as usize);

        let mut z_slices = [0.0_f32; CLUSTER_GRID_Z as usize + 1];
        for tz in 0..=gz {
            z_slices[tz] = near * ratio.powf(tz as f32 / gz as f32);
        }
        let mut tile_ray_bounds = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); (CLUSTER_GRID_X * CLUSTER_GRID_Y) as usize];
        for ty in 0..gy {
            let ndc_y_min = 1.0 - ((ty + 1) as f32 / gy as f32) * 2.0;
            let ndc_y_max = 1.0 - (ty as f32 / gy as f32) * 2.0;
            for tx in 0..gx {
                let ndc_x0 = (tx as f32 / gx as f32) * 2.0 - 1.0;
                let ndc_x1 = ((tx + 1) as f32 / gx as f32) * 2.0 - 1.0;
                let rays = [
                    corner_ray_view(inv_proj, ndc_x0, ndc_y_min),
                    corner_ray_view(inv_proj, ndc_x1, ndc_y_min),
                    corner_ray_view(inv_proj, ndc_x0, ndc_y_max),
                    corner_ray_view(inv_proj, ndc_x1, ndc_y_max),
                ];
                let (mut min_rx, mut max_rx) = (f32::INFINITY, f32::NEG_INFINITY);
                let (mut min_ry, mut max_ry) = (f32::INFINITY, f32::NEG_INFINITY);
                for r in rays {
                    min_rx = min_rx.min(r.x);
                    max_rx = max_rx.max(r.x);
                    min_ry = min_ry.min(r.y);
                    max_ry = max_ry.max(r.y);
                }
                tile_ray_bounds[ty * gx + tx] = (min_rx, max_rx, min_ry, max_ry);
            }
        }
        let view_lights: Vec<Option<(Vec3, f32)>> = lights
            .iter()
            .map(|l| {
                let range = l.pos_range[3];
                (range > 0.0 && range.is_finite()).then(|| {
                    let pos_v = (view * Vec4::new(l.pos_range[0], l.pos_range[1], l.pos_range[2], 1.0)).truncate();
                    (pos_v, range * range)
                })
            })
            .collect();

        for tz in 0..gz {
            let (z_near, z_far) = (z_slices[tz], z_slices[tz + 1]);
            for t in 0..(gx * gy) {
                let (min_rx, max_rx, min_ry, max_ry) = tile_ray_bounds[t];
                let aabb_min = Vec3::new((min_rx * z_near).min(min_rx * z_far), (min_ry * z_near).min(min_ry * z_far), -z_far);
                let aabb_max = Vec3::new((max_rx * z_near).max(max_rx * z_far), (max_ry * z_near).max(max_ry * z_far), -z_near);
                let cluster_idx = tz * gx * gy + t;
                let base_offset = cluster_idx * MAX_LIGHTS_PER_CLUSTER as usize;
                let mut count = 0u32;
                for (light_idx, candidate) in view_lights.iter().enumerate() {
                    if count >= MAX_LIGHTS_PER_CLUSTER {
                        break;
                    }
                    let Some((pos_v, range2)) = *candidate else { continue };
                    let closest = pos_v.clamp(aabb_min, aabb_max);
                    if (pos_v - closest).length_squared() <= range2 {
                        indices[base_offset + count as usize] = light_idx as u32;
                        count += 1;
                    }
                }
                grid[cluster_idx] = [base_offset as u32, count];
            }
        }
        (grid, indices)
    }

    #[test]
    fn inverted_cull_clusters_cpu_matches_brute_force_bit_for_bit() {
        let near = 0.25_f32;
        let far = 200.0_f32;
        let view = glam::camera::rh::view::look_at_mat4(
            Vec3::new(3.5, 4.0, 7.0),
            Vec3::new(-1.0, 1.0, -10.0),
            Vec3::Y,
        );
        let proj = glam::camera::rh::proj::directx::perspective(65.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let inv_view = view.inverse();
        let make_light = |pos_view: Vec3, range: f32| {
            let world = (inv_view * Vec4::new(pos_view.x, pos_view.y, pos_view.z, 1.0)).truncate();
            GpuLocalLight {
                pos_range: [world.x, world.y, world.z, range],
                color_intensity: [1.0, 1.0, 1.0, 4.0],
                dir_scale: [0.0; 4],
                offset_shadow: [1.0, -1.0, 1.0, 0.0],
                layers: [u32::MAX, 0, 0, 0],
            }
        };

        // 64 varied lights including edge cases: near-plane crossing, behind camera, far plane,
        // huge radii, degenerate ranges, and deterministic pseudo-random frustum lights.
        let mut lights = Vec::with_capacity(64);
        let curated = [
            (Vec3::new(0.0, 0.0, -near * 0.5), 2.0),   // crosses near plane
            (Vec3::new(1.5, -1.0, 0.4), 3.0),          // center behind camera, sphere crosses near plane
            (Vec3::new(-2.0, 1.0, 12.0), 4.0),         // strictly behind camera
            (Vec3::new(0.0, 0.0, -far - 2.0), 5.0),    // crosses far plane
            (Vec3::new(0.0, 0.0, -far - 25.0), 5.0),   // strictly beyond far plane
            (Vec3::new(0.0, 0.0, -40.0), 180.0),       // large radius spanning near..far
            (Vec3::new(-18.0, 12.0, -80.0), 95.0),     // large off-axis radius
            (Vec3::new(0.0, 0.0, -10.0), 0.0),         // zero radius
            (Vec3::new(0.0, 0.0, -10.0), -3.0),        // negative radius
            (Vec3::new(0.0, 0.0, -10.0), f32::NAN),    // NaN radius
            (Vec3::new(0.0, 0.0, -10.0), f32::INFINITY), // infinite radius
            (Vec3::new(0.0, 0.0, -near - 1e-3), 0.2),  // grazing near plane
        ];
        for (pos_v, range) in curated {
            lights.push(make_light(pos_v, range));
        }

        let mut seed = 0x5EED_CAFE_1234_5678_u64;
        let mut next_f32 = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) as f32) / ((1u64 << 24) as f32)
        };
        while lights.len() < 64 {
            let z = -(near * 0.25 + next_f32() * (far * 1.05)) + if next_f32() < 0.08 { 8.0 } else { 0.0 };
            let spread = z.abs().max(2.0) * 1.1;
            let x = (next_f32() * 2.0 - 1.0) * spread;
            let y = (next_f32() * 2.0 - 1.0) * spread * 0.7;
            let range = if next_f32() < 0.12 { 15.0 + next_f32() * 60.0 } else { 0.5 + next_f32() * 14.0 };
            lights.push(make_light(Vec3::new(x, y, z), range));
        }
        assert_eq!(lights.len(), 64);

        let mut inv_grid = Vec::new();
        let mut inv_indices = Vec::new();
        let t_inv = std::time::Instant::now();
        cull_clusters_cpu(view, proj, near, far, &lights, &mut inv_grid, &mut inv_indices);
        let inv_us = t_inv.elapsed().as_micros();

        let t_ref = std::time::Instant::now();
        let (ref_grid, ref_indices) = cull_clusters_brute_force(view, proj, near, far, &lights);
        let ref_us = t_ref.elapsed().as_micros();

        let mut non_empty = 0usize;
        for cluster_idx in 0..TOTAL_CLUSTERS {
            assert_eq!(inv_grid[cluster_idx], ref_grid[cluster_idx], "grid mismatch at cluster {cluster_idx}");
            let [offset, count] = ref_grid[cluster_idx];
            if count > 0 {
                non_empty += 1;
            }
            let start = offset as usize;
            let end = start + count as usize;
            assert_eq!(&inv_indices[start..end], &ref_indices[start..end], "indices mismatch at cluster {cluster_idx}");
        }
        assert_eq!(inv_indices, ref_indices, "full cluster index buffer must match bit-for-bit");
        assert!(non_empty > 0, "expected active clusters for varied 64-light scene");
        eprintln!("clustered_lights 64-light parity: {non_empty}/{TOTAL_CLUSTERS} active, inverted={inv_us}us, brute_force={ref_us}us");
    }

    fn make_test_lights(count: usize, near: f32) -> Vec<GpuLocalLight> {
        let mut lights = Vec::with_capacity(count);
        for i in 0..count {
            let t = i as f32 / count.max(1) as f32;
            let z = -(near * 1.5 + t * 180.0);
            let x = ((i % 20) as f32 - 9.5) * 4.0;
            let y = (((i / 20) % 20) as f32 - 9.5) * 3.0;
            lights.push(GpuLocalLight {
                pos_range: [x, y, z, 2.5 + (i % 5) as f32],
                color_intensity: [1.0, 0.9, 0.8, 5.0],
                dir_scale: [0.0; 4],
                offset_shadow: [1.0, -1.0, 1.0, 0.0],
                layers: [u32::MAX, 0, 0, 0],
            });
        }
        lights
    }

    #[test]
    fn singular_or_nan_projection_returns_empty_finite_grid() {
        let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let lights = make_test_lights(32, 0.25);
        let bad_projs = [
            (Mat4::ZERO, 0.25, 100.0),
            (Mat4::from_diagonal(Vec4::new(1.0, 1.0, 0.0, 1.0)), 0.25, 100.0),
            (Mat4::from_diagonal(Vec4::splat(f32::NAN)), 0.25, 100.0),
            (glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, 0.25, 100.0), f32::NAN, 100.0),
            (glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, 0.25, 100.0), 10.0, 5.0),
        ];
        let mut scratch = ClusterCullScratch::default();
        for (proj, near, far) in bad_projs {
            scratch.invalidate();
            let dirty = scratch.update(view, proj, near, far, &lights);
            assert!(dirty);
            assert_eq!(scratch.grid.len(), TOTAL_CLUSTERS);
            assert_eq!(scratch.indices.len(), CLUSTER_INDICES_LEN);
            for (idx, [offset, count]) in scratch.grid.iter().copied().enumerate() {
                assert_eq!(offset, (idx * MAX_LIGHTS_PER_CLUSTER as usize) as u32);
                assert_eq!(count, 0, "invalid projection must emit empty cluster");
            }
        }
    }

    #[test]
    fn cluster_cull_scratch_skips_clean_and_matches_fresh_cull() {
        let near = 0.25_f32;
        let far = 200.0_f32;
        let view_a = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let view_b = glam::camera::rh::view::look_at_mat4(Vec3::new(2.0, 1.5, 4.0), Vec3::new(-1.0, 0.0, -20.0), Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let mut lights = make_test_lights(120, near);

        let mut scratch = ClusterCullScratch::default();
        assert!(scratch.update(view_a, proj, near, far, &lights));
        assert!(!scratch.update(view_a, proj, near, far, &lights), "unchanged view/proj/lights must skip");

        // Moving camera must mark dirty and match a fresh cull on active slices.
        assert!(scratch.update(view_b, proj, near, far, &lights));
        let mut fresh_grid = Vec::new();
        let mut fresh_indices = Vec::new();
        cull_clusters_cpu(view_b, proj, near, far, &lights, &mut fresh_grid, &mut fresh_indices);
        assert_eq!(scratch.grid, fresh_grid);
        for [off, count] in &fresh_grid {
            let s = *off as usize;
            let e = s + *count as usize;
            assert_eq!(&scratch.indices[s..e], &fresh_indices[s..e]);
        }

        // Light change must mark dirty and match a fresh cull on active slices.
        lights[7].pos_range = [0.0, 0.0, -10.0, 8.0];
        assert!(scratch.update(view_b, proj, near, far, &lights));
        cull_clusters_cpu(view_b, proj, near, far, &lights, &mut fresh_grid, &mut fresh_indices);
        assert_eq!(scratch.grid, fresh_grid);
        for [off, count] in &fresh_grid {
            let s = *off as usize;
            let e = s + *count as usize;
            assert_eq!(&scratch.indices[s..e], &fresh_indices[s..e]);
        }
        assert!(!scratch.update(view_b, proj, near, far, &lights));
    }

    #[test]
    #[ignore = "Release microbenchmark"]
    fn bench_m4_clustered_lighting_cpu_400_lights() {
        let near = 0.25_f32;
        let far = 250.0_f32;
        let proj = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, near, far);
        let lights = make_test_lights(400, near);
        let iters = 200usize;

        let t_old = std::time::Instant::now();
        for i in 0..iters {
            let angle = (i as f32) * 0.01;
            let view = glam::camera::rh::view::look_at_mat4(
                Vec3::new(angle.sin() * 5.0, 2.0, angle.cos() * 5.0),
                Vec3::new(0.0, 0.0, -30.0),
                Vec3::Y,
            );
            let mut grid = Vec::new();
            let mut indices = Vec::new();
            cull_clusters_cpu(view, proj, near, far, &lights, &mut grid, &mut indices);
            std::hint::black_box((grid.len(), indices.len()));
        }
        let old_ms = t_old.elapsed().as_secs_f64() * 1000.0;

        let mut scratch = ClusterCullScratch::default();
        let t_moving = std::time::Instant::now();
        for i in 0..iters {
            let angle = (i as f32) * 0.01;
            let view = glam::camera::rh::view::look_at_mat4(
                Vec3::new(angle.sin() * 5.0, 2.0, angle.cos() * 5.0),
                Vec3::new(0.0, 0.0, -30.0),
                Vec3::Y,
            );
            let dirty = scratch.update(view, proj, near, far, &lights);
            std::hint::black_box(dirty);
        }
        let moving_ms = t_moving.elapsed().as_secs_f64() * 1000.0;

        let steady_view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 2.0, 5.0), Vec3::new(0.0, 0.0, -30.0), Vec3::Y);
        let _ = scratch.update(steady_view, proj, near, far, &lights);
        let t_steady = std::time::Instant::now();
        for _ in 0..iters {
            let dirty = scratch.update(steady_view, proj, near, far, &lights);
            std::hint::black_box(dirty);
        }
        let steady_ms = t_steady.elapsed().as_secs_f64() * 1000.0;
        eprintln!("clustered_lights 400 lights x{iters}: fresh={old_ms:.2}ms, scratch_moving={moving_ms:.2}ms, scratch_steady={steady_ms:.2}ms");
    }
}
