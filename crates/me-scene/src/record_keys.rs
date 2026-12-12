use crate::{AnimationPlayer2D, CanvasBindingSlot, CanvasEntityBinding, RuntimeCanvasEntityBinding, ScrollRect, UiCanvas, UiDropdown, UiInputField, UiNavigation, UiScrollbar, UiSlider, UiToggle, UiDragSource, UiDropZone};
use bevy_ecs::prelude::*;
use crate::{TransientSceneEntity, UiVirtualList};
use me_ecs::LocalTransform;
pub(crate) use me_ecs::SceneRecordId;
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldValue};
use std::collections::{HashMap, HashSet};

pub(crate) fn record_id(world: &World, entity: Entity) -> u64 {
    world.get::<SceneRecordId>(entity).map_or(entity.to_bits(), |id| id.0)
}

/// Get the authored ID of a live entity after loading or capturing a scene document.
pub fn scene_record_id(world: &World, entity: Entity) -> Option<u64> {
    world.get::<SceneRecordId>(entity).map(|id| id.0)
}

/// Give a validated authoring target its document ID before storing a relative joint reference.
pub fn ensure_relative_joint_target_id(world: &mut World, entity: Entity) -> u64 {
    if scene_record_id(world, entity).is_none() { assign_document_ids(world); }
    record_id(world, entity)
}

/// Return both live document IDs and IDs held by unresolved entity references.
pub(crate) fn occupied_document_ids(world: &mut World) -> HashSet<u64> {
    let mut occupied: HashSet<_> = world.query_filtered::<&SceneRecordId, Without<TransientSceneEntity>>().iter(world).map(|id| id.0).collect();
    crate::format::camera_follow::reserve_missing_ids(world, &mut occupied);
    crate::format::virtual_camera::reserve_missing_ids(world, &mut occupied);
    crate::format::camera_stack::reserve_missing_ids(world, &mut occupied);
    crate::format::lod_group::reserve_missing_ids(world, &mut occupied);
    crate::format::composite_2d::reserve_missing_ids(world, &mut occupied);
    let missing_id = |binding: RuntimeCanvasEntityBinding, world: &World| match binding.status(world) {
        CanvasEntityBinding::Missing(id) => Some(id),
        _ => None,
    };
    occupied.extend(world.query_filtered::<&UiVirtualList, Without<TransientSceneEntity>>().iter(world).flat_map(|list| [list.scroll_rect, list.row_template]).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&ScrollRect, Without<TransientSceneEntity>>().iter(world).flat_map(|scroll| [scroll.viewport, scroll.content]).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiInputField, Without<TransientSceneEntity>>().iter(world).flat_map(|input| [input.text_entity, input.placeholder_entity]).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiCanvas, Without<TransientSceneEntity>>().iter(world).flat_map(|canvas| [canvas.first_selected, canvas.camera_binding]).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&AnimationPlayer2D, Without<TransientSceneEntity>>().iter(world).flat_map(|player| player.bindings().values()).filter_map(|binding| {
        binding.target(world).is_none().then(|| binding.stable_id())
    }));
    occupied.extend(world.query_filtered::<&crate::UiEventTrigger, Without<TransientSceneEntity>>().iter(world).flat_map(|trigger| {
        crate::CanvasTriggerKind::ALL.into_iter().flat_map(|kind| trigger.bindings(kind).iter().map(|row| row.target))
    }).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiNavigation, Without<TransientSceneEntity>>().iter(world).flat_map(|nav| nav.bindings()).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiSlider, Without<TransientSceneEntity>>().iter(world).flat_map(|slider| slider.bindings()).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiScrollbar, Without<TransientSceneEntity>>().iter(world).flat_map(|scrollbar| scrollbar.bindings()).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiToggle, Without<TransientSceneEntity>>().iter(world).flat_map(|toggle| toggle.bindings()).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiDropdown, Without<TransientSceneEntity>>().iter(world).flat_map(|dropdown| dropdown.bindings()).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiDragSource, Without<TransientSceneEntity>>().iter(world).flat_map(|source| {
        std::iter::once(source.preview_entity).chain(source.on_drag_event.target().copied())
    }).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&UiDropZone, Without<TransientSceneEntity>>().iter(world).flat_map(|zone| {
        std::iter::once(zone.target_graphic).chain(zone.on_drop_event.target().copied())
    }).filter_map(|binding| missing_id(binding, world)));
    occupied.extend(world.query_filtered::<&ScriptComponents, Without<TransientSceneEntity>>().iter(world).flat_map(|scripts| scripts.slots.iter().flat_map(|slot| &slot.fields))
        .filter_map(|field| match field.value {
            ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(id)) => Some(id),
            ScriptFieldValue::EntityRef(ScriptEntityRef::Bound { entity_bits, stable_id })
                if Entity::try_from_bits(entity_bits).is_none_or(|entity| world.get::<LocalTransform>(entity).is_none()) => Some(stable_id),
            _ => None,
        }));
    occupied.extend(world.query_filtered::<&me_vfx::ParticleSystem2D, Without<TransientSceneEntity>>().iter(world).flat_map(crate::particle_references::slots)
        .filter_map(|(_, slot)| slot.map(|slot| slot.target.record_id())));
    crate::joint_bindings::reserve_missing_ids(world, &mut occupied);
    crate::transaction::sprite_ik_transaction::reserve_missing_ids(world, &mut occupied);
    occupied
}

pub(crate) fn assign_document_ids(world: &mut World) -> HashMap<Entity, (u64, u64)> {
    assign_document_ids_reserving(world, std::iter::empty())
}

pub(crate) fn assign_document_ids_reserving(world: &mut World, reserved: impl Iterator<Item = u64>) -> HashMap<Entity, (u64, u64)> {
    let mut unassigned: Vec<_> = world.query_filtered::<Entity, (With<LocalTransform>, Without<SceneRecordId>, Without<TransientSceneEntity>)>().iter(world).collect();
    if unassigned.is_empty() { return HashMap::new(); }
    let mut occupied = occupied_document_ids(world);
    occupied.extend(reserved);
    unassigned.sort_unstable_by_key(|entity| entity.to_bits());
    let mut next = 1;
    let mut reassigned = HashMap::new();
    for entity in unassigned {
        let mut id = entity.to_bits();
        if !occupied.insert(id) {
            while !occupied.insert(next) { next += 1; }
            id = next;
            reassigned.insert(entity, id);
        }
        world.entity_mut(entity).insert(SceneRecordId(id));
    }
    if !reassigned.is_empty() {
        for mut scripts in world.query_filtered::<&mut ScriptComponents, Without<TransientSceneEntity>>().iter_mut(world) {
            let mut changed = false;
            for reference in scripts.bypass_change_detection().entity_refs_mut() {
                if let ScriptEntityRef::Bound { entity_bits, .. } = *reference
                    && let Some(entity) = Entity::try_from_bits(entity_bits) && let Some(&id) = reassigned.get(&entity)
                {
                    *reference = ScriptEntityRef::bind_stable(entity, id);
                    changed = true;
                }
            }
            if changed { scripts.set_changed(); }
        }
    }
    crate::joint_bindings::reassign_target_ids(world, &reassigned);
    crate::format::camera_follow::sync_document_ids(world);
    let stack_ids = reassigned.iter().map(|(&entity, &id)| (entity, (entity.to_bits(), id))).collect();
    crate::format::camera_stack::reassign_world(world, &stack_ids);
    crate::format::virtual_camera::reassign_world(world, &stack_ids);
    crate::format::lod_group::reassign_world(world, &stack_ids);
    crate::format::composite_2d::reassign_world(world, &stack_ids);
    for mut trigger in world.query_filtered::<&mut crate::UiEventTrigger, Without<TransientSceneEntity>>().iter_mut(world) {
        let mut changed = false;
        for kind in crate::CanvasTriggerKind::ALL {
            for row in trigger.bypass_change_detection().bindings_mut(kind) {
                if let Some(entity) = row.target.target() && let Some(&stable_id) = reassigned.get(&entity) {
                    row.target = RuntimeCanvasEntityBinding::Entity { entity, stable_id };
                    changed = true;
                }
            }
        }
        if changed { trigger.set_changed(); }
    }
    for (entity, id) in reassigned {
        for slot in CanvasBindingSlot::ALL {
            for (owner, _) in slot.matching(world, entity) {
                slot.set(world, owner, RuntimeCanvasEntityBinding::Entity { entity, stable_id: id });
            }
            if slot.binding(world, entity).and_then(RuntimeCanvasEntityBinding::target) == Some(entity) {
                slot.set(world, entity, RuntimeCanvasEntityBinding::Entity { entity, stable_id: id });
            }
        }
    }
    stack_ids
}

/// Reapply authored identity after a replay allocated new ECS handles.
pub(crate) fn restore_spawned_document_ids(world: &mut World, entities: &[Entity], ids: &[Option<SceneRecordId>]) {
    if !ids.iter().any(Option::is_some) { return; }
    let mut occupied: HashSet<_> = world.query_filtered::<&SceneRecordId, Without<TransientSceneEntity>>().iter(world).map(|id| id.0).collect();
    let mut restored = HashMap::new();
    let mut particle_ids = HashMap::new();
    let mut stack_ids = HashMap::new();
    for (&entity, id) in entities.iter().zip(ids) {
        if let Some(id) = id && let Ok(mut live) = world.get_entity_mut(entity) && occupied.insert(id.0) {
            if let Some(current) = live.get::<SceneRecordId>() { particle_ids.insert(current.0, id.0); }
            let previous = live.get::<SceneRecordId>().map_or(entity.to_bits(), |id| id.0);
            live.insert(*id);
            restored.insert(entity, id.0);
            stack_ids.insert(entity, (previous, id.0));
        }
    }
    crate::particle_references::remap_live(world, entities.iter().copied(), &particle_ids);
    crate::joint_bindings::reassign_target_ids(world, &restored);
    crate::format::camera_follow::sync_document_ids(world);
    crate::format::camera_stack::reassign_world(world, &stack_ids);
    crate::format::virtual_camera::reassign_world(world, &stack_ids);
    crate::format::lod_group::reassign_world(world, &stack_ids);
    crate::format::composite_2d::reassign_world(world, &stack_ids);
    for (&entity, &stable_id) in &restored {
        for slot in [CanvasBindingSlot::VirtualListScrollRect, CanvasBindingSlot::VirtualListRowTemplate] {
            for (owner, _) in slot.matching(world, entity) {
                slot.set(world, owner, RuntimeCanvasEntityBinding::Entity { entity, stable_id });
            }
            if slot.binding(world, entity).and_then(RuntimeCanvasEntityBinding::target) == Some(entity) {
                slot.set(world, entity, RuntimeCanvasEntityBinding::Entity { entity, stable_id });
            }
        }
    }
    if !restored.is_empty() {
        for mut scrollbar in world.query::<&mut UiScrollbar>().iter_mut(world) {
            let updated = scrollbar.map_bindings(|binding| {
                if let Some(entity) = binding.target() && let Some(&stable_id) = restored.get(&entity) {
                    RuntimeCanvasEntityBinding::Entity { entity, stable_id }
                } else {
                    binding
                }
            });
            if scrollbar.bindings() != updated.bindings() { *scrollbar = updated; }
        }
    }
}
