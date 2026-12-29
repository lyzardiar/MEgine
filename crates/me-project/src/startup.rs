use crate::{BUILD_ID, ENGINE_VERSION, SCHEMA_VERSION, active_lock::ActiveRole};
#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
use crate::{Project, ProjectError, Result, SceneLocation, active_lock::SharedProjectLock, atomic_ron};
use crate::cache_paths::to_display_path;
use serde::{Deserialize, Serialize, Serializer};
use std::path::{Path, PathBuf};
#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
use std::time::{Duration, Instant};

pub const HUB_READY_ACK: &str = "MENGINE_HUB_READY_ACK";
pub const HUB_READY_ACK_EXTENSION: &str = "ack";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Editor,
    Player,
    Cli,
}

impl Role {
    pub fn flag(self) -> &'static str {
        match self {
            Self::Editor => "editor",
            Self::Player => "player",
            Self::Cli => "cli",
        }
    }
}

impl From<Role> for ActiveRole {
    fn from(role: Role) -> Self {
        match role { Role::Editor => Self::Editor, Role::Player => Self::Player, Role::Cli => Self::Cli }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub schema_version: u32,
    pub engine_version: String,
    pub build_id: String,
    pub host_os: String,
    pub host_arch: String,
    pub role: Role,
}

impl EngineInfo {
    pub fn current(role: Role) -> Self {
        Self { schema_version: SCHEMA_VERSION, engine_version: ENGINE_VERSION.into(), build_id: BUILD_ID.into(), host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), role }
    }
}

#[cfg(feature = "ron-format")]
pub fn print_engine_info(role: Role) {
    println!("{}", ron::to_string(&EngineInfo::current(role)).expect("engine identity is serializable"));
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineManifest {
    pub schema_version: u32,
    pub engine_version: String,
    pub build_id: String,
    pub host_os: String,
    pub host_arch: String,
    pub editor: PathBuf,
    pub cli: PathBuf,
    #[serde(default)]
    pub player: Option<PathBuf>,
}

impl EngineManifest {
    pub fn executable(&self, role: Role) -> Option<&Path> {
        match role {
            Role::Editor => Some(&self.editor),
            Role::Cli => Some(&self.cli),
            Role::Player => self.player.as_deref(),
        }
    }

    pub fn expected_info(&self, role: Role) -> EngineInfo {
        EngineInfo { schema_version: self.schema_version, engine_version: self.engine_version.clone(), build_id: self.build_id.clone(), host_os: self.host_os.clone(), host_arch: self.host_arch.clone(), role }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchStatus {
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchReport {
    pub schema_version: u32,
    pub pid: u32,
    pub role: Role,
    pub engine_version: String,
    pub build_id: String,
    #[serde(serialize_with = "serialize_display_path")]
    pub project: PathBuf,
    #[serde(serialize_with = "serialize_display_path")]
    pub scene: PathBuf,
    pub status: LaunchStatus,
    pub error_code: Option<String>,
    pub message: Option<String>,
}

impl LaunchReport {
    /// Match the canonical project identity in either display or legacy filesystem spelling.
    pub fn matches_paths(&self, canonical_project: &Path, relative_scene: &Path) -> bool {
        (self.project == canonical_project || self.project == to_display_path(canonical_project))
            && self.scene == relative_scene
    }
}

fn serialize_display_path<S: Serializer>(path: &Path, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    to_display_path(path).serialize(serializer)
}

#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
impl Project {
    /// Identify the missing native scene from a failed default scene resolution.
    pub fn missing_native_startup_path(&self, error: &ProjectError) -> Option<PathBuf> {
        use std::{fs, io::ErrorKind};
        if !matches!(error.code.as_str(), "SceneFileMissing" | "StartupSceneMissing") { return None; }
        let relative = crate::relative_path(error.path.as_deref()?.strip_prefix(to_display_path(&self.root)).ok()?).ok()?;
        let name = relative.file_name()?.to_str()?;
        if !name.ends_with(".mscene.ron") && !name.ends_with(".mscene.bin") { return None; }
        let path = self.root.join(&relative);
        if !matches!(fs::symlink_metadata(&path), Err(err) if err.kind() == ErrorKind::NotFound) { return None; }
        for parent in path.ancestors().skip(1) {
            match fs::symlink_metadata(parent) {
                Ok(_) => return parent.canonicalize().ok().filter(|actual| actual.starts_with(&self.root) && actual.is_dir()).map(|_| relative),
                Err(err) if err.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            }
        }
        None
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
pub struct StartupReporter {
    path: Option<PathBuf>,
    report: LaunchReport,
    activity: Option<SharedProjectLock>,
    pending: Option<std::thread::JoinHandle<(Option<PathBuf>, Result<()>)>>,
}

#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
impl StartupReporter {
    pub fn new(path: Option<PathBuf>, role: Role, project: &Path, scene: Option<&Path>) -> Result<Self> {
        if let Some(path) = &path && !path.is_absolute() {
            return Err(ProjectError::at("InvalidArgument", path, "--hub-result requires an absolute path"));
        }
        let project = if path.is_some() { project.canonicalize().unwrap_or_else(|_| project.into()) } else { project.into() };
        Ok(Self {
            path,
            activity: None,
            pending: None,
            report: LaunchReport {
                schema_version: SCHEMA_VERSION, pid: std::process::id(), role,
                engine_version: ENGINE_VERSION.into(), build_id: BUILD_ID.into(),
                project, scene: scene.unwrap_or(Path::new("")).into(), status: LaunchStatus::Ready,
                error_code: None, message: None,
            },
        })
    }

    pub fn requested(&self) -> bool { self.path.is_some() }

    pub fn resolved(&mut self, project: &Project, scene: &SceneLocation) -> Result<()> {
        self.resolved_relative(project, &scene.relative)
    }

    pub fn resolved_relative(&mut self, project: &Project, scene: &Path) -> Result<()> {
        self.report.project.clone_from(&project.root);
        scene.clone_into(&mut self.report.scene);
        if self.requested() && !project.manifest.matches(ENGINE_VERSION, BUILD_ID) {
            return Err(ProjectError::new("VersionMismatch", format!("requires {} {:?}; running {ENGINE_VERSION} [{BUILD_ID}]", project.manifest.engine_version, project.manifest.engine_build)));
        }
        Ok(())
    }

    pub fn acquire_project_activity(&mut self, root: &Path) -> Result<()> {
        if self.activity.is_none() {
            self.activity = Some(SharedProjectLock::acquire(root, self.report.role.into(), "Run")?);
        }
        Ok(())
    }

    fn check_activity(&self) -> Result<()> {
        if self.requested() && self.activity.is_none() {
            return Err(ProjectError::new("InvalidLaunchReceipt", "Ready requires a project activity lock"));
        }
        Ok(())
    }

    fn ack_timeout() -> Option<Duration> {
        std::env::var_os(HUB_READY_ACK).is_some_and(|value| value == "1").then_some(Duration::from_secs(30))
    }

    /// One-shot commands must keep the project lock until Hub has observed the receipt.
    pub fn ready(&mut self) -> Result<()> {
        if !self.requested() { return Ok(()); }
        self.check_activity()?;
        Self::publish_ready(&mut self.path, &mut self.report, Self::ack_timeout())
    }

    /// Publish once after Present. Only a failed handshake needs to wake the event loop.
    pub fn window_ready(&mut self, on_error: impl FnOnce() + Send + 'static) -> Result<()> {
        self.start_window_ready(Self::ack_timeout(), on_error)
    }

    fn start_window_ready(&mut self, timeout: Option<Duration>, on_error: impl FnOnce() + Send + 'static) -> Result<()> {
        let Some(destination) = &self.path else { return Ok(()); };
        self.check_activity()?;
        let mut path = self.path.clone();
        let mut report = self.report.clone();
        let worker = std::thread::Builder::new().name("hub-ready".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Self::publish_ready(&mut path, &mut report, timeout)))
                .unwrap_or_else(|_| Err(ProjectError::new("WriteFailed", "Hub Ready worker panicked")));
            if result.is_err() { on_error(); }
            (path, result)
        }).map_err(|err| ProjectError::at("WriteFailed", destination, err))?;
        self.pending = Some(worker);
        self.path = None;
        Ok(())
    }

    /// Call after run_app, including a close immediately after the first Present.
    pub fn finish_window(&mut self, window: Result<()>) -> Result<()> {
        let ready = self.pending.take().map_or(Ok(()), |worker| {
            let (path, result) = worker.join().map_err(|_| ProjectError::new("WriteFailed", "Hub Ready worker stopped unexpectedly"))?;
            self.path = path;
            result
        });
        let result = window.and(ready);
        if let Err(error) = &result && let Err(report_error) = self.failed(error) { eprintln!("{report_error}"); }
        result
    }

    pub fn failed(&mut self, error: &ProjectError) -> Result<()> {
        let Some(path) = &self.path else { return Ok(()); };
        self.report.status = LaunchStatus::Failed;
        self.report.error_code = Some(error.code.clone());
        self.report.message = Some(error.message.clone());
        atomic_ron(path, &self.report, false)?;
        self.path = None;
        Ok(())
    }

    fn publish_ready(path: &mut Option<PathBuf>, report: &mut LaunchReport, timeout: Option<Duration>) -> Result<()> {
        let Some(destination) = path.as_ref() else { return Ok(()); };
        report.status = LaunchStatus::Ready;
        report.error_code = None;
        report.message = None;
        let parent = destination.parent().ok_or_else(|| ProjectError::at("WriteFailed", destination, "missing receipt directory"))?;
        let stage = crate::StagingDir::new(parent)?;
        let temporary = stage.path().join("data.ron");
        let text = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::default())
            .map_err(|err| ProjectError::at("WriteFailed", destination, err))?;
        std::fs::write(&temporary, text).and_then(|()| crate::rename_exclusive(&temporary, destination))
            .map_err(|err| ProjectError::at("WriteFailed", destination, err))?;
        let ack = timeout.map(|limit| (destination.with_extension(HUB_READY_ACK_EXTENSION), limit));
        *path = None;
        drop(stage);
        if let Some((ack, limit)) = ack {
            let deadline = Instant::now() + limit;
            while !ack.is_file() {
                if Instant::now() >= deadline {
                    return Err(ProjectError::at("StartupTimeout", &ack, "Hub did not acknowledge Ready"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::{StagingDir, active_lock::{CacheLockState, ExclusiveProjectLock, probe_active_sessions}};
    use std::fs;

    #[test]
    fn window_ready_needs_a_receipt_and_activity_before_spawning() {
        let unused = || panic!("no handshake should have started");
        let mut direct = StartupReporter::new(None, Role::Editor, Path::new("."), None).unwrap();
        direct.window_ready(unused).unwrap();
        assert!(direct.pending.is_none());
        direct.finish_window(Ok(())).unwrap();

        let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
        let receipt = fixture.path().join("result.ron");
        let mut hub = StartupReporter::new(Some(receipt.clone()), Role::Player, fixture.path(), None).unwrap();
        let err = hub.window_ready(unused).unwrap_err();
        assert_eq!(err.code, "InvalidLaunchReceipt");
        assert!(hub.requested() && hub.pending.is_none());
        assert_eq!(hub.finish_window(Err(err)).unwrap_err().code, "InvalidLaunchReceipt");
        let report: LaunchReport = ron::from_str(&fs::read_to_string(receipt).unwrap()).unwrap();
        assert_eq!(report.status, LaunchStatus::Failed);
        assert_eq!(report.error_code.as_deref(), Some("InvalidLaunchReceipt"));
    }

    #[test]
    fn window_ready_returns_before_ack_and_waits_on_early_close() {
        for role in [Role::Editor, Role::Player] {
            let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
            let root = fixture.path().canonicalize().unwrap();
            let receipt = root.join("result.ron");
            let mut reporter = StartupReporter::new(Some(receipt.clone()), role, &root, None).unwrap();
            reporter.acquire_project_activity(&root).unwrap();
            reporter.start_window_ready(Some(Duration::from_secs(5)), || panic!("unexpected failure")).unwrap();
            assert!(!reporter.requested());
            reporter.window_ready(|| panic!("duplicate worker")).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while !receipt.is_file() && Instant::now() < deadline { std::thread::sleep(Duration::from_millis(1)); }
            let report: LaunchReport = ron::from_str(&fs::read_to_string(&receipt).unwrap()).unwrap();
            assert_eq!((report.role, report.status), (role, LaunchStatus::Ready));
            assert!(!reporter.pending.as_ref().unwrap().is_finished());
            let close = std::thread::spawn(move || reporter.finish_window(Ok(())));
            let maintenance = || ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Clean", None);
            assert_eq!(maintenance().err().unwrap().code, "CacheInUse");
            fs::write(receipt.with_extension(HUB_READY_ACK_EXTENSION), []).unwrap();
            close.join().unwrap().unwrap();
            assert!(maintenance().is_ok());
        }
    }

    #[test]
    fn window_ack_timeout_notifies_once_without_overwriting_ready() {
        let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let receipt = root.join("result.ron");
        let mut reporter = StartupReporter::new(Some(receipt.clone()), Role::Editor, &root, None).unwrap();
        reporter.acquire_project_activity(&root).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        reporter.start_window_ready(Some(Duration::ZERO), move || tx.send(()).unwrap()).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let ready = fs::read_to_string(&receipt).unwrap();
        assert_eq!(reporter.finish_window(Ok(())).unwrap_err().code, "StartupTimeout");
        assert!(!reporter.requested());
        assert_eq!(ron::from_str::<LaunchReport>(&ready).unwrap().status, LaunchStatus::Ready);
        assert_eq!(fs::read_to_string(receipt).unwrap(), ready);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn window_publication_failure_restores_path_and_preserves_first_error() {
        let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let receipt = root.join("result.ron");
        let mut reporter = StartupReporter::new(Some(receipt.clone()), Role::Player, &root, None).unwrap();
        reporter.acquire_project_activity(&root).unwrap();
        fs::write(&receipt, "previous").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        reporter.start_window_ready(None, move || tx.send(()).unwrap()).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(fs::read_to_string(&receipt).unwrap(), "previous");
        fs::remove_file(&receipt).unwrap();
        let window_error = ProjectError::new("GraphicsInitFailed", "window closed");
        assert_eq!(reporter.finish_window(Err(window_error)).unwrap_err().code, "GraphicsInitFailed");
        let failed: LaunchReport = ron::from_str(&fs::read_to_string(receipt).unwrap()).unwrap();
        assert_eq!(failed.status, LaunchStatus::Failed);
        assert_eq!(failed.error_code.as_deref(), Some("GraphicsInitFailed"));
    }

    #[cfg(windows)]
    #[test]
    fn startup_receipt_preserves_unc_share_and_unicode_without_verbatim_prefix() {
        let canonical = Path::new(r"\\?\UNC\srv\共享 工程\项目 (甲)");
        let scene = Path::new(r"assets\scenes\启动 场景.mscene.ron");
        let report = LaunchReport {
            schema_version: SCHEMA_VERSION, pid: 17, role: Role::Player, engine_version: ENGINE_VERSION.into(), build_id: BUILD_ID.into(),
            project: canonical.into(), scene: scene.into(), status: LaunchStatus::Ready, error_code: None, message: None,
        };
        let raw = ron::to_string(&report).unwrap();
        assert!(!raw.contains(r"\\?\\"));
        let decoded: LaunchReport = ron::from_str(&raw).unwrap();
        assert_eq!(decoded.project, Path::new(r"\\srv\共享 工程\项目 (甲)"));
        assert!(decoded.matches_paths(canonical, scene));
        assert!(report.matches_paths(canonical, scene));
        assert!(!decoded.matches_paths(Path::new(r"\\?\UNC\srv\其他 共享\项目 (甲)"), scene));
        assert!(!decoded.matches_paths(canonical, Path::new(r"assets\scenes\其他 场景.mscene.ron")));
    }

    #[test]
    fn ready_keeps_existing_receipt_and_cleans_staging_before_retry() {
        let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let parent = root.join("launch attempt ".repeat(10) + "data").join("状态".repeat(40));
        fs::create_dir_all(&parent).unwrap();
        let receipt = parent.join("result.ron");
        let mut reporter = StartupReporter::new(Some(receipt.clone()), Role::Editor, &root, None).unwrap();
        reporter.acquire_project_activity(&root).unwrap();
        fs::write(&receipt, "previous attempt").unwrap();
        assert_eq!(reporter.ready().unwrap_err().code, "WriteFailed");
        assert!(reporter.requested());
        assert_eq!(fs::read_to_string(&receipt).unwrap(), "previous attempt");
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
        fs::remove_file(&receipt).unwrap();
        reporter.ready().unwrap();
        assert!(!reporter.requested());
        let ready = fs::read_to_string(&receipt).unwrap();
        let report: LaunchReport = ron::from_str(&ready).unwrap();
        assert_eq!((report.pid, report.role, report.status), (std::process::id(), Role::Editor, LaunchStatus::Ready));
        reporter.failed(&ProjectError::new("Late", "already running")).unwrap();
        assert_eq!(fs::read_to_string(receipt).unwrap(), ready);
        assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
    }

    #[test]
    fn startup_activity_survives_ready_for_both_runtime_roles() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/hub-project-cache/subtask_3024a5fd");
        fs::create_dir_all(&base).unwrap();
        let fixture = StagingDir::new(&base).unwrap();
        let root = fixture.path().canonicalize().unwrap();
        for role in [Role::Editor, Role::Player] {
            let receipt = root.join(format!("{}.ron", role.flag()));
            let mut reporter = StartupReporter::new(Some(receipt.clone()), role, &root, Some(Path::new("Main.mscene.ron"))).unwrap();
            assert_eq!(reporter.ready().unwrap_err().code, "InvalidLaunchReceipt");
            reporter.acquire_project_activity(&root).unwrap();
            reporter.ready().unwrap();
            let raw = fs::read_to_string(receipt).unwrap();
            let report: LaunchReport = ron::from_str(&raw).unwrap();
            assert_eq!(report.project, to_display_path(&root));
            assert!(report.matches_paths(&root, Path::new("Main.mscene.ron")));
            #[cfg(windows)]
            assert!(!raw.contains(r"\\?\\"));
            let (state, holders) = probe_active_sessions(&root).unwrap();
            assert_eq!(state, CacheLockState::ActiveShared);
            assert_eq!(holders.len(), 1);
            assert_eq!((holders[0].pid, holders[0].role), (report.pid, role.into()));
            assert_eq!(report.status, LaunchStatus::Ready);
            let maintenance = || ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Clean", None);
            assert_eq!(maintenance().err().unwrap().code, "CacheInUse");
            drop(reporter);
            assert!(maintenance().is_ok());
        }
    }
}
