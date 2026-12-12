use super::*;
use std::fs;

use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::ColorTarget, workspace::find_rect};
use me_scene::TransactionLog;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

fn project() -> me_project::StagingDir {
    let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&parent).unwrap();
    me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap()
}

fn editor(path: &std::path::Path) -> (EditorState, App) {
    let mut state = EditorState::for_project(path.into(), path.join("assets"));
    let mut app = crate::build_editor_app(true);
    restore(&mut state, &mut app);
    (state, app)
}

fn lighting(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::lighting_panel::build_lighting_panel(&mut tree, app, state, 460.0, 740.0);
    tree.set_root(root);
    tree.compute_layout(460.0, 740.0);
    tree
}

fn point(tree: &UiTree, id: &str, fraction: f32) -> [f32; 2] {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    [rect.x + rect.width * fraction, rect.y + rect.height * 0.5]
}

fn move_to(input: &mut EditorInputController, tree: &UiTree, [x, y]: [f32; 2], state: &mut EditorState, app: &mut App) {
    input.handle_cursor_moved(x, y, Some(tree), state, app);
}

fn click(input: &mut EditorInputController, id: &str, state: &mut EditorState, app: &mut App) {
    let tree = lighting(state, app);
    let [x, y] = point(&tree, id, 0.5);
    assert_eq!(crate::controls::hover_name(&tree, x, y), id);
    move_to(input, &tree, [x, y], state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, state, app, None);
    }
}

#[test]
fn render_preview_and_dock_limit_reads_and_replace_only_their_own_files() {
    let project = project();
    let root = project.path();
    let (mut state, app) = editor(root);
    let snapshot = Snapshot::capture(&state, &app);
    let shared = root.join("shared");
    let dock = "Library/EditorLayouts/custom.ron";
    fs::create_dir_all(root.join("Library/EditorLayouts")).unwrap();
    fs::write(&shared, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
    fs::hard_link(&shared, root.join(FILE)).unwrap();
    fs::hard_link(&shared, root.join(dock)).unwrap();
    assert_eq!(layout_file::read(root, FILE, MAX_BYTES).unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert!(layout_file::write(root, "Library/EditorLayouts/../../shared", "oops").is_err());
    save(&mut state, snapshot);
    state.save_custom_layout();
    assert_eq!(fs::read(&shared).unwrap(), vec![b'a'; MAX_BYTES as usize + 1]);
    let (reopened, next_app) = editor(root);
    assert!(has_project_preference(&reopened));
    assert_eq!(Snapshot::capture(&reopened, &next_app), snapshot);
    assert!(matches!(reopened.layout, crate::state::EditorLayout::Custom));
}

#[test]
fn render_preview_lighting_pointer_history_and_reopen() {
    let project = project();
    let path = project.path().join(FILE);
    let (mut state, mut app) = editor(project.path());
    let mut input = EditorInputController::default();
    let original = Snapshot::capture(&state, &app);
    let history = app.world.resource::<TransactionLog>().undo_len();
    state.scene_dirty = false;

    click(&mut input, "LightFogToggle", &mut state, &mut app);
    assert_ne!(state.tools.fog_enabled, original.environment.fog_enabled);
    let toggled = fs::read(&path).unwrap();
    let tree = lighting(&state, &app);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.45), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.8), &mut state, &mut app);

    let dragged = state.tools.fog_density;
    assert_ne!(dragged, original.environment.fog_density);
    assert_eq!(fs::read(&path).unwrap(), toggled);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.preview_lighting.undo.len(), 2);
    assert_ne!(fs::read(&path).unwrap(), toggled);

    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    assert_eq!(state.tools.fog_density, original.environment.fog_density);
    assert_eq!(fs::read(&path).unwrap(), toggled);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    assert_eq!(state.tools.fog_density, dragged);

    let tree = lighting(&state, &app);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.2), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.tools.fog_density, dragged);
    assert_eq!(state.preview_lighting.undo.len(), 2);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);

    let (mut reopened, mut next_app) = editor(project.path());
    assert_eq!(Snapshot::capture(&reopened, &next_app), Snapshot::capture(&state, &app));
    assert!(reopened.preview_lighting.undo.is_empty());
    reopened.new_2d_scene(&mut next_app);
    assert_eq!(reopened.tools.fog_density, dragged);
}

#[test]
fn render_preview_fog_color_and_cas_keep_scene_clean_and_share_history() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let path = project.path().join(FILE);
    state.scene_dirty = false;

    assert!(crate::tool_actions::handle_tool_command("OpenColor_Fog", &mut state, &mut app));
    assert!(matches!(state.color_target, Some(ColorTarget::FogColor)));
    crate::color_picker::begin_input_color_drag(&app, &mut state);
    crate::color_picker::apply_color(&mut app, &mut state, [0.1, 0.3, 0.6, 1.0]);
    assert!(!path.exists());
    let color = [0.2, 0.4, 0.7, 1.0];
    crate::color_picker::apply_color(&mut app, &mut state, color);
    assert!(crate::color_picker::finish_input_color_drag(&mut app, &mut state, true));
    assert_eq!(state.preview_lighting.undo.len(), 1);

    assert!(crate::tool_actions::handle_tool_command("UrpUpscale_Linear", &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("UrpTm_Neutral", &mut state, &mut app));
    assert!(crate::tool_actions::apply_tool_slider("Slider_UrpCasSharp", 0.75, &mut state, &mut app));
    assert!(crate::tool_actions::apply_tool_slider("Slider_UrpCasSharp", 0.0, &mut state, &mut app));
    let current = Snapshot::capture(&state, &app);
    assert_eq!(current.pipeline.upscaling_filter, me_render::UpscalingFilter::Bilinear);
    assert_eq!(current.pipeline.tonemap_mode, me_render::TonemapMode::Neutral);
    assert_eq!(current.pipeline.cas_sharpness, 0.0);
    assert_eq!(state.tools.fog_color, color);

    assert!(crate::tool_actions::handle_tool_command("RenderPreviewUndo", &mut state, &mut app));
    assert_eq!(app.world.resource::<RenderPipelineAsset>().cas_sharpness, 0.75);
    assert!(crate::tool_actions::handle_tool_command("RenderPreviewRedo", &mut state, &mut app));
    let (reopened, next_app) = editor(project.path());
    assert_eq!(Snapshot::capture(&reopened, &next_app), current);
    assert!(!state.scene_dirty);
}
