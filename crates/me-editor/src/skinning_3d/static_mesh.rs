//! Mesh Filter selects authored primitives or whole glTF assets, never preview upload slots.
use super::{EditorState, SceneRenderer, TransactionBatch, model_paths};
#[cfg(test)]
use crate::menu_engine::item;
use crate::{canvas_ops::edit_op, inspector_actions::components::blocked, menu_engine::{MenuEntry, item_ex}, state::OpenMenu};
use me_app::App;
use me_asset::{AssetMeta, ModelAssetIndex, ModelSource, gltf_skin::cached_cook_gltf_model};
use me_ecs::Entity;
use me_render::{MeshRenderer, SkinMeshKey, SkinnedMesh3D};
use me_scene::{CanvasComponentEdit as Edit, skinning_3d::{self, StaticMesh3D, UNRESOLVED_MESH}};
use me_ui::icons::lucide as ic;
use std::path::Path;

#[cfg(test)]
mod tests;

const PRIMITIVES: [&str; 6] = ["Cube", "Sphere", "Plane", "Capsule", "Cylinder", "Quad"];

pub(crate) fn static_source(project: &Path, source: &ModelSource) -> Result<StaticMesh3D, String> {
    // Require an unambiguous source that a cold Player can resolve from the asset mount.
    if source.guid.is_none() {
        match std::fs::symlink_metadata(AssetMeta::sidecar_path(&source.path)) {
            Ok(_) => return Err(format!("Cannot read the model GUID from the sidecar for {}", source.relative)),
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.to_string()),
            Err(_) => {}
        }
    }
    let index = ModelAssetIndex::scan(project).map_err(|error| error.to_string())?;
    let resolved = index.resolve(source.guid, &source.relative)?;
    if resolved.relative != source.relative || resolved.guid != source.guid {
        return Err("Model identity changed. Refresh Project and select it again.".into());
    }
    Ok(StaticMesh3D::from(resolved))
}

fn target(state: &EditorState, app: &App) -> Result<Entity, &'static str> {
    let entity = state.inspected_entity().ok_or("Select a GameObject")?;
    if state.inspected_entities() != [entity] { return Err("Select one GameObject to assign a model"); }
    validate(state, app, entity)?;
    Ok(entity)
}

pub(crate) fn validate(state: &EditorState, app: &App, entity: Entity) -> Result<(), &'static str> {
    let reason = blocked(state, app, entity);
    if !reason.is_empty() { return Err(reason); }
    if crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return Err("GameObject is locked"); }
    app.world.get::<MeshRenderer>(entity).ok_or("Missing Mesh Renderer")?;
    if app.world.get::<SkinnedMesh3D>(entity).is_some() { return Err("Use Rebind Model on Skinned Mesh 3D"); }
    Ok(())
}

fn model_entry(state: &EditorState, entity: Entity, binding: Option<&StaticMesh3D>, index: usize, path: &Path) -> MenuEntry {
    let label = state.rel_path(path);
    let selected = binding.is_some_and(|binding| binding.model_path == label);
    let command = format!("ProjectMesh_{}_{}_{index}", entity.to_bits(), state.asset_index_revision);
    item_ex(command, Some(ic::HEXAGON), label, "glTF", true, selected)
}

pub(crate) fn picker_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let targets = state.inspected_entities();
    let Some(&first) = targets.first() else { return Vec::new(); };
    let current = app.world.get::<MeshRenderer>(first).map(|m| m.mesh_id).filter(|id| targets.iter().all(|&e|
        app.world.get::<StaticMesh3D>(e).is_none() && app.world.get::<MeshRenderer>(e).is_some_and(|m| m.mesh_id == *id)));
    let mut rows: Vec<_> = PRIMITIVES.iter().enumerate().map(|(id, label)| {
        let stats = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == id as u32 && m.is_builtin).map_or_else(String::new, |m| format!("{} tris", m.triangle_count));
        item_ex(format!("MatMesh_{id}"), Some(ic::HEXAGON), *label, stats, true, current == Some(id as u32))
    }).collect();
    if let [entity] = targets {
        let binding = app.world.get::<StaticMesh3D>(*entity);
        rows.extend(model_paths(state).enumerate().map(|(index, path)| model_entry(state, *entity, binding, index, path)));
    }
    rows
}

#[cfg(test)]
pub(crate) fn entries(state: &EditorState, app: &App, height: f32) -> Vec<MenuEntry> {
    let entity = match target(state, app) {
        Ok(entity) => entity,
        Err(reason) => return vec![item_ex("MeshReadOnly", None, reason, "", false, false)],
    };
    let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
    let binding = app.world.get::<StaticMesh3D>(entity);
    let visible = (((height - 60.0) / 25.0) as usize).clamp(4, 16) - 2;
    let mut start = state.skin_ui.mesh_page / visible * visible;
    let mut models = model_paths(state).enumerate().peekable();
    if start >= PRIMITIVES.len() {
        let skipped = models.by_ref().take(start - PRIMITIVES.len()).count();
        if models.peek().is_none() {
            // Project may have refreshed while the picker was open. Only rewind on a stale page.
            let last = PRIMITIVES.len() - 1 + skipped;
            start = last / visible * visible;
            models = model_paths(state).enumerate().peekable();
            models.by_ref().take(start.saturating_sub(PRIMITIVES.len())).count();
        }
    }
    let mut rows: Vec<_> = PRIMITIVES.iter().enumerate().skip(start).map(|(id, label)| {
        item_ex(format!("MatMesh_{id}"), Some(ic::HEXAGON), *label, "", true, binding.is_none() && mesh.mesh_id == id as u32)
    }).chain(models.map(|(index, path)| model_entry(state, entity, binding, index, path))).take(visible + 1).collect();
    if rows.len() > visible {
        rows.truncate(visible);
        rows.push(item(format!("MeshPage_{}", start + visible), None, "Next page", ""));
    }
    if start > 0 { rows.insert(0, item(format!("MeshPage_{}", start.saturating_sub(visible)), None, "Previous page", "")); }
    rows
}

fn change(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, id: u32, binding: Option<StaticMesh3D>) {
    let mut ops = Vec::new();
    for &entity in state.inspected_entities() {
        if let Err(reason) = validate(state, app, entity) { state.log("WARN", reason); return; }
        let mesh = app.world.get::<MeshRenderer>(entity).unwrap();
        if app.world.get::<StaticMesh3D>(entity) != binding.as_ref() || (binding.is_none() && mesh.mesh_id != id) {
            ops.push(edit_op(entity, Edit::MeshFilter { mesh_id: id, binding: binding.clone() }));
        }
    }
    if !ops.is_empty() && state.commit_tx(app, TransactionBatch { label: "Change Mesh Filter".into(), ops }).is_none() { return; }
    // Reselecting a changed file can refresh presentation without an authored edit.
    if state.sync_skinning_3d(app, renderer) { app.tick_edit_only(); }
}

pub(crate) fn assign(state: &mut EditorState, app: &mut App, mut renderer: Option<&mut SceneRenderer>, path: &Path) {
    let result = (|| -> Result<_, String> {
        target(state, app)?;
        let source = ModelSource::from_file(&state.project_root, &state.absolute_scene_path(path))?;
        let binding = static_source(&state.project_root, &source)?;
        // A Project selection is an explicit disk action. A runtime model may predate a
        // replaced GLB or a missing external buffer. The disk cook cache checks both.
        let cache = skinning_3d::gltf_cook_cache(&state.project_root.join("Library/Cache"))?;
        let cooked = cached_cook_gltf_model(&cache, &source.path, 0).map_err(|error| error.to_string())?;
        if cooked.skin.is_some() { return Err("This model requires Skinned Mesh 3D. Instantiate the model with its rig.".into()); }
        if let Some(renderer) = renderer.as_deref_mut() {
            state.sync_skinning_3d(app, Some(renderer));
            let key = SkinMeshKey::new(source.guid, &source.relative, 0);
            let name = source.path.file_stem().and_then(|name| name.to_str()).unwrap_or("Model");
            renderer.upload_checked_static_model(key, name, source.relative.clone(), &cooked.mesh).ok_or("MegaBuffer full")?;
        }
        skinning_3d::stage_gltf_import(&mut app.world, &state.project_root, &source, 0, std::sync::Arc::new(cooked));
        Ok(binding)
    })();
    match result {
        Ok(binding) => change(state, app, renderer, UNRESOLVED_MESH, Some(binding)),
        Err(error) => state.log("WARN", error),
    }
}

pub(super) fn command(state: &mut EditorState, app: &mut App, name: &str, renderer: Option<&mut SceneRenderer>) -> bool {
    if let Some(start) = name.strip_prefix("MeshPage_").and_then(|s| s.parse::<usize>().ok()) {
        if !crate::inspector_actions::mesh_renderer::accept_menu(state, OpenMenu::MeshPick) { return true; }
        let owner = match target(state, app) {
            Ok(owner) => owner,
            Err(reason) => { state.log("WARN", reason); return true; }
        };
        // A page click closes the menu before dispatch. Keep the same owner for the new page.
        state.skin_ui.mesh_menu_owner = Some((OpenMenu::MeshPick, owner));
        let last_primitive = PRIMITIVES.len() - 1;
        state.skin_ui.mesh_page = start.min(last_primitive)
            + model_paths(state).take(start.saturating_sub(last_primitive)).count();
        state.open_menu = OpenMenu::MeshPick;
    } else if let Some(id) = name.strip_prefix("MatMesh_") {
        if !crate::inspector_actions::mesh_renderer::accept_menu(state, OpenMenu::MeshPick) { return true; }
        if state.inspected_entities().len() > 1 {
            if !crate::component_search::shared_mesh_current(state) { return true; }
        } else if state.inspected_entity().is_none() { return true; }
        match id.parse::<u32>() {
            Ok(id) if id < PRIMITIVES.len() as u32 => change(state, app, renderer, id, None),
            _ => state.log("WARN", "Choose a model from Project instead of a renderer slot"),
        }
    } else if let Some(value) = name.strip_prefix("ProjectMesh_") {
        if !crate::inspector_actions::mesh_renderer::accept_menu(state, OpenMenu::MeshPick) { return true; }
        let mut parts = value.split('_');
        let entity = parts.next().and_then(|s| s.parse().ok()).and_then(Entity::try_from_bits);
        let revision = parts.next().and_then(|s| s.parse().ok());
        let index = parts.next().and_then(|s| s.parse().ok());
        if parts.next().is_none() && entity.is_some() && entity == state.inspected_entity() && revision == Some(state.asset_index_revision)
            && let Some(path) = index.and_then(|i| model_paths(state).nth(i)).map(Path::to_owned) { assign(state, app, renderer, &path); }
        else { state.log("WARN", "Mesh selection changed. Reopen Mesh Filter."); }
    } else { return false; }
    true
}

#[test]
fn mesh_picker_binds_a_never_previewed_project_model_and_rejects_stale_entries() {
    use crate::state::DiskAssetEntry;
    use me_ecs::LocalTransform;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E57").join(me_project::unique_id().unwrap());
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let path = root.join("assets/Unseen.gltf");
    let mut bytes = Vec::new();
    for n in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bytes.extend(n.to_le_bytes()); }
    std::fs::write(path.with_extension("bin"), bytes).unwrap();
    std::fs::write(&path, r#"{
        "asset":{"version":"2.0"}, "buffers":[{"uri":"Unseen.bin","byteLength":36}],
        "bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}], "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0
    }"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = root.clone();
    state.assets_root = root.join("assets");
    state.asset_index = vec![DiskAssetEntry { name: "Unseen.gltf".into(), path, is_dir: false, ext: "gltf".into() }];
    let entity = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default())).id();
    state.select_entity(Some(entity), &app);
    let menu_entry = |state: &EditorState, app: &App| entries(state, app, 720.0).into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, label, .. } if label == "assets/Unseen.gltf" => Some(id),
        _ => None,
    }).unwrap();
    let id = menu_entry(&state, &app);
    state.asset_index_revision += 1;
    assert!(command(&mut state, &mut app, &id, None));
    assert!(app.world.get::<StaticMesh3D>(entity).is_none());
    let id = menu_entry(&state, &app);
    assert!(command(&mut state, &mut app, &id, None));
    assert_eq!(app.world.get::<StaticMesh3D>(entity).unwrap().model_path, "assets/Unseen.gltf");
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, UNRESOLVED_MESH);
    assert!(skinning_3d::skinning_issues(&app.world, entity).is_empty());
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<StaticMesh3D>(entity).is_none());
    assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, 0);
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<StaticMesh3D>(entity).is_some());
    std::fs::remove_dir_all(root).unwrap();
}
