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
            invocation.ops.push(StagedOp::MoveSibling(MoveSibling::new(entity, invocation.snapshot.siblings[&entity], index).unwrap()));
        }
        if reparent { world.entity_mut(b).insert(ParentEntity(q)); }
        else { assert!(world.despawn(b)); }
        host.commit(invocation, &mut world, &Adapter, None);
        assert_eq!([c, a, d].map(|entity| world.get::<SiblingIndex>(entity).unwrap().0), [0, 1, 3]);
        assert_eq!(world.get::<SiblingIndex>(b).map(|index| index.0), reparent.then_some(30));
        assert_eq!(canvas_sibling_order_revision(&world), 1);
        host.begin(&mut world, &Adapter, Some(a));
        let snapshot = host.finish().snapshot;
        assert_eq!(snapshot.siblings[&a].index, 1);
        assert_eq!(snapshot.siblings.get(&b).map(|position| (position.parent, position.index)), reparent.then_some((q, 1)));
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
    for step in 0..3 {
        if step == 1 { world.entity_mut(root).insert(SceneActive(true)); }
        if step == 2 { world.entity_mut(x).insert(ParentEntity(y)); }
        let snapshot = Snapshot::capture(&mut world, &Adapter);
        let mut state: SystemState<SceneHierarchy> = SystemState::new(&mut world);
        let reference = state.get(&world).unwrap();
        for (&entity, item) in &snapshot.entities {
            assert_eq!(item.active, reference.is_active(entity), "step {step}, {entity:?}");
        }
        assert_eq!(snapshot.children[&root][..2], [nested, no_transform]);
        assert!(snapshot.children[&root][2..].iter().eq(children.iter().rev()));
        assert_eq!(snapshot.siblings[&children[127]].index, 1);
        assert_eq!(snapshot.siblings[&children[0]].index, 128);
        for e in [nested, no_transform, orphan] { assert!(!snapshot.siblings.contains_key(&e)); }
        assert_eq!(snapshot.siblings.contains_key(&z), step != 2);
        assert_eq!(snapshot.entities[&z].active, step == 1);
        assert!(snapshot.entities[&orphan].active);
    }
}
