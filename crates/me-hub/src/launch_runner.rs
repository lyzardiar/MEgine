//! One launch attempt owns its process, logs, and per-project lock until Ready or cancellation.

use crate::{catalog::Store, install::{hide_console, select}};
use me_project::{EngineInfo, HUB_READY_ACK, HUB_READY_ACK_EXTENSION, LaunchReport, LaunchStatus, Project, ProjectError, Result, Role, SCHEMA_VERSION, SceneLocation, unique_id};
use me_project::active_lock::{ActiveRole, CacheLockConflict, LockMode, SharedProjectLock, probe_active_sessions};
use me_project::cache_paths::{display, to_display_path};
use serde::{Serialize, Serializer};
use std::{collections::hash_map::DefaultHasher, fs::{self, File}, hash::{Hash, Hasher}, path::{Path, PathBuf}, process::{Child, Command, ExitStatus, Stdio}, time::{Duration, Instant}};

pub const WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Request {
    pub root: PathBuf,
    pub role: Role,
    pub engine: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub headless: bool,
}

pub(super) fn resolve_scene(project: &Project, override_path: Option<&Path>, role: Role, headless: bool) -> Result<SceneLocation> {
    if role == Role::Player { project.player_scene(override_path) } else { project.scene(override_path, role, headless) }
}

struct LaunchScene {
    relative: PathBuf,
    pass_explicit: bool,
}

fn launch_scene(project: &Project, request: &Request) -> Result<LaunchScene> {
    match resolve_scene(project, request.scene.as_deref(), request.role, request.headless) {
        Ok(scene) => Ok(LaunchScene { relative: scene.relative, pass_explicit: true }),
        Err(error) => {
            if request.role == Role::Editor && !request.headless && request.scene.is_none()
                && let Some(relative) = project.missing_native_startup_path(&error) {
                // Let the Editor check recovery while preserving the expected receipt path.
                return Ok(LaunchScene { relative, pass_explicit: false });
            }
            Err(error)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    #[serde(flatten)]
    pub error: ProjectError,
    #[serde(serialize_with = "serialize_attempt_dir")]
    pub attempt_dir: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_conflict: Option<CacheLockConflict>,
}

fn serialize_attempt_dir<S: Serializer>(path: &Option<PathBuf>, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    path.as_deref().map(to_display_path).serialize(serializer)
}

impl From<ProjectError> for Failure {
    fn from(error: ProjectError) -> Self { Self { error, attempt_dir: None, lock_conflict: None } }
}

pub struct Attempt {
    store: Store,
    request: Request,
    project: Project,
    scene: PathBuf,
    expected: EngineInfo,
    pub dir: PathBuf,
    child: Child,
    _lock: File,
    cache_lock: Option<SharedProjectLock>,
    deadline: Instant,
    finished: bool,
}

pub enum Poll {
    Pending,
    Timeout,
    Finished(std::result::Result<LaunchReport, Failure>),
}

fn usable_child_working_dir(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().count() < 260
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

impl Attempt {
    pub fn start(store: Store, request: Request, timeout: Duration) -> std::result::Result<Self, Failure> {
        let project = Project::open(&request.root)?;
        let scene = launch_scene(&project, &request)?;
        let lock = project_lock(&store, &project.root)?;
        let (install, executable) = select(&store, &project, request.engine.as_deref(), request.role)?;
        let cache_lock = SharedProjectLock::acquire(&project.root, ActiveRole::Hub, "Launch")
            .map_err(|error| crate::cli::cache_failure(&project.root, error))?;
        let expected = install.manifest.expected_info(request.role);
        let dir = store.dir.join("launches").join(unique_id()?);
        fs::create_dir_all(&dir).map_err(|err| ProjectError::at("LaunchLogFailed", &dir, err))?;
        let failure = |code, err: std::io::Error| Failure { error: ProjectError::at(code, &executable, err), attempt_dir: Some(dir.clone()), lock_conflict: None };
        let stdout = File::create(dir.join("stdout.log")).map_err(|err| failure("LaunchLogFailed", err))?;
        let stderr = File::create(dir.join("stderr.log")).map_err(|err| failure("LaunchLogFailed", err))?;
        let mut command = Command::new(&executable);
        if request.headless { hide_console(&mut command); }
        // CreateProcessW limits the working directory even when an extended-length path is valid as an argument.
        if usable_child_working_dir(&project.root) { command.current_dir(&project.root); }
        command.arg("--project").arg(&project.root);
        if scene.pass_explicit { command.arg("--scene").arg(&scene.relative); }
        command.arg("--hub-result").arg(dir.join("result.ron"))
            .env(HUB_READY_ACK, "1")
            .stdin(Stdio::null()).stdout(stdout).stderr(stderr);
        if request.headless {
            match request.role {
                Role::Editor => { command.arg("--nographics"); }
                Role::Player => { command.args(["--width", "1280", "--height", "720", "--headless-capture"]).arg(dir.join("capture.png")); }
                Role::Cli => unreachable!("CLI cannot launch a scene"),
            }
        }
        let child = command.spawn().map_err(|err| failure("SpawnFailed", err))?;
        Ok(Self { store, request, project, scene: scene.relative, expected, dir, child, _lock: lock, cache_lock: Some(cache_lock), deadline: Instant::now() + timeout, finished: false })
    }

    pub fn poll(&mut self) -> Poll {
        let status = match self.child.try_wait() {
            Ok(status) => status,
            Err(err) => return Poll::Finished(Err(self.failure("ExitedBeforeReady", err.to_string()))),
        };
        let report = match self.read_report() {
            Ok(report) => report,
            Err(error) => return Poll::Finished(Err(error)),
        };
        if let Some(report) = report {
            if report.status == LaunchStatus::Failed {
                let code = report.error_code.as_deref().unwrap_or("SceneLoadFailed");
                return Poll::Finished(Err(self.failure(code, report.message.unwrap_or_default())));
            }
            if self.cache_lock.is_some() {
                match self.child_has_activity(&report) {
                    Ok(true) => {}
                    Ok(false) => return Poll::Finished(Err(self.failure("InvalidLaunchReceipt", "Ready child has no live project activity lock"))),
                    Err(err) => return Poll::Finished(Err(err)),
                }
                // The child holds its lock while waiting for this acknowledgement.
                if let Err(err) = fs::write(self.dir.join("result.ron").with_extension(HUB_READY_ACK_EXTENSION), []) {
                    return Poll::Finished(Err(self.failure("LaunchLogFailed", err.to_string())));
                }
                self.cache_lock.take();
            }
            if !self.request.headless || status.is_some_and(|status| status.success()) {
                self.finished = true;
                let result = self.store.record_ready(&self.project).map(|_| report)
                    .map_err(|error| Failure { error, attempt_dir: Some(self.dir.clone()), lock_conflict: None });
                return Poll::Finished(result);
            }
        }
        if let Some(status) = status {
            self.finished = true;
            return Poll::Finished(Err(self.exited(status)));
        }
        if Instant::now() >= self.deadline { Poll::Timeout } else { Poll::Pending }
    }

    fn child_has_activity(&self, report: &LaunchReport) -> std::result::Result<bool, Failure> {
        let (_, holders) = probe_active_sessions(&self.project.root).map_err(|err| self.failure("InvalidLaunchReceipt", err.to_string()))?;
        Ok(holders.iter().any(|holder| holder.pid == report.pid && holder.role == report.role.into()
            && holder.mode == LockMode::Shared && holder.operation == "Run"
            && holder.engine_version == report.engine_version && holder.build_id == report.build_id))
    }

    fn read_report(&self) -> std::result::Result<Option<LaunchReport>, Failure> {
        let path = self.dir.join("result.ron");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(self.failure("InvalidLaunchReceipt", err.to_string())),
        };
        let report: LaunchReport = ron::from_str(&text).map_err(|err| self.failure("InvalidLaunchReceipt", err.to_string()))?;
        if report.schema_version != SCHEMA_VERSION || report.pid != self.child.id() || report.role != self.expected.role
            || report.engine_version != self.expected.engine_version || report.build_id != self.expected.build_id
            || !report.matches_paths(&self.project.root, &self.scene)
        {
            return Err(self.failure("InvalidLaunchReceipt", format!("unexpected receipt from {}", display(&path))));
        }
        Ok(Some(report))
    }

    pub fn extend(&mut self) { self.deadline = Instant::now() + WAIT; }

    pub fn failure(&self, code: &str, message: impl Into<String>) -> Failure {
        Failure { error: ProjectError::new(code, message), attempt_dir: Some(self.dir.clone()), lock_conflict: None }
    }

    fn exited(&self, status: ExitStatus) -> Failure {
        self.failure("ExitedBeforeReady", format!("{} exited with {status}", self.request.role.flag()))
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn project_lock(store: &Store, root: &Path) -> Result<File> {
    let dir = store.dir.join("launches");
    fs::create_dir_all(&dir).map_err(|err| ProjectError::at("LaunchLogFailed", &dir, err))?;
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    let path = dir.join(format!("project-{:016x}.lock", hasher.finish()));
    let file = File::options().read(true).write(true).create(true).truncate(false).open(&path)
        .map_err(|err| ProjectError::at("LaunchLogFailed", &path, err))?;
    file.try_lock().map_err(|err| ProjectError::at("LaunchInProgress", root, err))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::{PROJECT_FILE, StagingDir};

    fn legacy_scene_fixture() -> (StagingDir, Project) {
        let directory = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = directory.path();
        fs::write(root.join(PROJECT_FILE), r#"(name: "Legacy scenes", engine_version: "2.0.0-alpha.0", startup_scene: "Main.mscene")"#).unwrap();
        for name in ["Main.mscene", "Alternate.mscene", "Unsupported.json"] {
            fs::write(root.join(name), r#"{"world":{"entities":[]}}"#).unwrap();
        }
        fs::write(root.join("Main.mscene.meta"), "(schema_version: 2, guid: ((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)), importer: Scene)").unwrap();
        let project = Project::open(root).unwrap();
        (directory, project)
    }

    #[test]
    fn graphics_launch_resolves_legacy_startup_and_override() {
        let (_directory, mut project) = legacy_scene_fixture();
        let alternate = Path::new("Alternate.mscene");
        for (role, headless) in [(Role::Editor, false), (Role::Player, false), (Role::Player, true)] {
            assert_eq!(resolve_scene(&project, None, role, headless).unwrap().relative, Path::new("Main.mscene"));
            assert_eq!(resolve_scene(&project, Some(alternate), role, headless).unwrap().absolute, project.root.join(alternate));
        }
        let list = project.scene_list().unwrap();
        let entry = list.catalog.startup().unwrap();
        project.manifest.scenes = Some(vec![me_project::ProjectSceneEntry { guid: entry.guid, path: entry.path.clone(), enabled: true }]);
        for headless in [false, true] {
            assert_eq!(resolve_scene(&project, None, Role::Player, headless).unwrap_err().code, "SceneCorruptOrUnsupported");
            assert!(resolve_scene(&project, Some(alternate), Role::Player, headless).is_ok());
        }
    }

    #[test]
    fn legacy_launch_preserves_editor_nographics_and_path_rejections() {
        let (_directory, project) = legacy_scene_fixture();
        for scene in [None, Some(Path::new("Alternate.mscene"))] {
            assert_eq!(resolve_scene(&project, scene, Role::Editor, true).unwrap_err().code, "RendererRequired");
            assert_eq!(project.scene(scene, Role::Player, false).unwrap_err().code, "UnsupportedSceneForTarget");
        }
        fs::create_dir(project.root.join("Directory.mscene")).unwrap();
        for (path, code) in [("../Outside.mscene", "InvalidRelativePath"), ("Missing.mscene", "StartupSceneMissing"), ("Directory.mscene", "StartupSceneMissing"), ("Unsupported.json", "UnsupportedSceneForTarget")] {
            assert_eq!(resolve_scene(&project, Some(Path::new(path)), Role::Player, true).unwrap_err().code, code);
        }
        assert_eq!(resolve_scene(&project, Some(&project.root.join("Main.mscene")), Role::Player, false).unwrap_err().code, "InvalidRelativePath");
    }

    #[test]
    fn recovery_launch_uses_only_the_missing_native_default_of_windowed_editor() {
        let (_directory, mut project) = legacy_scene_fixture();
        let mut request = Request { root: project.root.clone(), role: Role::Editor, engine: None, scene: None, headless: false };
        assert!(launch_scene(&project, &request).unwrap().pass_explicit);
        let guid = project.scene_list().unwrap().catalog.startup().unwrap().guid;
        fs::remove_file(project.root.join("Main.mscene")).unwrap();
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "StartupSceneMissing");

        project.manifest.scenes = Some(vec![me_project::ProjectSceneEntry {
            guid, path: "assets/scenes/./Main.mscene.ron".into(), enabled: true,
        }]);
        let selected = launch_scene(&project, &request).unwrap();
        assert_eq!(selected.relative, Path::new("assets/scenes/Main.mscene.ron"));
        assert!(!selected.pass_explicit);
        request.scene = Some(selected.relative.clone());
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "StartupSceneMissing");
        request.scene = None;
        request.headless = true;
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "SceneFileMissing");
        request.role = Role::Player;
        for headless in [false, true] {
            request.headless = headless;
            assert_eq!(launch_scene(&project, &request).err().unwrap().code, "SceneFileMissing");
        }

        request.role = Role::Editor;
        request.headless = false;
        fs::create_dir_all(project.root.join(&selected.relative)).unwrap();
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "SceneFileMissing");
        let entry = &mut project.manifest.scenes.as_mut().unwrap()[0];
        entry.path = "assets/scenes/Missing.json".into();
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "SceneFileMissing");
        project.manifest.scenes.as_mut().unwrap()[0].enabled = false;
        assert_eq!(launch_scene(&project, &request).err().unwrap().code, "NoEnabledStartupScene");
    }
}
