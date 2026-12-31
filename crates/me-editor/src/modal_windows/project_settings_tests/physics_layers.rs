use super::{Editor, hover_name, rect};
use me_physics::PhysicsLayerMatrix;
use me_project::physics_layers::{PHYSICS_LAYERS_PATH, ProjectPhysicsLayers};
use me_ui::{UiTree, WidgetKind};
use std::fs;
use winit::{event::MouseScrollDelta, keyboard::KeyCode};

fn click_matrix(editor: &mut Editor, id: &str) {
    let mut steps_left = None;
    loop {
        let tree = editor.tree();
        let pane = rect(&tree, "SettingsPane");
        let control = rect(&tree, id);
        let content = rect(&tree, "SettingsPhysicsContent");
        let point = [control.x + 0.5 * control.width, control.y + 0.5 * control.height];
        let hover = hover_name(&tree, point[0], point[1]);
        let scroll = editor.state.physics_ui.settings_scroll;
        let limit = (content.height + 24.0 - pane.height).max(0.0);
        let geometry = || format!("{id}: pane={pane:?} control={control:?} hover={hover:?} content_height={} scroll={scroll}/{limit}", content.height);
        assert!(point[0] >= pane.x && point[0] < pane.x + pane.width, "Control center outside pane width: {}", geometry());
        if pane.contains(point[0], point[1]) {
            assert_eq!(hover, id, "Control center is not clickable: {}", geometry());
            editor.click_tree(&tree, point);
            return;
        }

        let direction = if point[1] < pane.y { -1.0 } else { 1.0 };
        let remaining = if direction < 0.0 { scroll } else { limit - scroll };
        assert!(remaining > 0.0, "Control still clipped at the scroll boundary: {}", geometry());
        if let Some(steps) = &mut steps_left {
            assert!(*steps > 0, "Control still clipped after scrolling its available range: {}", geometry());
            *steps -= 1;
        }
        let wheel_at = [pane.x + pane.width * 0.5, pane.y + pane.height * 0.5];
        editor.move_pointer(&tree, wheel_at);
        editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -3.0 * direction), Some(&tree), &mut editor.state, &mut editor.app);
        let next_scroll = editor.state.physics_ui.settings_scroll;
        let advance = (next_scroll - scroll) * direction;
        assert!(advance > 0.0, "Wheel did not advance toward the control: {} next_scroll={next_scroll}", geometry());
        steps_left.get_or_insert_with(|| ((remaining - advance).max(0.0) / advance).ceil() as usize);
    }
}

fn node_text(tree: &UiTree, id: &str) -> String {
    let node = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
    match &node.kind {
        WidgetKind::Label { text, .. } => text.clone(),
        WidgetKind::Button { label, .. } => label.clone(),
        _ => panic!("Unexpected widget {id}"),
    }
}

#[test]
fn project_settings_physics_navigation_and_scroll_fit_a_short_narrow_window() {
    use crate::{modal_windows::SETTINGS_NAV, state::SettingsCategory};
    let mut editor = Editor::new([1000.0, 900.0]);
    let folder = editor.state.project_root.join("ProjectSettings");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("TagManager.ron"), r#"(schema_version:1,tags:[],layers:[(25,"Shared collision name A"),(31,"Shared collision name B")])"#).unwrap();
    editor.state.tag_layers = crate::state::tag_layers::Settings::load(&editor.state.project_root);
    editor.settings("SettingsCat_Physics");
    editor.size = [420.0, 280.0];
    let tree = editor.tree();
    let dialog = rect(&tree, "ModalDialog");
    assert!(dialog.y >= 0.0 && dialog.y + dialog.height <= editor.size[1], "{dialog:?}");
    for (id, _, _, _) in SETTINGS_NAV { super::hit(&tree, id, Some("SettingsNav"), 0.5); }

    let pane = rect(&tree, "SettingsPane");
    let heading = rect(&tree, "SetPhys3d::hdr");
    assert!(pane.contains(heading.x + 0.5 * heading.width, heading.y + 0.5 * heading.height));
    assert!(rect(&tree, "SettingsPhysicsContent").height > pane.height);

    click_matrix(&mut editor, "PhysicsLayersPair_0_0_7");
    assert!(editor.state.physics_ui.settings_scroll > 0.0);
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_0_0_7").starts_with("Off"));
    click_matrix(&mut editor, "PhysicsLayersTargetGroup_3");
    let tree = editor.tree();
    let left = rect(&tree, "PhysicsLayersPair_0_0_24");
    let first_right = rect(&tree, "PhysicsLayersPair_0_0_25");
    let last_right = rect(&tree, "PhysicsLayersPair_0_0_31");
    assert_eq!(left.y, first_right.y);
    assert_eq!(first_right.x, last_right.x);
    assert!(left.x + left.width <= first_right.x && first_right.x + first_right.width <= pane.x + pane.width);
    for (id, slot) in [("PhysicsLayersPair_0_0_25", 25), ("PhysicsLayersPair_0_0_31", 31)] {
        assert!(node_text(&editor.tree(), id).starts_with(&format!("On · {slot} · Shared")));
        click_matrix(&mut editor, id);
        assert!(node_text(&editor.tree(), id).starts_with(&format!("Off · {slot} · Shared")));
    }
    editor.click("SettingsCat_Tags");
    assert_eq!(editor.state.settings_category, SettingsCategory::TagsLayers);
    editor.click("SettingsCat_Physics");
    assert_eq!(editor.state.settings_category, SettingsCategory::Physics);
    assert_eq!(editor.state.physics_ui.settings_scroll, 0.0);
}

#[test]
fn project_settings_physics_layers_edits_both_dimensions_at_short_height() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let folder = editor.state.project_root.join("ProjectSettings");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("TagManager.ron"), r#"(schema_version:1,tags:[],layers:[(31,"NPC Sensors")])"#).unwrap();
    editor.state.tag_layers = crate::state::tag_layers::Settings::load(&editor.state.project_root);
    editor.settings("SettingsCat_Physics");
    editor.size = [620.0, 335.0];
    let history = editor.history();
    let dirty = editor.state.scene_dirty;
    click_matrix(&mut editor, "PhysicsLayersTargetGroup_3");
    let target = "PhysicsLayersPair_0_0_31";
    assert_eq!(node_text(&editor.tree(), target), "On · NPC Sensors (31)");
    click_matrix(&mut editor, target);
    assert_eq!(node_text(&editor.tree(), target), "Off · NPC Sensors (31)");
    editor.key(KeyCode::Space);
    assert_eq!(node_text(&editor.tree(), target), "On · NPC Sensors (31)");
    editor.key(KeyCode::Space);
    assert!(!editor.state.project_root.join(PHYSICS_LAYERS_PATH).exists());

    click_matrix(&mut editor, "PhysicsLayersSourceGroup_3");
    click_matrix(&mut editor, "PhysicsLayersSource_31");
    click_matrix(&mut editor, "PhysicsLayersTargetGroup_0");
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_0_31_0").starts_with("Off"));
    click_matrix(&mut editor, "PhysicsLayers3D");
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_1_31_0").starts_with("On"));
    click_matrix(&mut editor, "PhysicsLayersPair_1_31_1");
    click_matrix(&mut editor, "PhysicsLayersApply");
    let saved = ProjectPhysicsLayers::load(&editor.state.project_root).unwrap();
    assert!(!saved.allows(false, 0, 31) && !saved.allows(false, 31, 0));
    assert!(!saved.allows(true, 1, 31) && !saved.allows(true, 31, 1));
    assert!(saved.allows(true, 0, 31) && saved.allows(false, 1, 31));
    click_matrix(&mut editor, "PhysicsLayersReset");
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_1_31_1").starts_with("On"));
    click_matrix(&mut editor, "PhysicsLayersApply");
    let reset = ProjectPhysicsLayers::load(&editor.state.project_root).unwrap();
    assert!(reset.allows(true, 31, 1));
    assert!(!reset.allows(false, 31, 0));
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.scene_dirty, dirty);
}

#[test]
fn project_settings_physics_layers_preserves_draft_on_disk_conflict_and_in_play() {
    let mut editor = Editor::new([1600.0, 900.0]);
    editor.settings("SettingsCat_Physics");
    click_matrix(&mut editor, "PhysicsLayersPair_0_0_1");
    let path = editor.state.project_root.join(PHYSICS_LAYERS_PATH);
    let mut external = ProjectPhysicsLayers::default();
    external.set_pair(false, 0, 2, false);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = ron::ser::to_string(&external).unwrap();
    fs::write(&path, &bytes).unwrap();
    click_matrix(&mut editor, "PhysicsLayersApply");
    assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
    let tree = editor.tree();
    assert!(node_text(&tree, "PhysicsLayers::status").contains("Changed on disk"));
    assert!(node_text(&tree, "PhysicsLayersPair_0_0_1").starts_with("Off"));

    editor.click("SettingsCat_Time");
    editor.click("SettingsCat_Physics");
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_0_0_1").starts_with("Off"));
    editor.state.is_playing = true;
    let tree = editor.tree();
    for id in ["PhysicsLayersApply", "PhysicsLayersRevert", "PhysicsLayersPair_0_0_1"] {
        assert!(tree.iter().find(|(_, node)| node.name == id).unwrap().1.style.hit_test_transparent);
        assert!(crate::tool_actions::handle_tool_command(id, &mut editor.state, &mut editor.app));
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_0_0_1").starts_with("Off"));
    editor.state.is_playing = false;
    click_matrix(&mut editor, "PhysicsLayersRevert");
    let tree = editor.tree();
    assert!(node_text(&tree, "PhysicsLayersPair_0_0_1").starts_with("On"));
    assert!(node_text(&tree, "PhysicsLayersPair_0_0_2").starts_with("Off"));
}

#[test]
fn project_settings_physics_layers_loads_only_applied_settings_each_play_and_restores_edit_world() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let mut edit_layers = PhysicsLayerMatrix::default();
    edit_layers.layers_2d[2] &= !(1 << 2);
    editor.app.world.insert_resource(edit_layers);
    editor.settings("SettingsCat_Physics");
    click_matrix(&mut editor, "PhysicsLayersPair_0_0_1");
    click_matrix(&mut editor, "PhysicsLayersApply");
    click_matrix(&mut editor, "PhysicsLayers3D");
    click_matrix(&mut editor, "PhysicsLayersPair_1_0_1");
    editor.click("CloseModalBtn");
    assert_eq!(*editor.app.world.resource::<PhysicsLayerMatrix>(), edit_layers);
    let saved = ProjectPhysicsLayers::load(&editor.state.project_root).unwrap();
    assert!(!saved.allows(false, 0, 1) && saved.allows(true, 0, 1));

    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert_eq!(*editor.app.world.resource::<PhysicsLayerMatrix>(), PhysicsLayerMatrix { layers_2d: saved.layers_2d, layers_3d: saved.layers_3d });
    editor.state.exit_play_mode(&mut editor.app);
    assert!(!editor.state.is_playing);
    assert_eq!(*editor.app.world.resource::<PhysicsLayerMatrix>(), edit_layers);

    editor.settings("SettingsCat_Physics");
    assert!(node_text(&editor.tree(), "PhysicsLayersPair_1_0_1").starts_with("Off"));
    click_matrix(&mut editor, "PhysicsLayersApply");
    editor.click("CloseModalBtn");
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    let layers = editor.app.world.resource::<PhysicsLayerMatrix>();
    for rows in [&layers.layers_2d, &layers.layers_3d] {
        assert_eq!((rows[0] & (1 << 1), rows[1] & 1), (0, 0));
    }
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(*editor.app.world.resource::<PhysicsLayerMatrix>(), edit_layers);
}

#[test]
fn project_settings_physics_layers_rejects_invalid_file_at_play_start() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let path = editor.state.project_root.join(PHYSICS_LAYERS_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "(schema_version:2)").unwrap();
    let edit_layers = editor.app.world.get_resource::<PhysicsLayerMatrix>().copied();
    let history = editor.history();
    let dirty = editor.state.scene_dirty;

    editor.state.enter_play_mode_with(&mut editor.app, |_, _, _| panic!("Invalid collision layer settings started the script session"));

    assert!(!editor.state.is_playing);
    assert_eq!(editor.app.world.get_resource::<PhysicsLayerMatrix>().copied(), edit_layers);
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.scene_dirty, dirty);
    assert!(editor.state.console_logs.iter().any(|row| row.level == "ERR" && row.message.contains("InvalidPhysicsLayers") && row.message.contains("schema_version 1")));
}
