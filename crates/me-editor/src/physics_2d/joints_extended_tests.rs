//! Windowless tests for Distance, Spring, and Prismatic 2D joint authoring and gizmos.

use super::{Field, has_joint, is_attachment, joints_gizmo, picker_entries};
use crate::menu_engine::MenuEntry;
use crate::state::{EditorState, OpenMenu};
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_physics::{
    BodyKind, DistanceJoint2D, JointSpringModel, PrismaticJoint2D, RigidBody2D,
    RuntimeBodyBinding, SpringJoint2D,
};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiStyle, UiTree, WidgetKind};

const SIZE: [f32; 2] = [800.0, 480.0];

struct Editor {
    app: App,
    state: EditorState,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        Self { app, state }
    }

    fn spawn(&mut self, name: &str, x: f32) -> Entity {
        self.app
            .world
            .spawn((
                SceneName(name.into()),
                LocalTransform { translation: [x, 0.0, 0.0], ..Default::default() },
            ))
            .id()
    }

    fn body(&mut self, name: &str, x: f32) -> Entity {
        let entity = self.spawn(name, x);
        self.app.world.entity_mut(entity).insert(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() });
        entity
    }

    fn select(&mut self, e: Entity) {
        self.state.select_entity(Some(e), &self.app);
    }

    fn command(&mut self, name: &str) {
        assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}");
    }

    fn edit_field(&mut self, field_id: &str, value: &str) {
        assert!(super::begin_field(field_id, &mut self.state, &self.app), "{field_id}");
        self.state.numeric_draft = value.into();
        assert!(super::commit_field(&mut self.state, &mut self.app, true));
    }

    fn count(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }

    fn inspector(&mut self, width: f32) -> UiTree {
        let height = 1000.0;
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(800.0), height: Some(height), ..Default::default() });
        tree.set_root(root);
        let inspector = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, height);
        tree.add_child(root, inspector);
        tree.compute_layout(800.0, height);
        tree
    }

    fn scene(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
            width: Some(SIZE[0]), height: Some(SIZE[1]), clip_children: true, ..Default::default()
        });
        tree.set_root(root);
        joints_gizmo::draw(&mut tree, root, &mut self.app, &self.state, SIZE);
        tree.compute_layout(SIZE[0], SIZE[1]);
        tree
    }
}

#[test]
fn extended_joints_add_remove_undo_redo_and_menu_entries() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Host", 0.0);
    ed.select(owner);
    for (add, menu, remove) in [
        ("P2Add_DistanceJoint2D", "P2DistanceMenu", "P2DistanceRemove"),
        ("P2Add_SpringJoint2D", "P2SpringMenu", "P2SpringRemove"),
        ("P2Add_PrismaticJoint2D", "P2PrismaticMenu", "P2PrismaticRemove"),
    ] {
        assert!(is_attachment(add));
        assert!(picker_entries(menu).unwrap().iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: true, .. } if id == remove)));
        ed.state.open_menu = OpenMenu::AddComponent;
        let before = ed.count();
        ed.command(add);
        assert_eq!(ed.count(), before + 1);
        assert!(has_joint(&ed.app.world, owner));
        assert!(ed.app.world.get::<RigidBody2D>(owner).is_some());
        ed.command(add);
        assert_eq!(ed.count(), before + 1);
        ed.state.undo(&mut ed.app).unwrap();
        assert!(!has_joint(&ed.app.world, owner));
        assert!(ed.app.world.get::<RigidBody2D>(owner).is_none());
        ed.state.redo(&mut ed.app).unwrap();
        assert!(has_joint(&ed.app.world, owner));
        ed.command(menu);
        ed.command(remove);
        assert!(!has_joint(&ed.app.world, owner));
        assert!(ed.app.world.get::<RigidBody2D>(owner).is_some());
        ed.state.undo(&mut ed.app).unwrap();
        assert!(has_joint(&ed.app.world, owner));
        ed.command(menu);
        ed.command(remove);
        ed.state.undo(&mut ed.app).unwrap();
        ed.state.undo(&mut ed.app).unwrap();
    }
}

#[test]
fn distance_joint_binding_toggles_numeric_edits_and_gizmo() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Weight", 0.0);
    let target = ed.body("Anchor", 3.0);
    ed.select(owner);
    ed.command("P2Add_DistanceJoint2D");
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2DistanceBodyPick", target, target.to_bits()));
    let joint = *ed.app.world.get::<DistanceJoint2D>(owner).unwrap();
    assert!(matches!(joint.connected_body, RuntimeBodyBinding::Entity { entity, .. } if entity == target));
    assert!(joint.auto_configure_distance);
    assert!((joint.distance - 3.0).abs() < 1e-4);

    let ui = ed.inspector(360.0);
    assert!(find_rect(&ui, "P2DistanceAutoDist").is_some());
    assert!(find_rect(&ui, "P2DistanceMaxOnly").is_some());
    assert!(find_rect(&ui, "CanvasEdit_P2_DistanceRefAngle_0").is_none());
    assert!(find_rect(&ui, "P2Readonly::P2_DistanceRefAngle_0").is_none());

    ed.command("P2DistanceAutoDist");
    let after_off = *ed.app.world.get::<DistanceJoint2D>(owner).unwrap();
    assert!(!after_off.auto_configure_distance);
    assert!((after_off.distance - 3.0).abs() < 1e-4);

    ed.command("P2DistanceMaxOnly");
    assert!(ed.app.world.get::<DistanceJoint2D>(owner).unwrap().max_distance_only);

    ed.edit_field("CanvasEdit_P2_DistanceDist_0", "4.5");
    assert_eq!(ed.app.world.get::<DistanceJoint2D>(owner).unwrap().distance, 4.5);

    let (_, parsed) = Field::parse_key("P2_DistanceDist_0").unwrap();
    assert_eq!(parsed, 0);
    assert!(Field::parse_key("P2_DistanceDist_0").unwrap().0.validate("-1").is_err());

    let _narrow = ed.inspector(200.0);
    let scene = ed.scene();
    assert!(find_rect(&scene, "scene_view::joint_distance_line").is_some());
    assert!(find_rect(&scene, "scene_view::joint_distance_ring").is_some());
    assert!(find_rect(&scene, "scene_view::joint_distance_tick").is_some());
    assert!(scene.iter().filter(|(_, n)| n.name.starts_with("scene_view::joint_")).all(|(_, n)| n.style.corner_radius == 0.0));
}

#[test]
fn spring_joint_model_toggle_numeric_edits_and_coil_gizmo() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Bob", 0.0);
    let target = ed.body("Ceiling", 2.5);
    ed.select(owner);
    ed.command("P2Add_SpringJoint2D");
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2SpringBodyPick", target, target.to_bits()));
    assert_eq!(ed.app.world.get::<SpringJoint2D>(owner).unwrap().spring_model, JointSpringModel::ForceBased);

    let ui = ed.inspector(360.0);
    assert!(find_rect(&ui, "P2SpringAutoDist").is_some());
    assert!(find_rect(&ui, "P2SpringModel").is_some());
    assert!(find_rect(&ui, "CanvasEdit_P2_SpringRefAngle_0").is_none());

    ed.command("P2SpringAutoDist");
    assert!((ed.app.world.get::<SpringJoint2D>(owner).unwrap().rest_length - 2.5).abs() < 1e-4);
    ed.command("P2SpringModel");
    assert_eq!(ed.app.world.get::<SpringJoint2D>(owner).unwrap().spring_model, JointSpringModel::AccelerationBased);
    ed.edit_field("CanvasEdit_P2_SpringRestLen_0", "1.75");
    ed.edit_field("CanvasEdit_P2_SpringStiffness_0", "220");
    ed.edit_field("CanvasEdit_P2_SpringDamping_0", "18");
    let spring = *ed.app.world.get::<SpringJoint2D>(owner).unwrap();
    assert_eq!((spring.rest_length, spring.stiffness, spring.damping), (1.75, 220.0, 18.0));

    let _narrow = ed.inspector(200.0);
    let scene = ed.scene();
    assert!(find_rect(&scene, "scene_view::joint_spring_coil").is_some());
    assert!(scene.iter().filter(|(_, n)| n.name.starts_with("scene_view::joint_")).all(|(_, n)| n.style.corner_radius == 0.0));
}

#[test]
fn prismatic_joint_axis_limits_motor_and_rail_gizmo() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Slider", 0.0);
    let target = ed.body("Rail", 2.0);
    ed.select(owner);
    ed.command("P2Add_PrismaticJoint2D");
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2PrismaticBodyPick", target, target.to_bits()));

    let scene = ed.scene();
    assert!(find_rect(&scene, "scene_view::joint_prismatic_rail").is_some());

    ed.command("P2PrismaticUseLimits");
    ed.command("P2PrismaticUseMotor");
    ed.edit_field("CanvasEdit_P2_PrismaticAxis_0", "0");
    ed.edit_field("CanvasEdit_P2_PrismaticAxis_1", "1");
    ed.edit_field("CanvasEdit_P2_PrismaticLimitMin_0", "2");
    ed.edit_field("CanvasEdit_P2_PrismaticLimitMax_0", "-1");
    let ui = ed.inspector(360.0);
    assert!(find_rect(&ui, "P2PrismaticSwapLimits").is_some());
    ed.command("P2PrismaticSwapLimits");
    ed.edit_field("CanvasEdit_P2_PrismaticMotorSpeed_0", "3.5");
    ed.edit_field("CanvasEdit_P2_PrismaticMotorForce_0", "450");
    let prismatic = *ed.app.world.get::<PrismaticJoint2D>(owner).unwrap();
    assert_eq!(prismatic.local_axis, [0.0, 1.0]);
    assert_eq!((prismatic.limits.min_distance, prismatic.limits.max_distance), (-1.0, 2.0));
    assert_eq!((prismatic.motor.target_speed, prismatic.motor.max_force), (3.5, 450.0));

    let _narrow = ed.inspector(200.0);
    let scene = ed.scene();
    assert!(find_rect(&scene, "scene_view::joint_prismatic_rail").is_some());
    assert!(find_rect(&scene, "scene_view::joint_prismatic_limit").is_some());
}

#[test]
fn extended_joints_show_telemetry_in_play_mode() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Mover", 0.0);
    let target = ed.body("Base", 2.0);
    ed.select(owner);
    ed.command("P2Add_DistanceJoint2D");
    ed.command("P2Add_SpringJoint2D");
    ed.command("P2Add_PrismaticJoint2D");
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2DistanceBodyPick", target, target.to_bits()));
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2SpringBodyPick", target, target.to_bits()));
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2PrismaticBodyPick", target, target.to_bits()));
    ed.state.enter_play_mode_with(&mut ed.app, |_, _, _| Ok(()));
    let ui = ed.inspector(360.0);
    for id in ["P2DistanceTelemetry::lbl", "P2SpringTelemetry::lbl", "P2PrismaticTelemetry::lbl"] {
        assert_eq!(ui.iter().filter(|(_, n)| n.name == id).count(), 1, "missing unique {id}");
    }
}
