//! Full interactive editor state:
//! - Orbit/FPS 3D camera + `F` focus + axis presets + World Grid / XYZ Gizmo toggles
//! - Real scene CRUD (spawn/duplicate/delete/edit transform+rotation/material/light) via `TransactionLog`
//! - PinK sidebar (real parent/child Hierarchy + lazily cached Assets tree) + Unity-style Project panel
//! - Timestamped filterable Console, Agent chat, hover / double-click / scroll state for the UI kit.

use crate::asset_import;
pub use crate::theme_ext::{
    euler_deg_to_quat, quat_to_euler_deg, AssetFavorite, BottomTab, ConsoleFilter, OpenMenu, RightTab,
};
use me_agent::{
    AgentHost, AgentKernel, AgentOrchestrator, AgentSandboxConfig, ContextAttachment, StepOutcome,
};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, GizmoMode, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{
    capture_scene_snapshot, restore_scene_snapshot, save_scene_ron, SceneAsset,
    SceneName, SceneOp, TransactionBatch, TransactionLog,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::FRAC_PI_2;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusedInput {
    #[default]
    None,
    AgentPrompt,
    HierarchySearch,
    AssetSearch,
    ProjectSearch,
    ConsoleSearch,
}

/// Which panel last received a click (drives focused vs. unfocused selection colors).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusPanel {
    #[default]
    Hierarchy,
    Assets,
    Project,
    Scene,
    Inspector,
}

/// Window chrome actions requested by the custom PinK title bar (consumed by `main.rs`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    Drag,
}

#[derive(Clone, Debug)]
pub struct DiskAssetEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub ext: String,
}

#[derive(Clone, Debug)]
pub struct ConsoleEntry {
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

pub struct EditorState {
    pub selected: Option<Entity>,
    pub gizmo_mode: GizmoMode,
    pub show_grid: bool,
    pub is_playing: bool,
    edit_snapshot: Option<SceneAsset>,

    // PinK workspace layout
    pub right_tab: RightTab,
    pub bottom_tab: BottomTab,
    pub open_menu: OpenMenu,
    pub focus_panel: FocusPanel,
    pub left_w: f32,
    pub left_split_ratio: f32,
    pub insp_w: f32,
    pub bottom_h: f32,
    pub show_sidebar: bool,
    pub show_bottom: bool,
    pub show_right: bool,
    pub fold_hierarchy: bool,
    pub fold_assets: bool,
    pub fold_transform: bool,
    pub fold_mesh: bool,
    pub fold_light: bool,
    pub fold_camera: bool,
    pub active_scene_name: String,

    // Interaction (hover / scroll / double-click)
    pub hovered: String,
    pub hier_scroll: f32,
    pub assets_scroll: f32,
    pub project_scroll: f32,
    pub console_scroll: f32,
    pub insp_scroll: f32,
    pub last_click: Option<(String, Instant)>,
    /// Max scroll offsets published by the builders: [hierarchy, assets, project, inspector].
    pub scroll_max: std::cell::Cell<[f32; 4]>,
    pub window_action: Option<WindowAction>,
    pub gpu_label: String,

    // 3D Orbit / Fly camera state
    pub cam_target: Vec3,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_distance: f32,

    // Text focus & drafts
    pub focused_input: FocusedInput,
    pub hierarchy_search: String,
    pub asset_search: String,
    pub project_search: String,
    pub console_search: String,
    pub agent_draft: String,
    pub ime_preedit: String,

    // Hierarchy
    pub collapsed_nodes: HashSet<u64>,

    // Assets (sidebar tree + Unity-style Project panel)
    pub project_root: PathBuf,
    pub assets_root: PathBuf,
    pub current_dir: PathBuf,
    pub disk_entries: Vec<DiskAssetEntry>,
    pub expanded_dirs: HashSet<PathBuf>,
    pub dir_cache: HashMap<PathBuf, Vec<DiskAssetEntry>>,
    pub asset_index: Vec<DiskAssetEntry>,
    /// Directory -> indices into `asset_index` (already sorted dirs-first, by name).
    pub asset_children: HashMap<PathBuf, Vec<usize>>,
    pub project_favorite: Option<AssetFavorite>,
    pub selected_asset: Option<PathBuf>,
    pub project_zoom: f32,

    // Console
    pub console_filter: ConsoleFilter,
    pub console_logs: VecDeque<ConsoleEntry>,
    pub frame_ms_history: VecDeque<f32>,
    started_at: Instant,

    // Agent
    pub agent: AgentOrchestrator,
    pub agent_kernel: AgentKernel,
    pub show_sessions_drawer: bool,
    pub status_message: String,
    pub last_frame_ms: f32,
    pub render_cpu_ms: f32,
    pub fps_ewma: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let sample_assets = root.join("samples-v2/orca-suntemple/assets");
        let assets_root = if sample_assets.is_dir() { sample_assets } else { root.clone() };
        let mut s = Self {
            selected: None,
            gizmo_mode: GizmoMode::Translate,
            show_grid: true,
            is_playing: false,
            edit_snapshot: None,
            right_tab: RightTab::Inspector,
            bottom_tab: BottomTab::Project,
            open_menu: OpenMenu::None,
            focus_panel: FocusPanel::Hierarchy,
            left_w: 300.0,
            left_split_ratio: 0.56,
            insp_w: 350.0,
            bottom_h: 300.0,
            show_sidebar: true,
            show_bottom: true,
            show_right: true,
            fold_hierarchy: false,
            fold_assets: false,
            fold_transform: false,
            fold_mesh: false,
            fold_light: false,
            fold_camera: false,
            active_scene_name: "Main.mscene.ron".into(),
            hovered: String::new(),
            hier_scroll: 0.0,
            assets_scroll: 0.0,
            project_scroll: 0.0,
            console_scroll: 0.0,
            insp_scroll: 0.0,
            last_click: None,
            scroll_max: std::cell::Cell::new([0.0; 4]),
            window_action: None,
            gpu_label: String::new(),
            cam_target: Vec3::new(-0.3, 0.7, 0.0),
            cam_yaw: 0.30,
            cam_pitch: -0.32,
            cam_distance: 5.8,
            focused_input: FocusedInput::None,
            hierarchy_search: String::new(),
            asset_search: String::new(),
            project_search: String::new(),
            console_search: String::new(),
            agent_draft: String::new(),
            ime_preedit: String::new(),
            collapsed_nodes: HashSet::new(),
            project_root: root,
            current_dir: assets_root.clone(),
            assets_root,
            disk_entries: Vec::new(),
            expanded_dirs: HashSet::new(),
            dir_cache: HashMap::new(),
            asset_index: Vec::new(),
            asset_children: HashMap::new(),
            project_favorite: None,
            selected_asset: None,
            project_zoom: 72.0,
            console_filter: ConsoleFilter::All,
            console_logs: VecDeque::with_capacity(256),
            frame_ms_history: VecDeque::with_capacity(48),
            started_at: Instant::now(),
            agent: AgentOrchestrator::new(),
            agent_kernel: AgentKernel::new(AgentSandboxConfig::default()),
            show_sessions_drawer: false,
            status_message: "Ready".into(),
            last_frame_ms: 0.0,
            render_cpu_ms: 0.0,
            fps_ewma: 0.0,
        };
        let root_dir = s.assets_root.clone();
        s.expanded_dirs.insert(root_dir);
        s.refresh_assets();
        s.log("INFO", "MEngine v2 editor started");
        s.log("INFO", format!("Asset database mounted at {}", s.rel_path(&s.assets_root.clone())));
        s
    }
}

impl EditorState {
    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        let message = msg.into();
        self.status_message = message.clone();
        if self.console_logs.len() >= 256 {
            self.console_logs.pop_front();
        }
        let t = self.started_at.elapsed();
        let secs = t.as_secs();
        let time = format!("{:02}:{:02}:{:02}.{:03}", secs / 3600, (secs / 60) % 60, secs % 60, t.subsec_millis());
        self.console_logs.push_back(ConsoleEntry { time, level, message });
    }

    /// Returns true when `id` was clicked twice within 400 ms (and records this click).
    pub fn register_click(&mut self, id: &str) -> bool {
        let now = Instant::now();
        let dbl = matches!(&self.last_click, Some((prev, t)) if prev == id && now.duration_since(*t).as_millis() < 400);
        self.last_click = if dbl { None } else { Some((id.to_owned(), now)) };
        dbl
    }

    pub fn clear_console(&mut self) {
        self.console_logs.clear();
        self.status_message = "Console cleared".into();
    }

    pub fn record_frame_timing(&mut self, cpu_ms: f32, frame_dt_ms: f32) {
        self.render_cpu_ms = self.render_cpu_ms * 0.85 + cpu_ms * 0.15;
        self.last_frame_ms = cpu_ms;
        if frame_dt_ms > 0.05 && frame_dt_ms < 500.0 {
            let inst_fps = 1000.0 / frame_dt_ms;
            self.fps_ewma = self.fps_ewma * 0.88 + inst_fps * 0.12;
        }
        if self.frame_ms_history.len() >= 40 {
            self.frame_ms_history.pop_front();
        }
        self.frame_ms_history.push_back(cpu_ms);
    }

    pub fn apply_camera_to_world(&self, app: &mut App) {
        let pitch = self.cam_pitch.clamp(-1.45, 1.45);
        let rot = Quat::from_rotation_y(self.cam_yaw) * Quat::from_rotation_x(pitch);
        let offset = rot * Vec3::new(0.0, 0.0, self.cam_distance.max(0.5));
        let pos = self.cam_target + offset;
        let mut q = app.world.query_filtered::<&mut LocalTransform, me_ecs::With<Camera3D>>();
        for mut tr in q.iter_mut(&mut app.world) {
            tr.translation = pos.to_array();
            tr.rotation = rot.to_array();
        }
    }

    pub fn set_camera_preset(&mut self, preset: &str, app: &mut App) {
        let (yaw, pitch) = match preset {
            "X" => (FRAC_PI_2, -0.02),
            "Y" => (0.0, -1.42),
            "Z" => (0.0, -0.02),
            _ => (0.30, -0.32),
        };
        self.cam_yaw = yaw;
        self.cam_pitch = pitch;
        self.apply_camera_to_world(app);
        self.log("INFO", format!("Viewport camera -> {preset} axis preset"));
    }

    pub fn focus_selected(&mut self, app: &mut App) {
        if let Some(e) = self.selected
            && let Some(tr) = app.world.get::<LocalTransform>(e)
        {
            self.cam_target = Vec3::from_array(tr.translation);
            self.cam_distance = self.cam_distance.clamp(2.5, 14.0);
            self.apply_camera_to_world(app);
            self.log("INFO", "Focused camera on selected entity");
        }
    }

    pub fn select_by_name(&mut self, app: &mut App, target: &str) {
        let mut q = app.world.query::<(Entity, &SceneName)>();
        if let Some((e, _)) = q.iter(&app.world).find(|(_, n)| n.0 == target) {
            self.select_entity(Some(e), app);
        }
    }

    pub fn reset_default_scene(&mut self, app: &mut App) {
        let existing: Vec<Entity> = app
            .world
            .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
            .iter(&app.world)
            .collect();
        for e in existing {
            let _ = app.world.despawn(e);
        }
        asset_import::populate_default_scene(app);
        self.active_scene_name = "Main.mscene.ron".into();
        self.cam_target = Vec3::new(-0.3, 0.7, 0.0);
        self.cam_yaw = 0.30;
        self.cam_pitch = -0.32;
        self.cam_distance = 5.8;
        self.apply_camera_to_world(app);
        self.select_by_name(app, "HeroSphere");
        self.log("INFO", "Reset workspace to default studio scene");
    }

    pub fn enter_play_mode(&mut self, app: &mut App) -> f64 {
        if self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        self.edit_snapshot = Some(capture_scene_snapshot(&mut app.world, "EditWorldBackup"));
        self.is_playing = true;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Entered Play Mode (snapshot {ms:.2} ms)"));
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
        self.log("INFO", format!("Exited Play Mode & restored ({ms:.2} ms)"));
        ms
    }

    pub fn commit_tx(&mut self, app: &mut App, batch: TransactionBatch) -> Option<Vec<Entity>> {
        let label = batch.label.clone();
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.apply(&mut app.world, batch);
        app.world.insert_resource(log);
        match res {
            Ok((tx_id, spawned)) => {
                app.tick(0.0);
                self.log("INFO", format!("Applied `{label}` (tx #{tx_id})"));
                Some(spawned)
            }
            Err(err) => {
                self.log("ERR", format!("Tx `{label}` failed: {err}"));
                None
            }
        }
    }

    pub fn undo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.undo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            app.tick(0.0);
            self.log("INFO", format!("Undo `{label}`"));
        }
        res
    }

    pub fn redo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.redo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            app.tick(0.0);
            self.log("INFO", format!("Redo `{label}`"));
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
            self.status_message = format!("Selected '{name}'");
        }
    }

    pub fn spawn_primitive(&mut self, kind: &str, app: &mut App) {
        let count = app.world.entities().len();
        let offset_x = ((count % 5) as f32 - 2.0) * 1.1;
        let (name, mesh, light) = match kind {
            "sphere" => (format!("Sphere_{count}"), Some((1, [0.92, 0.45, 0.24, 1.0], 0.5, 0.25, 0)), None),
            "plane" => (format!("Plane_{count}"), Some((2, [0.42, 0.46, 0.52, 1.0], 0.05, 0.8, 0)), None),
            "light" => (format!("PointLight_{count}"), None, Some(([1.0, 0.82, 0.52], 12.0, 14.0))),
            _ => (format!("Cube_{count}"), Some((0, [0.28, 0.62, 0.96, 1.0], 0.2, 0.35, 0)), None),
        };
        let batch = TransactionBatch {
            label: format!("create_{kind}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "EditorCreated".into(),
                translation: [offset_x, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                mesh,
                point_light: light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&e) = spawned.first()
        {
            self.select_entity(Some(e), app);
        }
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let Some(tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        let name = app.world.get::<SceneName>(e).map(|n| format!("{}_Copy", n.0)).unwrap_or_else(|| "Entity_Copy".into());
        let mesh = app.world.get::<MeshRenderer>(e).map(|m| (m.mesh_id, m.base_color, m.metallic, m.roughness, m.shading_model));
        let point_light = app.world.get::<PointLight>(e).map(|l| (l.color, l.intensity, l.range));
        let batch = TransactionBatch {
            label: format!("duplicate_{name}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "Duplicate".into(),
                translation: [tr.translation[0] + 1.2, tr.translation[1], tr.translation[2]],
                rotation: tr.rotation,
                scale: tr.scale,
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&ne) = spawned.first()
        {
            self.select_entity(Some(ne), app);
        }
    }

    pub fn delete_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        if app.world.get::<Camera3D>(e).is_some() {
            self.log("WARN", "Cannot delete active MainCamera");
            return;
        }
        let batch = TransactionBatch {
            label: "delete_entity".into(),
            ops: vec![SceneOp::Despawn { entity_bits: e.to_bits() }],
        };
        if self.commit_tx(app, batch).is_some() {
            self.selected = None;
        }
    }

    pub fn edit_selected_transform(&mut self, app: &mut App, mut f: impl FnMut(&mut LocalTransform), label: &str) {
        let Some(e) = self.selected else { return };
        let Some(mut tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        f(&mut tr);
        let batch = TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetTransform {
                entity_bits: e.to_bits(),
                translation: tr.translation,
                rotation: tr.rotation,
                scale: tr.scale,
            }],
        };
        let _ = self.commit_tx(app, batch);
    }

    pub fn edit_selected_mesh(&mut self, app: &mut App, f: impl FnOnce(&mut MeshRenderer)) {
        let Some(e) = self.selected else { return };
        if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
            f(&mut mr);
            app.tick(0.0);
        }
    }

    pub fn edit_selected_light(&mut self, app: &mut App, intensity: f32) {
        let Some(e) = self.selected else { return };
        if let Some(mut dl) = app.world.get_mut::<DirectionalLight>(e) {
            dl.intensity = intensity;
            app.tick(0.0);
        } else if let Some(mut pl) = app.world.get_mut::<PointLight>(e) {
            pl.intensity = intensity;
            app.tick(0.0);
        }
    }

    pub fn add_component_selected(&mut self, app: &mut App, kind: &str) {
        let Some(e) = self.selected else { return };
        match kind {
            "mesh" => {
                app.world.entity_mut(e).insert(MeshRenderer::default());
                self.log("INFO", "Added MeshRenderer component");
            }
            "light" => {
                app.world.entity_mut(e).insert(PointLight::default());
                self.log("INFO", "Added PointLight component");
            }
            _ => {}
        }
        app.tick(0.0);
    }

    pub fn save_current_scene(&mut self, app: &mut App) {
        let path = self.project_root.join("tmp/docs-artifacts/editor_saved.mscene.ron");
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let snap = capture_scene_snapshot(&mut app.world, "EditorScene");
        match save_scene_ron(&path, &snap) {
            Ok(()) => self.log("INFO", format!("Saved scene -> {}", path.display())),
            Err(e) => self.log("ERR", format!("Save failed: {e}")),
        }
    }

    pub fn load_suntemple_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        match asset_import::load_suntemple_scene(&self.project_root, app, r) {
            Ok(b) => {
                self.active_scene_name = "SunTemple.scene".into();
                self.cam_target = b.center;
                self.cam_yaw = 0.0;
                self.cam_pitch = -0.18;
                self.cam_distance = b.extent * 0.42;
                self.apply_camera_to_world(app);
                self.select_by_name(app, "SunTemple_02");
                self.log("INFO", format!("Scene 'SunTemple' loaded ({} meshes, {} tris)", b.count, b.total_tris));
            }
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn submit_agent_prompt(&mut self, prompt: String, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if prompt.trim().is_empty() {
            return;
        }
        let mut host = AgentHost { app, renderer };
        self.agent.submit_or_steer(prompt, &mut host);
        self.agent.run_to_completion(&self.agent_kernel, &mut host, 12);
        app.tick(0.0);
        self.log("INFO", "Agent turn completed (Ctrl+Z to revert)");
    }

    pub fn step_agent_if_running(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> StepOutcome {
        let mut host = AgentHost { app, renderer };
        self.agent.step_once(&self.agent_kernel, &mut host)
    }
}
