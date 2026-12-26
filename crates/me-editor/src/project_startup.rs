use me_project::{Project, ProjectError, Result, Role, StartupReporter};
use std::ffi::OsString;
use std::path::PathBuf;

pub(crate) struct Startup {
    pub project: Option<Project>,
    pub scene: Option<PathBuf>,
    pub reporter: StartupReporter,
    pub nographics: bool,
    pub profiler: bool,
    pub profiler_gpu: bool,
    pub no_activate: bool,
    pub disable_timestamp_query: bool,
    pub dap_port: Option<u16>,
    pub screen_reader: Option<crate::headless_screen_reader::Options>,
}

impl Startup {
    pub fn parse(args: &[OsString]) -> Result<Self> {
        let value = |flag: &str| -> Result<Option<PathBuf>> {
            let Some(index) = args.iter().position(|arg| arg == flag) else { return Ok(None); };
            let path = args.get(index + 1).filter(|arg| !arg.to_string_lossy().starts_with("--"))
                .ok_or_else(|| ProjectError::new("InvalidArgument", format!("{flag} requires a value")))?;
            if args[index + 1..].iter().any(|arg| arg == flag) {
                return Err(ProjectError::new("InvalidArgument", format!("duplicate {flag}")));
            }
            Ok(Some(path.into()))
        };
        let dap_port = value("--dap-port")?.map(|port| port.to_str().and_then(|port| port.parse::<u16>().ok()).ok_or_else(|| ProjectError::new("InvalidArgument", "--dap-port requires a port from 0 to 65535"))).transpose()?;
        let nographics = args.iter().any(|arg| arg == "--nographics" || arg == "-nographics");
        let profiler_gpu = args.iter().any(|arg| arg == "--profiler-gpu");
        let profiler = profiler_gpu || args.iter().any(|arg| arg == "--profiler");
        let no_activate = args.iter().any(|arg| arg == "--no-activate");
        if nographics && (profiler || no_activate) {
            return Err(ProjectError::new("InvalidArgument", "--profiler, --profiler-gpu and --no-activate require a native editor window and cannot be used with --nographics"));
        }
        let screen_reader = match (value("--canvas-screen-reader-script")?, value("--canvas-screen-reader-report")?) {
            (Some(script), Some(report)) if nographics => Some(crate::headless_screen_reader::Options::new(args, script, report)?),
            (Some(_), Some(_)) => return Err(ProjectError::new("InvalidArgument", "Canvas screen reader replay requires --nographics")),
            (None, None) => None,
            _ => return Err(ProjectError::new("InvalidArgument", "--canvas-screen-reader-script and --canvas-screen-reader-report must be supplied together")),
        };
        let project = value("--project")?;
        let scene = value("--scene")?;
        let legacy = value("--mscene")?;
        let result = value("--hub-result")?;
        if (project.is_some() && legacy.is_some()) || (project.is_none() && (scene.is_some() || result.is_some())) {
            return Err(ProjectError::new("InvalidArgument", "use --project with --scene or --hub-result, or use --mscene on its own"));
        }
        let mut reporter = StartupReporter::new(result, Role::Editor, project.as_deref().unwrap_or(std::path::Path::new(".")), scene.as_deref())?;
        let resolved = (|| {
            let Some(path) = project else {
                let root = std::env::current_dir().and_then(std::fs::canonicalize)
                    .map_err(|err| ProjectError::new("ProjectUnreadable", err.to_string()))?;
                reporter.acquire_project_activity(&root)?;
                return Ok((None, legacy));
            };
            let project = Project::open(&path)?;
            let scene = project.scene(scene.as_deref(), Role::Editor, nographics)?;
            reporter.resolved(&project, &scene)?;
            reporter.acquire_project_activity(&project.root)?;
            Ok((Some(project), Some(project_path(&scene))))
        })();
        let (project, scene) = match resolved {
            Ok(paths) => paths,
            Err(err) => {
                if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
                return Err(err);
            }
        };
        Ok(Self { project, scene, reporter, nographics, profiler, profiler_gpu, no_activate, dap_port, screen_reader, disable_timestamp_query: args.iter().any(|arg| arg == "--no-gpu-timestamps") })
    }
}

fn project_path(scene: &me_project::SceneLocation) -> PathBuf { scene.absolute.clone() }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_profiler_selects_cpu_or_gpu_details() {
        for (flag, gpu) in [("--profiler", false), ("--profiler-gpu", true)] {
            let startup = Startup::parse(&[OsString::from(flag)]).unwrap();
            assert!(startup.profiler);
            assert_eq!(startup.profiler_gpu, gpu);
        }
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
