//! Authored 3D spot lights and shared ECS light extraction.

use crate::{DirectionalLight, ExtractedDirLight, ExtractedPointLight, ExtractedScene, PointLight};
use me_base::Vec3;
use me_ecs::{Component, Entity, HierarchyOrder, Local, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_ecs::bevy_ecs::system::SystemParam;
use std::collections::HashSet;

/// Authored full cone angles in degrees. Also used as the scene serialization contract.
#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpotLight {
    pub enabled: bool,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub inner_angle_deg: f32,
    pub outer_angle_deg: f32,
    pub cast_shadows: bool,
    pub shadow_bias: f32,
    pub shadow_near: f32,
}

impl Default for SpotLight {
    fn default() -> Self {
        Self {
            enabled: true,
            color: [1.0, 0.96, 0.90],
            intensity: 16.0,
            range: 15.0,
            inner_angle_deg: 30.0,
            outer_angle_deg: 45.0,
            cast_shadows: true,
            shadow_bias: 0.002,
            shadow_near: 0.20,
        }
    }
}

impl SpotLight {
    pub const MAX_SHADOW_OUTER_ANGLE_DEG: f32 = 160.0;

    pub fn normalized(mut self) -> Self {
        fn finite(value: f32, fallback: f32) -> f32 {
            if value.is_finite() { value } else { fallback }
        }
        let defaults = Self::default();
        self.color = self.color.map(|value| finite(value, 1.0).clamp(0.0, 1.0));
        self.intensity = finite(self.intensity, defaults.intensity).clamp(0.0, 10000.0);
        self.range = finite(self.range, defaults.range).clamp(0.05, 1000.0);
        self.outer_angle_deg = finite(self.outer_angle_deg, defaults.outer_angle_deg).clamp(1.0, 179.0);
        self.inner_angle_deg = finite(self.inner_angle_deg, defaults.inner_angle_deg).clamp(0.0, self.outer_angle_deg);
        self.shadow_bias = finite(self.shadow_bias, defaults.shadow_bias).clamp(0.0, 0.05);
        // At very short ranges keep a usable depth interval and a strictly earlier near plane.
        self.shadow_near = finite(self.shadow_near, defaults.shadow_near)
            .clamp(0.05, (self.range * 0.25).max(0.06)).min(self.range * 0.5);
        self
    }
}

/// The entity's world-space local -Z axis, including the sign of its Z scale.
pub fn spot_light_world_direction(transform: &WorldTransform) -> Option<Vec3> {
    let axis = -transform.to_mat4().z_axis.truncate();
    if !axis.is_finite() { return None; }
    let largest = axis.abs().max_element();
    if largest == 0.0 { return None; }
    // Scale before measuring so even very large finite transforms can yield a unit vector.
    let scaled = axis / largest;
    let len = scaled.length();
    (largest >= 1e-5 / len).then(|| scaled / len)
}

/// Optional authored point-light override. Absent or true retains automatic legacy eligibility.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointLightShadows(pub bool);

impl Default for PointLightShadows {
    fn default() -> Self { Self(true) }
}

/// ECS identity and shadow policy parallel to an extracted point light.
#[derive(Clone, Copy, Debug)]
pub struct PointLightSource {
    pub entity: Entity,
    pub hierarchy_order: u32,
    pub cast_shadows: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedSpotLight {
    pub entity: Entity,
    pub hierarchy_order: u32,
    pub position: Vec3,
    pub direction: Vec3,
    pub light: SpotLight,
}

impl ExtractedSpotLight {
    /// Resolves geometry for an active ECS entity or a standalone viewport fixture.
    pub fn from_world_transform(entity: Entity, light: SpotLight, world: &WorldTransform) -> Option<Self> {
        let position = world.translation();
        if !light.enabled || !position.is_finite() { return None; }
        Some(Self { entity, hierarchy_order: u32::MAX, position, direction: spot_light_world_direction(world)?, light: light.normalized() })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum SpotLightIssue {
    DegenerateSpotLightTransform,
    SpotShadowAngleLimitExceeded,
}

type DirectionalLights<'w, 's> = Query<'w, 's, (Entity, &'static DirectionalLight, &'static WorldTransform)>;
type PointLights<'w, 's> = Query<'w, 's, (Entity, &'static PointLight, &'static WorldTransform, Option<&'static HierarchyOrder>, Option<&'static PointLightShadows>)>;
type SpotLights<'w, 's> = Query<'w, 's, (Entity, &'static SpotLight, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

#[derive(SystemParam)]
pub struct LightingQueries3D<'w, 's> {
    directional: DirectionalLights<'w, 's>,
    points: PointLights<'w, 's>,
    spots: SpotLights<'w, 's>,
    warned: Local<'s, HashSet<(Entity, SpotLightIssue)>>,
}

impl LightingQueries3D<'_, '_> {
    pub(crate) fn extract(&mut self, out: &mut ExtractedScene, hierarchy: &SceneHierarchy, display: Option<&me_ecs::transform::RuntimeDisplayTransforms>) {
        out.dir_light = self.directional.iter().find(|(entity, ..)| hierarchy.is_active(*entity)).map(|(entity, light, world)| {
            let world = crate::display_transform(display, entity, world);
            let axis = -world.to_mat4().z_axis.truncate();
            let direction = if axis.length_squared() < 1e-4 || (axis.x.abs() < 1e-3 && axis.y.abs() < 1e-3) {
                Vec3::new(-0.45, -0.82, -0.35).normalize()
            } else {
                axis.normalize()
            };
            ExtractedDirLight {
                source: Some(entity),
                direction,
                color: Vec3::from_array(light.color),
                intensity: light.intensity,
                cast_shadows: light.cast_shadows,
            }
        });

        out.point_lights.clear();
        out.point_light_sources.clear();
        for (entity, light, world, order, shadows) in &self.points {
            if !hierarchy.is_active(entity) { continue; }
            out.point_lights.push(ExtractedPointLight {
                position: crate::display_transform(display, entity, world).translation(), range: light.range, color: Vec3::from_array(light.color), intensity: light.intensity,
            });
            out.point_light_sources.push(PointLightSource {
                entity, hierarchy_order: order.map_or(u32::MAX, |order| order.0), cast_shadows: shadows.is_none_or(|shadows| shadows.0),
            });
        }

        out.spot_lights.clear();
        for (entity, light, world, order) in &self.spots {
            if !light.enabled || !hierarchy.is_active(entity) { continue; }
            let Some(mut extracted) = ExtractedSpotLight::from_world_transform(entity, *light, crate::display_transform(display, entity, world)) else {
                if self.warned.insert((entity, SpotLightIssue::DegenerateSpotLightTransform)) {
                    tracing::warn!(?entity, "DegenerateSpotLightTransform");
                }
                continue;
            };
            if extracted.light.cast_shadows && extracted.light.outer_angle_deg > SpotLight::MAX_SHADOW_OUTER_ANGLE_DEG
                && self.warned.insert((entity, SpotLightIssue::SpotShadowAngleLimitExceeded))
            {
                tracing::warn!(?entity, outer_angle_deg = extracted.light.outer_angle_deg, "SpotShadowAngleLimitExceeded");
            }
            extracted.hierarchy_order = order.map_or(u32::MAX, |order| order.0);
            out.spot_lights.push(extracted);
        }
    }
}
