use super::*;
use me_physics::{
    BuoyancyEffector2D, CompositeCollider2D, FixedJoint2D, HingeJoint2D, OneWayPlatform2D, RelativeJoint2D, RigidBodyInterpolation2D,
    RuntimeBodyBinding,
};
use me_scene::{NavAgent3D, NavMeshLink3D, NavMeshSurface3D, TransactionLog};
use me_ui::UiRect;

struct Editor {
    state: EditorState,
    app: App,
}

impl Editor {
    fn new() -> Self {
        Self {
            app: crate::build_editor_app(true),
            state: EditorState::default(),
        }
    }

    fn select(&mut self, entity: Entity) {
        self.state.select_entity(Some(entity), &self.app);
    }

    fn press(&mut self, id: &str) {
        assert!(
            crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None),
            "{id}"
        );
    }

    fn pick(&mut self, picker: &str, id: &str) {
        self.press(picker);
        assert_eq!(self.state.canvas_picker.as_deref(), Some(picker));
        assert!(item_enabled(&picker_entries(picker).unwrap(), id));
        self.press(id);
        self.state.close_menus();
    }

    fn history(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }

    fn undo(&mut self) {
        assert!(self.state.undo(&mut self.app).is_some());
    }
}

fn item_enabled(items: &[MenuEntry], id: &str) -> bool {
    items
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Item { id: key, enabled, .. } if key == id => Some(*enabled),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing menu entry {id}"))
}

#[test]
fn nav_component_menu_checks_lock_and_live_owner_before_committing() {
    let mut ed = Editor::new();
    let selected = ed.app.world.spawn(LocalTransform::default()).id();
    let inspected = ed.app.world.spawn(LocalTransform::default()).id();
    ed.select(selected);
    ed.state.inspector_locked = true;
    ed.state.locked_entity = Some(inspected);
    for id in ["NavAddSurfaceBtn", "NavAddAgentBtn", "NavAddLinkBtn"] {
        let present = |app: &App, e| match id {
            "NavAddSurfaceBtn" => app.world.get::<NavMeshSurface3D>(e) == Some(&NavMeshSurface3D::default()),
            "NavAddAgentBtn" => app.world.get::<NavAgent3D>(e) == Some(&NavAgent3D::default()),
            _ => app.world.get::<NavMeshLink3D>(e) == Some(&NavMeshLink3D::default()),
        };
        for (origin, owner, other) in [
            (OpenMenu::Component, selected, inspected),
            (OpenMenu::AddComponent, inspected, selected),
        ] {
            let enabled = |ed: &Editor| {
                let MenuEntry::Submenu { children, .. } = crate::nav_actions::component_menu(&ed.app, &ed.state, Some(owner)) else {
                    unreachable!()
                };
                item_enabled(&children, id)
            };
            ed.state.open_menu = origin;
            assert!(enabled(&ed));
            ed.state.locked_entities.insert(owner.to_bits());
            assert!(!enabled(&ed));
            ed.press(id);
            assert_eq!(ed.history(), 0);
            assert!(!present(&ed.app, owner));
            ed.state.locked_entities.remove(&owner.to_bits());
            ed.state.open_menu = origin;
            ed.press(id);
            assert!(present(&ed.app, owner));
            assert!(!present(&ed.app, other));
            ed.state.open_menu = origin;
            assert!(!enabled(&ed));
            ed.press(id);
            assert_eq!(ed.history(), 1);
            ed.undo();
            assert!(!present(&ed.app, owner));
        }
        let stale = ed.app.world.spawn(LocalTransform::default()).id();
        ed.app.world.despawn(stale);
        ed.press(&format!("{id}@{}", stale.to_bits()));
        assert_eq!(ed.history(), 0);
    }
}

#[test]
fn physics_scene_presets_create_at_context_point_and_undo_atomically() {
    let mut ed = Editor::new();
    for (id, title, kind, scale, sensor) in [
        ("P2SpawnDynamic", "Physics Dynamic Sprite", Some(BodyKind::Dynamic), [1.0; 3], false),
        (
            "P2SpawnPlatform",
            "Physics Static Platform",
            Some(BodyKind::Fixed),
            [4.0, 1.0, 1.0],
            false,
        ),
        ("P2SpawnTrigger", "Physics Trigger Zone", None, [1.0; 3], true),
    ] {
        ed.state.is_playing = true;
        assert!(!item_enabled(&creation_entries(true), id));
        ed.press(id);
        assert_eq!(ed.history(), 0);
        ed.state.is_playing = false;
        assert!(item_enabled(&creation_entries(false), id));
        ed.state.scene_ctx_point_2d = Some(me_base::Vec3::new(4.0, -2.0, 7.0));
        ed.press(id);
        let e = ed.state.selected.unwrap();
        assert!(ed.state.scene_is_2d);
        assert_eq!(ed.app.world.get::<SceneName>(e).unwrap().0, title);
        let local = ed.app.world.get::<LocalTransform>(e).unwrap();
        assert_eq!(local.translation, [4.0, -2.0, 0.0]);
        assert_eq!(local.scale, scale);
        assert!(ed.app.world.get::<SpriteRenderer>(e).is_some());
        assert_eq!(ed.app.world.get::<RigidBody2D>(e).map(|rb| rb.kind), kind);
        assert_eq!(ed.app.world.get::<Collider2D>(e).unwrap().is_sensor, sensor);
        assert_eq!(ed.history(), 1);
        ed.undo();
        assert!(ed.app.world.get_entity(e).is_err());
    }
}

#[test]
fn physics_rigidbody_type_and_removal_preserve_authored_settings() {
    let mut ed = Editor::new();
    let before = RigidBody2D {
        linear_damping: 1.25,
        angular_damping: 2.0,
        ..Default::default()
    };
    let owner = ed.app.world.spawn((before, Collider2D::default())).id();
    ed.select(owner);
    for (id, kind) in [
        ("P2KindFixed", BodyKind::Fixed),
        ("P2KindKinematic", BodyKind::KinematicPosition),
        ("P2KindDynamic", BodyKind::Dynamic),
    ] {
        let old = *ed.app.world.get::<RigidBody2D>(owner).unwrap();
        ed.pick("P2BodyKind", id);
        assert_eq!(ed.app.world.get::<RigidBody2D>(owner), Some(&RigidBody2D { kind, ..before }));
        ed.undo();
        assert_eq!(ed.app.world.get::<RigidBody2D>(owner), Some(&old));
        ed.pick("P2BodyKind", id);
    }
    ed.press("P2BodyMenu");
    assert_eq!(ed.state.open_menu, OpenMenu::CompContext);
    let entries = crate::context_menus::build_component_context_menu(&ed.state, &ed.app);
    for id in ["CompCtx_Copy", "CompCtx_Reset", "P2RemoveBody"] { assert!(item_enabled(&entries, id), "{id}"); }
    ed.press("P2RemoveBody");
    ed.state.close_menus();
    assert!(ed.app.world.get::<RigidBody2D>(owner).is_none());
    assert!(ed.app.world.get::<Collider2D>(owner).is_some());
    ed.undo();
    assert_eq!(ed.app.world.get::<RigidBody2D>(owner), Some(&before));
    ed.app.world.get_mut::<RigidBody2D>(owner).unwrap().enabled = false;
    let n = ed.history();
    ed.press("P2KindFixed");
    assert_eq!(ed.history(), n);
    assert_eq!(ed.app.world.get::<RigidBody2D>(owner).unwrap().kind, BodyKind::Dynamic);
}

#[test]
fn physics_shape_and_direction_picker_preserve_shared_collider_properties() {
    let mut ed = Editor::new();
    let before = Collider2D {
        is_sensor: true,
        friction: 0.78,
        ..Default::default()
    };
    let owner = ed.app.world.spawn(before.clone()).id();
    ed.select(owner);
    for (id, shape) in [
        (
            "P2ShapeCapsule",
            ColliderShape2D::CapsuleY {
                half_height: 0.5,
                radius: 0.5,
            },
        ),
        ("P2ShapeCircle", ColliderShape2D::Ball { radius: 0.5 }),
        (
            "P2ShapeEdge",
            ColliderShape2D::Edge {
                vertices: default_edge_vertices(),
            },
        ),
    ] {
        ed.pick("P2Shape", id);
        assert_eq!(ed.app.world.get::<Collider2D>(owner), Some(&Collider2D { shape, ..before.clone() }));
        ed.undo();
        assert_eq!(ed.app.world.get::<Collider2D>(owner), Some(&before));
    }
    ed.app.world.get_mut::<Collider2D>(owner).unwrap().shape = ColliderShape2D::CapsuleX {
        half_height: 0.9,
        radius: 0.23,
    };
    ed.pick("P2Direction", "P2DirectionY");
    assert_eq!(
        ed.app.world.get::<Collider2D>(owner).unwrap().shape,
        ColliderShape2D::CapsuleY {
            half_height: 0.9,
            radius: 0.23
        }
    );
    ed.undo();
    assert_eq!(
        ed.app.world.get::<Collider2D>(owner).unwrap().shape,
        ColliderShape2D::CapsuleX {
            half_height: 0.9,
            radius: 0.23
        }
    );
}

#[test]
fn physics_effect_and_composite_attachment_recheck_locked_or_conflicting_targets() {
    let mut ed = Editor::new();
    let selected = ed.app.world.spawn(LocalTransform::default()).id();
    let inspected = ed.app.world.spawn(LocalTransform::default()).id();
    ed.select(selected);
    ed.state.inspector_locked = true;
    ed.state.locked_entity = Some(inspected);
    for id in ["P2AddBuoyancyEffector", "P2AddCompositeCollider2D"] {
        let present = |app: &App, e| match id {
            "P2AddBuoyancyEffector" => app.world.get::<BuoyancyEffector2D>(e).is_some(),
            _ => app.world.get::<CompositeCollider2D>(e).is_some(),
        };
        for (origin, owner, other) in [
            (OpenMenu::Component, selected, inspected),
            (OpenMenu::AddComponent, inspected, selected),
        ] {
            ed.state.open_menu = origin;
            let MenuEntry::Submenu { children, .. } = component_menu(&ed.state, &ed.app) else {
                unreachable!()
            };
            assert!(item_enabled(&children, id));
            ed.state.locked_entities.insert(owner.to_bits());
            ed.press(id);
            assert_eq!(ed.history(), 0);
            ed.state.locked_entities.remove(&owner.to_bits());
            ed.state.open_menu = origin;
            ed.press(id);
            assert!(present(&ed.app, owner));
            assert!(!present(&ed.app, other));
            ed.state.open_menu = origin;
            ed.press(id);
            assert_eq!(ed.history(), 1);
            ed.undo();
            assert!(!present(&ed.app, owner));
        }
    }
    ed.state.open_menu = OpenMenu::Component;
    ed.app.world.entity_mut(selected).insert(RigidBody2D::default());
    ed.press("P2AddCompositeCollider2D");
    assert!(ed.app.world.get::<CompositeCollider2D>(selected).is_none());
    assert_eq!(ed.history(), 0);
}

#[test]
fn physics_interpolation_picker_revalidates_target_and_editability() {
    let mut ed = Editor::new();
    let rb = RigidBody2D {
        linear_damping: 0.7,
        ..Default::default()
    };
    let owner = ed.app.world.spawn(rb).id();
    let other = ed.app.world.spawn(rb).id();
    ed.select(owner);
    let view = UiRect {
        x: 0.0,
        y: 0.0,
        width: 320.0,
        height: 500.0,
    };
    let row = UiRect {
        x: 10.0,
        y: 50.0,
        width: 200.0,
        height: 22.0,
    };
    *ed.state.physics_ui.keyboard_order.borrow_mut() = (view, vec![(interpolation::PICK.into(), row)]);
    for (id, mode) in [
        (interpolation::INTERPOLATE, RigidBodyInterpolation2D::Interpolate),
        (interpolation::NONE, RigidBodyInterpolation2D::None),
    ] {
        ed.press(interpolation::PICK);
        assert!(item_enabled(&interpolation::entries(&ed.state, &ed.app.world), id));
        ed.press(id);
        assert_eq!(
            ed.app.world.get::<RigidBody2D>(owner),
            Some(&RigidBody2D { interpolation: mode, ..rb })
        );
    }
    assert_eq!(ed.history(), 2);
    ed.press(interpolation::PICK);
    ed.state.locked_entities.insert(owner.to_bits());
    ed.press(interpolation::INTERPOLATE);
    assert_eq!(ed.app.world.get::<RigidBody2D>(owner), Some(&rb));
    ed.state.locked_entities.remove(&owner.to_bits());
    ed.press(interpolation::PICK);
    ed.select(other);
    ed.press(interpolation::INTERPOLATE);
    assert_eq!(ed.app.world.get::<RigidBody2D>(other), Some(&rb));
    assert_eq!(ed.history(), 2);
}

#[test]
fn physics_joint_menu_snaps_resets_and_removes_with_single_undo() {
    use me_physics::JointKind2D;
    let mut ed = Editor::new();
    let target = ed
        .app
        .world
        .spawn((
            RigidBody2D::default(),
            LocalTransform {
                translation: [5.0, 2.0, 0.0],
                ..Default::default()
            },
        ))
        .id();
    let owner = ed.app.world.spawn(RigidBody2D::default()).id();
    let binding = RuntimeBodyBinding::Entity {
        entity: target,
        stable_id: me_scene::scene_record_id(&ed.app.world, target).unwrap_or(target.to_bits()),
    };
    let fixed = FixedJoint2D {
        connected_body: binding,
        collide_connected: true,
        auto_configure_connected_anchor: false,
        local_anchor_a: [1.0, 2.0],
        local_anchor_b: [0.3, 0.7],
        ..Default::default()
    };
    let hinge = HingeJoint2D {
        connected_body: binding,
        collide_connected: true,
        auto_configure_connected_anchor: false,
        local_anchor_a: fixed.local_anchor_a,
        local_anchor_b: fixed.local_anchor_b,
        use_motor: true,
        ..Default::default()
    };
    ed.app.world.entity_mut(owner).insert((fixed, hinge));
    ed.select(owner);
    for (kind, menu, snap, reset, remove) in [
        (
            JointKind2D::Fixed,
            "P2FixedMenu",
            "P2FixedSnapMenu",
            "P2FixedReset",
            "P2FixedRemove",
        ),
        (
            JointKind2D::Hinge,
            "P2HingeMenu",
            "P2HingeSnapMenu",
            "P2HingeReset",
            "P2HingeRemove",
        ),
    ] {
        ed.pick(menu, snap);
        assert_eq!(
            joints::Joint::read(&ed.app.world, owner, kind).unwrap().local_anchor_b(),
            [-4.0, 0.0]
        );
        assert_eq!(ed.history(), 1);
        ed.undo();
        ed.pick(menu, reset);
        match kind {
            JointKind2D::Fixed => assert_eq!(ed.app.world.get::<FixedJoint2D>(owner), Some(&FixedJoint2D::default())),
            JointKind2D::Hinge => assert_eq!(ed.app.world.get::<HingeJoint2D>(owner), Some(&HingeJoint2D::default())),
            _ => unreachable!(),
        }
        assert_eq!(ed.history(), 1);
        ed.undo();
        ed.pick(menu, remove);
        assert!(joints::Joint::read(&ed.app.world, owner, kind).is_none());
        assert!(ed.app.world.get::<RigidBody2D>(owner).is_some());
        ed.press(remove);
        ed.press(snap);
        assert_eq!(ed.history(), 1);
        ed.undo();
        assert_eq!(ed.app.world.get::<FixedJoint2D>(owner), Some(&fixed));
        assert_eq!(ed.app.world.get::<HingeJoint2D>(owner), Some(&hinge));
    }
}

#[test]
fn physics_relative_joint_remove_keeps_body_and_restores_offset() {
    let mut ed = Editor::new();
    let before = RelativeJoint2D {
        auto_configure_offset: false,
        linear_offset: [1.25, 0.5],
        ..Default::default()
    };
    let owner = ed.app.world.spawn((RigidBody2D::default(), before)).id();
    ed.select(owner);
    ed.pick("P2RelativeMenu", "P2RelativeRemove");
    assert!(ed.app.world.get::<RelativeJoint2D>(owner).is_none());
    assert!(ed.app.world.get::<RigidBody2D>(owner).is_some());
    assert_eq!(ed.history(), 1);
    ed.undo();
    assert_eq!(ed.app.world.get::<RelativeJoint2D>(owner), Some(&before));
}

#[test]
fn physics_one_way_menu_preserves_collider_and_restores_custom_platform() {
    let mut ed = Editor::new();
    let before = OneWayPlatform2D {
        local_up: [1.0, 0.0],
        surface_arc_deg: 80.0,
        ..Default::default()
    };
    let owner = ed.app.world.spawn((before, Collider2D::default())).id();
    ed.select(owner);
    for (id, expected) in [
        (
            "P2OneWayFlip",
            Some(OneWayPlatform2D {
                local_up: [-1.0, 0.0],
                ..before
            }),
        ),
        ("P2OneWayReset", Some(OneWayPlatform2D::default())),
        ("P2RemoveOneWay", None),
    ] {
        ed.pick("P2OneWayMenu", id);
        assert_eq!(ed.app.world.get::<OneWayPlatform2D>(owner).copied(), expected);
        assert_eq!(ed.app.world.get::<Collider2D>(owner), Some(&Collider2D::default()));
        assert_eq!(ed.history(), 1);
        ed.undo();
        assert_eq!(ed.app.world.get::<OneWayPlatform2D>(owner), Some(&before));
    }
}

#[test]
fn physics_hinge_pendulum_preset_creates_bound_arm_and_pivot_together() {
    use me_physics::{HingeJoint3D, RigidBody3D};
    let mut ed = Editor::new();
    ed.state.scene_is_2d = true;
    ed.press("CreatePhys3dHingePendulumBtn");
    let arm = ed.state.selected.unwrap();
    let joint = ed.app.world.get::<HingeJoint3D>(arm).unwrap();
    let RuntimeBodyBinding::Entity { entity: pivot, stable_id } = joint.connected_body else {
        panic!("Unbound pendulum")
    };
    assert_ne!(arm, pivot);
    assert_eq!(
        stable_id,
        me_scene::scene_record_id(&ed.app.world, pivot).unwrap_or(pivot.to_bits())
    );
    assert_eq!(ed.app.world.get::<RigidBody3D>(arm).unwrap().kind, BodyKind::Dynamic);
    assert_eq!(ed.app.world.get::<RigidBody3D>(pivot).unwrap().kind, BodyKind::Fixed);
    assert!(!ed.state.scene_is_2d);
    assert_eq!(ed.history(), 1);
    ed.undo();
    assert!(ed.app.world.get_entity(arm).is_err());
    assert!(ed.app.world.get_entity(pivot).is_err());
}
