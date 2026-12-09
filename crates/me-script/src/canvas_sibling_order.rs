use crate::ScriptHostAdapter;
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, World, sibling_sort_key};
use std::collections::HashMap;

/// The order observed by Canvas views. Each view compares its own built revision.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct CanvasSiblingOrderRevision(u64);

pub fn canvas_sibling_order_revision(world: &World) -> u64 {
    world.get_resource::<CanvasSiblingOrderRevision>().map_or(0, |revision| revision.0)
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SiblingPosition {
    pub parent: Entity,
    pub index: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct MoveSibling {
    pub target: Entity,
    parent: Entity,
    index: i64,
}

impl MoveSibling {
    pub fn new(target: Entity, position: SiblingPosition, index: f64) -> Option<Self> {
        const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
        if index.abs() > MAX_SAFE_INTEGER || index.fract() != 0.0 { return None; }
        Some(Self { target, parent: position.parent, index: index as i64 })
    }

    pub fn commit(self, world: &mut World, adapter: &dyn ScriptHostAdapter) -> bool {
        if world.get::<LocalTransform>(self.target).is_none() || adapter.is_canvas(world, self.target)
            || world.get::<ParentEntity>(self.target).map(|parent| parent.0) != Some(self.parent)
            || !valid_canvas_parent(world, adapter, self.parent) { return false; }

        let mut query = world.query_filtered::<(Entity, &ParentEntity), me_ecs::With<LocalTransform>>();
        let mut siblings: Vec<_> = query.iter(world).filter_map(|(entity, parent)| (parent.0 == self.parent).then_some(entity)).collect();
        sort_siblings(world, &mut siblings);
        let Some(old_index) = siblings.iter().position(|&entity| entity == self.target) else { return false; };
        let index = self.index.clamp(0, (siblings.len() - 1) as i64) as usize;
        if old_index == index { return false; }

        siblings.remove(old_index);
        siblings.insert(index, self.target);
        for (index, entity) in siblings.into_iter().enumerate() {
            let index = SiblingIndex(index as u32);
            if world.get::<SiblingIndex>(entity) != Some(&index) { world.entity_mut(entity).insert(index); }
        }
        world.get_resource_or_init::<CanvasSiblingOrderRevision>().0 += 1;
        true
    }
}

pub(crate) fn snapshot_positions(world: &World, adapter: &dyn ScriptHostAdapter, entities: impl Iterator<Item = Entity>) -> HashMap<Entity, SiblingPosition> {
    let mut groups: HashMap<Entity, Vec<Entity>> = HashMap::new();
    for entity in entities {
        if let Some(parent) = world.get::<ParentEntity>(entity) { groups.entry(parent.0).or_default().push(entity); }
    }
    let mut positions = HashMap::new();
    for (parent, mut siblings) in groups {
        if !valid_canvas_parent(world, adapter, parent) { continue; }
        sort_siblings(world, &mut siblings);
        for (index, entity) in siblings.into_iter().enumerate() {
            if !adapter.is_canvas(world, entity) { positions.insert(entity, SiblingPosition { parent, index: index as u32 }); }
        }
    }
    positions
}

fn valid_canvas_parent(world: &World, adapter: &dyn ScriptHostAdapter, mut entity: Entity) -> bool {
    let mut under_canvas = false;
    for _ in 0..world.entities().len() {
        if world.get_entity(entity).is_err() { return false; }
        under_canvas |= adapter.is_canvas(world, entity);
        let Some(parent) = world.get::<ParentEntity>(entity) else { return under_canvas; };
        entity = parent.0;
    }
    false
}

fn sort_siblings(world: &World, siblings: &mut [Entity]) {
    siblings.sort_unstable_by_key(|&entity| sibling_sort_key(entity, world.get::<SiblingIndex>(entity), world.get::<SiblingOrdinal>(entity)));
}
