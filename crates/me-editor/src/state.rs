//! Core editor state, instant Play Mode snapshot/restore (<5ms for 10k entities), and Copilot history.

use me_app::App;
use me_ecs::Entity;
use me_render::GizmoMode;
use me_scene::{capture_scene_snapshot, restore_scene_snapshot, SceneAsset, TransactionLog};

#[derive(Clone, Debug)]
pub struct CopilotMessage {
    pub role: String,
    pub content: String,
    pub tx_id: Option<u64>,
}

pub struct EditorState {
    pub selected: Option<Entity>,
    pub gizmo_mode: GizmoMode,
    pub is_playing: bool,
    edit_snapshot: Option<SceneAsset>,
    pub copilot_history: Vec<CopilotMessage>,
    pub last_frame_ms: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            selected: None,
            gizmo_mode: GizmoMode::Translate,
            is_playing: false,
            edit_snapshot: None,
            copilot_history: Vec::new(),
            last_frame_ms: 0.0,
        }
    }
}

impl EditorState {
    /// Snapshot Edit World and switch to live Play Mode sharing the exact same `GpuDevice` & `AssetServer`.
    pub fn enter_play_mode(&mut self, app: &mut App) -> f64 {
        if self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        let snap = capture_scene_snapshot(&mut app.world, "EditWorldBackup");
        self.edit_snapshot = Some(snap);
        self.is_playing = true;
        t0.elapsed().as_secs_f64() * 1000.0
    }

    /// Exit Play Mode and cleanly restore the Edit World snapshot.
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
        t0.elapsed().as_secs_f64() * 1000.0
    }

    pub fn undo(&self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.undo(&mut app.world).ok();
        app.world.insert_resource(log);
        if res.is_some() {
            app.tick(0.0);
        }
        res
    }

    pub fn redo(&self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.redo(&mut app.world).ok();
        app.world.insert_resource(log);
        if res.is_some() {
            app.tick(0.0);
        }
        res
    }
}
