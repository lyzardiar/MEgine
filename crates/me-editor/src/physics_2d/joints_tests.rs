//! Windowless replay through the production Inspector, controller, and transaction log.

use super::{joints_gizmo, SOLID};
use crate::controls::EditorInputController;
use crate::keyboard::{EditorKeyInput, push_text};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{BodyKind, FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding, effective_joint_gizmo_2d};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

const SIZE: [f32; 2] = [800.0, 480.0];

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn spawn(&mut self, name: &str, x: f32) -> Entity {
        self.app.world.spawn((SceneName(name.into()), LocalTransform { translation: [x, 0.0, 0.0], ..Default::default() })).id()
    }

    fn body(&mut self, name: &str, x: f32) -> Entity {
        let entity = self.spawn(name, x);
        self.app.world.entity_mut(entity).insert(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() });
        entity
    }

    fn select(&mut self, e: Entity) { self.state.select_entity(Some(e), &self.app); }

    fn command(&mut self, name: &str) {
        assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}");
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }

    fn fixed(&self, e: Entity) -> FixedJoint2D { *self.app.world.get::<FixedJoint2D>(e).unwrap() }

    fn hinge(&self, e: Entity) -> HingeJoint2D { *self.app.world.get::<HingeJoint2D>(e).unwrap() }

    fn scene(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
            width: Some(SIZE[0]), height: Some(SIZE[1]), clip_children: true, ..Default::default()
        });
        tree.set_root(root);
        crate::rect_tool::draw(&mut tree, root, &mut self.app, &self.state, SIZE);
        joints_gizmo::draw(&mut tree, root, &mut self.app, &self.state, SIZE);
        tree.compute_layout(SIZE[0], SIZE[1]);
        tree
    }

    fn inspector(&mut self, width: f32, drag: Option<Entity>) -> UiTree {
        let height = 1000.0;
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(800.0), height: Some(height), ..Default::default() });
        tree.set_root(root);
        let inspector = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, height);
        tree.add_child(root, inspector);
        if let Some(entity) = drag {
            let row = tree.spawn(format!("EntityRow_{}", entity.to_bits()), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([400.0, 40.0]), width: Some(100.0), height: Some(24.0), ..Default::default()
            });
            tree.add_child(root, row);
        }
        tree.compute_layout(800.0, height);
        if self.state.open_menu == OpenMenu::PhysicsBodies {
            super::attach_popup(&mut tree, root, &self.state, &mut self.app, [800.0, height]);
            tree.compute_layout(800.0, height);
        }
        super::register_focus(&mut tree, &self.app, &self.state);
        tree
    }

    fn cursor(&mut self, tree: &UiTree, at: [f32; 2]) {
        self.state.hovered = crate::controls_ctx::hover_name(tree, at[0], at[1]);
        self.input.handle_cursor_moved(at[0], at[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, action: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, action, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, name: &str) {
        self.cursor(tree, center(rect(tree, name)));
        self.button(tree, ElementState::Pressed);
        self.button(tree, ElementState::Released);
    }
}

fn rect(tree: &UiTree, name: &str) -> UiRect {
    find_rect(tree, name).unwrap_or_else(|| panic!("missing {name}"))
}

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width / 2.0, r.y + r.height / 2.0] }

fn node(tree: &UiTree, name: &str) -> [f32; 4] { tree.iter().find(|(_, n)| n.name == name).unwrap().1.style.border_color }

#[test]
fn wheel_joint_inspector_preserves_auto_capture_and_atomic_drag() {
    use me_physics::{WheelJoint2D, wheel_joint_frame_2d, wheel_joint_geometry_2d};
    let mut ed = Editor::new();
    let owner = ed.spawn("Wheel", 4.0);
    let target = ed.body("Chassis", 1.0);
    let transforms = [(owner, [4.0, 5.0, 0.0], [-2.0, 3.0, 1.0], std::f32::consts::PI),
        (target, [1.0, 2.0, 0.0], [2.0, 4.0, 1.0], std::f32::consts::FRAC_PI_2)];
    for (entity, translation, scale, angle) in transforms {
        ed.app.world.entity_mut(entity).insert(LocalTransform { translation, scale, rotation: me_base::Quat::from_rotation_z(angle).to_array() });
    }
    ed.select(owner);
    ed.state.open_menu = OpenMenu::Component;
    ed.command(super::wheel::ADD);
    ed.command(super::wheel::ADD);
    assert_eq!(ed.count(), 1);
    let read = |ed: &Editor| *ed.app.world.get::<WheelJoint2D>(owner).unwrap();
    let id = super::relative::stable_id(&ed.app.world, target);
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, super::wheel::PICK, target, id));
    assert_eq!(ed.count(), 2);
    let x_id = "CanvasEdit_P2_WheelAnchorA_0";
    let y_id = "CanvasEdit_P2_WheelAnchorA_1";
    for width in [200.0, 360.0] {
        let tree = ed.inspector(width, None);
        let (x, y) = (rect(&tree, x_id), rect(&tree, y_id));
        assert!(x.width >= 20.0 && y.width >= 20.0 && x.x + x.width <= width && y.x + y.width <= width);
        if width == 200.0 { assert!(x.y < y.y); } else { assert_eq!(x.y, y.y); assert!((x.width - y.width).abs() < 0.01); }
    }
    assert!(super::begin_field(x_id, &mut ed.state, &ed.app));
    ed.state.numeric_draft = "1".into();
    assert!(super::begin_field(y_id, &mut ed.state, &ed.app));
    ed.state.numeric_draft = "NaN".into();
    ed.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(ed.count(), 2);
    ed.state.numeric_draft = "1".into();
    ed.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(ed.count(), 3);
    let joint = read(&ed);
    assert_eq!(joint.local_anchor_a, [1.0, 1.0]);
    assert!(Vec2::from_array(joint.local_anchor_b).distance(Vec2::new(3.0, -0.25)) < 1e-5);
    let a = wheel_joint_frame_2d(&ed.app.world, owner).unwrap();
    let b = wheel_joint_frame_2d(&ed.app.world, target).unwrap();
    let geometry = wheel_joint_geometry_2d(a, b, joint).unwrap();
    assert!(geometry.anchor_a.distance(Vec2::new(2.0, 8.0)) < 1e-5);
    assert!(geometry.anchor_b.distance(geometry.anchor_a) < 1e-5);
    assert!(geometry.axis.distance(Vec2::NEG_X) < 1e-5);
    ed.state.show_gizmos = true;
    let tree = ed.scene();
    let start = center(rect(&tree, "P2Handle_WheelAnchorA"));
    let end = [start[0] + 12.0, start[1] + 9.0];
    ed.cursor(&tree, start);
    ed.button(&tree, ElementState::Pressed);
    assert!(joints_gizmo::active(&ed.state));
    ed.cursor(&tree, end);
    assert_eq!(read(&ed), joint);
    ed.button(&tree, ElementState::Released);
    assert_eq!(ed.count(), 4);
    assert_ne!(read(&ed).local_anchor_b, joint.local_anchor_b);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(read(&ed), joint);
}

#[test]
fn relative_joint_captures_parent_motion_and_reconnects_by_document_id() {
    use me_ecs::WorldTransform;
    use me_physics::{RelativeBodyBinding2D, RelativeJoint2D};
    let mut ed = Editor::new();
    let owner = ed.spawn("Relative host", 1.0);
    let parent = ed.spawn("Parent", 3.0);
    let target = ed.body("Relative target", 0.0);
    let set_pose = |world: &mut me_ecs::World, e: Entity, x, y, angle: f32| {
        world.entity_mut(e).insert((LocalTransform { translation: [x, y, 0.0],
            rotation: me_base::Quat::from_rotation_z(angle.to_radians()).to_array(), ..Default::default() }, WorldTransform::IDENTITY));
    };
    set_pose(&mut ed.app.world, owner, 1.0, 2.0, -170.0);
    set_pose(&mut ed.app.world, parent, 3.0, 1.0, 0.0);
    set_pose(&mut ed.app.world, target, 0.0, 0.0, 90.0);
    ed.app.world.entity_mut(target).insert(ParentEntity(parent));
    ed.select(owner);
    ed.state.open_menu = OpenMenu::Component;
    ed.command(super::relative::ADD);
    let joint = |ed: &Editor| *ed.app.world.get::<RelativeJoint2D>(owner).unwrap();
    assert_eq!(joint(&ed).linear_offset, [1.0, 2.0]);
    assert_eq!(ed.count(), 1);
    ed.command(super::relative::ADD);
    assert_eq!(ed.count(), 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert!(ed.app.world.get::<RigidBody2D>(owner).is_none());
    ed.state.redo(&mut ed.app).unwrap();
    let target_id = super::relative::stable_id(&ed.app.world, target);
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, super::relative::PICK, target, target_id));
    let original = joint(&ed);
    assert!(Vec2::from_array(original.linear_offset).distance(Vec2::new(1.0, 2.0)) < 0.001);
    assert!((original.angular_offset_deg - 100.0).abs() < 0.001);
    let count = ed.count();
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, super::relative::PICK, owner, owner.to_bits()));
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, super::relative::PICK, target, target_id.wrapping_add(1)));
    assert_eq!(joint(&ed), original);
    assert_eq!(ed.count(), count);
    ed.select(parent);
    ed.state.edit_selected_transform(&mut ed.app, |local| local.translation[0] = 4.0, "Move parent");
    let moved = joint(&ed);
    assert!(Vec2::from_array(moved.linear_offset).distance(Vec2::new(1.0, 3.0)) < 0.001);
    assert_eq!(ed.count(), count + 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(joint(&ed), original);
    ed.state.redo(&mut ed.app).unwrap();
    assert_eq!(joint(&ed), moved);
    ed.select(target);
    ed.state.edit_selected_transform(&mut ed.app, |local| local.scale[0] = -2.0, "Mirror target");
    assert_eq!(joint(&ed), moved);
    let RelativeBodyBinding2D::Entity { stable_id, .. } = moved.connected_body else { panic!("entity binding"); };
    ed.select(target);
    ed.state.delete_selected(&mut ed.app);
    ed.app.world.spawn(LocalTransform::default());
    assert_eq!(super::relative::resolve(&ed.app.world, joint(&ed).connected_body), Err(stable_id));
    assert_eq!(joint(&ed).linear_offset, moved.linear_offset);
    ed.state.undo(&mut ed.app).unwrap();
    let restored = super::relative::resolve(&ed.app.world, joint(&ed).connected_body).unwrap().unwrap();
    assert_eq!(me_scene::scene_record_id(&ed.app.world, restored), Some(stable_id));
    assert_eq!(joint(&ed).linear_offset, moved.linear_offset);
}

#[test]
fn relative_joint_rejects_a_group_and_lays_out_both_widths() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Relative host", 1.0);
    ed.select(owner);
    ed.state.open_menu = OpenMenu::AddComponent;
    ed.command(super::relative::ADD);
    ed.command(super::relative::AUTO);
    let count = ed.count();
    let read = |ed: &Editor| *ed.app.world.get::<me_physics::RelativeJoint2D>(owner).unwrap();
    let before = read(&ed);
    let x_id = "CanvasEdit_P2_RelativeLinearOffset_0";
    let y_id = "CanvasEdit_P2_RelativeLinearOffset_1";
    for width in [200.0, 360.0] {
        let tree = ed.inspector(width, None);
        let (x, y) = (rect(&tree, x_id), rect(&tree, y_id));
        assert!(x.width >= 20.0 && y.width >= 20.0 && x.x + x.width <= width && y.x + y.width <= width, "{width}: {x:?} {y:?}");
        if width == 200.0 { assert!(x.y < y.y); } else { assert_eq!(x.y, y.y); assert!((x.width - y.width).abs() < 0.01); }
    }
    assert!(super::begin_field(x_id, &mut ed.state, &ed.app));
    ed.state.numeric_draft = "12".into();
    assert!(super::begin_field(y_id, &mut ed.state, &ed.app));
    ed.state.numeric_draft = "NaN".into();
    ed.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(ed.state.numeric_draft, "NaN");
    assert_eq!(read(&ed), before);
    assert_eq!(ed.count(), count);
    ed.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(read(&ed), before);
    assert!(super::begin_field("CanvasEdit_P2_RelativeAngularOffset_0", &mut ed.state, &ed.app));
    ed.state.numeric_draft = "450".into();
    ed.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(read(&ed).angular_offset_deg, 90.0);
    assert_eq!(ed.count(), count + 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(read(&ed), before);
}

#[test]
fn joint_creation_and_hierarchy_drop_use_one_transaction() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Owner", 0.0);
    let target = ed.body("Pivot", 2.0);
    ed.select(owner);
    ed.state.open_menu = OpenMenu::Component;
    ed.command("P2Add_FixedJoint2D");
    assert_eq!(ed.count(), 1);
    assert_eq!(ed.app.world.get::<RigidBody2D>(owner).unwrap().kind, BodyKind::Dynamic);
    ed.command("P2Add_FixedJoint2D");
    assert_eq!(ed.count(), 1);
    ed.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(ed.app.world.get::<FixedJoint2D>(owner).is_none());
    assert!(ed.app.world.get::<RigidBody2D>(owner).is_none());

    ed.state.open_menu = OpenMenu::AddComponent;
    ed.command("P2Add_HingeJoint2D");
    ed.state.inspector_locked = true;
    ed.state.locked_entity = Some(owner);
    let invalid = ed.spawn("No Body", 3.0);
    for (source, color) in [(owner, pk::ERR), (invalid, pk::ERR), (target, SOLID)] {
        let tree = ed.inspector(300.0, Some(source));
        ed.cursor(&tree, center(rect(&tree, &format!("EntityRow_{}", source.to_bits()))));
        ed.button(&tree, ElementState::Pressed);
        ed.cursor(&tree, center(rect(&tree, "P2HingeBodyPick")));
        assert_eq!(node(&ed.inspector(300.0, Some(source)), "P2HingeBodyPick"), color);
        ed.button(&tree, ElementState::Released);
    }
    assert_eq!(ed.count(), 2);
    assert!(matches!(ed.hinge(owner).connected_body, RuntimeBodyBinding::Entity { entity, .. } if entity == target));
    assert_eq!(ed.hinge(owner).local_anchor_b, [-2.0, 0.0]);
}

#[test]
fn joint_picker_search_narrow_layout_and_keyboard_focus() {
    let mut ed = Editor::new();
    let owner = ed.body("Owner", 0.0);
    let target = ed.body("Pivot", 2.0);
    let other = ed.body("Another body", 3.0);
    ed.select(owner);
    ed.command("P2Add_HingeJoint2D");
    let tree = ed.inspector(200.0, None);
    let x = rect(&tree, "CanvasEdit_P2_HingeAnchorA_0");
    let y = rect(&tree, "CanvasEdit_P2_HingeAnchorA_1");
    assert!(x.y < y.y && x.width >= 150.0 && y.width >= 150.0, "{x:?} {y:?}");
    for (_, n) in tree.iter().filter(|(_, n)| !n.name.contains("::") && (n.name.starts_with("P2Hinge") || n.name.starts_with("CanvasEdit_P2_Hinge"))) {
        let b = n.computed_rect;
        assert!(b.width >= 20.0 && b.x >= 0.0 && b.x + b.width <= 200.01, "{} {b:?}", n.name);
    }
    ed.click(&tree, "P2HingeBodyPick");
    let popup = ed.inspector(200.0, None);
    assert!(find_rect(&popup, "ConnectedBodyPopup").is_some());
    assert!(find_rect(&popup, &format!("P2ConnectedBody_{}", owner.to_bits())).is_none());
    push_text(&mut ed.state, "pIvOt");
    let narrowed = ed.inspector(200.0, None);
    assert!(find_rect(&narrowed, &format!("P2ConnectedBody_{}", other.to_bits())).is_none());
    assert!(find_rect(&narrowed, &format!("P2ConnectedBody_{}", target.to_bits())).is_some());
    ed.key(KeyCode::Enter, ModifiersState::empty());
    assert!(matches!(ed.hinge(owner).connected_body, RuntimeBodyBinding::Entity { entity, .. } if entity == target));
    let tree = ed.inspector(200.0, None);
    ed.click(&tree, "CanvasEdit_P2_HingeAnchorA_0");
    assert_eq!(ed.state.focused_input, FocusedInput::InspectorCanvas);
    ed.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(ed.state.numeric_field.as_deref(), Some("P2_HingeAnchorA_1"));
    ed.key(KeyCode::Delete, ModifiersState::empty());
    ed.key(KeyCode::KeyW, ModifiersState::empty());
    assert!(ed.app.world.get_entity(owner).is_ok());
    assert_eq!(ed.state.focus_panel, FocusPanel::Inspector);
    ed.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(ed.state.focused_input, FocusedInput::None);
}

#[test]
fn joint_anchor_drag_preserves_mirrored_coordinates_and_cancels_atomically() {
    let mut ed = Editor::new();
    let parent = ed.spawn("Mirror", 0.0);
    ed.app.world.get_mut::<LocalTransform>(parent).unwrap().scale = [-2.0, 1.5, 1.0];
    let owner = ed.spawn("Owner", 0.0);
    ed.app.world.entity_mut(owner).insert(ParentEntity(parent));
    let target = ed.body("Pivot", 3.0);
    ed.select(owner);
    ed.command("P2Add_FixedJoint2D");
    assert!(super::drop_joint_body(&mut ed.state, &mut ed.app, "P2FixedBodyPick", target, target.to_bits()));
    let count = ed.count();
    let initial = ed.fixed(owner);
    ed.state.scene_dirty = false;
    let tree = ed.scene();
    let key = format!("P2Handle_FixedAnchorA_{}", owner.to_bits());
    let point = center(rect(&tree, &key));
    assert_eq!(crate::controls_ctx::hover_name(&tree, point[0], point[1]), key);
    for cancel in [Some(KeyCode::Escape), Some(KeyCode::KeyZ), None] {
        ed.cursor(&tree, point);
        ed.button(&tree, ElementState::Pressed);
        ed.cursor(&tree, [point[0] + 56.0, point[1] + 32.0]);
        assert!(joints_gizmo::active(&ed.state) && !ed.state.scene_dirty);
        assert_ne!(ed.fixed(owner).local_anchor_a, initial.local_anchor_a);
        assert_eq!(ed.count(), count);
        let g = effective_joint_gizmo_2d(&ed.app.world, owner, JointKind2D::Fixed).unwrap();
        assert!(g.world_anchor_a.distance(g.world_anchor_b.unwrap()) <= 1e-5);
        match cancel {
            Some(code) => ed.key(code, if code == KeyCode::KeyZ { ModifiersState::CONTROL } else { ModifiersState::empty() }),
            None => ed.input.handle_window_focus_lost(&mut ed.state, &mut ed.app),
        }
        assert_eq!(ed.fixed(owner), initial);
        assert_eq!(ed.count(), count);
    }
    ed.cursor(&tree, point);
    ed.button(&tree, ElementState::Pressed);
    ed.cursor(&tree, [point[0] + 56.0, point[1] + 32.0]);
    ed.button(&tree, ElementState::Released);
    let moved = ed.fixed(owner);
    assert_ne!(moved, initial);
    assert_eq!(ed.count(), count + 1);
    assert!(ed.state.scene_dirty);
    ed.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(ed.fixed(owner), initial);
    ed.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(ed.fixed(owner), moved);

    ed.command("P2FixedAutoAnchor");
    ed.command("CanvasEdit_P2_FixedAnchorB_0");
    ed.state.numeric_draft = "0.25".into();
    ed.key(KeyCode::Enter, ModifiersState::empty());
    let tree = ed.scene();
    assert!(find_rect(&tree, "scene_view::joint_gap").is_some());
    let key_b = format!("P2Handle_FixedAnchorB_{}", owner.to_bits());
    let b = center(rect(&tree, &key_b));
    ed.cursor(&tree, b);
    ed.button(&tree, ElementState::Pressed);
    ed.cursor(&tree, [b[0] - 40.0, b[1] - 20.0]);
    ed.button(&tree, ElementState::Released);
    assert_eq!(ed.fixed(owner).local_anchor_a, moved.local_anchor_a);
    assert_ne!(ed.fixed(owner).local_anchor_b[0], 0.25);
    ed.command("P2FixedSnapBtn");
    let aligned = effective_joint_gizmo_2d(&ed.app.world, owner, JointKind2D::Fixed).unwrap();
    assert!(aligned.world_anchor_a.distance(aligned.world_anchor_b.unwrap()) <= 1e-5);
}

#[test]
fn joint_hinge_sector_and_shift_drag_are_scene_2d_only() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Arm", 0.0);
    let target = ed.body("Pivot", 2.0);
    ed.select(owner);
    ed.command("P2Add_HingeJoint2D");
    super::drop_joint_body(&mut ed.state, &mut ed.app, "P2HingeBodyPick", target, target.to_bits());
    ed.command("P2HingeUseLimits");
    let mut hinge = ed.app.world.get_mut::<HingeJoint2D>(owner).unwrap();
    hinge.limits.min_angle_deg = -60.0;
    hinge.limits.max_angle_deg = 0.0;
    let tree = ed.scene();
    let a = Vec2::from_array(center(rect(&tree, &format!("P2Handle_HingeAnchorA_{}", owner.to_bits()))));
    let min = Vec2::from_array(center(rect(&tree, &format!("P2Handle_HingeMin_{}", owner.to_bits()))));
    assert!((min.distance(a) - 36.0).abs() < 0.75 && min.x > a.x && min.y > a.y, "{a:?} {min:?}");
    let raw = |part: &str| Vec2::from_array(tree.iter().find(|(_, node)| node.name == format!("P2Handle_Hinge{part}_{}", owner.to_bits())).unwrap().1.style.absolute_pos.unwrap());
    assert!((raw("Min").distance(raw("AnchorA")) - 36.0).abs() < 1e-4);
    assert!(find_rect(&tree, "scene_view::hinge_sector").is_some());
    assert!(find_rect(&tree, "scene_view::hinge_needle").is_some());
    assert!(tree.iter().filter(|(_, n)| n.name.starts_with("scene_view::hinge_") || n.name.starts_with("P2Handle_")).all(|(_, n)| n.style.corner_radius == 0.0));
    let count = ed.count();
    ed.cursor(&tree, min.to_array());
    ed.button(&tree, ElementState::Pressed);
    ed.input.modifiers = ModifiersState::SHIFT;
    let angle = 71.0_f32.to_radians();
    ed.cursor(&tree, (a + 36.0 * Vec2::new(angle.cos(), angle.sin())).to_array());
    ed.button(&tree, ElementState::Released);
    assert_eq!(ed.hinge(owner).limits.min_angle_deg, -75.0);
    assert_eq!(ed.count(), count + 1);
    ed.state.scene_is_2d = false;
    assert!(ed.scene().iter().all(|(_, n)| !n.name.starts_with("P2Handle_") && !n.name.starts_with("scene_view::hinge_")));
    ed.state.scene_is_2d = true;
    let mut tree = UiTree::new();
    crate::viewport_tabs::build_game_pane(&mut tree, &mut ed.app, &ed.state, SIZE[0], SIZE[1]);
    assert!(tree.iter().all(|(_, n)| !n.name.starts_with("P2Handle_") && !n.name.starts_with("scene_view::hinge_")));
}

#[test]
fn joint_missing_rebind_and_play_stop_restore_history() {
    let mut ed = Editor::new();
    let owner = ed.spawn("Arm", 0.0);
    let target = ed.body("Pivot", 2.0);
    ed.select(owner);
    ed.command("P2Add_HingeJoint2D");
    super::drop_joint_body(&mut ed.state, &mut ed.app, "P2HingeBodyPick", target, target.to_bits());
    let RuntimeBodyBinding::Entity { stable_id, .. } = ed.hinge(owner).connected_body else { panic!("missing binding"); };
    ed.select(target);
    ed.state.delete_selected(&mut ed.app);
    ed.select(owner);
    assert_eq!(ed.hinge(owner).connected_body, RuntimeBodyBinding::Missing(stable_id));
    assert_eq!(node(&ed.inspector(280.0, None), "P2HingeBodyPick"), pk::ERR);
    ed.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let RuntimeBodyBinding::Entity { entity: restored, stable_id: after } = ed.hinge(owner).connected_body else { panic!("not rebound"); };
    assert_eq!(after, stable_id);
    ed.app.world.entity_mut(restored).remove::<RigidBody2D>();
    assert_eq!(node(&ed.inspector(280.0, None), "P2HingeBodyPick"), pk::WARN);
    ed.command("P2JointAddBodyToTarget");
    assert!(ed.app.world.get::<RigidBody2D>(restored).is_some());
    let count = ed.count();
    ed.state.scene_dirty = false;
    let before_play = ed.hinge(owner);
    let scene = ed.scene();
    let point = center(rect(&scene, &format!("P2Handle_HingeAnchorA_{}", owner.to_bits())));
    ed.cursor(&scene, point);
    ed.button(&scene, ElementState::Pressed);
    ed.cursor(&scene, [point[0] + 45.0, point[1] + 30.0]);
    assert_ne!(ed.hinge(owner), before_play);
    ed.state.enter_play_mode_with(&mut ed.app, |_, _, _| Ok(()));
    assert_eq!(ed.hinge(owner), before_play);
    assert!(!joints_gizmo::active(&ed.state));
    assert_eq!(ed.app.world.resource::<PhysicsWorld2D>().joint_count(), 1);
    let mut settings = UiTree::new();
    let root = settings.spawn("Settings", WidgetKind::Panel, UiStyle::default());
    super::build_settings(&mut settings, root, &ed.app, &ed.state, 460.0);
    assert!(settings.iter().any(|(_, n)| n.name == "P2RuntimeCounts::line::0"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("1 active joints"))));
    assert!(find_rect(&ed.inspector(280.0, None), "P2JointTelemetry::lbl").is_some());
    assert!(find_rect(&ed.scene(), &format!("P2Handle_HingeAnchorA_{}", owner.to_bits())).is_none());
    ed.command("P2HingeBodyClear");
    assert!(matches!(ed.hinge(owner).connected_body, RuntimeBodyBinding::Entity { .. }));
    ed.state.toggle_pause();
    ed.state.step_play_frame(&mut ed.app);
    assert_eq!(ed.state.play_step_count, 1);
    let time = ed.app.world.resource::<me_app::Time>();
    assert_eq!(time.fixed_steps_this_frame, 1);
    assert!((time.elapsed_seconds - 1.0 / 60.0).abs() < 1e-7);
    ed.app.world.despawn(restored);
    ed.state.exit_play_mode(&mut ed.app);
    let restored_owner = ed.state.selected.unwrap();
    assert!(matches!(ed.hinge(restored_owner).connected_body, RuntimeBodyBinding::Entity { entity, stable_id: id }
        if id == stable_id && ed.app.world.get::<RigidBody2D>(entity).is_some()));
    assert!(!ed.state.scene_dirty);
    assert_eq!(ed.count(), count);
    assert_eq!(ed.app.world.resource::<PhysicsWorld2D>().joint_count(), 0);
}
