use super::*;
use crate::launch_runner::WAIT;
use me_project::{ENGINE_FILE, EngineManifest, PROJECT_FILE, ProjectManifest, ProjectTemplate, SCHEMA_VERSION, atomic_ron, unique_id};
use std::{env, fs, process::Command, time::{Duration, Instant}};

const VERSION: &str = "1.2.3";
const BUILD: &str = "retry-fixture";
const DEFAULT: &str = "Main.mscene.ron";
const ALTERNATE: &str = "备用 中文场景.mscene.ron";

struct Fixture { root: PathBuf, child: PathBuf, store: Store }

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-1bb02368").join(format!("retry-{}", unique_id().unwrap()));
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let fixture = Self { child: root.join(format!("child{}", env::consts::EXE_SUFFIX)), store: Store::new(root.join("hub")), root };
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/state/retry_child.rs");
        let output = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into())).arg(source).arg("-o").arg(&fixture.child)
            .env("RETRY_FIXTURE_VERSION", VERSION).env("RETRY_FIXTURE_BUILD", BUILD).env("RETRY_FIXTURE_SCHEMA", SCHEMA_VERSION.to_string()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        fixture
    }

    fn project(&self, name: &str, scene: &str) -> Project {
        let root = self.root.join(name);
        fs::create_dir(&root).unwrap();
        let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name: name.into(), engine_version: VERSION.into(), engine_build: Some(BUILD.into()),
            template: Some(ProjectTemplate::Canvas2D), startup_scene: DEFAULT.into(), script_entry: String::new(), scenes: None };
        atomic_ron(&root.join(PROJECT_FILE), &manifest, false).unwrap();
        fs::write(root.join(DEFAULT), scene).unwrap();
        let project = Project::open(&root).unwrap();
        self.store.update(|catalog| Ok(catalog.register(&project))).unwrap();
        project
    }

    fn engine(&self, name: &str, roles: &[Role], registered: bool) -> PathBuf {
        let root = self.root.join(name);
        fs::create_dir_all(&root).unwrap();
        let executable = |role: Role| PathBuf::from(format!("{}{}", role.flag(), env::consts::EXE_SUFFIX));
        let manifest = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: VERSION.into(), build_id: BUILD.into(),
            host_os: env::consts::OS.into(), host_arch: env::consts::ARCH.into(), editor: executable(Role::Editor), cli: executable(Role::Cli),
            player: roles.contains(&Role::Player).then(|| executable(Role::Player)) };
        for &role in roles {
            let path = root.join(executable(role));
            if !path.exists() { fs::copy(&self.child, path).unwrap(); }
        }
        atomic_ron(&root.join(ENGINE_FILE), &manifest, true).unwrap();
        if registered { self.store.update(|catalog| { catalog.engines.push(root.clone()); Ok(()) }).unwrap(); }
        root
    }

    fn state(&self, project: &Project) -> State {
        let mut state = State::new(self.store.clone(), true);
        wait(&mut state, |state| !state.snapshot.recent.is_empty());
        state.select(project.root.clone());
        state
    }

    fn opened(&self, project: &Project) -> Option<u64> {
        let catalog = self.store.load().unwrap();
        catalog.entries[catalog.lookup(&project.root).unwrap()].last_opened_at
    }

    fn launch_dirs(&self) -> Vec<PathBuf> {
        fs::read_dir(self.store.dir.join("launches")).unwrap().map(|item| item.unwrap().path()).filter(|path| path.is_dir()).collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // A superseded refresh can still have a fixture executable open on Windows.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match fs::remove_dir_all(&self.root) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(error) if Instant::now() >= deadline => {
                    if !thread::panicking() { panic!("{}: {error}", self.root.display()); }
                    return;
                }
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
    }
}

fn wait(state: &mut State, condition: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        state.poll();
        if condition(state) { return; }
        assert!(Instant::now() < deadline, "notice: {}; diagnostics: {:?}", state.notice, state.diagnostics);
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_failure(state: &mut State, project: &Project, code: &str) {
    wait(state, |state| state.diagnostics.get(&project.root).is_some_and(|failure| failure.error.code == code));
}

fn wait_for_ready(state: &mut State, project: &Project, role: Role) {
    let notice = format!("Ready · {}", role.flag());
    wait(state, |state| state.notice.starts_with(&notice) && state.snapshot.recent.iter()
        .any(|row| row.entry.root == project.root && row.entry.last_opened_at.is_some_and(|opened| opened > 1)));
}

#[test]
fn retry_offscreen_player_accepts_legacy_scene_override() {
    let project = Project::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pbr-showcase")).unwrap();
    let root = &project.root;
    let store = Store::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("legacy-retry-{}", unique_id().unwrap())));
    let mut state = State::new(store, true);
    let alternate = Path::new("scenes/Calibration.mscene");
    state.set_override(root, alternate).unwrap();
    assert_eq!(state.scene_overrides.remove(root).as_deref(), Some(alternate));
    state.requests.insert(root.clone(), Request { root: root.clone(), role: Role::Editor, engine: None, scene: None, headless: true });
    state.diagnostics.insert(root.clone(), ProjectError::at("StartupSceneMissing", root, "fixture failure").into());
    assert_eq!(state.set_override(root, alternate).unwrap_err().code, "RendererRequired");
    assert!(state.requests[root].scene.is_none() && !state.scene_overrides.contains_key(root));
    state.requests.get_mut(root).unwrap().role = Role::Player;
    state.set_override(root, alternate).unwrap();
    assert_eq!(state.requests[root].scene.as_deref(), Some(alternate));
    assert_eq!(state.scene_overrides[root], alternate);
}

#[test]
fn retry_cli_only_rebind_selects_the_persisted_engine() {
    let fixture = Fixture::new();
    let project = fixture.project("Create & Open", "ready");
    let cli = fixture.engine("CLI Only", &[Role::Cli], true);
    fixture.engine("Other Engine", &[Role::Editor], true);
    let chosen = fixture.engine("Chosen Engine", &[Role::Editor], true);
    let mut state = fixture.state(&project);
    state.tx.send(Update::Created(Ok(project.clone()), Some(cli.clone()))).unwrap();
    wait_for_failure(&mut state, &project, "EngineUnavailable");
    assert_eq!(state.requests[&project.root].engine.as_ref(), Some(&cli));
    assert_eq!(fixture.opened(&project), None);
    let index = state.snapshot.project_engines(&project).iter().position(|install| install.root == chosen).unwrap();
    state.choose_project_engine(index);
    assert_eq!(state.requests[&project.root].engine, None);
    assert_eq!(state.retry_hint(&project.root).as_deref(), Some("EngineUpdated · Ready to Retry"));
    assert_eq!(fixture.opened(&project), None);
    state.retry();
    state.retry();
    wait_for_ready(&mut state, &project, Role::Editor);
    assert!(fixture.opened(&project).is_some());
    assert!(!state.diagnostics.contains_key(&project.root));
    let dirs = fixture.launch_dirs();
    assert_eq!(dirs.len(), 1);
    assert_eq!(fs::read_to_string(dirs[0].join("stdout.log")).unwrap().trim(), "Chosen Engine");
}

#[test]
fn retry_reverify_accepts_only_current_snapshots_for_the_failed_role() {
    let fixture = Fixture::new();
    let project = fixture.project("Player Project", "ready");
    let other = fixture.project("Other Project", "ready");
    let cli = fixture.engine("CLI Only", &[Role::Cli], false);
    let editor = fixture.engine("Editor Only", &[Role::Editor, Role::Cli], false);
    let mut state = fixture.state(&project);
    state.start(Request { root: project.root.clone(), role: Role::Player, engine: Some(cli.clone()), scene: None, headless: true });
    wait_for_failure(&mut state, &project, "EngineUnavailable");
    state.tx.send(Update::Engine(add_engine(&fixture.store, &editor))).unwrap();
    wait(&mut state, |state| state.snapshot.engines(Role::Editor).iter().any(|engine| engine.root == editor));
    assert_eq!(state.requests[&project.root].engine.as_ref(), Some(&cli));
    assert_eq!(state.retry_hint(&project.root), None);

    let old_snapshot = Snapshot::load(&fixture.store).unwrap();
    fixture.engine("Editor Only", &[Role::Editor, Role::Player, Role::Cli], false);
    let current = Snapshot::load(&fixture.store).unwrap();
    // Hold the re-verify result so both delivery order and retry reentry are deterministic.
    state.verifying_engines = true;
    state.generation += 2;
    state.tx.send(Update::Refresh(state.generation - 1, Box::new(Ok(old_snapshot)))).unwrap();
    state.poll();
    assert_eq!(state.requests[&project.root].engine.as_ref(), Some(&cli));
    state.retry();
    state.retry();
    assert!(!state.active.contains(&project.root));
    state.select(other.root.clone());
    fs::write(other.root.join(ALTERNATE), "failed").unwrap();
    state.set_override(&other.root, Path::new(ALTERNATE)).unwrap();
    assert_eq!(fixture.opened(&project), None);
    state.tx.send(Update::Refresh(state.generation, Box::new(Ok(current)))).unwrap();
    wait_for_ready(&mut state, &project, Role::Player);
    assert_eq!(state.override_path(), Some(Path::new(ALTERNATE)));
    assert!(fixture.opened(&project).is_some());
    assert_eq!(fixture.opened(&other), None);
    assert_eq!(fixture.launch_dirs().len(), 1);
}

#[test]
fn retry_late_engine_failure_uses_accepted_verification() {
    let fixture = Fixture::new();
    let project = fixture.project("Late Failure", "ready");
    let cli = fixture.engine("CLI Only", &[Role::Cli], false);
    let replacement = fixture.engine("Replacement", &[Role::Editor, Role::Player, Role::Cli], false);
    let mut state = fixture.state(&project);
    state.requests.insert(project.root.clone(), Request { root: project.root.clone(), role: Role::Player, engine: Some(cli), scene: None, headless: true });
    state.active.insert(project.root.clone());
    let original = state.verified_generation;
    state.tx.send(Update::Engine(add_engine(&fixture.store, &replacement))).unwrap();
    wait(&mut state, |state| state.verified_generation > original);
    let error = ProjectError::new("EngineIdentityMismatch", "old verification").into();
    state.tx.send(Update::Attempt(project.root.clone(), original, Box::new(Err(error)))).unwrap();
    state.poll();
    assert_eq!(state.requests[&project.root].engine, None);
    assert_eq!(state.retry_hint(&project.root).as_deref(), Some("Matching engine verified · Click Retry Launch"));
    assert_eq!(fixture.opened(&project), None);
}

#[test]
fn retry_uses_one_scene_override_and_only_matching_ready_updates_recency() {
    let fixture = Fixture::new();
    let mut project = fixture.project("Broken Default", "failed");
    let other = fixture.project("Other Project", "ready");
    let engine = fixture.engine("Player", &[Role::Player], true);
    let mut state = fixture.state(&project);
    state.start(Request { root: project.root.clone(), role: Role::Player, engine: Some(engine.clone()), scene: None, headless: true });
    wait_for_failure(&mut state, &project, "SceneLoadFailed");
    state.refresh();
    wait(&mut state, |state| !state.verifying_engines);
    assert_eq!(state.requests[&project.root].engine.as_ref(), Some(&engine));
    let manifest_path = project.root.join(PROJECT_FILE);
    let manifest = fs::read(&manifest_path).unwrap();
    for (index, behavior) in ["schema", "pid", "role", "version", "build", "project", "scene"].into_iter().enumerate() {
        fs::write(project.root.join(ALTERNATE), behavior).unwrap();
        state.open_prompt(Prompt::Scene);
        if let Some(Modal::Path { value, .. }) = &mut state.modal { *value = project.root.join(ALTERNATE).display().to_string(); }
        state.select(other.root.clone());
        state.submit_prompt(false);
        assert_eq!(state.override_path(), None);
        state.select(project.root.clone());
        assert_eq!(state.requests[&project.root].scene.as_deref(), Some(Path::new(ALTERNATE)));
        assert_eq!(state.retry_hint(&project.root), Some(format!("Scene override set to {ALTERNATE} · Click Retry Launch")));
        state.retry();
        assert_eq!(state.override_path(), None);
        assert_eq!(state.requests[&project.root].role, Role::Player);
        assert_eq!(state.requests[&project.root].scene, None);
        wait_for_failure(&mut state, &project, "InvalidLaunchReceipt");
        assert_eq!(fixture.opened(&project), None);
        assert_eq!(fs::read(&manifest_path).unwrap(), manifest);
        assert_eq!(fixture.launch_dirs().len(), index + 2);
    }
    project.manifest.startup_scene = "New Default.mscene.ron".into();
    fs::write(project.root.join(&project.manifest.startup_scene), "ready").unwrap();
    atomic_ron(&manifest_path, &project.manifest, true).unwrap();
    let manifest = fs::read(&manifest_path).unwrap();
    state.retry();
    wait_for_ready(&mut state, &project, Role::Player);
    assert!(fixture.opened(&project).is_some());
    fixture.store.update(|catalog| { let index = catalog.lookup(&project.root).unwrap(); catalog.entries[index].last_opened_at = Some(1); Ok(()) }).unwrap();
    state.refresh();
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.root == project.root && row.entry.last_opened_at == Some(1)));
    state.set_override(&project.root, Path::new(ALTERNATE)).unwrap();
    state.launch(Role::Player);
    wait_for_failure(&mut state, &project, "InvalidLaunchReceipt");
    assert_eq!(fixture.opened(&project), Some(1));
    state.retry();
    wait_for_ready(&mut state, &project, Role::Player);
    assert!(fixture.opened(&project).unwrap() > 1);
    assert_eq!(fixture.opened(&other), None);
    assert_eq!(fs::read(&manifest_path).unwrap(), manifest);
}

#[test]
fn retry_timeout_keeps_attempt_locked_and_leaves_new_override_for_next_launch() {
    let fixture = Fixture::new();
    let project = fixture.project("Timeout", "timeout");
    fixture.engine("Editor", &[Role::Editor], true);
    let mut state = fixture.state(&project);
    let request = Request { root: project.root.clone(), role: Role::Editor, engine: None, scene: None, headless: true };
    let attempt = Attempt::start(fixture.store.clone(), request.clone(), Duration::ZERO).unwrap();
    state.requests.insert(project.root.clone(), request.clone());
    state.attempts.insert(project.root.clone(), (attempt, 0));
    state.active.insert(project.root.clone());
    wait_for_failure(&mut state, &project, "StartupTimeout");
    fs::write(project.root.join(ALTERNATE), "ready").unwrap();
    state.set_override(&project.root, Path::new(ALTERNATE)).unwrap();
    state.retry();
    state.launch(Role::Editor);
    assert_eq!(state.override_path(), Some(Path::new(ALTERNATE)));
    assert_eq!(Attempt::start(fixture.store.clone(), request, WAIT).err().unwrap().error.code, "LaunchInProgress");
    assert_eq!(fixture.opened(&project), None);
    state.cancel();
    assert!(!state.active.contains(&project.root));
    assert_eq!(fixture.opened(&project), None);
    state.launch(Role::Editor);
    wait_for_ready(&mut state, &project, Role::Editor);
    assert_eq!(state.override_path(), None);
    assert!(fixture.opened(&project).is_some());
    assert_eq!(fixture.launch_dirs().len(), 2);
}

#[test]
fn activity_lock_overlaps_matching_ready_and_survives_through_child_exit() {
    use crate::launch_runner::Poll;
    use me_project::active_lock::{ActiveRole, ExclusiveProjectLock, probe_active_sessions};

    let fixture = Fixture::new();
    for role in [Role::Editor, Role::Player] {
        let project = fixture.project(role.flag(), "handoff");
        let engine = fixture.engine("Handoff", &[Role::Editor, Role::Player], false);
        let request = Request { root: project.root.clone(), role, engine: Some(engine), scene: None, headless: true };
        let mut attempt = Attempt::start(fixture.store.clone(), request.clone(), WAIT).unwrap();
        let exclusive = || ExclusiveProjectLock::acquire(&project.root, ActiveRole::Hub, "Clean", None);
        let holders = || probe_active_sessions(&project.root).unwrap().1.into_iter().map(|holder| holder.role).collect::<Vec<_>>();
        assert_eq!(exclusive().err().unwrap().code, "CacheInUse");
        assert_eq!(holders(), [ActiveRole::Hub]);
        assert_eq!(fixture.opened(&project), None);

        let deadline = Instant::now() + Duration::from_secs(10);
        let receipt = attempt.dir.join("result.ron");
        fs::write(receipt.with_extension("start"), "").unwrap();
        while !receipt.is_file() {
            assert!(Instant::now() < deadline, "child never wrote Ready");
            thread::sleep(Duration::from_millis(10));
        }
        let overlapping = holders();
        assert_eq!(overlapping.len(), 2);
        assert!(overlapping.contains(&role.into()));
        assert!(overlapping.contains(&ActiveRole::Hub));
        assert!(!receipt.with_extension("ack").exists());
        assert!(matches!(attempt.poll(), Poll::Pending));
        assert!(receipt.with_extension("ack").is_file());
        assert_eq!(holders(), [ActiveRole::from(role)]);
        assert_eq!(fixture.opened(&project), None);
        assert_eq!(exclusive().err().unwrap().code, "CacheInUse");
        assert_eq!(Attempt::start(fixture.store.clone(), request, WAIT).err().unwrap().error.code, "LaunchInProgress");

        fs::write(receipt.with_extension("exit"), "").unwrap();
        let report = loop {
            match attempt.poll() {
                Poll::Finished(result) => break result.unwrap(),
                Poll::Pending if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                _ => panic!("child failed to exit"),
            }
        };
        assert_eq!(report.role, role);
        assert!(fixture.opened(&project).is_some());
        assert!(holders().is_empty());
        assert!(exclusive().is_ok());
    }

    let project = fixture.project("Unlocked Child", "unlocked-ready");
    let engine = fixture.engine("Handoff", &[Role::Editor], false);
    let request = Request { root: project.root.clone(), role: Role::Editor, engine: Some(engine), scene: None, headless: true };
    let mut attempt = Attempt::start(fixture.store.clone(), request, Duration::ZERO).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !attempt.dir.join("result.ron").is_file() {
        assert!(Instant::now() < deadline, "unlocked child never wrote Ready");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(attempt.poll(), Poll::Finished(Err(failure)) if failure.error.code == "InvalidLaunchReceipt"));
    let exclusive = || ExclusiveProjectLock::acquire(&project.root, ActiveRole::Hub, "Clean", None);
    assert_eq!(exclusive().err().unwrap().code, "CacheInUse");
    assert_eq!(fixture.opened(&project), None);
    drop(attempt);
    assert!(exclusive().is_ok());
}

#[test]
fn four_template_headless_checks_use_native_ui_routes_and_child_receipts() {
    let fixture = Fixture::new();
    let engine = fixture.engine("Four Templates", &[Role::Cli, Role::Editor, Role::Player], false);
    let root = fixture.root.join("headless-template-review");
    fs::create_dir(&root).unwrap();
    let install = Install::load(&engine).unwrap();
    crate::headless_ui::templates::verify(&root, &install).unwrap();
}

#[test]
fn older_cli_and_scaffold_io_failures_keep_the_wizard_retryable() {
    use crate::{cli, headless_ui::templates::busy, input, install::scaffold_error};
    use std::ffi::OsString;
    let fixture = Fixture::new();
    let old = fixture.engine("Older Engine", &[Role::Cli], true);
    fs::write(old.join("old-templates"), []).unwrap();
    let current = fixture.engine("Current Engine", &[Role::Cli], true);
    let broken = fixture.engine("I-O Engine", &[Role::Cli], true);
    fs::write(broken.join("io-failure"), []).unwrap();
    fixture.engine("Fourth Engine", &[Role::Cli], true);
    let mut state = State::new(fixture.store.clone(), true);
    wait(&mut state, |s| s.snapshot.engines(Role::Cli).len() == 4);
    state.new_project();
    input::activate(&mut state, "NewProjEnginePickBtn");
    let layout = crate::shell::build(&state, [640, 480], 1.0, None);
    let first = layout.focus.iter().position(|id| id == "NewProjEnginePickBtn").unwrap();
    assert_eq!(layout.focus[first + 1..], ["NewProjEngineChoice_0", "NewProjEngineChoice_1", "NewProjEngineChoice_2", "NewProjEngineNext", "HubModalCancel"]);
    input::activate(&mut state, "NewProjEngineNext");
    let layout = crate::shell::build(&state, [640, 480], 1.0, None);
    assert!(layout.actionable("NewProjEngineChoice_3") && !layout.actionable("NewProjEngineChoice_0"));
    input::activate(&mut state, "HubModalCancel");
    let state_file = fixture.store.dir.join("hub_projects.ron");
    for (id, template, name) in [("TemplateCard_Pixel2D", ProjectTemplate::Pixel2D, "像素 中文工程"), ("TemplateCard_Empty", ProjectTemplate::Empty, "空白 中文工程"),
        ("TemplateCard_CavernLantern", ProjectTemplate::CavernLantern, "萤石 中文工程")] {
        let old_bytes = fs::read(&state_file).unwrap();
        let folder = format!("{name} 目录");
        let target = fixture.root.join(&folder);
        let args = ["project".into(), "new".into(), target.clone().into_os_string(), "--template".into(), template.flag().into(),
            "--name".into(), name.into(), "--engine".into(), old.clone().into_os_string()];
        let failure = cli::execute(&fixture.store, &args).unwrap_err();
        assert_eq!(failure.error.code, "UnsupportedTemplate");
        assert_eq!(cli::failure_exit(&failure), 4);
        assert!(!target.exists());

        state.new_project();
        state.edit_text(Some(name));
        state.set_focus("NewProjFolderInput");
        state.replace_text = true;
        state.edit_text(Some(&folder));
        if template == ProjectTemplate::CavernLantern { input::activate(&mut state, "NewProjSamplesTab"); }
        input::activate(&mut state, id);
        let assert_draft = |state: &State, engine: &Path| {
            assert!(matches!(&state.modal, Some(Modal::New(draft)) if !draft.busy && draft.name == name && draft.folder == folder
                && draft.manual_folder && draft.template == template && draft.engine.as_deref() == Some(engine) && draft.parent_path() == fixture.root));
        };
        if let Some(Modal::New(draft)) = &mut state.modal {
            draft.pick_parent(fixture.root.clone());
            draft.engine = Some(old.clone());
        }
        state.create(false);
        busy(&mut state).unwrap();
        wait(&mut state, |s| s.modal_error.is_some());
        assert_eq!(state.modal_error.as_ref().unwrap().code, "UnsupportedTemplate");
        assert_draft(&state, &old);
        let choice = |s: &State, root: &Path| s.snapshot.engines(Role::Cli).iter().position(|engine| engine.root == root).unwrap();
        input::activate(&mut state, "NewProjEnginePickBtn");
        let index = choice(&state, &broken);
        input::activate(&mut state, &format!("NewProjEngineChoice_{index}"));
        assert!(state.modal_error.is_none());
        state.create(false);
        wait(&mut state, |s| s.modal_error.is_some());
        assert_eq!(state.modal_error.as_ref().unwrap().code, "ScaffoldFailed");
        assert_draft(&state, &broken);
        assert!(!target.exists());
        assert_eq!(fs::read(&state_file).unwrap(), old_bytes);
        input::activate(&mut state, "NewProjEnginePickBtn");
        let engine = if template == ProjectTemplate::Pixel2D { &old } else { &current };
        let index = choice(&state, engine);
        input::activate(&mut state, &format!("NewProjEngineChoice_{index}"));
        assert!(state.modal_error.is_none());
        assert_draft(&state, engine);
        let expected = if template == ProjectTemplate::Pixel2D {
            state.create(false);
            wait(&mut state, |s| s.modal_error.is_some());
            input::activate(&mut state, "TemplateCard_2D");
            assert!(state.modal_error.is_none());
            ProjectTemplate::Canvas2D
        } else { template };
        state.create(false);
        wait(&mut state, |s| s.modal.is_none());
        let project = Project::open(&target).unwrap();
        assert_eq!(project.manifest.template, Some(expected));
        if expected == ProjectTemplate::CavernLantern {
            let scenes = project.scene_list().unwrap();
            assert!(scenes.issues.is_empty() && scenes.warnings.is_empty());
            assert_eq!(scenes.catalog.enabled().len(), 1);
            assert_eq!(scenes.catalog.startup().unwrap().path, "assets/canvas-platformer-sample/scenes/Main.mscene.ron");
        }
        assert_eq!(fixture.opened(&project), None);
    }

    let target = fixture.root.join("Invalid arguments");
    let args = ["project".into(), "new".into(), target.clone().into_os_string(), "--template".into(), "empty".into(),
        "--name".into(), " \t ".into(), "--engine".into(), current.into_os_string()];
    let failure = cli::execute(&fixture.store, &args).unwrap_err();
    assert_eq!(cli::failure_exit(&failure), 2);
    assert!(failure.error.message.contains("--name must not be blank"));
    for start in [3, 5, 7] {
        let mut args: Vec<OsString> = args.to_vec();
        args[6] = "Valid name".into();
        args.drain(start..start + 2);
        assert_eq!(cli::failure_exit(&cli::execute(&fixture.store, &args).unwrap_err()), 2);
    }
    assert!(!target.exists());
    let error = scaffold_error(Some(2), "InvalidArgument: --name must not be blank", &target, ProjectTemplate::Pixel2D);
    assert_eq!(error.code, "InvalidArgument");
    let error = scaffold_error(Some(3), "InvalidArgument: expected 2d or 3d, got pixel-2d", &target, ProjectTemplate::Pixel2D);
    assert_eq!(error.code, "InvalidArgument");
}
