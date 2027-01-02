use crate::{sample_presets::SamplePreset, state::EditorState};
use me_project::{Project, ProjectError, Result, Role, StartupReporter};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

/// Wall time spent on the caller, including waits for parallel startup work.
pub(crate) struct LoadTimer(Instant);

impl LoadTimer {
    pub(crate) fn start() -> Self { Self(Instant::now()) }

    pub(crate) fn mark(&mut self, phase: &'static str) {
        let elapsed_ms = self.0.elapsed().as_secs_f64() * 1000.0;
        tracing::debug!(target: "me_editor::load", phase, elapsed_ms, "Editor load");
        self.0 = Instant::now();
    }
}

pub(crate) struct Startup {
    pub project: Option<Project>,
    pub scene: Option<PathBuf>,
    pub sample: bool,
    pub reporter: StartupReporter,
    pub nographics: bool,
    pub profiler: bool,
    pub profiler_gpu: bool,
    pub play: bool,
    pub no_activate: bool,
    pub disable_timestamp_query: bool,
    pub dap_port: Option<u16>,
    #[cfg(any(test, feature = "qa-harness"))]
    pub screen_reader: Option<crate::headless_screen_reader::Options>,
    #[cfg(not(any(test, feature = "qa-harness")))]
    pub screen_reader: Option<()>,
}

impl Startup {
    pub fn parse(args: &[OsString]) -> Result<Self> { Self::parse_with_mode(args, false) }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn parse_capture(args: &[OsString]) -> Result<Self> { Self::parse_with_mode(args, true) }

    fn parse_with_mode(args: &[OsString], capture: bool) -> Result<Self> {
        if capture && args.iter().any(|arg| arg == "--hub-result") {
            return Err(ProjectError::new("InvalidArgument", "--hub-result cannot be used with --capture-editor"));
        }
        let value = |flag: &str| -> Result<Option<PathBuf>> {
            let Some(index) = args.iter().position(|arg| arg == flag) else { return Ok(None); };
            let path = args.get(index + 1).filter(|arg| !arg.to_string_lossy().starts_with("--"))
                .ok_or_else(|| ProjectError::new("InvalidArgument", format!("{flag} requires a value")))?;
            if args[index + 1..].iter().any(|arg| arg == flag) {
                return Err(ProjectError::new("InvalidArgument", format!("duplicate {flag}")));
            }
            Ok(Some(path.into()))
        };
        let dap_port = if capture { None } else {
            value("--dap-port")?.map(|port| port.to_str().and_then(|port| port.parse::<u16>().ok()).ok_or_else(|| ProjectError::new("InvalidArgument", "--dap-port requires a port from 0 to 65535"))).transpose()?
        };
        // Offscreen capture has a GPU renderer even when requested with --nographics.
        let nographics = !capture && args.iter().any(|arg| arg == "--nographics" || arg == "-nographics");
        let profiler_gpu = args.iter().any(|arg| arg == "--profiler-gpu");
        let profiler = profiler_gpu || args.iter().any(|arg| arg == "--profiler");
        let play = args.iter().any(|arg| arg == "--play");
        if play && (capture || nographics) {
            return Err(ProjectError::new("InvalidArgument", "--play requires a native editor window. For --capture-editor use --playing."));
        }
        let no_activate = args.iter().any(|arg| arg == "--no-activate");
        if nographics && (profiler || no_activate) {
            return Err(ProjectError::new("InvalidArgument", "--profiler, --profiler-gpu and --no-activate require a native editor window and cannot be used with --nographics"));
        }
        let screen_reader = if capture { None } else {
            #[cfg(any(test, feature = "qa-harness"))]
            match (value("--canvas-screen-reader-script")?, value("--canvas-screen-reader-report")?) {
                (Some(script), Some(report)) if nographics => Some(crate::headless_screen_reader::Options::new(args, script, report)?),
                (Some(_), Some(_)) => return Err(ProjectError::new("InvalidArgument", "Canvas screen reader replay requires --nographics")),
                (None, None) => None,
                _ => return Err(ProjectError::new("InvalidArgument", "--canvas-screen-reader-script and --canvas-screen-reader-report must be supplied together")),
            }
            #[cfg(not(any(test, feature = "qa-harness")))]
            {
                if args.iter().any(|arg| arg.to_str().is_some_and(|s| s.starts_with("--canvas-screen-reader-"))) {
                    return Err(ProjectError::new("InvalidArgument", "Canvas screen reader replay requires building me-editor with --features qa-harness."));
                }
                None
            }
        };
        let project = value("--project")?;
        let scene = value("--scene")?;
        let legacy = value("--mscene")?;
        if capture && legacy.as_ref().is_some_and(|path| path.to_string_lossy().trim().is_empty()) {
            return Err(ProjectError::new("InvalidArgument", "--mscene requires a scene path"));
        }
        let result = value("--hub-result")?;
        if (project.is_some() && legacy.is_some()) || (project.is_none() && (scene.is_some() || result.is_some())) {
            return Err(ProjectError::new("InvalidArgument", "use --project with --scene or --hub-result, or use --mscene on its own"));
        }
        let sample = if project.is_none() && legacy.is_none() { SamplePreset::from_args(args) } else { None };
        let mut reporter = StartupReporter::new(result, Role::Editor, project.as_deref().unwrap_or(std::path::Path::new(".")), scene.as_deref())?;
        let resolved = (|| {
            let Some(path) = project else {
                if capture && sample.is_none() { return Ok((None, legacy)); }
                if nographics && let Some(scene) = legacy.as_deref().filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mscene"))) {
                    return Err(ProjectError::at("RendererRequired", scene, "legacy scene requires an Editor renderer"));
                }
                let root = std::env::current_dir().and_then(std::fs::canonicalize)
                    .map_err(|err| ProjectError::new("ProjectUnreadable", err.to_string()))?;
                let scene = sample.map(|preset| preset.resolve(&root, nographics)).transpose()?.or(legacy);
                if !capture { reporter.acquire_project_activity(&root)?; }
                return Ok((None, scene));
            };
            let project = Project::open(&path)?;
            let location = match project.scene(scene.as_deref(), Role::Editor, nographics) {
                Ok(location) => location,
                Err(error) if !capture && !nographics && scene.is_none() => {
                    if reporter.requested() {
                        let Some(relative) = project.missing_native_startup_path(&error) else { return Err(error); };
                        reporter.resolved_relative(&project, &relative)?;
                    }
                    if !crate::scene_recovery::allows_missing_startup(&project.root, &error) { return Err(error); }
                    eprintln!("{error}");
                    reporter.acquire_project_activity(&project.root)?;
                    return Ok((Some(project), None));
                }
                Err(error) => return Err(error),
            };
            reporter.resolved(&project, &location)?;
            reporter.acquire_project_activity(&project.root)?;
            Ok((Some(project), Some(project_path(&location))))
        })();
        let (project, scene) = match resolved {
            Ok(paths) => paths,
            Err(err) => {
                if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
                return Err(err);
            }
        };
        Ok(Self { project, scene, sample: sample.is_some(), reporter, nographics, profiler, profiler_gpu, play, no_activate, dap_port, screen_reader, disable_timestamp_query: args.iter().any(|arg| arg == "--no-gpu-timestamps") })
    }
}

pub(crate) fn editor_state(project: Option<Project>) -> EditorState {
    editor_state_with(project, false)
}

pub(crate) fn native_editor_state(project: Option<Project>) -> EditorState {
    editor_state_with(project, true)
}

pub(crate) fn editor_state_with(project: Option<Project>, windowed: bool) -> EditorState {
    let canvas = project.as_ref().and_then(|project| project.manifest.template).is_some_and(me_project::ProjectTemplate::is_canvas);
    let mut state = EditorState::for_startup(project.map(|project| (project.root, project.assets)), windowed);
    state.canvas_project = canvas;
    state
}

fn project_path(scene: &me_project::SceneLocation) -> PathBuf {
    if scene.relative.extension().is_some_and(|extension| extension == "mscene") { scene.relative.clone() } else { scene.absolute.clone() }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn run_headless(mut state: crate::state::EditorState, scene: Option<PathBuf>, mut reporter: StartupReporter, options: Option<crate::headless_screen_reader::Options>) -> Result<()> {
    let mut app = crate::build_editor_app(true);
    crate::preview_lighting::restore(&mut state, &mut app);
    if let Err(error) = state.mixer.sync(&mut app) { state.log("WARN", error); }
    state.sync_game_layout(&mut app);
    if let Some(path) = scene {
        if let Err(err) = state.open_scene_document(&path, &mut app) {
            let err = ProjectError::at("SceneCorruptOrUnsupported", &path, err);
            if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
            return Err(err);
        }
        state.apply_project_environment_for_scene(&path, None);
    }
    app.tick_edit_only();
    if let Some(options) = options && let Err(error) = crate::headless_screen_reader::run(&mut app, &mut state, &options) {
        let error = ProjectError::at("CaptureFailed", &options.report, error);
        if let Err(report_error) = reporter.failed(&error) { eprintln!("{report_error}"); }
        return Err(error);
    }
    reporter.ready()
}

#[cfg(not(any(test, feature = "qa-harness")))]
pub(crate) fn run_headless(mut state: crate::state::EditorState, scene: Option<PathBuf>, mut reporter: StartupReporter, _options: Option<()>) -> Result<()> {
    let mut app = crate::build_editor_app(true);
    crate::preview_lighting::restore(&mut state, &mut app);
    if let Err(error) = state.mixer.sync(&mut app) { state.log("WARN", error); }
    state.sync_game_layout(&mut app);
    if let Some(path) = scene {
        if let Err(err) = state.open_scene_document(&path, &mut app) {
            let err = ProjectError::at("SceneCorruptOrUnsupported", &path, err);
            if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
            return Err(err);
        }
        state.apply_project_environment_for_scene(&path, None);
    }
    app.tick_edit_only();
    reporter.ready()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn hub_recovery_startup_reports_the_default_scene_and_requires_a_snapshot() {
        use me_project::{BUILD_ID, ENGINE_VERSION, HUB_READY_ACK_EXTENSION, LaunchReport, LaunchStatus, PROJECT_FILE, StagingDir};
        use std::fs;

        let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let relative = Path::new("assets/scenes/开场.mscene.ron");
        let manifest = format!(r#"(name: "Recovery", engine_version: {ENGINE_VERSION:?}, startup_scene: "assets/scenes/./开场.mscene.ron")"#);
        fs::write(root.join(PROJECT_FILE), &manifest).unwrap();
        let direct = vec!["--project".into(), root.clone().into_os_string()];
        let hub_args = |receipt: &Path| [direct.clone(), vec!["--hub-result".into(), receipt.as_os_str().to_owned()]].concat();
        let report = |receipt: &Path| ron::from_str::<LaunchReport>(&fs::read_to_string(receipt).unwrap()).unwrap();

        let missing = root.join("missing.ron");
        assert_eq!(Startup::parse(&hub_args(&missing)).err().unwrap().code, "StartupSceneMissing");
        let failed = report(&missing);
        assert!(failed.matches_paths(&root, relative));
        assert_eq!((failed.status, failed.error_code.as_deref()), (LaunchStatus::Failed, Some("StartupSceneMissing")));

        let folder = root.join("Library/SceneRecovery");
        fs::create_dir_all(&folder).unwrap();
        let snapshot = folder.join("0123456789abcdef0123456789abcdef.snapshot");
        fs::write(snapshot.with_extension("lock"), []).unwrap();
        let mut bytes = b"(version:1,name:\"Recovered\",source:None,is_2d:false)\n".to_vec();
        let scene = me_scene::capture_scene_document(&mut me_app::App::new().world, "Recovered");
        bytes.extend(me_scene::format::encode_scene_bin(&scene).unwrap());
        fs::write(&snapshot, bytes).unwrap();

        let ready = root.join("ready.ron");
        fs::write(ready.with_extension(HUB_READY_ACK_EXTENSION), []).unwrap();
        let mut startup = Startup::parse(&hub_args(&ready)).unwrap();
        assert!(startup.scene.is_none() && startup.reporter.requested());
        let (_, holders) = me_project::active_lock::probe_active_sessions(&root).unwrap();
        assert!(holders.iter().any(|holder| holder.pid == std::process::id() && holder.role == Role::Editor.into() && holder.operation == "Run"));
        startup.reporter.ready().unwrap();
        let ready = report(&ready);
        assert_eq!((ready.status, ready.build_id.as_str()), (LaunchStatus::Ready, BUILD_ID));
        assert!(ready.matches_paths(&root, relative));
        assert!(!ready.matches_paths(&root, Path::new("assets/scenes/Other.mscene.ron")));
        drop(startup);

        let mut explicit = hub_args(&root.join("explicit.ron"));
        explicit.extend([OsString::from("--scene"), relative.as_os_str().to_owned()]);
        let mut headless = hub_args(&root.join("headless.ron"));
        headless.push("--nographics".into());
        for args in [explicit, headless] {
            assert_eq!(Startup::parse(&args).err().unwrap().code, "StartupSceneMissing");
        }
        assert_eq!(Startup::parse_capture(&direct).err().unwrap().code, "StartupSceneMissing");
    }

    #[test]
    fn native_play_requires_a_window_and_preserves_profiler_options() {
        let args = ["--play", "--profiler-gpu", "--no-activate"].map(OsString::from);
        assert_eq!(Startup::parse_capture(&args).err().unwrap().code, "InvalidArgument");
        assert_eq!(Startup::parse(&["--play".into(), "--nographics".into()]).err().unwrap().code, "InvalidArgument");
        let startup = Startup::parse(&args).unwrap();
        assert!(startup.play && startup.profiler && startup.profiler_gpu && startup.no_activate);
    }

    #[test]
    fn capture_preserves_default_and_standalone_scene_priority() {
        let startup = Startup::parse_capture(&[]).unwrap();
        assert!(startup.project.is_none() && startup.scene.is_none() && !startup.sample);
        let args = ["--nographics", "--forest", "--mscene", "Main.mscene", "--project-dir", "Models"].map(OsString::from);
        let startup = Startup::parse_capture(&args).unwrap();
        assert_eq!(startup.scene.as_deref(), Some(Path::new("Main.mscene")));
        assert!(startup.project.is_none() && !startup.sample && !startup.nographics);
    }

    #[test]
    fn capture_and_headless_preserve_current_and_reject_legacy_scene_sources() {
        use me_asset::{AssetMeta, ImporterKind};
        use std::fs;

        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-tests");
        fs::create_dir_all(&parent).unwrap();
        let current_ron_str = format!(r#"(schema_version: {}, name: "Current", entities: [])"#, me_scene::SCENE_SCHEMA_VERSION);
        let current_bin = me_scene::format::encode_scene_bin(&me_scene::format::decode_scene_ron(&current_ron_str).unwrap()).unwrap();
        let current_ron = current_ron_str.into_bytes();
        for (rel, source) in [("assets/scenes/Main.mscene.ron", current_ron.as_slice()), ("assets/scenes/Main.mscene.bin", current_bin.as_slice())] {
            let stage = me_project::StagingDir::new(&parent).unwrap();
            let root = stage.path().canonicalize().unwrap();
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name: "Capture", engine_version: "2.0.0", startup_scene: "{rel}")"#)).unwrap();
            fs::write(&path, source).unwrap();
            AssetMeta::load_or_create(&path, rel, ImporterKind::Scene).unwrap();
            let sidecar = AssetMeta::sidecar_path(&path);
            let meta = fs::read(&sidecar).unwrap();
            let args = ["--nographics".into(), "--project".into(), root.into_os_string()];
            {
                let Startup { project, scene, reporter: _lock, .. } = Startup::parse_capture(&args).unwrap();
                let mut state = editor_state(project);
                state.load_launch_scene(&scene.unwrap(), false, &mut crate::build_editor_app(true), None).unwrap();
                assert_eq!(state.scene_document.scene_disk_revision, Some((path.clone(), blake3::hash(source))));
                assert!(!state.scene_dirty);
                assert_eq!(fs::read(&path).unwrap(), source);
                assert_eq!(fs::read(&sidecar).unwrap(), meta);
            }
            let Startup { project, scene, reporter, .. } = Startup::parse(&args).unwrap();
            run_headless(editor_state(project), scene, reporter, None).unwrap();
            assert_eq!(fs::read(&path).unwrap(), source);
            assert_eq!(fs::read(&sidecar).unwrap(), meta);

            let Startup { project, scene, reporter: _lock, .. } = Startup::parse(&args[1..]).unwrap();
            let mut state = native_editor_state(project);
            state.finish_native_startup_assets();
            state.load_launch_scene(&scene.unwrap(), false, &mut crate::build_editor_app(true), None).unwrap();
            assert_eq!(fs::read(&path).unwrap(), source);
            assert_eq!(fs::read(&sidecar).unwrap(), meta);
        }

        // Legacy scene versions are strictly rejected without modifying on-disk bytes.
        let legacy_ron = br#"(schema_version: 95, name: "Legacy", entities: [])"#;
        let legacy_bin = include_bytes!("../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin");
        for (rel, source) in [("assets/scenes/Main.mscene.ron", legacy_ron.as_slice()), ("assets/scenes/Main.mscene.bin", legacy_bin.as_slice())] {
            let stage = me_project::StagingDir::new(&parent).unwrap();
            let root = stage.path().canonicalize().unwrap();
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name: "Legacy", engine_version: "2.0.0", startup_scene: "{rel}")"#)).unwrap();
            fs::write(&path, source).unwrap();
            AssetMeta::load_or_create(&path, rel, ImporterKind::Scene).unwrap();
            let args = ["--nographics".into(), "--project".into(), root.into_os_string()];
            let Startup { project, scene, reporter: _lock, .. } = Startup::parse_capture(&args).unwrap();
            let mut state = editor_state(project);
            assert!(state.load_launch_scene(&scene.unwrap(), false, &mut crate::build_editor_app(true), None).is_err());
            assert_eq!(fs::read(&path).unwrap(), source);
        }
    }

    #[test]
    fn capture_resolves_project_startup_override_and_template() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = stage.path().canonicalize().unwrap();
        let scenes = root.join("assets/scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::write(root.join(me_project::PROJECT_FILE), r#"(name: "Capture", engine_version: "2.0.0", template: Some(Canvas2D), startup_scene: "assets/scenes/Main.mscene.ron")"#).unwrap();
        std::fs::write(scenes.join("Main.mscene.ron"), "()").unwrap();
        std::fs::write(scenes.join("Exterior.mscene"), r#"{"world":{"entities":[]}}"#).unwrap();

        let mut args = vec!["--nographics".into(), "--project".into(), root.clone().into_os_string(), "--forest".into()];
        let startup = Startup::parse_capture(&args).unwrap();
        assert_eq!(startup.scene, Some(scenes.join("Main.mscene.ron")));
        assert!(!startup.sample && !startup.nographics);
        assert_eq!(me_project::active_lock::probe_active_sessions(&root).unwrap().1.len(), 1);
        drop(startup);
        assert!(me_project::active_lock::probe_active_sessions(&root).unwrap().1.is_empty());

        args.extend([OsString::from("--scene"), OsString::from("assets/scenes/Exterior.mscene")]);
        let Startup { project, scene, reporter, .. } = Startup::parse_capture(&args).unwrap();
        assert_eq!(scene.as_deref(), Some(Path::new("assets/scenes/Exterior.mscene")));
        let state = editor_state(project);
        assert!(state.canvas_project);
        assert_eq!(state.project_root, root);
        assert_eq!(state.assets_root, scenes.parent().unwrap());
        drop(reporter);

        *args.last_mut().unwrap() = "../Exterior.mscene".into();
        assert_eq!(Startup::parse_capture(&args).err().unwrap().code, "InvalidRelativePath");
        assert!(me_project::active_lock::probe_active_sessions(&root).unwrap().1.is_empty());
    }

    #[test]
    fn capture_rejects_hub_result_and_invalid_scene_arguments() {
        for (args, flag) in [
            (&["--project", "missing", "--hub-result", "output.ron"][..], "--hub-result"),
            (&["--hub-result"][..], "--hub-result"),
            (&["--project"][..], "--project"),
            (&["--project", "missing", "--mscene", "Main.mscene"][..], "--project"),
            (&["--scene", "Main.mscene", "--forest"][..], "--scene"),
        ] {
            let args = args.iter().map(OsString::from).collect::<Vec<_>>();
            let error = Startup::parse_capture(&args).err().unwrap();
            assert_eq!(error.code, "InvalidArgument");
            assert!(error.message.contains(flag), "{error}");
        }
    }

    #[test]
    fn legacy_startup_retains_the_project_relative_entry_name() {
        let mut scene = me_project::SceneLocation { relative: "assets/Demo.mscene".into(), absolute: "legacy.json".into(), flat_fallback: false };
        assert_eq!(project_path(&scene), scene.relative);
        scene.relative = "assets/Demo.mscene.ron".into();
        assert_eq!(project_path(&scene), scene.absolute);
    }

    #[test]
    fn explicit_scene_selection_keeps_priority_over_sample_aliases() {
        let args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
        let startup = Startup::parse(&args(&["--suntemple", "--mscene", "chosen.mscene"])).unwrap();
        assert_eq!(startup.scene, Some(PathBuf::from("chosen.mscene")));
        assert!(!startup.sample);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/orca-suntemple");
        for scene in [None, Some("scenes/Exterior.mscene")] {
            let mut values = vec![OsString::from("--suntemple"), OsString::from("--project"), root.clone().into_os_string()];
            if let Some(scene) = scene { values.extend([OsString::from("--scene"), OsString::from(scene)]); }
            let startup = Startup::parse(&values).unwrap();
            assert_eq!(startup.scene.unwrap().file_name().unwrap(), if scene.is_some() { "Exterior.mscene" } else { "Main.mscene" });
            assert!(!startup.sample);
        }
        assert_eq!(Startup::parse(&args(&["--suntemple", "--scene", "chosen.mscene"])).err().unwrap().code, "InvalidArgument");
    }

    #[test]
    fn native_profiler_selects_cpu_or_gpu_details() {
        for (flag, gpu) in [("--profiler", false), ("--profiler-gpu", true)] {
            let startup = Startup::parse(&[OsString::from(flag)]).unwrap();
            assert!(startup.profiler);
            assert_eq!(startup.profiler_gpu, gpu);
        }
    }

    #[test]
    fn nographics_requires_a_renderer_for_an_explicit_legacy_scene() {
        for headless in ["--nographics", "-nographics"] {
            for scene in ["../pack/scenes/Main.mscene", "Main.MSCENE"] {
                let args = [headless, "--mscene", scene].map(OsString::from);
                let error = Startup::parse(&args).err().expect("legacy scene was accepted without a renderer");
                assert_eq!(error.code, "RendererRequired");
                assert!(error.message.contains(scene));
            }
        }

        let args = ["--nographics", "--mscene", "Main.mscene.ron"].map(OsString::from);
        let startup = Startup::parse(&args).unwrap();
        assert_eq!(startup.scene, Some(PathBuf::from("Main.mscene.ron")));
    }

    #[test]
    fn native_window_flags_reject_both_nographics_spellings() {
        for headless in ["--nographics", "-nographics"] {
            for native in ["--profiler", "--profiler-gpu", "--no-activate"] {
                let args = [OsString::from(headless), OsString::from(native)];
                let error = Startup::parse(&args).err().expect("native window flag was accepted with nographics");
                assert_eq!(error.code, "InvalidArgument");
            }
        }
    }
}
