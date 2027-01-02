use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_physics::{Collider2D, Collider3D, RigidBody3D, TilemapCollider2D};
use me_render::{CameraStack2D, LineRenderer2D, SortingGroup, SpriteMask2D, SpriteRenderer, TrailRenderer2D};
use me_ecs::tilemap::Tilemap;
use me_vfx::{ParticleSystem2D, ParticleSystem3D};
use std::collections::{HashMap, HashSet};

/// Monotonic counter bumped when scene hierarchy topology or sibling order changes.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HierarchyOrderRevision(pub u64);

impl HierarchyOrderRevision {
    #[inline]
    pub(crate) fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}

/// Returns true if any non-empty archetype currently contains component `T`.
#[inline]
pub(crate) fn has_live_component<T: Component>(world: &World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

/// Cycle-safe hierarchy active check matching `me_ecs::SceneHierarchy::is_active`.
/// Uses Floyd's tortoise-and-hare cycle detection: O(depth) time, O(1) memory, zero allocations.
pub(crate) fn is_hierarchy_active(world: &World, mut entity: Entity) -> bool {
    if world.get_entity(entity).is_err() { return false; }
    if world.get::<SceneActive>(entity).is_some_and(|flag| !flag.0) { return false; }
    let Some(mut parent) = world.get::<ParentEntity>(entity).map(|p| p.0) else { return true };
    let mut hare = Some(parent);
    loop {
        if let Some(h) = hare {
            hare = if world.get_entity(h).is_ok() {
                if world.get::<SceneActive>(h).is_some_and(|flag| !flag.0) { return false; }
                match world.get::<ParentEntity>(h).map(|p| p.0) {
                    Some(p2) if world.get_entity(p2).is_ok() => {
                        if world.get::<SceneActive>(p2).is_some_and(|flag| !flag.0) { return false; }
                        world.get::<ParentEntity>(p2).map(|p| p.0)
                    }
                    _ => None,
                }
            } else {
                None
            };
            if hare == Some(entity) { return false; }
        }
        entity = parent;
        if world.get_entity(entity).is_err() { return true; }
        if world.get::<SceneActive>(entity).is_some_and(|flag| !flag.0) { return false; }
        let Some(next_parent) = world.get::<ParentEntity>(entity).map(|p| p.0) else { return true };
        parent = next_parent;
    }
}

type HierarchyNode<'a> = (Entity, Option<&'a ParentEntity>, Option<&'a SiblingIndex>, Option<&'a SiblingOrdinal>, Option<&'a HierarchyOrder>, bool);
type QueriedNode<'a> = (Entity, Option<&'a ParentEntity>, Option<&'a SiblingIndex>, Option<&'a SiblingOrdinal>, Option<&'a HierarchyOrder>, bool, bool, bool, bool, bool, bool, bool, bool, bool, (bool, bool, bool, bool, bool, bool));
type HierarchyNodes = (Entity, Option<&'static ParentEntity>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>, Option<&'static HierarchyOrder>, Has<SpriteRenderer>, Has<SpriteMask2D>, Has<ParticleSystem2D>, Has<RigidBody3D>, Has<Collider3D>, Has<Collider2D>, Has<TilemapCollider2D>, Has<me_audio::AudioListener>, Has<CameraStack2D>, (Has<SortingGroup>, Has<Tilemap>, Has<TrailRenderer2D>, Has<ParticleSystem3D>, Has<LineRenderer2D>, Has<crate::animation_2d::AnimationPlayer2D>));
type HierarchyFilter = Or<(With<LocalTransform>, With<Tilemap>)>;
type TopologyChanges = Or<(Added<SortingGroup>, Added<Tilemap>, Or<(Added<TrailRenderer2D>, Added<LineRenderer2D>, Added<crate::animation_2d::AnimationPlayer2D>)>, Added<LocalTransform>, Added<SpriteRenderer>, Added<SpriteMask2D>, Or<(Added<ParticleSystem2D>, Added<ParticleSystem3D>)>, Added<RigidBody3D>, Added<Collider3D>, Added<Collider2D>, Added<TilemapCollider2D>, Or<(Added<CameraStack2D>, Added<me_audio::AudioListener>)>, Changed<ParentEntity>, Changed<SiblingIndex>, Changed<SiblingOrdinal>)>;

pub(crate) fn sync_hierarchy_order(
    mut commands: Commands,
    nodes: Query<HierarchyNodes, HierarchyFilter>,
    changed: Query<Entity, (HierarchyFilter, TopologyChanges)>,
    mut removed_transforms: RemovedComponents<LocalTransform>,
    mut removed_parents: RemovedComponents<ParentEntity>,
    mut removed_siblings: RemovedComponents<SiblingIndex>,
    mut removed_ordinals: RemovedComponents<SiblingOrdinal>,
    mut removed_groups: RemovedComponents<SortingGroup>,
    stale: Query<Entity, (With<HierarchyOrder>, Without<LocalTransform>, Without<Tilemap>)>,
    mut removed_tilemaps: RemovedComponents<Tilemap>,
    mut revision: Option<ResMut<HierarchyOrderRevision>>,
) {
    let removed = removed_transforms.read().count() + removed_parents.read().count()
        + removed_siblings.read().count() + removed_ordinals.read().count() + removed_tilemaps.read().count() + removed_groups.read().count();
    if removed == 0 && changed.is_empty() { return; }
    if let Some(ref mut rev) = revision { rev.bump(); }
    for entity in &stale { commands.entity(entity).remove::<HierarchyOrder>(); }
    if !nodes.iter().map(hierarchy_node).any(|n| n.5 || n.4.is_some()) { return; }
    for (entity, order) in changed_orders(nodes.iter().map(hierarchy_node)) {
        if let Some(order) = order { commands.entity(entity).insert(order); } else { commands.entity(entity).remove::<HierarchyOrder>(); }
    }
}

pub(crate) fn refresh_group_order(world: &mut World, force: bool) {
    if !force && !has_live_component::<SortingGroup>(world) { return; }
    update_hierarchy_order(world);
    if let Some(mut rev) = world.get_resource_mut::<HierarchyOrderRevision>() { rev.bump(); }
    world.get_resource_or_init::<me_ecs::HierarchyBuckets>().mark_topology_dirty();
    world.run_system_once(me_ecs::propagate_transforms_system).expect("sorting group transaction transform propagation");
}

fn any_ordered_component(world: &World) -> bool {
    has_live_component::<HierarchyOrder>(world)
        || has_live_component::<SpriteRenderer>(world)
        || has_live_component::<SpriteMask2D>(world)
        || has_live_component::<ParticleSystem2D>(world)
        || has_live_component::<RigidBody3D>(world)
        || has_live_component::<Collider3D>(world)
        || has_live_component::<Collider2D>(world)
        || has_live_component::<TilemapCollider2D>(world)
        || has_live_component::<me_audio::AudioListener>(world)
        || has_live_component::<CameraStack2D>(world)
        || has_live_component::<SortingGroup>(world)
        || has_live_component::<Tilemap>(world)
        || has_live_component::<TrailRenderer2D>(world)
        || has_live_component::<ParticleSystem3D>(world)
        || has_live_component::<LineRenderer2D>(world)
        || has_live_component::<crate::animation_2d::AnimationPlayer2D>(world)
}

/// Hashes live ancestor chains for `entities` to detect immediate reparenting/reordering
/// in any stage without waiting for `PostUpdate`. Returns `None` on cycles or depth overflow.
pub(crate) fn preorder_ancestor_hash(world: &World, entities: &[Entity]) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for &start in entities {
        let mut current = start;
        let mut depth = 0usize;
        loop {
            if depth >= 256 {
                return None;
            }
            depth += 1;
            current.to_bits().hash(&mut hasher);
            world.get::<LocalTransform>(current).is_some().hash(&mut hasher);
            world.get::<Tilemap>(current).is_some().hash(&mut hasher);
            world.get::<SiblingIndex>(current).map(|s| s.0).hash(&mut hasher);
            world.get::<SiblingOrdinal>(current).map(|s| s.0).hash(&mut hasher);
            let parent = world.get::<ParentEntity>(current).map(|p| p.0);
            parent.map(Entity::to_bits).hash(&mut hasher);
            match parent {
                Some(p) if world.get_entity(p).is_ok() => current = p,
                _ => break,
            }
        }
        0xff_u8.hash(&mut hasher);
    }
    Some(hasher.finish())
}

pub(crate) fn update_hierarchy_order(world: &mut World) {
    if !any_ordered_component(world) { return; }
    let updates = changed_orders(world.query_filtered::<HierarchyNodes, HierarchyFilter>().iter(world).map(hierarchy_node));
    let changed = !updates.is_empty();
    for (entity, order) in updates {
        if let Some(order) = order { world.entity_mut(entity).insert(order); } else { world.entity_mut(entity).remove::<HierarchyOrder>(); }
    }
    if changed && let Some(mut rev) = world.get_resource_mut::<HierarchyOrderRevision>() {
        rev.bump();
    }
}

pub fn scene_preorder(world: &mut World) -> Vec<Entity> {
    preorder(world.query_filtered::<HierarchyNodes, HierarchyFilter>().iter(world).map(hierarchy_node), false).into_iter().map(|(entity, _, _, _)| entity).collect()
}

/// Return the selected authored hierarchies once, parents before children, even if the selection overlaps.
pub fn selected_subtrees(world: &mut World, selection: &[Entity]) -> Vec<Entity> {
    if selection.is_empty() || selection.iter().any(|&e| !crate::format::authored_scene_entity(world, e)) { return Vec::new(); }
    let mut included: HashSet<_> = selection.iter().copied().collect();
    scene_preorder(world).into_iter().filter(|&e| {
        included.contains(&e) || (crate::format::authored_scene_entity(world, e)
            && world.get::<ParentEntity>(e).is_some_and(|p| included.contains(&p.0)) && included.insert(e))
    }).collect()
}

fn hierarchy_node((entity, parent, sibling, ordinal, order, sprite, mask, particle, body, collider, collider_2d, tilemap_collider, listener, camera_stack, (group, tilemap, trail, particle_3d, line, anim_player)): QueriedNode<'_>) -> HierarchyNode<'_> {
    (entity, parent, sibling, ordinal, order, sprite || mask || particle || body || collider || collider_2d || tilemap_collider || listener || camera_stack || group || tilemap || trail || particle_3d || line || anim_player)
}

fn changed_orders<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>) -> Vec<(Entity, Option<HierarchyOrder>)> {
    preorder(nodes, true).into_iter().filter_map(|(entity, order, previous, needs_order)| {
        let next = needs_order.then_some(order);
        (previous != next).then_some((entity, next))
    }).collect()
}

fn preorder<'a>(nodes: impl Iterator<Item = HierarchyNode<'a>>, ordered_only: bool) -> Vec<(Entity, HierarchyOrder, Option<HierarchyOrder>, bool)> {
    let mut nodes: Vec<_> = nodes.map(|(entity, parent, sibling, ordinal, order, needs_order)| {
        (sibling_sort_key(entity, sibling, ordinal), entity, parent.map(|p| p.0), order.copied(), needs_order)
    }).collect();
    if ordered_only && !nodes.iter().any(|node| node.4 || node.3.is_some()) { return Vec::new(); }
    me_base::sort::sort_unstable_by_key(&mut nodes, |node| node.0);
    let existing: HashMap<_, _> = nodes.iter().map(|&(_, entity, _, order, needs_order)| (entity, (order, needs_order))).collect();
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
            let (previous, needs_order) = existing[&entity];
            updates.push((entity, order, previous, needs_order));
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
    use me_ecs::{SceneActive, WorldTransform};
    use me_vfx::{ParticleRuntime2D, ParticleRuntime3D, initialize_particle_simulation_2d, initialize_particle_simulation_3d, reset_particle_simulation_3d};

    #[test]
    fn camera_stack_bases_get_scene_preorder_on_add_and_reorder() {
        let mut app = App::new();
        app.add_plugin(crate::ScenePlugin);
        let root = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(0))).id();
        let other = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(1), CameraStack2D::default())).id();
        let child = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SiblingIndex(99))).id();
        app.tick_edit_only();
        assert_eq!(app.world.get::<HierarchyOrder>(other), Some(&HierarchyOrder(2)));
        assert!(app.world.get::<HierarchyOrder>(child).is_none());

        app.world.entity_mut(child).insert(CameraStack2D::default());
        app.tick_edit_only();
        assert_eq!(app.world.get::<HierarchyOrder>(child), Some(&HierarchyOrder(1)));

        app.world.get_mut::<SiblingIndex>(root).unwrap().0 = 2;
        app.tick_edit_only();
        assert_eq!(app.world.get::<HierarchyOrder>(other), Some(&HierarchyOrder(0)));
        assert_eq!(app.world.get::<HierarchyOrder>(child), Some(&HierarchyOrder(2)));
    }

    #[test]
    fn physics_3d_preorder_uses_authored_sibling_order() {
        let mut app = App::new();
        app.add_plugin(crate::ScenePlugin);
        let root = app.world.spawn(LocalTransform::IDENTITY).id();
        let later = app.world.spawn((Collider3D::default(), ParentEntity(root), SiblingIndex(9))).id();
        let earlier = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SiblingIndex(1))).id();
        update_hierarchy_order(&mut app.world);
        assert_eq!(app.world.get::<HierarchyOrder>(later), Some(&HierarchyOrder(2)));
        assert!(app.world.get::<HierarchyOrder>(earlier).is_none());

        app.world.entity_mut(earlier).insert(RigidBody3D::default());
        app.tick_edit_only();
        assert_eq!(app.world.get::<HierarchyOrder>(earlier), Some(&HierarchyOrder(1)));
    }

    #[test]
    fn particle_preorder_refreshes_between_fixed_steps() {
        let mut app = App::new();
        app.add_plugin(crate::ScenePlugin).add_plugin(crate::SceneParticlePlugin2D);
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

    #[test]
    fn particle_3d_samples_after_script_physics_and_events() {
        use me_script::{ScriptFixedUpdate, ScriptPhysicsEvents};
        let mut app = App::new();
        app.add_plugin(crate::ScenePlugin).add_plugin(crate::SceneParticlePlugin2D).add_plugin(crate::SceneParticlePlugin3D);
        let root = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let config = ParticleSystem3D { rate_per_second: 60.0, ..Default::default() };
        let mut spawn = |index| app.world.spawn((config.clone(), ParentEntity(root), SiblingIndex(index), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let first_created = spawn(9);
        let last_created = spawn(1);
        app.add_systems(Stage::FixedUpdate, (move |mut transforms: Query<&mut LocalTransform>| {
            transforms.get_mut(root).unwrap().translation[0] += 1.0;
        }).in_set(ScriptFixedUpdate).before(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, (move |mut transforms: Query<&mut LocalTransform>| {
            transforms.get_mut(root).unwrap().translation[0] *= 2.0;
        }).in_set(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, (move |mut transforms: Query<&mut LocalTransform>, mut siblings: Query<&mut SiblingIndex>| {
            transforms.get_mut(root).unwrap().translation[0] += 3.0;
            siblings.get_mut(first_created).unwrap().0 = 0;
        }).in_set(ScriptPhysicsEvents).after(PhysicsFixedUpdate).after(me_app::ParticleFixedUpdate2D));
        app.tick_edit_only();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        initialize_particle_simulation_3d(&mut app.world).unwrap();
        let samples = |app: &App| app.world.resource::<ParticleRuntime3D>().simulation().quads()
            .map(|particle| (particle.emitter_key, particle.ordinal, particle.center.x)).collect::<Vec<_>>();
        assert!(samples(&app).is_empty());
        app.tick_fixed_once();
        assert_eq!(samples(&app), [(first_created.to_bits(), 0, 5.0), (last_created.to_bits(), 0, 5.0)]);
        app.tick_fixed_once();
        assert_eq!(samples(&app), [(first_created.to_bits(), 0, 5.0), (first_created.to_bits(), 1, 15.0),
            (last_created.to_bits(), 0, 5.0), (last_created.to_bits(), 1, 15.0)]);
        app.world.entity_mut(root).insert(SceneActive(false));
        app.tick_fixed_once();
        assert!(samples(&app).is_empty());
        reset_particle_simulation_3d(&mut app.world);
        app.tick_fixed_once();
        assert!(!app.world.contains_resource::<ParticleRuntime3D>());
    }
}
