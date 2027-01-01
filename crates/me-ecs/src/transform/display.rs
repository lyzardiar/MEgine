//! Read-only runtime transforms derived after authoritative propagation.

use super::{LocalTransform, ParentEntity, WorldTransform};
use crate::SceneActive;
use bevy_ecs::prelude::*;
use me_base::{FxHashMap, Mat4, Vec2};
use std::collections::HashMap;

/// World XY and the rotation adjustment to the current world basis of a live body.
#[derive(Clone, Copy, Debug)]
pub struct RuntimeDisplayBody2D {
    pub position: Vec2,
    pub angle_delta: f32,
    pub interpolating: bool,
}

impl RuntimeDisplayBody2D {
    pub fn apply(self, world: Mat4) -> Mat4 {
        let mut display = Mat4::from_rotation_z(self.angle_delta) * world;
        display.w_axis = world.w_axis;
        display.w_axis.x = self.position.x;
        display.w_axis.y = self.position.y;
        display
    }
}

/// This frame's Game/Player transforms. Simulation and editor Scene views keep using WorldTransform.
#[derive(Default, Resource)]
pub struct RuntimeDisplayTransforms {
    alpha: f32,
    nodes: FxHashMap<Entity, DisplayNode>,
}

#[derive(Clone, Copy)]
struct DisplayNode {
    authority: Option<Mat4>,
    transform: Option<WorldTransform>,
    valid_chain: bool,
    interpolation_source: Option<Entity>,
}

struct InputNode {
    local: Mat4,
    world: Option<Mat4>,
    parent: Option<Entity>,
    active: bool,
}

impl RuntimeDisplayTransforms {
    pub fn get(&self, entity: Entity) -> Option<&WorldTransform> { self.nodes.get(&entity)?.transform.as_ref() }

    pub fn alpha(&self) -> f32 { self.alpha }

    /// The nearest independent interpolating body, if this entity inherits its display pose.
    pub fn interpolation_source(&self, entity: Entity) -> Option<Entity> { self.nodes.get(&entity)?.interpolation_source }

    pub fn sample(world: &mut World, alpha: f32, bodies: &HashMap<Entity, RuntimeDisplayBody2D>, camera_centers: &HashMap<Entity, Vec2>) -> Self {
        if bodies.is_empty() && camera_centers.is_empty() {
            let mut fast_query = world.query_filtered::<(Entity, Option<&WorldTransform>, Option<&SceneActive>), With<LocalTransform>>();
            let cap = fast_query.iter(world).size_hint().0;
            let mut nodes = FxHashMap::with_capacity_and_hasher(cap, Default::default());
            let mut exact = true;
            for (entity, world_transform, active) in fast_query.iter(world) {
                match (world_transform, active.is_none_or(|a| a.0)) {
                    (Some(wt), true) if wt.to_mat4().is_finite() => {
                        nodes.insert(entity, DisplayNode {
                            authority: None,
                            transform: Some(*wt),
                            valid_chain: true,
                            interpolation_source: None,
                        });
                    }
                    _ => {
                        exact = false;
                        break;
                    }
                }
            }
            if exact {
                return Self { alpha, nodes };
            }
        }
        let mut query = world.query::<(Entity, &LocalTransform, Option<&WorldTransform>, Option<&ParentEntity>, Option<&SceneActive>)>();
        let inputs: FxHashMap<_, _> = query.iter(world).map(|(entity, local, world, parent, active)| (entity, InputNode {
            local: Mat4::from(local.to_affine()), world: world.map(WorldTransform::to_mat4),
            parent: parent.map(|link| link.0), active: active.is_none_or(|active| active.0),
        })).collect();
        let mut children = FxHashMap::<Entity, Vec<Entity>>::default();
        let mut order = Vec::with_capacity(inputs.len());
        for (&entity, input) in &inputs {
            match input.parent {
                Some(parent) if inputs.contains_key(&parent) => children.entry(parent).or_default().push(entity),
                _ => order.push(entity),
            }
        }
        let mut nodes = FxHashMap::<Entity, DisplayNode>::with_capacity_and_hasher(inputs.len(), Default::default());
        let mut index = 0;
        while let Some(&entity) = order.get(index) {
            let input = &inputs[&entity];
            let parent = input.parent.and_then(|parent| nodes.get(&parent));
            let matrix = parent.and_then(|parent| parent.authority).unwrap_or(Mat4::IDENTITY) * input.local;
            let authority = input.world.filter(|matrix| matrix.is_finite()).or_else(|| matrix.is_finite().then_some(matrix));
            let mut valid_chain = input.active && input.local.is_finite() && input.world.is_none_or(|matrix| matrix.is_finite()) && authority.is_some()
                && (input.parent.is_none() || parent.is_some_and(|parent| parent.valid_chain));
            let mut transform = authority;
            let mut interpolation_source = None;
            if valid_chain {
                let authority = authority.expect("valid world basis");
                let (mut display, source) = if let Some(body) = bodies.get(&entity) {
                    (body.apply(authority), body.interpolating.then_some(entity))
                } else if let Some(parent) = parent {
                    (parent.transform.expect("valid parent basis").to_mat4() * input.local, parent.interpolation_source)
                } else { (authority, None) };
                if let Some(center) = camera_centers.get(&entity) {
                    display.w_axis.x = center.x;
                    display.w_axis.y = center.y;
                }
                if display.is_finite() {
                    transform = Some(display);
                    interpolation_source = source;
                } else {
                    valid_chain = false;
                }
            }
            nodes.insert(entity, DisplayNode { authority, transform: transform.map(|matrix| WorldTransform { matrix: matrix.to_cols_array() }),
                valid_chain, interpolation_source });
            order.extend(children.remove(&entity).into_iter().flatten());
            index += 1;
        }
        // A cycle and its dependent nodes have no valid parent-first ordering.
        for (entity, input) in inputs {
            nodes.entry(entity).or_insert_with(|| {
                let authority = input.world.filter(|matrix| matrix.is_finite());
                DisplayNode { authority, valid_chain: false, interpolation_source: None, transform: authority.map(|matrix| WorldTransform { matrix: matrix.to_cols_array() }) }
            });
        }
        Self { alpha, nodes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::{Quat, Vec3};

    #[test]
    fn display_tree_keeps_independent_world_boundaries_and_affine_basis() {
        let mut world = World::new();
        let parent_local = LocalTransform::from_trs(Vec3::new(2.0, 1.0, 2.0), Quat::from_rotation_z(0.6), Vec3::new(-2.0, 3.0, 1.0));
        let child_local = LocalTransform::from_trs(Vec3::new(1.0, 0.0, 3.0), Quat::from_rotation_z(0.7), Vec3::ONE);
        let parent_world = WorldTransform::from_affine(parent_local.to_affine());
        let child_world = WorldTransform::from_affine(parent_local.to_affine() * child_local.to_affine());
        let parent = world.spawn((parent_local, parent_world)).id();
        let child = world.spawn((child_local, child_world, ParentEntity(parent))).id();
        let grandchild = world.spawn((LocalTransform::from_translation(Vec3::X), ParentEntity(child))).id();
        let sibling = world.spawn((LocalTransform::from_translation(Vec3::X), ParentEntity(parent))).id();
        let bodies = HashMap::from([
            (parent, RuntimeDisplayBody2D { position: Vec2::new(1.0, 0.5), angle_delta: 0.2, interpolating: true }),
            (child, RuntimeDisplayBody2D { position: Vec2::new(4.0, 5.0), angle_delta: -0.3, interpolating: false }),
        ]);
        let tree = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::new());
        let body = tree.get(child).unwrap().to_mat4();
        let expected_rotation = Quat::from_rotation_z(-0.3);
        let authority = child_world.to_mat4();
        for (axis, authored) in [(body.x_axis, authority.x_axis), (body.y_axis, authority.y_axis), (body.z_axis, authority.z_axis)] {
            assert!(axis.truncate().abs_diff_eq(expected_rotation * authored.truncate(), 1e-6));
        }
        assert!(body.determinant() < 0.0);
        assert_eq!(body.w_axis.truncate(), Vec3::new(4.0, 5.0, 5.0));
        assert_eq!(tree.get(grandchild).unwrap().translation(), body.transform_point3(Vec3::X));
        assert_eq!(tree.interpolation_source(grandchild), None);
        assert_eq!(tree.interpolation_source(sibling), Some(parent));
        assert_eq!(*world.get::<WorldTransform>(child).unwrap(), child_world);
        assert_eq!(*world.get::<LocalTransform>(child).unwrap(), child_local);
    }

    #[test]
    fn display_tree_uses_authority_when_a_parent_is_missing_or_cyclic() {
        let mut world = World::new();
        let missing = world.spawn_empty().id();
        world.despawn(missing);
        let authority = WorldTransform::from_affine(LocalTransform::from_translation(Vec3::new(2.0, 3.0, 4.0)).to_affine());
        let entity = world.spawn((LocalTransform::IDENTITY, authority, ParentEntity(missing))).id();
        let bodies = HashMap::from([(entity, RuntimeDisplayBody2D { position: Vec2::ZERO, angle_delta: 1.0, interpolating: true })]);
        for parent in [missing, entity] {
            world.entity_mut(entity).insert(ParentEntity(parent));
            let tree = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::new());
            assert_eq!(tree.get(entity), Some(&authority));
            assert_eq!(tree.interpolation_source(entity), None);
        }
    }
}
