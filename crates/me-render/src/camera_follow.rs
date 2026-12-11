//! Runtime tracking shared with scene simulation and renderer viewport admission.

use crate::{Camera3D, CameraFollowBoundsShape, CameraProjection, ExtractedCamera};
use me_base::{Affine3A, FollowTransitionMode, Vec3, camera_follow_2d::FollowBounds2D, camera_polygon_2d::{PolygonError, PolygonViewport2D}};
use me_ecs::{Component, LocalTransform, Resource, WorldTransform};

#[derive(Resource, Clone, Copy, Debug)]
pub struct CameraFollowViewport2D {
    pub target_size: [u32; 2],
    /// The actual continuous Game render extent when the host separates it from the physical slot.
    pub polygon_target_size: Option<[u32; 2]>,
    pub max_texture_side: u32,
    /// Additional 3D draws supplied by the host outside scene mesh extraction.
    pub has_3d_draws: bool,
}

impl Default for CameraFollowViewport2D {
    fn default() -> Self { Self { target_size: [1280, 720], polygon_target_size: None, max_texture_side: 4096, has_3d_draws: false } }
}

impl CameraFollowViewport2D {
    pub fn half_extents(self, camera: &Camera3D, world_pose: Affine3A, scene_has_draws: bool) -> Option<[f64; 2]> {
        let [width, height] = self.target_size;
        if width == 0 || height == 0 { return None; }
        let aspect = f64::from(width) / f64::from(height);
        if camera.pixel_perfect_2d.is_some() {
            let view = ExtractedCamera::from_component(camera, &WorldTransform::from_affine(world_pose), aspect as f32, None);
            if let Ok(Some(settings)) = view.pixel_perfect_settings(self.max_texture_side, self.has_3d_draws || scene_has_draws) {
                return Some(settings.reference_resolution.map(|side| f64::from(side) / (2.0 * f64::from(settings.assets_pixels_per_unit))));
            }
        }
        let half_height = f64::from(orthographic_half_height(camera));
        Some([half_height * aspect, half_height])
    }

    pub fn polygon_view(self, camera: &Camera3D, pose: Affine3A, stacked: bool) -> Option<PolygonViewport2D> {
        let size = self.polygon_target_size.unwrap_or(self.target_size);
        if size.contains(&0) || !supports_polygon_view(camera, pose) { return None; }
        let mut pose = pose;
        pose.translation = Default::default();
        let view = ExtractedCamera::from_component(camera, &WorldTransform::from_affine(pose), 1.0, None).view;
        Some(polygon_viewport(camera, size, stacked, view))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraPolygonStatus2D {
    Resolved,
    ViewportTooLarge { max_overflow: f64 },
    InvalidPolygon(PolygonError),
    UnsupportedPolygonView,
}

impl CameraPolygonStatus2D {
    pub fn code(self) -> &'static str {
        match self {
            Self::Resolved => "Resolved",
            Self::ViewportTooLarge { .. } => "ViewportTooLarge",
            Self::InvalidPolygon(_) => "InvalidPolygon",
            Self::UnsupportedPolygonView => "UnsupportedPolygonView",
        }
    }
}

pub fn supports_polygon_view(camera: &Camera3D, pose: Affine3A) -> bool {
    if camera.projection != CameraProjection::Orthographic || !pose.is_finite() { return false; }
    let forward: Vec3 = pose.matrix3.z_axis.into();
    let up: Vec3 = pose.matrix3.y_axis.into();
    let forward = forward.normalize_or_zero();
    forward.z.abs() > 0.0 && forward.truncate().length_squared() <= 1e-12
        && forward.cross(up.normalize_or_zero()).length_squared() > 1e-8
}

pub(crate) fn polygon_projection(camera: &Camera3D, size: [u32; 2], stacked: bool) -> [f32; 2] {
    let aspect = size[0] as f32 / size[1] as f32;
    let aspect = if stacked { aspect } else { aspect.max(0.05) };
    let y = 1.0 / orthographic_half_height(camera).clamp(0.01, 10000.0);
    [y / aspect, y]
}

fn polygon_viewport(camera: &Camera3D, size: [u32; 2], stacked: bool, view: me_base::Mat4) -> PolygonViewport2D {
    let projection = polygon_projection(camera, size, stacked);
    let world = view.inverse();
    PolygonViewport2D {
        half: projection.map(|axis| 1.0 / f64::from(axis)),
        right: world.x_axis.truncate().truncate().as_dvec2().to_array(),
        up: world.y_axis.truncate().truncate().as_dvec2().to_array(),
    }
}

pub(crate) fn orthographic_half_height(camera: &Camera3D) -> f32 {
    if camera.orthographic_size.is_finite() && camera.orthographic_size > 0.0 { camera.orthographic_size } else { 5.0 }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CameraFollowRuntimeState2D {
    pub continuous_center_xy: [f64; 2],
    pub snap_requested: bool,
    pub initial_start_done: bool,
    pub transition_override: Option<FollowTransitionMode>,
    pub last_target: Option<u64>,
    pub prev_target_world_xy: Option<[f64; 2]>,
    pub last_active_target_xy: Option<[f64; 2]>,
    /// Only a reference that was live in this session may reconnect from Missing.
    pub recover_missing: Option<u64>,
    pub last_pose: Option<(LocalTransform, Affine3A)>,
    pub warned_missing: Option<u64>,
    pub warned_perspective: bool,
    pub warned_bounds: bool,
    pub warned_parent: bool,
    pub warned_target_hierarchy: bool,
    /// Last center written by this follow session, used to hold invalid polygons.
    pub last_written_center_xy: Option<[f64; 2]>,
    pub unsupported_polygon_view: bool,
}

impl crate::CameraFollow2D {
    pub fn uses_polygon(&self) -> bool {
        self.enabled && self.bounds_enabled && self.bounds_shape == CameraFollowBoundsShape::ConvexPolygon
    }

    pub fn active_bounds(&self, camera: &Camera3D) -> Option<FollowBounds2D> {
        (self.enabled && self.bounds_enabled && !self.uses_polygon() && camera.projection == CameraProjection::Orthographic)
            .then(|| FollowBounds2D::from_authored(self.bounds_min, self.bounds_max).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CameraClearFlags, CameraProjection, PixelPerfectCamera2D};
    use me_base::Quat;

    #[test]
    fn camera_follow_viewport_shares_pixel_admission_and_standard_fallback() {
        let camera = Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), orthographic_size: f32::NAN, ..Default::default() };
        let mut viewport = CameraFollowViewport2D::default();
        let pose = Affine3A::IDENTITY;
        assert_eq!(viewport.half_extents(&camera, pose, false), Some([5.0, 2.8125]));
        viewport.target_size = [1024, 768];
        assert_eq!(viewport.half_extents(&camera, pose, false), Some([5.0, 2.8125]));
        let regular = Some([5.0 * (1024.0 / 768.0), 5.0]);
        assert_eq!(viewport.half_extents(&camera, pose, true), regular);
        assert_eq!(viewport.half_extents(&camera, Affine3A::from_quat(Quat::from_rotation_z(0.01)), false), regular);
        viewport.max_texture_side = 319;
        assert_eq!(viewport.half_extents(&camera, pose, false), regular);
        viewport.target_size = [0, 768];
        assert_eq!(viewport.half_extents(&camera, pose, false), None);
    }
}
