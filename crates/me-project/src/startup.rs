use crate::{BUILD_ID, ENGINE_VERSION, SCHEMA_VERSION};
#[cfg(not(target_arch = "wasm32"))]
use crate::{Project, ProjectError, Result, SceneLocation, atomic_ron};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    pub project: PathBuf,
    pub scene: PathBuf,
    pub status: LaunchStatus,
    pub error_code: Option<String>,
    pub message: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct StartupReporter {
    path: Option<PathBuf>,
    report: LaunchReport,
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

    pub fn ready(&mut self) -> Result<()> { self.publish(None) }

    pub fn failed(&mut self, error: &ProjectError) -> Result<()> { self.publish(Some(error)) }

    fn publish(&mut self, error: Option<&ProjectError>) -> Result<()> {
        let Some(path) = &self.path else { return Ok(()); };
        if let Some(error) = error {
            self.report.status = LaunchStatus::Failed;
            self.report.error_code = Some(error.code.clone());
            self.report.message = Some(error.message.clone());
        } else {
            self.report.status = LaunchStatus::Ready;
            self.report.error_code = None;
            self.report.message = None;
        }
        atomic_ron(path, &self.report, false)?;
        self.path = None;
        Ok(())
    }
}
