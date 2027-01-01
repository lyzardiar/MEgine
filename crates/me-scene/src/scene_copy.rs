use super::{TxError, rebind_entity};
use crate::format::{EntityRecord, SCENE_SCHEMA_VERSION, SceneFormatError, capture_selection_records, spawn_records, validate_line_renderers, validate_timeline_curves};
use crate::sprite_parts_2d::references as groups;
use crate::{AnimationTarget2D, CanvasEntityBinding, prefab_instance::{allocate_instance_ids, copy_prefab_links, is_linked_root}, record_keys::{assign_document_ids, record_id}};
use bevy_ecs::{prelude::*, world::WorldId};
use me_base::Vec3;
use me_render::SceneEntityBinding;
use me_ecs::{LocalTransform, ParentEntity};
use me_physics::SerializedBodyBinding;
use me_script::model::ScriptEntityRef;
use std::collections::{HashMap, HashSet};

#[path = "cut_animation.rs"]
mod cut_animation;

#[derive(Clone, Debug)]
struct GroupPaste {
    ids: HashMap<u64, u64>,
    isolated: Vec<u64>,
}

#[cfg(test)]
#[path = "scene_copy_tests.rs"]
mod tests;

/// One clipboard transaction, with a shared reference map for all selected hierarchies.
#[derive(Clone, Debug)]
pub struct SceneSubtree {
    source_world: Option<WorldId>,
    cut: Option<cut_animation::CutAnimation>,
    detached_pose: Option<LocalTransform>,
    records: Vec<EntityRecord>,
    roots: Vec<(usize, Option<Entity>)>,
    external_targets: HashMap<u64, Entity>,
    // Preserve the authored ID of an external binding target if it cannot be resolved on paste.
    external_binding_ids: HashMap<u64, u64>,
    group_roots: HashMap<u64, Entity>,
    group_paste: Option<Box<GroupPaste>>,
    static_flags: HashMap<u64, crate::SceneStaticFlags>,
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
    let mut group_roots = HashMap::new();
    let mut static_flags = HashMap::new();
    for (index, record) in records.iter_mut().enumerate() {
        if let Some(&flags) = world.get::<crate::SceneStaticFlags>(order[index]) {
            static_flags.insert(record.stable_id, flags);
        }
        if let Some(id) = groups::root_id(record)
            && let Some(parent) = record.parent_id.and_then(Entity::try_from_bits)
            && let Some(root) = groups::ancestor(world, parent, id)
            && !ids.contains(&root.to_bits())
        {
            group_roots.insert(id, root);
        }
        if record.parent_id.is_none_or(|parent| !ids.contains(&parent)) {
            roots.push((index, record.parent_id.map(Entity::from_bits)));
            record.parent_id = None;
        }
        if let Some(animation) = &record.animation_player_2d {
            for binding in &animation.bindings {
                if let AnimationTarget2D::Entity(id) = binding.target && !ids.contains(&id) {
                    let target = Entity::from_bits(id);
                    external_targets.insert(id, target);
                    external_binding_ids.insert(id, record_id(world, target));
                }
            }
        }
        let scroll = record.ui_scroll_rect.map_or([CanvasEntityBinding::Unassigned; 2], |scroll| [scroll.viewport, scroll.content]);
        let list = record.ui_virtual_list.as_ref().map(|list| [list.scroll_rect, list.row_template]);
        let text = record.ui_input_field.as_ref().map_or([CanvasEntityBinding::Unassigned; 2], |input| [input.text_entity, input.placeholder_entity]);
        let canvas = record.ui_canvas.map(|canvas| [canvas.camera_binding, canvas.first_selected]);
        let navigation = record.ui_navigation.map(|navigation| navigation.bindings());
        let slider = record.ui_slider.as_ref().map(|slider| slider.bindings());
        let scrollbar = record.ui_scrollbar.as_ref().map(|scrollbar| scrollbar.bindings());
        let progress_bar = record.ui_progress_bar.as_ref().map(|bar| bar.bindings());
        let toggle = record.ui_toggle.as_ref().map(|toggle| toggle.bindings());
        let dropdown = record.ui_dropdown.as_ref().map(|dropdown| dropdown.bindings());
        let drag = record.ui_drag_source.as_ref().map(|source| [Some(source.preview_entity), source.on_drag_event.target().copied()]);
        let drop_zone = record.ui_drop_zone.as_ref().map(|zone| [Some(zone.target_graphic), zone.on_drop_event.target().copied()]);
        let drag_targets = drag.into_iter().chain(drop_zone).flatten().flatten();
        let trigger_targets = record.ui_event_trigger.iter().flat_map(|trigger| crate::CanvasTriggerKind::ALL.into_iter()
            .flat_map(|kind| trigger.bindings(kind).iter().map(|row| row.target)));
        for binding in scroll.into_iter().chain(list.into_iter().flatten()).chain(text).chain(canvas.into_iter().flatten()).chain(navigation.into_iter().flatten())
            .chain(slider.into_iter().flatten()).chain(scrollbar.into_iter().flatten()).chain(progress_bar.into_iter().flatten()).chain(toggle.into_iter().flatten()).chain(dropdown.into_iter().flatten()).chain(trigger_targets).chain(drag_targets)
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
        let joints = record.fixed_joint_2d.as_ref().map(|joint| joint.connected_body)
            .into_iter().chain(record.hinge_joint_2d.as_ref().map(|joint| joint.connected_body))
            .chain(record.distance_joint_2d.as_ref().map(|joint| joint.connected_body))
            .chain(record.spring_joint_2d.as_ref().map(|joint| joint.connected_body))
            .chain(record.prismatic_joint_2d.as_ref().map(|joint| joint.connected_body))
            .chain(record.fixed_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.hinge_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.distance_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.spring_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.prismatic_joint_3d.as_ref().map(|joint| joint.connected_body))
            .chain(record.configurable_joint_3d.as_ref().map(|joint| joint.connected_body));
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
        for reference in record.scripts.iter().flat_map(|slot| &slot.fields).flat_map(|field| field.value.entity_refs()) {
            if let ScriptEntityRef::Entity(id) = *reference
                && !ids.contains(&id) && let Some(target) = Entity::try_from_bits(id)
            {
                external_targets.insert(id, target);
                external_binding_ids.insert(id, record_id(world, target));
            }
        }
    }
    if roots.is_empty() { return None; }
    // The source (or its ancestors) may be gone by the time the user chooses Paste.
    // UI anchors and Grid-local tilemaps retain their own placement rules.
    let detached_pose = if roots.len() == 1
        && world.get::<ParentEntity>(order[roots[0].0]).is_some()
        && records[roots[0].0].rect_transform.is_none()
        && records[roots[0].0].tilemap.is_none()
    {
        Some(crate::transaction::reparent_local_preserving_world(world, order[roots[0].0], None).ok()?)
    } else { None };
    Some(SceneSubtree { source_world: Some(world.id()), cut: None, detached_pose, records, roots, external_targets, external_binding_ids, group_roots, group_paste: None, static_flags })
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
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spawn_runtime_copy(mut self, world: &mut World, parent: Option<Entity>, name: Option<String>, sibling: u32) -> Result<Vec<Entity>, TxError> {
        if let Some(name) = name { self.rename_root(name); }
        self.place_hierarchy_root(sibling, false);
        self.prepare_paste(world, parent, 0)?;
        self.spawn(world, parent, [0.0; 3])
    }

    /// Preserve original parents for Duplicate. An explicit paste parent overrides every root.
    pub fn capture_selection(world: &mut World, selection: &[Entity]) -> Option<Self> {
        let order = crate::selected_subtrees(world, selection);
        let mut tree = capture(world, &order)?;
        if tree.roots.len() > 1 {
            let priority: HashMap<_, _> = selection.iter().enumerate().map(|(i, &e)| (e, i)).collect();
            me_base::sort::sort_by_key(&mut tree.roots, |&(i, _)| priority.get(&order[i]).copied());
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
        self.detach_source_scene();
    }

    /// Original handles in root-first order. They may be stale after the source scene changes.
    pub fn source_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.records.iter().map(|record| Entity::from_bits(record.stable_id))
    }

    pub fn has_skinning_3d(&self) -> bool { self.records.iter().any(|record| record.skinned_mesh_3d.is_some()) }
    pub fn has_constant_force_2d(&self) -> bool { self.records.iter().any(|record| record.constant_force_2d.is_some()) }

    /// Check the same record constraints as a same-world paste before a destructive cut.
    pub fn validate_for_paste(&self) -> Result<(), SceneFormatError> {
        crate::format::prepare_spawn_records(&self.records).map(|_| ())
    }

    pub fn rename_root(&mut self, name: String) {
        let root = &mut self.records[0];
        if root.name != name && let Some(link) = &mut root.prefab_link {
            link.overridden_fields.insert("name".into());
        }
        root.name = name;
    }

    /// A new document can reuse the same ECS World and the same authored record IDs.
    /// Keep internal links and missing-reference IDs, but never recover external targets there.
    pub fn detach_source_scene(&mut self) {
        self.source_world = None;
        self.finish_cut();
        self.external_targets.clear();
        self.group_roots.clear();
    }

    /// Change only the root of a clipboard clone. Child and duplicate operations use local TRS.
    pub fn place_hierarchy_root(&mut self, sibling: u32, at_scene_root: bool) {
        let root = &mut self.records[0];
        root.sibling_index = sibling;
        if at_scene_root && let Some(pose) = self.detached_pose {
            // Root translation and sibling order are placement fields. Rotation and scale
            // must be marked as overrides or reconciliation reverts them on the next open.
            if let Some(link) = &mut root.prefab_link {
                if root.rotation != pose.rotation { link.overridden_fields.insert("transform.rotation".into()); }
                if root.scale != pose.scale { link.overridden_fields.insert("transform.scale".into()); }
            }
            root.translation = pose.translation;
            root.rotation = pose.rotation;
            root.scale = pose.scale;
        }
    }

    pub(super) fn len(&self) -> usize { self.records.len() }

    // Only the owned transaction copy is prepared. Keep its actual destination IDs for Redo.
    pub(super) fn prepare_paste(&mut self, world: &mut World, parent: Option<Entity>, first_spawn: usize) -> Result<(), TxError> {
        self.prepare_cut_paste(world, first_spawn);
        if !self.records.iter().any(|row| groups::root_id(row).is_some()) { return Ok(()); }
        self.validate_paste(world, parent)?;
        let ids = allocate_instance_ids(world, &self.records);
        let by_document: HashMap<_, _> = self.records.iter().map(|row| (row.snapshot_record_id.unwrap_or(row.stable_id), ids[&row.stable_id])).collect();
        let same_world = self.source_world == Some(world.id());
        let mut attachments: HashMap<_, _> = self.roots.iter().map(|&(i, old)| (self.records[i].stable_id, parent.or(old.filter(|_| same_world)))).collect();
        let mut isolated = HashMap::new();
        let mut occupied = None;
        let mut next = 1;
        for row in &mut self.records {
            // Selection records are in parent-first order. All descendants share their root's attachment.
            if let Some(parent_id) = row.parent_id { attachments.insert(row.stable_id, attachments[&parent_id]); }
            let Some(member) = row.sprite_skin_2d.as_mut().and_then(|skin| skin.shared_member.as_mut()) else { continue; };
            let id = member.group_root_id;
            if let Some(&mapped) = by_document.get(&id) {
                member.group_root_id = mapped;
            } else if same_world && let Some(&original) = self.group_roots.get(&id)
                && attachments[&row.stable_id].and_then(|parent| groups::ancestor(world, parent, id)) == Some(original)
            {
                continue;
            } else {
                let used = occupied.get_or_insert_with(|| {
                    let mut used = crate::record_keys::occupied_document_ids(world);
                    used.extend(ids.values().copied());
                    used
                });
                member.group_root_id = *isolated.entry(id).or_insert_with(|| {
                    while next == id || !used.insert(next) { next += 1; }
                    next
                });
            }
        }
        self.group_paste = Some(Box::new(GroupPaste { ids, isolated: isolated.into_values().collect() }));
        Ok(())
    }

    pub(super) fn validate_paste(&self, world: &World, parent: Option<Entity>) -> Result<(), TxError> {
        validate_line_renderers(&self.records)?;
        validate_timeline_curves(&self.records)?;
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
        let fresh;
        let ids = if let Some(plan) = &self.group_paste {
            let occupied = crate::record_keys::occupied_document_ids(world);
            if let Some(&id) = plan.ids.values().chain(&plan.isolated).find(|id| occupied.contains(*id)) {
                return Err(SceneFormatError::DuplicateEntityId(id).into());
            }
            Some(&plan.ids)
        } else {
            fresh = self.records.iter().any(is_linked_root).then(|| allocate_instance_ids(world, &self.records));
            fresh.as_ref()
        };
        let entities = spawn_records(world, &self.records, SCENE_SCHEMA_VERSION, offset, external, Some(&self.external_binding_ids), ids)?;
        if particle_bindings || self.records.iter().any(|record| record.lod_group.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some()) { assign_document_ids(world); }
        if particle_bindings {
            let ids = self.records.iter().map(|record| (record.snapshot_record_id.unwrap_or(record.stable_id), record_id(world, entities[&record.stable_id]))).collect();
            crate::particle_references::remap_live(world, entities.values().copied(), &ids);
        }
        copy_prefab_links(world, &self.records, &entities);
        for (&source_id, &flags) in &self.static_flags {
            if let Some(&entity) = entities.get(&source_id) {
                world.entity_mut(entity).insert(flags);
            }
        }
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
        if let Some(cut) = &mut self.cut { cut.rebind(entities); }
        for (_, parent) in &mut self.roots {
            if let Some(parent) = parent { rebind_entity(entities, parent); }
        }
        for entity in self.external_targets.values_mut().chain(self.group_roots.values_mut()) {
            rebind_entity(entities, entity);
        }
    }
}
