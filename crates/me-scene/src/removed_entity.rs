use super::{TxError, rebind_entity};
use super::script_transaction::{RemovedScriptReference, rebind_scripts};
use crate::format::{EntityRecord, capture_entity_record, spawn_record};
use crate::{AnimationPlayer2D, RuntimeAnimationTarget2D, RuntimeCanvasCameraBinding, SiblingOrdinal, UiCanvas};
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use me_script::model::ScriptComponents;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(super) struct RemovedEntity {
    entity: Entity,
    record: EntityRecord,
    ordinal: Option<usize>,
    camera_binding: RuntimeCanvasCameraBinding,
    referencing_canvases: Vec<(Entity, u64)>,
    animation: Option<AnimationPlayer2D>,
    animation_slots: Vec<(Entity, u32, u64)>,
    scripts: Option<ScriptComponents>,
    script_references: Vec<RemovedScriptReference>,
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
        let animation = world.get::<AnimationPlayer2D>(entity).cloned();
        let mut animation_slots = Vec::new();
        for (owner, mut player) in world.query::<(Entity, &mut AnimationPlayer2D)>().iter_mut(world) {
            if owner != entity {
                animation_slots.extend(player.mark_removed(entity).into_iter().map(|(slot, id)| (owner, slot, id)));
            }
        }
        let scripts = world.get::<ScriptComponents>(entity).cloned();
        let script_references = RemovedScriptReference::detach(world, entity);
        let children = world.query::<(Entity, &ParentEntity)>().iter(world)
            .filter_map(|(child, parent)| (parent.0 == entity).then_some(child)).collect();
        world.despawn(entity);
        Ok(Self { entity, record, ordinal, camera_binding, referencing_canvases, animation, animation_slots, scripts, script_references, children })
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
        if let Some(mut player) = self.animation {
            player.rebind_scene_entities(&HashMap::from([(self.entity.to_bits(), restored)]));
            world.entity_mut(restored).insert(player);
        }
        for (owner, slot, stable_id) in self.animation_slots {
            if let Some(mut player) = world.get_mut::<AnimationPlayer2D>(owner)
                && player.bindings().get(&slot) == Some(&RuntimeAnimationTarget2D::Missing(stable_id))
            {
                player.set_binding(slot, Some(RuntimeAnimationTarget2D::Entity { entity: restored, stable_id }));
            }
        }
        if let Some(scripts) = self.scripts { world.entity_mut(restored).insert(scripts); }
        for reference in self.script_references { reference.restore(world, restored); }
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
        if let Some(player) = &mut self.animation { player.rebind_scene_entities(entities); }
        for (owner, _, _) in &mut self.animation_slots { rebind_entity(entities, owner); }
        if let Some(scripts) = &mut self.scripts { rebind_scripts(scripts, entities); }
        for reference in &mut self.script_references { reference.rebind(entities); }
        for child in &mut self.children {
            rebind_entity(entities, child);
        }
    }
}
