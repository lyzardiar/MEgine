#[cfg(feature = "physics-2d")]
use crate::{BodyKind, RigidBody2D, transforms2d::{HierarchyTransform, hierarchy_transform}};
use me_ecs::{Component, Entity, LocalTransform, World, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
#[cfg(feature = "physics-2d")]
use std::collections::HashMap;

/// Stationary liquid occupying the world half-plane below a horizontal surface.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct BuoyancyEffector2D {
    pub enabled: bool,
    pub surface_offset: f32,
    pub density: f32,
    pub linear_drag: f32,
    pub angular_drag: f32,
    pub affected_layers: u32,
}

impl Default for BuoyancyEffector2D {
    fn default() -> Self {
        Self { enabled: true, surface_offset: 0.0, density: 1.0, linear_drag: 1.0, angular_drag: 1.0, affected_layers: u32::MAX }
    }
}

impl BuoyancyEffector2D {
    pub fn normalized(self) -> Self {
        let nonnegative = |value: f32| if value.is_finite() && value > 0.0 { value } else { 0.0 };
        Self {
            surface_offset: if self.surface_offset.is_finite() && self.surface_offset != 0.0 { self.surface_offset } else { 0.0 },
            density: nonnegative(self.density),
            linear_drag: nonnegative(self.linear_drag),
            angular_drag: nonnegative(self.angular_drag),
            ..self
        }
    }

    pub fn is_normalized(self) -> bool {
        let normalized = self.normalized();
        self.surface_offset.to_bits() == normalized.surface_offset.to_bits()
            && self.density.to_bits() == normalized.density.to_bits()
            && self.linear_drag.to_bits() == normalized.linear_drag.to_bits()
            && self.angular_drag.to_bits() == normalized.angular_drag.to_bits()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuoyancyStatus2D {
    MissingTransform,
    Inactive,
    InvalidHeight,
    InvalidBody,
    Disabled,
    NoAffectedLayers,
    NoEffect,
    Configured,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancySurface2D {
    pub height: Option<f32>,
    pub status: BuoyancyStatus2D,
}

/// Read the current authoritative hierarchy and evaluate the liquid source for simulation or authoring.
#[cfg(feature = "physics-2d")]
pub fn buoyancy_surface_2d(world: &World, entity: Entity, effector: BuoyancyEffector2D) -> BuoyancySurface2D {
    resolve_buoyancy_surface_2d(world, entity, effector.normalized(), &mut HashMap::new())
}

#[cfg(not(feature = "physics-2d"))]
pub fn buoyancy_surface_2d(_world: &World, _entity: Entity, _effector: BuoyancyEffector2D) -> BuoyancySurface2D {
    BuoyancySurface2D { height: None, status: BuoyancyStatus2D::Disabled }
}

#[cfg(feature = "physics-2d")]
pub(crate) fn resolve_buoyancy_surface_2d(world: &World, entity: Entity, config: BuoyancyEffector2D, hierarchy: &mut HashMap<Entity, HierarchyTransform>) -> BuoyancySurface2D {
    use BuoyancyStatus2D::*;
    let node = hierarchy_transform(world, entity, hierarchy);
    if !node.complete || world.get::<LocalTransform>(entity).is_none() || world.get::<WorldTransform>(entity).is_none() {
        return BuoyancySurface2D { height: None, status: MissingTransform };
    }
    let origin = node.matrix.w_axis.truncate();
    let height = origin.y + config.surface_offset;
    let height = (origin.is_finite() && height.is_finite()).then_some(height);
    let status = if !node.active {
        Inactive
    } else if height.is_none() {
        InvalidHeight
    } else if world.get::<RigidBody2D>(entity).is_some_and(|body| !body.enabled || body.kind != BodyKind::Fixed) {
        InvalidBody
    } else if !config.enabled {
        Disabled
    } else if config.affected_layers == 0 {
        NoAffectedLayers
    } else if config.density == 0.0 && config.linear_drag == 0.0 && config.angular_drag == 0.0 {
        NoEffect
    } else {
        Configured
    };
    BuoyancySurface2D { height, status }
}
