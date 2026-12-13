use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::AssetTypeFilter};
use me_asset::{AssetMeta, ImporterKind};
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{fs, path::PathBuf, time::{Duration, Instant}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

fn put(root: &Path, name: &str, text: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    AssetMeta::for_path(name, ImporterKind::Raw).write(&path).unwrap();
    path
}

fn linked(path: &str) -> String {
    let schema = me_scene::SCENE_SCHEMA_VERSION;
    format!(r#"(schema_version:{schema},name:"Room",entities:[(
        stable_id:1, name:"Door", tag:"", parent_id:None,
        translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.),
        prefab_link:Some((source:(path:"{path}"), instance_root_id:1, source_entity_id:7)),
    )])"#)
}

fn fixture() -> (me_project::StagingDir, EditorState, App) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/ref-fixtures");
    fs::create_dir_all(&scratch).unwrap();
    let temp = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let root = temp.path();
    let target = put(root, "assets/Doors/Wood.png", "target");
    let prefab = "assets/Doors/Oak.prefab.ron";
    put(root, prefab, &linked("assets/Doors/Wood.png"));
    for i in 0..8 {
        put(root, &format!("assets/Scenes/Room{i}.mscene.ron"), &linked(prefab));
    }
    put(root, "assets/Broken.prefab.ron", "bad");
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    state.selected_asset = Some(target);
    (temp, state, crate::build_editor_shell_app(true))
}

fn wait(state: &EditorState) -> &Session {
    let s = state.project_refs.as_ref().expect("missing reference session");
    let start = Instant::now();
    while s.job.output.get().is_none() {
        assert!(start.elapsed() < Duration::from_secs(15), "reference worker did not finish");
        std::thread::sleep(Duration::from_millis(4));
    }
    s.job.output.get().unwrap().as_ref().unwrap();
    s
}

fn click(state: &mut EditorState, app: &mut App, id: &str, size: [f32; 2]) {
    let [w, h] = size;
    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle::default());
    crate::modal_windows::attach_active_modal(&mut tree, root, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    let rect = crate::controls_ctx::find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
    assert!(rect.width > 0. && rect.height > 0. && rect.y + rect.height <= h, "{id}: {rect:?}");
    let mut input = EditorInputController::default();
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::controls::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), id);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, state, app, None);
}

fn key(state: &mut EditorState, app: &mut App, code: KeyCode) {
    EditorInputController::default().route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
}

#[test]
fn project_refs_queries_saved_graph_pages_and_reveals_without_opening_scene() {
    let (_stage, mut state, mut app) = fixture();
    let original = state.selected_asset.clone().unwrap();
    let initial = fs::read(AssetMeta::sidecar_path(&original)).unwrap();
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    let scene = state.active_scene_path.clone();
    assert!(crate::control_actions::handle_unity_command("AssetFindProjectRefsBtn", &mut state, &mut app, None));
    assert_eq!(state.active_modal, ActiveModal::AssetReferences);
    let s = wait(&state);
    assert_eq!(s.rows().len(), 1);
    assert_eq!(s.rows()[0].path, "assets/Doors/Oak.prefab.ron");
    let first = s.reveal_id(0);
    let size = [400., 360.];
    click(&mut state, &mut app, "ProjectRefsDepth", size);
    assert_eq!(wait(&state).rows().len(), 9);
    assert!(wait(&state).copy_text().contains("2\tassets/Scenes/Room7.mscene.ron"));
    command(&first, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::AssetReferences, "stale depth button");
    click(&mut state, &mut app, "ProjectRefsNext", size);
    assert_eq!(wait(&state).page, 1);
    key(&mut state, &mut app, KeyCode::PageUp);
    assert_eq!(wait(&state).page, 0);
    click(&mut state, &mut app, "ProjectRefsIssues", size);
    assert!(wait(&state).rows().iter().any(|row| row.path == "assets/Broken.prefab.ron"));
    click(&mut state, &mut app, "ProjectRefsUses", size);
    assert!(wait(&state).rows().is_empty());
    click(&mut state, &mut app, "ProjectRefsUsed", size);
    key(&mut state, &mut app, KeyCode::ArrowRight);
    let last = wait(&state).reveal_id(8);
    state.project_search = "empty search".into();
    state.project_type_filter = AssetTypeFilter::All;
    click(&mut state, &mut app, &last, [960., 600.]);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(state.current_dir, state.assets_root.join("Scenes"));
    assert_eq!(state.selected_asset, Some(state.assets_root.join("Scenes/Room7.mscene.ron")));
    assert!(state.project_search.is_empty());
    assert_eq!(state.active_scene_path, scene);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&original)).unwrap(), initial);
    open(&mut state, false);
    let size = [600., 400.];
    click(&mut state, &mut app, "ProjectRefsUses", size);
    assert_eq!(wait(&state).rows()[0].path, "assets/Doors/Oak.prefab.ron");
    click(&mut state, &mut app, "ProjectRefsDepth", size);
    assert_eq!(wait(&state).rows()[1].path, "assets/Doors/Wood.png");
    click(&mut state, &mut app, "ProjectRefsClose", size);
    assert!(state.project_refs.is_none());
}

#[test]
fn project_refs_rechecks_folder_and_rejects_stale_results_and_cancelled_workers() {
    let (_stage, mut state, mut app) = fixture();
    state.selected_asset = Some(state.assets_root.join("Doors"));
    open(&mut state, false);
    let job = Arc::clone(&state.project_refs.as_ref().unwrap().job);
    key(&mut state, &mut app, KeyCode::Escape);
    assert!(job.progress.stopped());
    assert!(state.project_refs.is_none());
    open(&mut state, false);
    assert_eq!(wait(&state).rows().len(), 8, "files within the selected folder are not external owners");
    let old = wait(&state).reveal_id(0);
    put(&state.project_root, "assets/Scenes/Room8.mscene.ron", &linked("assets/Doors/Oak.prefab.ron"));
    state.refresh_assets();
    command(&old, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::AssetReferences);
    assert!(wait(&state).stale(&state));
    click(&mut state, &mut app, "ProjectRefsRefresh", [440., 360.]);
    assert_eq!(wait(&state).rows().len(), 9);
    command(&old, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::AssetReferences);
    assert_ne!(wait(&state).reveal_id(0), old);
    key(&mut state, &mut app, KeyCode::Escape);
    assert_eq!(state.active_modal, ActiveModal::None);
}
