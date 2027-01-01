//! Per-archetype hints for script snapshot reads. Setting a field to false
//! guarantees that the corresponding optional adapter reads would return no
//! value for every entity in this archetype. Never cache a component value here.
//! Adapter defaults allow every read, including synthetic or external data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptSnapshotAccess {
    pub rect: bool,
    pub canvas: bool,
    pub image: bool,
    pub button: bool,
    pub mesh_renderer: bool,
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
    pub input_field: bool,
    pub progress_bar: bool,
    pub body_motion: bool,
    pub one_way: bool,
    pub collision_mask: bool,
    pub fixed_joint: bool,
    pub hinge_joint: bool,
    pub distance_joint_2d: bool,
    pub spring_joint_2d: bool,
    pub prismatic_joint_2d: bool,
    pub fixed_joint_3d: bool,
    pub hinge_joint_3d: bool,
    pub distance_joint_3d: bool,
    pub spring_joint_3d: bool,
    pub prismatic_joint_3d: bool,
    pub configurable_joint_3d: bool,
    pub animator_state_3d: bool,
}

impl ScriptSnapshotAccess {
    pub const ALL: Self = Self {
        rect: true,
        canvas: true,
        image: true,
        button: true,
        mesh_renderer: true,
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
        input_field: true,
        progress_bar: true,
        body_motion: true,
        one_way: true,
        collision_mask: true,
        fixed_joint: true,
        hinge_joint: true,
        distance_joint_2d: true,
        spring_joint_2d: true,
        prismatic_joint_2d: true,
        fixed_joint_3d: true,
        hinge_joint_3d: true,
        distance_joint_3d: true,
        spring_joint_3d: true,
        prismatic_joint_3d: true,
        configurable_joint_3d: true,
        animator_state_3d: true,
    };
}

#[cfg(test)]
mod tests {
    use super::super::{ScriptHostAdapter, staging::{HostBridge, Snapshot, StagedOp}};
    use super::ScriptSnapshotAccess;
    use crate::ScriptBodyMassProperties2D;
    use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneActive, World, bevy_ecs::archetype::Archetype};
    use std::{cell::Cell, rc::Rc};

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
    const MASS_SAMPLE: ScriptBodyMassProperties2D = ScriptBodyMassProperties2D {
        mass: 2.0, local_center_of_mass: [0.0; 2], world_center_of_mass: [1.0, 2.0], inertia: 3.0,
    };

    #[derive(Default)]
    struct MassReadProbe {
        available: Cell<bool>,
        checks: Cell<usize>,
        reads: Cell<usize>,
    }

    impl ScriptHostAdapter for MassReadProbe {
        fn snapshot_may_have_body_mass_properties_2d(&self, _world: &World) -> bool {
            self.checks.set(self.checks.get() + 1);
            self.available.get()
        }

        fn get_body_mass_properties_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMassProperties2D> {
            self.reads.set(self.reads.get() + 1);
            self.available.get().then_some(MASS_SAMPLE)
        }
    }

    struct Names;
    impl ScriptHostAdapter for Names {
        fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
            world.get::<Caption>(entity).map(|caption| caption.0.as_str())
        }
    }
    impl ScriptHostAdapter for Synthetic {
        fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> {
            Some("virtual")
        }

        fn get_body_mass_properties_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMassProperties2D> {
            Some(MASS_SAMPLE)
        }
    }

    #[test]
    fn captured_identity_forwards_adapter_resource_reads() {
        #[derive(me_ecs::Resource)]
        struct Identity(Entity, String, u64);
        struct Adapter;
        impl ScriptHostAdapter for Adapter {
            fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
                let identity = world.resource::<Identity>();
                (entity == identity.0).then_some(identity.1.as_str())
            }

            fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> {
                let identity = world.resource::<Identity>();
                (entity == identity.0).then_some(identity.2)
            }
        }

        let mut world = World::new();
        let target = world.spawn_empty().id();
        let other = world.spawn_empty().id();
        world.insert_resource(Identity(target, "external".into(), 45));
        let snapshot = Snapshot::capture(&mut world, &Adapter);
        assert_eq!(snapshot.find_entity_by_name("external"), Some(target));
        assert_eq!(snapshot.entities[&target].stable_id, Some(45));
        assert_eq!(snapshot.entities[&other].stable_id, None);
    }

    #[test]
    fn snapshot_mass_properties_skips_empty_publication_and_refreshes_on_capture() {
        let mut world = World::new();
        let body = world.spawn_empty().id();
        for _ in 0..127 { world.spawn(LocalTransform::IDENTITY); }
        let probe = MassReadProbe::default();
        let mut host = HostBridge::default();
        for (index, available) in [false, true, false].into_iter().enumerate() {
            probe.available.set(available);
            host.begin(&mut world, &probe, Some(body));
            let capture = host.finish();
            assert!(capture.snapshot.entities[&body].body_mass_properties == available.then_some(MASS_SAMPLE));
            assert_eq!(probe.checks.get(), index + 1);
            let captured = capture.snapshot.entities.len();
            assert!(captured >= 128);
            assert_eq!(probe.reads.replace(0), if available { captured } else { 0 });
            drop(capture);
            host.invalidate_snapshot();
        }
        assert!(Snapshot::capture(&mut world, &Synthetic).entities[&body].body_mass_properties == Some(MASS_SAMPLE));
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

    #[test]
    fn recycled_name_index_updates_winners_and_shares_committed_state() {
        let mut world = World::new();
        let a = world.spawn((Caption("shared".into()), HierarchyOrder(2), LocalTransform::default())).id();
        let b = world.spawn((Caption("shared".into()), HierarchyOrder(1), SceneActive(false))).id();
        let removed = world.spawn(Caption("removed".into())).id();
        let retained = world.spawn(Caption("retained".into())).id();
        let mut host = HostBridge::default();

        host.begin(&mut world, &Names, Some(a));
        let mut first = host.finish();
        assert_eq!(first.snapshot.find_entity_by_name("shared"), Some(b));
        assert!(!first.snapshot.is_active(b));
        let shared = Rc::clone(first.snapshot.entities[&a].name.as_ref().unwrap());
        assert!(Rc::ptr_eq(&shared, first.snapshot.entities[&b].name.as_ref().unwrap()));
        first.ops.push(StagedOp::Position(a, [1.0, 2.0, 3.0]));
        host.commit(first, &mut world, &Names, None);

        host.begin(&mut world, &Names, Some(b));
        let second = host.finish();
        assert_eq!(second.snapshot.find_entity_by_name("shared"), Some(b));
        assert_eq!(second.snapshot.entities[&a].transform.unwrap().translation, [1.0, 2.0, 3.0]);
        drop(second);
        host.invalidate_snapshot();

        world.entity_mut(a).insert(HierarchyOrder(1));
        assert!(world.despawn(removed));
        host.begin(&mut world, &Names, Some(b));
        let third = host.finish();
        let expected = [a, b].into_iter().min_by_key(|entity| entity.to_bits());
        assert_eq!(third.snapshot.find_entity_by_name("shared"), expected);
        assert_eq!(third.snapshot.find_entity_by_name("removed"), None);
        assert!(Rc::ptr_eq(&shared, third.snapshot.entities[&a].name.as_ref().unwrap()));
        drop(third);
        host.invalidate_snapshot();

        world.get_mut::<Caption>(a).unwrap().0 = "renamed".into();
        assert!(world.despawn(b));
        host.begin(&mut world, &Names, Some(a));
        let last = host.finish();
        assert_eq!(last.snapshot.find_entity_by_name("shared"), None);
        assert_eq!(last.snapshot.find_entity_by_name("renamed"), Some(a));
        assert_eq!(last.snapshot.find_entity_by_name("retained"), Some(retained));
        assert_eq!(last.snapshot.node_info(a).unwrap().name, "renamed");
        assert!(!last.snapshot.entities.contains_key(&b));
    }
}
