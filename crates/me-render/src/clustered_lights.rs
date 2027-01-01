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

/// CPU fallback cluster assignment matching `shaders/cluster_lights.wgsl` bit-for-algorithm.
pub(crate) fn cull_clusters_cpu(
    view: Mat4,
    proj: Mat4,
    near: f32,
    far: f32,
    lights: &[GpuLocalLight],
    grid_out: &mut Vec<[u32; 2]>,
    indices_out: &mut Vec<u32>,
) {
    grid_out.clear();
    grid_out.resize(TOTAL_CLUSTERS, [0, 0]);
    indices_out.clear();
    indices_out.resize(CLUSTER_INDICES_LEN, 0);

    let inv_proj = proj.inverse();
    let near = near.max(1e-4);
    let far = far.max(near * 1.01);
    let ratio = far / near;

    // Pre-transform light positions into view space once per frame.
    let view_lights: Vec<(Vec3, f32)> = lights
        .iter()
        .filter_map(|l| {
            let range = l.pos_range[3];
            if range <= 0.0 || !range.is_finite() {
                return None;
            }
            let p = (view * Vec4::new(l.pos_range[0], l.pos_range[1], l.pos_range[2], 1.0)).truncate();
            Some((p, range * range))
        })
        .collect();
    // Preserve original GPU light indices when lights have non-positive range.
    let active_indices: Vec<u32> = lights
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let range = l.pos_range[3];
            (range > 0.0 && range.is_finite()).then_some(i as u32)
        })
        .collect();

    let gx = CLUSTER_GRID_X as usize;
    let gy = CLUSTER_GRID_Y as usize;
    let gz = CLUSTER_GRID_Z as usize;

    // Precompute tile corner rays once for all 24 Z slices.
    let mut tile_rays = [[Vec3::ZERO; 4]; (CLUSTER_GRID_X * CLUSTER_GRID_Y) as usize];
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
            tile_rays[ty * gx + tx] = [
                corner_ray_view(inv_proj, ndc_x0, ndc_y_min),
                corner_ray_view(inv_proj, ndc_x1, ndc_y_min),
                corner_ray_view(inv_proj, ndc_x0, ndc_y_max),
                corner_ray_view(inv_proj, ndc_x1, ndc_y_max),
            ];
        }
    }

    for tz in 0..gz {
        let z_near = near * ratio.powf(tz as f32 / gz as f32);
        let z_far = near * ratio.powf((tz + 1) as f32 / gz as f32);
        for ty in 0..gy {
            for tx in 0..gx {
                let rays = &tile_rays[ty * gx + tx];
                let mut min_xy = Vec3::splat(f32::INFINITY);
                let mut max_xy = Vec3::splat(f32::NEG_INFINITY);
                for &r in rays {
                    let pn = r * z_near;
                    let pf = r * z_far;
                    min_xy = min_xy.min(pn).min(pf);
                    max_xy = max_xy.max(pn).max(pf);
                }
                let aabb_min = Vec3::new(min_xy.x, min_xy.y, -z_far);
                let aabb_max = Vec3::new(max_xy.x, max_xy.y, -z_near);

                let cluster_idx = (tz * gy + ty) * gx + tx;
                let base_offset = cluster_idx * MAX_LIGHTS_PER_CLUSTER as usize;
                let mut count = 0u32;
                for (&(pos_v, range2), &light_idx) in view_lights.iter().zip(&active_indices) {
                    let closest = pos_v.clamp(aabb_min, aabb_max);
                    if (pos_v - closest).length_squared() <= range2 {
                        if count < MAX_LIGHTS_PER_CLUSTER {
                            indices_out[base_offset + count as usize] = light_idx;
                            count += 1;
                        }
                    }
                }
                grid_out[cluster_idx] = [base_offset as u32, count];
            }
        }
    }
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
}
