use bevy_ecs::prelude::*;
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_render::SpriteRenderer;
use std::collections::{HashMap, HashSet};

type HierarchyNode<'a> = (Entity, Option<&'a ParentEntity>, Option<&'a SiblingIndex>, Option<&'a SiblingOrdinal>, Option<&'a HierarchyOrder>, bool);
type HierarchyNodes = (Entity, Option<&'static ParentEntity>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>, Option<&'static HierarchyOrder>, Has<SpriteRenderer>);
type TopologyChanges = Or<(Added<LocalTransform>, Added<SpriteRenderer>, Changed<ParentEntity>, Changed<SiblingIndex>, Changed<SiblingOrdinal>)>;

pub(crate) fn sync_hierarchy_order(
    mut commands: Commands,
    nodes: Query<HierarchyNodes, With<LocalTransform>>,
    changed: Query<Entity, (With<LocalTransform>, TopologyChanges)>,
    mut removed_transforms: RemovedComponents<LocalTransform>,
    mut removed_parents: RemovedComponents<ParentEntity>,
    mut removed_siblings: RemovedComponents<SiblingIndex>,
    mut removed_ordinals: RemovedComponents<SiblingOrdinal>,
) {
    let removed = removed_transforms.read().count() + removed_parents.read().count()
        + removed_siblings.read().count() + removed_ordinals.read().count();
    if removed == 0 && changed.is_empty() { return; }
    for (entity, order) in changed_orders(nodes.iter()) {
        commands.entity(entity).insert(order);
    }
}

pub(crate) fn update_hierarchy_order(world: &mut World) {
    let updates = changed_orders(world.query_filtered::<HierarchyNodes, With<LocalTransform>>().iter(world));
    for (entity, order) in updates {
        world.entity_mut(entity).insert(order);
    }
}

pub(crate) fn scene_preorder(world: &mut World) -> Vec<Entity> {
    preorder(world.query_filtered::<HierarchyNodes, With<LocalTransform>>().iter(world), false).into_iter().map(|(entity, _, _, _)| entity).collect()
}

fn changed_orders<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>) -> Vec<(Entity, HierarchyOrder)> {
    preorder(nodes, true).into_iter().filter_map(|(entity, order, previous, sprite)| (sprite && previous != Some(order)).then_some((entity, order))).collect()
}

fn preorder<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>, sprites_only: bool) -> Vec<(Entity, HierarchyOrder, Option<HierarchyOrder>, bool)> {
    let mut nodes: Vec<_> = nodes.map(|(entity, parent, sibling, ordinal, order, sprite)| {
        (sibling_sort_key(entity, sibling, ordinal), entity, parent.map(|p| p.0), order.copied(), sprite)
    }).collect();
    if sprites_only && !nodes.iter().any(|node| node.4) { return Vec::new(); }
    nodes.sort_unstable_by_key(|node| node.0);
    let existing: HashMap<_, _> = nodes.iter().map(|&(_, entity, _, order, sprite)| (entity, (order, sprite))).collect();
    let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
    let mut stack = Vec::new();
    for &(_, entity, parent, _, _) in &nodes {
        if let Some(parent) = parent.filter(|p| existing.contains_key(p)) {
            children.entry(parent).or_default().push(entity);
        } else {
            stack.push(entity);
        }
    }
    stack.reverse();

    let mut seen = HashSet::with_capacity(nodes.len());
    let mut updates = Vec::new();
    // The second pass supplies deterministic order for records with cyclic parent links.
    for root in std::iter::once(None).chain(nodes.iter().map(|node| Some(node.1))) {
        if let Some(root) = root {
            if seen.contains(&root) { continue; }
            stack.push(root);
        }
        while let Some(entity) = stack.pop() {
            let order = HierarchyOrder(seen.len() as u32);
            if !seen.insert(entity) { continue; }
            let (previous, sprite) = existing[&entity];
            updates.push((entity, order, previous, sprite));
            if let Some(children) = children.remove(&entity) { stack.extend(children.into_iter().rev()); }
        }
        if seen.len() == nodes.len() { break; }
    }
    updates
}
