use super::{GYM, Verification, VerifyResult, history, open, run_steps};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::physics_2d as physics;
use crate::state::{FocusPanel, ViewportTab};
use me_base::{Mat4, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, OneWayPlatform2D, RigidBody2D};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::{event::{ElementState, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const PRESETS: [(&str, [f32; 2]); 4] = [
    ("P2OneWayPreset_Down", [0.0, -1.0]), ("P2OneWayPreset_Left", [-1.0, 0.0]),
    ("P2OneWayPreset_Right", [1.0, 0.0]), ("P2OneWayPreset_Up", [0.0, 1.0]),
];
const ARC: &str = "Slider_P2OneWayArc";

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    entity
}

fn command(editor: &mut Verification, name: &str) {
    assert!(physics::handle_command(name, &mut editor.state, &mut editor.app), "command {name}");
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
            &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
}

fn rect(tree: &UiTree, name: &str) -> UiRect { find_named_rect(tree, name).unwrap_or_else(|| panic!("missing {name}")) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn reveal(editor: &mut Verification, name: &str) -> UiRect {
    let tree = editor.tree();
    let control = rect(&tree, name);
    let inspector = rect(&tree, "InspectorBody");
    let offset = if control.y < inspector.y + 4.0 { control.y - inspector.y - 4.0 }
        else { (control.y + control.height + 4.0 - inspector.y - inspector.height).max(0.0) };
    if offset != 0.0 {
        editor.move_cursor(center(inspector));
        let tree = editor.tree();
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -offset / 66.0), Some(&tree), &mut editor.state, &mut editor.app);
    }
    rect(&editor.tree(), name)
}

fn control(editor: &mut Verification, name: &str) {
    let [x, y] = center(reveal(editor, name));
    assert_eq!(hover_name(&editor.tree(), x, y), name, "hit test {name}");
    editor.click_position([x, y]);
}

fn contains(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label.contains(text)))
}

fn platform(editor: &Verification, entity: Entity) -> OneWayPlatform2D {
    *editor.app.world.get::<OneWayPlatform2D>(entity).expect("OneWayPlatform2D")
}

pub(super) fn nodes(editor: &mut Verification) -> VerifyResult {
    select(editor, "Deck_Flat");
    editor.state.show_gizmos = true;
    let tree = editor.tree();
    for (id, _) in PRESETS {
        assert!(tree.iter().any(|(_, node)| node.name == format!("{id}::lbl")), "{id} label must bubble to the control");
    }
    let slot = rect(&tree, "scene_view");
    let game = rect(&tree, "game_view");
    let lines: Vec<_> = tree.iter().filter(|(_, node)| node.name == "scene_view::one_way_platform_arrow").map(|(_, node)| node).collect();
    assert!(!lines.is_empty(), "no Scene one-way lines");
    for node in lines {
        assert_eq!(node.style.corner_radius, 0.0);
        assert!(node.style.hit_test_transparent);
        let [x, y] = center(node.computed_rect);
        assert!(slot.contains(x, y) && !game.contains(x, y));
        assert_ne!(hover_name(&tree, x, y), "scene_view::one_way_platform_arrow");
    }
    Ok(())
}

pub(super) fn creation(editor: &mut Verification) -> VerifyResult {
    let before = history(editor)[0];
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    editor.click("Menu_Create2DOneWayPlatform");
    let created = editor.state.selected.expect("created platform selected");
    assert_eq!(platform(editor, created), OneWayPlatform2D::default());
    assert_eq!(editor.app.world.get::<RigidBody2D>(created).unwrap().kind, BodyKind::Fixed);
    assert!(matches!(editor.app.world.get::<Collider2D>(created).unwrap().shape, ColliderShape2D::Cuboid { .. }));
    assert_eq!(history(editor)[0], before + 1);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get_entity(created).is_err());
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(history(editor)[0], before + 1);

    let empty = editor.app.world.spawn(LocalTransform::default()).id();
    editor.state.select_entity(Some(empty), &editor.app);
    command(editor, "P2Add_OneWayPlatform2D");
    assert_eq!(platform(editor, empty), OneWayPlatform2D::default());
    assert!(find_named_rect(&editor.tree(), "P2OneWayMissingColWarn").is_some());
    control(editor, "P2OneWayAddBoxColBtn");
    assert!(editor.app.world.get::<Collider2D>(empty).is_some());
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-physics-2d");
    assert!(contains(&editor.tree(), "Already added"), "duplicate component reason");
    let before = history(editor);
    command(editor, "P2Add_OneWayPlatform2D");
    assert_eq!(history(editor), before);
    Ok(())
}

pub(super) fn fields(editor: &mut Verification) -> VerifyResult {
    let entity = select(editor, "Deck_Flat");
    for (id, up) in PRESETS {
        let before = history(editor)[0];
        control(editor, id);
        assert_eq!(platform(editor, entity).local_up, up);
        let selected = editor.tree().iter().find(|(_, node)| node.name == id).unwrap().1.style.fill_color;
        assert_eq!(selected, crate::theme_ext::pk::SEL);
        assert_eq!(history(editor)[0], before + 1);
    }
    editor.state.scene_dirty = false;
    let before = history(editor);
    let enter = |editor: &mut Verification, name: &str, value: &str| {
        assert!(physics::begin_field(name, &mut editor.state, &editor.app));
        editor.state.numeric_draft = value.into();
    };
    enter(editor, "CanvasEdit_P2_OneWayUp_0", "0");
    enter(editor, "CanvasEdit_P2_OneWayUp_1", "0");
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert!(contains(&editor.tree(), "Local Up cannot be zero"));
    key(editor, KeyCode::Escape, ModifiersState::empty());
    for (name, value) in [
        ("OneWayUp_0", "NaN"), ("OneWayArc_0", "0"), ("OneWayArc_0", "181"),
        ("OneWayPenetration_0", "-0.1"), ("OneWayPenetration_0", "5.0"),
    ] {
        enter(editor, &format!("CanvasEdit_P2_{name}"), value);
        key(editor, KeyCode::Enter, ModifiersState::empty());
        assert!(physics::has_one_way_draft(&editor.state), "invalid {name}={value} did not show a retained error");
        assert_eq!(platform(editor, entity), OneWayPlatform2D::default());
        assert_eq!(history(editor), before);
        assert!(!editor.state.scene_dirty);
        key(editor, KeyCode::Escape, ModifiersState::empty());
    }
    let root = &editor.state.project_root;
    let authored = fs::read_to_string(root.join(GYM))?;
    let bad = authored.replacen("local_up: (0.0, 1.0), surface_arc_deg: 120.0", "local_up: (0.0, 0.0), surface_arc_deg: 240.0", 1);
    assert_ne!(bad, authored);
    let path = root.join("handwritten.mscene.ron");
    fs::write(&path, bad)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let deck = select(editor, "Deck_Flat");
    let tree = editor.tree();
    let effective = platform(editor, deck).sanitized();
    assert_eq!((effective.local_up, effective.surface_arc_deg), ([0.0, 1.0], 180.0));
    assert!(contains(&tree, "Runtime uses (0, 1)") && contains(&tree, "Runtime uses 180"));
    assert!(!editor.state.scene_dirty);
    Ok(())
}

fn lines(editor: &mut Verification, entity: Entity) -> Vec<(Vec2, bool, [f32; 4])> {
    let view = Mat4::from_scale_rotation_translation(Vec3::new(0.02, 0.10, 1.0), me_base::Quat::IDENTITY, Vec3::new(-0.3, 0.0, 0.5));
    physics::one_way_segments(&mut editor.app, &editor.state, Vec2::new(1200.0, 720.0), view)
        .into_iter().filter(|line| line.entity == entity).map(|line| (line.end - line.start, line.dashed, line.color)).collect()
}

pub(super) fn sensor(editor: &mut Verification) -> VerifyResult {
    let deck = select(editor, "Deck_Flat");
    control(editor, "P2Trigger");
    assert!(editor.app.world.get::<Collider2D>(deck).unwrap().is_sensor);
    assert!(find_named_rect(&editor.tree(), "P2OneWaySensorWarn").is_some());
    for _ in 0..3 { physics::report_diagnostics(&mut editor.state, &mut editor.app); }
    let name = "Deck_Flat";
    let warnings: Vec<_> = editor.state.console_logs.iter().filter(|entry| entry.message.ends_with("OneWayOnSensorIgnored")).collect();
    assert_eq!(warnings.iter().filter(|entry| entry.message.contains(name)).count(), 1, "deduplicated Deck_Flat sensor warning");
    let sensor_lines = lines(editor, deck);
    assert!(!sensor_lines.is_empty() && sensor_lines.iter().all(|line| line.1 && line.2 == crate::theme_ext::pk::WARN));
    let before = history(editor)[0];
    control(editor, "P2OneWayConvertSolidBtn");
    assert!(!editor.app.world.get::<Collider2D>(deck).unwrap().is_sensor);
    assert!(lines(editor, deck).iter().all(|line| !line.1));
    assert_eq!(history(editor)[0], before + 1);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<Collider2D>(deck).unwrap().is_sensor);
    Ok(())
}

pub(super) fn gizmo(editor: &mut Verification) -> VerifyResult {
    for (name, direction) in [
        ("Deck_Flat", Vec2::NEG_Y), ("Deck_Slope30", Vec2::new(-0.5, -0.8660254)),
        ("Deck_Inverted", Vec2::Y), ("Deck_ParentMirror", Vec2::NEG_Y),
    ] {
        let deck = select(editor, name);
        let segments = lines(editor, deck);
        assert_eq!(segments.len(), 22);
        assert!((segments[1].0 - direction * 36.0).length() < 1e-4, "{name} visual normal");
    }
    let deck = select(editor, "Deck_Inverted");
    assert!(contains(&editor.tree(), "Inverted Ceiling"));
    control(editor, "P2OneWayEnabled");
    let disabled = lines(editor, deck);
    assert!(!disabled.is_empty() && disabled.iter().all(|segment| segment.1 && segment.2 == crate::theme_ext::pk::MUTED));
    editor.state.select_entity(None, &editor.app);
    assert!(lines(editor, deck).is_empty());
    editor.click("Scene2DBtn");
    let is_wireframe = |tree: &UiTree| tree.iter().any(|(_, node)| ["scene_view::one_way_platform_arrow", "scene_view::physics_outline"].contains(&node.name.as_str()));
    assert!(!editor.state.scene_is_2d && !is_wireframe(&editor.tree()));
    editor.click("Scene2DBtn");
    editor.state.viewport_tab = ViewportTab::Game;
    editor.state.open_dock_panel("game_view", "Game", &["scene_view"]);
    let tree = editor.tree();
    let game = rect(&tree, "game_view");
    for (_, node) in tree.iter().filter(|(_, node)| ["scene_view::one_way_platform_arrow", "scene_view::physics_outline"].contains(&node.name.as_str())) {
        let [x, y] = center(node.computed_rect);
        assert!(!game.contains(x, y), "Scene overlay escaped into Game");
    }
    Ok(())
}

pub(super) fn drag(editor: &mut Verification) -> VerifyResult {
    let deck = select(editor, "Deck_Flat");
    let points = reveal(editor, ARC);
    let x = |arc: f32| points.x + points.width * (arc - 1.0) / 179.0;
    let y = center(points)[1];
    let before = history(editor);
    assert!(!editor.state.scene_dirty);
    let sweep = |editor: &mut Verification| {
        editor.pointer([x(120.0), y], ElementState::Pressed);
        for angle in [110.0, 100.0, 90.0] { editor.move_cursor([x(angle), y]); }
        assert!((platform(editor, deck).surface_arc_deg - 90.0).abs() < 0.1);
        assert!(contains(&editor.tree(), "Half-angle ±45.0"));
    };
    sweep(editor);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer([x(90.0), y], ElementState::Released);
    assert_eq!(platform(editor, deck).surface_arc_deg, 120.0);
    assert_eq!(history(editor), before);
    assert!(!editor.state.scene_dirty);
    sweep(editor);
    editor.pointer([x(90.0), y], ElementState::Released);
    assert_eq!(history(editor)[0], before[0] + 1);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(platform(editor, deck).surface_arc_deg, 120.0);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert!((platform(editor, deck).surface_arc_deg - 90.0).abs() < 0.1);
    Ok(())
}

pub(super) fn narrow(editor: &mut Verification) -> VerifyResult {
    let entity = select(editor, "Deck_Sensor");
    let width = 200.0;
    for height in [900.0, 720.0, 640.0, 180.0] {
        let mut tree = UiTree::new();
        let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() });
        tree.set_root(body);
        let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), absolute_pos: Some([0.0; 2]), ..Default::default() });
        tree.add_child(body, content);
        physics::build_inspector(&mut tree, &editor.app, &editor.state, content, entity, width);
        tree.compute_layout(width, height);
        let x = rect(&tree, "CanvasEdit_P2_OneWayUp_0");
        let y = rect(&tree, "CanvasEdit_P2_OneWayUp_1");
        let slider = rect(&tree, ARC);
        let input = rect(&tree, "CanvasEdit_P2_OneWayArc_0");
        let [down, left, right, up] = PRESETS.map(|(name, _)| rect(&tree, name));
        let fix = rect(&tree, "P2OneWayConvertSolidBtn");
        assert!(y.y >= x.y + x.height && input.y >= slider.y + slider.height);
        assert_eq!(up.y, down.y);
        assert_eq!(left.y, right.y);
        assert!(left.y >= up.y + up.height);
        for button in [up, down, left, right] { assert!(button.width >= 84.0); }
        for control in [x, y, slider, input, up, down, left, right, fix] {
            assert!(control.width > 0.0 && control.x >= 0.0 && control.x + control.width <= width);
        }
        physics::register_focus(&mut tree, &editor.app, &editor.state);
        editor.state.focus_panel = FocusPanel::Inspector;
        editor.state.physics_ui.keyboard_target = Some("P2OneWayMenu".into());
        key(editor, KeyCode::Tab, ModifiersState::empty());
        if height == 180.0 { assert!(editor.state.insp_scroll > 0.0); }
        assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some("P2OneWayConvertSolidBtn"));
        key(editor, KeyCode::Tab, ModifiersState::SHIFT);
        assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some("P2OneWayMenu"));
    }
    Ok(())
}

pub(super) fn drop_telemetry(editor: &mut Verification, active: bool) -> bool {
    let deck = select(editor, "Deck_Flat");
    let tree = editor.tree();
    let label = if active { "Pass-through active: 1 actor" } else { "Active · Pass-through: 0" };
    let segments = lines(editor, deck);
    contains(&tree, label) && !segments.is_empty() && segments.iter().all(|segment| segment.1 == active)
}

pub(super) fn save_reopen(editor: &mut Verification) -> VerifyResult {
    let path = editor.state.project_root.join(GYM);
    let guid_path = me_asset::AssetMeta::sidecar_path(&path);
    let guid_bytes = fs::read(guid_path)?;
    let authored = fs::read(&path)?;
    let deck = select(editor, "Deck_ParentMirror");
    command(editor, "P2OneWayPreset_Left");
    let expected = platform(editor, deck);
    editor.state.save_current_scene(&mut editor.app);
    let result = (|| -> VerifyResult {
        assert!(!editor.state.scene_dirty);
        assert_eq!(fs::read(me_asset::AssetMeta::sidecar_path(&path))?, guid_bytes);
        open(editor, GYM)?;
        let deck = select(editor, "Deck_ParentMirror");
        assert_eq!(platform(editor, deck), expected);
        assert!(!editor.state.scene_dirty);
        Ok(())
    })();
    fs::write(path, authored)?;
    result
}

pub(super) fn dirty_play(editor: &mut Verification) -> VerifyResult {
    open(editor, GYM)?;
    select(editor, "Deck_ParentMirror");
    command(editor, "P2OneWayPreset_Down");
    command(editor, "P2OneWayPreset_Left");
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(history(editor), [1, 1]);
    assert!(editor.state.scene_dirty);
    let trace = editor.state.project_root.parent().unwrap().join(Path::new("gym-editor-dirty.json"));
    run_steps(editor, 153, &trace)
}
