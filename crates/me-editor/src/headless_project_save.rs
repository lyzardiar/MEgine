//! Save and reopen an Empty template through the Editor's scene document workflow.

use crate::{build_editor_app, controls_ctx::find_named_rect, state::EditorState, viewport_tabs::build_game_pane};
use me_app::App;
use me_asset::AssetMeta;
use me_project::{Project, Role};
use me_render::{Camera3D, CameraProjection, ExtractedScene};
use me_scene::SceneName;
use me_ui::UiTree;
use std::{error::Error, ffi::OsString, fs, path::{Path, PathBuf}};

pub(crate) fn verify(args: &[OsString]) -> Result<(), Box<dyn Error>> {
    let [root] = args else { return Err("expected --verify-empty-project-save PROJECT".into()); };
    let root = Path::new(root);
    let (mut state, mut app, scene) = open(root, 5.0)?;
    let sidecar = AssetMeta::sidecar_path(&scene);
    let original_meta = fs::read(&sidecar)?;
    let original_scene = fs::read(&scene)?;
    let camera = state.selected.ok_or("MainCamera was not selected")?;
    app.world.get_mut::<Camera3D>(camera).ok_or("selected entity has no camera")?.orthographic_size = 6.0;
    state.scene_dirty = true;
    state.save_current_scene(&mut app);
    if state.scene_dirty || fs::read(&scene)? == original_scene || fs::read(&sidecar)? != original_meta {
        return Err("save did not persist the change or altered the scene sidecar".into());
    }
    drop((state, app));
    let (mut state, mut app, reopened) = open(root, 6.0)?;
    if reopened != scene { return Err("reopened a different startup scene".into()); }
    state.enter_play_mode(&mut app);
    crate::script_ui::consume_diagnostics(&mut state, &mut app);
    if state.console_logs.iter().any(|entry| matches!(entry.level, "WARN" | "ERR")) {
        return Err("Empty play session logged a warning or error".into());
    }
    state.exit_play_mode(&mut app);
    println!("Empty save/reopen OK: MainCamera orthographic_size=6, sidecar=unchanged, camera_warning=0, script_warning=0");
    Ok(())
}

fn open(root: &Path, size: f32) -> Result<(EditorState, App, PathBuf), Box<dyn Error>> {
    let project = Project::open(root)?;
    if !project.manifest.script_entry.is_empty() || project.script_warning().is_some() || project.assets != project.root.join("assets") {
        return Err("expected an Empty project with its assets mounted and an empty script entry".into());
    }
    let (state, mut app, scene) = open_project_scene(project, None)?;
    let mut cameras = app.world.query::<(&SceneName, &Camera3D)>();
    let mut cameras = cameras.iter(&app.world);
    let valid = cameras.next().is_some_and(|(name, camera)| name.0 == "MainCamera" && camera.active
        && camera.projection == CameraProjection::Orthographic && camera.orthographic_size == size);
    if !valid || cameras.next().is_some() || app.world.resource::<ExtractedScene>().active_camera.is_none() {
        return Err(format!("expected one active orthographic MainCamera with size {size}").into());
    }
    let mut tree = UiTree::new();
    let pane = build_game_pane(&mut tree, &mut app, &state, 640.0, 480.0);
    tree.set_root(pane);
    tree.compute_layout(640.0, 480.0);
    if find_named_rect(&tree, "game_view").is_none() || find_named_rect(&tree, "GameNoCameraWarning").is_some() {
        return Err("Game viewport missing or showing a missing-camera warning".into());
    }
    Ok((state, app, scene))
}

pub(crate) fn open_project_scene(project: Project, override_path: Option<&Path>) -> Result<(EditorState, App, PathBuf), Box<dyn Error>> {
    let scene = project.scene(override_path, Role::Editor, true)?.absolute;
    let mut state = EditorState::for_project(project.root, project.assets);
    let mut app = build_editor_app(true);
    state.open_scene_document(&scene, &mut app)?;
    Ok((state, app, scene))
}
