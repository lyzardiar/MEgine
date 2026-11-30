use super::{TxError, rebind_entity};
use crate::format::{EntityRecord, capture_entity_record, spawn_record};
use crate::{RuntimeCanvasCameraBinding, SiblingOrdinal, UiCanvas};
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(super) struct RemovedEntity {
    entity: Entity,
    record: EntityRecord,
    ordinal: Option<usize>,
    camera_binding: RuntimeCanvasCameraBinding,
    referencing_canvases: Vec<(Entity, u64)>,
    children: Vec<Entity>,
}

impl RemovedEntity {
    pub(super) fn remove(world: &mut World, entity: Entity) -> Result<Self, TxError> {
        let record = capture_entity_record(world, entity).ok_or(TxError::UnknownEntity(entity.to_bits()))?;
        let ordinal = world.get::<SiblingOrdinal>(entity).map(|order| order.0);
        let camera_binding = world.get::<UiCanvas>(entity).map_or(RuntimeCanvasCameraBinding::Unassigned, |canvas| canvas.camera_binding);
        let mut canvases = world.query::<(Entity, &mut UiCanvas)>();
        let referencing_canvases = canvases.iter_mut(world).filter_map(|(owner, mut canvas)| {
            let RuntimeCanvasCameraBinding::Entity { entity: target, stable_id } = canvas.camera_binding else { return None };
            if owner == entity || target != entity { return None; }
            canvas.camera_binding = RuntimeCanvasCameraBinding::Missing(stable_id);
            Some((owner, stable_id))
        }).collect();
        let children = world.query::<(Entity, &ParentEntity)>().iter(world)
            .filter_map(|(child, parent)| (parent.0 == entity).then_some(child)).collect();
        world.despawn(entity);
        Ok(Self { entity, record, ordinal, camera_binding, referencing_canvases, children })
    }

    pub(super) fn restore(self, world: &mut World) -> (Entity, Entity) {
        let restored = spawn_record(world, &self.record, self.record.sibling_index, self.ordinal, None);
        if let Some(parent) = self.record.parent_id {
            world.entity_mut(restored).insert(ParentEntity(Entity::from_bits(parent)));
        }
        if let Some(mut canvas) = world.get_mut::<UiCanvas>(restored) {
            let mut binding = self.camera_binding;
            if let RuntimeCanvasCameraBinding::Entity { entity, .. } = &mut binding
                && *entity == self.entity
            {
                *entity = restored;
            }
            canvas.camera_binding = binding;
        }
        for (owner, stable_id) in self.referencing_canvases {
            if let Some(mut canvas) = world.get_mut::<UiCanvas>(owner)
                && canvas.camera_binding == RuntimeCanvasCameraBinding::Missing(stable_id)
            {
                canvas.camera_binding = RuntimeCanvasCameraBinding::Entity { entity: restored, stable_id };
            }
        }
        for child in self.children {
            if let Ok(mut child) = world.get_entity_mut(child)
                && child.get::<ParentEntity>().is_none_or(|parent| parent.0 == self.entity)
            {
                child.insert(ParentEntity(restored));
            }
        }
        (self.entity, restored)
    }

    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        rebind_entity(entities, &mut self.entity);
        if let Some(parent) = &mut self.record.parent_id
            && let Some(new) = entities.get(parent)
        {
            *parent = new.to_bits();
        }
        if let RuntimeCanvasCameraBinding::Entity { entity, .. } = &mut self.camera_binding {
            rebind_entity(entities, entity);
        }
        for (owner, _) in &mut self.referencing_canvases {
            rebind_entity(entities, owner);
        }
        for child in &mut self.children {
            rebind_entity(entities, child);
        }
    }
}
