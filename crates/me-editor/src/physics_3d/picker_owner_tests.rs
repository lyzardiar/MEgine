use super::*;
use me_physics::{BodyKind, ColliderShape3D};
use me_scene::TransactionLog;

fn command(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None));
}

#[test]
fn physics_3d_shape_picker_preserves_material_and_undoes_default_geometry() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let before = Collider3D {
        is_sensor: true,
        friction: 0.77,
        offset: [0.25, 0.5, -0.1],
        ..Default::default()
    };
    let entity = app.world.spawn(before).id();
    state.select_entity(Some(entity), &app);
    let cases = [
        ("ColShape_Box", ColliderShape3D::Ball { radius: 1.3 }, Collider3D::default().shape),
        (
            "ColShape_Sphere",
            ColliderShape3D::CapsuleX {
                half_height: 0.9,
                radius: 0.1,
            },
            ColliderShape3D::Ball { radius: 0.5 },
        ),
        (
            "ColShape_Capsule",
            ColliderShape3D::Cuboid {
                half_extents: me_base::Vec3::new(3.0, 2.0, 1.0),
            },
            ColliderShape3D::CapsuleY {
                half_height: 0.5,
                radius: 0.35,
            },
        ),
    ];
    for (id, original, replacement) in cases {
        app.world.get_mut::<Collider3D>(entity).unwrap().shape = original;
        command("ColShapePickBtn", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::ColliderShapePick);
        command(id, &mut state, &mut app);
        assert_eq!(
            app.world.get::<Collider3D>(entity),
            Some(&Collider3D {
                shape: replacement,
                ..before
            })
        );
        command(id, &mut state, &mut app);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        state.close_menus();
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<Collider3D>(entity), Some(&Collider3D { shape: original, ..before }));
    }
    let custom = ColliderShape3D::CapsuleZ {
        half_height: 2.6,
        radius: 0.7,
    };
    app.world.get_mut::<Collider3D>(entity).unwrap().shape = custom;
    command("ColShapePickBtn", &mut state, &mut app);
    command("ColShape_Capsule", &mut state, &mut app);
    assert_eq!(app.world.get::<Collider3D>(entity).unwrap().shape, custom);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn physics_3d_body_picker_changes_only_kind_and_restores_prior_value() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn(RigidBody3D::default()).id();
    state.select_entity(Some(owner), &app);
    for (id, original, expected) in [
        ("RbKind_Fixed", BodyKind::Dynamic, BodyKind::Fixed),
        ("RbKind_Kinematic", BodyKind::Fixed, BodyKind::KinematicPosition),
        ("RbKind_Dynamic", BodyKind::KinematicPosition, BodyKind::Dynamic),
    ] {
        let before = RigidBody3D {
            kind: original,
            linear_damping: 0.375,
            gravity_scale: 2.2,
            ..Default::default()
        };
        *app.world.get_mut::<RigidBody3D>(owner).unwrap() = before;
        command("RbKindPickBtn", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::BodyKindPick);
        command(id, &mut state, &mut app);
        assert_eq!(app.world.get::<RigidBody3D>(owner), Some(&RigidBody3D { kind: expected, ..before }));
        command(id, &mut state, &mut app);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        state.close_menus();
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<RigidBody3D>(owner), Some(&before));
    }
}

#[test]
fn physics_3d_pickers_revalidate_object_lock_and_owner_before_mutation() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let a = app.world.spawn((Collider3D::default(), RigidBody3D::default())).id();
    let b = app.world.spawn((Collider3D::default(), RigidBody3D::default())).id();
    for (picker, id) in [("ColShapePickBtn", "ColShape_Sphere"), ("RbKindPickBtn", "RbKind_Fixed")] {
        state.select_entity(Some(a), &app);
        command(picker, &mut state, &mut app);
        state.locked_entities.insert(a.to_bits());
        command(id, &mut state, &mut app);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
        state.locked_entities.remove(&a.to_bits());
        state.select_entity(Some(b), &app);
        assert_eq!(state.open_menu, OpenMenu::None);
        command(id, &mut state, &mut app);
        for owner in [a, b] {
            assert_eq!(app.world.get::<Collider3D>(owner), Some(&Collider3D::default()));
            assert_eq!(app.world.get::<RigidBody3D>(owner), Some(&RigidBody3D::default()));
        }
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    }
}
