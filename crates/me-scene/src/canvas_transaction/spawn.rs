//! Compound Canvas spawning, control bindings, and 2D physics settings edits.

use super::{
    CanvasBindingError, CanvasBindingSlot, CanvasComponentEdit, HashMap, InverseOp, LocalTransform,
    ParentEntity, PhysicsSettings2D, RuntimeCanvasEntityBinding, SceneLayer, SceneName,
    SiblingIndex, TxError, WorldTransform, rebind_entity, set_physics_settings_2d,
};
use bevy_ecs::prelude::*;

/// An existing handle or a zero-based index into entities created earlier in this transaction.
#[derive(Clone, Copy, Debug)]
pub enum CanvasEntityTarget {
    Existing(Entity),
    Spawned(usize),
}

impl CanvasEntityTarget {
    pub(in crate::transaction) fn validate(self, world: &World, spawned_count: usize) -> Result<(), TxError> {
        match self {
            Self::Existing(entity) if world.get_entity(entity).is_err() => Err(TxError::UnknownEntity(entity.to_bits())),
            Self::Spawned(index) if index >= spawned_count => Err(TxError::UnknownSpawnIndex(index)),
            _ => Ok(()),
        }
    }

    pub(in crate::transaction) fn resolve(self, world: &World, spawned: &[Entity]) -> Result<Entity, TxError> {
        self.validate(world, spawned.len())?;
        let entity = match self { Self::Existing(entity) => entity, Self::Spawned(index) => spawned[index] };
        world.get_entity(entity).map(|_| entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))
    }

    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Self::Existing(entity) = self { rebind_entity(entities, entity); }
    }
}

pub(in crate::transaction) fn apply_control_binding(world: &mut World, owner: CanvasEntityTarget, slot: CanvasBindingSlot, target: Option<CanvasEntityTarget>, spawned: &[Entity]) -> Result<InverseOp, TxError> {
    let owner = owner.resolve(world, spawned)?;
    let previous = slot.binding(world, owner).ok_or(TxError::InvalidCanvasBinding(slot, CanvasBindingError::ComponentMissing))?;
    let binding = if let Some(target) = target {
        let target = target.resolve(world, spawned)?;
        slot.validate_target(world, owner, target).map_err(|err| TxError::InvalidCanvasBinding(slot, err))?;
        RuntimeCanvasEntityBinding::bind_in_world(world, target)
    } else {
        RuntimeCanvasEntityBinding::Unassigned
    };
    if matches!(slot, CanvasBindingSlot::VirtualListScrollRect | CanvasBindingSlot::VirtualListRowTemplate) && previous == binding {
        return Ok(InverseOp::Noop);
    }
    slot.set(world, owner, binding);
    Ok(InverseOp::RestoreControlBinding(owner, slot, previous))
}

#[derive(Clone, Copy, Debug)]
pub enum CanvasSpawnParent {
    Existing(Entity),
    Earlier(usize),
}

#[derive(Clone, Debug, Default)]
pub struct CanvasSpawn {
    pub name: String,
    pub parent: Option<CanvasSpawnParent>,
    pub local: LocalTransform,
    pub layer: u8,
    pub sibling_index: u32,
    pub components: Vec<CanvasComponentEdit>,
}

pub(in crate::transaction) fn validate_canvas_spawn(world: &World, records: &[CanvasSpawn]) -> Result<(), TxError> {
    for (index, record) in records.iter().enumerate() {
        for component in &record.components { component.validate_author_value(None, None)?; }
        if record.components.iter().any(|edit| matches!(edit, CanvasComponentEdit::RawImage(Some(_))))
            && record.components.iter().any(|edit| matches!(edit, CanvasComponentEdit::Image(Some(_)))) {
            return Err(TxError::InvalidRawImage("a graphic component already exists"));
        }
        match record.parent {
            Some(CanvasSpawnParent::Earlier(parent)) if parent >= index => return Err(TxError::InvalidSpawnParent),
            Some(CanvasSpawnParent::Existing(parent)) if world.get_entity(parent).is_err() => return Err(TxError::UnknownEntity(parent.to_bits())),
            _ => {}
        }
    }
    Ok(())
}

pub(in crate::transaction) fn spawn_records(world: &mut World, records: &[CanvasSpawn], spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    validate_canvas_spawn(world, records)?;
    let created: Vec<_> = records.iter().map(|record| record.allocate(world)).collect();
    for (record, &entity) in records.iter().zip(&created) { record.populate(world, entity, &created); }
    spawned.extend(&created);
    Ok(InverseOp::DespawnCanvas(created))
}

impl CanvasSpawn {
    pub(crate) fn spawn(&self, world: &mut World, earlier: &[Entity]) -> Entity {
        let entity = self.allocate(world);
        self.populate(world, entity, earlier);
        entity
    }

    pub(in crate::transaction) fn allocate(&self, world: &mut World) -> Entity {
        world.spawn((SceneName(self.name.clone()), self.local, WorldTransform::IDENTITY, SceneLayer(self.layer), SiblingIndex(self.sibling_index))).id()
    }

    pub(in crate::transaction) fn populate(&self, world: &mut World, entity: Entity, created: &[Entity]) {
        if let Some(parent) = self.parent {
            let parent = match parent { CanvasSpawnParent::Existing(entity) => entity, CanvasSpawnParent::Earlier(index) => created[index] };
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        for component in &self.components {
            component.resolve_joint(world).canonical_author_value().exchange(world.entity_mut(entity));
        }
    }
}

pub(in crate::transaction) fn validate_physics_settings_2d(settings: PhysicsSettings2D) -> Result<(), TxError> {
    if settings.gravity.into_iter().all(f32::is_finite) { Ok(()) } else { Err(TxError::InvalidPhysicsGravity) }
}

pub(in crate::transaction) fn apply_physics_settings_2d(world: &mut World, settings: PhysicsSettings2D) -> Result<InverseOp, TxError> {
    validate_physics_settings_2d(settings)?;
    let previous = world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default();
    set_physics_settings_2d(world, settings);
    Ok(InverseOp::RestorePhysicsSettings2D(previous))
}
