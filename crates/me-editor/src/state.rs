//! Full interactive editor state:
//! - Orbit/FPS 3D camera + `F` focus + axis presets + World Grid / XYZ Gizmo toggles
//! - Unity Play / Pause / Step simulation state, Layout presets, Handle Space / Pivot / Snap
//! - Sidebar (real parent/child Hierarchy + optional Assets tree) + Unity Project/Console/Profiler/Timeline
//! - Timestamped filterable Console, Agent chat, hover / double-click / scroll state for the UI kit.

pub use crate::theme_ext::{
    euler_deg_to_quat, layer_name, quat_to_euler_deg, ActiveModal, AssetFavorite, AssetTypeFilter,
    BottomTab, BuildTarget, ColorTarget, EditorLayout, GameAspect, HandlePivot, HandleSpace,
    OpenMenu, RightTab, SettingsCategory, ViewportTab, UNITY_LAYERS, UNITY_TAGS,
};
use me_agent::{
    AgentHost, AgentKernel, AgentOrchestrator, AgentSandboxConfig, ContextAttachment, StepOutcome,
};
use me_app::App;
use me_base::Vec3;
use me_ecs::Entity;
use me_render::{GizmoAxis, GizmoMode, SceneRenderer};
use me_scene::{SceneAsset, SceneName};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusedInput {
    #[default]
    None,
    AgentPrompt,
    HierarchySearch,
    HierarchyRename,
    InspectorName,
    InspectorNumber,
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
    Game,
    Inspector,
}

/// Window chrome actions requested by the custom title bar (consumed by `main.rs`).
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
    pub handle_space: HandleSpace,
    pub handle_pivot: HandlePivot,
    pub snap_enabled: bool,
    pub snap_increment: f32,
    pub show_grid: bool,
    pub show_gizmos: bool,
    pub scene_is_2d: bool,
    pub scene_is_iso: bool,
    pub scene_cam_fov: f32,
    pub hovered_gizmo_axis: Option<GizmoAxis>,
    pub is_playing: bool,
    pub is_paused: bool,
    pub play_step_count: u64,
    pub time_scale: f32,
    pub scene_dirty: bool,
    pub(crate) edit_snapshot: Option<SceneAsset>,

    // Unity × PinK workspace layout
    pub layout: EditorLayout,
    pub viewport_tab: ViewportTab,
    pub(crate) pre_play_viewport_tab: ViewportTab,
    pub game_aspect: GameAspect,
    pub game_show_stats: bool,
    pub game_maximize_on_play: bool,
    pub game_mute_audio: bool,
    pub game_show_gizmos: bool,
    pub right_tab: RightTab,
    pub bottom_tab: BottomTab,
    pub open_menu: OpenMenu,
    pub focus_panel: FocusPanel,
    pub left_w: f32,
    pub left_split_ratio: f32,
    pub insp_w: f32,
    pub bottom_h: f32,
    pub show_sidebar: bool,
    pub show_sidebar_assets: bool,
    pub show_bottom: bool,
    pub show_right: bool,
    pub fold_hierarchy: bool,
    pub fold_assets: bool,
    pub fold_transform: bool,
    pub fold_mesh: bool,
    pub fold_light: bool,
    pub fold_camera: bool,
    pub fold_rigidbody: bool,
    pub fold_collider: bool,
    pub fold_audio: bool,
    pub fold_timeline: bool,
    pub inspector_locked: bool,
    pub locked_entity: Option<Entity>,
    pub uniform_scale_lock: bool,
    pub show_material_preview: bool,
    pub color_target: Option<ColorTarget>,
    pub insp_name_draft: String,
    pub numeric_field: Option<String>,
    pub numeric_draft: String,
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
    pub hidden_entities: HashSet<u64>,
    pub locked_entities: HashSet<u64>,
    pub rename_entity: Option<Entity>,
    pub rename_draft: String,
    pub context_pos: [f32; 2],
    pub hier_drag_entity: Option<Entity>,
    pub hier_drop_target: Option<u64>,
    pub visible_hier_order: std::cell::RefCell<Vec<Entity>>,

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
    pub project_type_filter: AssetTypeFilter,
    pub project_two_column: bool,
    pub selected_asset: Option<PathBuf>,
    pub project_zoom: f32,

    // Console (1:1 Unity: independent toggles, Collapse, Clear on Play, Error Pause, detail pane)
    pub console_show_info: bool,
    pub console_show_warn: bool,
    pub console_show_err: bool,
    pub console_collapse: bool,
    pub console_clear_on_play: bool,
    pub console_error_pause: bool,
    pub console_selected: Option<usize>,
    pub console_logs: VecDeque<ConsoleEntry>,
    pub frame_ms_history: VecDeque<f32>,
    pub profiler_recording: bool,
    pub profiler_target_fps: f32,
    pub active_modal: ActiveModal,
    pub settings_category: SettingsCategory,
    pub build_target: BuildTarget,
    pub build_dev: bool,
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
            handle_space: HandleSpace::Global,
            handle_pivot: HandlePivot::Pivot,
            snap_enabled: false,
            snap_increment: 0.5,
            show_grid: true,
            show_gizmos: true,
            scene_is_2d: false,
            scene_is_iso: false,
            scene_cam_fov: 55.0,
            hovered_gizmo_axis: None,
            is_playing: false,
            is_paused: false,
            play_step_count: 0,
            time_scale: 1.0,
            scene_dirty: false,
            edit_snapshot: None,
            layout: EditorLayout::Default,
            viewport_tab: ViewportTab::Scene,
            pre_play_viewport_tab: ViewportTab::Scene,
            game_aspect: GameAspect::Free,
            game_show_stats: false,
            game_maximize_on_play: false,
            game_mute_audio: false,
            game_show_gizmos: false,
            right_tab: RightTab::Inspector,
            bottom_tab: BottomTab::Project,
            open_menu: OpenMenu::None,
            focus_panel: FocusPanel::Hierarchy,
            left_w: 280.0,
            left_split_ratio: 0.56,
            insp_w: 340.0,
            bottom_h: 270.0,
            show_sidebar: true,
            show_sidebar_assets: false,
            show_bottom: true,
            show_right: true,
            fold_hierarchy: false,
            fold_assets: false,
            fold_transform: false,
            fold_mesh: false,
            fold_light: false,
            fold_camera: false,
            fold_rigidbody: false,
            fold_collider: false,
            fold_audio: false,
            fold_timeline: false,
            inspector_locked: false,
            locked_entity: None,
            uniform_scale_lock: false,
            show_material_preview: true,
            color_target: None,
            insp_name_draft: String::new(),
            numeric_field: None,
            numeric_draft: String::new(),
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
            hidden_entities: HashSet::new(),
            locked_entities: HashSet::new(),
            rename_entity: None,
            rename_draft: String::new(),
            context_pos: [120.0, 120.0],
            hier_drag_entity: None,
            hier_drop_target: None,
            visible_hier_order: std::cell::RefCell::new(Vec::new()),
            project_root: root,
            current_dir: assets_root.clone(),
            assets_root,
            disk_entries: Vec::new(),
            expanded_dirs: HashSet::new(),
            dir_cache: HashMap::new(),
            asset_index: Vec::new(),
            asset_children: HashMap::new(),
            project_favorite: None,
            project_type_filter: AssetTypeFilter::All,
            project_two_column: true,
            selected_asset: None,
            project_zoom: 72.0,
            console_show_info: true,
            console_show_warn: true,
            console_show_err: true,
            console_collapse: false,
            console_clear_on_play: false,
            console_error_pause: false,
            console_selected: None,
            console_logs: VecDeque::with_capacity(256),
            frame_ms_history: VecDeque::with_capacity(64),
            profiler_recording: true,
            profiler_target_fps: 60.0,
            active_modal: ActiveModal::None,
            settings_category: SettingsCategory::Physics,
            build_target: BuildTarget::WindowsX64,
            build_dev: true,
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
    pub fn apply_layout(&mut self, layout: EditorLayout) {
        self.layout = layout;
        self.show_sidebar = true;
        self.show_bottom = true;
        self.show_right = true;
        match layout {
            EditorLayout::Default => {
                self.left_w = 280.0;
                self.insp_w = 340.0;
                self.bottom_h = 270.0;
                self.show_sidebar_assets = false;
            }
            EditorLayout::TwoByThree => {
                self.left_w = 250.0;
                self.insp_w = 320.0;
                self.bottom_h = 280.0;
                self.show_sidebar_assets = true;
            }
            EditorLayout::Tall => {
                self.left_w = 270.0;
                self.insp_w = 340.0;
                self.bottom_h = 240.0;
                self.show_sidebar_assets = true;
            }
            EditorLayout::Wide => {
                self.left_w = 260.0;
                self.insp_w = 340.0;
                self.bottom_h = 250.0;
                self.show_sidebar_assets = false;
            }
        }
        self.log("INFO", format!("Switched layout -> {}", layout.label()));
    }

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
        if level == "ERR" && self.is_playing && self.console_error_pause {
            self.is_paused = true;
        }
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
        self.console_selected = None;
        self.status_message = "Console cleared".into();
    }

    pub fn record_frame_timing(&mut self, cpu_ms: f32, frame_dt_ms: f32) {
        self.render_cpu_ms = self.render_cpu_ms * 0.85 + cpu_ms * 0.15;
        self.last_frame_ms = cpu_ms;
        if frame_dt_ms > 0.05 && frame_dt_ms < 500.0 {
            let inst_fps = 1000.0 / frame_dt_ms;
            self.fps_ewma = self.fps_ewma * 0.88 + inst_fps * 0.12;
        }
        if self.profiler_recording {
            if self.frame_ms_history.len() >= 60 {
                self.frame_ms_history.pop_front();
            }
            self.frame_ms_history.push_back(cpu_ms);
        }
    }

    /// Entity currently displayed by the Inspector (respects Inspector Lock padlock).
    pub fn inspected_entity(&self) -> Option<Entity> {
        if self.inspector_locked {
            self.locked_entity.or(self.selected)
        } else {
            self.selected
        }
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

    pub fn submit_agent_prompt(&mut self, prompt: String, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if prompt.trim().is_empty() {
            return;
        }
        let mut host = AgentHost { app, renderer };
        self.agent.submit_or_steer(prompt, &mut host);
        self.agent.run_to_completion(&self.agent_kernel, &mut host, 12);
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", "Agent turn completed (Ctrl+Z to revert)");
    }

    pub fn step_agent_if_running(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> StepOutcome {
        let mut host = AgentHost { app, renderer };
        self.agent.step_once(&self.agent_kernel, &mut host)
    }
}
