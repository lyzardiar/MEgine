//! Authored 3D spot lights and shared ECS light extraction.

use crate::{DirectionalLight, ExtractedDirLight, ExtractedPointLight, ExtractedScene, PointLight};
use me_base::Vec3;
use me_ecs::{Component, Entity, HierarchyOrder, Local, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_ecs::bevy_ecs::system::SystemParam;
use std::collections::HashSet;

impl DirectionalLight {
    /// Direction used for the default scene's sun and invalid world axes.
    pub fn default_direction() -> Vec3 { Vec3::new(-0.45, -0.82, -0.35).normalize() }

    /// Clamp authored overrides while keeping missing and explicit zero values distinct.
    pub fn normalized_shadows(mut self) -> Self {
        fn normalized(value: Option<f32>, max: f32) -> Option<f32> { value.filter(|value| value.is_finite()).map(|value| value.clamp(0.0, max)) }
        self.shadow_strength = normalized(self.shadow_strength, 1.0);
        self.shadow_distance = normalized(self.shadow_distance, 160.0);
        self.shadow_bias = normalized(self.shadow_bias, 0.05);
        self.shadow_normal_bias = normalized(self.shadow_normal_bias, 1.0);
        self
    }
}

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
    light_world_direction(transform)
}

fn light_world_direction(transform: &WorldTransform) -> Option<Vec3> {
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

type DirectionalLights<'w, 's> = Query<'w, 's, (Entity, &'static DirectionalLight, &'static WorldTransform, Option<&'static HierarchyOrder>)>;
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
        // Keep an authored zero-mask sun when every active sun is masked so it suppresses fallback lighting.
        out.dir_light = self.directional.iter().filter(|(entity, ..)| hierarchy.is_active(*entity))
            .min_by_key(|(entity, _, _, order)| (out.target_layers_3d(Some(*entity)) == 0, order.map_or(entity.index_u32(), |order| order.0), entity.to_bits()))
            .map(|(entity, light, world, _)| {
                let light = light.normalized_shadows();
                ExtractedDirLight {
                    source: Some(entity),
                    direction: light_world_direction(crate::display_transform(display, entity, world)).unwrap_or_else(DirectionalLight::default_direction),
                    color: Vec3::from_array(light.color),
                    intensity: light.intensity,
                    cast_shadows: light.cast_shadows,
                    shadow_strength: light.shadow_strength,
                    shadow_distance: light.shadow_distance,
                    shadow_bias: light.shadow_bias,
                    shadow_normal_bias: light.shadow_normal_bias,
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

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Mat4, Quat};
    use me_ecs::{ParentEntity, SceneActive, Schedule, World};

    #[test]
    fn directional_light_uses_world_axis_with_finite_fallback() {
        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let source = world.spawn((DirectionalLight::default(), WorldTransform::IDENTITY)).id();
        let mut schedule = Schedule::default();
        schedule.add_systems(crate::extract_scene_system);
        let fallback = Vec3::new(-0.45, -0.82, -0.35).normalize();
        let near_z = Quat::from_rotation_y(0.0005);
        let default_sun = Quat::from_rotation_arc(-Vec3::Z, DirectionalLight::default_direction());
        for (matrix, expected) in [
            (Mat4::IDENTITY, -Vec3::Z),
            (Mat4::from_rotation_y(std::f32::consts::PI), Vec3::Z),
            (Mat4::from_quat(near_z), near_z * -Vec3::Z),
            (Mat4::from_quat(default_sun), fallback),
            (Mat4::from_scale(Vec3::new(1.0, 1.0, -1e30)), Vec3::Z),
            (Mat4::from_scale(Vec3::new(1.0, 1.0, 0.0)), fallback),
            (Mat4::from_scale(Vec3::new(1.0, 1.0, f32::NAN)), fallback),
        ] {
            world.entity_mut(source).insert(WorldTransform { matrix: matrix.to_cols_array() });
            schedule.run(&mut world);
            let light = world.resource::<ExtractedScene>().dir_light.unwrap();
            assert_eq!(light.source, Some(source));
            assert!(light.direction.abs_diff_eq(expected, 1e-6), "{:?} != {expected:?}", light.direction);
        }
    }

    #[test]
    fn directional_light_prioritizes_nonempty_target_layers() {
        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let light = (DirectionalLight::default(), WorldTransform::IDENTITY);
        let empty = crate::RenderTargetLayers3D { mask: 0 };
        let mask = 1 << 31;
        let earlier = world.spawn((light, HierarchyOrder(1), empty)).id();
        let later = world.spawn((light, HierarchyOrder(2), crate::RenderTargetLayers3D { mask })).id();
        let mut schedule = Schedule::default();
        schedule.add_systems(crate::extract_scene_system);
        let selected = |world: &World| {
            let scene = world.resource::<ExtractedScene>();
            let source = scene.dir_light.unwrap().source;
            (source, scene.target_layers_3d(source))
        };
        schedule.run(&mut world);
        assert_eq!(selected(&world), (Some(later), mask));
        world.entity_mut(later).insert(empty);
        schedule.run(&mut world);
        assert_eq!(selected(&world), (Some(earlier), 0));
        world.entity_mut(earlier).remove::<crate::RenderTargetLayers3D>();
        schedule.run(&mut world);
        assert_eq!(selected(&world), (Some(earlier), u32::MAX));
    }

    #[test]
    fn directional_light_selects_first_active_in_hierarchy_order() {
        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let parent = world.spawn(SceneActive(false)).id();
        let light = (DirectionalLight::default(), WorldTransform::IDENTITY);
        let later = world.spawn((light, HierarchyOrder(9))).id();
        let earlier = world.spawn((light, HierarchyOrder(4))).id();
        let child = world.spawn((light, HierarchyOrder(2), ParentEntity(parent))).id();
        let mut schedule = Schedule::default();
        schedule.add_systems(crate::extract_scene_system);
        let source = |world: &World| world.resource::<ExtractedScene>().dir_light.unwrap().source;
        schedule.run(&mut world);
        assert_eq!(source(&world), Some(earlier));
        world.entity_mut(earlier).insert(HierarchyOrder(10));
        schedule.run(&mut world);
        assert_eq!(source(&world), Some(later));
        world.entity_mut(parent).insert(SceneActive(true));
        schedule.run(&mut world);
        assert_eq!(source(&world), Some(child));
    }
}
