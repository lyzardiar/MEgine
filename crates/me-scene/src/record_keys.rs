use crate::{AnimationPlayer2D, CanvasBindingSlot, CanvasEntityBinding, RuntimeCanvasEntityBinding, ScrollRect, UiCanvas, UiDropdown, UiInputField, UiNavigation, UiProgressBar, UiScrollbar, UiSlider, UiToggle, UiDragSource, UiDropZone};
use bevy_ecs::prelude::*;
use crate::{TransientSceneEntity, UiVirtualList};
use me_ecs::LocalTransform;
pub(crate) use me_ecs::SceneRecordId;
use me_script::model::{ScriptComponents, ScriptEntityRef};
use std::collections::{HashMap, HashSet};

pub fn record_id(world: &World, entity: Entity) -> u64 {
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

fn any_with_component<T: Component>(world: &World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

fn any_joint(world: &World) -> bool {
    any_with_component::<me_physics::RelativeJoint2D>(world)
        || any_with_component::<me_physics::FixedJoint2D>(world)
        || any_with_component::<me_physics::HingeJoint2D>(world)
        || any_with_component::<me_physics::DistanceJoint2D>(world)
        || any_with_component::<me_physics::SpringJoint2D>(world)
        || any_with_component::<me_physics::PrismaticJoint2D>(world)
        || any_with_component::<me_physics::FixedJoint3D>(world)
        || any_with_component::<me_physics::HingeJoint3D>(world)
        || any_with_component::<me_physics::DistanceJoint3D>(world)
        || any_with_component::<me_physics::SpringJoint3D>(world)
        || any_with_component::<me_physics::PrismaticJoint3D>(world)
        || any_with_component::<me_physics::ConfigurableJoint3D>(world)
}

/// Return both live document IDs and IDs held by unresolved entity references.
pub fn occupied_document_ids(world: &mut World) -> HashSet<u64> {
    let mut occupied = if any_with_component::<SceneRecordId>(world) {
        world.query_filtered::<&SceneRecordId, Without<TransientSceneEntity>>().iter(world).map(|id| id.0).collect()
    } else {
        HashSet::new()
    };
    if any_with_component::<me_render::CameraFollow2D>(world) { crate::format::camera_follow::reserve_missing_ids(world, &mut occupied); }
    if any_with_component::<me_render::VirtualCameraRig2D>(world) { crate::format::virtual_camera::reserve_missing_ids(world, &mut occupied); }
    if any_with_component::<me_render::CameraStack2D>(world) { crate::format::camera_stack::reserve_missing_ids(world, &mut occupied); }
    if any_with_component::<me_render::LodGroup>(world) { crate::format::lod_group::reserve_missing_ids(world, &mut occupied); }
    if any_with_component::<me_physics::CompositeMember2D>(world) { crate::format::composite_2d::reserve_missing_ids(world, &mut occupied); }
    let missing_id = |binding: RuntimeCanvasEntityBinding, world: &World| match binding.status(world) {
        CanvasEntityBinding::Missing(id) => Some(id),
        _ => None,
    };
    if any_with_component::<UiVirtualList>(world) {
        occupied.extend(world.query_filtered::<&UiVirtualList, Without<TransientSceneEntity>>().iter(world).flat_map(|list| [list.scroll_rect, list.row_template]).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<ScrollRect>(world) {
        occupied.extend(world.query_filtered::<&ScrollRect, Without<TransientSceneEntity>>().iter(world).flat_map(|scroll| [scroll.viewport, scroll.content]).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiInputField>(world) {
        occupied.extend(world.query_filtered::<&UiInputField, Without<TransientSceneEntity>>().iter(world).flat_map(|input| [input.text_entity, input.placeholder_entity]).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiCanvas>(world) {
        occupied.extend(world.query_filtered::<&UiCanvas, Without<TransientSceneEntity>>().iter(world).flat_map(|canvas| [canvas.first_selected, canvas.camera_binding]).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<AnimationPlayer2D>(world) {
        occupied.extend(world.query_filtered::<&AnimationPlayer2D, Without<TransientSceneEntity>>().iter(world).flat_map(|player| player.bindings().values()).filter_map(|binding| {
            binding.target(world).is_none().then(|| binding.stable_id())
        }));
    }
    if any_with_component::<crate::UiEventTrigger>(world) {
        occupied.extend(world.query_filtered::<&crate::UiEventTrigger, Without<TransientSceneEntity>>().iter(world).flat_map(|trigger| {
            crate::CanvasTriggerKind::ALL.into_iter().flat_map(|kind| trigger.bindings(kind).iter().map(|row| row.target))
        }).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiNavigation>(world) {
        occupied.extend(world.query_filtered::<&UiNavigation, Without<TransientSceneEntity>>().iter(world).flat_map(|nav| nav.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiSlider>(world) {
        occupied.extend(world.query_filtered::<&UiSlider, Without<TransientSceneEntity>>().iter(world).flat_map(|slider| slider.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiScrollbar>(world) {
        occupied.extend(world.query_filtered::<&UiScrollbar, Without<TransientSceneEntity>>().iter(world).flat_map(|scrollbar| scrollbar.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiProgressBar>(world) {
        occupied.extend(world.query_filtered::<&UiProgressBar, Without<TransientSceneEntity>>().iter(world).flat_map(|bar| bar.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiToggle>(world) {
        occupied.extend(world.query_filtered::<&UiToggle, Without<TransientSceneEntity>>().iter(world).flat_map(|toggle| toggle.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiDropdown>(world) {
        occupied.extend(world.query_filtered::<&UiDropdown, Without<TransientSceneEntity>>().iter(world).flat_map(|dropdown| dropdown.bindings()).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiDragSource>(world) {
        occupied.extend(world.query_filtered::<&UiDragSource, Without<TransientSceneEntity>>().iter(world).flat_map(|source| {
            std::iter::once(source.preview_entity).chain(source.on_drag_event.target().copied())
        }).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<UiDropZone>(world) {
        occupied.extend(world.query_filtered::<&UiDropZone, Without<TransientSceneEntity>>().iter(world).flat_map(|zone| {
            std::iter::once(zone.target_graphic).chain(zone.on_drop_event.target().copied())
        }).filter_map(|binding| missing_id(binding, world)));
    }
    if any_with_component::<ScriptComponents>(world) {
        occupied.extend(world.query_filtered::<&ScriptComponents, Without<TransientSceneEntity>>().iter(world)
            .flat_map(|scripts| scripts.slots.iter().flat_map(|slot| &slot.fields).flat_map(|field| field.value.entity_refs()))
            .filter_map(|reference| match *reference {
                ScriptEntityRef::Missing(id) => Some(id),
                ScriptEntityRef::Bound { entity_bits, stable_id }
                    if Entity::try_from_bits(entity_bits).is_none_or(|entity| world.get::<LocalTransform>(entity).is_none()) => Some(stable_id),
                _ => None,
            }));
    }
    if any_with_component::<me_vfx::ParticleSystem2D>(world) {
        occupied.extend(world.query_filtered::<&me_vfx::ParticleSystem2D, Without<TransientSceneEntity>>().iter(world).flat_map(crate::particle_references::slots)
            .filter_map(|(_, slot)| slot.map(|slot| slot.target.record_id())));
    }
    if any_joint(world) { crate::joint_bindings::reserve_missing_ids(world, &mut occupied); }
    if any_with_component::<me_render::SpriteSkin2D>(world) {
        occupied.extend(world.query_filtered::<&me_render::SpriteSkin2D, Without<TransientSceneEntity>>().iter(world)
            .filter_map(|skin| skin.shared_member.map(|member| member.group_root_id)));
    }
    if any_with_component::<me_render::SpriteIk2D>(world) { crate::transaction::sprite_ik_transaction::reserve_missing_ids(world, &mut occupied); }
    occupied
}

pub(crate) fn assign_document_ids(world: &mut World) -> HashMap<Entity, (u64, u64)> {
    assign_document_ids_reserving(world, std::iter::empty())
}

pub(crate) fn assign_document_ids_reserving(world: &mut World, reserved: impl Iterator<Item = u64>) -> HashMap<Entity, (u64, u64)> {
    if !any_with_component::<LocalTransform>(world) { return HashMap::new(); }
    let mut unassigned: Vec<_> = world.query_filtered::<Entity, (With<LocalTransform>, Without<SceneRecordId>, Without<TransientSceneEntity>)>().iter(world).collect();
    if unassigned.is_empty() { return HashMap::new(); }
    let mut occupied = occupied_document_ids(world);
    occupied.extend(reserved);
    me_base::sort::sort_unstable_by_key(&mut unassigned, |entity| entity.to_bits());
    let mut next = 1;
    let mut reassigned = HashMap::new();
    let mut batch = Vec::with_capacity(unassigned.len());
    for entity in unassigned {
        let mut id = entity.to_bits();
        if !occupied.insert(id) {
            while !occupied.insert(next) { next += 1; }
            id = next;
            reassigned.insert(entity, id);
        }
        batch.push((entity, SceneRecordId(id)));
    }
    world.insert_batch(batch);
    if any_with_component::<me_render::CameraFollow2D>(world) {
        crate::format::camera_follow::sync_document_ids(world);
    }
    if reassigned.is_empty() { return HashMap::new(); }
    if any_with_component::<ScriptComponents>(world) {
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
    if any_joint(world) { crate::joint_bindings::reassign_target_ids(world, &reassigned); }
    let stack_ids = reassigned.iter().map(|(&entity, &id)| (entity, (entity.to_bits(), id))).collect();
    if any_with_component::<me_render::CameraStack2D>(world) { crate::format::camera_stack::reassign_world(world, &stack_ids); }
    if any_with_component::<me_render::VirtualCameraRig2D>(world) { crate::format::virtual_camera::reassign_world(world, &stack_ids); }
    if any_with_component::<me_render::LodGroup>(world) { crate::format::lod_group::reassign_world(world, &stack_ids); }
    if any_with_component::<me_physics::CompositeMember2D>(world) { crate::format::composite_2d::reassign_world(world, &stack_ids); }
    if any_with_component::<crate::UiEventTrigger>(world) {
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
    }
    reassign_canvas_binding_slots(world, &reassigned);
    stack_ids
}

fn remap_canvas_binding(binding: &mut RuntimeCanvasEntityBinding, reassigned: &HashMap<Entity, u64>) -> bool {
    let Some(entity) = binding.target() else { return false };
    let Some(&stable_id) = reassigned.get(&entity) else { return false };
    let next = RuntimeCanvasEntityBinding::Entity { entity, stable_id };
    if *binding == next { return false; }
    *binding = next;
    true
}

fn reassign_canvas_binding_slots(world: &mut World, reassigned: &HashMap<Entity, u64>) {
    if any_with_component::<UiVirtualList>(world) {
        for mut list in world.query_filtered::<&mut UiVirtualList, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = list.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.scroll_rect, reassigned) | remap_canvas_binding(&mut inner.row_template, reassigned);
            if changed { list.set_changed(); }
        }
    }
    if any_with_component::<ScrollRect>(world) {
        for mut scroll in world.query_filtered::<&mut ScrollRect, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = scroll.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.viewport, reassigned) | remap_canvas_binding(&mut inner.content, reassigned);
            if changed { scroll.set_changed(); }
        }
    }
    if any_with_component::<UiInputField>(world) {
        for mut input in world.query_filtered::<&mut UiInputField, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = input.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.text_entity, reassigned) | remap_canvas_binding(&mut inner.placeholder_entity, reassigned);
            if changed { input.set_changed(); }
        }
    }
    if any_with_component::<UiCanvas>(world) {
        for mut canvas in world.query_filtered::<&mut UiCanvas, Without<TransientSceneEntity>>().iter_mut(world) {
            if remap_canvas_binding(&mut canvas.bypass_change_detection().first_selected, reassigned) { canvas.set_changed(); }
        }
    }
    if any_with_component::<UiDragSource>(world) {
        for mut source in world.query_filtered::<&mut UiDragSource, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = source.bypass_change_detection();
            let mut changed = remap_canvas_binding(&mut inner.preview_entity, reassigned);
            if let Some(target) = inner.on_drag_event.target_mut() { changed |= remap_canvas_binding(target, reassigned); }
            if changed { source.set_changed(); }
        }
    }
    if any_with_component::<UiDropZone>(world) {
        for mut zone in world.query_filtered::<&mut UiDropZone, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = zone.bypass_change_detection();
            let mut changed = remap_canvas_binding(&mut inner.target_graphic, reassigned);
            if let Some(target) = inner.on_drop_event.target_mut() { changed |= remap_canvas_binding(target, reassigned); }
            if changed { zone.set_changed(); }
        }
    }
    if any_with_component::<UiDropdown>(world) {
        for mut dropdown in world.query_filtered::<&mut UiDropdown, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = dropdown.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.caption_text, reassigned)
                | remap_canvas_binding(&mut inner.caption_image, reassigned)
                | remap_canvas_binding(&mut inner.target_graphic, reassigned);
            if changed { dropdown.set_changed(); }
        }
    }
    if any_with_component::<UiToggle>(world) {
        for mut toggle in world.query_filtered::<&mut UiToggle, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = toggle.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.group, reassigned)
                | remap_canvas_binding(&mut inner.graphic, reassigned)
                | remap_canvas_binding(&mut inner.target_graphic, reassigned);
            if changed { toggle.set_changed(); }
        }
    }
    if any_with_component::<UiSlider>(world) {
        for mut slider in world.query_filtered::<&mut UiSlider, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = slider.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.fill_rect, reassigned)
                | remap_canvas_binding(&mut inner.handle_rect, reassigned)
                | remap_canvas_binding(&mut inner.target_graphic, reassigned);
            if changed { slider.set_changed(); }
        }
    }
    if any_with_component::<UiScrollbar>(world) {
        for mut scrollbar in world.query_filtered::<&mut UiScrollbar, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = scrollbar.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.handle_rect, reassigned)
                | remap_canvas_binding(&mut inner.scroll_rect, reassigned);
            if changed { scrollbar.set_changed(); }
        }
    }
    if any_with_component::<UiProgressBar>(world) {
        for mut bar in world.query_filtered::<&mut UiProgressBar, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = bar.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.fill_rect, reassigned)
                | remap_canvas_binding(&mut inner.label_text, reassigned);
            if changed { bar.set_changed(); }
        }
    }
    if any_with_component::<UiNavigation>(world) {
        for mut nav in world.query_filtered::<&mut UiNavigation, Without<TransientSceneEntity>>().iter_mut(world) {
            let inner = nav.bypass_change_detection();
            let changed = remap_canvas_binding(&mut inner.select_on_up, reassigned)
                | remap_canvas_binding(&mut inner.select_on_down, reassigned)
                | remap_canvas_binding(&mut inner.select_on_left, reassigned)
                | remap_canvas_binding(&mut inner.select_on_right, reassigned);
            if changed { nav.set_changed(); }
        }
    }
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
    crate::sprite_parts_2d::references::remap_live(world, entities, &particle_ids);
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
