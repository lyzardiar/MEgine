//! Undoable authoring of 3D physics on scene entities.

use super::{CanvasSpawn, InverseOp, SceneOp, TxError, entity_from_bits, rebind_entity};
use bevy_ecs::prelude::*;
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::{BodyKind, CharacterController3D, Collider3D, ColliderGeometry3D, ColliderMaterial3D, ColliderShape3D, MIN_COLLIDER_SIZE_3D, PhysicsCombine3D, PhysicsSettings3D, RigidBody3D, SceneLayer, set_physics_settings_3d};
use me_render::MeshRenderer;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug)]
pub enum Physics3DPreset {
    DynamicBox,
    StaticFloor,
    TriggerZone,
    HingePendulum,
}

/// Build the one-click repair in which every collider on the selected layer accepts the source layer.
pub fn reciprocate_collision_mask_3d(world: &mut World, source: Entity, target_layer: u8) -> Result<SceneOp, TxError> {
    let source = scene_entity(world, source.to_bits())?;
    collider_at(world, source)?;
    let source_layer = world.get::<SceneLayer>(source).map_or(0, |layer| layer.0);
    validate_layer(source_layer)?;
    validate_layer(target_layer)?;
    let mut updates: Vec<_> = world.query::<(Entity, &Collider3D, Option<&SceneLayer>)>().iter(world)
        .filter(|(_, _, layer)| layer.map_or(0, |layer| layer.0.min(31)) == target_layer)
        .filter_map(|(entity, collider, _)| {
            let mask = collider.collision_mask | (1u32 << source_layer);
            (mask != collider.collision_mask).then_some((entity.to_bits(), mask))
        }).collect();
    me_base::sort::sort_unstable_by_key(&mut updates, |(entity, _)| *entity);
    Ok(SceneOp::SetCollisionMasks3D { updates })
}

pub(super) fn spawn(world: &mut World, preset: Physics3DPreset, mut local: LocalTransform, sibling_index: u32, spawned: &mut Vec<Entity>) -> InverseOp {
    if matches!(preset, Physics3DPreset::HingePendulum) { return spawn_hinge_pendulum(world, local, sibling_index, spawned); }
    let (name, body, collider) = match preset {
        Physics3DPreset::DynamicBox => ("Physics Dynamic Box", Some(RigidBody3D::default()), Collider3D::default()),
        Physics3DPreset::StaticFloor => {
            local.scale = [10.0, 1.0, 10.0];
            ("Physics Static Floor", Some(RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }), Collider3D::default())
        }
        Physics3DPreset::TriggerZone => {
            let collider = Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::ONE }, is_sensor: true, ..Default::default() };
            ("Physics Trigger Zone 3D", None, collider)
        }
        Physics3DPreset::HingePendulum => unreachable!(),
    };
    let entity = CanvasSpawn { name: name.into(), local, sibling_index, ..Default::default() }.spawn(world, &[]);
    let mut target = world.entity_mut(entity);
    target.insert(collider);
    if let Some(body) = body { target.insert((body, MeshRenderer::default())); }
    spawned.push(entity);
    InverseOp::DespawnSpawned(entity)
}

fn spawn_hinge_pendulum(world: &mut World, local: LocalTransform, sibling_index: u32, spawned: &mut Vec<Entity>) -> InverseOp {
    let pivot = CanvasSpawn { name: "Hinge_Pivot_3D".into(), local, sibling_index, ..Default::default() }.spawn(world, &[]);
    world.entity_mut(pivot).insert((
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D { shape: ColliderShape3D::Ball { radius: 0.35 }, ..Default::default() },
        MeshRenderer { mesh_id: 1, ..Default::default() },
    ));
    let mut arm_pose = local;
    arm_pose.translation[1] -= 1.0;
    arm_pose.scale = [0.3, 1.5, 0.3];
    let arm = CanvasSpawn { name: "Pendulum_Arm_3D".into(), local: arm_pose, sibling_index: sibling_index.saturating_add(1), ..Default::default() }.spawn(world, &[]);
    let stable_id = crate::record_keys::record_id(world, pivot);
    world.entity_mut(arm).insert((
        RigidBody3D::default(), Collider3D::default(), MeshRenderer::default(),
        me_physics::HingeJoint3D {
            connected_body: me_physics::RuntimeBodyBinding::Entity { entity: pivot, stable_id },
            local_anchor_a: [0.0, 1.0 / 1.5, 0.0],
            local_axis_a: [0.0, 0.0, 1.0], local_axis_b: [0.0, 0.0, 1.0],
            ..Default::default()
        },
    ));
    let entities = vec![pivot, arm];
    spawned.extend(&entities);
    InverseOp::DespawnCanvas(entities)
}

#[derive(Clone, Debug)]
pub(super) enum Physics3DBefore {
    Body(Entity, Option<RigidBody3D>),
    Collider(Entity, Option<Collider3D>, Option<ColliderMaterial3D>, Option<PhysicsCombine3D>),
    Geometry(Entity, Option<Box<ColliderGeometry3D>>),
    Character(Entity, Option<CharacterController3D>),
    Material(Entity, Option<ColliderMaterial3D>),
    Combine(Entity, Option<PhysicsCombine3D>),
    Layer(Entity, Option<SceneLayer>),
    Masks(Vec<(Entity, u32)>),
    Settings(Option<PhysicsSettings3D>),
}

impl Physics3DBefore {
    pub(super) fn restore(self, world: &mut World) {
        match self {
            Self::Body(entity, before) => { exchange(world, entity, before); }
            Self::Collider(entity, before, material, combine) => {
                exchange(world, entity, before);
                if material.is_some() || before.is_none() { exchange(world, entity, material); }
                if combine.is_some() || before.is_none() { exchange(world, entity, combine); }
            }
            Self::Geometry(entity, before) => { exchange(world, entity, before.map(|geometry| *geometry)); }
            Self::Character(entity, before) => { exchange(world, entity, before); }
            Self::Material(entity, before) => { exchange(world, entity, before); }
            Self::Combine(entity, before) => { exchange(world, entity, before); }
            Self::Layer(entity, before) => { exchange(world, entity, before); }
            Self::Masks(before) => {
                for (entity, mask) in before {
                    if let Some(mut collider) = world.get_mut::<Collider3D>(entity) { collider.collision_mask = mask; }
                }
            }
            Self::Settings(before) => {
                set_physics_settings_3d(world, before.unwrap_or_default());
                if before.is_none() { world.remove_resource::<PhysicsSettings3D>(); }
            }
        }
    }

    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        match self {
            Self::Body(entity, _) | Self::Collider(entity, ..) | Self::Geometry(entity, _) | Self::Character(entity, _)
            | Self::Material(entity, _) | Self::Combine(entity, _) | Self::Layer(entity, _) => rebind_entity(entities, entity),
            Self::Masks(before) => before.iter_mut().for_each(|(entity, _)| rebind_entity(entities, entity)),
            Self::Settings(_) => {}
        }
    }
}

pub(super) fn apply(world: &mut World, op: &SceneOp) -> Result<InverseOp, TxError> {
    let before = match op {
        SceneOp::SetRigidBody3D { entity_bits, body } => {
            let entity = scene_entity(world, *entity_bits)?;
            let before = Physics3DAuthoring::live(world, entity);
            before.validate_change(Physics3DAuthoring { body: *body, ..before }, *entity_bits)?;
            let previous = before.body;
            if !exchange(world, entity, *body) { return Ok(InverseOp::Noop); }
            Physics3DBefore::Body(entity, previous)
        }
        SceneOp::SetCollider3D { entity_bits, collider } => {
            let entity = scene_entity(world, *entity_bits)?;
            let before = Physics3DAuthoring::live(world, entity);
            before.validate_change(Physics3DAuthoring { collider: *collider, ..before }, *entity_bits)?;
            let previous = before.collider;
            if !exchange(world, entity, *collider) { return Ok(InverseOp::Noop); }
            let (material, combine) = if collider.is_none() {
                let mut target = world.entity_mut(entity);
                (target.take::<ColliderMaterial3D>(), target.take::<PhysicsCombine3D>())
            } else { (None, None) };
            Physics3DBefore::Collider(entity, previous, material, combine)
        }
        SceneOp::SetColliderGeometry3D { entity_bits, geometry } => {
            let entity = scene_entity(world, *entity_bits)?;
            let before = Physics3DAuthoring::live(world, entity);
            if before.geometry == geometry.as_deref() { return Ok(InverseOp::Noop); }
            before.validate_change(Physics3DAuthoring { geometry: geometry.as_deref(), ..before }, *entity_bits)?;
            let previous = before.geometry.cloned().map(Box::new);
            exchange(world, entity, geometry.as_deref().cloned());
            Physics3DBefore::Geometry(entity, previous)
        }
        SceneOp::SetCharacterController3D { entity_bits, controller } => {
            let entity = scene_entity(world, *entity_bits)?;
            let before = Physics3DAuthoring::live(world, entity);
            let previous = before.character;
            if previous == *controller { return Ok(InverseOp::Noop); }
            before.validate_change(Physics3DAuthoring { character: *controller, ..before }, *entity_bits)?;
            exchange(world, entity, *controller);
            Physics3DBefore::Character(entity, previous)
        }
        SceneOp::SetColliderMaterial3D { entity_bits, material } => {
            let entity = scene_entity(world, *entity_bits)?;
            collider_at(world, entity)?;
            validate_material(material.as_ref())?;
            let previous = world.get::<ColliderMaterial3D>(entity).cloned();
            let next = material.as_ref().map(|(path, value)| ColliderMaterial3D { path: path.clone(), resolved: Some(*value) });
            if !exchange(world, entity, next) { return Ok(InverseOp::Noop); }
            Physics3DBefore::Material(entity, previous)
        }
        SceneOp::SetPhysicsCombine3D { entity_bits, combine } => {
            let entity = scene_entity(world, *entity_bits)?;
            collider_at(world, entity)?;
            let previous = world.get::<PhysicsCombine3D>(entity).copied();
            if !exchange(world, entity, *combine) { return Ok(InverseOp::Noop); }
            Physics3DBefore::Combine(entity, previous)
        }
        SceneOp::SetSceneLayer { entity_bits, layer } => {
            validate_layer(*layer)?;
            let entity = scene_entity(world, *entity_bits)?;
            let previous = world.get::<SceneLayer>(entity).copied();
            if previous.map_or(0, |layer| layer.0) == *layer { return Ok(InverseOp::Noop); }
            exchange(world, entity, Some(SceneLayer(*layer)));
            Physics3DBefore::Layer(entity, previous)
        }
        SceneOp::SetCollisionMasks3D { updates } => {
            let mut changes = Vec::with_capacity(updates.len());
            validate_masks(updates, |bits, mask| {
                let entity = scene_entity(world, bits)?;
                let previous = collider_at(world, entity)?.collision_mask;
                if previous != mask { changes.push((entity, previous, mask)); }
                Ok(())
            })?;
            if changes.is_empty() { return Ok(InverseOp::Noop); }
            for &(entity, _, mask) in &changes { world.get_mut::<Collider3D>(entity).unwrap().collision_mask = mask; }
            Physics3DBefore::Masks(changes.into_iter().map(|(entity, previous, _)| (entity, previous)).collect())
        }
        SceneOp::SetPhysicsSettings3D(settings) => {
            validate_settings(*settings)?;
            let previous = world.get_resource::<PhysicsSettings3D>().copied();
            if previous.unwrap_or_default() == *settings { return Ok(InverseOp::Noop); }
            set_physics_settings_3d(world, *settings);
            Physics3DBefore::Settings(previous)
        }
        _ => unreachable!("expected a 3D physics edit"),
    };
    Ok(InverseOp::RestorePhysics3D(before))
}

fn scene_entity(world: &World, bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    world.get::<LocalTransform>(entity).map(|_| entity).ok_or(TxError::UnknownEntity(bits))
}

fn collider_at(world: &World, entity: Entity) -> Result<&Collider3D, TxError> {
    world.get::<Collider3D>(entity).ok_or(TxError::MissingCollider3D(entity.to_bits()))
}

fn exchange<T: Component + PartialEq>(world: &mut World, entity: Entity, next: Option<T>) -> bool {
    let Ok(mut target) = world.get_entity_mut(entity) else { return false; };
    if target.get::<T>() == next.as_ref() { return false; }
    if let Some(next) = next { target.insert(next); } else { target.remove::<T>(); }
    true
}

#[derive(Default)]
pub(super) struct Physics3DDryRun<'a> {
    despawned: HashSet<Entity>,
    bodies: HashMap<Entity, Option<RigidBody3D>>,
    colliders: HashMap<Entity, Option<Collider3D>>,
    geometries: HashMap<Entity, Option<Cow<'a, ColliderGeometry3D>>>,
    characters: HashMap<Entity, Option<CharacterController3D>>,
}

impl<'a> Physics3DDryRun<'a> {
    pub(super) fn despawn(&mut self, entity: Entity) { self.despawned.insert(entity); }

    fn entity(&self, world: &World, bits: u64) -> Result<Entity, TxError> {
        let entity = scene_entity(world, bits)?;
        if self.despawned.contains(&entity) { return Err(TxError::UnknownEntity(bits)); }
        Ok(entity)
    }

    fn body(&self, world: &World, entity: Entity) -> Option<RigidBody3D> {
        self.bodies.get(&entity).copied().unwrap_or_else(|| world.get::<RigidBody3D>(entity).copied())
    }

    fn collider(&self, world: &World, entity: Entity) -> Option<Collider3D> {
        self.colliders.get(&entity).copied().unwrap_or_else(|| world.get::<Collider3D>(entity).copied())
    }

    fn geometry<'w>(&'w self, world: &'w World, entity: Entity) -> Option<&'w ColliderGeometry3D> {
        self.geometries.get(&entity).map_or_else(|| world.get::<ColliderGeometry3D>(entity), Option::as_deref)
    }

    fn character(&self, world: &World, entity: Entity) -> Option<CharacterController3D> {
        self.characters.get(&entity).copied().unwrap_or_else(|| world.get::<CharacterController3D>(entity).copied())
    }

    fn authoring<'w>(&'w self, world: &'w World, entity: Entity) -> Physics3DAuthoring<'w> {
        Physics3DAuthoring { body: self.body(world, entity), collider: self.collider(world, entity), geometry: self.geometry(world, entity), character: self.character(world, entity) }
    }

    pub(super) fn check_prefab(&mut self, world: &World, op: &SceneOp, bits: u64, key: &str) -> Result<bool, TxError> {
        use super::prefab_transaction;
        prefab_transaction::validate_command(world, op)?;
        let entity = self.entity(world, bits)?;
        let mut before = crate::format::capture_document_record(world, entity).ok_or(TxError::UnknownEntity(bits))?;
        before.rigid_body_3d = self.body(world, entity);
        before.collider_3d = self.collider(world, entity);
        before.collider_geometry_3d = self.geometry(world, entity).cloned();
        before.character_controller_3d = self.character(world, entity);
        let key = key.parse::<crate::prefab_diff::PrefabFieldId>()?;
        let after = match op {
            SceneOp::SetPrefabField { value, .. } => crate::prefab_diff::staged_field(&before, &key, value.as_ref(), true)?,
            SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. } => {
                prefab_transaction::staged_revert_node(world, bits, &key, matches!(op, SceneOp::RevertPrefabComponent { .. }), &before)?
            }
            _ => unreachable!("expected a 3D physics Prefab edit"),
        };
        validate_prefab_physics(&before, &after)?;
        match key.component_key() {
            Some("rigid_body_3d") => { self.bodies.insert(entity, after.rigid_body_3d); }
            Some("collider_3d") => { self.colliders.insert(entity, after.collider_3d); }
            Some("collider_geometry_3d") => { self.geometries.insert(entity, after.collider_geometry_3d.map(Cow::Owned)); }
            Some("character_controller_3d") => { self.characters.insert(entity, after.character_controller_3d); }
            _ => unreachable!("expected a 3D physics component key"),
        }
        Ok(true)
    }

    pub(super) fn check(&mut self, world: &World, op: &'a SceneOp) -> Result<bool, TxError> {
        match op {
            SceneOp::SetRigidBody3D { entity_bits, body } => {
                let entity = self.entity(world, *entity_bits)?;
                let before = self.authoring(world, entity);
                before.validate_change(Physics3DAuthoring { body: *body, ..before }, *entity_bits)?;
                self.bodies.insert(entity, *body);
            }
            SceneOp::SetCollider3D { entity_bits, collider } => {
                let entity = self.entity(world, *entity_bits)?;
                let before = self.authoring(world, entity);
                before.validate_change(Physics3DAuthoring { collider: *collider, ..before }, *entity_bits)?;
                self.colliders.insert(entity, *collider);
            }
            SceneOp::SetColliderGeometry3D { entity_bits, geometry } => {
                let entity = self.entity(world, *entity_bits)?;
                let geometry = geometry.as_deref();
                let before = self.authoring(world, entity);
                if before.geometry == geometry { return Ok(false); }
                before.validate_change(Physics3DAuthoring { geometry, ..before }, *entity_bits)?;
                self.geometries.insert(entity, geometry.map(Cow::Borrowed));
            }
            SceneOp::SetCharacterController3D { entity_bits, controller } => {
                let entity = self.entity(world, *entity_bits)?;
                let before = self.authoring(world, entity);
                if before.character == *controller { return Ok(false); }
                before.validate_change(Physics3DAuthoring { character: *controller, ..before }, *entity_bits)?;
                self.characters.insert(entity, *controller);
            }
            SceneOp::SetColliderMaterial3D { entity_bits, material } => {
                let entity = self.entity(world, *entity_bits)?;
                self.collider(world, entity).ok_or(TxError::MissingCollider3D(*entity_bits))?;
                validate_material(material.as_ref())?;
            }
            SceneOp::SetPhysicsCombine3D { entity_bits, .. } => {
                let entity = self.entity(world, *entity_bits)?;
                self.collider(world, entity).ok_or(TxError::MissingCollider3D(*entity_bits))?;
            }
            SceneOp::SetSceneLayer { entity_bits, layer } => {
                self.entity(world, *entity_bits)?;
                validate_layer(*layer)?;
            }
            SceneOp::SetCollisionMasks3D { updates } => {
                validate_masks(updates, |bits, _| {
                    let entity = self.entity(world, bits)?;
                    self.collider(world, entity).map(|_| ()).ok_or(TxError::MissingCollider3D(bits))
                })?;
            }
            SceneOp::SetPhysicsSettings3D(settings) => validate_settings(*settings)?,
            _ => unreachable!("expected a 3D physics edit"),
        }
        Ok(true)
    }
}

fn validate_material(material: Option<&(String, me_physics::PhysicsMaterial3D)>) -> Result<(), TxError> {
    if material.is_some_and(|(path, value)| !crate::physics_material_3d::is_material_path(path) || !value.is_valid()) {
        return Err(TxError::InvalidPhysics3DField("material"));
    }
    Ok(())
}

fn validate_layer(layer: u8) -> Result<(), TxError> {
    if layer < 32 { Ok(()) } else { Err(TxError::InvalidSceneLayer(layer)) }
}

/// Validate only changed values. Opening an old asset must not require fixing unrelated fields.
pub(crate) fn validate_prefab_physics(before: &crate::EntityRecord, after: &crate::EntityRecord) -> Result<(), TxError> {
    use me_physics::SerializedBodyBinding;
    if before.layer != after.layer { validate_layer(after.layer)?; }
    Physics3DAuthoring::from_record(before).validate_change(Physics3DAuthoring::from_record(after), after.stable_id)?;
    if after.physics_combine_3d.is_some() && after.collider_3d.is_none()
        && (before.collider_3d.is_some() || before.physics_combine_3d != after.physics_combine_3d)
    {
        return Err(TxError::MissingCollider3D(after.stable_id));
    }
    if let Some(material) = &after.collider_material_3d {
        if after.collider_3d.is_none() && (before.collider_3d.is_some() || before.collider_material_3d.is_none()) {
            return Err(TxError::MissingCollider3D(after.stable_id));
        }
        if before.collider_material_3d.as_ref().is_none_or(|old| old.path != material.path) && !crate::physics_material_3d::is_material_path(&material.path) {
            return Err(TxError::InvalidPhysics3DField("material"));
        }
    }
    for (old, path) in [(&before.collider_2d_material_path, &after.collider_2d_material_path), (&before.tilemap_collider_2d_material_path, &after.tilemap_collider_2d_material_path)] {
        if old != path { super::physics_material_2d::validate_path(path)?; }
    }
    let bindings = |r: &crate::EntityRecord| [
        r.fixed_joint_2d.as_ref().map(|joint| joint.connected_body),
        r.hinge_joint_2d.as_ref().map(|joint| joint.connected_body),
        r.distance_joint_2d.as_ref().map(|joint| joint.connected_body),
        r.spring_joint_2d.as_ref().map(|joint| joint.connected_body),
        r.prismatic_joint_2d.as_ref().map(|joint| joint.connected_body),
        r.fixed_joint_3d.map(|joint| joint.connected_body),
        r.hinge_joint_3d.map(|joint| joint.connected_body),
        r.distance_joint_3d.map(|joint| joint.connected_body),
        r.spring_joint_3d.map(|joint| joint.connected_body),
        r.prismatic_joint_3d.map(|joint| joint.connected_body),
        r.configurable_joint_3d.map(|joint| joint.connected_body),
    ];
    if bindings(before).into_iter().zip(bindings(after)).any(|(old, new)| old != new && new == Some(SerializedBodyBinding::Entity(after.stable_id))) {
        return Err(TxError::InvalidJointSelfConnection);
    }
    if let Some(joint) = &after.hinge_joint_2d {
        let old = before.hinge_joint_2d.as_ref();
        if old.is_none_or(|j| j.limits != joint.limits) && joint.limits.min_angle_deg > joint.limits.max_angle_deg
            || old.is_none_or(|j| j.motor != joint.motor) && joint.motor.max_torque < 0.0 {
            return Err(TxError::InvalidHingeJoint2D);
        }
    }
    // Accumulate in f64 so a finite, very large authored direction stays valid.
    let direction = |v: &[f32]| v.iter().all(|x| x.is_finite()) && v.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() >= 1.0e-12;
    let non_negative = |v: f32| v.is_finite() && v >= 0.0;
    if let Some(joint) = &after.distance_joint_2d {
        let old = before.distance_joint_2d.as_ref();
        if old.is_none_or(|j| j.distance.to_bits() != joint.distance.to_bits()) && !non_negative(joint.distance) {
            return Err(TxError::InvalidPhysics3DField("distance"));
        }
    }
    if let Some(joint) = &after.spring_joint_2d {
        let old = before.spring_joint_2d.as_ref();
        if old.is_none_or(|j| j.rest_length.to_bits() != joint.rest_length.to_bits()) && !non_negative(joint.rest_length) {
            return Err(TxError::InvalidPhysics3DField("spring rest length"));
        }
        if old.is_none_or(|j| j.stiffness.to_bits() != joint.stiffness.to_bits()) && !non_negative(joint.stiffness) {
            return Err(TxError::InvalidPhysics3DField("spring stiffness"));
        }
        if old.is_none_or(|j| j.damping.to_bits() != joint.damping.to_bits()) && !non_negative(joint.damping) {
            return Err(TxError::InvalidPhysics3DField("spring damping"));
        }
    }
    if let Some(joint) = &after.prismatic_joint_2d {
        let old = before.prismatic_joint_2d.as_ref();
        if old.is_none_or(|j| j.local_axis != joint.local_axis) && !direction(&joint.local_axis) {
            return Err(TxError::InvalidPhysics3DField("prismatic axis"));
        }
        if old.is_none_or(|j| j.limits != joint.limits) && joint.limits.min_distance > joint.limits.max_distance {
            return Err(TxError::InvalidPhysics3DField("prismatic limits"));
        }
        if old.is_none_or(|j| j.motor != joint.motor) && !non_negative(joint.motor.max_force) {
            return Err(TxError::InvalidPhysics3DField("prismatic motor force"));
        }
    }
    if let Some(joint) = after.fixed_joint_3d && before.fixed_joint_3d.is_none_or(|j| j.reference_rotation != joint.reference_rotation) && !direction(&joint.reference_rotation) {
        return Err(TxError::InvalidPhysics3DField("reference rotation"));
    }
    if let Some(joint) = after.hinge_joint_3d {
        let old = before.hinge_joint_3d;
        if old.is_none_or(|j| j.local_axis_a != joint.local_axis_a) && !direction(&joint.local_axis_a)
            || old.is_none_or(|j| j.local_axis_b != joint.local_axis_b) && !direction(&joint.local_axis_b) {
            return Err(TxError::InvalidPhysics3DField("hinge axis"));
        }
        if old.is_none_or(|j| j.limits != joint.limits) && joint.limits.min_angle_deg > joint.limits.max_angle_deg {
            return Err(TxError::InvalidPhysics3DField("hinge limits"));
        }
        if old.is_none_or(|j| j.motor != joint.motor) && joint.motor.max_torque < 0.0 {
            return Err(TxError::InvalidPhysics3DField("motor torque"));
        }
    }
    if let Some(joint) = after.distance_joint_3d {
        let old = before.distance_joint_3d;
        if old.is_none_or(|j| j.distance.to_bits() != joint.distance.to_bits()) && !non_negative(joint.distance) {
            return Err(TxError::InvalidPhysics3DField("distance"));
        }
    }
    if let Some(joint) = after.spring_joint_3d {
        let old = before.spring_joint_3d;
        if old.is_none_or(|j| j.rest_length.to_bits() != joint.rest_length.to_bits()) && !non_negative(joint.rest_length) {
            return Err(TxError::InvalidPhysics3DField("spring rest length"));
        }
        if old.is_none_or(|j| j.stiffness.to_bits() != joint.stiffness.to_bits()) && !non_negative(joint.stiffness) {
            return Err(TxError::InvalidPhysics3DField("spring stiffness"));
        }
        if old.is_none_or(|j| j.damping.to_bits() != joint.damping.to_bits()) && !non_negative(joint.damping) {
            return Err(TxError::InvalidPhysics3DField("spring damping"));
        }
    }
    if let Some(joint) = after.prismatic_joint_3d {
        let old = before.prismatic_joint_3d;
        if old.is_none_or(|j| j.local_axis_a != joint.local_axis_a) && !direction(&joint.local_axis_a)
            || old.is_none_or(|j| j.local_axis_b != joint.local_axis_b) && !direction(&joint.local_axis_b) {
            return Err(TxError::InvalidPhysics3DField("prismatic axis"));
        }
        if old.is_none_or(|j| j.limits != joint.limits) && joint.limits.min_distance > joint.limits.max_distance {
            return Err(TxError::InvalidPhysics3DField("prismatic limits"));
        }
        if old.is_none_or(|j| j.motor != joint.motor) && !non_negative(joint.motor.max_force) {
            return Err(TxError::InvalidPhysics3DField("prismatic motor force"));
        }
    }
    if let Some(joint) = &after.configurable_joint_3d
        && before.configurable_joint_3d.as_ref() != Some(joint)
    {
        super::joint_3d_transaction::validate_configurable_joint_3d_change(before.configurable_joint_3d.as_ref(), joint)?;
    }
    Ok(())
}

fn validate_masks(updates: &[(u64, u32)], mut visit: impl FnMut(u64, u32) -> Result<(), TxError>) -> Result<(), TxError> {
    let mut seen = HashSet::with_capacity(updates.len());
    for &(bits, mask) in updates {
        if !seen.insert(bits) { return Err(TxError::DuplicateCollisionMaskTarget(bits)); }
        visit(bits, mask)?;
    }
    Ok(())
}

fn validate_settings(settings: PhysicsSettings3D) -> Result<(), TxError> {
    if settings.gravity.into_iter().all(f32::is_finite) { Ok(()) } else { Err(TxError::InvalidPhysics3DField("gravity")) }
}

// Preserve untouched invalid authored values so that one repair does not require correcting unrelated fields.
fn validate_field<const N: usize>(field: &'static str, next: [f32; N], previous: [f32; N], min: f32, max: f32) -> Result<(), TxError> {
    if next.into_iter().zip(previous).all(|(value, before)| value.to_bits() == before.to_bits() || (value.is_finite() && value >= min && value <= max)) {
        Ok(())
    } else {
        Err(TxError::InvalidPhysics3DField(field))
    }
}

fn validate_body(next: Option<RigidBody3D>, previous: Option<RigidBody3D>) -> Result<(), TxError> {
    let Some(next) = next else { return Ok(()); };
    let previous = previous.unwrap_or_default();
    validate_field("gravity scale", [next.gravity_scale], [previous.gravity_scale], f32::MIN, f32::MAX)?;
    validate_field("linear damping", [next.linear_damping], [previous.linear_damping], 0.0, f32::MAX)?;
    validate_field("angular damping", [next.angular_damping], [previous.angular_damping], 0.0, f32::MAX)?;
    validate_field("linear velocity", next.linear_velocity, previous.linear_velocity, f32::MIN, f32::MAX)?;
    validate_field("angular velocity", next.angular_velocity, previous.angular_velocity, f32::MIN, f32::MAX)
}

fn validate_collider(next: Option<Collider3D>, previous: Option<Collider3D>) -> Result<(), TxError> {
    let Some(next) = next else { return Ok(()); };
    let previous = previous.unwrap_or_default();
    validate_field("offset", next.offset, previous.offset, f32::MIN, f32::MAX)?;
    validate_field("friction", [next.friction], [previous.friction], 0.0, f32::MAX)?;
    validate_field("restitution", [next.restitution], [previous.restitution], 0.0, 1.0)?;
    validate_field("density", [next.density], [previous.density], 1e-4, f32::MAX)?;
    match (next.shape, previous.shape) {
        (ColliderShape3D::Cuboid { half_extents }, previous) => {
            let before = match previous { ColliderShape3D::Cuboid { half_extents } => half_extents, _ => Vec3::splat(0.5) };
            validate_field("half extents", half_extents.to_array(), before.to_array(), 1e-4, f32::MAX)
        }
        (ColliderShape3D::Ball { radius }, previous) => {
            let before = match previous { ColliderShape3D::Ball { radius } => radius, _ => 0.5 };
            validate_field("radius", [radius], [before], 1e-4, f32::MAX)
        }
        (ColliderShape3D::CapsuleX { half_height, radius } | ColliderShape3D::CapsuleY { half_height, radius } | ColliderShape3D::CapsuleZ { half_height, radius }, previous) => {
            let (before_height, before_radius) = match previous {
                ColliderShape3D::CapsuleX { half_height, radius } | ColliderShape3D::CapsuleY { half_height, radius } | ColliderShape3D::CapsuleZ { half_height, radius } => (half_height, radius),
                _ => (0.5, 0.35),
            };
            validate_field("capsule half height", [half_height], [before_height], 0.0, f32::MAX)?;
            validate_field("radius", [radius], [before_radius], 1e-4, f32::MAX)
        }
    }
}

fn dynamic(body: Option<RigidBody3D>) -> bool {
    body.is_some_and(|body| body.kind == BodyKind::Dynamic)
}

fn validate_body_geometry(next: Option<RigidBody3D>, previous: Option<RigidBody3D>, geometry: Option<&ColliderGeometry3D>) -> Result<(), TxError> {
    if dynamic(next) && !dynamic(previous) && matches!(geometry, Some(ColliderGeometry3D::TriMesh { .. })) {
        return Err(TxError::InvalidPhysics3DField("triangle mesh requires a standalone, fixed, or kinematic collider"));
    }
    Ok(())
}

fn validate_geometry(geometry: Option<&ColliderGeometry3D>, body: Option<RigidBody3D>, collider: bool, bits: u64) -> Result<(), TxError> {
    let Some(geometry) = geometry else { return Ok(()); };
    if !collider { return Err(TxError::MissingCollider3D(bits)); }
    validate_body_geometry(body, None, Some(geometry))?;
    if !geometry.is_valid_authoring() { return Err(TxError::InvalidPhysics3DField("collider geometry")); }
    Ok(())
}

#[derive(Clone, Copy)]
struct Physics3DAuthoring<'a> {
    body: Option<RigidBody3D>,
    collider: Option<Collider3D>,
    geometry: Option<&'a ColliderGeometry3D>,
    character: Option<CharacterController3D>,
}

impl<'a> Physics3DAuthoring<'a> {
    fn live(world: &'a World, entity: Entity) -> Self {
        Self { body: world.get::<RigidBody3D>(entity).copied(), collider: world.get::<Collider3D>(entity).copied(),
            geometry: world.get::<ColliderGeometry3D>(entity), character: world.get::<CharacterController3D>(entity).copied() }
    }

    fn from_record(record: &'a crate::EntityRecord) -> Self {
        Self { body: record.rigid_body_3d, collider: record.collider_3d, geometry: record.collider_geometry_3d.as_ref(), character: record.character_controller_3d }
    }

    fn validate_change(self, next: Self, bits: u64) -> Result<(), TxError> {
        let body_changed = self.body != next.body;
        let collider_changed = self.collider != next.collider;
        let geometry_changed = match (self.geometry, next.geometry) {
            (Some(old), Some(new)) => !std::ptr::eq(old, new) && old != new,
            (old, new) => old.is_some() != new.is_some(),
        };
        if body_changed { validate_body(next.body, self.body)?; }
        if collider_changed { validate_collider(next.collider, self.collider)?; }
        if geometry_changed {
            validate_geometry(next.geometry, next.body, next.collider.is_some(), bits)?;
        } else if body_changed {
            validate_body_geometry(next.body, self.body, next.geometry)?;
        }
        if self.collider.is_some() && next.collider.is_none() && next.geometry.is_some() {
            return Err(TxError::InvalidPhysics3DField("remove collider geometry before removing its collider"));
        }
        if self.character != next.character { validate_character(next.character, self.character)?; }
        // An already dormant controller can be repaired or edited without losing its authored values.
        let activating = self.character.is_none_or(|controller| !controller.enabled);
        if next.character.is_some_and(|controller| controller.enabled)
            && (activating || body_changed || collider_changed || geometry_changed)
            && let Err(error) = next.validate_character_dependencies()
            && (activating || self.validate_character_dependencies().is_ok())
        {
            return Err(TxError::InvalidPhysics3DField(error));
        }
        Ok(())
    }

    fn validate_character_dependencies(self) -> Result<(), &'static str> {
        if !self.body.is_some_and(|body| body.enabled && body.kind == BodyKind::KinematicPosition) {
            return Err("enabled character controller requires an enabled kinematic-position rigid body");
        }
        let convex = self.collider.is_some_and(|collider| collider.enabled && !collider.is_sensor && self.geometry.map_or_else(
            || collider.shape.is_valid(), |geometry| matches!(geometry, ColliderGeometry3D::ConvexHull { .. }) && geometry.is_valid_authoring()));
        if !convex { return Err("enabled character controller requires an enabled solid convex collider"); }
        Ok(())
    }
}

pub(crate) fn character_controller_3d_availability(world: &World, entity: Entity) -> Result<(), &'static str> {
    Physics3DAuthoring::live(world, entity).validate_character_dependencies()
}

fn validate_character(next: Option<CharacterController3D>, previous: Option<CharacterController3D>) -> Result<(), TxError> {
    let Some(next) = next else { return Ok(()); };
    let previous = previous.unwrap_or_default();
    if next.up.map(f32::to_bits) != previous.up.map(f32::to_bits) && Vec3::from_array(next.up).try_normalize().is_none() {
        return Err(TxError::InvalidPhysics3DField("character up direction"));
    }
    validate_field("character skin width", [next.skin_width], [previous.skin_width], MIN_COLLIDER_SIZE_3D, f32::MAX)?;
    validate_field("character slope limit", [next.slope_limit_degrees], [previous.slope_limit_degrees], 0.0, 90.0)?;
    validate_field("character step height", [next.step_height], [previous.step_height], 0.0, f32::MAX)?;
    validate_field("character step minimum width", [next.step_min_width], [previous.step_min_width], MIN_COLLIDER_SIZE_3D, f32::MAX)?;
    validate_field("character ground snap", [next.snap_to_ground], [previous.snap_to_ground], 0.0, f32::MAX)
}

#[cfg(test)]
#[path = "physics_3d_authoring_tests.rs"]
mod authoring_tests;
