use super::*;
use me_ecs::ParentEntity;
use me_ui::{WidgetKind, icons::lucide};

fn assert_checked(editor: &mut Inspector, row_id: &str) {
    let tree = editor.tree();
    let (_, row) = tree.iter().find(|(_, node)| node.name == row_id).unwrap();
    assert!(row.children.iter().any(|&id| matches!(tree.get(id).unwrap().kind,
        WidgetKind::Icon { glyph: lucide::CHECK, .. })), "{row_id} has no check mark");
}

#[test]
fn inspector_tag_menu_commits_each_tag_and_checks_the_restored_value() {
    let mut editor = Inspector::new();
    let owner = editor.spawn("Tagged", [1.0; 3]);
    let other = editor.spawn("Other", [1.0; 3]);
    editor.app.world.entity_mut(owner).insert(SceneTag("Initial".into()));
    editor.select(owner);
    editor.click("InspLockBtn");
    editor.select(other);
    let depth = editor.count();

    for (row, expected) in ["Untagged", "MainCamera", "Player", "Respawn", "Finish", "EditorOnly", "GameController"].iter().enumerate() {
        let id = format!("SetTag_{row}");
        editor.click("InspTagPick");
        editor.click(&id);
        assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, *expected);
        assert_eq!(editor.count(), depth + 1);
        editor.click("InspTagPick");
        assert_checked(&mut editor, &id);
        editor.click(&id);
        assert_eq!(editor.count(), depth + 1);
        editor.history(false);
        assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, "Initial");
        assert_eq!(editor.count(), depth);
        assert!(editor.app.world.get::<SceneTag>(other).is_none());
    }
}

#[test]
fn inspector_layer_menu_maps_each_row_without_modifying_children() {
    let mut editor = Inspector::new();
    let owner = editor.spawn("Parent", [1.0; 3]);
    let child = editor.spawn("Child", [1.0; 3]);
    editor.app.world.entity_mut(owner).insert(SceneLayer(12));
    editor.app.world.entity_mut(child).insert((ParentEntity(owner), SceneLayer(19)));
    editor.select(owner);
    let depth = editor.count();

    for (row, expected) in [0, 1, 2, 4, 5, 6, 7, 8].into_iter().enumerate() {
        let id = format!("SetLayer_{row}");
        editor.click("InspLayerPick");
        editor.click(&id);
        assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, expected);
        assert_eq!(editor.count(), depth + 1);
        editor.click("InspLayerPick");
        assert_checked(&mut editor, &id);
        editor.click(&id);
        assert_eq!(editor.count(), depth + 1);
        assert_eq!(editor.app.world.get::<SceneLayer>(child).unwrap().0, 19);
        editor.history(false);
        assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, 12);
        assert_eq!(editor.count(), depth);
    }
}

#[test]
fn settings_time_controls_drive_play_clock_and_fixed_steps() {
    use me_app::Time;
    use std::time::{Duration, Instant};

    let mut editor = Inspector::new();
    assert!(crate::control_actions::handle_unity_command("OpenProjectSettingsBtn", &mut editor.state, &mut editor.app, None));
    editor.click("SettingsCat_Time");
    editor.click("FixedHz_30");
    assert_eq!(editor.app.world.resource::<Time>().fixed_dt, 1.0 / 30.0);

    let tree = editor.tree();
    let rect = find_rect(&tree, "Slider_TimeScale").unwrap();
    let y = rect.y + rect.height * 0.5;
    editor.move_to(&tree, rect.x + rect.width * 0.5, y);
    editor.button(&tree, ElementState::Pressed);
    editor.move_to(&tree, rect.x + rect.width * 0.25, y);
    editor.button(&tree, ElementState::Released);
    assert!((editor.state.time_scale - 0.5).abs() < 0.01);

    let start = Instant::now();
    editor.state.is_playing = true;
    editor.state.play_clock = Some(start);
    crate::script_debug_ui::advance_clock_frame(&mut editor.state, &mut editor.app, start + Duration::from_millis(110), |_, app, dt| app.tick(dt));
    let time = editor.app.world.resource::<Time>();
    assert!((time.delta_seconds - 0.055).abs() < 0.001);
    assert_eq!(time.fixed_steps_this_frame, 1);
    crate::script_debug_ui::advance_clock_frame(&mut editor.state, &mut editor.app, start + Duration::from_millis(220), |_, app, dt| app.tick(dt));
    assert_eq!(editor.app.world.resource::<Time>().fixed_steps_this_frame, 2);

    editor.state.is_playing = false;
    editor.click("ResetTimeScaleBtn");
    assert_eq!(editor.state.time_scale, 1.0);
    for (id, expected) in [("FixedHz_60", 1.0 / 60.0), ("FixedHz_120", 1.0 / 120.0)] {
        editor.click(id);
        assert_eq!(editor.app.world.resource::<Time>().fixed_dt, expected);
    }
    assert!(crate::tool_actions::handle_tool_command("FixedHz_50", &mut editor.state, &mut editor.app));
    assert_eq!(editor.app.world.resource::<Time>().fixed_dt, 1.0 / 50.0);
    let fresh = Inspector::new();
    assert_eq!(fresh.state.time_scale, 1.0);
    assert_eq!(fresh.app.world.resource::<Time>().fixed_dt, 1.0 / 60.0);
}

#[test]
fn settings_tags_page_and_inspector_edits_survive_scene_roundtrip() {
    let mut editor = Inspector::new();
    let owner = editor.spawn("Settings owner", [1.0; 3]);
    let other = editor.spawn("Settings other", [1.0; 3]);
    editor.select(owner);
    assert!(crate::control_actions::handle_unity_command("OpenProjectSettingsBtn", &mut editor.state, &mut editor.app, None));
    editor.click("SettingsCat_Tags");
    let tree = editor.tree();
    for index in 0..crate::theme_ext::UNITY_TAGS.len() {
        assert!(find_rect(&tree, &format!("SetTL::t{index}")).is_some());
    }
    for &(layer, _) in crate::theme_ext::UNITY_LAYERS {
        assert!(find_rect(&tree, &format!("SetTL::l{layer}")).is_some());
    }
    editor.click("CloseModalBtn");
    editor.click("InspTagPick");
    editor.click("SetTag_2");
    editor.click("InspLayerPick");
    editor.click("SetLayer_4");
    assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, "Player");
    assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, 5);
    assert!(editor.app.world.get::<SceneTag>(other).is_none());
    assert!(editor.app.world.get::<SceneLayer>(other).is_none());

    let snapshot = me_scene::capture_scene_snapshot(&mut editor.app.world, "Tags and layers");
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let path = stage.path().join("scene.mscene.ron");
    me_scene::save_scene_ron(&path, &snapshot).unwrap();
    let loaded = me_scene::load_scene_ron(&path).unwrap();
    let mut restored = me_ecs::World::new();
    let map = me_scene::restore_scene_snapshot(&mut restored, &loaded);
    assert_eq!(restored.get::<SceneTag>(map[&owner.to_bits()]).unwrap().0, "Player");
    assert_eq!(restored.get::<SceneLayer>(map[&owner.to_bits()]).unwrap().0, 5);
    assert_eq!(restored.get::<SceneTag>(map[&other.to_bits()]).unwrap().0, "");
    assert_eq!(restored.get::<SceneLayer>(map[&other.to_bits()]).unwrap().0, 0);
}

fn project_row(editor: &mut Inspector, picker: &str) -> String {
    editor.click(picker);
    let tree = editor.tree();
    let id = tree.iter().find(|(_, row)| row.name.starts_with("ProjectNamePick_") && !row.name.contains("::"))
        .expect("custom project option").1.name.clone();
    id
}

#[test]
fn project_tags_layers_editor_reopens_assigns_and_preserves_existing_scene_values() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let mut editor = Inspector::new();
    editor.state.project_root = root.clone();
    let owner = editor.spawn("Tag owner", [1.0; 3]);
    let other = editor.spawn("Other", [1.0; 3]);
    editor.select(owner);
    editor.state.scene_dirty = false;
    let depth = editor.count();
    assert!(crate::control_actions::handle_unity_command("OpenProjectSettingsBtn", &mut editor.state, &mut editor.app, None));
    editor.click("SettingsCat_Tags");
    editor.click("TagManagerTag");
    editor.input.handle_ime_commit("传送门", &mut editor.state);
    editor.click("TagManagerAdd");
    editor.click("TagManagerPrevLayer"); // Wrap from 9 to 31.
    editor.click("TagManagerLayer");
    editor.input.handle_ime_commit("Portal FX", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    editor.click("CloseModalBtn");
    assert_eq!(editor.count(), depth);
    assert!(!editor.state.scene_dirty);
    assert!(root.join("ProjectSettings/TagManager.ron").is_file());
    let fresh = EditorState::for_project(root.clone(), root.clone());
    assert_eq!(crate::state::tag_layers::layer_label(&fresh, 31), "Portal FX (31)");
    editor.state.tag_layers = fresh.tag_layers;
    let tag = project_row(&mut editor, "InspTagPick");
    editor.click(&tag);
    let layer = project_row(&mut editor, "InspLayerPick");
    editor.click(&layer);
    assert_eq!(editor.count(), depth + 2);
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, "传送门");
    assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, 31);
    editor.history(false);
    assert_ne!(editor.app.world.get::<SceneLayer>(owner).map(|l| l.0), Some(31));
    editor.history(true);
    for (picker, id) in [("InspTagPick", &tag), ("InspLayerPick", &layer)] {
        editor.click(picker);
        assert_checked(&mut editor, id);
        editor.click(id);
    }
    assert_eq!(editor.count(), depth + 2);
    editor.select(other);
    assert!(crate::control_actions::handle_unity_command(&tag, &mut editor.state, &mut editor.app, None));
    assert!(editor.app.world.get::<SceneTag>(other).is_none());
    editor.select(owner);
    editor.click("InspLayerPick");
    editor.click("SettingsCat_Tags");
    editor.click("TagManagerPrevLayer");
    editor.click("TagManagerClearLayer");
    editor.click("TagManagerUnlist");
    editor.click("CloseModalBtn");
    assert_eq!(editor.count(), depth + 2);
    assert_eq!(crate::state::tag_layers::layer_label(&editor.state, 31), "Layer 31");

    let scene = me_scene::capture_scene_snapshot(&mut editor.app.world, "Unlisted project names");
    let path = root.join("test.mscene.ron");
    me_scene::save_scene_ron(&path, &scene).unwrap();
    let mut restored = me_ecs::World::new();
    let map = me_scene::restore_scene_snapshot(&mut restored, &me_scene::load_scene_ron(&path).unwrap());
    assert_eq!(restored.get::<SceneTag>(map[&owner.to_bits()]).unwrap().0, "传送门");
    assert_eq!(restored.get::<SceneLayer>(map[&owner.to_bits()]).unwrap().0, 31);
}

#[test]
fn settings_fixed_tick_buttons_retime_a_running_animation() {
    use me_anim::anim2d::{AnimationClip2D, ClipRef};
    use me_asset::{AssetMeta, ImporterKind};
    use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationRuntime2D};
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/time-panel");
    std::fs::create_dir_all(&scratch).unwrap();
    let stage = me_project::StagingDir::new(&scratch).unwrap();
    let root = stage.path();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let relative = "assets/TimePanel.anim2d.ron";
    let path = root.join(relative);
    std::fs::write(&path, AnimationClip2D::default().to_ron().unwrap()).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::Animation2DClip);
    meta.write(&path).unwrap();
    let mut editor = Inspector::new();
    let mut authored = AnimationPlayer2D::default();
    authored.driver = AnimationDriver2D::Timeline(ClipRef { guid: meta.guid, path: relative.into() });
    let player = editor.app.world.spawn(authored).id();
    let assets = AnimationAssets2D::load(&mut editor.app.world, root).unwrap();
    AnimationRuntime2D::begin(&mut editor.app.world, assets);
    assert!(crate::control_actions::handle_unity_command("OpenProjectSettingsBtn", &mut editor.state, &mut editor.app, None));
    editor.click("SettingsCat_Time");
    editor.state.is_playing = true;
    editor.click("FixedHz_30");
    editor.app.tick_fixed_once();
    let tick = |editor: &Inspector| editor.app.world.resource::<AnimationRuntime2D>().frame(player).unwrap().tick.unwrap();
    assert!((tick(&editor) - 2.0).abs() < 1e-6);
    editor.click("FixedHz_120");
    editor.app.tick_fixed_once();
    assert!((tick(&editor) - 2.5).abs() < 1e-6);
}

#[test]
fn scene_replacement_discards_focused_3d_gravity_draft_without_selection() {
    use me_physics::PhysicsSettings3D;
    let mut editor = Inspector::new();
    editor.state.select_entity(None, &editor.app);
    assert!(crate::control_actions::handle_unity_command("OpenProjectSettingsBtn", &mut editor.state, &mut editor.app, None));
    editor.click("SettingsCat_Physics");
    editor.click("Input_Phys3dGravY");
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    editor.input.handle_ime_commit("42", &mut editor.state);
    let before = *editor.app.world.resource::<PhysicsSettings3D>();
    editor.state.reset_scene_editor_state(&mut editor.app);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert!(editor.state.numeric_field.is_none());
    assert!(!crate::inspector_components::physics_3d::commit_field(&mut editor.state, &mut editor.app, true));
    assert_eq!(*editor.app.world.resource::<PhysicsSettings3D>(), before);
}
