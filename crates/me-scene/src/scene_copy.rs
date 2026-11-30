use super::{TxError, rebind_entity};
use crate::format::{EntityRecord, SCENE_SCHEMA_VERSION, capture_scene_document, spawn_records};
use crate::{CanvasCameraBinding, CanvasEntityBinding, record_keys::SceneRecordId};
use bevy_ecs::{prelude::*, world::WorldId};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity};
use std::collections::{HashMap, HashSet};

/// A subtree plus the source-world identities of external Canvas targets.
#[derive(Clone, Debug)]
pub struct SceneSubtree {
    source_world: WorldId,
    records: Vec<EntityRecord>,
    external_targets: HashMap<u64, Entity>,
}

/// Capture a copyable subtree. The root is first and its source parent is removed.
pub fn capture_scene_subtree(world: &mut World, root: Entity) -> Option<SceneSubtree> {
    world.get::<LocalTransform>(root)?;
    let scene = capture_scene_document(world, "");
    let root_id = world.get::<SceneRecordId>(root)?.0;
    let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
    for record in &scene.entities {
        if let Some(parent) = record.parent_id {
            children.entry(parent).or_default().push(record.stable_id);
        }
    }
    let mut ids = HashSet::new();
    let mut stack = vec![root_id];
    while let Some(id) = stack.pop() {
        if ids.insert(id) && let Some(children) = children.remove(&id) {
            stack.extend(children);
        }
    }
    let mut records = Vec::with_capacity(ids.len());
    let mut external_ids = HashSet::new();
    for mut record in scene.entities.into_iter().filter(|record| ids.contains(&record.stable_id)) {
        if record.stable_id == root_id {
            record.parent_id = None;
        }
        if let Some(canvas) = record.ui_canvas
            && let CanvasCameraBinding::Entity(id) = canvas.camera_binding
        {
            external_ids.insert(id);
        }
        let scroll = record.ui_scroll_rect.map_or([CanvasEntityBinding::Unassigned; 2], |scroll| [scroll.viewport, scroll.content]);
        let text = record.ui_input_field.as_ref().map_or([CanvasEntityBinding::Unassigned; 2], |input| [input.text_entity, input.placeholder_entity]);
        external_ids.extend(scroll.into_iter().chain(text).filter_map(|binding| match binding {
            CanvasEntityBinding::Entity(id) => Some(id),
            _ => None,
        }));
        records.push(record);
    }
    let root_index = records.iter().position(|record| record.stable_id == root_id)?;
    records[..=root_index].rotate_right(1);
    let external_targets = world.query::<(Entity, &SceneRecordId)>().iter(world)
        .filter_map(|(entity, id)| (external_ids.contains(&id.0) && !ids.contains(&id.0)).then_some((id.0, entity))).collect();
    Some(SceneSubtree { source_world: world.id(), records, external_targets })
}

impl SceneSubtree {
    pub(super) fn len(&self) -> usize { self.records.len() }

    pub(super) fn spawn(&self, world: &mut World, parent: Option<Entity>, root_offset: [f32; 3]) -> Result<Vec<Entity>, TxError> {
        if let Some(parent) = parent && world.get_entity(parent).is_err() {
            return Err(TxError::UnknownEntity(parent.to_bits()));
        }
        let external = (self.source_world == world.id()).then_some(&self.external_targets);
        let entities = spawn_records(world, &self.records, SCENE_SCHEMA_VERSION, Some(Vec3::from_array(root_offset)), external);
        let created: Vec<_> = self.records.iter().map(|record| entities[&record.stable_id]).collect();
        if let Some(parent) = parent {
            world.entity_mut(created[0]).insert(ParentEntity(parent));
            crate::hierarchy::update_hierarchy_order(world);
        }
        Ok(created)
    }

    /// Update source handles using the map from restoring the original scene snapshot.
    pub fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        for entity in self.external_targets.values_mut() {
            rebind_entity(entities, entity);
        }
    }
}
