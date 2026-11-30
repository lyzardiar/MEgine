use me_base::{Mat3, Mat4, Vec2, Vec3, Vec4};
use me_gpu::{OrderedQuad, OrderedQuadSpace, OrientedClip, ProjectedQuad};
use me_render::FrameCamera;
use me_ui::UiRect;
use me_ui::canvas_clip::ClipRect;
use me_ui::rect_layout::CanvasRect;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenMap {
    pub rect: UiRect,
    pub size: Vec2,
}

impl ScreenMap {
    fn scale(self) -> Vec2 { Vec2::new(self.rect.width, -self.rect.height) / self.size }
    fn origin(self) -> Vec2 { Vec2::new(self.rect.x, self.rect.y + self.rect.height) }
    pub fn to_target(self, point: Vec2) -> Vec2 { self.origin() + point * self.scale() }
    pub fn to_plane(self, point: Vec2) -> Vec2 { (point - self.origin()) / self.scale() }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CanvasProjection {
    pub plane_to_clip: Mat4,
    pub visible: UiRect,
    pub screen: Option<ScreenMap>,
    target_size: Vec2,
    world: Option<(FrameCamera, Plane)>,
}

impl CanvasProjection {
    pub fn overlay(target_size: [u32; 2], screen: ScreenMap) -> Self {
        let target_from_plane = Mat3::from_scale_angle_translation(screen.scale(), 0.0, screen.origin());
        Self {
            plane_to_clip: OrderedQuadSpace::Screen(target_size).view_proj() * mat4_from_2d(target_from_plane),
            visible: screen.rect, screen: Some(screen), target_size: target_size.map(|value| value as f32).into(), world: None,
        }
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
        let plane = Plane::new(world_from_plane)?;
        let plane_to_clip = camera.target_view_proj() * world_from_plane;
        if !plane_to_clip.is_finite() { return None; }
        let [x, y, width, height] = camera.target_clip();
        Some(Self {
            plane_to_clip, visible: UiRect { x, y, width, height }, screen,
            target_size: target_size.map(|value| value as f32).into(), world: Some((camera, plane)),
        })
    }

    pub fn project(self, point: Vec2) -> Option<Vec2> {
        let clip = self.plane_to_clip * Vec4::new(point.x, point.y, 0.0, 1.0);
        if !clip.is_finite() || clip.w <= 0.0 { return None; }
        let target = (Vec2::new(clip.x, -clip.y) / clip.w + Vec2::ONE) * self.target_size * 0.5;
        target.is_finite().then_some(target)
    }

    pub fn unproject(self, target: Vec2) -> Option<(Vec2, bool)> {
        let Some((camera, plane)) = self.world else { return Some((self.screen?.to_plane(target), true)); };
        let [x, y, w, h] = camera.projection_rect.map(|v| v as f32);
        let fraction = (target - Vec2::new(x, y)) / Vec2::new(w, h);
        let ndc = Vec2::new(2.0 * fraction.x - 1.0, 1.0 - 2.0 * fraction.y);
        let (point, in_frustum) = ray(camera, ndc)?.intersect(plane.origin, plane.normal)?;
        let point = plane.inverse.transform_point3(point).truncate();
        point.is_finite().then_some((point, in_frustum))
    }
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    origin: Vec3,
    normal: Vec3,
    inverse: Mat4,
}

impl Plane {
    fn new(mut transform: Mat4) -> Option<Self> {
        if !transform.is_finite() { return None; }
        let normal = transform.x_axis.truncate().try_normalize()?.cross(transform.y_axis.truncate().try_normalize()?).try_normalize()?;
        transform.z_axis = normal.extend(0.0);
        let inverse = transform.try_inverse()?;
        inverse.is_finite().then_some(Self { origin: transform.w_axis.truncate(), normal, inverse })
    }
}

struct RaySegment {
    start: Vec3,
    direction: Vec3,
    length: f32,
}

impl RaySegment {
    fn intersect(&self, plane_origin: Vec3, plane_normal: Vec3) -> Option<(Vec3, bool)> {
        let denom = plane_normal.dot(self.direction);
        if denom.abs() <= 1e-6 { return None; }
        let distance = plane_normal.dot(plane_origin - self.start) / denom;
        let point = self.start + distance * self.direction;
        point.is_finite().then_some((point, distance >= 0.0 && distance <= self.length))
    }
}

fn ray(camera: FrameCamera, ndc: Vec2) -> Option<RaySegment> {
    let unproject = |z| {
        let p = camera.inv_view_proj * Vec4::new(ndc.x, ndc.y, z, 1.0);
        p.truncate() / p.w
    };
    let start = unproject(0.0);
    let delta = unproject(1.0) - start;
    Some(RaySegment { start, direction: delta.try_normalize()?, length: delta.length() })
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

/// Use the render path's polygon intersection and zero-area rejection.
pub(crate) fn clip_has_area<'a>(rect: CanvasRect, plane_from_local: Mat3, projection: CanvasProjection, chain: impl Iterator<Item = &'a ClipRect>) -> bool {
    let mut clips = Vec::new();
    for clip in chain {
        let Some(inverse) = clip.plane_to_local else { return false; };
        let size = clip.rect.size();
        clips.push(OrientedClip::new([clip.rect.min[0], clip.rect.min[1], size.x, size.y], mat4_from_2d(inverse)));
    }
    clips.reverse();
    let size = rect.size();
    let quad = OrderedQuad::solid([rect.min[0], rect.min[1], size.x, size.y], [1.0; 4], 0.0, None);
    ProjectedQuad::new(quad, mat4_from_2d(plane_from_local), projection.plane_to_clip, &clips, None).is_some()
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
