use super::*;
use me_base::{ImageFillConfig, ImageFillMethod};
use me_scene::{PrefabSourceState, SceneName, TransactionLog, UiImage};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

struct ProjectDir(PathBuf);

impl Drop for ProjectDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn prefab_asset_open_defers_source_recovery_until_stop_and_restores_edit_history() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let project = ProjectDir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/prefab-play-{}-{nonce}", std::process::id())));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let original = r#"(
        schema_version: 114, name: "Input Template", entities: [(
            stable_id: 10, name: "Input Template", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            ui_image: Some((fill: (method: Radial360, origin: 1, amount: 0.25, clockwise: true))),
        ), (
            stable_id: 11, name: "Original Peer", tag: "", parent_id: Some(10), translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )],
    )"#;
    let source = me_asset::create_prefab_asset(&project.0, "assets/Input.prefab.ron", original.as_bytes()).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.0.clone(), project.0.join("assets"));
    state.apply_layout(crate::state::EditorLayout::Default);
    state.new_2d_scene(&mut app);
    state.open_asset(&source.path, &mut app, None);
    let a = state.selected.unwrap();
    state.open_asset(&source.path, &mut app, None);
    let b = state.selected.unwrap();
    let id_of = |app: &App, entity| me_scene::scene_record_id(&app.world, entity).unwrap();
    let (a_id, b_id) = (id_of(&app, a), id_of(&app, b));
    assert_ne!(a_id, b_id);
    assert_eq!(app.world.get::<PrefabInstanceNode>(a).unwrap().source.guid, source.guid);
    let setup_undo = app.world.resource::<TransactionLog>().undo_len();
    assert_eq!(setup_undo, 2, "each Prefab instantiation is an undoable edit");

    for (kind, prefix) in [("mesh", "mesh"), ("spot_light", "spot_light"), ("timeline", "timeline"), ("animator", "animator")] {
        state.add_component_to(&mut app, a, kind);
        assert!(app.world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.iter().any(|k| k.starts_with(prefix)));
        assert!(app.world.get::<PrefabInstanceNode>(b).unwrap().overridden_fields.is_empty());
        state.undo(&mut app).unwrap();
        assert!(app.world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.is_empty());
    }
    state.scene_dirty = false;
    let key = "ui_image.fill.amount";
    assert!(edit(&mut state, &mut app, a, key, &0.25f32));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), setup_undo);
    assert!(!state.scene_dirty);
    fs::remove_file(&source.path).unwrap();
    state.reload_prefab_sources(&mut app);
    assert_eq!(app.world.get::<PrefabInstanceNode>(a).unwrap().source_state, PrefabSourceState::MissingAsset);
    assert!(!state.scene_dirty);
    let peer = app.world.query::<(Entity, &PrefabInstanceNode)>().iter(&app.world)
        .find(|(_, node)| node.instance_root == a && node.source_entity_id == 11).unwrap().0;
    fs::write(&source.path, original.replace("Original Peer", "Recovered Peer")).unwrap();
    state.reload_prefab_sources(&mut app);
    assert!(matches!(app.world.get::<PrefabInstanceNode>(a).unwrap().source_state, PrefabSourceState::Resolved { .. }));
    assert_eq!(app.world.get::<SceneName>(peer).unwrap().0, "Recovered Peer");
    assert_eq!(id_of(&app, a), a_id);

    fs::remove_file(&source.path).unwrap();
    state.reload_prefab_sources(&mut app);
    assert!(edit(&mut state, &mut app, a, key, &0.75f32));
    assert!(app.world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.contains(key));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), setup_undo + 1);

    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    app.world.get_mut::<UiImage>(a).unwrap().fill.amount = 0.5;
    fs::write(&source.path, original.replace("Original Peer", "Updated Peer")).unwrap();
    state.reload_prefab_sources(&mut app);
    assert!(state.pending_prefab_reload);
    assert_eq!(app.world.get::<PrefabInstanceNode>(a).unwrap().source_state, PrefabSourceState::MissingAsset);
    assert!(state.commit_tx(&mut app, TransactionBatch { label: "Play revert".into(), ops: vec![SceneOp::RevertPrefabField {
        entity_bits: a.to_bits(), field_key: key.into(),
    }] }).is_none());
    state.exit_play_mode(&mut app);
    assert!(!state.is_playing && !state.pending_prefab_reload);

    let roots = app.world.query::<(Entity, &PrefabInstanceNode)>().iter(&app.world).filter_map(|(entity, node)| {
        (entity == node.instance_root).then_some((node.instance_root_id, entity))
    }).collect::<std::collections::HashMap<_, _>>();
    let (a, b) = (roots[&a_id], roots[&b_id]);
    let fill = |app: &App, entity| app.world.get::<UiImage>(entity).unwrap().fill;
    let base = ImageFillConfig { method: ImageFillMethod::Radial360, origin: 1, amount: 0.25, clockwise: true };
    let edited = ImageFillConfig { amount: 0.75, ..base };
    assert_eq!(fill(&app, a), edited);
    assert_eq!(fill(&app, b), base);
    assert!(matches!(app.world.get::<PrefabInstanceNode>(a).unwrap().source_state, PrefabSourceState::Resolved { .. }));
    assert_eq!(app.world.query::<&SceneName>().iter(&app.world).filter(|name| name.0 == "Updated Peer").count(), 2);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), setup_undo + 1);
    assert!(state.scene_dirty);
    state.undo(&mut app).unwrap();
    assert_eq!(fill(&app, a), base);
    assert!(app.world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.is_empty());
    state.redo(&mut app).unwrap();
    assert_eq!(fill(&app, a), edited);
    assert!(app.world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.contains(key));
    assert_eq!(fill(&app, b), base);
}
