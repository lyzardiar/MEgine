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
