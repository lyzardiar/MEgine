//! Projected decal component, extraction, and CPU UV-projection helper.
//!
//! Decals project along the entity's local `-Z` axis inside an oriented box `[-size/2, +size/2]`.
//! v1 renders decals after opaque geometry and before transparent geometry using depth reconstruction,
//! alpha blending into `hdr_color`, and a directional Lambert + ambient lighting approximation.

use crate::display_transform;
use me_base::{Mat4, Vec3};
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Component, Entity, LocalTransform, Query, SceneHierarchy, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const MAX_DECALS: usize = 1024;
pub const DEFAULT_DECAL_SIZE: [f32; 3] = [2.0, 2.0, 2.0];

/// Box-projected decal component. Projects along local `-Z` with box extents `size`.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct DecalProjector {
    pub enabled: bool,
    /// Oriented box dimensions `[width, height, depth]` in local space (meters).
    pub size: [f32; 3],
    /// Runtime layer index into `MaterialTextureBank` albedo array (`0` = solid white).
    pub albedo_tex: u32,
    /// Project-relative albedo asset path. An empty path uses the white layer in scenes.
    pub albedo_path: String,
    /// Linear/sRGB tint multiplied against the sampled decal texture.
    pub base_color: [f32; 4],
    /// Additional opacity fade multiplier in `0.0..=1.0`.
    pub opacity: f32,
    /// Cosine threshold for grazing-angle fade (`0.0` disables angle fade).
    pub fade_angle: f32,
    /// Ascending draw order; higher values blend on top of lower values.
    pub sort_order: i32,
}

impl Default for DecalProjector {
    fn default() -> Self {
        Self {
            enabled: true,
            size: DEFAULT_DECAL_SIZE,
            albedo_tex: 0,
            albedo_path: String::new(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            opacity: 1.0,
            fade_angle: 0.15,
            sort_order: 0,
        }
    }
}

impl DecalProjector {
    pub fn is_valid(&self) -> bool {
        self.size.iter().all(|v| v.is_finite() && *v > 0.001 && *v <= 1000.0)
            && self.base_color.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            && self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity)
            && self.fade_angle.is_finite() && (0.0..=1.0).contains(&self.fade_angle)
    }

    pub fn normalized(&self) -> Self {
        let clamp_or = |v: f32, lo: f32, hi: f32, fb: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { fb }
        };
        Self {
            enabled: self.enabled,
            size: self.size.map(|v| clamp_or(v, 0.01, 1000.0, 2.0)),
            albedo_tex: self.albedo_tex,
            albedo_path: self.albedo_path.clone(),
            base_color: self.base_color.map(|v| clamp_or(v, 0.0, 1.0, 1.0)),
            opacity: clamp_or(self.opacity, 0.0, 1.0, 1.0),
            fade_angle: clamp_or(self.fade_angle, 0.0, 1.0, 0.15),
            sort_order: self.sort_order,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedDecal {
    pub entity: Entity,
    pub model: Mat4,
    pub inv_model: Mat4,
    /// Unit world-space local `+Z` axis (points back toward the projector).
    pub proj_axis: Vec3,
    pub base_color: [f32; 4],
    pub albedo_tex: u32,
    pub opacity: f32,
    pub fade_angle: f32,
    pub sort_order: i32,
}

#[derive(SystemParam)]
#[doc(hidden)]
pub struct DecalQuery<'w, 's> {
    decals: Query<'w, 's, (Entity, &'static DecalProjector, &'static WorldTransform)>,
}

impl DecalQuery<'_, '_> {
    pub(crate) fn extract(&self, out: &mut Vec<ExtractedDecal>, hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>) {
        out.clear();
        for (entity, decal, wt) in &self.decals {
            if !decal.enabled || decal.opacity <= 0.0 || decal.base_color[3] <= 0.0 || !hierarchy.is_active(entity) {
                continue;
            }
            let d = decal.normalized();
            let base_model = display_transform(display, entity, wt).to_mat4();
            let model = base_model * Mat4::from_scale(Vec3::from_array(d.size));
            if !model.is_finite() || model.determinant().abs() < 1e-8 {
                continue;
            }
            let inv_model = model.inverse();
            if !inv_model.is_finite() {
                continue;
            }
            let proj_axis = base_model.z_axis.truncate().normalize_or_zero();
            let proj_axis = if proj_axis.length_squared() < 1e-4 { Vec3::Z } else { proj_axis };
            out.push(ExtractedDecal {
                entity,
                model,
                inv_model,
                proj_axis,
                base_color: d.base_color,
                albedo_tex: d.albedo_tex,
                opacity: d.opacity,
                fade_angle: d.fade_angle,
                sort_order: d.sort_order,
            });
        }
        out.sort_by_key(|d| (d.sort_order, d.entity.to_bits()));
        out.truncate(MAX_DECALS);
    }
}

/// CPU mirror of `shaders/decal_box.wgsl` projection: returns `[u, v]` in `[0, 1]`
/// when `world_pos` lies inside the unit cube `[-0.5, 0.5]^3` in decal space, else `None`.
pub fn project_decal_uv(inv_model: Mat4, world_pos: Vec3) -> Option<[f32; 2]> {
    let local = inv_model.transform_point3(world_pos);
    if !local.is_finite() || local.x.abs() > 0.5 || local.y.abs() > 0.5 || local.z.abs() > 0.5 {
        return None;
    }
    Some([local.x + 0.5, 0.5 - local.y])
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Quat;

    #[test]
    fn decal_projector_defaults_and_validation() {
        let def = DecalProjector::default();
        assert!(def.enabled);
        assert!(def.is_valid());
        assert_eq!(def.size, [2.0, 2.0, 2.0]);
        assert_eq!(def.sort_order, 0);

        let bad = DecalProjector {
            size: [0.0, -1.0, f32::NAN],
            base_color: [2.0, -0.5, 0.5, f32::INFINITY],
            opacity: 1.5,
            fade_angle: -0.2,
            ..Default::default()
        };
        assert!(!bad.is_valid());
        let fixed = bad.normalized();
        assert!(fixed.is_valid());
        assert_eq!(fixed.size, [0.01, 0.01, 2.0]);
        assert_eq!(fixed.base_color, [1.0, 0.0, 0.5, 1.0]);
        assert_eq!(fixed.opacity, 1.0);
        assert_eq!(fixed.fade_angle, 0.0);
    }

    #[test]
    fn decal_box_uv_projects_and_clips_edges_and_slopes() {
        // Aim local -Z downward onto the XZ ground plane; box size 4x2x2.
        let rot = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let model = Mat4::from_scale_rotation_translation(Vec3::new(4.0, 2.0, 2.0), rot, Vec3::ZERO);
        let inv = model.inverse();

        let center = project_decal_uv(inv, Vec3::ZERO).expect("center inside");
        assert!((center[0] - 0.5).abs() < 1e-5 && (center[1] - 0.5).abs() < 1e-5);

        // Positive X = +1.9 inside [-2, 2] -> u near 0.975.
        let right = project_decal_uv(inv, Vec3::new(1.9, 0.0, 0.0)).expect("right inside");
        assert!(right[0] > 0.9 && right[0] < 1.0);

        // Outside X extent and outside depth extent clip cleanly.
        assert!(project_decal_uv(inv, Vec3::new(2.1, 0.0, 0.0)).is_none());
        assert!(project_decal_uv(inv, Vec3::new(0.0, 1.1, 0.0)).is_none());

        // Point on a 30-degree slope inside the box projects cleanly.
        let sloped = Vec3::new(0.5, 0.25, -0.3);
        let uv = project_decal_uv(inv, sloped).expect("slope point inside");
        assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
    }
}
