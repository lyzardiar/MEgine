use crate::canvas::CanvasRoot;
use me_base::{Mat3, Mat4, Vec2, Vec3, Vec4};
use me_gpu::OrderedQuadSpace;
use me_render::{CameraProjection, FrameCamera};
use me_scene::UiCanvas;
use me_ui::UiRect;
use me_ui::rect_layout::{CanvasRect, CanvasViewport};

#[cfg(test)]
mod scene_text_tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScreenMap {
    pub rect: UiRect,
    pub size: Vec2,
}

impl ScreenMap {
    fn scale(self) -> Vec2 { Vec2::new(self.rect.width, -self.rect.height) / self.size }
    fn origin(self) -> Vec2 { Vec2::new(self.rect.x, self.rect.y + self.rect.height) }
    pub fn to_target(self, point: Vec2) -> Vec2 { self.origin() + point * self.scale() }
    pub fn to_plane(self, point: Vec2) -> Vec2 { (point - self.origin()) / self.scale() }
    pub fn target_from_plane(self) -> Mat4 { mat4_from_2d(Mat3::from_scale_angle_translation(self.scale(), 0.0, self.origin())) }

    pub fn overlay_target(self, point: Vec2, snap: bool) -> Vec2 {
        let x = f64::from(self.rect.x) + f64::from(point.x) * f64::from(self.rect.width) / f64::from(self.size.x);
        let y = f64::from(self.rect.y) + (f64::from(self.size.y) - f64::from(point.y)) * f64::from(self.rect.height) / f64::from(self.size.y);
        Vec2::from_array([x, y].map(|edge| if snap { edge.round() as f32 } else { edge as f32 }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CanvasProjection {
    pub plane_to_clip: Mat4,
    pub visible: UiRect,
    pub screen: Option<ScreenMap>,
    target_size: Vec2,
    world: Option<(FrameCamera, Plane)>,
}

impl CanvasProjection {
    pub fn overlay(target_size: [u32; 2], screen: ScreenMap) -> Self {
        Self {
            plane_to_clip: OrderedQuadSpace::Screen(target_size).view_proj() * screen.target_from_plane(),
            visible: screen.rect, screen: Some(screen), target_size: target_size.map(|value| value as f32).into(), world: None,
        }
    }

    pub fn scene_overlay(target_size: [u32; 2], camera: FrameCamera, reference: CanvasViewport, logical: Vec2) -> Option<Self> {
        let plane = overlay_plane(reference, logical);
        Self::world(target_size, camera, plane, None)
    }

    pub fn camera(target_size: [u32; 2], camera: FrameCamera, screen: ScreenMap, distance: f32) -> Option<Self> {
        let center = camera.position + camera.forward * distance;
        let corner = |x, y| ray(camera, Vec2::new(x, y))?.intersect(center, camera.forward).map(|(point, _)| point);
        let origin = corner(-1.0, -1.0)?;
        let x = (corner(1.0, -1.0)? - origin) / screen.size.x;
        let y = (corner(-1.0, 1.0)? - origin) / screen.size.y;
        let transform = Mat4::from_cols(x.extend(0.0), y.extend(0.0), (-camera.forward).extend(0.0), origin.extend(1.0));
        Self::world(target_size, camera, transform, Some(screen))
    }

    pub fn world(target_size: [u32; 2], camera: FrameCamera, world_from_plane: Mat4, screen: Option<ScreenMap>) -> Option<Self> {
        let mut plane = Plane::new(world_from_plane)?;
        let plane_to_clip = camera.target_view_proj() * world_from_plane;
        if !plane_to_clip.is_finite() { return None; }
        let target_size = Vec2::from_array(target_size.map(|value| value as f32));
        if screen.is_none() && camera.projection == CameraProjection::Orthographic && plane_to_clip.row(3) == Vec4::W {
            // Invert in target pixels to avoid cancellation through NDC at hard edges.
            let half = Vec2::new(target_size.x, -target_size.y) * 0.5;
            let xy = |v: Vec4| v.truncate().truncate();
            let origin = half * (xy(plane_to_clip.w_axis) + Vec2::new(1.0, -1.0));
            let target_from_plane = Mat3::from_cols((half * xy(plane_to_clip.x_axis)).extend(0.0),
                (half * xy(plane_to_clip.y_axis)).extend(0.0), origin.extend(1.0));
            plane.target_to_plane = target_from_plane.try_inverse().filter(Mat3::is_finite);
        }
        let [x, y, width, height] = camera.target_clip();
        Some(Self {
            plane_to_clip, visible: UiRect { x, y, width, height }, screen,
            target_size, world: Some((camera, plane)),
        })
    }

    pub(crate) fn scene_text_raster_scale(self, local_to_plane: Mat3) -> Option<f32> {
        let (camera, _) = self.world?;
        if self.screen.is_some() || camera.projection != CameraProjection::Orthographic { return None; }
        quantized_scene_glyph_scale(self.plane_to_clip * mat4_from_2d(local_to_plane), self.target_size)
    }

    pub fn project(self, point: Vec2) -> Option<Vec2> {
        let clip = self.plane_to_clip * Vec4::new(point.x, point.y, 0.0, 1.0);
        if !clip.is_finite() || clip.w <= 0.0 { return None; }
        let target = (Vec2::new(clip.x, -clip.y) / clip.w + Vec2::ONE) * self.target_size * 0.5;
        target.is_finite().then_some(target)
    }

    pub fn unproject(self, target: Vec2) -> Option<(Vec2, bool)> {
        let Some((camera, plane)) = self.world else { return Some((self.screen?.to_plane(target), true)); };
        let ray = ray(camera, ndc(camera, target))?;
        let (point, in_frustum) = ray.intersect(plane.origin, plane.normal)?;
        let point = plane.target_to_plane.map_or_else(|| plane.inverse.transform_point3(point).truncate(), |inverse| inverse.transform_point2(target));
        point.is_finite().then_some((point, in_frustum))
    }

    pub(crate) fn unproject_forward(self, target: Vec2) -> Option<Vec2> {
        let point = if let Some((camera, plane)) = self.world {
            if !camera.inv_view_proj.is_finite() || camera.projection_rect[2] <= 0 || camera.projection_rect[3] <= 0 { return None; }
            let ray = ray(camera, ndc(camera, target))?;
            let distance = ray.intersection_distance(plane.origin, plane.normal)?;
            if distance < 0.0 { return None; }
            plane.inverse.transform_point3(ray.start + distance * ray.direction).truncate()
        } else {
            self.screen?.to_plane(target)
        };
        point.is_finite().then_some(point)
    }
}

fn ndc(camera: FrameCamera, target: Vec2) -> Vec2 {
    let [x, y, w, h] = camera.projection_rect.map(|v| v as f32);
    let fraction = (target - Vec2::new(x, y)) / Vec2::new(w, h);
    Vec2::new(2.0 * fraction.x - 1.0, 1.0 - 2.0 * fraction.y)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Plane {
    origin: Vec3,
    normal: Vec3,
    inverse: Mat4,
    target_to_plane: Option<Mat3>,
}

impl Plane {
    fn new(mut transform: Mat4) -> Option<Self> {
        if !transform.is_finite() { return None; }
        let normal = transform.x_axis.truncate().try_normalize()?.cross(transform.y_axis.truncate().try_normalize()?).try_normalize()?;
        transform.z_axis = normal.extend(0.0);
        let inverse = transform.try_inverse()?;
        inverse.is_finite().then_some(Self { origin: transform.w_axis.truncate(), normal, inverse, target_to_plane: None })
    }
}

struct RaySegment {
    start: Vec3,
    direction: Vec3,
    length: f32,
}

impl RaySegment {
    fn intersection_distance(&self, plane_origin: Vec3, plane_normal: Vec3) -> Option<f32> {
        let denom = plane_normal.dot(self.direction);
        if denom.abs() <= 1e-6 { return None; }
        let distance = plane_normal.dot(plane_origin - self.start) / denom;
        distance.is_finite().then_some(distance)
    }

    fn intersect(&self, plane_origin: Vec3, plane_normal: Vec3) -> Option<(Vec3, bool)> {
        let distance = self.intersection_distance(plane_origin, plane_normal)?;
        let point = self.start + distance * self.direction;
        point.is_finite().then_some((point, distance >= 0.0 && distance <= self.length))
    }
}

fn ray(camera: FrameCamera, ndc: Vec2) -> Option<RaySegment> {
    let unproject = |z| {
        let p = camera.inv_view_proj * Vec4::new(ndc.x, ndc.y, z, 1.0);
        (p.is_finite() && p.w != 0.0).then(|| p.truncate() / p.w)
    };
    let start = unproject(0.0)?;
    let delta = unproject(1.0)? - start;
    Some(RaySegment { start, direction: delta.try_normalize()?, length: delta.length() })
}

pub fn overlay_plane(reference: CanvasViewport, logical: Vec2) -> Mat4 {
    let size = Vec2::new(reference.window_slot.width, reference.window_slot.height) * 0.01;
    let scale = size / logical;
    Mat4::from_scale_rotation_translation(Vec3::new(scale.x, scale.y, 1.0), me_base::Quat::IDENTITY, (-size * 0.5).extend(0.0))
}

fn quantized_scene_glyph_scale(local_to_clip: Mat4, target_size: Vec2) -> Option<f32> {
    if !local_to_clip.is_finite() || local_to_clip.row(3) != Vec4::W { return None; }
    let half = target_size * 0.5;
    let x = local_to_clip.x_axis.truncate().truncate() * half;
    let y = local_to_clip.y_axis.truncate().truncate() * half;
    if !x.is_finite() || !y.is_finite() || x.x <= 0.0 || y.y <= 0.0
        || x.y.abs() > x.x * 1e-5 || y.x.abs() > y.y * 1e-5 { return None; }
    // Five fixed sizes per font and glyph. Ignore tiny differences when the viewport is resized.
    Some((4.0 * x.x.max(y.y).clamp(1.0, 2.0)).round() * 0.25)
}

pub(crate) fn mat4_from_2d(transform: Mat3) -> Mat4 {
    let [x, y, origin] = [transform.x_axis, transform.y_axis, transform.z_axis];
    Mat4::from_cols(Vec4::new(x.x, x.y, 0.0, x.z), Vec4::new(y.x, y.y, 0.0, y.z), Vec4::Z, Vec4::new(origin.x, origin.y, 0.0, origin.z))
}

pub(crate) fn bounds(rect: CanvasRect, mut project: impl FnMut(Vec2) -> Option<Vec2>) -> Option<UiRect> {
    let [left, bottom] = rect.min;
    let [right, top] = rect.max;
    let tl = project(Vec2::new(left, top))?;
    let tr = project(Vec2::new(right, top))?;
    let bl = project(Vec2::new(left, bottom))?;
    let br = project(Vec2::new(right, bottom))?;
    let min = tl.min(tr).min(bl).min(br);
    let size = tl.max(tr).max(bl).max(br) - min;
    Some(UiRect { x: min.x, y: min.y, width: size.x, height: size.y })
}

pub(crate) fn snap_to_screen(rect: CanvasRect, transform: Mat3, screen: ScreenMap) -> Mat3 {
    let size = rect.size();
    if size.min_element() <= 0.0 { return transform; }
    let min = Vec2::from_array(rect.min);
    let point = |p| screen.to_target(transform.transform_point2(p));
    let origin = point(min);
    let x = point(min + Vec2::new(size.x, 0.0));
    let y = point(min + Vec2::new(0.0, size.y));
    let origin = screen.to_plane(origin.round());
    let x = (screen.to_plane(x.round()) - origin) / size.x;
    let y = (screen.to_plane(y.round()) - origin) / size.y;
    Mat3::from_cols(x.extend(0.0), y.extend(0.0), (origin - x * min.x - y * min.y).extend(1.0))
}

pub(crate) fn axis_aligned(transform: Mat3) -> bool {
    let [x, y] = [transform.x_axis.truncate(), transform.y_axis.truncate()];
    (x.y.abs() <= 1e-6 && y.x.abs() <= 1e-6) || (x.x.abs() <= 1e-6 && y.y.abs() <= 1e-6)
}

pub(crate) fn snap_overlay_geometry(screen: ScreenMap, local: CanvasRect, logical: CanvasRect, mut transform: Mat3, legacy: bool) -> (Mat3, UiRect) {
    let size = local.size();
    let min = Vec2::from_array(local.min);
    let [origin, x, y] = if legacy {
        let [left, bottom] = logical.min;
        let [right, top] = logical.max;
        [Vec2::new(left, bottom), Vec2::new(right, bottom), Vec2::new(left, top)]
    } else {
        // Remove the off-axis components before rounding exact half-pixel edges.
        if transform.x_axis.y.abs() <= 1e-6 && transform.y_axis.x.abs() <= 1e-6 {
            transform.x_axis.y = 0.0;
            transform.y_axis.x = 0.0;
        } else {
            transform.x_axis.x = 0.0;
            transform.y_axis.y = 0.0;
        }
        [min, Vec2::new(local.max[0], min.y), Vec2::new(min.x, local.max[1])].map(|point| transform.transform_point2(point))
    }.map(|point| screen.overlay_target(point, true));
    let first = origin.min(x).min(y);
    let extent = origin.max(x).max(y) - first;
    let rect = UiRect { x: first.x, y: first.y, width: extent.x, height: extent.y };
    if size.min_element() <= 0.0 { return (transform, rect); }
    let plane_origin = screen.to_plane(origin);
    let x = ((x - origin) / screen.scale()) / size.x;
    let y = ((y - origin) / screen.scale()) / size.y;
    (Mat3::from_cols(x.extend(0.0), y.extend(0.0), (plane_origin - x * min.x - y * min.y).extend(1.0)), rect)
}

pub(crate) fn paint_geometry(root: CanvasRoot, authored: UiCanvas, local: CanvasRect, logical: CanvasRect, plane_from_local: Mat3, legacy: bool) -> (Mat3, UiRect) {
    let screen = root.projection.screen.or_else(|| root.is_projected_overlay().then(|| ScreenMap {
        rect: root.layout.viewport.target_rect(), size: root.layout.logical_size.into(),
    }));
    if legacy {
        let rect = root.layout.to_target(logical, authored.pixel_perfect);
        let screen = screen.unwrap();
        let local_size = local.size();
        if local_size.min_element() <= 0.0 { return (plane_from_local, rect); }
        let min = screen.to_plane(Vec2::new(rect.x, rect.y + rect.height));
        let max = screen.to_plane(Vec2::new(rect.x + rect.width, rect.y));
        let scale = (max - min) / local_size;
        let transform = Mat3::from_scale_angle_translation(scale, 0.0, min - scale * Vec2::from_array(local.min));
        (transform, rect)
    } else {
        let transform = if let Some(screen) = screen && authored.pixel_perfect && axis_aligned(plane_from_local) {
            snap_to_screen(local, plane_from_local, screen)
        } else { plane_from_local };
        let rect = bounds(local, |p| root.projection.project(transform.transform_point2(p))).unwrap_or_default();
        (transform, rect)
    }
}
