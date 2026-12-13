use crate::{physics_2d, state::EditorState};
use me_base::{Quat, Vec3};
use me_ecs::{HierarchyOrder, LocalTransform};
use me_physics::{Collider2D, ColliderShape2D, OneWayPlatform2D, PhysicsEventKind::{Enter, Exit},
    PhysicsEvents2D, PhysicsWorld2D, RigidBody2D, TilemapCollider2D};

#[test]
fn one_way_sensor_repair_and_undo_drive_rotated_crossings() {
    for repair in [false, true] {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let platform = app.world.spawn((
            HierarchyOrder(0),
            LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE),
            Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [2.0, 0.2] }, is_sensor: true, restitution: 0.0, ..Default::default() },
            TilemapCollider2D { enabled: false, is_sensor: true, ..Default::default() },
            OneWayPlatform2D::default(),
        )).id();
        state.select_entity(Some(platform), &app);
        assert!(physics_2d::handle_command("P2OneWayConvertSolidBtn", &mut state, &mut app));
        assert!(!super::sensor(&app.world, platform));
        assert!(app.world.get::<TilemapCollider2D>(platform).unwrap().is_sensor);
        assert!(state.undo(&mut app).is_some());
        assert!(super::sensor(&app.world, platform));
        if repair { assert!(state.redo(&mut app).is_some()); }

        let [front, back] = [(-1.0, -0.8, 3.0), (1.0, 0.8, -3.0)].map(|(x, y, vx)| {
            app.world.spawn((HierarchyOrder(1), LocalTransform::from_translation(Vec3::new(x, y, 0.0)),
                RigidBody2D { gravity_scale: 0.0, linear_velocity: [vx, 0.0], lock_rotation: true, ..Default::default() },
                Collider2D { shape: ColliderShape2D::Ball { radius: 0.2 }, restitution: 0.0, ..Default::default() })).id()
        });
        let (mut contacts, mut front_triggers, mut back_triggers) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..45 {
            app.tick_fixed_once();
            let events = app.world.resource::<PhysicsEvents2D>();
            for contact in &events.collisions {
                assert_eq!((contact.entity_a, contact.entity_b), (platform, front));
                assert!(contact.normal_a_to_b.x < -0.99);
                contacts.push(contact.kind);
            }
            for trigger in &events.triggers {
                assert_eq!(trigger.sensor, platform);
                if trigger.other == front { front_triggers.push(trigger.kind); }
                else { assert_eq!(trigger.other, back); back_triggers.push(trigger.kind); }
            }
        }
        let x = |entity| app.world.get::<LocalTransform>(entity).unwrap().translation[0];
        assert!(x(back) < -1.0);
        assert_eq!(app.world.resource::<PhysicsWorld2D>().one_way_platform_has_active_hooks(platform), repair);
        if repair {
            assert_eq!(contacts, [Enter]);
            assert!((x(front) + 0.4).abs() < 0.02);
            assert!(front_triggers.is_empty() && back_triggers.is_empty());
        } else {
            assert!(contacts.is_empty());
            assert!(x(front) > 1.0);
            assert_eq!(front_triggers, [Enter, Exit]);
            assert_eq!(back_triggers, [Enter, Exit]);
        }
    }
}
