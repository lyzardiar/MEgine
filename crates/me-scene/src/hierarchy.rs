use bevy_ecs::{prelude::*, system::RunSystemOnce};
use me_ecs::{HierarchyBuckets, HierarchyOrder, LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_ecs::tilemap::Tilemap;
use me_render::{SortingGroup, SpriteRenderer};
use me_vfx::ParticleSystem2D;
use std::collections::{HashMap, HashSet};

type HierarchyNode<'a> = (Entity, Option<&'a ParentEntity>, Option<&'a SiblingIndex>, Option<&'a SiblingOrdinal>, Option<&'a HierarchyOrder>, bool);
type QueriedNode<'a> = (Entity, Option<&'a ParentEntity>, Option<&'a SiblingIndex>, Option<&'a SiblingOrdinal>, Option<&'a HierarchyOrder>, bool, bool, bool, bool);
type HierarchyNodes = (Entity, Option<&'static ParentEntity>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>, Option<&'static HierarchyOrder>, Has<SpriteRenderer>, Has<ParticleSystem2D>, Has<SortingGroup>, Has<Tilemap>);
pub(crate) type SceneNodes = Or<(With<LocalTransform>, With<Tilemap>)>;
type TopologyChanges = Or<(Added<LocalTransform>, Added<SpriteRenderer>, Added<ParticleSystem2D>, Added<SortingGroup>, Added<Tilemap>, Changed<ParentEntity>, Changed<SiblingIndex>, Changed<SiblingOrdinal>)>;

pub(crate) fn sync_hierarchy_order(
    mut commands: Commands,
    nodes: Query<HierarchyNodes, SceneNodes>,
    changed: Query<Entity, (SceneNodes, TopologyChanges)>,
    mut buckets: Option<ResMut<HierarchyBuckets>>,
    stale: Query<Entity, (With<HierarchyOrder>, Without<LocalTransform>, Without<Tilemap>)>,
    mut removed_transforms: RemovedComponents<LocalTransform>,
    mut removed_parents: RemovedComponents<ParentEntity>,
    mut removed_siblings: RemovedComponents<SiblingIndex>,
    mut removed_ordinals: RemovedComponents<SiblingOrdinal>,
    mut removed_sprites: RemovedComponents<SpriteRenderer>,
    mut removed_particles: RemovedComponents<ParticleSystem2D>,
    mut removed_groups: RemovedComponents<SortingGroup>,
    mut removed_tilemaps: RemovedComponents<Tilemap>,
) {
    let removed_links = removed_transforms.read().count() + removed_parents.read().count();
    if removed_links != 0 && let Some(buckets) = buckets.as_mut() { buckets.mark_topology_dirty(); }
    let removed = removed_links + removed_siblings.read().count() + removed_ordinals.read().count() + removed_sprites.read().count()
        + removed_particles.read().count() + removed_groups.read().count() + removed_tilemaps.read().count();
    if removed == 0 && changed.is_empty() { return; }
    for (entity, order) in changed_orders(nodes.iter().map(hierarchy_node)) {
        let mut entity = commands.entity(entity);
        if let Some(order) = order { entity.insert(order); } else { entity.remove::<HierarchyOrder>(); }
    }
    for entity in &stale { commands.entity(entity).remove::<HierarchyOrder>(); }
}

pub(crate) fn sync_transaction(world: &mut World) {
    update_hierarchy_order(world);
    world.init_resource::<HierarchyBuckets>();
    world.resource_mut::<HierarchyBuckets>().mark_topology_dirty();
    world.run_system_once(me_ecs::propagate_transforms_system).expect("propagate committed scene transforms");
}

pub(crate) fn update_hierarchy_order(world: &mut World) {
    let updates = changed_orders(world.query_filtered::<HierarchyNodes, SceneNodes>().iter(world).map(hierarchy_node));
    for (entity, order) in updates {
        let mut entity = world.entity_mut(entity);
        if let Some(order) = order { entity.insert(order); } else { entity.remove::<HierarchyOrder>(); }
    }
    let stale: Vec<_> = world.query_filtered::<Entity, (With<HierarchyOrder>, Without<LocalTransform>, Without<Tilemap>)>().iter(world).collect();
    for entity in stale { world.entity_mut(entity).remove::<HierarchyOrder>(); }
}

/// Scene entities in parent-before-descendant order, using the same sibling key as rendering.
pub fn scene_preorder(world: &mut World) -> Vec<Entity> {
    preorder(world.query_filtered::<HierarchyNodes, SceneNodes>().iter(world).map(hierarchy_node), false).into_iter().map(|(entity, _, _, _)| entity).collect()
}

fn hierarchy_node((entity, parent, sibling, ordinal, order, sprite, particle, group, tilemap): QueriedNode<'_>) -> HierarchyNode<'_> {
    (entity, parent, sibling, ordinal, order, sprite || particle || group || tilemap)
}

fn changed_orders<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>) -> Vec<(Entity, Option<HierarchyOrder>)> {
    preorder(nodes, true).into_iter().filter_map(|(entity, order, previous, controlled)| {
        let order = controlled.then_some(order);
        (previous != order).then_some((entity, order))
    }).collect()
}

fn preorder<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>, orders_only: bool) -> Vec<(Entity, HierarchyOrder, Option<HierarchyOrder>, bool)> {
    let mut nodes: Vec<_> = nodes.map(|(entity, parent, sibling, ordinal, order, controlled)| {
        (sibling_sort_key(entity, sibling, ordinal), entity, parent.map(|p| p.0), order.copied(), controlled)
    }).collect();
    if orders_only && !nodes.iter().any(|node| node.3.is_some() || node.4) { return Vec::new(); }
    nodes.sort_unstable_by_key(|node| node.0);
    let existing: HashMap<_, _> = nodes.iter().map(|&(_, entity, _, order, controlled)| (entity, (order, controlled))).collect();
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
            let (previous, controlled) = existing[&entity];
            updates.push((entity, order, previous, controlled));
            if let Some(children) = children.remove(&entity) { stack.extend(children.into_iter().rev()); }
        }
        if seen.len() == nodes.len() { break; }
    }
    updates
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::{App, PhysicsFixedUpdate, Stage};
    use me_ecs::WorldTransform;
    use me_vfx::{ParticlePlugin2D, ParticleRuntime2D, initialize_particle_simulation_2d};

    #[test]
    fn particle_preorder_refreshes_between_fixed_steps() {
        let mut app = App::new();
        app.add_plugin(crate::ScenePlugin).add_plugin(ParticlePlugin2D);
        let root = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let mut spawn = |index| app.world.spawn((ParticleSystem2D::default(), ParentEntity(root), SiblingIndex(index), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let first_created = spawn(9);
        let last_created = spawn(1);
        app.tick_edit_only();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        let order = |app: &App| app.world.resource::<ParticleRuntime2D>().simulation().emitters().map(|emitter| emitter.key).collect::<Vec<_>>();
        assert_eq!(order(&app), [last_created.to_bits(), first_created.to_bits()]);
        app.add_systems(Stage::FixedUpdate, (move |mut siblings: Query<&mut SiblingIndex>| siblings.get_mut(first_created).unwrap().0 = 0).before(PhysicsFixedUpdate));
        app.tick_fixed_once();
        assert_eq!(order(&app), [first_created.to_bits(), last_created.to_bits()]);
    }
}
