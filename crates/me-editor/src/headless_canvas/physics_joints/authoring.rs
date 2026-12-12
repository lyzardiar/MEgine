//! UI probes use approved control IDs, the production pointer router, and UiTree geometry.

use super::*;
use crate::theme_ext::pk;
use crate::state::{FocusPanel, FocusedInput};
use me_base::{Vec2, Vec3};
use me_ecs::{LocalTransform, ParentEntity};
use me_physics::{BodyKind, FixedJoint2D, HingeJoint2D, JointKind2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding, effective_joint_gizmo_2d, effective_runtime_joint_gizmo_2d};
use std::sync::Arc;
use winit::event::ElementState::{Pressed, Released};

const PICK: &str = "P2HingeBodyPick";
const MIN: &str = "CanvasEdit_P2_HingeLimitMin_0";
const AX: &str = "CanvasEdit_P2_HingeAnchorA_0";
const AY: &str = "CanvasEdit_P2_HingeAnchorA_1";

fn hinge(editor: &Verification, owner: Entity) -> HingeJoint2D { *editor.app.world.get::<HingeJoint2D>(owner).expect("missing HingeJoint2D") }
fn handle(owner: Entity, name: &str) -> String { format!("P2Handle_Hinge{name}_{}", owner.to_bits()) }
fn has(editor: &mut Verification, id: &str) -> bool { find_named_rect(&editor.tree(), id).is_some() }

fn project(editor: &mut Verification, point: Vec2) -> [f32; 2] {
    let view = rect(&editor.tree(), "scene_view");
    let [width, height] = crate::viewport_dimensions(&editor.app.world, [view.width, view.height]);
    let camera = editor.state.build_scene_camera(width as f32 / height as f32);
    let p = camera.proj * camera.view * point.extend(0.0).extend(1.0);
    [view.x + (1.0 + p.x / p.w) * view.width * 0.5, view.y + (1.0 - p.y / p.w) * view.height * 0.5]
}

fn bounds_agree(point: [f32; 2], expected: [f32; 2]) {
    assert!(Vec2::from_array(point).distance(Vec2::from_array(expected)) <= 1.0, "UI center {point:?} differs from {expected:?}");
}

fn start_drag(editor: &mut Verification, id: &str) -> [f32; 2] {
    let point = center(rect(&editor.tree(), id));
    assert_eq!(hover_name(&editor.tree(), point[0], point[1]), id, "joint handle must take pointer priority");
    editor.pointer(point, Pressed);
    point
}

fn geometry(editor: &Verification, owner: Entity) -> me_physics::EffectiveJointGizmo2D {
    effective_joint_gizmo_2d(&editor.app.world, owner, JointKind2D::Hinge).unwrap()
}

pub(super) fn isolation(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    assert!(has(editor, &handle(owner, "AnchorA")));
    let tree = editor.tree();
    let scene = rect(&tree, "scene_view");
    let game = rect(&tree, "game_view");
    for name in [PICK, "P2HingeBodyLocate", "P2HingeBodyClear", "P2HingeAutoAnchor"] {
        let (_, node) = tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing Inspector control {name}"));
        assert!(node.children.iter().all(|&id| tree.get(id).unwrap().name.contains("::")), "{name} has a non-transparent decoration");
    }
    let mut count = 0;
    for (_, node) in tree.iter().filter(|(_, n)| overlay(&n.name)) {
        let [x, y] = center(node.computed_rect);
        assert!(scene.contains(x, y) && !game.contains(x, y), "{} escaped Scene 2D", node.name);
        assert_eq!(node.style.corner_radius, 0.0, "{}", node.name);
        if node.name.starts_with("scene_view::") { assert_ne!(hover_name(&tree, x, y), node.name, "decoration consumes pointer"); }
        count += 1;
    }
    assert!(count >= 5);
    click(editor, "Scene2DBtn", false);
    assert!(!editor.state.scene_is_2d && editor.tree().iter().all(|(_, n)| !overlay(&n.name)));
    Ok(())
}

fn overlay(name: &str) -> bool {
    name.starts_with("P2Handle_") || ["scene_view::joint_", "scene_view::hinge_"].iter().any(|prefix| name.starts_with(prefix))
}

pub(super) fn create(editor: &mut Verification) -> VerifyResult {
    let host = select(editor, "MainCamera2D");
    for (menu, kind) in [("Menu_Component", "FixedJoint2D"), ("OpenAddCompBtn", "HingeJoint2D")] {
        assert!(editor.app.world.get::<RigidBody2D>(host).is_none());
        let tx = history(editor);
        click(editor, menu, menu == "OpenAddCompBtn");
        click(editor, "MenuSub_comp-physics-2d", false);
        let action = format!("P2Add_{kind}");
        click(editor, &action, false);
        assert_eq!(editor.app.world.get::<RigidBody2D>(host).unwrap().kind, BodyKind::Dynamic);
        let binding = if kind == "FixedJoint2D" { editor.app.world.get::<FixedJoint2D>(host).unwrap().connected_body }
            else { hinge(editor, host).connected_body };
        assert_eq!(binding, RuntimeBodyBinding::Unassigned);
        assert_eq!(history(editor), tx + 1);
        click(editor, menu, menu == "OpenAddCompBtn");
        click(editor, "MenuSub_comp-physics-2d", false);
        let tree = editor.tree();
        assert!(find_named_rect(&tree, &action).is_none() && text_present(&tree, "Already added"), "duplicate action still enabled");
        use crate::state::OpenMenu;
        let parent = if menu == "OpenAddCompBtn" { OpenMenu::AddComponent } else { OpenMenu::Component };
        super::super::physics::dismiss_submenu(editor, parent, "comp-physics-2d", key);
        assert_eq!(history(editor), tx + 1);
        undo(editor);
        assert!(editor.app.world.get::<RigidBody2D>(host).is_none() && editor.app.world.get::<FixedJoint2D>(host).is_none() && editor.app.world.get::<HingeJoint2D>(host).is_none());
        assert_eq!(history(editor), tx);
    }
    Ok(())
}

fn hier_drag(editor: &mut Verification, source: Entity, valid: bool) {
    let to = reveal(editor, PICK);
    let row = format!("EntityRow_{}", source.to_bits());
    let from = center(rect(&editor.tree(), &row));
    assert_eq!(hover_name(&editor.tree(), from[0], from[1]), row);
    editor.pointer(from, Pressed);
    editor.move_cursor([from[0] + 9.0, from[1]]);
    editor.state.hovered = hover_name(&editor.tree(), to[0], to[1]);
    assert_eq!(editor.state.hovered, PICK);
    editor.move_cursor(to);
    let tree = editor.tree();
    let border = tree.iter().find(|(_, node)| node.name == PICK).unwrap().1.style.border_color;
    let expected = if valid { crate::physics_2d::SOLID } else { pk::ERR };
    assert_eq!(border, expected, "wrong cue for drag source {source:?} (valid={valid})");
    editor.pointer(to, Released);
}

pub(super) fn pick(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    let pivot = editor.entity("Hinge_Pivot");
    click(editor, "P2HingeAutoAnchor", true);
    click(editor, "P2HingeBodyClear", true);
    assert_eq!(hinge(editor, owner).connected_body, RuntimeBodyBinding::Unassigned);
    click(editor, PICK, true);
    assert!(has(editor, "ConnectedBodyPopup"));
    let target = format!("P2ConnectedBody_{}", pivot.to_bits());
    let self_row = format!("P2ConnectedBody_{}", owner.to_bits());
    const SEARCH: &str = "P2ConnectedBodySearch";
    click(editor, SEARCH, false);
    editor.controls.handle_ime_commit("Limited_Arm", &mut editor.state);
    assert!(!has(editor, &self_row) && !has(editor, &target), "search did not filter targets and exclude the host");
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit("Hinge_Pivot", &mut editor.state);
    let tx = history(editor);
    click(editor, &target, false);
    assert_eq!(hinge(editor, owner).connected_body, RuntimeBodyBinding::Entity { entity: pivot, stable_id: 20 });
    assert_eq!(history(editor), tx + 1);
    let g = geometry(editor, owner);
    assert!(g.world_anchor_a.distance(g.world_anchor_b.unwrap()) <= 1e-5);
    click(editor, "P2HingeBodyClear", true);
    click(editor, "InspLockBtn", false);
    assert!(editor.state.inspector_locked);
    let tx = history(editor);
    hier_drag(editor, owner, false);
    assert_eq!(history(editor), tx);
    assert_eq!(hinge(editor, owner).connected_body, RuntimeBodyBinding::Unassigned);
    hier_drag(editor, pivot, true);
    assert_eq!(hinge(editor, owner).connected_body, RuntimeBodyBinding::Entity { entity: pivot, stable_id: 20 });
    assert_eq!(history(editor), tx + 1);
    Ok(())
}

pub(super) fn mirror(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    assert!(has(editor, "CanvasEdit_P2_HingeAnchorB_0"));
    click(editor, "P2HingeAutoAnchor", true);
    assert!(!has(editor, "CanvasEdit_P2_HingeAnchorB_0"));
    click(editor, "P2HingeAutoAnchor", true);
    assert!(has(editor, "CanvasEdit_P2_HingeAnchorB_0"));
    let parent = editor.app.world.spawn(LocalTransform::from_trs(Vec3::new(-4.5, 0.0, 0.0), me_base::Quat::IDENTITY, Vec3::new(-2.0, 1.5, 1.0))).id();
    let world = &mut editor.app.world;
    world.entity_mut(owner).insert(ParentEntity(parent));
    world.get_mut::<LocalTransform>(owner).unwrap().translation = [-1.5, 2.0, 0.0];
    editor.app.tick_edit_only();
    let before = geometry(editor, owner);
    assert!(before.world_anchor_a.distance(Vec2::new(1.5, 3.0)) <= 1e-5, "signed parent scaling");
    let tx = history(editor);
    click(editor, "P2HingeSnapBtn", true);
    assert_eq!(history(editor), tx + 1);
    let authored = geometry(editor, owner);
    assert!(authored.world_anchor_a.distance(authored.world_anchor_b.unwrap()) <= 1e-5);
    let expected = project(editor, authored.world_anchor_a);
    bounds_agree(center(rect(&editor.tree(), &handle(owner, "AnchorA"))), expected);
    runtime::play(editor);
    let physics = effective_runtime_joint_gizmo_2d(&editor.app.world, owner, JointKind2D::Hinge).unwrap();
    assert!(authored.world_anchor_a.distance(physics.world_anchor_a) <= 1e-5);
    assert!(authored.world_anchor_b.unwrap().distance(physics.world_anchor_b.unwrap()) <= 1e-5);
    editor.click("PlayButton");
    Ok(())
}

pub(super) fn anchors(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    editor.app.world.get_mut::<HingeJoint2D>(owner).unwrap().local_anchor_b = [-0.5, 0.0];
    let before = hinge(editor, owner);
    let from = start_drag(editor, &handle(owner, "AnchorA"));
    let target = [from[0] + 26.0, from[1] - 15.0];
    editor.move_cursor(target);
    let moved = hinge(editor, owner);
    assert_ne!(moved.local_anchor_a, before.local_anchor_a);
    assert_eq!(moved.local_anchor_b, before.local_anchor_b);
    assert_eq!(editor.state.selected, Some(owner));
    let geom = geometry(editor, owner);
    bounds_agree(project(editor, geom.world_anchor_a), target);
    assert!(geom.world_anchor_a.distance(geom.world_anchor_b.unwrap()) > 1e-3);
    assert!(editor.tree().iter().any(|(_, n)| n.name.starts_with("scene_view::joint_gap") && n.style.corner_radius == 0.0 &&
        n.style.fill_color == pk::WARN));
    editor.pointer(target, Released);
    let from = start_drag(editor, &handle(owner, "AnchorB"));
    let target = [from[0] - 18.0, from[1] - 10.0];
    editor.move_cursor(target);
    assert_eq!(hinge(editor, owner).local_anchor_a, moved.local_anchor_a);
    assert_ne!(hinge(editor, owner).local_anchor_b, moved.local_anchor_b);
    let geom = geometry(editor, owner);
    bounds_agree(project(editor, geom.world_anchor_b.unwrap()), target);
    editor.pointer(target, Released);
    Ok(())
}

pub(super) fn angles(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    let g = geometry(editor, owner);
    let pivot = project(editor, g.world_anchor_b.unwrap());
    let tree = editor.tree();
    for (name, deg) in [("Min", -60.0_f32), ("Max", 0.0)] {
        let point = center(rect(&tree, &handle(owner, name)));
        bounds_agree(point, arc(pivot, deg));
    }
    for id in ["scene_view::hinge_sector", "scene_view::hinge_needle"] {
        assert!(tree.iter().any(|(_, node)| node.name.starts_with(id)), "missing {id}");
    }
    for (side, destination, snapped) in [("Min", -43.0, -45.0), ("Max", 28.0, 30.0)] {
        start_drag(editor, &handle(owner, side));
        editor.controls.modifiers = ModifiersState::SHIFT;
        let point = arc(pivot, destination);
        editor.move_cursor(point);
        let limits = hinge(editor, owner).limits;
        let observed = if side == "Min" { limits.min_angle_deg } else { limits.max_angle_deg };
        assert!((observed - snapped).abs() < 1e-4, "{side} dragged to {observed}, expected {snapped}");
        editor.pointer(point, Released);
        editor.controls.modifiers = ModifiersState::empty();
        undo(editor);
    }
    click(editor, MIN, true);
    editor.controls.handle_ime_commit("-75", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(hinge(editor, owner).limits.min_angle_deg, -75.0);
    undo(editor);
    runtime::play(editor);
    runtime::step(editor, 90);
    let angle = editor.app.world.resource::<PhysicsWorld2D>().hinge_angle_deg(owner).unwrap();
    assert!((-62.0..=-58.0).contains(&angle), "clockwise stop angle={angle}");
    editor.click("PlayButton");
    Ok(())
}

fn arc(center: [f32; 2], degrees: f32) -> [f32; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [center[0] + 36.0 * c, center[1] - 36.0 * s]
}

pub(super) fn cancel_undo(editor: &mut Verification) -> VerifyResult {
    let owner = select(editor, "Limited_Arm");
    editor.app.world.get_mut::<HingeJoint2D>(owner).unwrap().local_anchor_b = [-0.5, 0.0];
    let before = hinge(editor, owner);
    let tx = history(editor);
    let dirty = editor.state.scene_dirty;
    for (name, native_handler) in [("AnchorA", false), ("Min", true)] {
        let from = start_drag(editor, &handle(owner, name));
        let to = [from[0] + 12.0, from[1] + 15.0];
        editor.move_cursor(to);
        assert_ne!(hinge(editor, owner), before);
        assert_eq!((history(editor), editor.state.scene_dirty), (tx, dirty));
        if native_handler { editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app); }
        else { key(editor, KeyCode::Escape, ModifiersState::empty()); }
        editor.pointer(to, Released);
        assert_eq!(hinge(editor, owner), before);
        assert_eq!((history(editor), editor.state.scene_dirty), (tx, dirty));
    }
    let from = start_drag(editor, &handle(owner, "AnchorA"));
    let to = [from[0] + 20.0, from[1] + 12.0];
    editor.move_cursor(to);
    editor.move_cursor([to[0] + 3.0, to[1]]);
    assert_eq!(history(editor), tx);
    editor.pointer([to[0] + 3.0, to[1]], Released);
    let committed = hinge(editor, owner);
    assert_ne!(committed, before);
    assert_eq!(history(editor), tx + 1);
    undo(editor);
    assert_eq!(hinge(editor, owner), before);
    redo(editor);
    assert_eq!(hinge(editor, owner), committed);
    Ok(())
}

pub(super) fn recover(editor: &mut Verification) -> VerifyResult {
    let orphan = select(editor, "Orphaned_Crate");
    assert_eq!(hinge(editor, orphan).connected_body, RuntimeBodyBinding::Missing(40));
    missing_slot(editor);
    assert!(!has(editor, &handle(orphan, "AnchorB")));
    open(editor, MAIN)?;
    let pivot = editor.entity("Removable_Anchor");
    click(editor, &format!("EntityRow_{}", pivot.to_bits()), false);
    key(editor, KeyCode::Delete, ModifiersState::empty());
    let orphan = select(editor, "Orphaned_Crate");
    assert_eq!(hinge(editor, orphan).connected_body, RuntimeBodyBinding::Missing(40));
    missing_slot(editor);
    undo(editor);
    let restored = editor.entity("Removable_Anchor");
    assert_eq!(hinge(editor, orphan).connected_body, RuntimeBodyBinding::Entity { entity: restored, stable_id: 40 });
    editor.app.world.entity_mut(restored).remove::<RigidBody2D>();
    select(editor, "Orphaned_Crate");
    let tree = editor.tree();
    assert!(text_present(&tree, "Connected target requires a RigidBody 2D"));
    assert_eq!(tree.iter().find(|(_, n)| n.name == PICK).unwrap().1.style.border_color, pk::WARN);
    click(editor, "P2JointAddBodyToTarget", true);
    assert!(editor.app.world.get::<RigidBody2D>(restored).is_some());
    assert_eq!(hinge(editor, orphan).connected_body, RuntimeBodyBinding::Entity { entity: restored, stable_id: 40 });
    Ok(())
}

fn missing_slot(editor: &mut Verification) {
    let tree = editor.tree();
    assert!(text_present(&tree, "Connected GameObject was deleted"));
    assert!(tree.iter().any(|(_, n)| n.name.starts_with("P2HingeBodyPick::")
        && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text.ends_with("#40)"))));
    assert_eq!(tree.iter().find(|(_, n)| n.name == PICK).unwrap().1.style.border_color, pk::ERR);
}

pub(super) fn narrow(editor: &mut Verification) -> VerifyResult {
    let mut sizes = Vec::new();
    for (dimensions, wanted) in [(WIDE, None), ([1024, 720], None), ([880, 640], Some(200.0))] {
        let mut ui = Verification::with_gpu(&editor.state.project_root, dimensions, Arc::clone(&editor.gpu));
        ui.state.apply_layout(EditorLayout::TwoByThree);
        open(&mut ui, MAIN)?;
        let owner = select(&mut ui, "Limited_Arm");
        if let Some(wanted) = wanted { set_inspector_width(&mut ui, wanted); }
        let tree = ui.tree();
        let body = rect(&tree, "InspectorBody");
        let ids = [PICK, "P2HingeBodyLocate", "P2HingeBodyClear", "P2HingeEnabled", "P2HingeCollide", "P2HingeAutoAnchor",
            "P2HingeSnapBtn", AX, AY, "CanvasEdit_P2_HingeAnchorB_0", "CanvasEdit_P2_HingeAnchorB_1",
            "P2HingeUseLimits", MIN, "CanvasEdit_P2_HingeLimitMax_0"];
        let controls: Vec<_> = ids.iter().map(|id| rect(&tree, id)).collect();
        for (i, (id, a)) in ids.iter().zip(&controls).enumerate() {
            assert!(a.width >= 20.0 && a.x >= body.x - 0.5 && a.x + a.width <= body.x + body.width + 0.5, "{id} exceeds Inspector: {a:?} inside {body:?}");
            for b in &controls[..i] {
                assert!(a.x >= b.x + b.width - 0.5 || b.x >= a.x + a.width - 0.5 || a.y >= b.y + b.height - 0.5 || b.y >= a.y + a.height - 0.5, "{id} overlaps another field");
            }
        }
        if wanted.is_some() {
            let (x, y) = (rect(&tree, AX), rect(&tree, AY));
            assert!(x.width >= 150.0 && y.width >= 150.0 && y.y >= x.y + x.height - 0.5);
        }
        click(&mut ui, AX, true);
        assert_eq!((ui.state.focus_panel, ui.state.focused_input), (FocusPanel::Inspector, FocusedInput::InspectorCanvas));
        let tx = history(&ui);
        let before = hinge(&ui, owner);
        let gizmo = ui.state.gizmo_mode;
        for key_code in [KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::Delete] {
            key(&mut ui, key_code, ModifiersState::empty());
        }
        assert_eq!(ui.state.selected, Some(owner));
        assert_eq!(history(&ui), tx);
        assert_eq!(hinge(&ui, owner), before);
        assert_eq!(ui.state.gizmo_mode, gizmo);
        assert!(ui.app.world.get_entity(owner).is_ok());
        sizes.push(json!({ "window": dimensions, "inspector_width": body.width, "controls_checked": ids.len() }));
    }
    write_json(&editor.state.project_root.parent().unwrap().join("narrow.json"), &sizes)
}

fn set_inspector_width(editor: &mut Verification, width: f32) {
    let body = rect(&editor.tree(), "InspectorBody");
    let (path, split_width) = editor.state.dock_split_rects.borrow().iter()
        .filter(|(_, axis, rect)| *axis == me_ui::dock::SplitAxis::Horizontal && rect.x < body.x && rect.x + rect.width >= body.x + body.width - 1.0)
        .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, rect)| (path.clone(), rect.width)).expect("Inspector horizontal split");
    let ratio = editor.state.dock.get_split_ratio(&path).unwrap();
    editor.state.dock.set_split_ratio(&path, ratio + (body.width - width) / split_width);
    let actual = rect(&editor.tree(), "InspectorBody").width;
    assert!((actual - width).abs() <= 1.0, "expected {width}px Inspector, got {actual:.1}px");
}
