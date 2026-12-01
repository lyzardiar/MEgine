use me_project::{Project, ProjectError, Result, Role, StartupReporter};
use me_project::active_lock::{ActiveRole, SharedProjectLock};
use std::ffi::OsString;
use std::path::PathBuf;

pub(crate) struct Startup {
    pub project: Option<Project>,
    pub scene: Option<PathBuf>,
    pub reporter: StartupReporter,
    pub nographics: bool,
    pub dap_port: Option<u16>,
    pub cache_lock: Option<SharedProjectLock>,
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
                let lock = if legacy.is_some() || root.join(me_project::PROJECT_FILE).is_file() {
                    Some(SharedProjectLock::acquire(&root, ActiveRole::Editor, "Edit")?)
                } else { None };
                return Ok((None, legacy, lock));
            };
            let project = Project::open(&path)?;
            let scene = project.scene(scene.as_deref(), Role::Editor, nographics)?;
            reporter.resolved(&project, &scene)?;
            let lock = SharedProjectLock::acquire(&project.root, ActiveRole::Editor, "Edit")?;
            Ok((Some(project), Some(project_path(&scene)), Some(lock)))
        })();
        let (project, scene, cache_lock) = match resolved {
            Ok(paths) => paths,
            Err(err) => {
                if let Err(report_error) = reporter.failed(&err) { eprintln!("{report_error}"); }
                return Err(err);
            }
        };
        Ok(Self { project, scene, reporter, nographics, dap_port, cache_lock })
    }
}

fn project_path(scene: &me_project::SceneLocation) -> PathBuf { scene.absolute.clone() }
