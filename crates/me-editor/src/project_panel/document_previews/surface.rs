//! Bounded CPU sampling for material spheres and static scene thumbnails.
//! Match the forward shader: repeat UVs, filter base RGB in linear space,
//! and apply strength only to the X/Y components of tangent-space normals.

use super::Assets;
use glam::{Vec2, Vec3, Vec4};
use image::RgbaImage;
use me_scene::MeshTextureRefs;
use std::{rc::Rc, sync::OnceLock};

#[derive(Clone)]
pub(in crate::project_panel) struct SurfaceMaps {
    base: Option<Rc<RgbaImage>>,
    normal: Option<Rc<RgbaImage>>,
    tiling: Vec2,
    offset: Vec2,
    normal_scale: f32,
}

pub(in crate::project_panel) struct MapSample {
    pub base: Vec3,
    pub alpha: f32,
    pub normal: Vec3,
}

impl Assets<'_> {
    pub(in crate::project_panel) fn surface_maps(
        &mut self,
        refs: &MeshTextureRefs,
        tiling: [f32; 2],
        offset: [f32; 2],
        normal_scale: f32,
        cancelled: &impl Fn() -> bool,
    ) -> Option<SurfaceMaps> {
        let (tiling, offset) = (Vec2::from_array(tiling), Vec2::from_array(offset));
        if !(tiling.abs() + offset.abs()).is_finite() || !normal_scale.is_finite()
            || normal_scale < 0.0 || cancelled() { return None; }
        let base = match refs.base.as_ref() {
            Some(reference) => Some(self.map(reference)?),
            None => None,
        };
        if cancelled() { return None; }
        let normal = match refs.normal.as_ref() {
            Some(reference) => Some(self.map(reference)?),
            None => None,
        };
        Some(SurfaceMaps { base, normal, tiling, offset, normal_scale })
    }
}

impl SurfaceMaps {
    pub(in crate::project_panel) fn pack(
        base: Option<Rc<RgbaImage>>, normal: Option<Rc<RgbaImage>>, normal_scale: f32,
    ) -> Self {
        Self { base, normal, tiling: Vec2::ONE, offset: Vec2::ZERO, normal_scale }
    }

    pub(in crate::project_panel) fn channel<const SRGB: bool>(image: &RgbaImage, uv: Vec2) -> Vec3 {
        sample_repeat::<SRGB>(image, uv - uv.floor()).truncate()
    }

    pub(in crate::project_panel) fn sample(&self, uv: Vec2) -> MapSample {
        let p = uv * self.tiling + self.offset;
        let uv = p - p.floor();
        let color = self.base.as_ref().map_or(Vec4::ONE, |image| sample_repeat::<true>(image, uv));
        let normal = if self.normal_scale > 0.0 && let Some(image) = self.normal.as_ref() {
            let n = sample_repeat::<false>(image, uv).truncate() * 2.0 - Vec3::ONE;
            Vec3::new(n.x * self.normal_scale, n.y * self.normal_scale, n.z.max(0.05)).normalize_or(Vec3::Z)
        } else { Vec3::Z };
        MapSample { base: color.truncate(), alpha: color.w, normal }
    }
}

fn sample_repeat<const SRGB: bool>(image: &RgbaImage, uv: Vec2) -> Vec4 {
    static LINEAR: OnceLock<[f32; 256]> = OnceLock::new();
    let lut = if SRGB {
        Some(LINEAR.get_or_init(|| std::array::from_fn(|v| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })))
    } else { None };
    let coords = |v: f32, size: u32| {
        let pos = v * size as f32 - 0.5;
        let first = pos.floor();
        let a = (first as i32).rem_euclid(size as i32) as u32;
        let b = if a + 1 == size { 0 } else { a + 1 };
        (a, b, pos - first)
    };
    let (x0, x1, tx) = coords(uv.x, image.width());
    let (y0, y1, ty) = coords(uv.y, image.height());
    let at = |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0;
        if let Some(lut) = lut {
            Vec4::new(lut[r as usize], lut[g as usize], lut[b as usize], a as f32 / 255.0)
        } else {
            Vec4::new(r as f32, g as f32, b as f32, a as f32) * (1.0 / 255.0)
        }
    };
    at(x0, y0).lerp(at(x1, y0), tx).lerp(at(x0, y1).lerp(at(x1, y1), tx), ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn mapped_material_samples_filter_across_wrap_seams_in_linear_space() {
        let data = Rc::new(RgbaImage::from_fn(2, 1, |x, _| if x == 0 {
            Rgba([128, 0, 0, 0])
        } else { Rgba([255, 255, 255, 255]) }));
        let maps = SurfaceMaps {
            base: Some(data.clone()), normal: Some(data),
            tiling: Vec2::new(-2.0, 1.0), offset: Vec2::new(1.25, 0.0), normal_scale: 0.0,
        };
        let center = maps.sample(Vec2::ZERO);
        assert!((center.base.x - 0.21586).abs() < 0.0001);
        assert_eq!(center.alpha, 0.0);
        assert_eq!(center.normal, Vec3::Z);
        let seam = maps.sample(Vec2::new(0.625, -5.0));
        assert!((seam.base.x - 0.60793).abs() < 0.0001);
        assert_eq!(seam.alpha, 0.5);
        assert_eq!(seam.base.y, 0.5);
    }
}
