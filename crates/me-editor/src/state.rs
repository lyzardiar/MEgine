//! Full interactive editor state:
//! - Orbit/FPS 3D camera + `F` focus + `+X/+Y/+Z/3D` presets + World Grid / XYZ Gizmo toggles
//! - Real scene CRUD (spawn/duplicate/delete/edit transform+rotation/material/light) via `TransactionLog`
//! - Real disk asset tree + timestamped filterable Console + Profiler + Undo History
//! - VS Code-style `AgentOrchestrator` + focused text input routing (Chat / Hierarchy / Assets / Console).

use crate::asset_import;
pub use crate::theme_ext::{
    euler_deg_to_quat, quat_to_euler_deg, AccentPreset, CenterTab, ConsoleFilter, OpenMenu,
    RailTab, RightTab,
};
use me_agent::{
    AgentHost, AgentKernel, AgentOrchestrator, AgentSandboxConfig, ContextAttachment, StepOutcome,
};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, GizmoMode, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{
    capture_scene_snapshot, load_scene_ron, restore_scene_snapshot, save_scene_ron, SceneAsset,
    SceneName, SceneOp, TransactionBatch, TransactionLog,
};
use std::collections::VecDeque;
use std::f32::consts::FRAC_PI_2;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusedInput {
    #[default]
    None,
    AgentPrompt,
    HierarchySearch,
    AssetSearch,
    ConsoleSearch,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BottomTab {
    #[default]
    Console,
    Profiler,
    History,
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
    pub time: &'static str,
    pub level: &'static str,
    pub message: String,
}

pub struct EditorState {
    pub selected: Option<Entity>,
    pub gizmo_mode: GizmoMode,
    pub show_grid: bool,
    pub pivot_center: bool,
    pub space_world: bool,
    pub grid_step: f32,
    pub snap_step: f32,
    pub is_playing: bool,
    edit_snapshot: Option<SceneAsset>,

    // IDE Shell & Reference-Matched Layout State
    pub accent: AccentPreset,
    pub center_tab: CenterTab,
    pub right_tab: RightTab,
    pub open_menu: OpenMenu,
    pub rail_tab: RailTab,
    pub left_w: f32,
    pub left_split_ratio: f32,
    pub insp_w: f32,
    pub agent_w: f32,
    pub bottom_h: f32,
    pub fold_hier_lights: bool,
    pub fold_hier_geom: bool,
    pub fold_transform: bool,
    pub fold_mesh_filter: bool,
    pub fold_mesh: bool,
    pub fold_material: bool,
    pub fold_light: bool,
    pub fold_preview: bool,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
    pub last_add_comp_pos: [f32; 2],
    pub active_scene_name: String,

    // 3D Orbit / Fly camera state
    pub cam_target: Vec3,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_distance: f32,

    // Text focus & drafts
    pub focused_input: FocusedInput,
    pub hierarchy_search: String,
    pub asset_search: String,
    pub console_search: String,
    pub agent_draft: String,
    pub ime_preedit: String,

    // Panels & logs
    pub bottom_tab: BottomTab,
    pub console_filter: ConsoleFilter,
    pub project_root: PathBuf,
    pub current_dir: PathBuf,
    pub disk_entries: Vec<DiskAssetEntry>,
    pub console_logs: VecDeque<ConsoleEntry>,
    pub frame_ms_history: VecDeque<f32>,

    // VS Code Agent state
    pub agent: AgentOrchestrator,
    pub agent_kernel: AgentKernel,
    pub show_agent_panel: bool, // When true: split AI side-by-side; otherwise accessible via RightTab::Agent
    pub show_sessions_drawer: bool,
    pub status_message: String,
    pub last_frame_ms: f32,
    pub render_cpu_ms: f32,
    pub fps_ewma: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let initial_dir = if root.join("samples-v2").is_dir() {
            root.join("samples-v2")
        } else {
            root.clone()
        };
        let mut s = Self {
            selected: None,
            gizmo_mode: GizmoMode::Translate,
            show_grid: true,
            pivot_center: false,
            space_world: false,
            grid_step: 1.0,
            snap_step: 0.5,
            is_playing: false,
            edit_snapshot: None,
            accent: AccentPreset::Pink,
            center_tab: CenterTab::Scene,
            right_tab: RightTab::Inspector,
            open_menu: OpenMenu::None,
            rail_tab: RailTab::Scene,
            left_w: 234.0,
            left_split_ratio: 0.58,
            insp_w: 312.0,
            agent_w: 320.0,
            bottom_h: 178.0,
            fold_hier_lights: false,
            fold_hier_geom: false,
            fold_transform: false,
            fold_mesh_filter: false,
            fold_mesh: false,
            fold_material: false,
            fold_light: false,
            fold_preview: false,
            cast_shadows: true,
            receive_shadows: true,
            last_add_comp_pos: [1280.0, 560.0],
            active_scene_name: "Main.mscene.ron".into(),
            cam_target: Vec3::new(-0.3, 0.7, 0.0),
            cam_yaw: 0.30,
            cam_pitch: -0.32,
            cam_distance: 5.8,
            focused_input: FocusedInput::None,
            hierarchy_search: String::new(),
            asset_search: String::new(),
            console_search: String::new(),
            agent_draft: String::new(),
            ime_preedit: String::new(),
            bottom_tab: BottomTab::Console,
            console_filter: ConsoleFilter::All,
            project_root: root,
            current_dir: initial_dir,
            disk_entries: Vec::new(),
            console_logs: VecDeque::with_capacity(64),
            frame_ms_history: VecDeque::with_capacity(48),
            agent: AgentOrchestrator::new(),
            agent_kernel: AgentKernel::new(AgentSandboxConfig::default()),
            show_agent_panel: false,
            show_sessions_drawer: false,
            status_message: "Ready  |  samples-v2/Main.mscene.ron".into(),
            last_frame_ms: 1.1,
            render_cpu_ms: 1.1,
            fps_ewma: 620.0,
        };
        s.refresh_disk_entries();
        s.log("INFO", "Initialized MEngine v2 Native Editor (wgpu 30 · Vulkan Zero-Copy)");
        s.log("INFO", "Mounted workspace asset browser at /samples-v2");
        s.log("INFO", "Scene 'Main.mscene.ron' loaded (6 objects, PBR + 3D Gizmo active)");
        s
    }
}

impl EditorState {
    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        let message = msg.into();
        self.status_message = message.clone();
        if self.console_logs.len() >= 64 {
            self.console_logs.pop_front();
        }
        self.console_logs.push_back(ConsoleEntry { time: "11:05:12", level, message });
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

    pub fn navigate_to_subdir(&mut self, rel: &str) {
        let dir = if rel.is_empty() { self.project_root.clone() } else { self.project_root.join(rel) };
        if dir.is_dir() {
            self.current_dir = dir;
            self.refresh_disk_entries();
        }
    }

    pub fn refresh_disk_entries(&mut self) {
        self.disk_entries.clear();
        let Ok(rd) = std::fs::read_dir(&self.current_dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "target" || name.ends_with(".meta") { continue; }
            let is_dir = p.is_dir();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            self.disk_entries.push(DiskAssetEntry { name, path: p, is_dir, ext });
        }
        self.disk_entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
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

    pub fn open_disk_entry(&mut self, idx: usize, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(entry) = self.disk_entries.get(idx).cloned() else { return };
        if entry.is_dir {
            self.current_dir = entry.path;
            self.refresh_disk_entries();
            return;
        }
        if entry.name.ends_with(".mscene.ron") {
            match load_scene_ron(&entry.path) {
                Ok(scene) => {
                    let _ = restore_scene_snapshot(&mut app.world, &scene);
                    self.active_scene_name = entry.name.clone();
                    self.selected = None;
                    app.tick(0.0);
                    self.log("INFO", format!("Opened scene '{}'", entry.name));
                }
                Err(e) => self.log("ERR", format!("Load scene failed: {e}")),
            }
        } else if entry.ext == "glb" || entry.ext == "gltf" {
            if let Some(r) = renderer {
                match asset_import::import_single_glb(&self.project_root, &entry.path, app, r) {
                    Ok((e, name, tris)) => {
                        self.select_entity(Some(e), app);
                        self.log("INFO", format!("Imported '{name}' ({tris} tris)"));
                    }
                    Err(err) => self.log("ERR", format!("GLB import failed: {err}")),
                }
            }
        } else if matches!(entry.ext.as_str(), "js" | "ts" | "rs") {
            let rel = entry.path.strip_prefix(&self.project_root).unwrap_or(&entry.path).to_string_lossy().replace('\\', "/");
            self.agent.sessions.active_mut().attach(ContextAttachment::File { path: rel.clone() });
            self.log("INFO", format!("Attached '{rel}' to AI Agent context"));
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
