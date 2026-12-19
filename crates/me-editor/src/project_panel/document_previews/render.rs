use super::assets::Texture;
use glam::{Mat2, Mat4, Vec2, Vec3};
use image::{Pixel, Rgba, RgbaImage};
use me_ecs::WorldTransform;
use me_render::{Camera3D, CameraClearFlags, CameraProjection, ExtractedCamera};
use me_ui::rect_layout::CanvasRect;
use std::rc::Rc;

const MAX_FRAGMENT_WORK: usize = 3_000_000;

#[derive(Clone)]
pub(super) struct Draw {
    pose: Mat4,
    rect: CanvasRect,
    texture: Option<Texture>,
    tint: [f32; 4],
    flip: [bool; 2],
    key: (u8, i32, i32, i32, usize),
    sampling: Sampling,
    pub(super) clips: Vec<Clip>,
}

#[derive(Clone, Copy)]
enum Sampling {
    Simple,
    Sliced { x: Axis, y: Axis },
    Filled(me_base::ImageFillGeometry),
}

#[derive(Clone, Copy)]
struct Axis { src: [f32; 2], dst: [f32; 2] }

impl Axis {
    fn new(target: f32, source: f32, low: f32, high: f32, units: f32) -> Option<Self> {
        let borders = low + high;
        if ![target, source, low, high, units].into_iter().all(f32::is_finite)
            || target <= 0.0 || source <= 0.0 || units <= 0.0 || low < 0.0 || high < 0.0 || borders > source { return None; }
        let dst = if borders * units > target { [low / borders; 2] }
            else { [low * units / target, 1.0 - high * units / target] };
        Some(Self { src: [low / source, 1.0 - high / source], dst })
    }
    fn map(self, t: f32) -> f32 {
        let [a, b] = self.dst;
        let [u, v] = self.src;
        if t < a { t / a * u }
        else if t < b { u + (t - a) / (b - a) * (v - u) }
        else if b < 1.0 { v + (t - b) / (1.0 - b) * (1.0 - v) }
        else { 1.0 }
    }
}

/// Bound the actual Canvas rectangle, optionally sampling its authored mask alpha.
#[derive(Clone)]
pub(super) struct Clip {
    origin: Vec2,
    inverse: Mat2,
    mask: Option<(Rc<Draw>, f32)>,
}

impl Clip {
    pub(super) fn rect(rect: CanvasRect, pose: Mat4) -> Option<Self> {
        let quad = Draw::new(rect, pose, None, [1.0; 4], [false; 2], (2, 0, 0, 0, 0))?.quad(Mat4::IDENTITY);
        let axes = Mat2::from_cols(quad.x.truncate(), quad.y.truncate());
        let det = axes.determinant();
        if !quad.origin.is_finite() || !det.is_finite() || det.abs() < 1e-8 { return None; }
        Some(Self { origin: quad.origin.truncate(), inverse: axes.inverse(), mask: None })
    }

    pub(super) fn mask(mut draw: Draw, cutoff: f32) -> Option<Self> {
        if !cutoff.is_finite() { return None; }
        let mut clip = Self::rect(draw.rect, draw.pose)?;
        draw.tint = [1.0; 4];
        clip.mask = Some((Rc::new(draw), cutoff.clamp(0.0, 1.0)));
        Some(clip)
    }

    fn contains(&self, point: Vec2) -> bool {
        let uv = self.inverse * (point - self.origin);
        (0.0..1.0).contains(&uv.x) && (0.0..1.0).contains(&uv.y)
            && self.mask.as_ref().is_none_or(|(draw, cutoff)| {
                let alpha = draw.pixel(uv)[3] as f32 / 255.0;
                alpha > 0.0 && alpha >= *cutoff
            })
    }
}

impl Draw {
    pub(super) fn new(rect: CanvasRect, pose: Mat4, texture: Option<Texture>, tint: [f32; 4],
        flip: [bool; 2], key: (u8, i32, i32, i32, usize)) -> Option<Self>
    {
        if !pose.is_finite() || !rect.size().is_finite() || rect.size().min_element() < 0.0
            || tint.iter().any(|value| !value.is_finite()) { return None; }
        Some(Self { pose, rect, texture, tint: tint.map(|v| v.clamp(0.0, 1.0)), flip, key, sampling: Sampling::Simple, clips: Vec::new() })
    }

    pub(super) fn canvas_sampling(mut self, image: &me_scene::UiImage) -> Option<Self> {
        use me_base::SpriteDrawMode;
        self.sampling = match image.draw_mode {
            SpriteDrawMode::Simple => Sampling::Simple,
            SpriteDrawMode::Filled => Sampling::Filled(image.fill.build_geometry()),
            SpriteDrawMode::Sliced => {
                let Some(texture) = &self.texture else { return Some(self); };
                let [_, _, w, h] = texture.region.rect_px;
                let [left, bottom, right, top] = texture.region.border;
                let size = self.rect.size();
                let units = (100.0 / texture.region.pixels_per_unit.max(1.0)) / image.effective_pixels_per_unit_multiplier();
                Sampling::Sliced { x: Axis::new(size.x, w as f32, left, right, units)?, y: Axis::new(size.y, h as f32, bottom, top, units)? }
            }
            SpriteDrawMode::Tiled => return None,
        };
        Some(self)
    }

    fn in_screen(&self) -> bool { self.key.0 == 2 }

    fn quad(&self, plane: Mat4) -> Quad {
        let transform = plane * self.pose;
        let position = Vec2::from_array(self.rect.min).extend(0.0);
        let size = self.rect.size();
        Quad {
            origin: transform.transform_point3(position),
            x: transform.transform_vector3(Vec3::X * size.x),
            y: transform.transform_vector3(Vec3::Y * size.y),
        }
    }

    fn pixel(&self, mut uv: Vec2) -> Rgba<u8> {
        use me_base::ImageFillGeometry;
        match self.sampling {
            Sampling::Simple | Sampling::Filled(ImageFillGeometry::Full) => {}
            Sampling::Sliced { x, y } => { uv = Vec2::new(x.map(uv.x), y.map(uv.y)); }
            Sampling::Filled(ImageFillGeometry::Empty) => return Rgba([0; 4]),
            Sampling::Filled(ImageFillGeometry::Bar([l, t, r, b])) => {
                if !(l..r).contains(&uv.x) || !(t..b).contains(&(1.0 - uv.y)) { return Rgba([0; 4]); }
            }
            Sampling::Filled(ImageFillGeometry::Radial(polygons)) => {
                let point = Vec2::new(uv.x, 1.0 - uv.y);
                if !polygons.iter().any(|polygon| {
                    let points = polygon.as_slice();
                    let mut sign = 0.0f32;
                    points.iter().zip(points.iter().cycle().skip(1)).all(|(&a, &b)| {
                        let cross = (b - a).perp_dot(point - a);
                        if cross.abs() <= 1e-6 { return true; }
                        if sign == 0.0 { sign = cross.signum(); }
                        cross.signum() == sign
                    })
                }) { return Rgba([0; 4]); }
            }
        }
        let mut sample = self.texture.as_ref().map_or([255.0; 4], |texture| {
            let u = if self.flip[0] { 1.0 - uv.x } else { uv.x };
            let v = if self.flip[1] { uv.y } else { 1.0 - uv.y };
            sample_sprite(texture, u, v)
        });
        for (channel, tint) in sample.iter_mut().zip(self.tint) { *channel *= tint; }
        Rgba(sample.map(|v| v.round() as u8))
    }
}

fn sample_sprite(texture: &Texture, u: f32, v: f32) -> [f32; 4] {
    let [x, y, width, height] = texture.region.rect_px;
    let pixel = |dx, dy| texture.pixels[(x + dx, y + dy)].0.map(f32::from);
    if texture.region.filter_mode == me_asset::SpriteFilterMode::Nearest {
        return pixel(((u * width as f32) as u32).min(width - 1), ((v * height as f32) as u32).min(height - 1));
    }
    let coord = |uv: f32, extent: u32| {
        let at = (uv * extent as f32 - 0.5).clamp(0.0, (extent - 1) as f32);
        let lo = at as u32;
        (lo, (lo + 1).min(extent - 1), at.fract())
    };
    let (left, right, fx) = coord(u, width);
    let (top, bottom, fy) = coord(v, height);
    let a = pixel(left, top);
    let b = pixel(right, top);
    let c = pixel(left, bottom);
    let d = pixel(right, bottom);
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

pub(super) struct Picture {
    pub draws: Vec<Draw>,
    viewport: Vec2,
    camera: Option<Camera>,
    pub(super) require_foreground: bool,
}

struct Camera {
    view: Mat4,
    near: f32,
    far: f32,
    half: Vec2,
    clear: Rgba<u8>,
}

impl Picture {
    pub(super) fn new(viewport: [u32; 2], camera: Option<(Camera3D, Mat4)>) -> Option<Self> {
        let viewport = Vec2::new(viewport[0] as f32, viewport[1] as f32);
        let aspect = viewport.x / viewport.y;
        let camera = if let Some((camera, model)) = camera {
            if camera.projection != CameraProjection::Orthographic || camera.pixel_perfect_2d.is_some()
                || camera.clear_flags != CameraClearFlags::SolidColor
                || [camera.near, camera.far, camera.orthographic_size].into_iter().any(|n| !n.is_finite())
                || camera.clear_color.into_iter().any(|n| !n.is_finite()) { return None; }
            let extracted = ExtractedCamera::from_component(
                &camera, &WorldTransform { matrix: model.to_cols_array() }, aspect, None,
            );
            if !extracted.view.is_finite() || extracted.view.determinant() == 0.0 { return None; }
            let half = Vec2::new(extracted.proj.x_axis.x.recip(), extracted.proj.y_axis.y.recip());
            if !half.is_finite() || half.min_element() <= 0.0 { return None; }
            let near = camera.near.max(0.01);
            let far = camera.far.max(near + 0.01);
            let clear = Rgba(camera.clear_color.map(|v| (255.0 * v.clamp(0.0, 1.0)).round() as u8));
            Some(Camera { view: extracted.view, near, far, half, clear })
        } else { None };
        Some(Self { draws: Vec::new(), viewport, camera, require_foreground: false })
    }
}

struct Quad {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
}

impl Quad {
    fn bounds(&self) -> (Vec2, Vec2) {
        let a = self.origin.truncate();
        let b = (self.origin + self.x).truncate();
        let c = (self.origin + self.y).truncate();
        let d = (self.origin + self.x + self.y).truncate();
        (a.min(b).min(c).min(d), a.max(b).max(c).max(d))
    }
}

pub(super) fn rasterize(mut picture: Picture, edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    if picture.draws.is_empty() { return None; }
    picture.draws.sort_unstable_by_key(|draw| draw.key);
    let draw_bounds = picture.draws.iter().filter(|draw| !draw.in_screen())
        .map(|draw| draw.quad(Mat4::IDENTITY).bounds())
        .reduce(|(lo, hi), (min, max)| (lo.min(min), hi.max(max)));
    let screen = picture.draws.iter().any(Draw::in_screen);
    let (view, lower, upper, depth, clear) = if let Some(camera) = &picture.camera {
        (camera.view, -camera.half, camera.half, Some([camera.near, camera.far]), camera.clear)
    } else if let Some((lower, upper)) = draw_bounds {
        let center = (lower + upper) * 0.5;
        let mut half = ((upper - lower) * 0.58).max(Vec2::splat(0.01));
        let aspect = if screen { picture.viewport.x / picture.viewport.y } else { (half.x / half.y).clamp(0.25, 4.0) };
        half.x = half.x.max(half.y * aspect);
        half.y = half.y.max(half.x / aspect);
        (Mat4::IDENTITY, center - half, center + half, None, Rgba([0; 4]))
    } else {
        (Mat4::IDENTITY, Vec2::ZERO, picture.viewport, None, Rgba([0; 4]))
    };
    let size = upper - lower;
    if !size.is_finite() || size.min_element() <= 0.0 { return None; }
    let pixels = (size / size.max_element() * edge as f32).round().max(Vec2::ONE);
    let mut output = RgbaImage::from_pixel(pixels.x as u32, pixels.y as u32, clear);
    let mut remaining = MAX_FRAGMENT_WORK;
    let mut painted = false;
    let mut foreground = picture.require_foreground.then(|| vec![0u8; pixels.x as usize * pixels.y as usize]);
    for draw in picture.draws {
        if cancelled() { return None; }
        let (plane, start, span, clip) = if draw.in_screen() { (Mat4::IDENTITY, Vec2::ZERO, picture.viewport, None) }
            else { (view, lower, size, depth) };
        let quad = draw.quad(plane);
        let map = |xy: Vec2| (xy - start) / span * pixels;
        let origin = map(quad.origin.truncate());
        let dx = quad.x.truncate() / span * pixels;
        let dy = quad.y.truncate() / span * pixels;
        let axes = Mat2::from_cols(dx, dy);
        let det = axes.determinant();
        if !origin.is_finite() || !det.is_finite() || det.abs() < 1e-8 { continue; }
        let inv = axes.inverse();
        let screen_quad = Quad { origin: origin.extend(0.0), x: dx.extend(0.0), y: dy.extend(0.0) };
        let (min, max) = screen_quad.bounds();
        let min = min.floor().clamp(Vec2::ZERO, pixels);
        let max = max.ceil().clamp(Vec2::ZERO, pixels);
        let (left, right, bottom, top) = (min.x as u32, max.x as u32, min.y as u32, max.y as u32);
        let area = ((right - left) * (top - bottom)) as usize;
        remaining = remaining.checked_sub(area.checked_mul(1 + draw.clips.len())?)?;
        let is_foreground = (area as f32) < pixels.x * pixels.y * 0.85;
        for y in bottom..top {
            if cancelled() { return None; }
            for x in left..right {
                let uv = inv * (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - origin);
                if !(0.0..1.0).contains(&uv.x) || !(0.0..1.0).contains(&uv.y) { continue; }
                let point = start + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / pixels * span;
                if !draw.clips.iter().all(|clip| clip.contains(point)) { continue; }
                if let Some([near, far]) = clip {
                    let distance = -(quad.origin.z + quad.x.z * uv.x + quad.y.z * uv.y);
                    if !(near..=far).contains(&distance) { continue; }
                }
                let color = draw.pixel(uv);
                if color[3] == 0 { continue; }
                if let Some(coverage) = &mut foreground {
                    let value = &mut coverage[(y * pixels.x as u32 + x) as usize];
                    let alpha = u16::from(color[3]);
                    let behind = u16::from(*value) * (255 - alpha) / 255;
                    *value = (behind + if is_foreground { alpha } else { 0 }) as u8;
                }
                output[(x, pixels.y as u32 - 1 - y)].blend(&color);
                painted = true;
            }
        }
    }
    if foreground.is_some_and(|coverage| coverage.iter().filter(|&&value| value >= 32).take(2).count() < 2) { return None; }
    painted.then_some(output)
}
