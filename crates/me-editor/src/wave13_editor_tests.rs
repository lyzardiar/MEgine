//! Integration tests for Wave 13:
//! - Editor Extension API v2 (panels, inspectors, post-process hooks, ScopedProjectHost)
//! - Git Version Control integration (porcelain-z parsing, stage/unstage/diff/commit, UI)
//! - Multiplayer authoring UI (`NetworkObject3D`, `NetworkTransform3D`, Undo/Redo, DLC root)

use crate::control_actions::handle_unity_command;
use crate::extensions::v2_host::{
    ExtUiWidget, ScopedProjectHost, build_extension_inspectors, build_extension_panel,
    handle_v2_command, notify_asset_postprocess, parse_widgets,
};
use crate::git_vcs::{GitFileStatus, GitVcsManager, parse_porcelain_z};
use crate::git_vcs_ui;
use crate::inspector_wave13::{ADD_NET_OBJECT, ADD_NET_TRANSFORM, CREATE_NET_OBJECT};
use crate::state::EditorState;
use me_app::App;
use me_script::editor_extension::EditorExtensionHost;
use me_scene::{
    DlcMountRegistry, NetworkAuthority, NetworkObject3D, NetworkTransform3D, TransactionLog,
};
use me_ui::UiTree;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn has_node(tree: &UiTree, name: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == name)
}

fn find_plugin_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/scene-inspector-v2")
        .canonicalize()
        .expect("plugins/scene-inspector-v2 must exist")
}

fn setup_editor() -> (me_project::StagingDir, EditorState, App) {
    let root = me_project::StagingDir::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let project = root.path().join("Game");
    let assets = project.join("assets");
    let settings = project.join("ProjectSettings");
    fs::create_dir_all(&assets).unwrap();
    fs::create_dir_all(&settings).unwrap();
    fs::write(assets.join("note.txt"), "hello asset").unwrap();
    fs::write(settings.join("project.ron"), "(name: \"Wave13Test\")").unwrap();
    let state = EditorState::for_project(project, assets);
    let app = crate::build_editor_app(true);
    (root, state, app)
}

fn copy_dir_flat(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_file() {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn scoped_project_host_enforces_sandbox_rules() {
    let (root, state, _app) = setup_editor();
    let outside = root.path().join("secret.txt");
    fs::write(&outside, "top-secret").unwrap();

    let mut host = ScopedProjectHost::new(state.project_root.clone(), true, true);
    assert_eq!(host.read_project_file("assets/note.txt").unwrap(), "hello asset");
    assert!(host.read_project_file("ProjectSettings/project.ron").unwrap().contains("Wave13Test"));

    // Reject traversal, absolute paths, and out-of-scope folders.
    assert!(host.read_project_file("../secret.txt").is_err());
    assert!(host.read_project_file("assets/../secret.txt").is_err());
    assert!(host.read_project_file("/etc/passwd").is_err());
    assert!(host.read_project_file("C:/Windows/win.ini").is_err());
    assert!(host.read_project_file("Temp/cache.bin").is_err());

    // Reject .meta sidecar writes and executable/script extensions.
    assert!(host.write_project_file("assets/note.txt.meta", "bad").is_err());
    assert!(host.write_project_file("assets/evil.exe", "bad").is_err());
    assert!(host.write_project_file("assets/run.bat", "bad").is_err());
    assert!(host.write_project_file("assets/hook.js", "bad").is_err());
    assert!(host.write_project_file("assets/dropper.vbs", "bad").is_err());
    assert!(host.write_project_file("ProjectSettings/project.ron", "bad").is_err());
    assert!(host.write_project_file("../escape.txt", "bad").is_err());

    // Allow safe atomic write under assets/.
    host.write_project_file("assets/sub/generated.txt", "ok-data").unwrap();
    assert_eq!(fs::read_to_string(state.project_root.join("assets/sub/generated.txt")).unwrap(), "ok-data");

    // Verify denied capabilities fail.
    let mut ro = ScopedProjectHost::new(state.project_root.clone(), false, false);
    assert!(ro.read_project_file("assets/note.txt").is_err());
    assert!(ro.write_project_file("assets/new.txt", "x").is_err());
}

#[test]
fn extension_api_v2_panel_inspector_and_postprocess_work() {
    let (root, mut state, mut app) = setup_editor();
    let plugin_copy = root.path().join("plugin-src");
    copy_dir_flat(&find_plugin_dir(), &plugin_copy);

    crate::extensions::use_directory(&mut state, root.path().join("UserExt"));
    crate::extensions::open(&mut state, &mut app);
    crate::extensions::test_install_and_enable(&mut state, &plugin_copy).unwrap();
    state.active_modal = crate::state::ActiveModal::None;

    state.select_by_name(&mut app, "HeroSphere");
    let entity = state.selected.expect("HeroSphere should exist");

    // Open custom dock panel.
    assert!(handle_v2_command(
        "ExtOpenPanel::me.sample.scene-inspector-v2::overview",
        &mut state,
        &app
    ));
    assert!(state.dock.is_tab_active("ext:me.sample.scene-inspector-v2:overview"));

    let mut tree = UiTree::new();
    build_extension_panel(
        &mut tree,
        &app,
        &state,
        "ext:me.sample.scene-inspector-v2:overview",
        360.0,
        240.0,
    );
    assert!(has_node(&tree, "ExtPanelTitle_me.sample.scene-inspector-v2_overview"));
    assert!(has_node(&tree, "ExtV2Btn::me.sample.scene-inspector-v2::overview::log_selection"));
    assert!(has_node(&tree, "ExtV2Btn::me.sample.scene-inspector-v2::overview::check_settings"));

    // Run button actions (selection + scoped ProjectSettings read).
    let before = state.console_checkpoint();
    assert!(handle_v2_command(
        "ExtV2Btn::me.sample.scene-inspector-v2::overview::log_selection",
        &mut state,
        &app
    ));
    assert_eq!(state.console_checkpoint(), before + 1);
    assert!(state.console_logs.back().unwrap().message.contains("HeroSphere"));

    assert!(handle_v2_command(
        "ExtV2Btn::me.sample.scene-inspector-v2::overview::check_settings",
        &mut state,
        &app
    ));
    assert!(state.console_logs.back().unwrap().message.contains("ProjectSettings/project.ron"));

    // Custom Inspector drawer builds for selected entity and folds cleanly.
    let mut insp_tree = UiTree::new();
    let root_node = insp_tree.spawn("Root", me_ui::WidgetKind::Panel, Default::default());
    build_extension_inspectors(&mut insp_tree, &app, &state, root_node, entity);
    let fold_id = "Fold_ExtInsp_me.sample.scene-inspector-v2_summary";
    assert!(has_node(&insp_tree, fold_id));
    assert!(has_node(&insp_tree, "ExtInspBody_me.sample.scene-inspector-v2_summary"));
    assert!(handle_v2_command(fold_id, &mut state, &app));
    let mut folded_tree = UiTree::new();
    let folded_root = folded_tree.spawn("Root", me_ui::WidgetKind::Panel, Default::default());
    build_extension_inspectors(&mut folded_tree, &app, &state, folded_root, entity);
    assert!(has_node(&folded_tree, fold_id));
    assert!(!has_node(&folded_tree, "ExtInspBody_me.sample.scene-inspector-v2_summary"));
    assert!(handle_v2_command(fold_id, &mut state, &app));

    // Modal height scales dynamically for 6 permissions while v1 (2 perms, 0 panels) stays 314px.
    let v1_dir = root.path().join("v1-two-perms");
    fs::create_dir_all(&v1_dir).unwrap();
    fs::write(
        v1_dir.join("extension.json"),
        serde_json::json!({
            "id": "me.test.v1", "name": "V1", "command": "Run", "version": "1.0.0",
            "api": 1, "permissions": ["selection.read", "console.write"]
        }).to_string(),
    ).unwrap();
    fs::write(v1_dir.join("main.js"), "function run() { return 'ok'; }").unwrap();

    let v2_six_dir = root.path().join("v2-six-perms");
    fs::create_dir_all(&v2_six_dir).unwrap();
    fs::write(
        v2_six_dir.join("extension.json"),
        serde_json::json!({
            "id": "me.test.v2six", "name": "V2 Six", "command": "Run", "version": "1.0.0",
            "api": 2,
            "permissions": [
                "selection.read", "console.write", "project.read",
                "project.write", "panel.render", "inspector.draw"
            ],
            "panels": [{"id": "p1", "title": "One"}, {"id": "p2", "title": "Two"}]
        }).to_string(),
    ).unwrap();
    fs::write(v2_six_dir.join("main.js"), "function run() { return 'ok'; }").unwrap();

    crate::extensions::test_install_and_enable(&mut state, &v1_dir).unwrap();
    assert_eq!(crate::extensions::height(&state), 314.0);
    crate::extensions::test_install_and_enable(&mut state, &v2_six_dir).unwrap();
    assert!(crate::extensions::height(&state) > 314.0, "6-perm v2 modal must expand past 314px");

    // Asset import post-process hook fires onAssetImported.
    let before_hook = state.console_checkpoint();
    notify_asset_postprocess(&mut state, &["assets/hero.glb".into()]);
    assert_eq!(state.console_checkpoint(), before_hook + 1);
    assert!(state.console_logs.back().unwrap().message.contains("Post-processed 1 asset(s)"));

    // Declarative widget parser rejects malformed shapes and clamps tones.
    let parsed = parse_widgets(r#"[{"type":"badge","text":"Hi","tone":"weird"},{"type":"separator"},{"type":"button","id":"bad id!","label":"Skip"}]"#).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0], ExtUiWidget::Badge { text: "Hi".into(), tone: "info".into() });
}

#[test]
fn git_porcelain_z_parser_handles_branch_renames_and_conflicts() {
    let raw = b"## main...origin/main [ahead 2, behind 1]\0M  assets/a.txt\0R  assets/new.txt\0assets/old.txt\0?? assets/untracked.txt\0UU assets/conflict.txt\0";
    let snap = parse_porcelain_z(raw);
    assert!(snap.is_repo);
    assert_eq!(snap.branch, "main");
    assert_eq!(snap.ahead, 2);
    assert_eq!(snap.behind, 1);
    assert_eq!(snap.entries.len(), 4);
    assert_eq!(snap.by_rel_path.get("assets/a.txt"), Some(&GitFileStatus::Modified));
    assert_eq!(snap.by_rel_path.get("assets/new.txt"), Some(&GitFileStatus::Renamed));
    assert!(!snap.by_rel_path.contains_key("assets/old.txt"));
    assert_eq!(snap.by_rel_path.get("assets/untracked.txt"), Some(&GitFileStatus::Untracked));
    assert_eq!(snap.by_rel_path.get("assets/conflict.txt"), Some(&GitFileStatus::Conflicted));
}

fn run_git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.arg("-C").arg(dir).args(args).output().expect("git must be installed");
    assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
}

#[test]
fn git_vcs_lifecycle_stage_unstage_commit_diff_and_ui() {
    let (_root, mut state, _app) = setup_editor();
    let repo = state.project_root.clone();
    run_git(&repo, &["init", "-b", "main"]);
    run_git(&repo, &["config", "user.name", "MEgine Test"]);
    run_git(&repo, &["config", "user.email", "test@megine.local"]);

    let mut vcs = GitVcsManager::default();
    vcs.refresh_sync(&repo);
    assert!(vcs.snapshot.is_repo);
    assert_eq!(vcs.status_for_rel("assets/note.txt"), Some(GitFileStatus::Untracked));
    assert_eq!(vcs.status_for_rel("assets\\note.txt"), Some(GitFileStatus::Untracked));

    // Stage -> Added -> Unstage on unborn HEAD -> Untracked -> Stage -> Commit.
    vcs.stage_file(&repo, "assets/note.txt").unwrap();
    assert_eq!(vcs.status_for_rel("assets/note.txt"), Some(GitFileStatus::Added));
    assert!(vcs.snapshot.entries.iter().any(|e| e.path == "assets/note.txt" && e.is_staged()));

    vcs.unstage_file(&repo, "assets/note.txt").unwrap();
    assert_eq!(vcs.status_for_rel("assets/note.txt"), Some(GitFileStatus::Untracked));

    vcs.stage_file(&repo, "assets/note.txt").unwrap();
    vcs.commit(&repo, "Initial asset commit").unwrap();
    assert_eq!(vcs.status_for_rel("assets/note.txt"), None);
    assert_eq!(vcs.status_for_rel("ProjectSettings/project.ron"), Some(GitFileStatus::Untracked));
    vcs.stage_all(&repo).unwrap();
    vcs.commit(&repo, "Commit remaining project settings").unwrap();
    assert!(vcs.snapshot.entries.is_empty());

    // Modify -> Modified -> Diff summary -> UI build.
    fs::write(repo.join("assets/note.txt"), "hello asset\nsecond line\n").unwrap();
    vcs.refresh_sync(&repo);
    assert_eq!(vcs.status_for_rel("assets/note.txt"), Some(GitFileStatus::Modified));
    let diff = vcs.diff_summary(&repo, "assets/note.txt", false).unwrap();
    assert!(diff.contains("=== Unstaged ===") && diff.contains("+second line"));

    // MM file (both staged and unstaged changes): distinct diff outputs and UI IDs.
    fs::write(repo.join("assets/note.txt"), "hello asset\nstaged line\n").unwrap();
    vcs.stage_file(&repo, "assets/note.txt").unwrap();
    fs::write(repo.join("assets/note.txt"), "hello asset\nstaged line\nunstaged line\n").unwrap();
    vcs.refresh_sync(&repo);
    let staged_diff = vcs.diff_summary(&repo, "assets/note.txt", true).unwrap();
    assert!(staged_diff.contains("=== Staged ===") && staged_diff.contains("+staged line"));
    let unstaged_diff = vcs.diff_summary(&repo, "assets/note.txt", false).unwrap();
    assert!(unstaged_diff.contains("=== Unstaged ===") && unstaged_diff.contains("+unstaged line"));

    state.git_vcs = vcs;
    let mut tree = UiTree::new();
    git_vcs_ui::build(&mut tree, &state, 420.0, 320.0);
    assert!(has_node(&tree, "GitVcsBranch"));
    assert!(has_node(&tree, "GitVcsScroll"));
    assert!(has_node(&tree, "GitVcsDiffStaged::assets/note.txt"));
    assert!(has_node(&tree, "GitVcsDiffUnstaged::assets/note.txt"));
    assert!(has_node(&tree, "GitVcsDiffBox"));
    assert!(has_node(&tree, git_vcs_ui::COMMIT_INPUT_ID));
    assert!(has_node(&tree, "GitVcsCommit"));
}

#[test]
fn git_vcs_subdirectory_repo_scopes_prefix_and_stage_all() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let repo_root = stage.path().join("monorepo");
    let sub_proj = repo_root.join("games/subproj");
    let sibling = repo_root.join("other");
    fs::create_dir_all(sub_proj.join("assets")).unwrap();
    fs::create_dir_all(&sibling).unwrap();
    run_git(&repo_root, &["init", "-b", "main"]);
    run_git(&repo_root, &["config", "user.name", "MEgine Test"]);
    run_git(&repo_root, &["config", "user.email", "test@megine.local"]);

    fs::write(sibling.join("outside.txt"), "do not stage").unwrap();
    fs::write(sub_proj.join("assets/hero.txt"), "inside subproj").unwrap();

    let mut vcs = GitVcsManager::default();
    vcs.refresh_sync(&sub_proj);
    assert!(vcs.snapshot.is_repo);
    assert_eq!(vcs.snapshot.repo_prefix, "games/subproj/");
    assert_eq!(vcs.status_for_rel("assets/hero.txt"), Some(GitFileStatus::Untracked));
    assert!(vcs.snapshot.entries.iter().all(|e| !e.path.contains("outside.txt")));

    vcs.stage_all(&sub_proj).unwrap();
    assert_eq!(vcs.status_for_rel("assets/hero.txt"), Some(GitFileStatus::Added));
    let mut full_vcs = GitVcsManager::default();
    full_vcs.refresh_sync(&repo_root);
    assert_eq!(full_vcs.status_for_rel("other/outside.txt"), Some(GitFileStatus::Untracked));
}

#[test]
fn networking_authoring_inspector_and_undo_redo() {
    let (_root, mut state, mut app) = setup_editor();

    // Ensure DlcMountRegistry gets project root on scene sync.
    if app.world.get_resource::<DlcMountRegistry>().is_none() {
        app.world.insert_resource(DlcMountRegistry::default());
    }
    state.sync_opened_scene_document(&state.project_root.join("assets/main.mscene.ron"), &mut app, None);
    assert_eq!(
        app.world.resource::<DlcMountRegistry>().project_root(),
        Some(state.project_root.as_path())
    );

    // Create Networked Object via menu command.
    assert!(handle_unity_command(CREATE_NET_OBJECT, &mut state, &mut app, None));
    let entity = state.selected.expect("networked object selected");
    assert!(app.world.get::<NetworkObject3D>(entity).is_some());
    assert!(app.world.get::<NetworkTransform3D>(entity).is_some());
    assert!(app.world.get::<me_render::MeshRenderer>(entity).is_some());

    // Build Inspector sections and verify controls (with Slider_ prefix) appear.
    let mut tree = UiTree::new();
    let root = tree.spawn("Root", me_ui::WidgetKind::Panel, Default::default());
    crate::inspector_wave13::build(&mut tree, &app, &state, root, entity);
    assert!(has_node(&tree, "Fold_NetworkObject3D"));
    assert!(has_node(&tree, "Fold_NetworkTransform3D"));
    assert!(has_node(&tree, "W13NetObjAuthServer"));
    assert!(has_node(&tree, "W13NetObjAuthOwner"));
    assert!(has_node(&tree, "Slider_W13NetObjSyncInterval"));
    assert!(has_node(&tree, "Slider_W13NetTfInterpDelay"));
    assert!(has_node(&tree, "Slider_W13NetTfReconThresh"));

    // Component fold headers toggle cleanly via inspector_wave13::command.
    assert!(crate::inspector_wave13::command("Fold_NetworkObject3D", &mut state, &mut app));
    assert!(state.canvas_fields_folded.contains("Fold_NetworkObject3D"));
    assert!(crate::inspector_wave13::command("Fold_NetworkObject3D", &mut state, &mut app));
    assert!(!state.canvas_fields_folded.contains("Fold_NetworkObject3D"));
    assert!(crate::inspector_wave13::command("Fold_NetworkTransform3D", &mut state, &mut app));
    assert!(state.canvas_fields_folded.contains("Fold_NetworkTransform3D"));
    assert!(crate::inspector_wave13::command("Fold_NetworkTransform3D", &mut state, &mut app));
    assert!(!state.canvas_fields_folded.contains("Fold_NetworkTransform3D"));

    // Edit fields via Inspector actions + sliders.
    assert!(handle_unity_command("W13NetObjAuthOwner", &mut state, &mut app, None));
    assert_eq!(app.world.get::<NetworkObject3D>(entity).unwrap().authority, NetworkAuthority::Owner);

    assert!(handle_unity_command("W13NetObjPeerInc", &mut state, &mut app, None));
    assert_eq!(app.world.get::<NetworkObject3D>(entity).unwrap().owner_peer, 1);

    assert!(crate::inspector_wave13::slider("Slider_W13NetObjSyncInterval", 0.5, &mut state, &mut app));
    let interval = app.world.get::<NetworkObject3D>(entity).unwrap().sync_interval_secs;
    assert!((interval - 0.505).abs() < 0.01);

    assert!(handle_unity_command("W13NetTfSyncScale", &mut state, &mut app, None));
    assert!(app.world.get::<NetworkTransform3D>(entity).unwrap().sync_scale);

    assert!(crate::inspector_wave13::slider("Slider_W13NetTfInterpDelay", 0.6, &mut state, &mut app));
    let delay = app.world.get::<NetworkTransform3D>(entity).unwrap().interpolation_delay_secs;
    assert!((delay - 0.3).abs() < 0.01);

    // Undo and redo revert/reapply cleanly.
    let mut log = app.world.remove_resource::<TransactionLog>().unwrap();
    log.undo(&mut app.world).unwrap(); // InterpDelay
    assert!((app.world.get::<NetworkTransform3D>(entity).unwrap().interpolation_delay_secs - 0.10).abs() < 0.01);
    log.undo(&mut app.world).unwrap(); // SyncScale
    assert!(!app.world.get::<NetworkTransform3D>(entity).unwrap().sync_scale);
    log.redo(&mut app.world).unwrap(); // SyncScale
    assert!(app.world.get::<NetworkTransform3D>(entity).unwrap().sync_scale);
    app.world.insert_resource(log);

    // Component -> Networking add/remove smoke test on a plain entity.
    state.select_by_name(&mut app, "AccentCube");
    let cube = state.selected.unwrap();
    assert!(handle_unity_command(ADD_NET_OBJECT, &mut state, &mut app, None));
    assert!(handle_unity_command(ADD_NET_TRANSFORM, &mut state, &mut app, None));
    assert!(app.world.get::<NetworkObject3D>(cube).is_some());
    assert!(app.world.get::<NetworkTransform3D>(cube).is_some());
    assert!(handle_unity_command("Remove_NetworkObject3D", &mut state, &mut app, None));
    assert!(app.world.get::<NetworkObject3D>(cube).is_none());
}
