//! Multi-session VS Code-style Agent state, mode/permission mapping, context attachment chips,
//! tool call cards, per-turn transaction checkpoints, and JSON persistence.

use crate::PermissionLevel;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_STORED_SESSIONS: usize = 40;

/// Interaction modes matching VS Code Copilot Chat (`Ask`, `Plan`, `Edit`, `Agent`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum AgentMode {
    Ask,
    Plan,
    Edit,
    #[default]
    Agent,
}

impl AgentMode {
    pub const ALL: [Self; 4] = [Self::Agent, Self::Ask, Self::Edit, Self::Plan];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Plan => "Plan",
            Self::Edit => "Edit",
            Self::Agent => "Agent",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Agent => Self::Ask,
            Self::Ask => Self::Edit,
            Self::Edit => Self::Plan,
            Self::Plan => Self::Agent,
        }
    }

    /// Maximum sandbox permission granted by this UI mode.
    pub fn max_permission(self) -> PermissionLevel {
        match self {
            Self::Ask | Self::Plan => PermissionLevel::ReadOnly,
            Self::Edit | Self::Agent => PermissionLevel::SceneMutate,
        }
    }
}

/// Context attachment chip shown above the chat composer (`+ lib.rs`, `#HeroSphere`, `#Viewport`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ContextAttachment {
    ActiveScene,
    Entity { name: String, entity_bits: u64 },
    File { path: String },
    Viewport,
    Profiler,
    UiTree,
}

impl ContextAttachment {
    pub fn chip_label(&self) -> String {
        match self {
            Self::ActiveScene => "Scene".into(),
            Self::Entity { name, .. } => name.clone(),
            Self::File { path } => Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(path)
                .to_string(),
            Self::Viewport => "Viewport".into(),
            Self::Profiler => "Profiler".into(),
            Self::UiTree => "UI Tree".into(),
        }
    }

    pub fn icon_badge(&self) -> &'static str {
        match self {
            Self::ActiveScene => "SCN",
            Self::Entity { .. } => "ENT",
            Self::File { .. } => "RS",
            Self::Viewport => "CAM",
            Self::Profiler => "PRF",
            Self::UiTree => "UI",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ToolCallStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Denied,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolCallRecord {
    pub call_id: u64,
    pub tool_name: String,
    pub args_summary: String,
    pub status: ToolCallStatus,
    pub duration_ms: f32,
    pub result_summary: String,
    pub tx_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TurnRole {
    User,
    Assistant,
    Steer,
    System,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatTurn {
    pub id: u64,
    pub role: TurnRole,
    pub content: String,
    pub attachments: Vec<ContextAttachment>,
    pub tool_calls: Vec<ToolCallRecord>,
    /// Depth of `me_scene::TransactionLog` before this turn started (enables 1-click turn Undo).
    pub checkpoint_tx_depth: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: String,
    pub title: String,
    pub mode: AgentMode,
    pub model_id: String,
    pub attachments: Vec<ContextAttachment>,
    pub turns: Vec<ChatTurn>,
    pub pinned: bool,
    next_turn_id: u64,
}

impl AgentSession {
    pub fn new(id: impl Into<String>, model_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: "New Chat".into(),
            mode: AgentMode::Agent,
            model_id: model_id.into(),
            attachments: Vec::new(),
            turns: Vec::new(),
            pinned: false,
            next_turn_id: 1,
        }
    }

    pub fn attach(&mut self, item: ContextAttachment) {
        if !self.attachments.contains(&item) {
            self.attachments.push(item);
        }
    }

    pub fn detach(&mut self, index: usize) {
        if index < self.attachments.len() {
            self.attachments.remove(index);
        }
    }

    pub fn push_turn(
        &mut self,
        role: TurnRole,
        content: impl Into<String>,
        attachments: Vec<ContextAttachment>,
        checkpoint_tx_depth: Option<usize>,
    ) -> u64 {
        let id = self.next_turn_id;
        self.next_turn_id += 1;
        let content = content.into();
        if role == TurnRole::User && self.title == "New Chat" && !content.trim().is_empty() {
            let trimmed: String = content.trim().chars().take(36).collect();
            self.title = trimmed;
        }
        self.turns.push(ChatTurn {
            id,
            role,
            content,
            attachments,
            tool_calls: Vec::new(),
            checkpoint_tx_depth,
        });
        id
    }

    pub fn turn_mut(&mut self, turn_id: u64) -> Option<&mut ChatTurn> {
        self.turns.iter_mut().find(|t| t.id == turn_id)
    }

    pub fn turn(&self, turn_id: u64) -> Option<&ChatTurn> {
        self.turns.iter().find(|t| t.id == turn_id)
    }
}

/// Manages persistent multi-session history (up to `MAX_STORED_SESSIONS` sessions).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentSessionStore {
    pub sessions: Vec<AgentSession>,
    pub active_id: String,
    next_seq: u64,
}

impl Default for AgentSessionStore {
    fn default() -> Self {
        let first = AgentSession::new("session-1", "mengine/local-agent");
        Self {
            active_id: first.id.clone(),
            sessions: vec![first],
            next_seq: 2,
        }
    }
}

impl AgentSessionStore {
    /// Native chat snapshots restore conversation text only. Check identifiers before
    /// handing deserialized records to active(), new_session(), or push_turn().
    pub fn validate_native_history(&self) -> bool {
        if self.sessions.is_empty() || self.sessions.len() > MAX_STORED_SESSIONS
            || self.next_seq > u64::from(u32::MAX)
            || !self.sessions.iter().any(|s| s.id == self.active_id)
        {
            return false;
        }
        let mut seen = std::collections::HashSet::new();
        self.sessions.iter().all(|session| {
            let Some(seq) = session.id.strip_prefix("session-").and_then(|s| s.parse::<u64>().ok()) else {
                return false;
            };
            if seq == 0 || seq >= self.next_seq || !seen.insert(seq)
                || session.id != format!("session-{seq}") || session.model_id != "mengine/local-agent"
                || session.next_turn_id == 0 || session.next_turn_id > u64::from(u32::MAX)
            {
                return false;
            }
            let mut previous = 0;
            session.turns.iter().all(|turn| {
                let valid = previous < turn.id && turn.id < session.next_turn_id;
                previous = turn.id;
                valid
            })
        })
    }

    pub fn new_session(&mut self, model_id: impl Into<String>) -> &mut AgentSession {
        let id = format!("session-{}", self.next_seq);
        self.next_seq += 1;
        let session = AgentSession::new(id.clone(), model_id);
        self.sessions.insert(0, session);
        self.active_id = id;
        while self.sessions.len() > MAX_STORED_SESSIONS {
            if let Some(pos) = self.sessions.iter().rposition(|s| !s.pinned && s.id != self.active_id) {
                self.sessions.remove(pos);
            } else {
                break;
            }
        }
        self.active_mut()
    }

    pub fn active(&self) -> &AgentSession {
        self.sessions
            .iter()
            .find(|s| s.id == self.active_id)
            .unwrap_or(&self.sessions[0])
    }

    pub fn active_mut(&mut self) -> &mut AgentSession {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == self.active_id) {
            &mut self.sessions[pos]
        } else {
            &mut self.sessions[0]
        }
    }

    pub fn switch_to(&mut self, id: &str) -> bool {
        if self.sessions.iter().any(|s| s.id == id) {
            self.active_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn delete_session(&mut self, id: &str) -> bool {
        if self.sessions.len() <= 1 {
            return false;
        }
        let Some(pos) = self.sessions.iter().position(|s| s.id == id) else {
            return false;
        };
        self.sessions.remove(pos);
        if self.active_id == id {
            self.active_id = self.sessions[0].id.clone();
        }
        true
    }

    pub fn search(&self, query: &str) -> Vec<&AgentSession> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.sessions.iter().collect();
        }
        self.sessions
            .iter()
            .filter(|s| {
                s.title.to_ascii_lowercase().contains(&q)
                    || s.turns
                        .iter()
                        .any(|t| t.content.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_json(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, body)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_json(path: &Path) -> Result<Self, std::io::Error> {
        let raw = std::fs::read_to_string(path)?;
        let mut store: Self = serde_json::from_str(&raw).map_err(std::io::Error::other)?;
        if store.sessions.is_empty() {
            return Ok(Self::default());
        }
        if !store.sessions.iter().any(|s| s.id == store.active_id) {
            store.active_id = store.sessions[0].id.clone();
        }
        Ok(store)
    }
}
