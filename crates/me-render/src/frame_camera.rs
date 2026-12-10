use crate::extract::{CameraProjection, ExtractedCamera, ExtractedScene};
use crate::pixel_perfect::{PixelPerfectLayout, reference_projection};
use crate::sprite_pass::PixelGrid2D;
use me_base::{Mat4, Vec3};
use me_ecs::Entity;

/// The camera used by this scene extraction at the supplied final target size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameCamera {
    /// The presented scene camera. Editor and runtime fallback cameras have no entity.
    pub entity: Option<Entity>,
    pub projection: CameraProjection,
    pub position: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    /// Actual clip distances along `forward`, recovered from the rendered projection.
    pub near: f32,
    pub far: f32,
    pub view: Mat4,
    /// World to WGPU clip space, where NDC XY maps to `projection_rect`.
    pub view_proj: Mat4,
    pub inv_view_proj: Mat4,
    /// R, in top-left target pixels `[x, y, width, height]`. The origin may be negative.
    pub projection_rect: [i64; 4],
    /// V = R intersected with the target, in top-left target pixels `[x, y, width, height]`.
    pub visible_rect: [u32; 4],
    target_size: [u32; 2],
}

impl FrameCamera {
    /// World to homogeneous clip coordinates of the final target, for projected drawing.
    /// Pass `target_clip()` as well to preserve any pixel-camera letterbox.
    pub fn target_view_proj(self) -> Mat4 {
        target_from_ndc(self.target_size, self.projection_rect) * self.view_proj
    }

    pub fn target_clip(self) -> [f32; 4] { self.visible_rect.map(|v| v as f32) }
}

pub(crate) struct FrameProjection {
    pub view: Mat4,
    pub projection: Mat4,
    pub grid: Option<PixelGrid2D>,
}

impl FrameProjection {
    pub fn view_proj(&self) -> Mat4 { self.projection * self.view }
}

impl ExtractedScene {
    /// Describe the camera using the same device limits, target and extraction as rendering.
    /// Returns `None` for an empty target or an invalid view/projection.
    pub fn frame_camera(&self, target: [u32; 2], max_texture_side: u32) -> Option<FrameCamera> {
        FrameCamera::from_extracted(self.camera, self.active_camera, target, max_texture_side, self.has_3d_draws())
    }

    pub(crate) fn frame_projection(&self, target: [u32; 2], pixel_layout: Option<PixelPerfectLayout>) -> FrameProjection {
        FrameProjection::from_camera(&self.camera, target, pixel_layout)
    }
}

impl FrameCamera {
    pub(crate) fn from_extracted(camera: ExtractedCamera, entity: Option<Entity>, target: [u32; 2], max_texture_side: u32, has_3d: bool) -> Option<Self> {
        if target.contains(&0) { return None; }
        let pixel_layout = entity.and_then(|_| camera.pixel_perfect_layout_for_target(target, max_texture_side, has_3d).unwrap_or_default());
        Self::describe(&camera, entity, target, FrameProjection::from_camera(&camera, target, pixel_layout), pixel_layout)
    }

    pub(crate) fn from_stack_camera(camera: &ExtractedCamera, entity: Entity, target: [u32; 2]) -> Option<Self> {
        Self::describe(camera, Some(entity), target, FrameProjection { view: camera.view, projection: camera.proj, grid: None }, None)
    }

    fn describe(camera: &ExtractedCamera, entity: Option<Entity>, target: [u32; 2], frame: FrameProjection, pixel_layout: Option<PixelPerfectLayout>) -> Option<Self> {
        let (projection_rect, visible_rect) = pixel_layout.map_or_else(|| {
            let [w, h] = target;
            ([0, 0, i64::from(w), i64::from(h)], [0, 0, w, h])
        }, PixelPerfectLayout::rectangles);
        let view_proj = frame.view_proj();
        if !view_proj.is_finite() { return None; }
        // Invert the matrix sent to the GPU with extra precision for small near planes.
        let inv_view_proj = view_proj.as_dmat4().try_inverse()?.as_mat4();
        let pose = frame.view.try_inverse()?;
        if !inv_view_proj.is_finite() || !pose.is_finite() { return None; }
        let [near, far] = [0.0, 1.0].map(|ndc| clip_depth(frame.projection, ndc));
        if !near.is_finite() || !far.is_finite() || near >= far { return None; }
        Some(FrameCamera {
            entity, projection: camera.projection,
            position: pose.w_axis.truncate(), right: pose.x_axis.truncate().try_normalize()?,
            up: pose.y_axis.truncate().try_normalize()?, forward: -pose.z_axis.truncate().try_normalize()?,
            near, far, view: frame.view, view_proj, inv_view_proj,
            projection_rect, visible_rect, target_size: target,
        })
    }

}

impl FrameProjection {
    fn from_camera(camera: &ExtractedCamera, [w, h]: [u32; 2], pixel_layout: Option<PixelPerfectLayout>) -> Self {
        if let Some(layout) = pixel_layout {
            let (projection, view, grid) = reference_projection(camera, layout);
            FrameProjection { projection, view, grid: Some(grid) }
        } else {
            FrameProjection { projection: camera.projection_for_target(w, h), view: camera.view, grid: None }
        }
    }
}

fn clip_depth(proj: Mat4, ndc: f64) -> f32 {
    // Solve clip_z = ndc * clip_w for -view_z at the center of the camera.
    let z = proj.z_axis.as_dvec4();
    let w = proj.w_axis.as_dvec4();
    ((w.z - ndc * w.w) / (z.z - ndc * z.w)) as f32
}

pub(crate) fn target_from_ndc([tw, th]: [u32; 2], [x, y, w, h]: [i64; 4]) -> Mat4 {
    let [tw, th] = [tw as f32, th as f32];
    let scale = Vec3::new(w as f32 / tw, h as f32 / th, 1.0);
    let shift = Vec3::new((2 * x + w) as f32 / tw - 1.0, 1.0 - (2 * y + h) as f32 / th, 0.0);
    Mat4::from_translation(shift) * Mat4::from_scale(scale)
}
