//! Camera Canvas presentation on the bound camera plane in the independent 3D Scene view.

use crate::canvas_preview::CanvasResources;
use me_base::{AssetGuid, Mat4, Vec2, Vec3, Vec4};
use me_ecs::World;
use me_gpu::OrderedPrimitive;
use me_render::FrameCamera;
use me_scene::{CanvasRenderMode, UiCanvas};
use me_ui::UiRect;
use me_ui_bridge::{CanvasFrame, CanvasRoot, CanvasRuntime, CanvasSprite};

#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraCanvasPlane {
    world_from_plane: Mat4,
    scene_camera: FrameCamera,
    source_camera: FrameCamera,
    source_slot: UiRect,
}

impl CameraCanvasPlane {
    pub(crate) fn new(world: &World, frame: &CanvasFrame, root: &CanvasRoot) -> Option<Self> {
        if root.mode != CanvasRenderMode::ScreenSpaceCamera { return None; }
        let view = frame.view()?;
        let source_camera = view.camera?;
        let scene_camera = view.world_preview?;
        let distance = world.get::<UiCanvas>(root.entity)?.plane_distance;
        let center = source_camera.position + source_camera.forward * distance;
        let point = |x, y| intersect(source_camera, Vec2::new(x, y), center, source_camera.forward).map(|p| p.0);
        let origin = point(-1.0, -1.0)?;
        let [w, h] = root.layout.logical_size;
        let x = (point(1.0, -1.0)? - origin) / w;
        let y = (point(-1.0, 1.0)? - origin) / h;
        Some(Self {
            world_from_plane: Mat4::from_cols(x.extend(0.0), y.extend(0.0), (-source_camera.forward).extend(0.0), origin.extend(1.0)),
            scene_camera, source_camera, source_slot: view.viewport.window_slot,
        })
    }

    pub(crate) fn source_position(self) -> Option<Vec2> {
        self.project_world(self.source_camera.position)
    }

    pub(crate) fn project(self, point: [f32; 2]) -> Option<Vec2> {
        self.project_world(self.world_point(point))
    }

    pub(crate) fn world_point(self, point: [f32; 2]) -> Vec3 {
        self.world_from_plane.transform_point3(Vec2::from_array(point).extend(0.0))
    }

    pub(crate) fn render_projection(self) -> (Mat4, [f32; 4]) {
        (self.scene_camera.target_view_proj() * self.world_from_plane, self.scene_camera.target_clip())
    }

    fn project_world(self, point: Vec3) -> Option<Vec2> {
        let ndc = project(self.scene_camera, point)?;
        Some(window_from_ndc(self.source_slot, ndc))
    }

    /// Map the Scene cursor's intersection on this plane to the bound camera's input coordinates.
    pub(crate) fn cursor_to_canvas(self, point: [f32; 2]) -> Option<([f32; 2], bool)> {
        let slot = self.source_slot;
        let fraction = (Vec2::from_array(point) - Vec2::new(slot.x, slot.y)) / Vec2::new(slot.width, slot.height);
        let ndc = Vec2::new(2.0 * fraction.x - 1.0, 1.0 - 2.0 * fraction.y);
        let origin = self.world_from_plane.w_axis.truncate();
        let (world, within_scene_depth) = intersect(self.scene_camera, ndc, origin, self.source_camera.forward)?;
        let source = project(self.source_camera, world)?;
        let [x, y, w, h] = self.source_camera.projection_rect.map(|axis| axis as f32);
        let [_, _, tw, th] = self.scene_camera.projection_rect.map(|axis| axis as f32);
        let rect = UiRect { x: slot.x + x / tw * slot.width, y: slot.y + y / th * slot.height, width: w / tw * slot.width, height: h / th * slot.height };
        Some((window_from_ndc(rect, source).to_array(), within_scene_depth))
    }
}

fn project(camera: FrameCamera, world: Vec3) -> Option<Vec2> {
    let clip = camera.view_proj * world.extend(1.0);
    (clip.is_finite() && clip.w > 0.0).then(|| clip.truncate().truncate() / clip.w)
}

fn window_from_ndc(slot: UiRect, ndc: Vec2) -> Vec2 {
    Vec2::new(slot.x + (ndc.x + 1.0) * 0.5 * slot.width, slot.y + (1.0 - ndc.y) * 0.5 * slot.height)
}

fn intersect(camera: FrameCamera, ndc: Vec2, origin: Vec3, normal: Vec3) -> Option<(Vec3, bool)> {
    let unproject = |z| {
        let p = camera.inv_view_proj * Vec4::new(ndc.x, ndc.y, z, 1.0);
        p.truncate() / p.w
    };
    let start = unproject(0.0);
    let segment = unproject(1.0) - start;
    let length = segment.length();
    let denom = normal.dot(segment.try_normalize()?);
    if denom.abs() <= 1e-6 { return None; }
    let distance = normal.dot(origin - start) / denom;
    let point = start + segment * (distance / length);
    point.is_finite().then_some((point, (0.0..=length).contains(&distance)))
}

pub(crate) fn append(runtime: &CanvasRuntime, world: &World, resources: &mut CanvasResources<'_>,
    resolve: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>,
) {
    let frame = runtime.frame();
    let planes: std::collections::HashMap<_, _> = frame.roots.iter().filter_map(|root| {
        let plane = CameraCanvasPlane::new(world, frame, root)?;
        Some((root.entity, plane.render_projection()))
    }).collect();
    runtime.append_scene_camera_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, |root| planes.get(&root.entity).copied(), out);
}
