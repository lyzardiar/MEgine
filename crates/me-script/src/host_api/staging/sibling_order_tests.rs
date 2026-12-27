use super::*;
use me_ecs::{ParentEntity, SiblingIndex};

#[derive(me_ecs::Component)]
struct Canvas;

struct Adapter;

impl ScriptHostAdapter for Adapter {
    fn is_canvas(&self, world: &World, entity: Entity) -> bool { world.get::<Canvas>(entity).is_some() }
}

#[test]
fn canvas_sibling_order_drops_removed_or_reparented_targets_and_reclamps_remaining_writes() {
    for reparent in [false, true] {
        let mut world = World::new();
        let canvas = world.spawn(Canvas).id();
        let p = world.spawn(ParentEntity(canvas)).id();
        let q = world.spawn(ParentEntity(canvas)).id();
        let mut child = |parent, key| world.spawn((LocalTransform::default(), ParentEntity(parent), SiblingIndex(key))).id();
        let (a, b, c, d) = (child(p, 10), child(p, 30), child(p, 70), child(q, 3));
        let mut host = HostBridge::default();
        host.begin(&mut world, &Adapter, Some(a));
        let mut invocation = host.finish();
        for (entity, index) in [(b, 0.), (a, 2.)] {
            invocation.ops.push(StagedOp::MoveSibling(MoveSibling::new(entity, invocation.snapshot.sibling_position(entity).unwrap(), index).unwrap()));
        }
        if reparent { world.entity_mut(b).insert(ParentEntity(q)); }
        else { assert!(world.despawn(b)); }
        host.commit(invocation, &mut world, &Adapter, None);
        assert_eq!([c, a, d].map(|entity| world.get::<SiblingIndex>(entity).unwrap().0), [0, 1, 3]);
        assert_eq!(world.get::<SiblingIndex>(b).map(|index| index.0), reparent.then_some(30));
        assert_eq!(canvas_sibling_order_revision(&world), 1);
        host.begin(&mut world, &Adapter, Some(a));
        let snapshot = host.finish().snapshot;
        assert_eq!(snapshot.sibling_position(a).unwrap().index, 1);
        assert_eq!(snapshot.sibling_position(b).map(|position| (position.parent, position.index)), reparent.then_some((q, 1)));
    }
}

#[test]
fn canvas_sibling_order_matches_scene_activation_and_order_for_irregular_trees() {
    use me_ecs::{SceneHierarchy, SiblingOrdinal};
    let mut world = World::new();
    let root = world.spawn((Canvas, SceneActive(false))).id();
    let nested = world.spawn((Canvas, ParentEntity(root), LocalTransform::default(), SiblingIndex(0))).id();
    let no_transform = world.spawn((ParentEntity(root), SiblingIndex(1))).id();
    let children: Vec<_> = (0..128).rev().map(|i| {
        world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(2), SiblingOrdinal(i))).id()
    }).collect();
    let x = world.spawn((ParentEntity(nested), LocalTransform::default())).id();
    let y = world.spawn((ParentEntity(x), Canvas)).id();
    let z = world.spawn((ParentEntity(y), LocalTransform::default())).id();
    let dangling = world.spawn_empty().id();
    let other = world.spawn((Canvas, ParentEntity(dangling))).id();
    let orphan = world.spawn((ParentEntity(other), LocalTransform::default())).id();
    assert!(world.despawn(dangling));
    let mut host = HostBridge::default();
    for step in 0..3 {
        if step == 1 { world.entity_mut(root).insert(SceneActive(true)); }
        if step == 2 { world.entity_mut(x).insert(ParentEntity(y)); }
        host.invalidate_snapshot();
        host.begin(&mut world, &Adapter, Some(root));
        let snapshot = host.finish().snapshot;
        let mut state: SystemState<SceneHierarchy> = SystemState::new(&mut world);
        let reference = state.get(&world).unwrap();
        for &entity in snapshot.entities.keys() {
            assert_eq!(snapshot.is_active(entity), reference.is_active(entity), "step {step}, {entity:?}");
        }
        assert!(!snapshot.is_active(dangling));
        assert!(!snapshot.hierarchy.is_materialized());
        let root_children = snapshot.node_info(root).unwrap().children;
        assert!(snapshot.hierarchy.is_materialized());
        assert_eq!(root_children[..2], [nested, no_transform]);
        assert!(root_children[2..].iter().eq(children.iter().rev()));
        assert_eq!(snapshot.sibling_position(children[127]).unwrap().index, 1);
        assert_eq!(snapshot.sibling_position(children[0]).unwrap().index, 128);
        for e in [nested, no_transform, orphan] { assert!(snapshot.sibling_position(e).is_none()); }
        assert_eq!(snapshot.sibling_position(z).is_some(), step != 2);
        assert_eq!(snapshot.is_active(z), step == 1);
        assert!(snapshot.is_active(orphan));
    }
}

#[test]
fn canvas_sibling_order_lazy_reads_use_captured_links_and_positions() {
    let mut world = World::new();
    let root = world.spawn((Canvas, SceneActive(false))).id();
    let a = world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(1))).id();
    let b = world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(2))).id();
    let mut host = HostBridge::default();
    host.begin(&mut world, &Adapter, Some(a));
    let old = host.finish().snapshot;

    world.get_mut::<SceneActive>(root).unwrap().0 = true;
    world.get_mut::<SiblingIndex>(b).unwrap().0 = 0;
    assert!(!old.is_active(a));
    assert!(!old.hierarchy.is_materialized());
    assert_eq!(old.sibling_position(b).unwrap().index, 1);
    assert_eq!(old.node_info(root).unwrap().children, [a, b]);

    host.invalidate_snapshot();
    host.begin(&mut world, &Adapter, Some(a));
    let fresh = host.finish().snapshot;
    assert!(fresh.is_active(a));
    assert!(!fresh.hierarchy.is_materialized());
    assert_eq!(fresh.node_info(root).unwrap().children, [b, a]);
    assert_eq!(fresh.sibling_position(b).unwrap().index, 0);
    assert_eq!(old.node_info(root).unwrap().children, [a, b]);
}

#[test]
fn canvas_sibling_order_preserves_capture_membership_after_transform_commit() {
    let mut world = World::new();
    let root = world.spawn(Canvas).id();
    let a = world.spawn((ParentEntity(root), SiblingIndex(1))).id();
    let b = world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(2))).id();
    let mut host = HostBridge::default();
    host.begin(&mut world, &Adapter, Some(a));
    let mut invocation = host.finish();
    invocation.ops.push(StagedOp::Position(a, [1., 2., 3.]));
    world.entity_mut(a).insert(LocalTransform::default());
    host.commit(invocation, &mut world, &Adapter, None);

    host.begin(&mut world, &Adapter, Some(a));
    let snapshot = host.finish().snapshot;
    assert!(snapshot.entities[&a].transform.is_some());
    assert!(!snapshot.hierarchy.is_materialized());
    assert!(snapshot.sibling_position(a).is_none());
    assert_eq!(snapshot.sibling_position(b).unwrap().index, 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn canvas_sibling_order_snapshot_equality_ignores_index_initialization() {
    let mut world = World::new();
    let root = world.spawn(Canvas).id();
    let a = world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(1))).id();
    let b = world.spawn((ParentEntity(root), LocalTransform::default(), SiblingIndex(2))).id();

    let initialized = Snapshot::capture(&mut world, &Adapter);
    assert_eq!(initialized.sibling_position(a).unwrap().index, 0);
    let right = Snapshot::capture(&mut world, &Adapter);
    assert!(!right.hierarchy.is_materialized());
    assert!(initialized == right);
    assert!(right.hierarchy.is_materialized());
    let left = Snapshot::capture(&mut world, &Adapter);
    assert!(!left.hierarchy.is_materialized());
    assert!(left == initialized);
    assert!(left.hierarchy.is_materialized());

    world.get_mut::<SiblingIndex>(b).unwrap().0 = 3;
    assert!(initialized == Snapshot::capture(&mut world, &Adapter));
    world.get_mut::<SiblingIndex>(b).unwrap().0 = 0;
    assert!(initialized != Snapshot::capture(&mut world, &Adapter));
}
