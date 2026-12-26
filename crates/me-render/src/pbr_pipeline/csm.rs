//! 4-Cascade Directional Shadow Map (CSM) 2x2 atlas frustum planning with rotation-invariant
//! bounding spheres and per-cascade light-space texel snapping.

use crate::extract::{CameraProjection, ExtractedCamera};
use crate::pbr_resources::MAX_CSM_CASCADES;
use me_base::{Mat4, Vec3};

#[derive(Default)]
pub(crate) struct CsmPlan {
    pub cascade_count: usize,
    pub light_vps: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    pub splits: [f32; 4],
    pub cam_forward: [f32; 4],
}

impl CsmPlan {
    pub(crate) fn build(
        camera: &ExtractedCamera,
        dir_light_dir: Vec3,
        shadow_distance: f32,
        shadow_size: u32,
        draw_count: usize,
    ) -> Self {
        let row2 = camera.view.row(2);
        let cam_forward = Vec3::new(-row2.x, -row2.y, -row2.z).normalize_or_zero();
        let cam_forward = if cam_forward.length_squared() < 1e-4 { Vec3::NEG_Z } else { cam_forward };
        let up_ref = if dir_light_dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
        let snap_view = glam::camera::rh::view::look_at_mat4(-dir_light_dir * 65.0, Vec3::ZERO, up_ref);
        let snap_inv = snap_view.inverse();

        let use_4_csm = draw_count > 12
            && shadow_size >= 2048
            && camera.projection == CameraProjection::Perspective;

        if !use_4_csm {
            let half_cfg = (shadow_distance * 0.5).clamp(8.0, 96.0);
            let (raw_center, shadow_half) = if draw_count > 12 {
                (camera.position + cam_forward * (half_cfg * 0.48), half_cfg)
            } else {
                (Vec3::ZERO, half_cfg.min(16.0))
            };
            let vp = snapped_ortho_vp(
                raw_center,
                shadow_half,
                shadow_size.max(1),
                dir_light_dir,
                up_ref,
                snap_view,
                snap_inv,
            );
            let id = Mat4::IDENTITY.to_cols_array_2d();
            return Self {
                cascade_count: 1,
                light_vps: [vp, id, id, id],
                splits: [shadow_half * 2.0, 0.0, 0.0, 0.0],
                cam_forward: cam_forward.extend(1.0).to_array(),
            };
        }

        let max_dist = shadow_distance.clamp(32.0, 160.0);
        let s0 = (max_dist * 0.14).clamp(6.0, 14.0);
        let s1 = (max_dist * 0.34).clamp(s0 + 8.0, 36.0);
        let s2 = (max_dist * 0.65).clamp(s1 + 14.0, 76.0);
        let s3 = (max_dist * 1.35).clamp(s2 + 24.0, 160.0);
        let splits = [s0, s1, s2, s3];

        // Extract perspective frustum half-tangents safely from camera.proj.
        let tan_y = camera.proj.y_axis.y.abs().max(0.25).recip().clamp(0.15, 2.5);
        let tan_x = camera.proj.x_axis.x.abs().max(0.15).recip().clamp(0.15, 4.0);
        let sub_size = (shadow_size / 2).max(1);

        let mut light_vps = [Mat4::IDENTITY.to_cols_array_2d(); MAX_CSM_CASCADES];
        for i in 0..MAX_CSM_CASCADES {
            let z_near = if i == 0 { 0.0 } else { splits[i - 1] * 0.86 };
            let z_far = splits[i];
            let z_mid = (z_near + z_far) * 0.5;
            let dz = z_far - z_mid;
            let rx = z_far * tan_x;
            let ry = z_far * tan_y;
            // Bounding sphere radius depends only on frustum slice geometry, never on camera rotation.
            let radius = (dz * dz + rx * rx + ry * ry).sqrt().ceil().max(4.0);
            let center = camera.position + cam_forward * z_mid;
            light_vps[i] = snapped_ortho_vp(
                center,
                radius,
                sub_size,
                dir_light_dir,
                up_ref,
                snap_view,
                snap_inv,
            );
        }

        Self {
            cascade_count: MAX_CSM_CASCADES,
            light_vps,
            splits,
            cam_forward: cam_forward.extend(MAX_CSM_CASCADES as f32).to_array(),
        }
    }
}

fn snapped_ortho_vp(
    raw_center: Vec3,
    half_extent: f32,
    tex_size: u32,
    dir_light_dir: Vec3,
    up_ref: Vec3,
    snap_view: Mat4,
    snap_inv: Mat4,
) -> [[f32; 4]; 4] {
    let texel_world = (2.0 * half_extent) / tex_size as f32;
    let center_ls = (snap_view * raw_center.extend(1.0)).truncate();
    let snapped_ls = Vec3::new(
        (center_ls.x / texel_world).round() * texel_world,
        (center_ls.y / texel_world).round() * texel_world,
        center_ls.z,
    );
    let shadow_center = (snap_inv * snapped_ls.extend(1.0)).truncate();
    let pullback = half_extent + 65.0;
    let light_pos = shadow_center - dir_light_dir * pullback;
    let light_view = glam::camera::rh::view::look_at_mat4(light_pos, shadow_center, up_ref);
    let light_proj = glam::camera::rh::proj::directx::orthographic(
        -half_extent,
        half_extent,
        -half_extent,
        half_extent,
        0.5,
        pullback + half_extent + 75.0,
    );
    (light_proj * light_view).to_cols_array_2d()
}
