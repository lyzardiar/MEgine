use super::{TxError, rebind_entity, tilemap_transaction::TileNode};
use super::script_transaction::{RemovedScriptReference, rebind_scripts};
use super::sprite_ik_transaction::{self, RemovedIkTarget};
use me_render::SpriteIk2D;
use crate::format::camera_follow::{self, RemovedCameraFollows};
use crate::format::camera_stack::{self, RemovedCameraStacks};
use crate::format::{EntityRecord, JointComponents, JointComponents3D, capture_entity_record, spawn_record};
use crate::{format::{composite_2d::{DetachedMembers, rebind_member}, lod_group::{self, RemovedLodGroup}}, joint_bindings};
use me_physics::CompositeMember2D;
use crate::{AnimationPlayer2D, CanvasBindingSlot, RuntimeAnimationTarget2D, RuntimeCanvasCameraBinding, RuntimeCanvasEntityBinding, ScrollRect, SiblingOrdinal, UiCanvas, UiDropdown, UiInputField, UiNavigation, UiScrollbar, UiSlider, UiToggle, UiDragSource, UiDropZone};
use crate::record_keys::{SceneRecordId, assign_document_ids};
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use me_ecs::tilemap::Tilemap;
use me_ecs::{LocalTransform, WorldTransform};
use me_script::model::ScriptComponents;
use std::collections::HashMap;
use crate::{CanvasTriggerKind, UiEventTrigger};

#[derive(Clone, Debug)]
pub(super) struct RemovedEntity {
    entity: Entity,
    record: EntityRecord,
    prefab: Option<crate::PrefabInstanceNode>,
    tilemap: Option<Tilemap>,
    joints: JointComponents,
    joints_3d: JointComponents3D,
    light_mode: Option<me_render::LightMode2D>,
    local: Option<LocalTransform>,
    has_world_transform: bool,
    ordinal: Option<usize>,
    canvas: Option<UiCanvas>,
    navigation: Option<UiNavigation>,
    referencing_canvases: Vec<(Entity, u64)>,
    camera_follows: RemovedCameraFollows,
    sprite_ik: Option<SpriteIk2D>,
    pub(super) ik_target: RemovedIkTarget,
    camera_stacks: RemovedCameraStacks,
    virtual_camera_rig: Option<me_render::VirtualCameraRig2D>,
    lod_group: RemovedLodGroup,
    composite_member: Option<CompositeMember2D>,
    composite_members: DetachedMembers,
    animation: Option<AnimationPlayer2D>,
    skin_controller: Option<Box<me_anim::AnimatorController>>,
    animation_slots: Vec<(Entity, u32, u64)>,
    record_id: Option<SceneRecordId>,
    scroll: Option<ScrollRect>,
    virtual_list: Option<crate::UiVirtualList>,
    slider: Option<UiSlider>,
    scrollbar: Option<UiScrollbar>,
    toggle: Option<UiToggle>,
    drag_source: Option<UiDragSource>,
    drop_zone: Option<UiDropZone>,
    event_trigger: Option<UiEventTrigger>,
    referencing_triggers: Vec<(Entity, CanvasTriggerKind, usize, u64)>,
    dropdown: Option<UiDropdown>,
    input: Option<UiInputField>,
    referencing_controls: Vec<(Entity, CanvasBindingSlot, u64)>,
    scripts: Option<ScriptComponents>,
    script_references: Vec<RemovedScriptReference>,
    children: Vec<Entity>,
}

impl RemovedEntity {
    pub(super) fn remove(world: &mut World, entity: Entity) -> Result<Self, TxError> {
        super::reject_transient(world, entity)?;
        let local = world.get::<LocalTransform>(entity).copied();
        if local.is_none() && world.get::<Tilemap>(entity).is_none() { return Err(TxError::UnknownEntity(entity.to_bits())); }
        let has_world_transform = world.get::<WorldTransform>(entity).is_some();
        camera_follow::prepare_removal(world, entity);
        sprite_ik_transaction::prepare_removal(world, entity);
        camera_stack::prepare_removal(world, entity);
        lod_group::prepare_removal(world, entity);
        DetachedMembers::prepare_removal(world, entity);
        joint_bindings::assign_joint_target_ids(world, &[entity]);
        let joints = JointComponents::capture(world, entity);
        let joints_3d = JointComponents3D::capture(world, entity);
        let tilemap = world.entity_mut(entity).take::<Tilemap>();
        let light_mode = world.get::<me_render::LightMode2D>(entity).copied();
        // SpriteShape2D is stored in the record and restored by spawn_record.
        let record = capture_entity_record(world, entity).expect("live scene entity");
        let prefab = world.get::<crate::PrefabInstanceNode>(entity).cloned();
        let ordinal = world.get::<SiblingOrdinal>(entity).map(|order| order.0);
        let mut canvases = world.query_filtered::<(Entity, &mut UiCanvas), Without<crate::TransientSceneEntity>>();
        let referencing_canvases = canvases.iter_mut(world).filter_map(|(owner, mut canvas)| {
            let RuntimeCanvasCameraBinding::Entity { entity: target, stable_id } = canvas.camera_binding else { return None };
            if owner == entity || target != entity { return None; }
            canvas.camera_binding = RuntimeCanvasCameraBinding::Missing(stable_id);
            Some((owner, stable_id))
        }).collect();
        let animation = world.get::<AnimationPlayer2D>(entity).cloned();
        let skin_controller = record.skinned_mesh_3d.as_ref().and_then(|_| world.get::<me_anim::AnimatorController>(entity).cloned()).map(Box::new);
        let mut animation_slots = Vec::new();
        for (owner, mut player) in world.query_filtered::<(Entity, &mut AnimationPlayer2D), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner != entity {
                animation_slots.extend(player.mark_removed(entity).into_iter().map(|(slot, id)| (owner, slot, id)));
            }
        }
        let scripts = world.get::<ScriptComponents>(entity).cloned();
        let script_references = RemovedScriptReference::detach(world, entity);
        let children = world.query_filtered::<(Entity, &ParentEntity), Without<crate::TransientSceneEntity>>().iter(world)
            .filter_map(|(child, parent)| (parent.0 == entity).then_some(child)).collect();
        let mut referencing_controls = Vec::new();
        for slot in CanvasBindingSlot::ALL {
            for (owner, last_id) in slot.matching(world, entity) {
                referencing_controls.push((owner, slot, last_id));
            }
        }
        let unassigned_scrollbar_target = world.get::<UiScrollbar>(entity).into_iter().flat_map(UiScrollbar::bindings)
            .filter_map(|binding| binding.resolve(world))
            .any(|target| world.get::<LocalTransform>(target).is_some() && world.get::<SceneRecordId>(target).is_none());
        let has_incoming_trigger = world.get::<SceneRecordId>(entity).is_none()
            && world.query_filtered::<(Entity, &UiEventTrigger), Without<crate::TransientSceneEntity>>().iter(world).any(|(owner, trigger)| {
                owner != entity && CanvasTriggerKind::ALL.into_iter().any(|kind| trigger.bindings(kind).iter().any(|row| row.target.target() == Some(entity)))
            });
        if ((!referencing_controls.is_empty() || has_incoming_trigger) && world.get::<SceneRecordId>(entity).is_none()) || unassigned_scrollbar_target {
            assign_document_ids(world);
        }
        let authored_id = world.get::<SceneRecordId>(entity).copied();
        let canvas = world.get::<UiCanvas>(entity).copied();
        let navigation = world.get::<UiNavigation>(entity).copied();
        let scroll = world.get::<ScrollRect>(entity).copied();
        let virtual_list = world.get::<crate::UiVirtualList>(entity).cloned();
        let slider = world.get::<UiSlider>(entity).cloned();
        let scrollbar = world.get::<UiScrollbar>(entity).copied();
        let toggle = world.get::<UiToggle>(entity).cloned();
        let drag_source = world.get::<UiDragSource>(entity).cloned();
        let drop_zone = world.get::<UiDropZone>(entity).cloned();
        let event_trigger = world.get::<UiEventTrigger>(entity).cloned();
        let stable_id = crate::record_keys::record_id(world, entity);
        let mut referencing_triggers = Vec::new();
        for (owner, mut trigger) in world.query_filtered::<(Entity, &mut UiEventTrigger), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner == entity { continue; }
            let mut changed = false;
            for kind in CanvasTriggerKind::ALL {
                for (index, row) in trigger.bypass_change_detection().bindings_mut(kind).iter_mut().enumerate() {
                    if row.target.target() == Some(entity) {
                        row.target = RuntimeCanvasEntityBinding::Missing(stable_id);
                        referencing_triggers.push((owner, kind, index, stable_id));
                        changed = true;
                    }
                }
            }
            if changed { trigger.set_changed(); }
        }
        let dropdown = world.get::<UiDropdown>(entity).cloned();
        let input = world.get::<UiInputField>(entity).cloned();
        for (owner, slot, stable_id) in &mut referencing_controls {
            if let Some(id) = authored_id { *stable_id = id.0; }
            slot.set(world, *owner, RuntimeCanvasEntityBinding::Missing(*stable_id));
        }
        let sync = joint_bindings::mark_targets_removed(world, &[entity]);
        let camera_follows = RemovedCameraFollows::detach(world, entity);
        let sprite_ik = world.get::<SpriteIk2D>(entity).cloned();
        let ik_target = RemovedIkTarget::detach(world, entity);
        let camera_stacks = RemovedCameraStacks::detach(world, entity);
        let virtual_camera_rig = world.get::<me_render::VirtualCameraRig2D>(entity).copied();
        let lod_group = RemovedLodGroup::detach(world, entity);
        let composite_member = world.get::<CompositeMember2D>(entity).copied();
        let composite_members = DetachedMembers::detach(world, entity);
        world.despawn(entity);
        if sync { joint_bindings::sync_runtime_3d(world); }
        Ok(Self { entity, record, prefab, tilemap, joints, joints_3d, light_mode, ordinal, local, has_world_transform, canvas, navigation, referencing_canvases, camera_follows, sprite_ik, ik_target, camera_stacks, virtual_camera_rig, lod_group, composite_member, composite_members, animation, skin_controller, animation_slots, record_id: authored_id, scroll, virtual_list, slider, scrollbar, toggle, drag_source, drop_zone, event_trigger, referencing_triggers, dropdown, input, referencing_controls, scripts, script_references, children })
    }

    pub(super) fn removed_animation_slots(&self) -> (Entity, &[(Entity, u32, u64)]) {
        (self.entity, &self.animation_slots)
    }

    pub(super) fn tile_state(&self) -> (Entity, TileNode, Option<&Tilemap>, &[Entity]) {
        let record = &self.record;
        let node = TileNode {
            parent: record.parent_id.and_then(Entity::try_from_bits),
            local: self.local,
            active: record.active, grid: record.grid_2d.map(Into::into), enabled: self.tilemap.as_ref().map(|map| map.enabled),
        };
        (self.entity, node, self.tilemap.as_ref(), &self.children)
    }

    pub(super) fn restore(mut self, world: &mut World) -> (Entity, Entity) {
        let restored = spawn_record(world, &self.record, self.record.sibling_index, self.ordinal, None, self.tilemap);
        if let Some(local) = self.local { world.entity_mut(restored).insert(local); }
        else { world.entity_mut(restored).remove::<LocalTransform>(); }
        if !self.has_world_transform { world.entity_mut(restored).remove::<WorldTransform>(); }
        if let Some(controller) = self.skin_controller { world.entity_mut(restored).insert(*controller); }
        if let Some(mode) = self.light_mode { world.entity_mut(restored).insert(mode); }
        if let Some(id) = self.record_id { world.entity_mut(restored).insert(id); }
        if let Some(mut node) = self.prefab {
            if node.instance_root == self.entity {
                node.instance_root = restored;
                for mut member in world.query::<&mut crate::PrefabInstanceNode>().iter_mut(world) {
                    if member.instance_root == self.entity { member.instance_root = restored; }
                }
            }
            world.entity_mut(restored).insert(node);
        }
        self.joints.resolve_live(world);
        self.joints.insert(&mut world.entity_mut(restored));
        self.joints_3d.resolve_live(world);
        self.joints_3d.insert(&mut world.entity_mut(restored));
        self.camera_follows.restore(world, restored);
        if let Some(ik) = self.sprite_ik { world.entity_mut(restored).insert(ik); }
        self.camera_stacks.restore(world, restored);
        if let Some(rig) = self.virtual_camera_rig { world.entity_mut(restored).insert(rig); }
        self.lod_group.restore(world, restored);
        if let Some(member) = self.composite_member { world.entity_mut(restored).insert(member); }
        self.composite_members.restore(world, restored);
        let rebind_self = |binding| match binding {
            RuntimeCanvasEntityBinding::Entity { entity, stable_id } if entity == self.entity => RuntimeCanvasEntityBinding::Entity { entity: restored, stable_id },
            binding => binding,
        };
        if let Some(scroll) = self.scroll { world.entity_mut(restored).insert(scroll.map_bindings(rebind_self)); }
        if let Some(list) = self.virtual_list { world.entity_mut(restored).insert(list.map_bindings(rebind_self)); }
        if let Some(slider) = self.slider { world.entity_mut(restored).insert(slider.map_bindings(rebind_self)); }
        if let Some(scrollbar) = self.scrollbar { world.entity_mut(restored).insert(scrollbar.map_bindings(rebind_self)); }
        if let Some(toggle) = self.toggle { world.entity_mut(restored).insert(toggle.map_bindings(rebind_self)); }
        if let Some(source) = self.drag_source { world.entity_mut(restored).insert(source.map_bindings(rebind_self)); }
        if let Some(zone) = self.drop_zone { world.entity_mut(restored).insert(zone.map_bindings(rebind_self)); }
        if let Some(trigger) = self.event_trigger { world.entity_mut(restored).insert(trigger.map_targets(rebind_self)); }
        if let Some(dropdown) = self.dropdown { world.entity_mut(restored).insert(dropdown.map_bindings(rebind_self)); }
        if let Some(input) = self.input { world.entity_mut(restored).insert(input.map_bindings(rebind_self)); }
        if let Some(parent) = self.record.parent_id {
            world.entity_mut(restored).insert(ParentEntity(Entity::from_bits(parent)));
        }
        if let Some(mut canvas) = self.canvas {
            canvas.camera_binding = rebind_self(canvas.camera_binding);
            canvas.first_selected = rebind_self(canvas.first_selected);
            world.entity_mut(restored).insert(canvas);
        }
        if let Some(navigation) = self.navigation { world.entity_mut(restored).insert(navigation.map_bindings(rebind_self)); }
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
        for (owner, slot, stable_id) in self.referencing_controls {
            if slot.binding(world, owner) == Some(RuntimeCanvasEntityBinding::Missing(stable_id)) {
                slot.set(world, owner, RuntimeCanvasEntityBinding::Entity { entity: restored, stable_id });
            }
        }
        for (owner, kind, index, stable_id) in self.referencing_triggers {
            if let Some(mut trigger) = world.get_mut::<UiEventTrigger>(owner)
                && let Some(row) = trigger.bindings_mut(kind).get_mut(index)
                && row.target == RuntimeCanvasEntityBinding::Missing(stable_id)
            {
                row.target = RuntimeCanvasEntityBinding::Entity { entity: restored, stable_id };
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

    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        rebind_entity(entities, &mut self.entity);
        if let Some(node) = &mut self.prefab { rebind_entity(entities, &mut node.instance_root); }
        if let Some(joint) = &mut self.joints.fixed { joint_bindings::rebind(&mut joint.connected_body, entities, stable_ids); }
        if let Some(joint) = &mut self.joints.hinge { joint_bindings::rebind(&mut joint.connected_body, entities, stable_ids); }
        self.joints_3d.rebind(entities, stable_ids);
        if let Some(parent) = &mut self.record.parent_id
            && let Some(new) = entities.get(parent)
        {
            *parent = new.to_bits();
        }
        if let Some(canvas) = &mut self.canvas {
            rebind_control_binding(entities, &mut canvas.camera_binding);
            rebind_control_binding(entities, &mut canvas.first_selected);
        }
        for (owner, _) in &mut self.referencing_canvases {
            rebind_entity(entities, owner);
        }
        self.camera_follows.rebind(entities);
        self.camera_stacks.rebind(entities);
        if let Some(rig) = &mut self.virtual_camera_rig { crate::format::virtual_camera::rebind(rig, entities); }
        self.lod_group.rebind(entities);
        if let Some(member) = &mut self.composite_member { rebind_member(member, entities); }
        self.composite_members.rebind(entities);
        if let Some(player) = &mut self.animation { player.rebind_scene_entities(entities); }
        for (owner, _, _) in &mut self.animation_slots { rebind_entity(entities, owner); }
        let rebind = |mut binding| {
            rebind_control_binding(entities, &mut binding);
            binding
        };
        self.navigation = self.navigation.map(|navigation| navigation.map_bindings(rebind));
        self.scroll = self.scroll.map(|scroll| scroll.map_bindings(rebind));
        self.virtual_list = self.virtual_list.take().map(|list| list.map_bindings(rebind));
        self.slider = self.slider.take().map(|slider| slider.map_bindings(rebind));
        self.scrollbar = self.scrollbar.map(|scrollbar| scrollbar.map_bindings(rebind));
        self.toggle = self.toggle.take().map(|toggle| toggle.map_bindings(rebind));
        self.drag_source = self.drag_source.take().map(|source| source.map_bindings(rebind));
        self.drop_zone = self.drop_zone.take().map(|zone| zone.map_bindings(rebind));
        self.event_trigger = self.event_trigger.take().map(|trigger| trigger.map_targets(rebind));
        for (owner, _, _, _) in &mut self.referencing_triggers { rebind_entity(entities, owner); }
        self.dropdown = self.dropdown.take().map(|dropdown| dropdown.map_bindings(rebind));
        self.input = self.input.take().map(|input| input.map_bindings(rebind));
        for (owner, _, _) in &mut self.referencing_controls {
            rebind_entity(entities, owner);
        }
        if let Some(scripts) = &mut self.scripts { rebind_scripts(scripts, entities); }
        for reference in &mut self.script_references { reference.rebind(entities); }
        for child in &mut self.children {
            rebind_entity(entities, child);
        }
    }
}

pub(super) fn rebind_control_binding(entities: &HashMap<u64, Entity>, binding: &mut RuntimeCanvasEntityBinding) {
    if let RuntimeCanvasEntityBinding::Entity { entity, .. } = binding {
        rebind_entity(entities, entity);
    }
}
