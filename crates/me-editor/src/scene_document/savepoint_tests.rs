use super::*;
use me_ecs::{Entity, LocalTransform, SceneRecordId};
use me_scene::{SceneName, SceneOp, TransactionBatch};
use me_script::{ScriptComponents, ScriptSlot};
use std::fs;

fn saved_editor() -> (me_project::StagingDir, EditorState, App, Entity) {
    let artifacts =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let root = stage.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    let entity = state.selected.unwrap();
    assert!(state.try_save_current_scene(&mut app));
    (stage, state, app, entity)
}

fn edit(state: &mut EditorState, app: &mut App, op: SceneOp) {
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: "Edit".into(),
                ops: vec![op],
            },
        )
        .unwrap();
    assert!(state.scene_dirty);
}

fn rename(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) {
    edit(
        state,
        app,
        SceneOp::SetName {
            entity_bits: entity.to_bits(),
            name: name.into(),
        },
    );
}

#[test]
fn scene_savepoint_undo_redo_save_as_and_divergent_branch() {
    let (_stage, mut state, mut app, entity) = saved_editor();
    rename(&mut state, &mut app, entity, "Saved");
    let binary = state.assets_root.join("scenes/Branch.mscene.bin");
    assert!(state.try_save_scene_to(&mut app, Some(binary.clone()), None));
    let saved = fs::read(&binary).unwrap();
    rename(&mut state, &mut app, entity, "Next");
    state.undo(&mut app).unwrap();
    assert!(!state.scene_dirty);
    state.redo(&mut app).unwrap();
    assert!(state.scene_dirty);
    state.undo(&mut app).unwrap();
    state.undo(&mut app).unwrap();
    assert!(state.scene_dirty);
    state.redo(&mut app).unwrap();
    assert!(!state.scene_dirty);
    state.undo(&mut app).unwrap();
    rename(&mut state, &mut app, entity, "Branch");
    rename(&mut state, &mut app, entity, "Another edit");
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert!(
        state.scene_dirty,
        "same depth and label, different transaction"
    );
    assert_eq!(fs::read(&binary).unwrap(), saved);

    state.open_scene_document(&binary, &mut app).unwrap();
    state.select_by_name(&mut app, "Saved");
    let reopened = state.selected.unwrap();
    state.mixer.asset.scene_load_policy =
        me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
    assert!(state.mixer.dirty());
    rename(&mut state, &mut app, reopened, "Temporary");
    state.undo(&mut app).unwrap();
    assert!(!state.scene_dirty && state.mixer.dirty());
    assert_eq!(app.world.get::<SceneName>(reopened).unwrap().0, "Saved");
    assert_eq!(fs::read(&binary).unwrap(), saved);
}

#[test]
fn scene_savepoint_checks_script_ids_and_non_history_edits_without_mutating_ids() {
    let (_stage, mut state, mut app, entity) = saved_editor();
    let mut after = ScriptComponents::default();
    after
        .add_slot(ScriptSlot {
            script_path: "assets/Example.js".into(),
            ..Default::default()
        })
        .unwrap();
    edit(
        &mut state,
        &mut app,
        SceneOp::SetScripts {
            entity_bits: entity.to_bits(),
            before: ScriptComponents::default(),
            after,
        },
    );
    state.undo(&mut app).unwrap();
    let scripts = app.world.get::<ScriptComponents>(entity).unwrap();
    assert!(scripts.slots.is_empty() && scripts.next_slot_id == 2);
    assert!(
        state.scene_dirty,
        "Undo must preserve a consumed script slot ID"
    );
    assert!(state.try_save_current_scene(&mut app));
    rename(&mut state, &mut app, entity, "Temporary");
    app.world
        .get_mut::<LocalTransform>(entity)
        .unwrap()
        .translation[0] += 1.0;
    state.undo(&mut app).unwrap();
    assert!(
        state.scene_dirty,
        "direct transform edit is outside history"
    );
    assert!(state.try_save_current_scene(&mut app));
    rename(&mut state, &mut app, entity, "Temporary");
    let untracked = app.world.spawn(LocalTransform::default()).id();
    state.undo(&mut app).unwrap();
    assert!(state.scene_dirty && app.world.get::<SceneRecordId>(untracked).is_none());
}

#[test]
fn scene_savepoint_conflict_cannot_adopt_an_unsaved_edit_or_clear_the_warning() {
    let (_stage, mut state, mut app, entity) = saved_editor();
    let path = state.active_scene_path.clone().unwrap();
    rename(&mut state, &mut app, entity, "Local");
    fs::write(&path, b"external revision").unwrap();
    state.undo(&mut app).unwrap();
    assert!(
        state.scene_dirty,
        "external change before the first save attempt"
    );
    state.redo(&mut app).unwrap();
    assert!(!state.try_save_current_scene(&mut app));
    state.undo(&mut app).unwrap();
    assert!(state.scene_dirty && state.scene_document.scene_save_conflict.is_some());
    state.redo(&mut app).unwrap();
    assert!(state.scene_dirty);
    assert_eq!(fs::read(&path).unwrap(), b"external revision");
    let recovered = state.assets_root.join("scenes/Recovered.mscene.ron");
    assert!(state.try_save_scene_to(&mut app, Some(recovered.clone()), None));
    assert!(!state.scene_dirty && state.scene_document.scene_save_conflict.is_none());
    state.open_scene_document(&recovered, &mut app).unwrap();
    state.select_by_name(&mut app, "Local");
    let reopened = state.selected.unwrap();
    rename(&mut state, &mut app, reopened, "Temporary");
    state.undo(&mut app).unwrap();
    assert!(!state.scene_dirty);
    assert_eq!(fs::read(&path).unwrap(), b"external revision");
}
