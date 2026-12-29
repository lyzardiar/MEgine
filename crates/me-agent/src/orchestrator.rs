//! VS Code-grade multi-turn Agent orchestrator combining:
//! - Multi-session history (`AgentSessionStore`)
//! - Context attachment resolution (`#file`, `#entity`, `#scene`, `#viewport`, `#profiler`)
//! - Mode-enforced sandbox permissions (`Ask`/`Plan` = ReadOnly, `Edit`/`Agent` = SceneMutate)
//! - FIFO mid-task steering queue (`SteerQueue`) consumed between active tool steps
//! - Per-turn checkpoint Undo via unified `me_scene::TransactionLog`.

use crate::provider::{AgentPlanner, BuiltInEnginePlanner, PlannedToolStep, ProviderRegistry};
use crate::session::{
    AgentMode, AgentSessionStore, ContextAttachment, ToolCallRecord, ToolCallStatus, TurnRole,
};
use crate::steering::{AgentRunState, SteerQueue};
use crate::{AgentError, AgentHost, AgentKernel, PermissionLevel};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, TransactionLog};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StepOutcome {
    Idle,
    ExecutedTool { tool_name: String, succeeded: bool },
    AppliedSteer { message: String },
    Completed,
    Cancelled,
}

/// High-level VS Code-style Agent controller shared by `me-editor` Copilot panel and headless CLI.
pub struct AgentOrchestrator {
    pub sessions: AgentSessionStore,
    pub providers: ProviderRegistry,
    pub steer_queue: SteerQueue,
    pub run_state: AgentRunState,
    planner: Box<dyn AgentPlanner>,
    pending_steps: VecDeque<PlannedToolStep>,
    active_assistant_turn: Option<u64>,
    run_context: Option<(String, AgentMode)>,
    previous_spawn: Option<u64>,
    next_call_id: u64,
}

impl Default for AgentOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentOrchestrator {
    pub fn new() -> Self {
        Self {
            sessions: AgentSessionStore::default(),
            providers: ProviderRegistry::default(),
            steer_queue: SteerQueue::default(),
            run_state: AgentRunState::Idle,
            planner: Box::new(BuiltInEnginePlanner),
            pending_steps: VecDeque::new(),
            active_assistant_turn: None,
            run_context: None,
            previous_spawn: None,
            next_call_id: 1,
        }
    }

    pub fn set_planner(&mut self, planner: Box<dyn AgentPlanner>) {
        self.planner = planner;
    }

    /// Stage a typed tool proposal on the existing user turn. Execution still goes through
    /// pending_scene_edits, the mode-specific sandbox, the normal tool log and scene Undo.
    #[cfg(not(target_os = "android"))]
    pub fn stage_scene_tool(&mut self, proposal: crate::code_chat::SceneProposal, tx_depth: usize) -> Result<(), String> {
        let session = self.sessions.active_mut();
        if self.run_state == AgentRunState::Running || session.mode != AgentMode::Agent
            || !session.turns.last().is_some_and(|turn| turn.role == TurnRole::User && turn.content.split_whitespace().next() == Some("/scene"))
        {
            return Err("Scene actions require a new /scene request in Agent mode.".into());
        }
        self.run_context = Some((session.id.clone(), session.mode));
        self.previous_spawn = None;
        self.active_assistant_turn = Some(session.push_turn(TurnRole::Assistant, &proposal.0.thought, Vec::new(), Some(tx_depth)));
        self.pending_steps = VecDeque::from([proposal.0]);
        self.run_state = AgentRunState::Running;
        Ok(())
    }

    /// Submit a prompt: if a run is currently active, enqueue into FIFO mid-task `SteerQueue`;
    /// otherwise start a new turn with a `TransactionLog` undo checkpoint and plan tool steps.
    pub fn submit_or_steer(
        &mut self,
        prompt: impl Into<String>,
        host: &mut AgentHost<'_>,
    ) -> u64 {
        let prompt = prompt.into();
        let attachments = self.sessions.active().attachments.clone();

        if self.run_state == AgentRunState::Running {
            return self.steer_queue.enqueue(prompt, attachments);
        }

        let tx_depth = host
            .app
            .world
            .get_resource::<TransactionLog>()
            .map(|log| log.undo_len())
            .unwrap_or(0);
        let mode = self.sessions.active().mode;
        let ctx_val = self.planner_context(&attachments, host);
        let plan = self.planner.plan(&prompt, mode, &ctx_val);

        let session = self.sessions.active_mut();
        self.run_context = Some((session.id.clone(), mode));
        self.previous_spawn = None;
        session.push_turn(TurnRole::User, prompt, attachments, Some(tx_depth));
        let assistant_id =
            session.push_turn(TurnRole::Assistant, plan.summary, Vec::new(), Some(tx_depth));

        self.pending_steps = VecDeque::from(plan.steps);
        self.active_assistant_turn = Some(assistant_id);
        self.run_state = if self.pending_steps.is_empty() {
            AgentRunState::Completed
        } else {
            AgentRunState::Running
        };
        assistant_id
    }

    fn planner_context(&self, attachments: &[ContextAttachment], host: &mut AgentHost<'_>) -> Value {
        if self.planner.uses_context_snapshot() { Self::resolve_attachments(attachments, host) } else { Value::Null }
    }

    pub fn pending_scene_edits(&self, kernel: &AgentKernel) -> Vec<&str> {
        let Some((_, mode)) = &self.run_context else { return Vec::new(); };
        let allowed = kernel.sandbox.max_permission.min(mode.max_permission());
        let specs = kernel.list_tools();
        self.pending_steps.iter().filter(|step| {
            specs.iter().find(|spec| spec.name == step.tool_name).is_some_and(|spec| {
                spec.permission == PermissionLevel::SceneMutate && spec.permission <= allowed
            })
        }).map(|step| step.thought.as_str()).collect()
    }

    /// Execute one step of the active Agent run (respecting mode permissions and FIFO steer queue).
    pub fn step_once(&mut self, kernel: &AgentKernel, host: &mut AgentHost<'_>) -> StepOutcome {
        if self.run_state == AgentRunState::Cancelled {
            return StepOutcome::Cancelled;
        }
        if self.run_state != AgentRunState::Running {
            return StepOutcome::Idle;
        }
        let current = self.sessions.active();
        let Some((_, mode)) = self.run_context.as_ref().filter(|(session, mode)| session == &current.id && *mode == current.mode) else {
            self.cancel_run();
            return StepOutcome::Cancelled;
        };
        let mode = *mode;

        if let Some(mut step) = self.pending_steps.pop_front() {
            let effective_perm = kernel.sandbox.max_permission.min(mode.max_permission());

            let call_id = self.next_call_id;
            self.next_call_id += 1;
            let t0 = Instant::now();

            let previous_spawn = self.previous_spawn.take();
            let result = (|| {
                if step.tool_name == "spatial.ground_snap" && step.arguments["previousSpawn"] == true {
                    if effective_perm < PermissionLevel::SceneMutate {
                        return Err(AgentError::PermissionDenied { tool: step.tool_name.clone(), required: PermissionLevel::SceneMutate, allowed: effective_perm });
                    }
                    let entity = previous_spawn.ok_or_else(|| AgentError::Execution("No entity was spawned by the preceding step.".into()))?;
                    step.arguments["entity"] = json!(entity);
                }
                kernel.dispatch_with_permission(&step.tool_name, step.arguments, host, effective_perm)
            })();
            let duration_ms = t0.elapsed().as_secs_f32() * 1000.0;

            let (status, result_summary, tx_id, succeeded) = match result {
                Ok(val) => {
                    if step.tool_name == "tx.apply" {
                        self.previous_spawn = val.get("spawned").and_then(Value::as_array)
                            .filter(|ids| ids.len() == 1).and_then(|ids| ids[0].as_u64());
                    }
                    let tx_id = val.get("txId").and_then(Value::as_u64);
                    let s = result_preview(val.to_string());
                    (ToolCallStatus::Succeeded, s, tx_id, true)
                }
                Err(error @ AgentError::PermissionDenied { .. }) => (
                    ToolCallStatus::Denied,
                    error.to_string(),
                    None,
                    false,
                ),
                Err(err) => (ToolCallStatus::Failed, err.to_string(), None, false),
            };

            if let Some(turn_id) = self.active_assistant_turn
                && let Some(turn) = self.sessions.active_mut().turn_mut(turn_id)
            {
                turn.tool_calls.push(ToolCallRecord {
                    call_id,
                    tool_name: step.tool_name.clone(),
                    args_summary: step.thought,
                    status,
                    duration_ms,
                    result_summary,
                    tx_id,
                });
            }

            return StepOutcome::ExecutedTool {
                tool_name: step.tool_name,
                succeeded,
            };
        }

        // Current plan finished — drain the next queued mid-task steer message in FIFO order!
        if let Some(steer) = self.steer_queue.dequeue_next() {
            let ctx_val = self.planner_context(&steer.attachments, host);
            let next_plan = self.planner.plan(&steer.message, mode, &ctx_val);
            let tx_depth = host
                .app
                .world
                .get_resource::<TransactionLog>()
                .map(|log| log.undo_len())
                .unwrap_or(0);

            let session = self.sessions.active_mut();
            session.push_turn(
                TurnRole::Steer,
                steer.message.clone(),
                steer.attachments,
                Some(tx_depth),
            );
            let assistant_id = session.push_turn(
                TurnRole::Assistant,
                next_plan.summary,
                Vec::new(),
                Some(tx_depth),
            );
            self.active_assistant_turn = Some(assistant_id);
            self.previous_spawn = None;
            self.pending_steps = VecDeque::from(next_plan.steps);
            return StepOutcome::AppliedSteer {
                message: steer.message,
            };
        }

        self.run_state = AgentRunState::Completed;
        StepOutcome::Completed
    }

    pub fn run_to_completion(
        &mut self,
        kernel: &AgentKernel,
        host: &mut AgentHost<'_>,
        max_steps: usize,
    ) -> usize {
        let mut steps = 0;
        while steps < max_steps && self.run_state == AgentRunState::Running {
            let outcome = self.step_once(kernel, host);
            steps += 1;
            if matches!(outcome, StepOutcome::Completed | StepOutcome::Cancelled | StepOutcome::Idle) {
                break;
            }
        }
        steps
    }

    pub fn cancel_run(&mut self) {
        self.pending_steps.clear();
        self.steer_queue.clear();
        self.run_context = None;
        self.previous_spawn = None;
        self.run_state = AgentRunState::Cancelled;
    }

    /// Roll back all `me_scene::TransactionLog` commits made during and after `turn_id`.
    pub fn undo_to_turn_checkpoint(
        &self,
        turn_id: u64,
        app: &mut App,
    ) -> Result<usize, AgentError> {
        let Some(turn) = self.sessions.active().turn(turn_id) else {
            return Err(AgentError::InvalidParams(format!("unknown turn {turn_id}")));
        };
        let Some(target_depth) = turn.checkpoint_tx_depth else {
            return Ok(0);
        };
        let mut undone = 0usize;
        loop {
            let cur_depth = app
                .world
                .get_resource::<TransactionLog>()
                .map(|l| l.undo_len())
                .unwrap_or(0);
            if cur_depth <= target_depth {
                break;
            }
            let Some(mut log) = app.world.remove_resource::<TransactionLog>() else {
                break;
            };
            let res = log.undo(&mut app.world);
            app.world.insert_resource(log);
            match res {
                Ok(_) => undone += 1,
                Err(e) => return Err(AgentError::Execution(e.to_string())),
            }
        }
        Ok(undone)
    }

    /// Resolve attached VS Code context chips (`#file`, `#entity`, `#scene`, `#profiler`) safely.
    pub fn resolve_attachments(
        attachments: &[ContextAttachment],
        host: &mut AgentHost<'_>,
    ) -> Value {
        let mut resolved = Vec::new();
        for item in attachments {
            match item {
                ContextAttachment::ActiveScene => {
                    let count = host.app.world.entities().len();
                    resolved.push(json!({ "kind": "scene", "entityCount": count }));
                }
                ContextAttachment::Entity { name, entity_bits } => {
                    let entity = Entity::from_bits(*entity_bits);
                    let pos = host
                        .app
                        .world
                        .get::<LocalTransform>(entity)
                        .map(|t| t.translation);
                    let actual_name = host
                        .app
                        .world
                        .get::<SceneName>(entity)
                        .map(|n| n.0.clone())
                        .unwrap_or_else(|| name.clone());
                    resolved.push(json!({
                        "kind": "entity",
                        "name": actual_name,
                        "translation": pos
                    }));
                }
                ContextAttachment::File { path } => {
                    let p = Path::new(path);
                    let preview = if !path.contains("..") && p.is_file() {
                        std::fs::read_to_string(p)
                            .ok()
                            .map(|s| s.lines().take(24).collect::<Vec<_>>().join("\n"))
                    } else {
                        None
                    };
                    resolved.push(json!({ "kind": "file", "path": path, "preview": preview }));
                }
                ContextAttachment::Viewport => {
                    resolved.push(json!({ "kind": "viewport", "available": host.renderer.is_some() }));
                }
                ContextAttachment::Profiler => {
                    let frames = host.app.world.resource::<me_app::Time>().frame_count;
                    resolved.push(json!({ "kind": "profiler", "frameCount": frames }));
                }
                ContextAttachment::UiTree => {
                    resolved.push(json!({ "kind": "ui_tree" }));
                }
            }
        }
        json!({ "attachments": resolved })
    }
}

fn result_preview(mut text: String) -> String {
    const LIMIT: usize = 512;
    if text.len() > LIMIT {
        let mut end = LIMIT;
        while !text.is_char_boundary(end) { end -= 1; }
        text.truncate(end);
        text.push_str("...");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::AgentMode;
    use crate::AgentSandboxConfig;
    use me_app::CorePlugin;
    use me_base::Vec3;
    use me_ecs::WorldTransform;
    use me_render::RenderPlugin;
    use me_scene::ScenePlugin;

    #[test]
    fn file_chip_does_not_request_file_context_for_the_local_planner() {
        let mut app = App::new();
        let mut host = AgentHost { app: &mut app, renderer: None };
        let files = [ContextAttachment::File { path: "mock-project/private/fixture.rs".into() }];
        let agent = AgentOrchestrator::new();
        assert!(agent.planner_context(&files, &mut host).is_null());
    }

    #[test]
    fn result_preview_keeps_whole_characters_at_the_byte_limit() {
        for tail in ["界", "🌋"] {
            let prefix = "a".repeat(511);
            assert_eq!(result_preview(format!("{prefix}{tail}")), format!("{prefix}..."));
        }
        let exact = "图层".repeat(85) + "ab";
        assert_eq!(result_preview(exact.clone()), exact);
    }

    #[test]
    fn changing_the_session_or_mode_cannot_redirect_or_escalate_a_pending_run() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(ScenePlugin);
        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        let mut agent = AgentOrchestrator::new();
        let mut host = AgentHost { app: &mut app, renderer: None };
        agent.sessions.active_mut().mode = AgentMode::Ask;
        agent.submit_or_steer("/spawn cube", &mut host);
        agent.sessions.active_mut().mode = AgentMode::Agent;
        assert_eq!(agent.step_once(&kernel, &mut host), StepOutcome::Cancelled);
        assert_eq!(host.app.world.resource::<TransactionLog>().undo_len(), 0);

        agent.submit_or_steer("/spawn sphere", &mut host);
        agent.sessions.new_session("mengine/local-agent");
        assert_eq!(agent.step_once(&kernel, &mut host), StepOutcome::Cancelled);
        assert!(agent.sessions.active().turns.is_empty());
        assert_eq!(host.app.world.resource::<TransactionLog>().undo_len(), 0);
    }

    #[test]
    fn vscode_agent_sessions_modes_mid_task_steering_and_checkpoint_undo() {
        let mut app = App::new();
        app.add_plugin(CorePlugin)
            .add_plugin(RenderPlugin)
            .add_plugin(ScenePlugin);
        let hero = app
            .world
            .spawn((
                SceneName("Hero".into()),
                LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
                WorldTransform::IDENTITY,
            ))
            .id();

        let kernel = AgentKernel::new(AgentSandboxConfig::default());
        let mut orch = AgentOrchestrator::new();

        // 1. Context attachment resolution (#entity + #scene)
        orch.sessions.active_mut().attach(ContextAttachment::Entity {
            name: "Hero".into(),
            entity_bits: hero.to_bits(),
        });
        orch.sessions.active_mut().attach(ContextAttachment::ActiveScene);
        {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            let ctx = AgentOrchestrator::resolve_attachments(
                &orch.sessions.active().attachments,
                &mut host,
            );
            assert!(ctx["attachments"].as_array().unwrap().len() >= 2);
        }

        // 2. Ask mode enforces ReadOnly and blocks scene mutation
        orch.sessions.active_mut().mode = AgentMode::Ask;
        {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            let turn_id = orch.submit_or_steer("spawn red cube", &mut host);
            orch.run_to_completion(&kernel, &mut host, 8);
            let turn = orch.sessions.active().turn(turn_id).unwrap();
            assert_eq!(turn.tool_calls[0].status, ToolCallStatus::Denied);
        }

        // 3. Agent mode executes multi-step spawn + mid-task FIFO steering queue!
        orch.sessions.active_mut().mode = AgentMode::Agent;
        let spawn_turn_id = {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            let tid = orch.submit_or_steer("spawn red cube", &mut host);
            assert_eq!(orch.run_state, AgentRunState::Running);

            // Step once while still running, then enqueue TWO mid-task steering follow-ups!
            let o1 = orch.step_once(&kernel, &mut host);
            assert!(matches!(o1, StepOutcome::ExecutedTool { succeeded: true, .. }));

            orch.submit_or_steer("spawn blue sphere", &mut host);
            orch.submit_or_steer("/perf", &mut host);
            assert_eq!(orch.steer_queue.len(), 2);

            orch.run_to_completion(&kernel, &mut host, 16);
            assert_eq!(orch.run_state, AgentRunState::Completed);
            assert!(orch.steer_queue.is_empty());
            tid
        };

        // Verify both AgentCube and AgentSphere exist and steer messages applied in FIFO order
        let steer_turns: Vec<&str> = orch
            .sessions
            .active()
            .turns
            .iter()
            .filter(|t| t.role == TurnRole::Steer)
            .map(|t| t.content.as_str())
            .collect();
        assert_eq!(steer_turns, vec!["spawn blue sphere", "/perf"]);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);

        // 4. Per-turn Checkpoint Undo rolls back BOTH spawned entities cleanly!
        let undone = orch
            .undo_to_turn_checkpoint(spawn_turn_id, &mut app)
            .expect("checkpoint undo");
        assert_eq!(undone, 2);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);

        // 5. Multi-session create, switch, and JSON persistence roundtrip
        let second_id = orch.sessions.new_session("claude-sonnet-4").id.clone();
        assert_eq!(orch.sessions.sessions.len(), 2);
        assert!(orch.sessions.switch_to(&second_id));
        let save_path = std::env::temp_dir().join("mengine_v2_agent_sessions_test.json");
        orch.sessions.save_json(&save_path).expect("save sessions");
        let loaded = AgentSessionStore::load_json(&save_path).expect("load sessions");
        assert_eq!(loaded.sessions.len(), 2);
        assert_eq!(loaded.active().model_id, "claude-sonnet-4");
        let _ = std::fs::remove_file(&save_path);
    }
}
