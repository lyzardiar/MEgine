//! Core editor state: instant Play Mode snapshot/restore (<5ms for 10k entities),
//! unified `TransactionLog` Undo/Redo, and VS Code-style `AgentOrchestrator`.

use me_agent::{
    AgentHost, AgentKernel, AgentOrchestrator, AgentSandboxConfig, ContextAttachment, StepOutcome,
};
use me_app::App;
use me_ecs::Entity;
use me_render::{GizmoMode, SceneRenderer};
use me_scene::{capture_scene_snapshot, restore_scene_snapshot, SceneAsset, SceneName, TransactionLog};

pub struct EditorState {
    pub selected: Option<Entity>,
    pub gizmo_mode: GizmoMode,
    pub is_playing: bool,
    edit_snapshot: Option<SceneAsset>,
    pub agent: AgentOrchestrator,
    pub agent_kernel: AgentKernel,
    pub agent_draft: String,
    pub show_agent_panel: bool,
    pub show_sessions_drawer: bool,
    pub agent_panel_maximized: bool,
    pub status_message: String,
    pub last_frame_ms: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            selected: None,
            gizmo_mode: GizmoMode::Translate,
            is_playing: false,
            edit_snapshot: None,
            agent: AgentOrchestrator::new(),
            agent_kernel: AgentKernel::new(AgentSandboxConfig::default()),
            agent_draft: String::new(),
            show_agent_panel: true,
            show_sessions_drawer: false,
            agent_panel_maximized: false,
            status_message: "Ready · MEngine v2 Native Editor (wgpu 30 / RX 6800 XT)".into(),
            last_frame_ms: 0.0,
        }
    }
}

impl EditorState {
    pub fn enter_play_mode(&mut self, app: &mut App) -> f64 {
        if self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        let snap = capture_scene_snapshot(&mut app.world, "EditWorldBackup");
        self.edit_snapshot = Some(snap);
        self.is_playing = true;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.status_message = format!("Play Mode active (snapshot {ms:.2} ms)");
        ms
    }

    pub fn exit_play_mode(&mut self, app: &mut App) -> f64 {
        if !self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        if let Some(snap) = self.edit_snapshot.take() {
            let _ = restore_scene_snapshot(&mut app.world, &snap);
        }
        self.is_playing = false;
        self.selected = None;
        app.tick(0.0);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.status_message = format!("Edit Mode restored ({ms:.2} ms)");
        ms
    }

    pub fn undo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.undo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            app.tick(0.0);
            self.status_message = format!("Undo: {label}");
        }
        res
    }

    pub fn redo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.redo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            app.tick(0.0);
            self.status_message = format!("Redo: {label}");
        }
        res
    }

    pub fn select_entity(&mut self, entity: Option<Entity>, app: &App) {
        self.selected = entity;
        if let Some(e) = entity {
            let name = app
                .world
                .get::<SceneName>(e)
                .map(|n| n.0.clone())
                .unwrap_or_else(|| format!("Entity#{}", e.index()));
            self.agent.sessions.active_mut().attach(ContextAttachment::Entity {
                name: name.clone(),
                entity_bits: e.to_bits(),
            });
            self.status_message = format!("Selected `{name}` (attached to Agent context)");
        }
    }

    pub fn submit_agent_prompt(
        &mut self,
        prompt: String,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        if prompt.trim().is_empty() {
            return;
        }
        let mut host = AgentHost { app, renderer };
        self.agent.submit_or_steer(prompt, &mut host);
        self.agent.run_to_completion(&self.agent_kernel, &mut host, 12);
        app.tick(0.0);
        self.status_message = "Agent turn completed (Ctrl+Z or Undo Turn to revert)".into();
    }

    pub fn step_agent_if_running(
        &mut self,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) -> StepOutcome {
        let mut host = AgentHost { app, renderer };
        self.agent.step_once(&self.agent_kernel, &mut host)
    }
}
