use super::*;
use crate::{CharacterController3D, CharacterMovement3D, MIN_COLLIDER_SIZE_3D, components2d::finite_or};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};

#[derive(Default)]
pub(super) struct Characters3D {
    pending: HashMap<Entity, Vec3>,
    movements: HashMap<Entity, CharacterMovement3D>,
}

impl Characters3D {
    pub(super) fn remove_entities(&mut self, removed: &HashSet<Entity>) {
        self.pending.retain(|entity, _| !removed.contains(entity));
        self.movements.retain(|entity, _| !removed.contains(entity));
    }
}

impl PhysicsWorld3D {
    /// The most recent fixed-step result for an active controller.
    pub fn character_movement(&self, entity: Entity) -> Option<CharacterMovement3D> {
        self.characters.movements.get(&entity).copied()
    }

    pub(super) fn prune_characters(&mut self, world: &World) {
        let active = |entity| {
            active_controller(world, entity).is_some()
                && self.entity_to_collider.get(&entity).is_some_and(|binding| self.collider_set[binding.handle].shape().is_convex())
        };
        self.characters.pending.retain(|&entity, _| active(entity));
        self.characters.movements.retain(|&entity, _| active(entity));
    }

    pub(super) fn step_characters(&mut self, dt: f32) {
        self.characters.movements.clear();
        if !self.scratch.inputs.has_controllers {
            return;
        }
        if !self.scratch.changed.is_empty() || !self.scratch.moved.is_empty() {
            self.refresh_queries();
        }
        for input in self.scratch.inputs.ordered() {
            let Some(config) = input.controller.filter(|config| config.enabled) else {
                continue;
            };
            let entity = input.entity;
            let movement = self.characters.pending.remove(&entity);
            // Preserve explicit ECS pose edits, including teleports.
            if self.scratch.moved.contains(&entity) {
                continue;
            }
            let Some(binding) = self.entity_to_body.get(&entity).filter(|binding| binding.config.kind == BodyKind::KinematicPosition) else {
                continue;
            };
            let Some(collider_binding) = self.entity_to_collider.get(&entity) else {
                continue;
            };
            let collider = &self.collider_set[collider_binding.handle];
            if collider.is_sensor() || !collider.shape().is_convex() {
                continue;
            }

            let body = &self.rigid_body_set[binding.handle];
            let mut target = *body.next_position();
            let origin = body.position().translation;
            let desired = movement.unwrap_or(target.translation - origin);
            let Some(relative) = collider.position_wrt_parent() else {
                continue;
            };
            let pose = Pose::from_parts(origin, target.rotation) * *relative;
            if !(pose.translation + desired).is_finite() || !desired.length_squared().is_finite() {
                continue;
            }
            let predicate = |handle, other: &Collider| other.is_enabled() && self.collider_to_entity.contains_key(&handle);
            let queries = self.broad_phase.as_query_pipeline(
                self.narrow_phase.query_dispatcher(),
                &self.rigid_body_set,
                &self.collider_set,
                QueryFilter {
                    flags: QueryFilterFlags::EXCLUDE_SENSORS,
                    groups: Some(collider.collision_groups()),
                    exclude_rigid_body: Some(binding.handle),
                    predicate: Some(&predicate),
                    ..Default::default()
                },
            );
            let result = rapier_controller(config).move_shape(dt, &queries, collider.shape(), &pose, desired, |_| {});
            target.translation = origin + result.translation;
            if !target.translation.is_finite() {
                continue;
            }
            self.rigid_body_set[binding.handle].set_next_kinematic_position(target);
            self.characters.movements.insert(
                entity,
                CharacterMovement3D { translation: result.translation, grounded: result.grounded, sliding_down_slope: result.is_sliding_down_slope },
            );
        }
    }
}

/// Accumulate world-space displacement for the next fixed step. A queued move replaces the
/// body's usual linear-velocity displacement for that step. An external pose edit takes precedence.
pub fn move_character_3d(world: &mut World, entity: Entity, displacement: Vec3) -> bool {
    if !displacement.length_squared().is_finite() || active_controller(world, entity).is_none() {
        return false;
    }
    let Some(mut physics) = world.get_resource_mut::<PhysicsWorld3D>() else {
        return false;
    };
    let displacement = physics.characters.pending.get(&entity).copied().unwrap_or(Vec3::ZERO) + displacement;
    if !displacement.length_squared().is_finite() {
        return false;
    }
    physics.characters.pending.insert(entity, displacement);
    true
}

fn active_controller(world: &World, entity: Entity) -> Option<CharacterController3D> {
    let config = world.get::<CharacterController3D>(entity).copied().filter(|config| config.enabled)?;
    let body = world.get::<RigidBody3D>(entity)?;
    let collider = world.get::<Collider3D>(entity)?;
    (body.enabled && body.kind == BodyKind::KinematicPosition && collider.enabled && !collider.is_sensor).then_some(config)
}

fn rapier_controller(config: CharacterController3D) -> KinematicCharacterController {
    let default = CharacterController3D::default();
    let slope = finite_or(config.slope_limit_degrees, default.slope_limit_degrees).clamp(0.0, 90.0).to_radians();
    let offset = finite_or(config.skin_width, default.skin_width).max(MIN_COLLIDER_SIZE_3D);
    let step = finite_or(config.step_height, default.step_height);
    let width = finite_or(config.step_min_width, default.step_min_width).max(MIN_COLLIDER_SIZE_3D);
    let snap = finite_or(config.snap_to_ground, default.snap_to_ground);
    KinematicCharacterController {
        up: Vec3::from_array(config.up).try_normalize().unwrap_or(Vec3::Y),
        offset: CharacterLength::Absolute(offset),
        slide: config.slide,
        autostep: (step > 0.0).then_some(CharacterAutostep {
            max_height: CharacterLength::Absolute(step),
            min_width: CharacterLength::Absolute(width),
            include_dynamic_bodies: false,
        }),
        max_slope_climb_angle: slope,
        min_slope_slide_angle: slope,
        snap_to_ground: (snap > 0.0).then_some(CharacterLength::Absolute(snap)),
        ..Default::default()
    }
}
