mod replay;

use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::OpenMenu, workspace::find_rect};
use me_project::StagingDir;
use me_ui::{FontKind, UiStyle, UiTree, WidgetKind};
use std::{fs, time::Duration};
use winit::event::{ElementState, MouseButton};

fn project(manifest: Option<&str>) -> StagingDir {
    let project = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = project.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE), r#"(name:"Package UI",engine_version:"2.0.0",startup_scene:"assets/scenes/main.mscene")"#).unwrap();
    if let Some(manifest) = manifest {
        fs::create_dir(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/manifest.json"), manifest).unwrap();
    }
    project
}

fn editor(project: &StagingDir) -> (EditorState, App) {
    let state = EditorState::for_project(project.path().into(), project.path().join("assets"));
    (state, crate::build_editor_shell_app(true))
}

fn scan(state: &mut EditorState) -> &Output {
    let (wake, done) = mpsc::channel();
    poll(state, Some(move || { let _ = wake.send(()); }));
    done.recv_timeout(Duration::from_secs(15)).unwrap();
    poll(state, None::<fn()>);
    state.package_preview.session.as_ref().unwrap().output.as_ref().unwrap()
}

fn modal(state: &EditorState, app: &App, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Workspace", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), ..Default::default() });
    tree.set_root(root);
    crate::modal_windows::attach_active_modal(&mut tree, root, app, state, width, height);
    tree.compute_layout(width, height);
    tree
}

fn click(input: &mut EditorInputController, tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}"));
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::controls_ctx::hover_name(tree, x, y), id);
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

fn assert_no_package_writes(project: &StagingDir) {
    for file in ["Library", "Packages/packages-lock.json", "assets/Packages", "assets/.mengine-packages.pending", "assets/.mengine-packages-backup"] {
        assert!(!project.path().join(file).exists(), "{file}");
    }
}

#[test]
fn native_window_menu_opens_read_only_status_and_plan_in_play_mode() {
    let manifest = r#"{"schema":1,"dependencies":{}}"#;
    let project = project(Some(manifest));
    let (mut state, mut app) = editor(&project);
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 1100.0, 820.0);
    let mut input = EditorInputController::default();
    click(&mut input, &tree, "Menu_Window", &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::Window);
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 1100.0, 820.0);
    click(&mut input, &tree, OPEN, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::AssetPackages);
    assert!(crate::modal_windows::blocks_workspace(&state));
    assert_eq!(scan(&mut state).summary, "Status ready");

    state.is_playing = true;
    let tree = modal(&state, &app, 320.0, 288.0);
    click(&mut input, &tree, "AssetPackagesPlanUpdate", &mut state, &mut app);
    let plan = scan(&mut state);
    assert_eq!(plan.summary, "Plan ready · Changes available");
    assert!(plan.text.contains("Planned versions"));
    assert!(plan.text.contains("Root requirements"));
    for invalid in ["AssetPackagesInstall", "AssetPackagesApply", "ExtensionRun", "BuildRunBtn"] {
        crate::control_actions::handle_unity_command(invalid, &mut state, &mut app, None);
    }
    assert_eq!(state.active_modal, ActiveModal::AssetPackages);
    assert_eq!(fs::read_to_string(project.path().join("Packages/manifest.json")).unwrap(), manifest);
    assert_no_package_writes(&project);

    input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert!(state.package_preview.session.is_none());
}

#[test]
fn closed_or_superseded_queries_cannot_publish_old_results() {
    let project = project(Some(r#"{"schema":1,"dependencies":{}}"#));
    let (mut state, mut app) = editor(&project);
    open(&mut state, &mut app);
    let (old, result) = mpsc::channel();
    state.package_preview.worker = Some(result);
    state.package_preview.session.as_mut().unwrap().pending = false;

    command("CloseModalBtn", &mut state);
    open(&mut state, &mut app);
    command("AssetPackagesPlanRollback", &mut state);
    assert!(old.send(Output::error("Stale status".into())).is_ok());
    let newest = scan(&mut state);
    assert!(newest.blocked);
    assert!(newest.text.contains("no previous package installation"));
    assert!(!newest.text.contains("Stale status"));
    assert_no_package_writes(&project);
}

#[test]
fn switching_projects_discards_finished_results_and_handles_empty_project() {
    let first = project(Some(r#"{"schema":1,"dependencies":{}}"#));
    let empty = project(None);
    let (mut state, mut app) = editor(&first);
    open(&mut state, &mut app);
    let (old, result) = mpsc::channel();
    state.package_preview.worker = Some(result);
    state.package_preview.session.as_mut().unwrap().pending = false;
    state.project_root = empty.path().into();
    state.assets_root = empty.path().join("assets");
    assert!(old.send(Output::error("Wrong project".into())).is_ok());

    poll(&mut state, None::<fn()>);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert!(state.package_preview.session.is_none());
    assert!(state.package_preview.worker.is_none());
    open(&mut state, &mut app);
    let output = scan(&mut state);
    assert_eq!(output.summary, "No packages configured");
    assert!(!output.blocked && !output.text.contains("Wrong project"));
    assert_no_package_writes(&first);
    assert_no_package_writes(&empty);
}

#[test]
fn missing_configuration_cannot_hide_package_recovery() {
    let project = project(None);
    let journal = project.path().join("assets/.mengine-packages.pending");
    fs::write(&journal, "pending").unwrap();
    let output = read(project.path(), PreviewAction::Status);
    assert!(output.blocked && output.text.contains("transaction recovery pending"), "{}", output.text);
    assert_eq!(fs::read_to_string(journal).unwrap(), "pending");
}

#[test]
fn malformed_manifest_and_offline_failure_show_blockers_and_allow_refresh() {
    let project = project(Some("{bad"));
    let (mut state, mut app) = editor(&project);
    open(&mut state, &mut app);
    let failed = scan(&mut state);
    assert!(failed.blocked);
    assert!(failed.text.contains("manifest.json"));
    fs::write(project.path().join("Packages/manifest.json"), r#"{"schema":1,"dependencies":{}}"#).unwrap();
    command("AssetPackagesRefresh", &mut state);
    assert!(!scan(&mut state).blocked);
    command("AssetPackagesPlanOffline", &mut state);
    let offline = scan(&mut state);
    assert!(offline.blocked);
    assert!(offline.text.contains("offline install requires packages-lock.json"));
    assert_no_package_writes(&project);
}

#[test]
fn narrow_modal_keeps_actions_reachable_and_paginates_long_diagnostics() {
    let project = project(None);
    let (mut state, mut app) = editor(&project);
    open(&mut state, &mut app);
    let error = format!("Package checksum mismatch\n{}\nEND", "目录/longpath-".repeat(160));
    state.package_preview.session.as_mut().unwrap().output = Some(Output::error(error.clone()));
    let size = [320.0, 285.0];
    let mut joined = String::new();
    let mut pages = 0;
    loop {
        let tree = modal(&state, &app, size[0], size[1]);
        let bounds = find_rect(&tree, "ModalDialog").unwrap();
        assert!(bounds.x >= 0.0 && bounds.y >= 0.0 && bounds.x + bounds.width <= size[0] && bounds.y + bounds.height <= size[1]);
        for id in ["CloseModalBtn", "AssetPackagesPlanInstall", "AssetPackagesPlanOffline", "AssetPackagesPlanUpdate", "AssetPackagesPlanRollback", "AssetPackagesRefresh"] {
            let rect = find_rect(&tree, id).unwrap();
            assert!(bounds.contains(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), "{id}");
        }
        let node = tree.iter().find(|(_, node)| node.name == "AssetPackagesReportText").unwrap().1;
        let WidgetKind::Label { text, .. } = &node.kind else { panic!("Missing report text"); };
        let rect = find_rect(&tree, "AssetPackagesReportText").unwrap();
        assert!(!text.is_empty());
        assert!(crate::kit::wrapped_text_height(text, 12.0, FontKind::Sans, rect.width) <= rect.height);
        joined.push_str(text);
        pages += 1;
        let Some(_) = find_rect(&tree, "AssetPackagesNext") else { break; };
        assert!(pages < 100);
        key(KeyCode::PageDown, &mut state);
    }
    assert!(pages > 1);
    assert_eq!(joined, error);
    let before = state.package_preview.session.as_ref().unwrap().pages.len();
    key(KeyCode::PageUp, &mut state);
    assert_eq!(state.package_preview.session.as_ref().unwrap().pages.len(), before - 1);
}
