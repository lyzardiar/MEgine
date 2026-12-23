use super::{TxError, rebind_entity};
use crate::format::{EntityRecord, SCENE_SCHEMA_VERSION, capture_selection_records, spawn_records, validate_line_renderers};
use crate::{AnimationTarget2D, CanvasCameraBinding, CanvasEntityBinding, prefab_instance::{allocate_instance_ids, copy_prefab_links, is_linked_root}, record_keys::{assign_document_ids, record_id}};
use bevy_ecs::{prelude::*, world::WorldId};
use me_base::Vec3;
use me_render::SceneEntityBinding;
use me_ecs::ParentEntity;
use me_physics::SerializedBodyBinding;
use me_script::model::{ScriptEntityRef, ScriptFieldValue};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
#[path = "scene_copy_tests.rs"]
mod tests;

/// One clipboard transaction, with a shared reference map for all selected hierarchies.
#[derive(Clone, Debug)]
pub struct SceneSubtree {
    source_world: Option<WorldId>,
    records: Vec<EntityRecord>,
    roots: Vec<(usize, Option<Entity>)>,
    external_targets: HashMap<u64, Entity>,
    // Preserve the authored ID of an external binding target if it cannot be resolved on paste.
    external_binding_ids: HashMap<u64, u64>,
}

/// Capture a copyable subtree. The root is first and its source parent is removed.
pub fn capture_scene_subtree(world: &mut World, root: Entity) -> Option<SceneSubtree> {
    let mut subtree = SceneSubtree::capture_selection(world, &[root])?;
    subtree.detach_roots();
    Some(subtree)
}

fn capture(world: &mut World, order: &[Entity]) -> Option<SceneSubtree> {
    if order.is_empty() { return None; }
    let mut records = capture_selection_records(world, order)?;
    let ids: HashSet<_> = order.iter().map(|e| e.to_bits()).collect();
    let mut roots = Vec::new();
    let mut external_targets = HashMap::new();
    let mut external_binding_ids = HashMap::new();
    for (index, record) in records.iter_mut().enumerate() {
        if record.parent_id.is_none_or(|parent| !ids.contains(&parent)) {
            roots.push((index, record.parent_id.map(Entity::from_bits)));
            record.parent_id = None;
        }
        if let Some(canvas) = record.ui_canvas
            && let CanvasCameraBinding::Entity(id) = canvas.camera_binding
            && !ids.contains(&id)
        {
            external_targets.insert(id, Entity::from_bits(id));
        }
        if let Some(animation) = &record.animation_player_2d {
            for binding in &animation.bindings {
                if let AnimationTarget2D::Entity(id) = binding.target && !ids.contains(&id) {
                    external_targets.insert(id, Entity::from_bits(id));
                }
            }
        }
        let scroll = record.ui_scroll_rect.map_or([CanvasEntityBinding::Unassigned; 2], |scroll| [scroll.viewport, scroll.content]);
        let list = record.ui_virtual_list.as_ref().map(|list| [list.scroll_rect, list.row_template]);
        let text = record.ui_input_field.as_ref().map_or([CanvasEntityBinding::Unassigned; 2], |input| [input.text_entity, input.placeholder_entity]);
        let first = record.ui_canvas.map(|canvas| canvas.first_selected);
        let navigation = record.ui_navigation.map(|navigation| navigation.bindings());
        let slider = record.ui_slider.as_ref().map(|slider| slider.bindings());
        let scrollbar = record.ui_scrollbar.as_ref().map(|scrollbar| scrollbar.bindings());
        let toggle = record.ui_toggle.as_ref().map(|toggle| toggle.bindings());
        let dropdown = record.ui_dropdown.as_ref().map(|dropdown| dropdown.bindings());
        let drag = record.ui_drag_source.iter().flat_map(|s| [Some(s.preview_entity), s.on_drag_event.target().copied()]).flatten();
        let drop = record.ui_drop_zone.iter().flat_map(|z| [Some(z.target_graphic), z.on_drop_event.target().copied()]).flatten();
        let trigger_targets = record.ui_event_trigger.iter().flat_map(|trigger| crate::CanvasTriggerKind::ALL.into_iter()
            .flat_map(|kind| trigger.bindings(kind).iter().map(|row| row.target)));
        for binding in scroll.into_iter().chain(list.into_iter().flatten()).chain(text).chain(first).chain(navigation.into_iter().flatten())
            .chain(slider.into_iter().flatten()).chain(scrollbar.into_iter().flatten()).chain(toggle.into_iter().flatten()).chain(dropdown.into_iter().flatten()).chain(trigger_targets).chain(drag).chain(drop)
        {
            if let CanvasEntityBinding::Entity(id) = binding && !ids.contains(&id) {
                let target = Entity::from_bits(id);
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
        if let Some(member) = record.composite_member_2d
            && let SerializedBodyBinding::Entity(id) = member.group && !ids.contains(&id)
        {
            let target = Entity::from_bits(id);
            external_targets.insert(id, target);
            external_binding_ids.insert(id, record_id(world, target));
        }
        if let Some(joint) = record.relative_joint_2d
            && let crate::format::SerializedRelativeBodyBinding2D::Entity(id) = joint.connected_body && !ids.contains(&id)
        {
            let target = Entity::from_bits(id);
            external_targets.insert(id, target);
            external_binding_ids.insert(id, record_id(world, target));
        }
        let joints = record.fixed_joint_2d.as_ref().map(|joint| joint.connected_body).into_iter()
            .chain(record.hinge_joint_2d.as_ref().map(|joint| joint.connected_body))
            .chain(record.fixed_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.hinge_joint_3d.as_ref().map(|joint| joint.connected_body));
        for binding in joints {
            if let SerializedBodyBinding::Entity(id) = binding && !ids.contains(&id) {
                let target = Entity::from_bits(id);
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
        if let Some(follow) = &record.camera_follow_2d
            && let SceneEntityBinding::Entity(id) = follow.target && !ids.contains(&id)
        {
            let target = Entity::from_bits(id);
            external_targets.insert(id, target);
            external_binding_ids.insert(id, record_id(world, target));
        }
        let cameras = record.camera_stack_2d.iter().flat_map(|stack| stack.overlays.iter().map(|row| row.camera))
            .chain(record.virtual_camera_rig_2d.iter().flat_map(|rig| rig.cameras));
        for binding in cameras {
            if let SceneEntityBinding::Entity(id) = binding && !ids.contains(&id) {
                let target = Entity::from_bits(id);
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
        for member in record.lod_group.iter().flat_map(|group| &group.levels).flat_map(|level| &level.members) {
            if let crate::SerializedLodMemberRef::Entity(id) = *member && !ids.contains(&id) {
                let target = Entity::from_bits(id);
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
        if let Some(ik) = &record.sprite_ik_2d {
            for chain in &ik.solvers {
                if let me_render::SerializedIkTargetBinding::Entity(id) = chain.target
                    && !ids.contains(&id) && let Some(target) = Entity::try_from_bits(id)
                {
                    external_targets.insert(id, target);
                    external_binding_ids.insert(id, record_id(world, target));
                }
            }
        }
        for field in record.scripts.iter().flat_map(|slot| &slot.fields) {
            if let ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(id)) = field.value
                && !ids.contains(&id) && let Some(target) = Entity::try_from_bits(id)
            {
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
    }
    if roots.is_empty() { return None; }
    Some(SceneSubtree { source_world: Some(world.id()), records, roots, external_targets, external_binding_ids })
}

/// Walk preorder, preserving the input order of siblings.
pub(crate) fn prefab_subtree_order(records: &[EntityRecord], root: u64) -> Vec<u64> {
    let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
    for record in records {
        if let Some(parent) = record.parent_id { children.entry(parent).or_default().push(record.stable_id); }
    }
    let (mut seen, mut order) = (HashSet::new(), Vec::new());
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            order.push(id);
            if let Some(children) = children.get(&id) { stack.extend(children.iter().rev()); }
        }
    }
    order
}

impl SceneSubtree {
    /// Preserve original parents for Duplicate. An explicit paste parent overrides every root.
    pub fn capture_selection(world: &mut World, selection: &[Entity]) -> Option<Self> {
        let order = crate::selected_subtrees(world, selection);
        let mut tree = capture(world, &order)?;
        if tree.roots.len() > 1 {
            let priority: HashMap<_, _> = selection.iter().enumerate().map(|(i, &e)| (e, i)).collect();
            tree.roots.sort_by_key(|&(i, _)| priority.get(&order[i]).copied());
        }
        Some(tree)
    }

    /// Indices into the spawned array, ordered by the original selection, with nested selections removed.
    pub fn root_indices(&self) -> impl ExactSizeIterator<Item = usize> + '_ { self.roots.iter().map(|&(i, _)| i) }
    pub fn root_parents(&self) -> impl Iterator<Item = Entity> + '_ { self.roots.iter().filter_map(|&(_, parent)| parent) }

    pub fn rename_roots(&mut self, mut rename: impl FnMut(Option<Entity>, &str) -> String) {
        for &(i, parent) in &self.roots { self.records[i].name = rename(parent, &self.records[i].name); }
    }

    pub fn detach_roots(&mut self) {
        for (_, parent) in &mut self.roots { *parent = None; }
    }

    pub fn detach_missing_parents(&mut self, world: &World) {
        for (_, parent) in &mut self.roots { *parent = parent.filter(|&e| crate::format::authored_scene_entity(world, e)); }
    }

    /// Scene replacement can reuse the same ECS world, but must not resolve old handles in the new scene.
    pub fn detach_scene(&mut self) {
        self.detach_roots();
        self.source_world = None;
        self.external_targets.clear();
    }

    /// Original handles, valid only in the source scene at capture time.
    pub fn source_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.records.iter().map(|record| Entity::from_bits(record.stable_id))
    }

    pub fn has_skinning_3d(&self) -> bool { self.records.iter().any(|record| record.skinned_mesh_3d.is_some()) }
    pub fn has_constant_force_2d(&self) -> bool { self.records.iter().any(|record| record.constant_force_2d.is_some()) }

    pub fn rename_root(&mut self, name: String) { self.records[0].name = name; }

    pub(super) fn len(&self) -> usize { self.records.len() }

    pub(super) fn validate_paste(&self, world: &World, parent: Option<Entity>) -> Result<(), TxError> {
        validate_line_renderers(&self.records)?;
        let same_world = self.source_world == Some(world.id());
        for target in parent.into_iter().chain(self.root_parents().filter(|_| parent.is_none() && same_world)) {
            if world.get::<me_ecs::LocalTransform>(target).is_none() { return Err(TxError::UnknownEntity(target.to_bits())); }
            super::transient::reject_transient(world, target)?;
        }
        if !same_world && let Some((entity, key, _)) = crate::particle_references::outside_target(&self.records, |record| record.snapshot_record_id.unwrap_or(record.stable_id)) {
            return Err(TxError::InvalidSubEmitterReference { entity, key, reason: "SubEmitterTargetOutsideClipboard" });
        }
        Ok(())
    }

    pub(super) fn spawn(&self, world: &mut World, parent: Option<Entity>, root_offset: [f32; 3]) -> Result<Vec<Entity>, TxError> {
        self.validate_paste(world, parent)?;
        let same_world = self.source_world == Some(world.id());
        let particle_bindings = self.records.iter().any(crate::particle_references::has_slots);
        let external = same_world.then_some(&self.external_targets);
        let offset = Some(Vec3::from_array(root_offset));
        let ids = self.records.iter().any(is_linked_root).then(|| allocate_instance_ids(world, &self.records));
        let entities = spawn_records(world, &self.records, SCENE_SCHEMA_VERSION, offset, external, Some(&self.external_binding_ids), ids.as_ref())?;
        if particle_bindings || self.records.iter().any(|record| record.lod_group.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some()) { assign_document_ids(world); }
        if particle_bindings {
            let ids = self.records.iter().map(|record| (record.snapshot_record_id.unwrap_or(record.stable_id), record_id(world, entities[&record.stable_id]))).collect();
            crate::particle_references::remap_live(world, entities.values().copied(), &ids);
        }
        copy_prefab_links(world, &self.records, &entities);
        let created: Vec<_> = self.records.iter().map(|record| entities[&record.stable_id]).collect();
        let mut attached = false;
        for &(i, original) in &self.roots {
            if let Some(target) = parent.or(original.filter(|_| same_world)) {
                world.entity_mut(created[i]).insert(ParentEntity(target));
                attached = true;
            }
        }
        if attached { crate::hierarchy::update_hierarchy_order(world); }
        Ok(created)
    }

    /// Update source handles using the map from restoring the original scene snapshot.
    pub fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        for (_, parent) in &mut self.roots {
            if let Some(parent) = parent { rebind_entity(entities, parent); }
        }
        for entity in self.external_targets.values_mut() {
            rebind_entity(entities, entity);
        }
    }
}
