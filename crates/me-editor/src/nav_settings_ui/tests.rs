use super::*;
use crate::control_actions::handle_unity_command;
use crate::state::{ActiveModal, EditorState, SettingsCategory};
use me_app::App;
use me_ecs::LocalTransform;
use me_project::nav_settings::{NAVIGATION_SETTINGS_PATH, load_navigation_settings};
use me_scene::{NavAgent3D, NavMeshSurface3D, TransactionLog};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempProject(PathBuf);

impl TempProject {
    fn new(tag: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("me_nav_settings_ui_{tag}_{}_{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture(tag: &str) -> (TempProject, App, EditorState) {
    let dir = TempProject::new(tag);
    let app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.project_root = dir.path().to_owned();
    (dir, app, state)
}

fn cmd(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "command not handled: {id}");
}

fn node_exists(tree: &UiTree, name: &str) -> bool {
    tree.iter().any(|(_, n)| n.name == name)
}

fn button_label(tree: &UiTree, name: &str) -> String {
    let node = tree.iter().find(|(_, n)| n.name == name).unwrap_or_else(|| panic!("missing node {name}")).1;
    match &node.kind {
        WidgetKind::Button { label, .. } if !label.is_empty() => label.clone(),
        WidgetKind::Button { .. } => {
            let lbl_name = format!("{name}::lbl");
            let child = tree.iter().find(|(_, n)| n.name == lbl_name).unwrap_or_else(|| panic!("missing node {lbl_name}")).1;
            match &child.kind {
                WidgetKind::Label { text, .. } => text.clone(),
                _ => panic!("unexpected child widget kind for {lbl_name}"),
            }
        }
        WidgetKind::Label { text, .. } => text.clone(),
        _ => panic!("unexpected widget kind for {name}"),
    }
}

#[test]
fn settings_draft_add_edit_remove_protection_save_and_revert() {
    let (dir, mut app, mut state) = fixture("draft");
    state.active_modal = ActiveModal::ProjectSettings;
    cmd(&mut state, &mut app, "SettingsCat_Navigation");
    assert_eq!(state.settings_category, SettingsCategory::Navigation);

    // Default Humanoid (#0) cannot be removed.
    cmd(&mut state, &mut app, "NavSet_RemoveBtn");
    assert_eq!(state.nav.settings.borrow().settings.agent_types.len(), 1);
    assert!(state.nav.settings.borrow().status.as_ref().is_some_and(|(_, is_err)| *is_err));

    // Add a new agent type and verify UI builds.
    cmd(&mut state, &mut app, "NavSet_AddBtn");
    assert_eq!(state.nav.settings.borrow().settings.agent_types.len(), 2);
    let giant_id = state.nav.settings.borrow().selected_id;
    assert_eq!(giant_id, 1);

    // Rename and edit numeric fields through the focus/commit route.
    cmd(&mut state, &mut app, FIELD_NAME);
    state.numeric_draft = "Giant".into();
    assert!(crate::nav_actions::finish_field(&mut state, &mut app, true));
    assert_eq!(state.nav.settings.borrow().selected().unwrap().name, "Giant");

    // Duplicate name (case-insensitive) is rejected.
    cmd(&mut state, &mut app, FIELD_NAME);
    state.numeric_draft = "humanoid".into();
    assert!(crate::nav_actions::finish_field(&mut state, &mut app, true));
    assert_eq!(state.nav.settings.borrow().selected().unwrap().name, "Giant");
    assert!(state.nav.settings.borrow().status.as_ref().is_some_and(|(_, is_err)| *is_err));

    // Numeric edit and step buttons.
    cmd(&mut state, &mut app, FIELD_RADIUS);
    state.numeric_draft = "1.25".into();
    assert!(crate::nav_actions::finish_field(&mut state, &mut app, true));
    cmd(&mut state, &mut app, "NavSet_Step_AgentRadius_Inc");
    cmd(&mut state, &mut app, "NavSet_Step_MaxSlope_Dec");
    let edited = state.nav.settings.borrow().selected().unwrap().settings;
    assert!((edited.agent_radius - 1.30).abs() < 1e-4);
    assert!((edited.max_slope_deg - 44.0).abs() < 1e-4);

    // Save writes ProjectSettings/NavigationSettings.ron.
    cmd(&mut state, &mut app, "NavSet_SaveBtn");
    assert!(!state.nav.settings.borrow().dirty);
    assert!(dir.path().join(NAVIGATION_SETTINGS_PATH).is_file());
    let disk = load_navigation_settings(dir.path()).unwrap();
    assert_eq!(disk.agent_types.len(), 2);
    assert_eq!(disk.agent_type(giant_id).unwrap().name, "Giant");

    // Unsaved draft edits are discarded by Revert.
    cmd(&mut state, &mut app, "NavSet_AddBtn");
    assert_eq!(state.nav.settings.borrow().settings.agent_types.len(), 3);
    assert!(state.nav.settings.borrow().dirty);
    cmd(&mut state, &mut app, "NavSet_RevertBtn");
    assert_eq!(state.nav.settings.borrow().settings.agent_types.len(), 2);
    assert!(!state.nav.settings.borrow().dirty);

    // Non-default agent type can be removed and persisted.
    cmd(&mut state, &mut app, &format!("NavSet_Select_{giant_id}"));
    cmd(&mut state, &mut app, "NavSet_RemoveBtn");
    assert_eq!(state.nav.settings.borrow().settings.agent_types.len(), 1);
    cmd(&mut state, &mut app, "NavSet_SaveBtn");
    let disk_after = load_navigation_settings(dir.path()).unwrap();
    assert_eq!(disk_after.agent_types.len(), 1);

    // UI builds cleanly with modal dialog.
    let mut tree = UiTree::new();
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
    crate::modal_windows::attach_active_modal(&mut tree, root, &app, &state, 1024.0, 720.0);
    assert!(node_exists(&tree, "SettingsCat_Navigation"));
    assert!(node_exists(&tree, "NavSet_AddBtn"));
    assert!(node_exists(&tree, "NavSet_SaveBtn"));
}

#[test]
fn surface_and_agent_type_cycle_commits_transaction_and_undoes() {
    let (_dir, mut app, mut state) = fixture("cycle");
    cmd(&mut state, &mut app, "SettingsCat_Navigation");
    cmd(&mut state, &mut app, "NavSet_AddBtn");
    cmd(&mut state, &mut app, FIELD_NAME);
    state.numeric_draft = "Giant".into();
    assert!(crate::nav_actions::finish_field(&mut state, &mut app, true));
    cmd(&mut state, &mut app, "NavSet_SaveBtn");

    let e_surface = app.world.spawn((LocalTransform::IDENTITY, NavMeshSurface3D::default())).id();
    let e_agent = app.world.spawn((LocalTransform::IDENTITY, NavAgent3D::default())).id();
    state.select_entity(Some(e_agent), &app);

    let history_before = app.world.resource::<TransactionLog>().undo_len();
    cmd(&mut state, &mut app, &format!("NavSurfaceAgentTypeBtn@{}", e_surface.to_bits()));
    assert_eq!(app.world.get::<NavMeshSurface3D>(e_surface).unwrap().agent_type_id, 1);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history_before + 1);

    cmd(&mut state, &mut app, &format!("NavAgentTypeBtn@{}", e_agent.to_bits()));
    assert_eq!(app.world.get::<NavAgent3D>(e_agent).unwrap().agent_type_id, 1);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history_before + 2);

    // Undo restores Agent then Surface.
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<NavAgent3D>(e_agent).unwrap().agent_type_id, 0);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<NavMeshSurface3D>(e_surface).unwrap().agent_type_id, 0);

    // Redo reapplies both.
    assert!(state.redo(&mut app).is_some());
    assert_eq!(app.world.get::<NavMeshSurface3D>(e_surface).unwrap().agent_type_id, 1);
    assert!(state.redo(&mut app).is_some());
    assert_eq!(app.world.get::<NavAgent3D>(e_agent).unwrap().agent_type_id, 1);

    // Clicking again wraps around to 0.
    cmd(&mut state, &mut app, &format!("NavSurfaceAgentTypeBtn@{}", e_surface.to_bits()));
    assert_eq!(app.world.get::<NavMeshSurface3D>(e_surface).unwrap().agent_type_id, 0);

    // Unknown type id renders fallback label "Type #99".
    assert_eq!(agent_type_label(&state, 99), "Type #99");
    assert_eq!(agent_type_label(&state, 1), "Giant (#1)");
}

#[test]
fn bake_tab_multi_surface_warning_is_scoped_per_agent_type() {
    let (_dir, mut app, mut state) = fixture("multi_surface");
    let s0 = app.world.spawn((LocalTransform::IDENTITY, NavMeshSurface3D { agent_type_id: 0, ..Default::default() })).id();
    let _s1 = app.world.spawn((LocalTransform::IDENTITY, NavMeshSurface3D { agent_type_id: 1, ..Default::default() })).id();
    state.nav.surface = Some(s0);

    let mut tree = UiTree::new();
    let body = crate::nav_panel::build(&mut tree, &app, &state, 320.0, 600.0);
    let _ = body;
    assert!(!node_exists(&tree, "NavMultiSurfaceWarn"));
    assert!(button_label(&tree, "NavSurfaceAgentTypeBtn").contains("Humanoid (#0)"));

    // Adding a second enabled surface for the SAME agent_type_id triggers the warning.
    let _s0_dup = app.world.spawn((LocalTransform::IDENTITY, NavMeshSurface3D { agent_type_id: 0, ..Default::default() })).id();
    let mut tree2 = UiTree::new();
    let _ = crate::nav_panel::build(&mut tree2, &app, &state, 320.0, 600.0);
    assert!(node_exists(&tree2, "NavMultiSurfaceWarn"));
}
