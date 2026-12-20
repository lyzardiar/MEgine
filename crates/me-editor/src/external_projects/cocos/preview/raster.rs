use glam::{DVec2, Mat4, Vec2};
use image::{Rgba, RgbaImage};

use super::{PreviewCamera, textures::Frame};
use super::mapping::Mapping;

mod selection;
pub(super) use selection::{Coverage, pick};

pub(super) const MAX_SAMPLES: u64 = 64_000_000;

#[derive(Debug, Clone)]
pub(super) struct Sprite {
    pub(super) mapping: Mapping,
    pub(super) frame: Frame,
    pub(super) world: Mat4,
    pub(super) min: Vec2,
    pub(super) max: Vec2,
    pub(super) color: [u8; 4],
}

pub(super) fn render<'a>(camera: &PreviewCamera, sprites: impl IntoIterator<Item = &'a Sprite>, width: u32, height: u32) -> (RgbaImage, bool) {
    let mut frame = RgbaImage::from_pixel(width, height, Rgba(camera.clear));
    let view = Screen::new(camera, width, height);
    let mut budget = MAX_SAMPLES;
    for sprite in sprites {
        match project(camera, &view, sprite, &mut budget) {
            Ok(Some(layer)) => layer.draw(&mut frame),
            Ok(None) => {}
            Err(()) => return (frame, true),
        }
    }
    (frame, false)
}

struct Screen {
    width: u32,
    height: u32,
    min: Vec2,
    max: Vec2,
    center: Vec2,
    scale: Vec2,
}

pub(super) fn pixel_scale(camera: &PreviewCamera, [width, height]: [u32; 2]) -> Vec2 {
    Screen::new(camera, width, height).scale
}

impl Screen {
    fn new(camera: &PreviewCamera, width: u32, height: u32) -> Self {
        let frame = Vec2::new(width as f32, height as f32);
        let design = DVec2::from_array(camera.design_resolution.map(f64::from));
        let fitted = (design * (frame.as_dvec2() / design).min_element()).as_vec2();
        let margin = (frame - fitted) * 0.5;
        let [x, y, w, h] = camera.viewport;
        let min = margin + fitted * Vec2::new(x, 1.0 - y - h);
        let max = min + fitted * Vec2::new(w, h);
        let scale = (max.y - min.y) * 0.5 / camera.half_height;
        Self { width, height, min, max, center: (min + max) * 0.5, scale: Vec2::new(scale, -scale) }
    }
}

struct Projection<'a> {
    sprite: &'a Sprite,
    camera: &'a PreviewCamera,
    rect: [u32; 4],
    bottom_left: Vec2,
    x_axis: Vec2,
    y_axis: Vec2,
    determinant: f32,
    depth: f32,
    depth_x: f32,
    depth_y: f32,
    full_depth: bool,
    nearest: bool,
    tint: [f32; 4],
}

// All consumers account for the same raster rectangle before sampling.
// An exhausted budget stops traversal, even if the next layer is smaller.
fn project<'a>(camera: &'a PreviewCamera, view: &Screen, sprite: &'a Sprite, budget: &mut u64) -> Result<Option<Projection<'a>>, ()> {
    if sprite.color[3] == 0 { return Ok(None); }
    let local_to_camera = camera.view * sprite.world;
    let bottom_left = local_to_camera.transform_point3(sprite.min.extend(0.0));
    let size = sprite.max - sprite.min;
    let x_axis = local_to_camera.x_axis.truncate() * size.x;
    let y_axis = local_to_camera.y_axis.truncate() * size.y;
    let depth = -bottom_left.z;
    let depth_x = -x_axis.z;
    let depth_y = -y_axis.z;
    let min_depth = depth + depth_x.min(0.0) + depth_y.min(0.0);
    let max_depth = depth + depth_x.max(0.0) + depth_y.max(0.0);
    if max_depth < camera.near || min_depth > camera.far { return Ok(None); }

    let bottom_left = view.center + bottom_left.truncate() * view.scale;
    let x_axis = x_axis.truncate() * view.scale;
    let y_axis = y_axis.truncate() * view.scale;
    let determinant = x_axis.perp_dot(y_axis);
    if !determinant.is_finite() || determinant.abs() < f32::EPSILON { return Ok(None); }
    let min = (bottom_left + x_axis.min(Vec2::ZERO) + y_axis.min(Vec2::ZERO)).max(view.min);
    let max = (bottom_left + x_axis.max(Vec2::ZERO) + y_axis.max(Vec2::ZERO)).min(view.max);
    let [left, top] = (min - Vec2::splat(0.5)).ceil().max(Vec2::ZERO).to_array().map(|edge| edge as u32);
    let [right, bottom] = (max - Vec2::splat(0.5)).ceil().max(Vec2::ZERO).to_array().map(|edge| edge as u32);
    let right = right.min(view.width);
    let bottom = bottom.min(view.height);
    if right <= left || bottom <= top { return Ok(None); }
    let samples = u64::from(right - left) * u64::from(bottom - top);
    let samples = match &sprite.mapping {
        Mapping::Clipped(polygon) => samples.saturating_mul(1 + polygon.len() as u64),
        _ => samples,
    };
    if samples > *budget { return Err(()); }
    *budget -= samples;

    let full_depth = min_depth >= camera.near && max_depth <= camera.far;
    let nearest = sprite.frame.nearest[usize::from(x_axis.length() >= sprite.frame.crop[2] as f32 && y_axis.length() >= sprite.frame.crop[3] as f32)];
    let tint = sprite.color.map(|component| f32::from(component) / 255.0);
    Ok(Some(Projection {
        sprite, camera, rect: [left, top, right, bottom], bottom_left, x_axis, y_axis, determinant,
        depth, depth_x, depth_y, full_depth, nearest, tint,
    }))
}

impl Projection<'_> {
    #[inline]
    fn texel(&self, column: u32, row: u32) -> Option<[f32; 4]> {
        let point = Vec2::new(column as f32 + 0.5, row as f32 + 0.5) - self.bottom_left;
        let u = point.perp_dot(self.y_axis) / self.determinant;
        let v = self.x_axis.perp_dot(point) / self.determinant;
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) { return None; }
        if !self.full_depth && !(self.camera.near..=self.camera.far).contains(&(self.depth + u * self.depth_x + v * self.depth_y)) {
            return None;
        }
        let (u, v) = self.sprite.mapping.uv(u, v)?;
        Some(sample(&self.sprite.frame, u, 1.0 - v, self.nearest))
    }

    fn draw(&self, frame: &mut RgbaImage) {
        let [left, top, right, bottom] = self.rect;
        for row in top..bottom {
            for column in left..right {
                if let Some(source) = self.texel(column, row) {
                    blend(frame.get_pixel_mut(column, row), source, self.tint);
                }
            }
        }
    }
}

pub(super) fn sample(frame: &Frame, u: f32, v: f32, nearest: bool) -> [f32; 4] {
    let [left, top, width, height] = frame.crop;
    let x = u * width as f32;
    let y = v * height as f32;
    if nearest { return frame.image.get_pixel(left + (x as u32).min(width - 1), top + (y as u32).min(height - 1)).0.map(f32::from); }

    let x = (x - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (y - 0.5).clamp(0.0, (height - 1) as f32);
    let x0 = x as u32;
    let y0 = y as u32;
    let horizontal = x.fract();
    let vertical = y.fract();
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let a = frame.image.get_pixel(left + x0, top + y0).0;
    let b = frame.image.get_pixel(left + x1, top + y0).0;
    let c = frame.image.get_pixel(left + x0, top + y1).0;
    let d = frame.image.get_pixel(left + x1, top + y1).0;
    std::array::from_fn(|channel| {
        let high = f32::from(a[channel]) * (1.0 - horizontal) + f32::from(b[channel]) * horizontal;
        let low = f32::from(c[channel]) * (1.0 - horizontal) + f32::from(d[channel]) * horizontal;
        high * (1.0 - vertical) + low * vertical
    })
}

fn blend(pixel: &mut Rgba<u8>, source: [f32; 4], tint: [f32; 4]) {
    let src_alpha = source[3] * tint[3] / 255.0;
    if src_alpha <= 0.0 { return; }
    let dst_weight = f32::from(pixel[3]) * (1.0 - src_alpha) / 255.0;
    let alpha = src_alpha + dst_weight;
    for channel in 0..3 {
        pixel[channel] = ((source[channel] * tint[channel] * src_alpha + f32::from(pixel[channel]) * dst_weight) / alpha).round() as u8;
    }
    pixel[3] = (alpha * 255.0).round() as u8;
}

#[cfg(test)]
#[test]
fn external_preview_composites_cropped_sprites_in_scene_order_with_letterboxing() {
    use glam::Vec3;
    use std::sync::Arc;

    let camera = PreviewCamera {
        object_id: "camera".into(), position: [0.0, 0.0, 1.0], half_height: 1.0, design_resolution: [4.0, 2.0],
        visibility: u32::MAX, clear: [0, 0, 0, 255], viewport: [0.0, 0.0, 1.0, 1.0],
        near: 0.0, far: 10.0, view: Mat4::from_translation(-Vec3::Z),
    };
    let image = RgbaImage::from_fn(3, 1, |column, _| Rgba(if column == 1 { [255; 4] } else { [0; 4] }));
    let texture = Frame { image: Arc::new(image), crop: [1, 0, 1, 1], original_size: Vec2::ONE, offset: Vec2::ZERO, nearest: [false; 2] };
    let sprite = |x, color| Sprite { mapping: Mapping::Simple, frame: texture.clone(), world: Mat4::from_translation(Vec3::new(x, 0.0, 0.0)), min: -Vec2::ONE, max: Vec2::ONE, color };
    let (image, incomplete) = render(&camera, &[sprite(0.0, [255, 0, 0, 255]), sprite(1.0, [0, 0, 255, 128])], 4, 4);
    assert!(!incomplete);
    assert_eq!(image.get_pixel(2, 0).0, [0, 0, 0, 255]);
    assert_eq!(image.get_pixel(1, 1).0, [255, 0, 0, 255]);
    assert_eq!(image.get_pixel(2, 1).0, [127, 0, 128, 255]);
    assert_eq!(image.get_pixel(3, 1).0, [0, 0, 128, 255]);
    assert_eq!(image.get_pixel(2, 3).0, [0, 0, 0, 255]);
}
