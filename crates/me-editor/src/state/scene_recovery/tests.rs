use super::*;
use me_asset::AssetMeta;
use me_scene::{SceneName, SceneOp, TransactionBatch};

fn project() -> (me_project::StagingDir, PathBuf) {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    (stage, root)
}

fn editor(root: &Path) -> (EditorState, App) {
    let mut state = EditorState::for_project(root.to_path_buf(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    enable(&mut state);
    (state, app)
}

fn rename(state: &mut EditorState, app: &mut App, name: &str) {
    let entity = state.selected.unwrap();
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: "Rename".into(),
                ops: vec![SceneOp::SetName {
                    entity_bits: entity.to_bits(),
                    name: name.into(),
                }],
            },
        )
        .unwrap();
    assert!(state.scene_dirty);
}

fn has_name(app: &mut App, expected: &str) -> bool {
    app.world
        .query::<&SceneName>()
        .iter(&app.world)
        .any(|name| name.0 == expected)
}

fn snapshot(state: &mut EditorState, app: &mut App) -> PathBuf {
    let now = Instant::now();
    state.set_scene_recovery_interval(Some(Duration::from_secs(2)));
    assert!(!tick(state, app, now, false));
    assert!(state.scene_document.scene_recovery.slot.is_none());
    assert!(!tick(state, app, now + Duration::from_secs(2), false));
    state.scene_document.scene_recovery.slot.as_ref().unwrap().path.clone()
}

#[test]
fn timed_recovery_retains_source_and_recovers_as_dirty_until_save() {
    let (_stage, root) = project();
    let (mut state, mut app) = editor(&root);
    tick(&mut state, &mut app, Instant::now(), false);
    assert!(!root.join("Library/SceneRecovery").exists());
    assert!(state.try_save_current_scene(&mut app));
    let source = state.active_scene_path.clone().unwrap();
    let meta = AssetMeta::sidecar_path(&source);
    let (original, sidecar) = (fs::read(&source).unwrap(), fs::read(&meta).unwrap());
    rename(&mut state, &mut app, "First snapshot");
    let path = snapshot(&mut state, &mut app);
    assert!(path.is_file() && state.scene_dirty);
    let first = fs::read(&path).unwrap();
    rename(&mut state, &mut app, "Latest snapshot");
    let due = state.scene_document.scene_recovery.next.unwrap();
    tick(&mut state, &mut app, due, true);
    assert_eq!(fs::read(&path).unwrap(), first);
    tick(&mut state, &mut app, due, false);
    assert_ne!(fs::read(&path).unwrap(), first);
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&meta).unwrap(), sidecar);
    drop(state);

    let (mut next, mut app) = editor(&root);
    next.open_scene_document(&source, &mut app).unwrap();
    assert!(pending(&next) && crate::modal_windows::blocks_workspace(&next));
    assert!(!next.scene_dirty && !has_name(&mut app, "Latest snapshot"));
    command(RESTORE, &mut next, &mut app, None);
    assert!(!pending(&next) && next.scene_dirty && has_name(&mut app, "Latest snapshot"));
    assert_eq!(next.active_scene_path.as_deref(), Some(source.as_path()));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert!(path.is_file());
    assert!(next.try_save_current_scene(&mut app));
    assert!(!next.scene_dirty && !path.exists() && !path.with_extension("lock").exists());
    assert_ne!(fs::read(source).unwrap(), original);
    assert_eq!(fs::read(meta).unwrap(), sidecar);
}

#[test]
fn independent_sessions_and_projects_claim_only_unlocked_snapshots() {
    let (_stage, root) = project();
    let (_other_stage, other_root) = project();
    let (mut first, mut first_app) = editor(&root);
    rename(&mut first, &mut first_app, "First session");
    let first_path = snapshot(&mut first, &mut first_app);
    let (mut second, mut second_app) = editor(&root);
    assert!(!pending(&second));
    rename(&mut second, &mut second_app, "Second session");
    let second_path = snapshot(&mut second, &mut second_app);
    assert_ne!(first_path, second_path);
    drop(first);
    assert!(find(&other_root).unwrap().is_none());

    let (mut restart, mut app) = editor(&root);
    assert_eq!(
        restart.scene_document.scene_recovery.candidate.as_ref().unwrap().slot.path,
        first_path
    );
    assert!(find(&root).unwrap().is_none());
    command(DISCARD, &mut restart, &mut app, None);
    assert!(!pending(&restart) && !first_path.exists() && second_path.is_file());
    assert!(!restart.scene_dirty && !has_name(&mut app, "First session"));
    drop(second);
    let (mut restart, mut app) = editor(&root);
    command(RESTORE, &mut restart, &mut app, None);
    assert!(
        restart.active_scene_path.is_none()
            && restart.scene_dirty
            && has_name(&mut app, "Second session")
    );
    assert!(restart.try_save_current_scene(&mut app));
    assert!(!second_path.exists());
}

#[test]
fn corrupt_recovery_and_source_conflicts_preserve_the_available_data() {
    let (_stage, root) = project();
    let (mut state, mut app) = editor(&root);
    assert!(state.try_save_current_scene(&mut app));
    let source = state.active_scene_path.clone().unwrap();
    rename(&mut state, &mut app, "Unsaved");
    let path = snapshot(&mut state, &mut app);
    drop(state);
    let external_edit = [fs::read(&source).unwrap(), b"\n// External edit\n".to_vec()].concat();
    fs::write(&source, &external_edit).unwrap();

    let (mut state, mut app) = editor(&root);
    state.open_scene_document(&source, &mut app).unwrap();
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"truncated").unwrap();
    command(RESTORE, &mut state, &mut app, None);
    assert!(
        pending(&state) && !state.scene_dirty && path.is_file() && !has_name(&mut app, "Unsaved")
    );
    assert!(state.scene_document.scene_recovery.error.is_some());
    fs::write(&path, bytes).unwrap();
    command(RESTORE, &mut state, &mut app, None);
    assert!(state.scene_dirty && has_name(&mut app, "Unsaved"));
    assert!(!state.try_save_current_scene(&mut app));
    assert!(state.scene_dirty && path.is_file());
    assert_eq!(fs::read(&source).unwrap(), external_edit);

    let missing = root.join("assets/scenes/Missing.mscene.ron");
    crate::scene_leave::request(
        crate::scene_leave::Action::OpenProjectScene(missing),
        &mut state,
        &mut app,
        None,
    );
    crate::scene_leave::command("SceneLeaveDiscard", &mut state, &mut app, None);
    assert!(state.scene_dirty && path.is_file());
    crate::scene_leave::request(
        crate::scene_leave::Action::New2d,
        &mut state,
        &mut app,
        None,
    );
    crate::scene_leave::command("SceneLeaveCancel", &mut state, &mut app, None);
    assert!(state.scene_dirty && path.is_file());
    crate::scene_leave::request(
        crate::scene_leave::Action::New2d,
        &mut state,
        &mut app,
        None,
    );
    crate::scene_leave::command("SceneLeaveDiscard", &mut state, &mut app, None);
    assert!(!state.scene_dirty && !path.exists());
}

#[test]
fn disabled_recovery_skips_writes_and_play_keeps_the_authored_snapshot() {
    let (_stage, root) = project();
    let (mut state, mut app) = editor(&root);
    rename(&mut state, &mut app, "Edit state");
    state.set_scene_recovery_interval(None);
    tick(
        &mut state,
        &mut app,
        Instant::now() + DEFAULT_INTERVAL,
        false,
    );
    write_before_play(&mut state, &mut app);
    assert!(state.scene_document.scene_recovery.slot.is_none());

    state.set_scene_recovery_interval(Some(DEFAULT_INTERVAL));
    write_before_play(&mut state, &mut app);
    let path = state.scene_document.scene_recovery.slot.as_ref().unwrap().path.clone();
    let authored = fs::read(&path).unwrap();
    state.is_playing = true;
    rename(&mut state, &mut app, "Play state");
    tick(
        &mut state,
        &mut app,
        Instant::now() + DEFAULT_INTERVAL,
        false,
    );
    assert_eq!(fs::read(path).unwrap(), authored);
}

#[test]
fn legacy_import_skips_recovery_until_saved_as_native() {
    let (_stage, root) = project();
    let (mut state, mut app) = editor(&root);
    let legacy = root.join("assets/scenes/Legacy.mscene");
    fs::write(&legacy, r#"{"world":{"entities":[]}}"#).unwrap();
    state.apply_loaded_orca_scene(&mut app, crate::asset_import::LoadedOrcaScene {
        source_path: legacy,
        title: "Legacy".into(),
        count: 0,
        total_tris: 0,
        point_light_count: 0,
        cam_pos: me_base::Vec3::ZERO,
        cam_rot: me_base::Quat::IDENTITY,
        cam_fov: 55.0,
        environment: Default::default(),
        fog_alpha: 1.0,
        environment_hdr: Default::default(),
        hdr_warning: None,
        load_ms: 0.0,
        first_mesh_name: None,
        assets_dir: state.assets_root.clone(),
    });
    assert!(state.status_message.contains("Use Save Scene As"));
    state.scene_dirty = true;
    let now = Instant::now();
    tick(&mut state, &mut app, now, false);
    tick(&mut state, &mut app, now + DEFAULT_INTERVAL, false);
    write_before_play(&mut state, &mut app);
    assert!(!root.join("Library/SceneRecovery").exists());

    state.save_current_scene(&mut app);
    assert_eq!(state.active_modal, ActiveModal::SceneSaveAs);
    crate::scene_document::save_as::command("SceneSaveAsCreate", &mut state, &mut app);
    assert_eq!(state.active_scene_path.as_deref(), Some(root.join("assets/scenes/Legacy.mscene.ron").as_path()));
    assert!(state.scene_document.legacy_scene_source.is_none());
    state.scene_dirty = true;
    assert!(snapshot(&mut state, &mut app).is_file());
}

#[test]
fn native_start_can_offer_recovery_when_the_default_scene_is_missing() {
    let (_stage, root) = project();
    fs::write(root.join(me_project::PROJECT_FILE), r#"(name: "Recovery", engine_version: "2.0.0", startup_scene: "assets/scenes/Missing.mscene.ron")"#).unwrap();
    let mut args = vec!["--project".into(), root.clone().into_os_string()];
    assert!(crate::project_startup::Startup::parse(&args).is_err());
    let (mut state, mut app) = editor(&root);
    rename(&mut state, &mut app, "Recovered without startup");
    snapshot(&mut state, &mut app);
    drop(state);

    let startup = crate::project_startup::Startup::parse(&args).unwrap();
    assert!(startup.project.is_some() && startup.scene.is_none());
    drop(startup);
    args.push("--nographics".into());
    assert!(crate::project_startup::Startup::parse(&args).is_err());
    let (mut restart, mut app) = editor(&root);
    assert!(pending(&restart));
    command(RESTORE, &mut restart, &mut app, None);
    assert!(restart.scene_dirty && has_name(&mut app, "Recovered without startup"));
}
