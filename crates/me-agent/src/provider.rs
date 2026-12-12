//! Multi-provider model registry (OpenAI, Anthropic, Gemini, DeepSeek, Ollama, Built-in Engine)
//! and built-in deterministic offline planner for natural-language & slash-command execution.

use crate::session::AgentMode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProviderKind {
    BuiltInEngine,
    OpenAi,
    Anthropic,
    Gemini,
    DeepSeek,
    Ollama,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    pub display_name: String,
    pub provider: ProviderKind,
    pub context_window: u32,
    pub supports_tools: bool,
    pub supports_vision: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    pub api_key_env: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderRegistry {
    pub providers: Vec<ProviderConfig>,
    pub models: Vec<ModelDescriptor>,
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self {
            providers: vec![
                ProviderConfig {
                    kind: ProviderKind::BuiltInEngine,
                    name: "MEngine Built-in Agent".into(),
                    base_url: "local://mengine-agent".into(),
                    api_key_env: String::new(),
                    enabled: true,
                },
                ProviderConfig {
                    kind: ProviderKind::OpenAi,
                    name: "OpenAI".into(),
                    base_url: "https://api.openai.com/v1".into(),
                    api_key_env: "OPENAI_API_KEY".into(),
                    enabled: true,
                },
                ProviderConfig {
                    kind: ProviderKind::Anthropic,
                    name: "Anthropic".into(),
                    base_url: "https://api.anthropic.com/v1".into(),
                    api_key_env: "ANTHROPIC_API_KEY".into(),
                    enabled: true,
                },
                ProviderConfig {
                    kind: ProviderKind::Gemini,
                    name: "Google Gemini".into(),
                    base_url: "https://generativelanguage.googleapis.com/v1beta".into(),
                    api_key_env: "GEMINI_API_KEY".into(),
                    enabled: true,
                },
                ProviderConfig {
                    kind: ProviderKind::DeepSeek,
                    name: "DeepSeek".into(),
                    base_url: "https://api.deepseek.com/v1".into(),
                    api_key_env: "DEEPSEEK_API_KEY".into(),
                    enabled: true,
                },
                ProviderConfig {
                    kind: ProviderKind::Ollama,
                    name: "Ollama (Local)".into(),
                    base_url: "http://127.0.0.1:11434/v1".into(),
                    api_key_env: String::new(),
                    enabled: true,
                },
            ],
            models: vec![
                ModelDescriptor {
                    id: "mengine/local-agent".into(),
                    display_name: "MEngine Local Agent".into(),
                    provider: ProviderKind::BuiltInEngine,
                    context_window: 128_000,
                    supports_tools: true,
                    supports_vision: true,
                },
                ModelDescriptor {
                    id: "claude-sonnet-4".into(),
                    display_name: "Claude Sonnet 4".into(),
                    provider: ProviderKind::Anthropic,
                    context_window: 200_000,
                    supports_tools: true,
                    supports_vision: true,
                },
                ModelDescriptor {
                    id: "gpt-4.1".into(),
                    display_name: "GPT-4.1".into(),
                    provider: ProviderKind::OpenAi,
                    context_window: 1_000_000,
                    supports_tools: true,
                    supports_vision: true,
                },
                ModelDescriptor {
                    id: "gemini-2.5-pro".into(),
                    display_name: "Gemini 2.5 Pro".into(),
                    provider: ProviderKind::Gemini,
                    context_window: 1_000_000,
                    supports_tools: true,
                    supports_vision: true,
                },
                ModelDescriptor {
                    id: "deepseek-chat".into(),
                    display_name: "DeepSeek V3".into(),
                    provider: ProviderKind::DeepSeek,
                    context_window: 128_000,
                    supports_tools: true,
                    supports_vision: false,
                },
                ModelDescriptor {
                    id: "ollama/qwen2.5-coder:14b".into(),
                    display_name: "Qwen 2.5 Coder 14B (Local)".into(),
                    provider: ProviderKind::Ollama,
                    context_window: 32_768,
                    supports_tools: true,
                    supports_vision: false,
                },
            ],
        }
    }
}

impl ProviderRegistry {
    pub fn find_model(&self, id: &str) -> Option<&ModelDescriptor> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn next_model_id(&self, current: &str) -> String {
        if self.models.is_empty() {
            return current.to_string();
        }
        let idx = self
            .models
            .iter()
            .position(|m| m.id == current)
            .map(|i| (i + 1) % self.models.len())
            .unwrap_or(0);
        self.models[idx].id.clone()
    }
}

#[derive(Clone, Debug)]
pub struct PlannedToolStep {
    pub thought: String,
    pub tool_name: String,
    pub arguments: Value,
}

#[derive(Clone, Debug)]
pub struct AgentPlan {
    pub summary: String,
    pub steps: Vec<PlannedToolStep>,
}

/// Pluggable planning backend (built-in deterministic engine agent or external LLM adapter).
pub trait AgentPlanner: Send + Sync {
    fn uses_context_snapshot(&self) -> bool { true }
    fn plan(&self, prompt: &str, mode: AgentMode, context_snapshot: &Value) -> AgentPlan;
}

/// Zero-API-key deterministic engine planner supporting slash commands and CN/EN intents.
pub struct BuiltInEnginePlanner;

impl AgentPlanner for BuiltInEnginePlanner {
    fn uses_context_snapshot(&self) -> bool { false }

    fn plan(&self, prompt: &str, mode: AgentMode, _context_snapshot: &Value) -> AgentPlan {
        let lower = prompt.trim().to_ascii_lowercase();
        let mut steps = Vec::new();

        if lower.starts_with("/undo") || lower.contains("撤销") || lower.contains("rollback") {
            steps.push(PlannedToolStep {
                thought: "Rolling back latest transaction via unified TransactionLog".into(),
                tool_name: "tx.rollback".into(),
                arguments: json!({}),
            });
            return AgentPlan {
                summary: "Requested undo of the latest scene transaction.".into(),
                steps,
            };
        }

        if lower.starts_with("/perf") || lower.contains("性能") || lower.contains("fps") || lower.contains("profile") {
            steps.push(PlannedToolStep {
                thought: "Collecting engine profiler and draw-call snapshot".into(),
                tool_name: "profile.snapshot".into(),
                arguments: json!({}),
            });
            steps.push(PlannedToolStep {
                thought: "Querying active scene entities".into(),
                tool_name: "world.query".into(),
                arguments: json!({}),
            });
            return AgentPlan {
                summary: "Requested performance metrics and active entity counts.".into(),
                steps,
            };
        }

        if lower.starts_with("/capture") || lower.contains("截屏") || lower.contains("screenshot") || lower.contains("render") {
            steps.push(PlannedToolStep {
                thought: "Capturing deterministic offscreen Lit frame".into(),
                tool_name: "render.capture".into(),
                arguments: json!({ "width": 320, "height": 180, "mode": "Lit" }),
            });
            return AgentPlan {
                summary: "Requested local offscreen render statistics.".into(),
                steps,
            };
        }

        if lower.starts_with("/spawn")
            || lower.contains("创建")
            || lower.contains("生成")
            || lower.contains("spawn")
            || lower.contains("add cube")
            || lower.contains("add sphere")
        {
            let is_sphere = lower.contains("球") || lower.contains("sphere");
            let mesh_id = if is_sphere { 1 } else { 0 };
            let name = if lower.contains("tower") || lower.contains("塔") {
                "AgentTower"
            } else if is_sphere {
                "AgentSphere"
            } else {
                "AgentCube"
            };
            let color = if lower.contains("红") || lower.contains("red") {
                [0.92, 0.25, 0.22, 1.0]
            } else if lower.contains("蓝") || lower.contains("blue") {
                [0.24, 0.56, 0.94, 1.0]
            } else if lower.contains("绿") || lower.contains("green") {
                [0.22, 0.80, 0.45, 1.0]
            } else {
                [0.88, 0.68, 0.28, 1.0]
            };

            steps.push(PlannedToolStep {
                thought: format!("Spawning `{name}` via atomic TransactionBatch"),
                tool_name: "tx.apply".into(),
                arguments: json!({
                    "label": format!("agent_spawn_{name}"),
                    "ops": [{
                        "Spawn": {
                            "name": name,
                            "tag": "AgentProp",
                            "translation": [1.5, 2.0, 0.0],
                            "rotation": [0.0, 0.0, 0.0, 1.0],
                            "scale": [1.0, 1.0, 1.0],
                            "mesh": [mesh_id, color, 0.25, 0.35, 0],
                            "point_light": null
                        }
                    }]
                }),
            });
            if lower.contains("贴地") || lower.contains("snap") || lower.contains("ground") {
                steps.push(PlannedToolStep {
                    thought: format!("Snapping `{name}` cleanly onto surface below"),
                    tool_name: "spatial.ground_snap".into(),
                    arguments: json!({ "previousSpawn": true, "halfHeight": 0.5 }),
                });
            }
            steps.push(PlannedToolStep {
                thought: "Verifying updated entity list".into(),
                tool_name: "world.query".into(),
                arguments: json!({}),
            });
            let mode_note = if mode == AgentMode::Ask || mode == AgentMode::Plan {
                " (read-only mode active)"
            } else {
                ""
            };
            return AgentPlan {
                summary: format!("Planned spawn of `{name}`{mode_note}."),
                steps,
            };
        }

        if lower.starts_with("/schema") || lower.contains("schema") || lower.contains("组件") {
            steps.push(PlannedToolStep {
                thought: "Listing registered reflected ECS component schemas".into(),
                tool_name: "schema.list".into(),
                arguments: json!({}),
            });
            return AgentPlan {
                summary: "Requested registered component schemas.".into(),
                steps,
            };
        }

        // Default read-only inspection across scene + profiler
        steps.push(PlannedToolStep {
            thought: "Inspecting active scene entities and transforms".into(),
            tool_name: "world.query".into(),
            arguments: json!({}),
        });
        steps.push(PlannedToolStep {
            thought: "Reading frame and transaction telemetry".into(),
            tool_name: "profile.snapshot".into(),
            arguments: json!({}),
        });
        AgentPlan {
            summary: "No recognized command. Requested a read-only scene and performance summary.".into(),
            steps,
        }
    }
}
