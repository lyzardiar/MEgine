//! Author commands validate the draft without running the camera simulation.

use super::{CanvasSpawn, CanvasSpawnParent, InverseOp, SceneOp, TransactionBatch, TxError, tilemap_transaction::entity_from_bits};
use crate::record_keys::record_id;
use bevy_ecs::prelude::*;
use me_base::camera_polygon_2d::ConvexPolygon2D;
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_render::{Camera3D, CameraClearFlags, CameraFollow2D, CameraFollowBoundsShape, CameraProjection, RuntimeEntityBinding};
use std::collections::{HashMap, HashSet};

impl TransactionBatch {
    /// Create the approved Follow Camera 2D preset in one undo step.
    pub fn create_camera_follow_2d(parent: Option<Entity>, position: [f32; 2], sibling_index: u32) -> Self {
        Self { label: "Create Orthographic Follow Camera 2D".into(), ops: vec![SceneOp::SpawnCameraFollow2D { parent, position, sibling_index }] }
    }
}

/// Follow the proposed parent's chain, including inactive objects.
pub fn is_camera_follow_target_allowed(world: &World, camera: Entity, target: Entity) -> bool {
    world.get::<LocalTransform>(target).is_some()
        && valid_target_chain(camera, target, |entity| world.get::<ParentEntity>(entity).map(|parent| parent.0))
}

fn valid_target_chain(camera: Entity, target: Entity, parent_of: impl Fn(Entity) -> Option<Entity>) -> bool {
    let mut current = Some(target);
    for _ in 0..=128 {
        let Some(entity) = current else { return true; };
        if entity == camera { return false; }
        current = parent_of(entity);
    }
    current.is_none()
}

pub(super) fn is_camera_op(op: &SceneOp) -> bool {
    matches!(op, SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. } | SceneOp::RemoveCameraFollow2D { .. }
        | SceneOp::SwitchCameraFollow2DToOrthographic { .. } | SceneOp::SpawnCameraFollow2D { .. } | SceneOp::RemoveCamera3D { .. })
}

pub(super) fn needs_document_ids(ops: &[SceneOp], world: &World, spawned: &[Entity]) -> bool {
    ops.iter().any(|op| matches!(op, SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. }))
        || spawned.iter().any(|&entity| world.get::<CameraFollow2D>(entity).is_some())
}

pub(super) fn preflight(world: &World, ops: &[SceneOp]) -> Result<(), TxError> {
    if ops.iter().any(is_camera_op) {
        let mut preview = CameraFollowDryRun::default();
        for op in ops { preview.step(world, op)?; }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct CameraFollowDryRun {
    removed: HashSet<Entity>,
    parents: HashMap<Entity, Option<Entity>>,
    follows: HashMap<Entity, bool>,
    removed_cameras: HashSet<Entity>,
}

impl CameraFollowDryRun {
    pub(super) fn step(&mut self, world: &World, op: &SceneOp) -> Result<(), TxError> {
        let bits = match op {
            SceneOp::SpawnCameraFollow2D { parent, position, .. } => {
                if let Some(parent) = parent { self.live_target(world, *parent)?; }
                if !position.iter().all(|value| value.is_finite()) { return Err(TxError::InvalidCameraFollowPosition); }
                return Ok(());
            }
            SceneOp::Despawn { entity_bits } => {
                if let Some(entity) = Entity::try_from_bits(*entity_bits) { self.removed.insert(entity); }
                return Ok(());
            }
            SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } => {
                if let Some(entity) = Entity::try_from_bits(*entity_bits) { self.parents.insert(entity, parent_bits.and_then(Entity::try_from_bits)); }
                return Ok(());
            }
            SceneOp::AddCameraFollow2D { entity_bits, .. } | SceneOp::UpdateCameraFollow2D { entity_bits, .. }
            | SceneOp::RemoveCameraFollow2D { entity_bits } | SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits }
            | SceneOp::RemoveCamera3D { entity_bits } => *entity_bits,
            _ => return Ok(()),
        };
        let entity = self.live_entity(world, bits)?;
        let has_follow = self.follows.get(&entity).copied().unwrap_or_else(|| world.get::<CameraFollow2D>(entity).is_some());
        let has_camera = !self.removed_cameras.contains(&entity) && world.get::<Camera3D>(entity).is_some();
        let virtual_host = world.get::<me_render::VirtualCamera2D>(entity).is_some();
        if !has_camera && !(virtual_host && matches!(op, SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. }))
            && !matches!(op, SceneOp::RemoveCameraFollow2D { .. }) { return Err(TxError::CameraFollowRequiresCamera(bits)); }
        match op {
            SceneOp::AddCameraFollow2D { .. } if has_follow => Err(TxError::DuplicateCameraFollow(bits)),
            SceneOp::UpdateCameraFollow2D { .. } | SceneOp::RemoveCameraFollow2D { .. }
            | SceneOp::SwitchCameraFollow2DToOrthographic { .. } if !has_follow => Err(TxError::MissingCameraFollow(bits)),
            SceneOp::AddCameraFollow2D { follow, .. } | SceneOp::UpdateCameraFollow2D { follow, .. } => {
                let before = world.get::<CameraFollow2D>(entity);
                validate_values(follow, before)?;
                validate_polygon(follow, before)?;
                if let RuntimeEntityBinding::Entity { entity: target, .. } = follow.target {
                    self.live_target(world, target)?;
                    if !valid_target_chain(entity, target, |child| {
                        self.parents.get(&child).copied().unwrap_or_else(|| world.get::<ParentEntity>(child).map(|parent| parent.0))
                    }) {
                        return Err(TxError::InvalidCameraFollowTarget(bits));
                    }
                }
                self.follows.insert(entity, true);
                Ok(())
            }
            SceneOp::RemoveCameraFollow2D { .. } => {
                self.follows.insert(entity, false);
                Ok(())
            }
            SceneOp::RemoveCamera3D { .. } if has_follow && !virtual_host => Err(TxError::CameraFollowBlocksCameraRemoval),
            SceneOp::RemoveCamera3D { .. } => {
                self.removed_cameras.insert(entity);
                Ok(())
            }
            SceneOp::SwitchCameraFollow2DToOrthographic { .. } => Ok(()),
            _ => unreachable!("camera command"),
        }
    }

    fn live_entity(&self, world: &World, bits: u64) -> Result<Entity, TxError> {
        let entity = entity_from_bits(bits)?;
        if self.removed.contains(&entity) || world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(bits)); }
        Ok(entity)
    }

    fn live_target(&self, world: &World, entity: Entity) -> Result<(), TxError> {
        self.live_entity(world, entity.to_bits())?;
        if world.get::<LocalTransform>(entity).is_none() && self.follows.get(&entity) != Some(&true) {
            return Err(TxError::UnknownEntity(entity.to_bits()));
        }
        Ok(())
    }
}

fn validate_values(follow: &CameraFollow2D, before: Option<&CameraFollow2D>) -> Result<(), TxError> {
    let nonnegative = follow.dead_zone.into_iter().chain(follow.damping).chain([follow.teleport_distance]);
    if !nonnegative.into_iter().all(|value| value.is_finite() && value >= 0.0)
        || !follow.offset.into_iter().all(f32::is_finite)
        || [follow.bounds_min, follow.bounds_max].into_iter().enumerate().any(|(i, endpoint)| {
            let old = before.map(|before| [before.bounds_min, before.bounds_max][i].map(f32::to_bits));
            !endpoint.into_iter().all(f32::is_finite) && old != Some(endpoint.map(f32::to_bits))
        })
    {
        return Err(TxError::InvalidCameraFollowValues);
    }
    Ok(())
}

fn validate_polygon(follow: &CameraFollow2D, before: Option<&CameraFollow2D>) -> Result<(), TxError> {
    let vertices = &follow.bounds_vertices;
    let vertices_changed = before.map_or(!vertices.is_empty(), |old| {
        old.bounds_vertices.len() != vertices.len() || old.bounds_vertices.iter().zip(vertices)
            .any(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits))
    });
    let selecting_polygon = follow.bounds_shape == CameraFollowBoundsShape::ConvexPolygon
        && before.is_none_or(|old| old.bounds_shape != follow.bounds_shape || follow.bounds_enabled && !old.bounds_enabled);
    if vertices_changed && (!vertices.is_empty() || follow.bounds_shape == CameraFollowBoundsShape::ConvexPolygon) || selecting_polygon {
        ConvexPolygon2D::new(vertices).map_err(TxError::InvalidCameraFollowPolygon)?;
    }
    Ok(())
}

pub(super) fn apply(world: &mut World, op: &SceneOp, spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    CameraFollowDryRun::default().step(world, op)?;
    match op {
        SceneOp::SpawnCameraFollow2D { parent, position: [x, y], sibling_index } => {
            let record = CanvasSpawn {
                name: "Follow Camera 2D".into(), parent: parent.map(CanvasSpawnParent::Existing), sibling_index: *sibling_index,
                local: LocalTransform { translation: [*x, *y, 10.0], ..LocalTransform::IDENTITY }, ..Default::default()
            };
            let entity = record.spawn(world, &[]);
            let camera = Camera3D {
                projection: CameraProjection::Orthographic, orthographic_size: 5.0, clear_flags: CameraClearFlags::SolidColor,
                clear_color: [0.08, 0.10, 0.15, 1.0], near: 0.1, far: 100.0, active: true, ..Default::default()
            };
            world.entity_mut(entity).insert((camera, CameraFollow2D::default()));
            spawned.push(entity);
            Ok(InverseOp::DespawnSpawned(entity))
        }
        SceneOp::AddCameraFollow2D { entity_bits, follow } | SceneOp::UpdateCameraFollow2D { entity_bits, follow } => {
            let entity = entity_from_bits(*entity_bits)?;
            let follow = follow.clone().map_target(|target| match target {
                RuntimeEntityBinding::Entity { entity, .. } => RuntimeEntityBinding::Entity { entity, stable_id: record_id(world, entity) },
                other => other,
            });
            let mut owner = world.entity_mut(entity);
            let before = CameraFollowBefore { follow: owner.get::<CameraFollow2D>().cloned(), remove_local: !owner.contains::<LocalTransform>(), remove_world: !owner.contains::<WorldTransform>() };
            owner.insert(follow);
            Ok(InverseOp::RestoreCameraFollow(entity, before))
        }
        SceneOp::RemoveCameraFollow2D { entity_bits } => {
            let entity = entity_from_bits(*entity_bits)?;
            let follow = world.entity_mut(entity).take::<CameraFollow2D>();
            Ok(InverseOp::RestoreCameraFollow(entity, CameraFollowBefore { follow, remove_local: false, remove_world: false }))
        }
        SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits } => {
            let entity = entity_from_bits(*entity_bits)?;
            let mut camera = world.get_mut::<Camera3D>(entity).expect("validated camera");
            if camera.projection == CameraProjection::Orthographic { return Ok(InverseOp::Noop); }
            let before = *camera;
            camera.projection = CameraProjection::Orthographic;
            if !camera.orthographic_size.is_finite() || camera.orthographic_size <= 0.0 { camera.orthographic_size = 5.0; }
            Ok(InverseOp::RestoreCamera3D(entity, before))
        }
        SceneOp::RemoveCamera3D { entity_bits } => {
            let entity = entity_from_bits(*entity_bits)?;
            let before = world.entity_mut(entity).take::<Camera3D>().expect("validated camera");
            Ok(InverseOp::RestoreCamera3D(entity, before))
        }
        _ => unreachable!("camera command"),
    }
}

#[derive(Clone, Debug)]
pub(super) struct CameraFollowBefore {
    pub follow: Option<CameraFollow2D>,
    remove_local: bool,
    remove_world: bool,
}

impl CameraFollowBefore {
    pub(super) fn restore(self, world: &mut World, entity: Entity) {
        if let Ok(mut owner) = world.get_entity_mut(entity) {
            if let Some(follow) = self.follow { owner.insert(follow); } else { owner.remove::<CameraFollow2D>(); }
            if self.remove_world { owner.remove::<WorldTransform>(); }
            if self.remove_local { owner.remove::<LocalTransform>(); }
        }
    }
}
pub(super) fn set_active(world: &mut World, bits: u64, active: bool) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let mut camera = world.get_mut::<Camera3D>(entity).ok_or(TxError::CameraFollowRequiresCamera(bits))?;
    if camera.active == active { return Ok(InverseOp::Noop); }
    let before = *camera;
    camera.active = active;
    Ok(InverseOp::RestoreCamera3D(entity, before))
}
