//! Author edits for the entire ordered stack, including historic invalid rows.

use super::{InverseOp, SceneOp, TransactionBatch, TxError, tilemap_transaction::entity_from_bits};
use crate::{SceneActive, format::camera_stack, record_keys::record_id};
use bevy_ecs::prelude::*;
use me_base::Affine3A;
use me_ecs::{LocalTransform, ParentEntity};
use me_render::{Camera3D, CameraProjection, CameraStack2D, RuntimeEntityBinding};
use std::collections::{HashMap, HashSet};

impl TransactionBatch {
    pub fn set_camera_stack_2d(base: Entity, stack: Option<CameraStack2D>) -> Self {
        let label = if stack.is_some() { "Edit Camera Stack 2D" } else { "Remove Camera Stack 2D" };
        Self { label: label.into(), ops: vec![SceneOp::SetCameraStack2D { entity_bits: base.to_bits(), stack }] }
    }
}

/// Produce a stable picker binding; the transaction also checks duplicates and current eligibility.
pub fn camera_stack_overlay_binding(world: &World, base: Entity, target: Entity) -> Option<RuntimeEntityBinding> {
    let preview = CameraStackDryRun::default();
    (world.get::<LocalTransform>(base).is_some() && preview.overlay_allowed(world, base, target))
        .then(|| RuntimeEntityBinding::Entity { entity: target, stable_id: record_id(world, target) })
}

pub(super) fn prepare_ids(world: &mut World, ops: &mut [SceneOp], inverses: &mut [InverseOp], spawned: &[Entity]) {
    if !ops.iter().any(|op| matches!(op, SceneOp::SetCameraStack2D { .. })) && !spawned.iter().any(|&e| world.get::<CameraStack2D>(e).is_some()) { return; }
    let ids = crate::record_keys::assign_document_ids(world);
    if ids.is_empty() { return; }
    for op in ops {
        if let SceneOp::SetCameraStack2D { stack: Some(stack), .. } = op { camera_stack::reassign(stack, &ids); }
    }
    for inverse in inverses {
        if let InverseOp::RestoreCameraStack(_, Some(stack)) = inverse { camera_stack::reassign(stack, &ids); }
    }
}

#[derive(Default)]
pub(super) struct CameraStackDryRun {
    stacks: HashMap<Entity, Option<CameraStack2D>>,
    removed: HashSet<Entity>,
    projections: HashMap<Entity, Option<CameraProjection>>,
    parents: HashMap<Entity, Option<Entity>>,
}

impl CameraStackDryRun {
    pub(super) fn step(&mut self, world: &World, op: &SceneOp) -> Result<bool, TxError> {
        match op {
            SceneOp::Despawn { entity_bits } => { self.removed.insert(entity_from_bits(*entity_bits)?); }
            SceneOp::RemoveCamera3D { entity_bits } => { self.projections.insert(entity_from_bits(*entity_bits)?, None); }
            SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits } => {
                self.projections.insert(entity_from_bits(*entity_bits)?, Some(CameraProjection::Orthographic));
            }
            SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } => {
                self.parents.insert(entity_from_bits(*entity_bits)?, parent_bits.map(entity_from_bits).transpose()?);
            }
            SceneOp::SetCameraStack2D { entity_bits, stack } => {
                let base = entity_from_bits(*entity_bits)?;
                let before = self.validate(world, base, stack.as_ref())?;
                let changed = before != stack.as_ref();
                self.stacks.insert(base, stack.clone());
                return Ok(changed);
            }
            _ => {}
        }
        Ok(false)
    }

    fn stack<'a>(&'a self, world: &'a World, entity: Entity) -> Option<&'a CameraStack2D> {
        self.stacks.get(&entity).map_or_else(|| world.get(entity), Option::as_ref)
    }

    fn orthographic(&self, world: &World, entity: Entity) -> Option<Camera3D> {
        let camera = *world.get::<Camera3D>(entity)?;
        let projection = self.projections.get(&entity).copied().unwrap_or(Some(camera.projection));
        (projection == Some(CameraProjection::Orthographic)).then_some(camera)
    }

    fn overlay_allowed(&self, world: &World, base: Entity, target: Entity) -> bool {
        if base == target || self.stack(world, target).is_some() { return false; }
        let Some(camera) = self.orthographic(world, target) else { return false; };
        let depth = camera.far - camera.near;
        if !camera.active || camera.pixel_perfect_2d.is_some() || !camera.orthographic_size.is_finite() || camera.orthographic_size <= 0.0
            || !camera.orthographic_size.recip().is_finite() || !depth.is_finite() || depth <= 0.0 || !depth.recip().is_finite()
        {
            return false;
        }
        let mut entity = target;
        let mut pose = Affine3A::IDENTITY;
        let mut visited = HashSet::new();
        loop {
            if self.removed.contains(&entity) || !visited.insert(entity) || world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
            let Some(local) = world.get::<LocalTransform>(entity) else { return false; };
            pose = local.to_affine() * pose;
            let parent = self.parents.get(&entity).copied().unwrap_or_else(|| world.get::<ParentEntity>(entity).map(|link| link.0));
            let Some(parent) = parent else {
                let det = pose.matrix3.determinant();
                return pose.is_finite() && det.is_finite() && det != 0.0 && pose.inverse().is_finite();
            };
            entity = parent;
        }
    }

    fn validate<'a>(&'a self, world: &'a World, base: Entity, next: Option<&CameraStack2D>) -> Result<Option<&'a CameraStack2D>, TxError> {
        if self.removed.contains(&base) || world.get::<LocalTransform>(base).is_none() { return Err(TxError::UnknownEntity(base.to_bits())); }
        let before = self.stack(world, base);
        let Some(next) = next else { return Ok(before); };
        if before.is_none() && self.orthographic(world, base).is_none() { return Err(TxError::CameraStackRequiresOrthographic(base.to_bits())); }
        let mut unchanged: Vec<_> = before.iter().flat_map(|stack| &stack.overlays).map(|row| row.camera).collect();
        for (index, row) in next.overlays.iter().enumerate() {
            // Edits to order and masks can retain invalid rows already in the author data.
            if let Some(prior) = unchanged.iter().position(|&camera| camera == row.camera) {
                unchanged.swap_remove(prior);
                continue;
            }
            let allowed = match row.camera {
                RuntimeEntityBinding::Entity { entity, stable_id } => camera_stack::live_target(world, entity, stable_id)
                    && self.overlay_allowed(world, base, entity)
                    && !next.overlays.iter().enumerate().any(|(other, item)| other != index
                        && matches!(item.camera, RuntimeEntityBinding::Entity { entity: target, .. } if target == entity)),
                _ => false,
            };
            if !allowed { return Err(TxError::InvalidCameraStackOverlay { owner: base.to_bits(), index }); }
        }
        Ok(before)
    }
}

pub(super) fn apply(world: &mut World, entity_bits: u64, stack: Option<&CameraStack2D>) -> Result<InverseOp, TxError> {
    let base = entity_from_bits(entity_bits)?;
    let before = CameraStackDryRun::default().validate(world, base, stack)?.cloned();
    if before.as_ref() == stack { return Ok(InverseOp::Noop); }
    restore(world, base, stack.cloned());
    Ok(InverseOp::RestoreCameraStack(base, before))
}

pub(super) fn restore(world: &mut World, base: Entity, stack: Option<CameraStack2D>) {
    if let Ok(mut owner) = world.get_entity_mut(base) {
        if let Some(stack) = stack { owner.insert(stack); } else { owner.remove::<CameraStack2D>(); }
    }
}
