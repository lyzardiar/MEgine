use crate::{BUILD_ID, ENGINE_VERSION, SCHEMA_VERSION, active_lock::ActiveRole};
#[cfg(not(target_arch = "wasm32"))]
use crate::{Project, ProjectError, Result, SceneLocation, active_lock::SharedProjectLock, atomic_ron};
use crate::cache_paths::to_display_path;
use serde::{Deserialize, Serialize, Serializer};
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
pub struct StartupReporter {
    path: Option<PathBuf>,
    report: LaunchReport,
    activity: Option<SharedProjectLock>,
}

#[cfg(not(target_arch = "wasm32"))]
impl StartupReporter {
    pub fn new(path: Option<PathBuf>, role: Role, project: &Path, scene: Option<&Path>) -> Result<Self> {
        if let Some(path) = &path && !path.is_absolute() {
            return Err(ProjectError::at("InvalidArgument", path, "--hub-result requires an absolute path"));
        }
        let project = if path.is_some() { project.canonicalize().unwrap_or_else(|_| project.into()) } else { project.into() };
        Ok(Self {
            path,
            activity: None,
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
        self.report.project.clone_from(&project.root);
        self.report.scene.clone_from(&scene.relative);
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

    pub fn ready(&mut self) -> Result<()> {
        if self.requested() && self.activity.is_none() {
            return Err(ProjectError::new("InvalidLaunchReceipt", "Ready requires a project activity lock"));
        }
        let ack = self.path.as_ref().filter(|_| std::env::var_os(HUB_READY_ACK).is_some_and(|value| value == "1"))
            .map(|receipt| receipt.with_extension(HUB_READY_ACK_EXTENSION));
        self.publish(None)?;
        if let Some(ack) = ack {
            // Keep the activity lock alive until Hub observes Ready, even for a one-shot headless run.
            let deadline = Instant::now() + Duration::from_secs(30);
            while !ack.is_file() {
                if Instant::now() >= deadline {
                    return Err(ProjectError::at("StartupTimeout", &ack, "Hub did not acknowledge Ready"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(())
    }

    pub fn failed(&mut self, error: &ProjectError) -> Result<()> { self.publish(Some(error)) }

    fn publish(&mut self, error: Option<&ProjectError>) -> Result<()> {
        let Some(path) = &self.path else { return Ok(()); };
        if let Some(error) = error {
            self.report.status = LaunchStatus::Failed;
            self.report.error_code = Some(error.code.clone());
            self.report.message = Some(error.message.clone());
            atomic_ron(path, &self.report, false)?;
        } else {
            self.report.status = LaunchStatus::Ready;
            self.report.error_code = None;
            self.report.message = None;
            // Ready is a live handshake. Publish the complete file without making the first frame wait for a disk flush.
            let parent = path.parent().ok_or_else(|| ProjectError::at("WriteFailed", path, "missing receipt directory"))?;
            let stage = crate::StagingDir::new(parent)?;
            let temporary = stage.path().join("data.ron");
            let text = ron::ser::to_string_pretty(&self.report, ron::ser::PrettyConfig::default())
                .map_err(|err| ProjectError::at("WriteFailed", path, err))?;
            std::fs::write(&temporary, text).and_then(|()| crate::rename_exclusive(&temporary, path))
                .map_err(|err| ProjectError::at("WriteFailed", path, err))?;
        }
        self.path = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StagingDir, active_lock::{CacheLockState, ExclusiveProjectLock, probe_active_sessions}};
    use std::fs;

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
