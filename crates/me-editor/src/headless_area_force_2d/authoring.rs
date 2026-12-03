use super::{Editor, message, require};
use crate::headless_physics_3d::evidence::sha256;
use me_ecs::{Entity, SceneRecordId};
use me_physics::AreaDirectionalForce2D;
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog, area_force_2d_probe as probe};
use serde_json::{Value, json};
use std::{fs, path::Path};

const LEGACY_RON: &[u8] = include_bytes!("../../../../assets/physics-2d-mvp/scenes/Main.mscene.ron");

pub(super) fn run(fixture: &Path, stage: &Path) -> Result<Value, String> {
    let project = stage.join("author");
    let assets = project.join("assets");
    let scene = project.join(probe::BOX_SCENE);
    fs::create_dir_all(scene.parent().ok_or("missing author scene directory")?).map_err(message)?;
    fs::copy(fixture.join(probe::BOX_SCENE), &scene).map_err(|error| format!("copy {}: {error}", probe::BOX_SCENE))?;
    let manifest = me_project::PROJECT_FILE;
    match fs::copy(fixture.join(manifest), project.join(manifest)) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("copy {manifest}: {error}")),
    }
    let meta = me_asset::AssetMeta::sidecar_path(&fixture.join(probe::BOX_SCENE));
    if meta.is_file() { fs::copy(meta, me_asset::AssetMeta::sidecar_path(&scene)).map_err(message)?; }
    let mut editor = Editor::new(project, assets);
    let author = edit_save_reopen(&mut editor, &scene)?;
    let legacy_path = scene.with_file_name("Legacy.mscene.ron");
    fs::write(&legacy_path, LEGACY_RON).map_err(message)?;
    let legacy = legacy_read_only(&mut editor, &legacy_path)?;
    Ok(json!({ "authoring": author, "legacy_ron": legacy }))
}

fn edit_save_reopen(editor: &mut Editor, scene: &Path) -> Result<Value, String> {
    editor.open(scene)?;
    let before_save = sha256(fs::File::open(scene).map_err(message)?)?;
    let added = AreaDirectionalForce2D { force_newtons: 45.0, ..Default::default() };
    let rotated = AreaDirectionalForce2D { direction_degrees: 135.0, ..added };
    let masked = AreaDirectionalForce2D { affected_layers: (1 << 2) | (1 << 31), ..rotated };
    for (index, (label, config)) in [("Remove Area Force", None), ("Add Area Force", Some(added)),
        ("Change Direction", Some(rotated)), ("Apply Affected Layers", Some(masked))].into_iter().enumerate() {
        edit(editor, label, config)?;
        let log = editor.app.world.resource::<TransactionLog>();
        require(log.undo_len() == index + 1 && log.redo_len() == 0 && log.last_undo_label() == Some(label) && editor.state.scene_dirty,
            || format!("{label} did not create one dirty edit transaction"))?;
    }
    undo(editor, "Apply Affected Layers", rotated)?;

    let log = editor.app.world.resource::<TransactionLog>();
    let (undo_labels, redo_labels) = (log.undo_labels(), log.redo_labels());
    let dirty = editor.state.scene_dirty;
    require(dirty && undo_labels.len() == 3 && redo_labels.len() == 1, || "expected three undo and one redo records before Play".into())?;
    editor.play()?;
    let runtime = editor.app.world.resource::<TransactionLog>();
    require(runtime.undo_len() == 0 && runtime.redo_len() == 0, || "Play inherited edit transactions".into())?;
    edit(editor, "Delete Area Force in Play", None)?;
    editor.app.tick_fixed_once();
    require(config(editor)?.is_none() && editor.app.world.resource::<TransactionLog>().undo_len() == 1,
        || "runtime deletion did not persist through the fixed step".into())?;
    editor.stop();
    let restored = config(editor)?;
    let log = editor.app.world.resource::<TransactionLog>();
    require(!editor.state.is_playing && editor.state.scene_dirty == dirty && restored == Some(rotated)
        && log.undo_labels() == undo_labels && log.redo_labels() == redo_labels, || "Stop did not restore configuration, dirty state and both transaction stacks".into())?;

    undo(editor, "Change Direction", added)?;
    redo(editor, "Change Direction", rotated)?;
    redo(editor, "Apply Affected Layers", masked)?;
    editor.state.save_current_scene(&mut editor.app);
    require(!editor.state.scene_dirty, || "Save did not clear the dirty flag".into())?;
    let after_save = sha256(fs::File::open(scene).map_err(message)?)?;
    require(before_save != after_save, || "Save did not change the scene bytes".into())?;
    editor.open(scene)?;
    let log = editor.app.world.resource::<TransactionLog>();
    require(!editor.state.scene_dirty && log.undo_len() == 0 && log.redo_len() == 0 && config(editor)? == Some(masked),
        || "reopened scene did not contain the saved configuration and clean history".into())?;
    Ok(json!({ "stable_id": probe::AREA_ID, "config_after_stop": rotated, "dirty_after_stop": dirty,
        "undo_after_stop": undo_labels, "redo_after_stop": redo_labels, "rebound_undo_redo_exercised": true,
        "saved_and_reopened_config": masked, "sha256_before_save": before_save, "sha256_after_save": after_save }))
}

fn legacy_read_only(editor: &mut Editor, scene: &Path) -> Result<Value, String> {
    let hash = || sha256(fs::File::open(scene).map_err(message)?);
    let before = hash()?;
    editor.open(scene)?;
    let after_open = hash()?;
    legacy_clean(editor, "open")?;
    editor.play()?;
    for _ in 0..6 { editor.app.tick_fixed_once(); }
    editor.stop();
    legacy_clean(editor, "Play/Stop")?;
    let after_stop = hash()?;
    require(before == after_open && before == after_stop, || "opening or running the legacy scene changed its SHA-256".into())?;
    Ok(json!({ "source": "assets/physics-2d-mvp/scenes/Main.mscene.ron", "fixed_steps": 6, "dirty": false, "component_count": 0,
        "sha256_before": before, "sha256_after_open": after_open, "sha256_after_stop": after_stop }))
}

fn legacy_clean(editor: &mut Editor, phase: &str) -> Result<(), String> {
    let world = &mut editor.app.world;
    let has_force = world.query::<&AreaDirectionalForce2D>().iter(world).next().is_some();
    let log = world.resource::<TransactionLog>();
    require(!editor.state.is_playing && !editor.state.scene_dirty && !has_force && log.undo_len() == 0 && log.redo_len() == 0,
        || format!("legacy {phase} changed dirty state, component absence, or empty history"))
}

fn area(editor: &mut Editor) -> Result<Entity, String> {
    let world = &mut editor.app.world;
    world.query::<(Entity, &SceneRecordId)>().iter(world).find(|(_, id)| id.0 == probe::AREA_ID).map(|(entity, _)| entity)
        .ok_or_else(|| format!("missing area stable ID {}", probe::AREA_ID))
}

fn config(editor: &mut Editor) -> Result<Option<AreaDirectionalForce2D>, String> {
    let entity = area(editor)?;
    Ok(editor.app.world.get::<AreaDirectionalForce2D>(entity).copied())
}

fn edit(editor: &mut Editor, label: &str, value: Option<AreaDirectionalForce2D>) -> Result<(), String> {
    let batch = TransactionBatch { label: label.into(), ops: vec![SceneOp::SetCanvasComponent { entity_bits: area(editor)?.to_bits(),
        component: Box::new(CanvasComponentEdit::AreaDirectionalForce2D(value)) }] };
    require(editor.state.commit_tx(&mut editor.app, batch).is_some() && config(editor)? == value, || format!("{label} failed to apply"))
}

fn undo(editor: &mut Editor, label: &str, expected: AreaDirectionalForce2D) -> Result<(), String> {
    require(editor.state.undo(&mut editor.app).as_deref() == Some(label) && config(editor)? == Some(expected), || format!("Undo {label} failed"))
}

fn redo(editor: &mut Editor, label: &str, expected: AreaDirectionalForce2D) -> Result<(), String> {
    require(editor.state.redo(&mut editor.app).as_deref() == Some(label) && config(editor)? == Some(expected), || format!("Redo {label} failed"))
}
