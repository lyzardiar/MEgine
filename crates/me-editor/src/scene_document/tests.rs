use super::*;
use me_scene::{CanvasComponentEdit, SceneName, SceneOp, TransactionBatch, UiText};
use me_scene_importer::load_scene_ron;
use std::{fs, time::{SystemTime, UNIX_EPOCH}};

const RELATIVE: &str = "assets/scenes/LegacyLiteral.mscene.ron";
const LEGACY: &str = r#"<link="legacy_id">旧版字面量</link>"#;

fn text_entity(app: &mut App) -> me_ecs::Entity {
    app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world)
        .find_map(|(entity, name)| (name.0 == "Txt_LegacyLiteral").then_some(entity)).unwrap()
}

fn save(state: &mut EditorState, app: &mut App) {
    let count = |state: &EditorState| state.console_logs.iter().filter(|entry| entry.message.starts_with("Saved scene -> ")).count();
    let before = count(state);
    assert!(crate::control_actions::handle_unity_command("SaveSceneBtn", state, app, None));
    assert_eq!(count(state), before + 1, "{}", state.status_message);
    assert!(!state.scene_dirty);
}

#[test]
fn scene_writer_conflict_preserves_draft_until_retry_and_rechecks_stale_revision() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.new_2d_scene(&mut app);
    crate::scene_recovery::bind_native(&mut state);
    state.set_scene_recovery_interval(Some(std::time::Duration::from_secs(1)));
    assert!(state.try_save_current_scene(&mut app));
    let path = state.active_scene_path.clone().unwrap();
    let original = fs::read(&path).unwrap();
    let mut other = EditorState::for_project(root.clone(), root.join("assets"));
    let mut second = crate::build_editor_app(true);
    other.open_scene_document(&path, &mut second).unwrap();
    let entity_bits = state.selected.unwrap().to_bits();
    state.commit_tx(&mut app, TransactionBatch { label: "Edit".into(), ops: vec![
        SceneOp::SetName { entity_bits, name: "Saved after retry".into() },
    ] }).unwrap();
    crate::scene_recovery::write_before_play(&mut state, &mut app);
    let snapshot = fs::read_dir(root.join("Library/SceneRecovery")).unwrap().map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "snapshot")).unwrap();
    with_scene_writer(&root, &path, || {
        assert!(!state.try_save_current_scene(&mut app));
        assert!(state.status_message.contains("Another editor"));
        assert!(state.scene_dirty && snapshot.is_file());
        assert_eq!(fs::read(&path)?, original);
        Ok(())
    }).unwrap();
    assert!(state.try_save_current_scene(&mut app));
    assert!(!state.scene_dirty && !snapshot.exists());
    let saved = fs::read(&path).unwrap();
    assert_ne!(saved, original);
    assert!(!other.try_save_current_scene(&mut second));
    assert!(other.status_message.contains("changed on disk"));
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn lk09_editor_save_preserves_legacy_ron_and_existing_sidecar() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/canvas-text-links/task_15412f5c/lk09/editor-{nonce}"));
    let authored = r#"// LK-09: retain author formatting and literal markup.
(schema_version: 33, name: "旧版字面量场景", entities: [(
    stable_id: 7, name: "Txt_LegacyLiteral", tag: "", parent_id: None, sibling_index: 0,
    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
    rect_transform: Some(()), ui_text: Some((text: "<link=\"legacy_id\">旧版字面量</link>")),
)])
"#.replace('\n', "\r\n");
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    let path = root.join(RELATIVE);
    let meta = AssetMeta::sidecar_path(&path);
    let sidecar = format!("// Existing GUID and author formatting.\r\n{}\r\n",
        ron::ser::to_string_pretty(&AssetMeta::for_path(RELATIVE, ImporterKind::Scene), ron::ser::PrettyConfig::default()).unwrap().replace('\n', "\r\n"));
    fs::write(root.join("before.ron"), &authored).unwrap();
    fs::write(root.join("before.meta"), &sidecar).unwrap();
    fs::write(&path, &authored).unwrap();
    fs::write(&meta, &sidecar).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.auto_convert_legacy_scenes_on_load = false;
    state.open_scene_document(&path, &mut app).unwrap();
    let entity = text_entity(&mut app);
    let mut text = app.world.get::<UiText>(entity).unwrap().clone();
    assert_eq!(text.text, LEGACY);
    assert!(!text.rich_text && app.world.get::<me_scene::UiTextLinks>(entity).is_none());
    save(&mut state, &mut app);
    assert_eq!(fs::read(&path).unwrap(), authored.as_bytes());
    assert_eq!(fs::read(&meta).unwrap(), sidecar.as_bytes());

    text.text.push_str(" 已编辑");
    state.commit_tx(&mut app, TransactionBatch { label: "Edit legacy text".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::Text(Some(text.clone()))) },
    ] }).unwrap();
    assert!(state.scene_dirty);
    save(&mut state, &mut app);
    let edited = fs::read(&path).unwrap();
    assert_ne!(edited, authored.as_bytes());
    assert_eq!(load_scene_ron(&path).unwrap().name, "旧版字面量场景");
    assert_eq!(fs::read(&meta).unwrap(), sidecar.as_bytes());
    state.open_scene_document(&path, &mut app).unwrap();
    let reopened = text_entity(&mut app);
    assert_eq!(app.world.get::<UiText>(reopened), Some(&text));
    save(&mut state, &mut app);
    assert_eq!(fs::read(&path).unwrap(), edited);
    assert_eq!(fs::read(&meta).unwrap(), sidecar.as_bytes());
    println!("LK-09 no-op changed_bytes=0 edited_reopen=true second_noop=true meta_changed_bytes=0 before_blake3={} edited_blake3={} meta_blake3={} output={}",
        blake3::hash(authored.as_bytes()), blake3::hash(&edited), blake3::hash(sidecar.as_bytes()), root.display());
}

#[test]
fn imported_native_copy_rebinds_authored_environment_after_publication() {
    use crate::{preview_lighting, scene_ops::EnvironmentHdr};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    let scenes = assets.join("scenes");
    let scoped = assets.join("scoped");
    fs::create_dir_all(&scenes).unwrap();
    let settings = scoped.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let project_environment = "(ambient_intensity: 0.375)";
    fs::write(&settings, project_environment).unwrap();

    let source = scenes.join("Legacy.mscene");
    let authored = r#"{"texture":"sky.hdr","ambient_intensity":0.75,"hdr_sun_exclusion":{"center_uv":[0.25,0.5],"radius_deg":1.0}}"#;
    let document = format!(r#"{{"world":{{"entities":[{{"name":"Environment","components":{{"EnvironmentLight":{authored}}}}}]}}}}"#);
    fs::write(&source, &document).unwrap();
    let environment: me_project::LegacyEnvironment = serde_json::from_str(authored).unwrap();
    let preview = assets.join("Preview.hdr");
    let occupied = scenes.join("Occupied.mscene.ron");
    fs::write(&occupied, b"existing destination").unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    let notice = save_as::LEGACY_NOTICE.join(" ");
    let warning_count = |state: &EditorState| state.console_logs.iter().filter(|entry| entry.level == "WARN" && entry.message == notice).count();
    for (destination, project_scoped) in [(scoped.join("Copy.mscene.bin"), true), (scenes.join("Legacy_2.mscene.ron"), false)] {
        state.new_2d_scene(&mut app);
        state.active_scene_name = "Legacy.mscene".into();
        state.scene_document.legacy_scene_source = Some(source.clone());
        let (authored_environment, fog_alpha) = me_scene_importer::legacy_environment::scene_environment(Some(&environment));
        preview_lighting::set_scene_environment(&mut state, authored_environment, fog_alpha);
        state.set_environment_hdr(EnvironmentHdr::Legacy { asset_root: assets.clone(), environment: environment.clone() }, None);
        preview_lighting::record_hdr_override(&mut state, &mut app, preview.clone());
        state.scene_dirty = true;

        let previous_warnings = warning_count(&state);
        assert!(!state.try_save_scene_to(&mut app, Some(occupied.clone()), None));
        assert!(!state.try_save_scene_to(&mut app, Some(source.clone()), None));
        assert!(!state.try_save_scene_to(&mut app, Some(root.join("Other.mscene.ron")), None));
        assert_eq!(warning_count(&state), previous_warnings);
        assert_eq!(fs::read(&occupied).unwrap(), b"existing destination");
        assert!(!root.join("Other.mscene.ron").exists());
        assert!(state.active_scene_path.is_none() && state.scene_dirty);
        assert_eq!(state.scene_document.legacy_scene_source.as_deref(), Some(source.as_path()));
        assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Legacy { environment, .. }
            if environment.validated_hdr_sun_exclusion() == Ok(Some(([0.25, 0.5], 1.0)))));

        if project_scoped {
            assert!(state.try_save_scene_to(&mut app, Some(destination.clone()), None));
        } else {
            let open_target = scenes.join("Legacy.mscene.ron");
            assert!(state.try_save_scene_before_open(&mut app, &open_target));
            assert!(!open_target.exists());
        }
        assert_eq!(state.active_scene_path.as_deref(), Some(destination.as_path()));
        assert!(state.scene_document.legacy_scene_source.is_none() && !state.scene_dirty);
        assert_eq!(warning_count(&state), previous_warnings + 1);
        assert!(state.environment_hdr_pending);
        assert_eq!(preview_lighting::hdr_override(&state), Some(preview.as_path()));
        assert!(preview_lighting::command(&mut state, &mut app, "RenderPreviewUndo"));
        assert!(preview_lighting::hdr_override(&state).is_none());
        let saved_environment = preview_lighting::scene_environment(&state);
        if project_scoped {
            assert_eq!(saved_environment.0.ambient_intensity, 0.375);
            assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Project { root, .. } if root == &scoped));
        } else {
            assert_eq!(saved_environment.0, me_render::SceneEnvironment::default());
            assert!(matches!(state.scene_environment_hdr, EnvironmentHdr::Studio));
        }

        state.try_load_mscene_path_into_viewport(&destination, &mut app, None).unwrap();
        assert_eq!(preview_lighting::scene_environment(&state), saved_environment);
        assert_eq!(fs::read(&source).unwrap(), document.as_bytes());
        assert_eq!(fs::read(&settings).unwrap(), project_environment.as_bytes());
    }
}

#[test]
fn relative_joint_legacy_normalization_replay() {
    use crate::{state::EditorLayout, theme_ext::build_ide_theme, workspace::build_editor_ui_tree};
    use me_ui::WidgetKind;

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/task_c31cd0ff/replay-{nonce}"));
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.auto_convert_legacy_scenes_on_load = false;
    state.apply_layout(EditorLayout::Default);
    state.show_activity_bar = false;
    let theme = build_ide_theme();
    let fixture = r#"(schema_version: 69, name: "Relative Joint Legacy", entities: [(
        stable_id: 7, name: "Host", tag: "", parent_id: None, sibling_index: 0,
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        relative_joint_2d: Some((max_force: FORCE)),
    )])"#;
    for (name, original, expected, expected_notice) in [
        ("Negative", "-3.0", 0.0, "Stored values normalized. Max Force"),
        ("Multiple", "-3.0, linear_offset: (-0.0, -0.0), angular_offset_deg: 180.0, correction_factor: 1.5",
            0.0, "Stored values normalized. Linear Offset, Angular Offset, Max Force, Correction Factor"),
        ("Valid", "3.0", 3.0, ""),
    ] {
        let path = root.join("assets").join(format!("{name}.mscene.ron"));
        let source = fixture.replace("FORCE", original);
        fs::write(&path, &source).unwrap();
        let archive = load_scene_ron(&path).unwrap().entities[0].relative_joint_2d.unwrap();
        assert_eq!(archive.max_force, expected);
        // Open twice through the regular editor command and select the same authored host.
        for _ in 0..2 {
            state.open_scene_document(&path, &mut app).unwrap();
            state.select_by_name(&mut app, "Host");
            for (width, viewport, height) in [(360.0, 1600.0, 900.0), (200.0, 880.0, 640.0)] {
                let span = viewport - crate::dock_host::DOCK_SPLIT_PX;
                state.dock.set_split_ratio("r", (span - width + 0.5) / span);
                let tree = build_editor_ui_tree(&theme, &mut app, &state, viewport, height);
                let actual_width = crate::workspace::find_rect(&tree, "InspectorBody").unwrap().width;
                assert!((actual_width - width).abs() <= 1.0, "Inspector width {actual_width}, expected {width}");
                let labels = |name: &str| tree.iter().filter_map(|(_, node)| {
                    if (node.name == name || node.name.strip_prefix(name).is_some_and(|suffix| suffix.starts_with("::")))
                        && let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) }
                    else { None }
                }).collect::<Vec<_>>();
                assert_eq!(labels("P2RelativeNormalized").join(" "), expected_notice);
                assert_eq!(labels("CanvasEdit_P2_RelativeMaxForce_0::value"), [archive.max_force.to_string()]);
                if name == "Multiple" {
                    assert_eq!(labels("P2Readonly::P2_RelativeLinearOffset_0::value"), [archive.linear_offset[0].to_string()]);
                    assert_eq!(labels("P2Readonly::P2_RelativeLinearOffset_1::value"), [archive.linear_offset[1].to_string()]);
                    assert_eq!(labels("P2Readonly::P2_RelativeAngularOffset_0::value"), [archive.angular_offset_deg.to_string()]);
                    assert_eq!(labels("CanvasEdit_P2_RelativeCorrectionFactor_0::value"), [archive.correction_factor.to_string()]);
                }
            }
            let history = app.world.resource::<TransactionLog>();
            assert_eq!((history.undo_len(), history.redo_len(), state.scene_dirty), (0, 0, false));
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        println!("{name}: Max Force={}, notice={expected_notice:?}", archive.max_force);
    }
    println!("relative joint replay inputs: {}", root.display());
}

#[test]
fn default_editor_auto_converts_legacy_ron_to_v96_on_open() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/auto-convert/ron-{nonce}"));
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();

    for (name, schema, extra) in [
        ("LegacyV33", 33u32, r#"rect_transform: Some(()), ui_text: Some((text: "hello"))"#),
        ("LegacyV69", 69u32, r#"relative_joint_2d: Some((max_force: 3.0))"#),
        ("LegacyV103", 103u32, ""),
    ] {
        let rel = format!("assets/scenes/{name}.mscene.ron");
        let path = root.join(&rel);
        let authored = format!(
            "(schema_version: {schema}, name: \"{name}\", entities: [(stable_id: 7, name: \"Host\", tag: \"\", parent_id: None, sibling_index: 0, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {extra})])"
        );
        fs::write(&path, &authored).unwrap();
        let meta = AssetMeta::load_or_create(&path, &rel, ImporterKind::Scene).unwrap();
        let meta_bytes = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
        assert!(me_scene::load_scene_ron(&path).is_err());

        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        assert!(state.auto_convert_legacy_scenes_on_load);
        state.open_scene_document(&path, &mut app).unwrap();

        assert!(!state.scene_dirty);
        let history = app.world.resource::<TransactionLog>();
        assert_eq!((history.undo_len(), history.redo_len()), (0, 0));
        assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta_bytes);
        assert_eq!(AssetMeta::read(&path, &rel, ImporterKind::Scene).unwrap().guid, meta.guid);
        let upgraded = me_scene::load_scene_ron(&path).unwrap();
        assert_eq!(upgraded.schema_version, me_scene::SCENE_SCHEMA_VERSION);
        let upgraded_bytes = fs::read(&path).unwrap();
        assert_eq!(state.scene_document.scene_disk_revision.as_ref().unwrap().1, blake3::hash(&upgraded_bytes));
        let expected_prefix = format!("Auto-converted legacy scene '{rel}' from v{schema} to v{}", me_scene::SCENE_SCHEMA_VERSION);
        assert!(state.console_logs.iter().any(|entry| entry.level == "INFO" && entry.message == expected_prefix));
        assert_eq!(state.status_message, expected_prefix);

        let auto_count = state.console_logs.iter().filter(|entry| entry.message.starts_with("Auto-converted legacy scene ")).count();
        state.open_scene_document(&path, &mut app).unwrap();
        assert_eq!(fs::read(&path).unwrap(), upgraded_bytes);
        assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta_bytes);
        assert_eq!(state.console_logs.iter().filter(|entry| entry.message.starts_with("Auto-converted legacy scene ")).count(), auto_count);
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn auto_convert_legacy_ron_rejects_duplicate_entity_ids_before_write() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/auto-convert");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    let current = assets.join("Current.mscene.ron");
    let current_record = r#"(stable_id: 1, name: "Current entity", tag: "", parent_id: None, sibling_index: 0, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#;
    fs::write(&current, format!("(schema_version: {}, name: \"Current\", entities: [{current_record}])", me_scene::SCENE_SCHEMA_VERSION)).unwrap();
    let rel = "assets/Duplicate.mscene.ron";
    let duplicate = root.join(rel);
    let legacy_record = r#"(stable_id: 7, name: "Duplicate", tag: "", parent_id: None, sibling_index: 0, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#;
    let legacy = format!("// Authored legacy scene\n(schema_version: 103, name: \"Duplicate\", entities: [{legacy_record}, {legacy_record}])").into_bytes();
    fs::write(&duplicate, &legacy).unwrap();
    let meta = AssetMeta::load_or_create(&duplicate, rel, ImporterKind::Scene).unwrap();
    let sidecar = AssetMeta::sidecar_path(&duplicate);
    let meta_bytes = fs::read(&sidecar).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root, assets);
    state.open_scene_document(&current, &mut app).unwrap();
    let active_entity = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world)
        .find_map(|(entity, name)| (name.0 == "Current entity").then_some(entity)).unwrap();
    let revision = state.scene_document.scene_disk_revision.clone();
    assert!(state.auto_convert_legacy_scenes_on_load && state.scene_document.scene_savepoint.is_some());

    let error = state.open_scene_document(&duplicate, &mut app).unwrap_err();
    assert!(error.contains("duplicate scene entity ID 7"), "{error}");
    assert_eq!(state.active_scene_path.as_deref(), Some(current.as_path()));
    assert_eq!(app.world.get::<SceneName>(active_entity).unwrap().0, "Current entity");
    assert_eq!(state.scene_document.scene_disk_revision, revision);
    assert!(state.scene_document.scene_savepoint.is_some() && !state.scene_dirty);
    assert_eq!(fs::read(&duplicate).unwrap(), legacy);
    assert_eq!(fs::read(&sidecar).unwrap(), meta_bytes);
    assert_eq!(AssetMeta::read(&duplicate, rel, ImporterKind::Scene).unwrap().guid, meta.guid);
}

#[test]
fn default_editor_auto_converts_legacy_bin_to_v96_on_open() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/auto-convert/bin-{nonce}"));
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    let rel = "assets/scenes/LegacyV69.mscene.bin";
    let path = root.join(rel);
    let legacy = include_bytes!("../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin");
    assert!(legacy.starts_with(b"MSCENE69"));
    fs::write(&path, legacy).unwrap();
    let meta = AssetMeta::load_or_create(&path, rel, ImporterKind::Scene).unwrap();
    let meta_bytes = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    assert!(matches!(me_scene::load_scene_bin(&path), Err(me_scene::format::SceneFormatError::UnsupportedVersion(69))));

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.open_scene_document(&path, &mut app).unwrap();

    assert!(!state.scene_dirty);
    let history = app.world.resource::<TransactionLog>();
    assert_eq!((history.undo_len(), history.redo_len()), (0, 0));
    let upgraded_bytes = fs::read(&path).unwrap();
    assert!(upgraded_bytes.starts_with(me_scene::format::SCENE_BIN_MAGIC));
    assert_eq!(me_scene::load_scene_bin(&path).unwrap().schema_version, me_scene::SCENE_SCHEMA_VERSION);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta_bytes);
    assert_eq!(AssetMeta::read(&path, rel, ImporterKind::Scene).unwrap().guid, meta.guid);
    assert_eq!(state.scene_document.scene_disk_revision.as_ref().unwrap().1, blake3::hash(&upgraded_bytes));
    let expected = format!("Auto-converted legacy scene '{rel}' from v69 to v{}", me_scene::SCENE_SCHEMA_VERSION);
    assert!(state.console_logs.iter().any(|entry| entry.level == "INFO" && entry.message == expected));
    assert_eq!(state.status_message, expected);

    let auto_count = state.console_logs.iter().filter(|entry| entry.message.starts_with("Auto-converted legacy scene ")).count();
    state.open_scene_document(&path, &mut app).unwrap();
    assert_eq!(fs::read(&path).unwrap(), upgraded_bytes);
    assert_eq!(state.console_logs.iter().filter(|entry| entry.message.starts_with("Auto-converted legacy scene ")).count(), auto_count);
    let _ = fs::remove_dir_all(&root);
}
