use me_ecs::{Resource, bevy_ecs};

/// Project collision filter rows indexed by the collider's scene layer.
/// Both rows of a pair must allow the pair. Spatial queries use their own masks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
pub struct PhysicsLayerMatrix {
    pub layers_2d: [u32; 32],
    pub layers_3d: [u32; 32],
}

impl Default for PhysicsLayerMatrix {
    fn default() -> Self { Self { layers_2d: [u32::MAX; 32], layers_3d: [u32::MAX; 32] } }
}

#[cfg(all(test, feature = "physics-2d", feature = "physics-3d"))]
#[test]
fn layer_matrix_filters_triggers_independently_of_dimension_and_spatial_queries() {
    use crate::{Collider2D, Collider3D, PhysicsEventKind::{Enter, Exit}, PhysicsEvents2D, PhysicsEvents3D, PhysicsPlugin,
        PhysicsWorld2D, PhysicsWorld3D, QueryFilter2D, QueryFilter3D, SceneLayer, TriggerEvent2D, TriggerEvent3D};
    use me_app::App;
    use me_base::{Vec2, Vec3};

    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let sensor = app.world.spawn((SceneLayer(31), Collider2D { is_sensor: true, collision_mask: 1 << 7, ..Default::default() },
        Collider3D { is_sensor: true, collision_mask: 1 << 7, ..Default::default() })).id();
    let other = app.world.spawn((SceneLayer(7), Collider2D { collision_mask: 1 << 31, ..Default::default() },
        Collider3D { collision_mask: 1 << 31, ..Default::default() })).id();
    for (enable_2d, enable_3d, event_2d, event_3d) in [
        (false, true, None, Some(Enter)),
        (true, false, Some(Enter), Some(Exit)),
        (false, false, Some(Exit), None),
        (true, true, Some(Enter), Some(Enter)),
        (true, true, None, None),
    ] {
        let mut matrix = PhysicsLayerMatrix::default();
        for (allow, rows) in [(enable_2d, &mut matrix.layers_2d), (enable_3d, &mut matrix.layers_3d)] {
            if !allow { rows[31] &= !(1 << 7); rows[7] &= !(1 << 31); }
        }
        app.world.insert_resource(matrix);
        app.tick_fixed_once();
        let events_2d = app.world.resource::<PhysicsEvents2D>();
        let events_3d = app.world.resource::<PhysicsEvents3D>();
        assert_eq!(events_2d.triggers.as_slice(), event_2d.map(|kind| TriggerEvent2D { kind, sensor, other }).as_slice());
        assert_eq!(events_3d.triggers.as_slice(), event_3d.map(|kind| TriggerEvent3D { kind, sensor, other }).as_slice());
        assert!(events_2d.collisions.is_empty() && events_3d.collisions.is_empty());
        let filter_2d = QueryFilter2D { layer_mask: 1 << 31, include_sensors: true, ..Default::default() };
        let filter_3d = QueryFilter3D { layer_mask: 1 << 31, include_sensors: true, ..Default::default() };
        assert_eq!(app.world.resource::<PhysicsWorld2D>().intersect_point(Vec2::ZERO, filter_2d), [sensor]);
        assert_eq!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::ZERO, filter_3d), [sensor]);
    }

    app.world.get_mut::<Collider2D>(sensor).unwrap().collision_mask = 0;
    app.world.get_mut::<Collider3D>(sensor).unwrap().collision_mask = 0;
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<PhysicsEvents2D>().triggers, [TriggerEvent2D { kind: Exit, sensor, other }]);
    assert_eq!(app.world.resource::<PhysicsEvents3D>().triggers, [TriggerEvent3D { kind: Exit, sensor, other }]);
}
