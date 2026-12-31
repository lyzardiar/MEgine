use crate::{SceneAsset, format, record_keys::{occupied_document_ids, record_id}};
use me_ecs::{Component, Entity, LocalTransform, Resource, With, World, tilemap::Tilemap};
use std::collections::{HashMap, HashSet};

/// Runtime ownership and authored identity. SceneRecordId remains unique in the world.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct SceneInstance {
    pub generation: u64,
    pub local_id: u64,
}

#[derive(Resource, Default)]
pub(super) struct SceneInstanceSequence {
    generation: u64,
    last_record_id: u64,
}

pub(super) fn next_generation(world: &mut World) -> u64 {
    let mut sequence = world.get_resource_or_insert_with(SceneInstanceSequence::default);
    sequence.generation += 1;
    sequence.generation
}

pub(super) fn mark_main(world: &mut World, generation: u64) {
    crate::record_keys::assign_document_ids(world);
    // Preserve table row order when adding the ownership component moves entities.
    let batch: Vec<_> = world.query_filtered::<Entity, With<LocalTransform>>().iter(world)
        .map(|entity| (entity, SceneInstance { generation, local_id: record_id(world, entity) })).collect();
    world.insert_batch(batch);
}

/// In the preflight world, these are the entities that will be present after commit.
pub fn target_entities(world: &mut World) -> HashSet<Entity> {
    world.query_filtered::<Entity, With<LocalTransform>>().iter(world).collect()
}

pub(super) fn owned_entities(world: &mut World, owns: impl Fn(u64) -> bool) -> HashSet<Entity> {
    world.query::<(Entity, &SceneInstance)>().iter(world)
        .filter_map(|(entity, instance)| owns(instance.generation).then_some(entity)).collect()
}

pub(super) struct PreparedScene {
    scene: SceneAsset,
    tiles: Vec<Option<Tilemap>>,
    ids: Option<HashMap<u64, u64>>,
    last_record_id: u64,
}

impl PreparedScene {
    pub(super) fn new(world: &mut World, mut scene: SceneAsset, additive: bool) -> Result<Self, String> {
        let tiles = format::prepare_scene_records(&scene).map_err(|error| error.to_string())?;
        let (ids, last_record_id) = if additive {
            let (ids, last) = remap_record_keys(world, &mut scene);
            (Some(ids), last)
        } else { (None, 0) };
        Ok(Self { scene, tiles, ids, last_record_id })
    }

    pub(super) fn asset(&self) -> &SceneAsset { &self.scene }

    pub(super) fn spawn(&self, world: &mut World) -> HashMap<u64, Entity> {
        me_physics::set_physics_settings_2d(world, self.scene.physics_2d);
        me_physics::set_physics_settings_3d(world, self.scene.physics_3d);
        format::spawn_prepared_records(world, &self.scene.entities, self.scene.schema_version, None, None, None, self.ids.as_ref(), self.tiles.clone())
    }

    pub(super) fn append(self, world: &mut World, generation: u64) -> HashSet<Entity> {
        world.resource_mut::<SceneInstanceSequence>().last_record_id = self.last_record_id;
        let map = format::spawn_prepared_records(world, &self.scene.entities, self.scene.schema_version, None, None, None, self.ids.as_ref(), self.tiles);
        for record in &self.scene.entities {
            world.entity_mut(map[&record.stable_id]).insert(SceneInstance { generation, local_id: record.snapshot_record_id.unwrap_or(record.stable_id) });
        }
        map.into_values().collect()
    }

    pub(super) fn replace(self, world: &mut World) {
        format::restore_prepared_scene(world, &self.scene, self.tiles);
    }
}

fn remap_record_keys(world: &mut World, scene: &mut SceneAsset) -> (HashMap<u64, u64>, u64) {
    let mut occupied = occupied_document_ids(world);
    occupied.extend(target_entities(world).into_iter().map(|entity| record_id(world, entity)));
    let mut last = world.get_resource::<SceneInstanceSequence>().map_or(0, |sequence| sequence.last_record_id);
    let mut allocate = || {
        last += 1;
        while !occupied.insert(last) { last += 1; }
        last
    };
    let mut authored = HashMap::new();
    let ids = scene.entities.iter().map(|record| {
        let global = allocate();
        authored.insert(record.snapshot_record_id.unwrap_or(record.stable_id), global);
        (record.stable_id, global)
    }).collect();
    for record in &mut scene.entities {
        if let Some(particle) = &mut record.particle_system_2d {
            crate::particle_references::map_slots(particle, |_, id, missing| {
                let absent = !authored.contains_key(&id);
                Some((*authored.entry(id).or_insert_with(&mut allocate), missing || absent))
            });
        }
        if let Some(member) = record.sprite_skin_2d.as_mut().and_then(|skin| skin.shared_member.as_mut()) {
            member.group_root_id = *authored.entry(member.group_root_id).or_insert_with(&mut allocate);
        }
    }
    (ids, last)
}

pub(super) fn append_survivors(world: &mut World, scratch: &mut World, removed: &HashSet<Entity>) -> Result<(), String> {
    // Capture without assigning IDs or writing animation baselines back into the live world.
    let mut survivors = format::capture_scene(world, String::new(), |_, entity| entity.to_bits());
    survivors.entities.retain(|record| !removed.contains(&Entity::from_bits(record.stable_id)));
    for record in &mut survivors.entities {
        record.snapshot_record_id = Some(record_id(world, Entity::from_bits(record.stable_id)));
    }
    PreparedScene::new(world, survivors, false)?.spawn(scratch);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::SceneRecordId;

    #[test]
    fn marking_main_preserves_table_order() {
        let mut world = World::new();
        let ids = [41, 8, 27, 3, 92, 12, 31, 7];
        for id in ids { world.spawn((LocalTransform::IDENTITY, SceneRecordId(id))); }

        for generation in [1, 2] {
            mark_main(&mut world, generation);
            let instances: Vec<_> = world.query_filtered::<&SceneInstance, With<LocalTransform>>().iter(&world).copied().collect();
            assert_eq!(instances, ids.map(|local_id| SceneInstance { generation, local_id }));
        }
    }
}
