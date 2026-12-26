//! Conservative WebGPU clip tests for static meshes. Keep animated or invalid bounds visible.
use crate::gizmo::PickMeshData;
use me_base::{Mat4, Vec3, Vec4};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    center: Vec3,
    extent: Vec3,
}

impl Bounds {
    pub(super) fn for_draw(mesh: Option<&PickMeshData>, model: Mat4, animated: bool) -> Option<Self> {
        if animated { return None; }
        let mesh = mesh.filter(|m| !m.positions.is_empty())?;
        Self::transform(mesh.bounds_min, mesh.bounds_max, model)
    }

    fn transform(min: Vec3, max: Vec3, model: Mat4) -> Option<Self> {
        if !min.cmple(max).all() || model.row(3) != Vec4::W { return None; }
        let local = (min + max) * 0.5;
        let half = (max - min) * 0.5;
        let center = model.transform_point3(local);
        let radius = |v: Vec3| model.x_axis.truncate().abs() * v.x + model.y_axis.truncate().abs() * v.y + model.z_axis.truncate().abs() * v.z;
        // Bound rounding even when large local coordinates cancel the model translation.
        let extent = radius(half) + (radius(local.abs() + half) + model.w_axis.truncate().abs()) * (8.0 * f32::EPSILON);
        (center.is_finite() && extent.is_finite()).then_some(Self { center, extent })
    }
}

pub(super) struct Frustum {
    planes: [Vec4; 6],
    error: Vec4,
}

impl Frustum {
    pub(super) fn new(vp: Mat4) -> Self {
        if !vp.is_finite() { return Self { planes: [Vec4::ZERO; 6], error: Vec4::ZERO }; }
        let [x, y, z, w] = [0, 1, 2, 3].map(|i| vp.row(i));
        // WebGPU uses 0 <= z <= w. Scale tolerance by the original rows before plane subtraction.
        let error = x.abs().max(y.abs()).max(z.abs()).max(w.abs()) * (16.0 * f32::EPSILON);
        Self { planes: [w + x, w - x, w + y, w - y, z, w - z], error }
    }

    pub(super) fn camera(vp: Mat4, mode: crate::DebugViewMode) -> Self {
        let mut frustum = Self::new(vp);
        if matches!(mode, crate::DebugViewMode::Wireframe | crate::DebugViewMode::ShadedWireframe) {
            // vs_wire clamps z to the near plane and offsets it toward the camera.
            frustum.planes[4..].fill(Vec4::ZERO);
        }
        frustum
    }

    #[inline]
    pub(super) fn intersects(&self, bounds: Option<Bounds>) -> bool {
        let Some(b) = bounds else { return true };
        let margin = self.error.dot((b.center.abs() + b.extent).extend(1.0));
        !self.planes.iter().any(|p| {
            let distance = p.dot(b.center.extend(1.0)) + p.truncate().abs().dot(b.extent);
            distance.is_finite() && distance < -margin
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_planes_preserve_intersections_and_wire_depth_bias() {
        let clip = Frustum::new(Mat4::IDENTITY);
        let bounds = |at| Bounds::transform(Vec3::splat(-0.5), Vec3::splat(0.5), Mat4::from_translation(at));
        for axis in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            let tangent = Vec3::Z * 0.5 + axis * if axis.z == 0.0 { 1.5 } else { 1.0 };
            assert!(clip.intersects(bounds(tangent)));
            assert!(!clip.intersects(bounds(tangent + axis * 0.01)));
        }
        let wire = Frustum::camera(Mat4::IDENTITY, crate::DebugViewMode::ShadedWireframe);
        assert!(wire.intersects(bounds(Vec3::NEG_Z)));
        assert!(!wire.intersects(bounds(Vec3::X * 3.0)));
    }

    #[test]
    fn transformed_box_contains_mirrored_sheared_corners_and_fails_open() {
        let mut model = Mat4::from_scale(Vec3::new(-1.5, 0.2, 3.1));
        model.z_axis.x = 0.7;
        model.w_axis = Vec4::new(4.2, 7.0, 1.0, 1.0);
        let (min, max) = (Vec3::new(-1.3, 2.1, -0.4), Vec3::new(3.1, 2.3, 1.7));
        let b = Bounds::transform(min, max, model).unwrap();
        for corner in 0..8 {
            let v = Vec3::new(if corner & 1 == 0 { min.x } else { max.x }, if corner & 2 == 0 { min.y } else { max.y }, if corner & 4 == 0 { min.z } else { max.z });
            assert!((model.transform_point3(v) - b.center).abs().cmple(b.extent).all());
        }
        let clip = Frustum::new(Mat4::IDENTITY);
        assert!(!clip.intersects(Some(b)));
        model.z_axis.w = 0.5;
        assert!(clip.intersects(Bounds::transform(min, max, model)));
        assert!(clip.intersects(Bounds::transform(min, Vec3::NAN, Mat4::IDENTITY)));
        assert!(clip.intersects(Bounds::for_draw(None, Mat4::IDENTITY, false)));
    }
}
