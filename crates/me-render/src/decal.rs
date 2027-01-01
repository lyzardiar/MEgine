//! Projected decal component, extraction, and CPU UV-projection helper.
//!
//! Decals project along the entity's local `-Z` axis inside an oriented box `[-size/2, +size/2]`.
//! Decals render after opaque geometry and before transparent geometry using depth reconstruction,
//! receiver-encoded surface normal/roughness/metallic, GGX + IBL shading, and per-decal blend modes.

use crate::display_transform;
use me_base::{Mat4, Vec3};
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Component, Entity, LocalTransform, Query, SceneHierarchy, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const MAX_DECALS: usize = 1024;
pub const DEFAULT_DECAL_SIZE: [f32; 3] = [2.0, 2.0, 2.0];

pub const DECAL_CHANNEL_ALBEDO: u8 = 1 << 0;
pub const DECAL_CHANNEL_NORMAL: u8 = 1 << 1;
pub const DECAL_CHANNEL_ROUGHNESS: u8 = 1 << 2;
pub const DECAL_CHANNEL_METALLIC: u8 = 1 << 3;
pub const DECAL_CHANNEL_ALL: u8 =
    DECAL_CHANNEL_ALBEDO | DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_ROUGHNESS | DECAL_CHANNEL_METALLIC;

/// Forward compositing blend mode for projected decals.
#[derive(
    Copy,
    Clone,
    Debug,
    Default,
    Eq,
    PartialEq,
    Hash,
    Serialize,
    Deserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
pub enum DecalBlendMode {
    /// Premultiplied alpha blending (also handles PBR-only normal/roughness/metallic decals).
    #[default]
    Alpha,
    /// Opacity-weighted multiply (`dst * mix(1.0, decal, alpha)`).
    Multiply,
    /// Brightening/emissive additive blending (`dst + decal * alpha`).
    Additive,
}

impl DecalBlendMode {
    pub const fn as_u32(self) -> u32 {
        match self {
            Self::Alpha => 0,
            Self::Multiply => 1,
            Self::Additive => 2,
        }
    }
}

fn default_normal_strength() -> f32 {
    1.0
}

fn default_roughness() -> f32 {
    0.85
}

fn default_channel_mask() -> u8 {
    DECAL_CHANNEL_ALBEDO
}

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
    /// Runtime layer index into `MaterialTextureBank` normal array (`0` = flat/unbound).
    #[serde(default)]
    pub normal_tex: u32,
    /// Project-relative tangent-space normal map path.
    #[serde(default)]
    pub normal_path: String,
    /// Runtime layer index into `MaterialTextureBank` ORM array (`0` = white/unbound).
    #[serde(default)]
    pub orm_tex: u32,
    /// Project-relative ORM map path (G=roughness, B=metallic).
    #[serde(default)]
    pub orm_path: String,
    /// Linear/sRGB tint multiplied against the sampled decal texture.
    pub base_color: [f32; 4],
    /// Additional opacity fade multiplier in `0.0..=1.0`.
    pub opacity: f32,
    /// Cosine threshold for grazing-angle fade (`0.0` disables angle fade).
    pub fade_angle: f32,
    /// Tangent-space normal map strength in `0.0..=2.0`.
    #[serde(default = "default_normal_strength")]
    pub normal_strength: f32,
    /// Decal roughness scalar in `0.04..=1.0` (multiplied by ORM green channel when bound).
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Decal metallic scalar in `0.0..=1.0` (multiplied by ORM blue channel when bound).
    #[serde(default)]
    pub metallic: f32,
    /// Bitmask of `DECAL_CHANNEL_*` channels written by this decal.
    #[serde(default = "default_channel_mask")]
    pub channel_mask: u8,
    /// Forward HDR blend mode used when compositing this decal.
    #[serde(default)]
    pub blend_mode: DecalBlendMode,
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
            normal_tex: 0,
            normal_path: String::new(),
            orm_tex: 0,
            orm_path: String::new(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            opacity: 1.0,
            fade_angle: 0.15,
            normal_strength: 1.0,
            roughness: 0.85,
            metallic: 0.0,
            channel_mask: DECAL_CHANNEL_ALBEDO,
            blend_mode: DecalBlendMode::Alpha,
            sort_order: 0,
        }
    }
}

impl DecalProjector {
    pub fn writes_albedo(&self) -> bool {
        (self.channel_mask & DECAL_CHANNEL_ALBEDO) != 0
    }

    pub fn writes_normal(&self) -> bool {
        (self.channel_mask & DECAL_CHANNEL_NORMAL) != 0
    }

    pub fn writes_roughness(&self) -> bool {
        (self.channel_mask & DECAL_CHANNEL_ROUGHNESS) != 0
    }

    pub fn writes_metallic(&self) -> bool {
        (self.channel_mask & DECAL_CHANNEL_METALLIC) != 0
    }

    pub fn set_channel(&mut self, bit: u8, enabled: bool) {
        let masked = bit & DECAL_CHANNEL_ALL;
        if enabled {
            self.channel_mask |= masked;
        } else {
            self.channel_mask &= !masked;
        }
    }

    pub fn is_valid(&self) -> bool {
        self.size.iter().all(|v| v.is_finite() && *v > 0.001 && *v <= 1000.0)
            && self.base_color.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            && self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity)
            && self.fade_angle.is_finite() && (0.0..=1.0).contains(&self.fade_angle)
            && self.normal_strength.is_finite() && (0.0..=2.0).contains(&self.normal_strength)
            && self.roughness.is_finite() && (0.04..=1.0).contains(&self.roughness)
            && self.metallic.is_finite() && (0.0..=1.0).contains(&self.metallic)
            && (self.channel_mask & !DECAL_CHANNEL_ALL) == 0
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
            normal_tex: self.normal_tex,
            normal_path: self.normal_path.clone(),
            orm_tex: self.orm_tex,
            orm_path: self.orm_path.clone(),
            base_color: self.base_color.map(|v| clamp_or(v, 0.0, 1.0, 1.0)),
            opacity: clamp_or(self.opacity, 0.0, 1.0, 1.0),
            fade_angle: clamp_or(self.fade_angle, 0.0, 1.0, 0.15),
            normal_strength: clamp_or(self.normal_strength, 0.0, 2.0, 1.0),
            roughness: clamp_or(self.roughness, 0.04, 1.0, 0.85),
            metallic: clamp_or(self.metallic, 0.0, 1.0, 0.0),
            channel_mask: self.channel_mask & DECAL_CHANNEL_ALL,
            blend_mode: self.blend_mode,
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
    pub normal_tex: u32,
    pub orm_tex: u32,
    pub opacity: f32,
    pub fade_angle: f32,
    pub normal_strength: f32,
    pub roughness: f32,
    pub metallic: f32,
    pub channel_mask: u8,
    pub blend_mode: DecalBlendMode,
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
            let active_channels = decal.channel_mask & DECAL_CHANNEL_ALL;
            if !decal.enabled
                || decal.opacity <= 0.0
                || decal.base_color[3] <= 0.0
                || active_channels == 0
                || !hierarchy.is_active(entity)
            {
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
                normal_tex: d.normal_tex,
                orm_tex: d.orm_tex,
                opacity: d.opacity,
                fade_angle: d.fade_angle,
                normal_strength: d.normal_strength,
                roughness: d.roughness,
                metallic: d.metallic,
                channel_mask: d.channel_mask,
                blend_mode: d.blend_mode,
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

    fn oct_encode(v_in: Vec3) -> [f32; 2] {
        let v = v_in.normalize_or_zero();
        let l1 = (v.x.abs() + v.y.abs() + v.z.abs()).max(1e-6);
        let mut px = v.x / l1;
        let mut py = v.y / l1;
        if v.z < 0.0 {
            let sx = if px >= 0.0 { 1.0 } else { -1.0 };
            let sy = if py >= 0.0 { 1.0 } else { -1.0 };
            let nx = (1.0 - py.abs()) * sx;
            let ny = (1.0 - px.abs()) * sy;
            px = nx;
            py = ny;
        }
        [px, py]
    }

    fn oct_decode(p: [f32; 2]) -> Vec3 {
        let mut v = Vec3::new(p[0], p[1], 1.0 - p[0].abs() - p[1].abs());
        if v.z < 0.0 {
            let sx = if v.x >= 0.0 { 1.0 } else { -1.0 };
            let sy = if v.y >= 0.0 { 1.0 } else { -1.0 };
            v.x = (1.0 - p[1].abs()) * sx;
            v.y = (1.0 - p[0].abs()) * sy;
        }
        v.normalize()
    }

    fn pack_rm(roughness: f32, metallic: f32) -> f32 {
        (roughness.clamp(0.0, 1.0) * 63.0).round() * 32.0 + (metallic.clamp(0.0, 1.0) * 31.0).round()
    }

    fn unpack_rm(packed: f32) -> (f32, f32) {
        let code = packed.round().clamp(0.0, 2047.0) as u32;
        (((code >> 5) & 63) as f32 / 63.0, (code & 31) as f32 / 31.0)
    }

    #[test]
    fn decal_projector_defaults_and_validation() {
        let def = DecalProjector::default();
        assert!(def.enabled);
        assert!(def.is_valid());
        assert_eq!(def.size, [2.0, 2.0, 2.0]);
        assert_eq!(def.normal_tex, 0);
        assert_eq!(def.orm_tex, 0);
        assert_eq!(def.normal_strength, 1.0);
        assert_eq!(def.roughness, 0.85);
        assert_eq!(def.metallic, 0.0);
        assert_eq!(def.channel_mask, DECAL_CHANNEL_ALBEDO);
        assert_eq!(def.blend_mode, DecalBlendMode::Alpha);
        assert_eq!(def.sort_order, 0);

        let bad = DecalProjector {
            size: [0.0, -1.0, f32::NAN],
            base_color: [2.0, -0.5, 0.5, f32::INFINITY],
            opacity: 1.5,
            fade_angle: -0.2,
            normal_strength: 3.5,
            roughness: 0.0,
            metallic: -0.1,
            channel_mask: 0xFF,
            ..Default::default()
        };
        assert!(!bad.is_valid());
        let fixed = bad.normalized();
        assert!(fixed.is_valid());
        assert_eq!(fixed.size, [0.01, 0.01, 2.0]);
        assert_eq!(fixed.base_color, [1.0, 0.0, 0.5, 1.0]);
        assert_eq!(fixed.opacity, 1.0);
        assert_eq!(fixed.fade_angle, 0.0);
        assert_eq!(fixed.normal_strength, 2.0);
        assert_eq!(fixed.roughness, 0.04);
        assert_eq!(fixed.metallic, 0.0);
        assert_eq!(fixed.channel_mask, DECAL_CHANNEL_ALL);
    }

    #[test]
    fn decal_channel_mask_helpers_and_serde_compat() {
        let mut d = DecalProjector::default();
        assert!(d.writes_albedo() && !d.writes_normal() && !d.writes_roughness() && !d.writes_metallic());
        d.set_channel(DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_ROUGHNESS, true);
        assert!(d.writes_albedo() && d.writes_normal() && d.writes_roughness() && !d.writes_metallic());
        d.set_channel(DECAL_CHANNEL_ALBEDO, false);
        assert!(!d.writes_albedo() && d.writes_normal() && d.writes_roughness());
        d.set_channel(0xF0, true);
        assert_eq!(d.channel_mask, DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_ROUGHNESS);

        #[cfg(feature = "ron-format")]
        {
            // Minimal v107-style RON omitting new fields keeps visual compatibility defaults.
            let legacy: DecalProjector = ron::from_str("(enabled:true,size:(3.0,3.0,3.0))").unwrap();
            assert_eq!(legacy.size, [3.0, 3.0, 3.0]);
            assert_eq!(legacy.channel_mask, DECAL_CHANNEL_ALBEDO);
            assert_eq!(legacy.normal_strength, 1.0);
            assert_eq!(legacy.roughness, 0.85);
            assert_eq!(legacy.metallic, 0.0);
            assert_eq!(legacy.blend_mode, DecalBlendMode::Alpha);
        }
    }

    #[test]
    fn decal_octahedral_and_rm_pack_accuracy() {
        let samples = [
            Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z,
            Vec3::new(0.3, -0.4, -0.866), Vec3::new(-0.7, 0.5, 0.5), Vec3::new(0.577, 0.577, -0.577),
        ];
        for s in samples {
            let n = s.normalize();
            let decoded = oct_decode(oct_encode(n));
            assert!((decoded - n).length() < 1e-4, "oct mismatch for {n:?}: {decoded:?}");
        }
        for r_i in 0..=10 {
            for m_i in 0..=10 {
                let r = r_i as f32 * 0.1;
                let m = m_i as f32 * 0.1;
                let packed = pack_rm(r, m);
                assert!((0.0..=2047.0).contains(&packed));
                assert_eq!(packed.fract(), 0.0);
                let (ur, um) = unpack_rm(packed);
                assert!((ur - r).abs() <= 0.5 / 63.0 + 1e-5);
                assert!((um - m).abs() <= 0.5 / 31.0 + 1e-5);
            }
        }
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
