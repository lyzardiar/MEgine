//! Conservative WebGPU clip tests. Keep draws with unverified bounds visible.
use crate::gizmo::PickMeshData;
use crate::pbr_resources::{LocalShadowMatrices, LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, MAX_DRAWS, MAX_LOCAL_SHADOWS};
use me_base::{Mat4, Vec3, Vec4};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    center: Vec3,
    extent: Vec3,
}

impl Bounds {
    pub(super) fn from_pose((center, extent): (Vec3, Vec3)) -> Self { Self { center, extent } }

    pub(super) fn world_aabb(self) -> ([f32; 3], [f32; 3]) {
        ((self.center - self.extent).to_array(), (self.center + self.extent).to_array())
    }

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

const SHADOW_VIEWS: usize = MAX_CSM_CASCADES + MAX_LOCAL_SHADOWS * LOCAL_SHADOW_FACES;
const _: () = assert!(SHADOW_VIEWS <= u64::BITS as usize);

struct ShadowView {
    vp: [u32; 16],
    frustum: Frustum,
}

#[derive(Clone, Copy, Default)]
struct ShadowMaskEntry {
    bounds: [[u32; 3]; 2],
    mask: u64,
    generation: u64,
}

pub(super) struct ShadowMaskCache {
    views: [Option<ShadowView>; SHADOW_VIEWS],
    active: u64,
    unchanged: u64,
    generation: u64,
    draw_count: usize,
    entries: Vec<ShadowMaskEntry>,
}

impl Default for ShadowMaskCache {
    fn default() -> Self {
        Self { views: std::array::from_fn(|_| None), active: 0, unchanged: 0, generation: 0, draw_count: 0, entries: Vec::new() }
    }
}

impl ShadowMaskCache {
    pub(super) fn begin_view(&mut self, cascades: &[[[f32; 4]; 4]], local: &LocalShadowMatrices, draw_count: usize) -> u32 {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.entries.clear();
            self.generation = 1;
        }
        self.active = 0;
        self.unchanged = 0;
        for (i, view) in self.views.iter_mut().enumerate() {
            let vp = if i < MAX_CSM_CASCADES {
                cascades.get(i).map(Mat4::from_cols_array_2d)
            } else {
                let face = i - MAX_CSM_CASCADES;
                local[face / LOCAL_SHADOW_FACES][face % LOCAL_SHADOW_FACES]
            };
            let Some(vp) = vp else { *view = None; continue; };
            let bit = 1u64 << i;
            self.active |= bit;
            let key = vp.to_cols_array().map(f32::to_bits);
            if view.as_ref().is_some_and(|previous| previous.vp == key) {
                self.unchanged |= bit;
            } else {
                *view = Some(ShadowView { vp: key, frustum: Frustum::new(vp) });
            }
        }
        self.draw_count = if self.active == 0 { 0 } else { draw_count.min(MAX_DRAWS) };
        self.entries.truncate(self.draw_count);
        self.active.count_ones()
    }

    #[inline]
    pub(super) fn mask(&mut self, draw_index: usize, bounds: Option<Bounds>) -> u64 {
        if self.active == 0 { return 0; }
        let Some(bounds) = bounds else { return self.active; };
        if draw_index < self.draw_count && self.entries.len() < self.draw_count {
            let capacity = self.entries.capacity();
            if self.draw_count > capacity {
                self.entries.reserve_exact((capacity * 2).max(self.draw_count).min(MAX_DRAWS) - self.entries.len());
            }
            self.entries.resize(self.draw_count, ShadowMaskEntry::default());
        }
        let key = [bounds.center, bounds.extent].map(|v| v.to_array().map(f32::to_bits));
        let mut entry = self.entries.get_mut(draw_index);
        let mut remaining = self.active;
        let mut mask = remaining;
        // Only the preceding view supplies the VP comparison. A skipped entry can be older.
        if let Some(previous) = entry.as_deref_mut().filter(|previous| previous.generation != 0 && previous.bounds == key) {
            if previous.generation == self.generation { return previous.mask; }
            if previous.generation == self.generation - 1 {
                remaining &= !self.unchanged;
                mask = remaining | (previous.mask & self.unchanged);
                if remaining == 0 {
                    previous.mask = mask;
                    previous.generation = self.generation;
                    return mask;
                }
            }
        }
        while remaining != 0 {
            let i = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            if !self.views[i].as_ref().unwrap().frustum.intersects(Some(bounds)) { mask &= !(1 << i); }
        }
        if let Some(entry) = entry { *entry = ShadowMaskEntry { bounds: key, mask, generation: self.generation }; }
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_shadow_mask(cascades: &[[[f32; 4]; 4]], local: &LocalShadowMatrices, bounds: Option<Bounds>) -> u64 {
        let mut mask = 0;
        for (i, vp) in cascades.iter().take(MAX_CSM_CASCADES).enumerate() {
            if Frustum::new(Mat4::from_cols_array_2d(vp)).intersects(bounds) { mask |= 1 << i; }
        }
        for (slot, faces) in local.iter().enumerate() {
            for (face, vp) in faces.iter().enumerate() {
                if vp.is_some_and(|vp| Frustum::new(vp).intersects(bounds)) { mask |= 1 << (MAX_CSM_CASCADES + slot * LOCAL_SHADOW_FACES + face); }
            }
        }
        mask
    }

    fn box_at(x: f32) -> Option<Bounds> {
        Bounds::transform(Vec3::splat(-0.5), Vec3::splat(0.5), Mat4::from_translation(Vec3::X * x))
    }

    #[test]
    fn shadow_mask_distinguishes_cascades_local_faces_and_unknown_bounds() {
        let shifted = Mat4::from_translation(Vec3::X * -4.0);
        let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        local[0][0] = Some(shifted);
        local[MAX_LOCAL_SHADOWS - 1][LOCAL_SHADOW_FACES - 1] = Some(Mat4::IDENTITY);
        let mut cache = ShadowMaskCache::default();
        let sun = [Mat4::IDENTITY.to_cols_array_2d(), shifted.to_cols_array_2d()];
        let spot = 1u64 << MAX_CSM_CASCADES;
        let last_face = 1u64 << (SHADOW_VIEWS - 1);
        for _ in 0..2 {
            assert_eq!(cache.begin_view(&sun, &local, 4), 4);
            assert_eq!(cache.mask(0, box_at(0.0)), 1 | last_face);
            assert_eq!(cache.mask(1, box_at(4.0)), 2 | spot);
            assert_eq!(cache.mask(2, box_at(20.0)), 0);
            assert_eq!(cache.mask(3, None), 3 | spot | last_face);
        }
        assert_eq!(cache.unchanged, 3 | spot | last_face);
        assert_eq!(cache.begin_view(&[], &[[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS], 4), 0);
        assert_eq!(cache.mask(0, box_at(0.0)), 0);
        assert_eq!(cache.mask(1, None), 0);
    }

    #[test]
    fn shadow_mask_reuse_checks_changed_views_and_draw_ordinal_lifecycle() {
        let identity = Mat4::IDENTITY;
        let shifted = Mat4::from_translation(Vec3::X * -4.0);
        let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let mut sun = [identity.to_cols_array_2d()];
        let spot = 1u64 << MAX_CSM_CASCADES;
        local[0][0] = Some(identity);
        let mut cache = ShadowMaskCache::default();
        assert_eq!(cache.entries.capacity(), 0);
        let a = box_at(0.0);
        let b = box_at(4.0);
        cache.begin_view(&sun, &local, 4);
        assert_eq!(cache.mask(0, a), 1 | spot);
        assert_eq!(cache.mask(1, a), 1 | spot);
        assert_eq!(cache.mask(2, a), 1 | spot);
        assert_eq!(cache.mask(3, a), 1 | spot);

        sun[0] = shifted.to_cols_array_2d();
        cache.begin_view(&sun, &local, 3);
        assert_eq!(cache.unchanged, spot);
        assert_eq!(cache.mask(0, a), spot);
        assert_eq!(cache.mask(2, None), 1 | spot);

        cache.begin_view(&sun, &local, 4);
        assert_eq!(cache.unchanged, 1 | spot);
        for (index, bounds) in [b, a, a, a].into_iter().enumerate() {
            assert_eq!(cache.mask(index, bounds), full_shadow_mask(&sun, &local, bounds));
        }

        assert_eq!(cache.mask(1, a), spot);
        local[0][0] = None;
        cache.begin_view(&sun, &local, 2);
        assert_eq!(cache.mask(0, b), 1);
        assert_eq!(cache.mask(1, a), 0);
        local[0][0] = Some(shifted);
        cache.begin_view(&sun, &local, MAX_DRAWS + 1);
        assert_eq!(cache.unchanged, 1);
        assert_eq!(cache.mask(0, b), 1 | spot);
        assert_eq!(cache.mask(MAX_DRAWS, b), 1 | spot);
        assert_eq!(cache.entries.len(), MAX_DRAWS);
        let capacity = cache.entries.capacity();
        assert_eq!(capacity, MAX_DRAWS);
        cache.begin_view(&sun, &local, 1);
        cache.begin_view(&sun, &local, MAX_DRAWS);
        assert_eq!(cache.entries.capacity(), capacity);
    }

    #[test]
    fn shadow_mask_reuse_recomputes_entries_after_interrupted_view() {
        for completed in 0..=1 {
            let mut cache = ShadowMaskCache::default();
            let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
            let bounds = box_at(0.0);
            let spot = 1u64 << MAX_CSM_CASCADES;
            local[0][0] = Some(Mat4::IDENTITY);
            cache.begin_view(&[], &local, 3);
            for index in 0..3 { assert_eq!(cache.mask(index, bounds), spot); }

            local[0][0] = Some(Mat4::from_translation(Vec3::X * -4.0));
            cache.begin_view(&[], &local, 3);
            // An interrupted view can leave any suffix without mask evaluations.
            for index in 0..completed { assert_eq!(cache.mask(index, bounds), 0); }
            cache.begin_view(&[], &local, 3);
            assert_eq!(cache.unchanged, spot);
            let expected = full_shadow_mask(&[], &local, bounds);
            for index in 0..3 {
                assert_eq!(cache.mask(index, bounds), expected);
                assert_eq!(cache.entries[index].generation, cache.generation);
                assert_eq!(cache.mask(index, bounds), expected);
            }
        }
    }

    #[test]
    fn shadow_mask_reuse_handles_empty_views_lazy_storage_and_generation_wrap() {
        let mut cache = ShadowMaskCache::default();
        let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let bounds = Some(Bounds { center: Vec3::ZERO, extent: Vec3::ZERO });
        let spot = 1u64 << MAX_CSM_CASCADES;
        cache.begin_view(&[], &local, MAX_DRAWS);
        assert_eq!(cache.mask(0, bounds), 0);
        assert_eq!(cache.entries.capacity(), 0);

        local[0][0] = Some(Mat4::IDENTITY);
        cache.begin_view(&[], &local, MAX_DRAWS);
        assert_eq!(cache.mask(0, None), spot);
        assert_eq!(cache.entries.capacity(), 0);
        assert_eq!(cache.mask(0, bounds), spot);

        cache.begin_view(&[], &[[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS], 1);
        assert_eq!(cache.mask(0, bounds), 0);
        local[0][0] = Some(Mat4::from_translation(Vec3::X * -4.0));
        cache.begin_view(&[], &local, 1);
        assert_eq!(cache.mask(0, bounds), full_shadow_mask(&[], &local, bounds));

        local[0][0] = Some(Mat4::IDENTITY);
        cache.generation = u64::MAX - 1;
        cache.begin_view(&[], &local, 1);
        assert_eq!(cache.mask(0, bounds), spot);
        cache.begin_view(&[], &local, 1);
        assert_eq!(cache.generation, 1);
        assert_eq!(cache.unchanged, spot);
        assert!(cache.entries.is_empty());
        assert_eq!(cache.mask(0, bounds), spot);
    }

    #[test]
    fn shadow_mask_reuse_matches_full_mask_for_randomized_frames() {
        let mut state = 0x7029_caba_u32;
        let mut rand = || { state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); state >> 8 };
        let mut cache = ShadowMaskCache::default();
        let mut local = [[Some(Mat4::IDENTITY); LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let mut sun = [Mat4::IDENTITY.to_cols_array_2d(); MAX_CSM_CASCADES];
        let mut draws = [box_at(0.0); 32];
        let mut cascade_count = MAX_CSM_CASCADES;
        let mut draw_count = draws.len();
        for frame in 0..128 {
            if frame % 3 != 0 {
                let index = rand() as usize % SHADOW_VIEWS;
                let x = (rand() as i32 % 41 - 20) as f32 * 0.25;
                let vp = Mat4::from_translation(Vec3::new(x, x * -0.5, x * 0.25));
                if index < MAX_CSM_CASCADES {
                    sun[index] = vp.to_cols_array_2d();
                } else {
                    let face = index - MAX_CSM_CASCADES;
                    local[face / LOCAL_SHADOW_FACES][face % LOCAL_SHADOW_FACES] = if frame % 5 == 0 { None } else { Some(vp) };
                }
                if frame % 7 == 0 { cascade_count = rand() as usize % (MAX_CSM_CASCADES + 1); }
                if frame % 11 == 0 { draw_count = rand() as usize % (draws.len() + 1); }
            }
            if frame % 13 == 0 { draws.rotate_left(1); }
            let cascades = &sun[..cascade_count];
            let active = cache.begin_view(cascades, &local, draw_count);
            assert_eq!(active, full_shadow_mask(cascades, &local, None).count_ones());
            for (index, bounds) in draws[..draw_count].iter_mut().enumerate() {
                match rand() % 13 {
                    0 => continue,
                    1 => *bounds = None,
                    2 => *bounds = box_at((rand() as i32 % 257 - 128) as f32 * 0.125),
                    3 => *bounds = Bounds::transform(Vec3::splat(-0.5), Vec3::splat(0.5), Mat4::from_translation(Vec3::new(1.5, -1.5, 0.5))),
                    _ => {}
                }
                assert_eq!(cache.mask(index, *bounds), full_shadow_mask(cascades, &local, *bounds), "frame {frame}, draw {index}");
            }
        }
    }

    #[test]
    fn shadow_mask_reuse_matches_full_mask_for_invalid_view_and_bounds() {
        let mut cache = ShadowMaskCache::default();
        let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        let mut invalid_vp = Mat4::IDENTITY.to_cols_array_2d();
        invalid_vp[0][0] = f32::NAN;
        local[0][0] = Some(Mat4::from_cols_array_2d(&invalid_vp));
        let mut signed_vp = Mat4::IDENTITY.to_cols_array_2d();
        let invalid_bounds = Bounds::transform(Vec3::NAN, Vec3::ZERO, Mat4::IDENTITY);
        for (frame, sign) in [0.0, -0.0, -0.0].into_iter().enumerate() {
            signed_vp[0][1] = sign;
            let sun = [signed_vp];
            cache.begin_view(&sun, &local, 4);
            let spot = 1 << MAX_CSM_CASCADES;
            assert_eq!(cache.unchanged, [0, spot, 1 | spot][frame]);
            for (index, bounds) in [box_at(1.5), box_at(1.50001), box_at(20.0), invalid_bounds].into_iter().enumerate() {
                assert_eq!(cache.mask(index, bounds), full_shadow_mask(&sun, &local, bounds));
            }
        }
    }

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
