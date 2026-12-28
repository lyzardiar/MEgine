//! MEngine v2 Layer-4 Headless-First AI-Native Control Plane (`me-agent`).
//!
//! - Zero dependency on `me-ui` or `me-editor`: runs identically in headless CLI (`agent-serve`)
//!   and inside the native editor's Copilot panel.
//! - Exposes `ToolProvider` so `me-ui` / `me-editor` register `ui.*` automation tools cleanly.
//! - Enforces 4-tier capability sandbox (`ReadOnly`, `SceneMutate`, `AssetWrite`, `Exec` off by default).

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub mod code_chat;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub mod mcp;
#[cfg(not(target_arch = "wasm32"))]
pub mod orchestrator;
pub mod provider;
pub mod session;
pub mod steering;
pub mod tools;

#[cfg(not(target_arch = "wasm32"))]
pub use orchestrator::{AgentOrchestrator, StepOutcome};
pub use provider::{
    AgentPlan, AgentPlanner, BuiltInEnginePlanner, ModelDescriptor, PlannedToolStep,
    ProviderConfig, ProviderKind, ProviderRegistry,
};
pub use session::{
    AgentMode, AgentSession, AgentSessionStore, ChatTurn, ContextAttachment, ToolCallRecord,
    ToolCallStatus, TurnRole,
};
pub use steering::{AgentRunState, PendingSteer, SteerQueue};

use me_app::App;
use me_render::SceneRenderer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum PermissionLevel {
    ReadOnly = 0,
    SceneMutate = 1,
    AssetWrite = 2,
    Exec = 3,
}

#[derive(Clone, Debug)]
pub struct AgentSandboxConfig {
    pub max_permission: PermissionLevel,
    pub bind_addr: String, // Always 127.0.0.1:<port>
    pub bearer_token: String,
    pub allowed_origins: Vec<String>,
}

impl Default for AgentSandboxConfig {
    fn default() -> Self {
        Self {
            // `Exec` is disabled by default; SceneMutate is safe because every edit is Undo-protected.
            max_permission: PermissionLevel::SceneMutate,
            bind_addr: "127.0.0.1:0".to_owned(),
            bearer_token: "me-dev-token".to_owned(),
            allowed_origins: vec![
                "http://127.0.0.1".to_owned(),
                "http://localhost".to_owned(),
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub permission: PermissionLevel,
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("permission denied: tool `{tool}` requires {required:?}, sandbox allows up to {allowed:?}")]
    PermissionDenied {
        tool: String,
        required: PermissionLevel,
        allowed: PermissionLevel,
    },
    #[error("unknown tool: `{0}`")]
    UnknownTool(String),
    #[error("invalid parameters: {0}")]
    InvalidParams(String),
    #[error("execution error: {0}")]
    Execution(String),
}

/// Mutable runtime context passed to tool invocations.
pub struct AgentHost<'a> {
    pub app: &'a mut App,
    pub renderer: Option<&'a mut SceneRenderer>,
}

/// Extension hook allowing `me-ui`, `me-editor`, or external `plugins/*` to expose tools
/// (such as AccessKit-backed `ui.*` automation tools) without `me-agent` depending on them.
pub trait ToolProvider: Send + Sync {
    fn namespace(&self) -> &str;
    fn specs(&self) -> Vec<ToolSpec>;
    fn invoke(
        &self,
        tool_name: &str,
        params: Value,
        host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError>;
}

pub struct AgentKernel {
    pub sandbox: AgentSandboxConfig,
    providers: Vec<Box<dyn ToolProvider>>,
}

impl AgentKernel {
    pub fn new(sandbox: AgentSandboxConfig) -> Self {
        let mut kernel = Self {
            sandbox,
            providers: Vec::new(),
        };
        kernel.register_provider(Box::new(tools::CoreEngineToolProvider));
        kernel
    }

    pub fn register_provider(&mut self, provider: Box<dyn ToolProvider>) {
        self.providers.push(provider);
    }

    pub fn list_tools(&self) -> Vec<ToolSpec> {
        self.providers.iter().flat_map(|p| p.specs()).collect()
    }

    pub fn dispatch(
        &self,
        tool_name: &str,
        params: Value,
        host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError> {
        self.dispatch_with_permission(tool_name, params, host, self.sandbox.max_permission)
    }

    pub(crate) fn dispatch_with_permission(&self, tool_name: &str, params: Value, host: &mut AgentHost<'_>, allowed: PermissionLevel) -> Result<Value, AgentError> {
        let allowed = self.sandbox.max_permission.min(allowed);
        for provider in &self.providers {
            if let Some(spec) = provider.specs().into_iter().find(|s| s.name == tool_name) {
                if spec.permission > allowed {
                    return Err(AgentError::PermissionDenied {
                        tool: tool_name.to_owned(),
                        required: spec.permission,
                        allowed,
                    });
                }
                return provider.invoke(tool_name, params, host);
            }
        }
        Err(AgentError::UnknownTool(tool_name.to_owned()))
    }
}
