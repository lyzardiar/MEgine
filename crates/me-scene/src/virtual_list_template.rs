//! Capture authored row components once and instantiate transient rows with local bindings.

use crate::{CanvasBindingError, EntityRecord, SceneActive, TransientSceneEntity, UiCanvas, UiVirtualList, VirtualListRowInstance};
use crate::format::{SCENE_SCHEMA_VERSION, SceneFormatError, authored_scene_entity, capture_entity_record, spawn_records};
use crate::prefab_instance::map_references;
use crate::record_keys::record_id;
use bevy_ecs::{prelude::*, world::WorldId};
use me_ecs::ParentEntity;
use std::collections::{HashMap, HashSet};

pub(crate) fn template_nodes(world: &World, root: Entity) -> Result<Vec<Entity>, CanvasBindingError> {
    let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
    // The first row can be captured before TransientSceneEntity is registered.
    if let Some(mut query) = world.try_query::<(Entity, &ParentEntity)>() {
        for (child, parent) in query.iter(world) {
            if world.get::<TransientSceneEntity>(child).is_none() { children.entry(parent.0).or_default().push(child); }
        }
    }
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    while let Some(entity) = stack.pop() {
        if !seen.insert(entity) { return Err(CanvasBindingError::VirtualListSelfContainment); }
        if nodes.len() == 128 { return Err(CanvasBindingError::VirtualListTemplateTooLarge); }
        if !authored_scene_entity(world, entity) { return Err(CanvasBindingError::InvalidTarget); }
        if world.get::<UiCanvas>(entity).is_some() { return Err(CanvasBindingError::VirtualListTemplateContainsCanvas); }
        if world.get::<UiVirtualList>(entity).is_some() { return Err(CanvasBindingError::VirtualListTemplateContainsList); }
        nodes.push(entity);
        if let Some(mut children) = children.remove(&entity) {
            me_base::sort::sort_unstable_by_key(&mut children, |&child| std::cmp::Reverse(crate::virtual_list_topology::order_key(world, child)));
            stack.extend(children);
        }
    }
    Ok(nodes)
}

/// Captured author components, ordered from the template root through its descendants.
#[derive(Clone, Debug)]
pub struct VirtualListTemplateSnapshot {
    world: WorldId,
    root: Entity,
    records: Vec<EntityRecord>,
    external: HashMap<u64, Entity>,
    external_ids: HashMap<u64, u64>,
}

impl VirtualListTemplateSnapshot {
    pub fn capture(world: &mut World, root: Entity) -> Result<Self, CanvasBindingError> {
        let nodes = template_nodes(world, root)?;
        let internal: HashSet<_> = nodes.iter().map(|entity| entity.to_bits()).collect();
        let mut records = Vec::with_capacity(nodes.len());
        let mut external = HashMap::new();
        let mut external_ids = HashMap::new();
        for entity in nodes {
            let mut record = capture_entity_record(world, entity).ok_or(CanvasBindingError::InvalidTarget)?;
            record.prefab_link = None;
            record.prefab_audio_tracked = false;
            if entity == root { record.parent_id = None; }
            map_references(&mut record, |_, id, missing| {
                if !missing && !internal.contains(&id)
                    && let Some(target) = Entity::try_from_bits(id).filter(|&target| authored_scene_entity(world, target))
                {
                    external.insert(id, target);
                    external_ids.insert(id, record_id(world, target));
                }
                Some((id, missing))
            });
            records.push(record);
        }
        Ok(Self { world: world.id(), root, records, external, external_ids })
    }

    /// Returns the row root followed by descendants in source preorder.
    pub fn spawn_row(&self, world: &mut World, content: Entity, instance: VirtualListRowInstance) -> Result<Vec<Entity>, SceneFormatError> {
        if self.world != world.id() || !authored_scene_entity(world, content) || !authored_scene_entity(world, instance.list_owner) {
            return Err(SceneFormatError::InvalidVirtualListRowTarget);
        }
        let spawned = spawn_records(world, &self.records, SCENE_SCHEMA_VERSION, None, Some(&self.external), Some(&self.external_ids), None)?;
        let nodes: Vec<_> = self.records.iter().map(|record| spawned[&record.stable_id]).collect();
        for &node in &nodes { world.entity_mut(node).insert(TransientSceneEntity); }
        let active = instance.bound_key.is_some() && instance.bound_index.is_some();
        world.entity_mut(spawned[&self.root.to_bits()]).insert((ParentEntity(content), SceneActive(active), instance));
        Ok(nodes)
    }
}
