use super::*;
use me_scene::{CanvasComponentEdit, SceneName, SceneOp, TransactionBatch, UiText};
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
