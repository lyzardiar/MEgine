//! Per-archetype hints for script snapshot reads. Setting a field to false
//! guarantees that the corresponding optional adapter reads would return no
//! value for every entity in this archetype. Never cache a component value here.
//! Adapter defaults allow every read, including synthetic or external data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptSnapshotAccess {
    pub rect: bool,
    pub canvas: bool,
    pub image: bool,
    pub text: bool,
    pub sprite: bool,
    pub drag_source: bool,
    pub drop_zone: bool,
    pub sorting_group: bool,
    pub canvas_group: bool,
    pub animation: bool,
    pub navigation: bool,
    pub slider: bool,
    pub toggle: bool,
    pub dropdown: bool,
    pub body_motion: bool,
    pub one_way: bool,
    pub collision_mask: bool,
    pub fixed_joint: bool,
    pub hinge_joint: bool,
    pub fixed_joint_3d: bool,
    pub hinge_joint_3d: bool,
}

impl ScriptSnapshotAccess {
    pub const ALL: Self = Self {
        rect: true,
        canvas: true,
        image: true,
        text: true,
        sprite: true,
        drag_source: true,
        drop_zone: true,
        sorting_group: true,
        canvas_group: true,
        animation: true,
        navigation: true,
        slider: true,
        toggle: true,
        dropdown: true,
        body_motion: true,
        one_way: true,
        collision_mask: true,
        fixed_joint: true,
        hinge_joint: true,
        fixed_joint_3d: true,
        hinge_joint_3d: true,
    };
}

#[cfg(test)]
mod tests {
    use super::super::{ScriptHostAdapter, staging::Snapshot};
    use super::ScriptSnapshotAccess;
    use me_ecs::{Entity, World, bevy_ecs::archetype::Archetype};
    use std::cell::Cell;

    #[derive(me_ecs::Component)]
    struct Caption(String);

    struct Probe(Cell<usize>);
    impl ScriptHostAdapter for Probe {
        fn snapshot_access(&self, world: &World, archetype: &Archetype) -> ScriptSnapshotAccess {
            ScriptSnapshotAccess {
                text: world
                    .component_id::<Caption>()
                    .is_some_and(|id| archetype.contains(id)),
                ..ScriptSnapshotAccess::ALL
            }
        }

        fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
            self.0.set(self.0.get() + 1);
            Some(
                &world
                    .get::<Caption>(entity)
                    .expect("no speculative reads")
                    .0,
            )
        }
    }

    struct Synthetic;
    impl ScriptHostAdapter for Synthetic {
        fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> {
            Some("virtual")
        }
    }

    #[test]
    fn snapshot_access_tracks_schema_changes_without_caching_component_values() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        for _ in 0..127 {
            world.spawn_empty();
        }
        let probe = Probe(Cell::new(0));
        let read = |world: &mut World, adapter: &dyn ScriptHostAdapter| {
            Snapshot::capture(world, adapter).entities[&entity]
                .text
                .clone()
        };
        assert_eq!(read(&mut world, &probe), None);
        world.entity_mut(entity).insert(Caption("A".into()));
        assert_eq!(read(&mut world, &probe).as_deref(), Some("A"));
        world.get_mut::<Caption>(entity).unwrap().0 = "B".into();
        assert_eq!(read(&mut world, &probe).as_deref(), Some("B"));
        world.entity_mut(entity).remove::<Caption>();
        assert_eq!(read(&mut world, &probe), None);
        assert_eq!(probe.0.get(), 2);
        assert_eq!(read(&mut world, &Synthetic).as_deref(), Some("virtual"));
    }
}
