//! Prepare geometry off-thread. Only an explicit Place publishes the GLB and edits the scene.
use super::{EditorState, ImportSnapshot, ImporterKind};
use crate::asset_db::creation;
use me_app::App;
use me_asset::{AssetMeta, ModelSource, gltf_skin::CookedGltfModel, terrain::{self, HeightField, Settings}};
use me_ecs::LocalTransform;
use me_physics::{BodyKind, Collider3D, ColliderGeometry3D, RigidBody3D};
use me_render::MeshRenderer;
use me_scene::{TransactionBatch, TransactionLog, skinning_3d};
use std::{io::Read, path::{Path, PathBuf}, sync::Arc, thread::JoinHandle};

mod panel;
mod sculpt;
use sculpt::Draft;
pub(super) use panel::{build, command, entries};
#[cfg(test)]
mod tests;

pub(crate) struct Panel {
    path: PathBuf,
    settings: Settings,
    job: Option<JoinHandle<Result<Output, String>>>,
    draft: Option<Draft>,
    ready: Option<Prepared>,
    error: Option<String>,
    folded: bool,
    closed: bool,
}

enum Output {
    Preview(Draft),
    Ready(Prepared),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request { Edit, Prepare, Place }

struct Prepared {
    snapshot: ImportSnapshot,
    output: PathBuf,
    glb: Vec<u8>,
    model: Arc<CookedGltfModel>,
    ground: ColliderGeometry3D,
    trees: u32,
}

fn candidate(state: &EditorState, path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) && state.assets_root == state.project_root.join("assets")
        && path.starts_with(&state.assets_root) && !state.external_projects.active() && state.project_sprite_slice == 0
}

fn blocked(state: &EditorState, path: &Path) -> Option<&'static str> {
    if !candidate(state, path) || state.selected_asset.as_deref() != Some(path) || state.inspector_locked
        || crate::project_panel::selection::has_foreign_target(state) { return Some("Select one PNG in Project and unlock the Inspector."); }
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() { return Some("Stop Play to create terrain."); }
    if state.native_sprite_preview.enabled && state.native_sprite_preview.ready(state, path).is_none() { return Some("Wait for the image to load."); }
    if let Some(draft) = &state.sprite_import {
        if draft.dirty() || draft.confirm_removed.busy() { return Some("Apply or revert the image settings first."); }
        if draft.path() == path && (draft.original.is_err() || draft.disk_error.is_some()) { return Some("Reload the image and check its metadata."); }
    }
    None
}

pub(crate) fn running(state: &EditorState) -> bool { state.tools.terrain.as_ref().is_some_and(|p| p.job.is_some()) }

pub(crate) fn poll(state: &mut EditorState) -> bool {
    let Some(panel) = state.tools.terrain.as_mut() else { return false };
    if state.selected_asset.as_deref() != Some(&panel.path) || state.is_playing || state.is_paused || state.code.debugger.paused.is_some() {
        panel.closed = true;
    }
    if panel.job.as_ref().is_some_and(|job| !job.is_finished()) { return false; }
    if panel.closed {
        state.tools.terrain = None;
        return true;
    }
    let Some(job) = panel.job.take() else { return false };
    match job.join().unwrap_or_else(|_| Err("Terrain preparation stopped. Try a smaller grid.".into())) {
        Ok(Output::Preview(draft)) => panel.draft = Some(draft),
        Ok(Output::Ready(prepared)) => panel.ready = Some(prepared),
        Err(error) => panel.error = Some(error),
    }
    true
}

fn read_source(path: &Path) -> Result<(Vec<u8>, ImportSnapshot), String> {
    let source = me_project::open_plain_file(path, false, false).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    source.take(terrain::MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > terrain::MAX_INPUT_BYTES { return Err("Use a PNG no larger than 16 MiB.".into()); }
    let sidecar = AssetMeta::sidecar_path(path);
    let _meta = match me_project::open_plain_file(&sidecar, false, false) {
        Ok(file) if file.metadata().map_err(|e| e.to_string())?.len() <= 1 << 20 => Some(file),
        Ok(_) => return Err("Image metadata exceeds 1 MiB.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let (snapshot, _) = ImportSnapshot::from_bytes(path, &bytes, blake3::hash(&bytes))?;
    Ok((bytes, snapshot))
}

fn prepare(baked: terrain::Baked, snapshot: ImportSnapshot, output: PathBuf) -> Result<Output, String> {
    let terrain::Baked { glb, vertices, triangles: indices, trees } = baked;
    let ground = ColliderGeometry3D::TriMesh { vertices, indices };
    if !ground.is_valid_authoring() { return Err("Terrain collision geometry is invalid.".into()); }
    let model = me_asset::cook_glb_static_model(&glb).map_err(|error| error.to_string())?;
    if model.skin.is_some() || !model.valid_material_sections() || !model.warnings.is_empty() || model.material.albedo.is_none() {
        return Err("Terrain mesh or materials failed the static import check.".into());
    }
    Ok(Output::Ready(Prepared { snapshot, output, glb, model: Arc::new(model), ground, trees }))
}

fn start(panel: &mut Panel, job: impl FnOnce() -> Result<Output, String> + Send + 'static) -> Result<(), String> {
    panel.ready = None;
    panel.job = Some(std::thread::Builder::new().name("terrain-bake".into()).spawn(job).map_err(|e| e.to_string())?);
    Ok(())
}

fn execute(state: &mut EditorState, app: &mut App, panel: &mut Panel, request: Request) -> Result<(), String> {
    let path = &panel.path;
    if let Some(reason) = blocked(state, path) { return Err(reason.into()); }
    let folder = path.parent().ok_or("Missing image folder.")?;
    let _parents = creation::pin_folder(state, folder).map_err(|e| e.to_string())?;
    let (bytes, snapshot) = read_source(path)?;
    if let Some(draft) = state.sprite_import.as_ref().filter(|d| d.path() == path)
        && !draft.original.as_ref().is_ok_and(|loaded| loaded.matches(&snapshot)) {
        return Err("Image or metadata changed. Reload the image before preparing terrain.".into());
    }
    let settings = panel.settings;
    if request == Request::Edit {
        return start(panel, move || Ok(Output::Preview(Draft::new(snapshot, HeightField::from_png(&bytes, settings.cells)?))));
    }
    if panel.draft.as_ref().is_some_and(|draft| !snapshot.matches(&draft.snapshot)) {
        return Err("Image or metadata changed. Discard height edits and reload the image.".into());
    }
    if request == Request::Prepare {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or("Invalid heightmap name.")?;
        let output = creation::available(folder, &format!("{stem}_Terrain"), "glb").map_err(|e| e.to_string())?;
        let field = panel.draft.as_ref().map(|draft| draft.field.clone());
        return start(panel, move || {
            let baked = match field {
                Some(field) => field.bake(settings)?,
                None => terrain::bake_png(&bytes, settings)?,
            };
            prepare(baked, snapshot, output)
        });
    }
    if !app.world.contains_resource::<TransactionLog>() || !state.cam_target.is_finite() { return Err("Open an editable scene and reset the Scene camera.".into()); }
    let prepared = panel.ready.as_ref().ok_or("Prepare the terrain first.")?;
    if !snapshot.matches(&prepared.snapshot) { return Err("Image or metadata changed. Prepare the terrain again.".into()); }
    creation::create(state, &prepared.output, &prepared.glb, ImporterKind::GltfMesh).map_err(|e| format!("Prepare again to choose a free GLB name. {e}"))?;
    let prepared = panel.ready.take().unwrap();
    state.refresh_assets();
    let output = state.rel_path(&prepared.output);
    place_model(state, app, prepared).map_err(|e| format!("Saved {output}. Scene placement failed. {e}"))?;
    state.log("INFO", format!("Created {output}. Scene undo keeps the model in Project."));
    Ok(())
}

fn place_model(state: &mut EditorState, app: &mut App, prepared: Prepared) -> Result<(), String> {
    let source = ModelSource::from_file(&state.project_root, &prepared.output)?;
    let binding = crate::skinning_3d::static_source(&state.project_root, &source)?;
    let mesh = MeshRenderer::from_gltf_material(skinning_3d::UNRESOLVED_MESH, &prepared.model.material);
    let local = LocalTransform { translation: state.cam_target.to_array(), ..LocalTransform::IDENTITY };
    let body = RigidBody3D { kind: BodyKind::Fixed, ..Default::default() };
    let op = crate::scene_ops::create::plan(app, None, "Terrain", local, |object| {
        object.insert((mesh, binding, body, Collider3D::default(), prepared.ground));
    }).ok_or("Could not prepare the scene object.")?;
    // commit_creation synchronizes static meshes. Reuse the model prepared by the worker.
    skinning_3d::stage_gltf_import(&mut app.world, &state.project_root, &source, 0, prepared.model);
    if !state.commit_creation(app, TransactionBatch { label: "Create Terrain".into(), ops: vec![op] }) { return Err("Scene edit rejected.".into()); }
    Ok(())
}
