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
        target: [u32; 2],
        dir_light_dir: Vec3,
        shadow_distance: f32,
        authored_distance: Option<f32>,
        shadow_size: u32,
        draw_count: usize,
    ) -> Self {
        let dir_light_dir = {
            let n = dir_light_dir.normalize_or_zero();
            if n.is_finite() && n.length_squared() >= 1e-4 {
                n
            } else {
                Vec3::new(-0.4, -0.8, -0.4).normalize()
            }
        };
        let row2 = camera.view.row(2);
        let cam_forward = Vec3::new(-row2.x, -row2.y, -row2.z).normalize_or_zero();
        let cam_forward = if cam_forward.length_squared() < 1e-4 { Vec3::NEG_Z } else { cam_forward };
        let up_ref = if dir_light_dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
        let snap_view = glam::camera::rh::view::look_at_mat4(-dir_light_dir * 65.0, Vec3::ZERO, up_ref);
        let snap_inv = snap_view.inverse();

        let use_4_csm = draw_count > 12
            && shadow_size >= 2048
            && camera.projection == CameraProjection::Perspective;

        // The shader fades the outer 6% of each side of the last map. Reserve that border and half a texel of snap.
        let outer_radius = |radius: f32, size: u32| (radius / (0.88 - 1.0 / size.max(2) as f32)).ceil().max(4.0);
        // Bound both sides of an off-centre projection, including lens shift and orthographic translation.
        let projection_extent = |scale: f32, shift: f32| {
            let extent = (1.0 + shift.abs()) / scale.abs();
            if extent.is_finite() { extent } else { 1.0 }
        };
        if !use_4_csm {
            let half_cfg = (shadow_distance * 0.5).clamp(8.0, 96.0);
            let (raw_center, shadow_half) = if let Some(range) = authored_distance {
                // An explicit range follows the camera even for small or translated scenes.
                let extent = if camera.projection == CameraProjection::Perspective { range } else { 1.0 };
                let proj = camera.projection_for_target(target[0], target[1]);
                let shift = if camera.projection == CameraProjection::Perspective { proj.z_axis } else { proj.w_axis };
                let rx = extent * projection_extent(proj.x_axis.x, shift.x);
                let ry = extent * projection_extent(proj.y_axis.y, shift.y);
                let radius = outer_radius(Vec3::new(rx, ry, range * 0.5).length(), shadow_size);
                (camera.position + cam_forward * (range * 0.5), radius)
            } else if draw_count > 12 {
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
                splits: [authored_distance.unwrap_or(shadow_half * 2.0), 0.0, 0.0, 0.0],
                cam_forward: cam_forward.extend(1.0).to_array(),
            };
        }

        // The preset is a planning scale. An authored range is the actual end of the last cascade.
        let splits = if let Some(range) = authored_distance {
            let scale = range / 1.35;
            [(scale * 0.14).min(14.0), (scale * 0.34).min(36.0), (scale * 0.65).min(76.0), range]
        } else {
            let max_dist = shadow_distance.clamp(32.0, 160.0);
            let s0 = (max_dist * 0.14).clamp(6.0, 14.0);
            let s1 = (max_dist * 0.34).clamp(s0 + 8.0, 36.0);
            let s2 = (max_dist * 0.65).clamp(s1 + 14.0, 76.0);
            let s3 = (max_dist * 1.35).clamp(s2 + 24.0, 160.0);
            [s0, s1, s2, s3]
        };

        let (tan_x, tan_y) = if authored_distance.is_some() {
            (projection_extent(camera.proj.x_axis.x, camera.proj.z_axis.x), projection_extent(camera.proj.y_axis.y, camera.proj.z_axis.y))
        } else {
            (camera.proj.x_axis.x.abs().max(0.15).recip().clamp(0.15, 4.0), camera.proj.y_axis.y.abs().max(0.25).recip().clamp(0.15, 2.5))
        };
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
            let radius = (dz * dz + rx * rx + ry * ry).sqrt();
            let radius = if i + 1 == MAX_CSM_CASCADES && authored_distance.is_some() { outer_radius(radius, sub_size) } else { radius.ceil().max(4.0) };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_distance_is_the_actual_last_split_for_short_and_long_ranges() {
        let camera = ExtractedCamera::default();
        let plan = |range| CsmPlan::build(&camera, [96, 64], Vec3::NEG_Y, 72.0, range, 2048, 13);
        assert_eq!(plan(None).splits, [72.0 * 0.14, 72.0 * 0.34, 72.0 * 0.65, 72.0 * 1.35]);
        for range in [0.01, 1.0, 15.0, 72.0, 115.0, 130.0, 160.0] {
            let csm = plan(Some(range));
            assert_eq!(csm.cascade_count, 4);
            assert_eq!(csm.splits[3], range);
            assert!(csm.splits[0] > 0.0 && csm.splits.windows(2).all(|w| w[0] < w[1]));
            assert!(csm.light_vps.iter().all(|vp| Mat4::from_cols_array_2d(vp).is_finite()));
        }
    }

    #[test]
    fn authored_single_shadow_follows_a_translated_camera() {
        let pos = Vec3::new(200.0, 10.0, -300.0);
        let ortho = ExtractedCamera::from_pose_ortho(pos, Vec3::NEG_Z, Vec3::Y, 3.0, 1.5);
        let wide = CsmPlan::build(&ortho, [400, 100], Vec3::NEG_Y, 72.0, Some(2.0), 1024, 1);
        let p = Mat4::from_cols_array_2d(&wide.light_vps[0]).project_point3(pos + Vec3::new(8.0, 0.0, -1.0));
        assert!(p.x.abs() < 1.0 && p.y.abs() < 1.0);
        let mut shifted = ExtractedCamera::from_pose_perspective(pos, Vec3::NEG_Z, Vec3::Y, 90.0, 4.0, 0.1, 150.0);
        shifted.proj.z_axis.x = 0.125;
        for (camera, target, range, point, count) in [
            (shifted, [1920, 480], 100.0, Vec3::new(420.0, 0.0, -94.0), 13),
            (ExtractedCamera::from_pose_ortho(pos, Vec3::NEG_Z, Vec3::Y, 4000.0, 1.5), [1920, 480], 2.0, Vec3::new(12000.0, 0.0, -1.0), 1),
            (ortho, [1920, 96], 2.0, Vec3::new(59.9, 0.0, -1.0), 1),
            (ExtractedCamera::from_pose_perspective(pos, Vec3::NEG_Z, Vec3::Y, 120.0, 4.0, 0.1, 150.0), [1920, 480], 100.0, Vec3::new(500.0, 0.0, -80.0), 13),
        ] {
            let plan = CsmPlan::build(&camera, target, Vec3::NEG_Y, 72.0, Some(range), 2048, count);
            let p = Mat4::from_cols_array_2d(&plan.light_vps[plan.cascade_count - 1]).project_point3(pos + point);
            assert!(p.x.abs() < 0.88 && p.y.abs() < 0.88 && (0.0..=1.0).contains(&p.z), "{p:?}");
        }
        for camera in [
            ortho,
            ExtractedCamera::from_pose_perspective(pos, Vec3::NEG_Z, Vec3::Y, 60.0, 1.5, 0.1, 100.0),
        ] {
            let plan = CsmPlan::build(&camera, [96, 64], Vec3::NEG_Y, 72.0, Some(20.0), 1024, 1);
            assert_eq!(plan.splits[0], 20.0);
            assert_eq!(plan.cascade_count, 1);
            let vp = Mat4::from_cols_array_2d(&plan.light_vps[0]);
            for distance in [0.1, 10.0, 20.0] {
                let p = vp.project_point3(pos + Vec3::NEG_Z * distance);
                assert!(p.x.abs() < 1.0 && p.y.abs() < 1.0 && (0.0..=1.0).contains(&p.z), "{p:?}");
            }
        }
    }

    #[test]
    fn degenerate_dir_light_direction_produces_finite_cascades() {
        let camera = ExtractedCamera::default();
        for bad_dir in [
            Vec3::ZERO,
            Vec3::splat(f32::NAN),
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(1e-20, 0.0, 0.0),
        ] {
            for draw_count in [1, 16] {
                let plan = CsmPlan::build(&camera, [128, 128], bad_dir, 72.0, None, 2048, draw_count);
                assert!(plan.cascade_count >= 1);
                for vp in &plan.light_vps {
                    assert!(Mat4::from_cols_array_2d(vp).is_finite(), "non-finite CSM matrix for {bad_dir:?}");
                }
            }
        }
    }
}
