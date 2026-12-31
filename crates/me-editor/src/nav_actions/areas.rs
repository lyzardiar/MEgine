use super::{scene_name, set_surface, surface_remove_reason};
use crate::state::EditorState;
use me_app::App;
use me_ecs::Entity;
use me_render::SceneRenderer;
use me_scene::{NavMeshAssetStatus3D, NavMeshRegistry3D, NavMeshSurface3D, navigation, transaction::TransactionLog};

pub(crate) fn dirty(app: &App) -> bool { navigation::navmesh_areas_dirty_3d(&app.world) }

pub(crate) fn save_target(state: &EditorState, app: &App) -> Result<Entity, &'static str> {
    if state.is_playing { return Err("Read-only while playing"); }
    let registry = app.world.get_resource::<NavMeshRegistry3D>().ok_or("No active NavMesh surface")?;
    let owner = registry.active_surface.ok_or("No active NavMesh surface")?;
    let reason = surface_remove_reason(state, app, owner);
    if !reason.is_empty() { return Err(reason); }
    let binding = app.world.get::<NavMeshSurface3D>(owner).ok_or("No active NavMesh surface")?;
    if registry.diagnostic.is_some() && dirty(app) { return Err("The NavMesh changed on disk. Revert Areas to reload it."); }
    if !binding.enabled || binding.asset_guid.is_none() || binding.asset_guid != registry.active_guid
        || registry.status != NavMeshAssetStatus3D::Ready || registry.loaded_mesh.is_none() {
        return Err("The active NavMesh must be ready before saving areas");
    }
    if state.project_root.as_os_str().is_empty() { return Err("Open a project to save NavMesh areas"); }
    if state.active_scene_path.as_ref().is_some_and(|path| std::fs::metadata(state.project_root.join(path)).is_ok_and(|meta| meta.permissions().readonly())) {
        return Err("The scene file is read-only");
    }
    if !app.world.contains_resource::<TransactionLog>() { return Err("Saving areas requires scene history"); }
    Ok(owner)
}

fn save(state: &mut EditorState, app: &mut App, renderer: Option<&SceneRenderer>) -> Result<(), String> {
    let owner = save_target(state, app)?;
    let binding = app.world.get::<NavMeshSurface3D>(owner).cloned().ok_or("No active NavMesh surface")?;
    let (guid, path) = navigation::publish_navmesh_areas_3d(&app.world, &state.project_root, scene_name(state), owner)?;
    let updated = NavMeshSurface3D { asset_guid: Some(guid), asset_path: path.clone(), ..binding };
    let bound = set_surface(state, app, owner, Some(updated), "Save NavMesh Areas");
    state.refresh_assets();
    bound?;
    me_scene::refresh_navmesh_editor_3d(&mut app.world, &state.project_root, |id| renderer.and_then(|renderer| renderer.cpu_mesh(id)));
    let registry = app.world.resource::<NavMeshRegistry3D>();
    if registry.active_surface != Some(owner) || registry.active_guid != Some(guid) || registry.active_path != path || registry.loaded_mesh.is_none() {
        return Err(registry.diagnostic.clone().unwrap_or_else(|| "Could not activate the saved NavMesh areas".into()));
    }
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App, renderer: Option<&SceneRenderer>) {
    if state.is_playing || !dirty(app) { return; }
    let result = if name == "NavPreviewAreaSave" { save(state, app, renderer) } else {
        navigation::revert_navmesh_areas_3d(&mut app.world).map(|()| {
            me_scene::refresh_navmesh_editor_3d(&mut app.world, &state.project_root, |id| renderer.and_then(|renderer| renderer.cpu_mesh(id)));
        })
    };
    state.nav.error = result.err();
    state.nav.error_field = state.nav.error.as_ref().map(|_| name.into());
}
