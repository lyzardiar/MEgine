//! Full interactive editor state:
//! - True recursive `DockWorkspace` (all 10 panels dockable, splittable, floatable, maximizable, RON-persisted)
//! - Cascading submenu state, entity & component clipboards, Project inline `F2` rename, and custom texture bank
//! - Dual-mode interactive 3D Mesh / Material Preview orbit state & live `MeshMetadata` snapshot.

mod agent;
mod game_layout;
pub(crate) mod layout_file;
pub(crate) mod snap_step;

pub use crate::theme_ext::{
    euler_deg_to_quat, layer_name, quat_to_euler_deg, ActiveModal, AssetFavorite, AssetTypeFilter,
    BuildTarget, ColorTarget, CompKind, EditorLayout, GameAspect, HandlePivot, HandleSpace,
    OpenMenu, PreviewMode, SettingsCategory, ViewportTab, UNITY_LAYERS, UNITY_TAGS,
};
use crate::tool_state::ToolWindowState;
use me_agent::{
    AgentKernel, AgentOrchestrator, AgentSandboxConfig,
};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{DebugViewMode, GizmoAxis, GizmoMode, MeshMetadata};
use me_scene::{SceneAsset, SceneSubtree};
use me_ui::{DockDropZone, DockTab, DockWorkspace, SplitAxis, UiRect};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

pub use crate::tool_state::{FocusPanel, FocusedInput};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    CloseConfirmed,
    Drag,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SceneMetaIdentity {
    Missing,
    Valid(AssetGuid),
    Invalid,
}

pub use me_asset::project_scan::ProjectEntry as DiskAssetEntry;

#[derive(Clone, Debug)]
pub struct ConsoleEntry {
    pub origin: Option<me_script::ScriptLogOrigin>,
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct DockDragPreview {
    pub src_path: String,
    pub src_idx: usize,
    pub label: String,
    pub cursor: [f32; 2],
    pub target: Option<(String, UiRect, DockDropZone)>,
    pub float_drop: bool,
}

#[path = "editor_audio.rs"]
pub(crate) mod audio;

#[path = "input_actions_editor.rs"]
pub(crate) mod input_actions_editor;

pub struct EditorState {
    pub(crate) external_projects: crate::external_project_ui::State,
    pub(crate) file_drops: crate::asset_db::creation::os_drop::Imports,
    pub(crate) input_actions: input_actions_editor::EditorInputActions,
    pub(crate) audio: audio::input::AudioEditorState,
    pub(crate) mixer: crate::audio_mixer_actions::MixerEditor,
    pub(crate) mixer_scroll: f32,
    pub(crate) mixer_group_picker: Option<me_ecs::Entity>,
    pub(crate) mixer_group_search: String,
    pub(crate) mixer_group_search_focus: bool,
    pub(crate) font_import: crate::font_importer::FontImporter,
    pub(crate) font_settings: crate::font_settings_ui::Settings,
    pub(crate) font_watcher: crate::font_watcher::Watcher,
    pub(crate) font_ui: crate::inspector_font_ui::FontUi,
    pub(crate) localization_authoring: crate::localization_actions::Authoring,
    pub(crate) script_debug: crate::script_debug_ui::ScriptDebugUiState,
    pub(crate) script_reload: crate::script_hot_reload::ScriptReloadEditorState,
    pub(crate) script_ui: crate::inspector_panel::script_ui::ScriptUiState,
    pub dock: DockWorkspace,
    pub show_activity_bar: bool,
    pub dock_drag: Option<DockDragPreview>,
    pub dock_leaf_rects: RefCell<Vec<(String, UiRect)>>,
    pub dock_split_rects: RefCell<Vec<(String, SplitAxis, UiRect)>>,
    pub(crate) tile_brush: crate::controls::tile_brush::TileBrush,
    pub(crate) physics_3d_ui: crate::inspector_components::physics_3d::Physics3dUi,
    pub(crate) tile_preview_clock: crate::tile_anim_scene_preview::EditorTilePreviewClock,
    pub(crate) physics_ui: crate::physics_2d::PhysicsUi,
    pub(crate) composite_scene: crate::composite_scene::CompositeScene,
    pub(crate) polygon_vertices: crate::polygon_vertices::PolygonVertexTool,
    pub(crate) scene_mask_clip: bool,
    pub(crate) particle_preview: crate::particle_preview::ParticlePreview,
    pub(crate) trail_inspector: crate::inspector_panel::trail::Inspector,
    pub(crate) line_renderer_2d: crate::inspector_panel::line_renderer_2d::Inspector,
    pub(crate) particle_inspector: crate::inspector_particle_2d::Inspector,
    pub(crate) particle_3d_inspector: crate::inspector_particle_3d::Inspector,
    pub(crate) graphic_effects: crate::inspector_graphic_effects::Editor,
    pub(crate) image_gradient_draft: Option<crate::inspector_image_fill::gradient::Draft>,
    pub(crate) sprite_adaptive: crate::inspector_2d::adaptive::State,
    pub(crate) canvas_controls: crate::inspector_canvas_controls::ControlUi,
    pub(crate) prefab_ui: crate::inspector_panel::prefab::PrefabUi,
    pub(crate) nested_prefab_asset: crate::inspector_panel::nested_asset::AssetWorkspace,
    pub(crate) prefab_drag: Option<crate::prefab_input::PrefabDrag>,
    pub(crate) raw_image_picker: Option<crate::inspector_raw_image::texture_picker::Picker>,
    pub(crate) raw_image_draft: Option<crate::inspector_raw_image::Draft>,
    pub(crate) raw_image_tint_draft: Option<(me_ecs::Entity, [f32; 4])>,
    pub(crate) canvas_tab_order: RefCell<(UiRect, Vec<(String, UiRect)>)>,
    pub context_dock_target: Option<(String, usize)>,

    pub selected: Option<Entity>,
    pub(crate) entity_selection: crate::scene_ops::multi_selection::Selection,
    pub(crate) lod_views: crate::lod_viewport::LodViewportState,
    pub gizmo_mode: GizmoMode,
    pub handle_space: HandleSpace,
    pub handle_pivot: HandlePivot,
    pub snap_enabled: bool,
    pub snap_increment: f32,
    pub(crate) snap_draft: Option<snap_step::Draft>,
    pub show_grid: bool,
    pub show_gizmos: bool,
    pub(crate) scene_gizmo_types: crate::viewport_scene::gizmo_types::Visibility,
    pub ik2d_show_gizmos: bool,
    pub(crate) ik2d_drag: Option<crate::scene_ik2d_overlay::IkSceneDragSession>,
    pub(crate) ik2d_hover: Option<String>,
    pub(crate) ik2d_expanded_chain: Option<(Entity, u32)>,
    pub scene_is_2d: bool,
    pub(crate) nav: crate::nav_actions::State,
    pub scene_is_iso: bool,
    pub scene_cam_fov: f32,
    // Import previews can temporarily align the view to a scene's own camera.
    pub(crate) preferred_scene_fov: f32,
    pub(crate) scene_view_aspect: std::cell::Cell<f32>,
    pub hovered_gizmo_axis: Option<GizmoAxis>,
    pub is_playing: bool,
    pub is_paused: bool,
    pub(crate) particle_pause_2d: me_vfx::ParticlePause2D,
    // None until the audio host has entered Play. Input can freeze earlier, during startup scripts.
    pub(crate) play_audio_paused: Option<bool>,
    pub play_step_count: u64,
    pub(crate) play_clock: Option<std::time::Instant>,
    pub time_scale: f32,
    pub scene_dirty: bool,
    pub(crate) scene_savepoint: Option<crate::scene_document::savepoint::Savepoint>,
    pub(crate) pending_scene_leave: Option<crate::scene_leave::Pending>,
    pub(crate) edit_snapshot: Option<(SceneAsset, HashMap<u64, u64>)>,
    pub(crate) edit_transactions: Option<me_scene::TransactionLog>,
    pub(crate) pre_play_dirty: bool,
    pub(crate) pending_prefab_reload: bool,
    pub(crate) pre_play_insp_scroll: f32,
    pub(crate) game_input: crate::game_input::GameInput,
    pub(crate) last_valid_game_slot: Option<crate::game_input::GameSlot>,

    pub layout: EditorLayout,
    pub viewport_tab: ViewportTab,
    pub(crate) pre_play_viewport_tab: ViewportTab,
    pub(crate) pre_play_game_camera: Option<Entity>,
    pub(crate) pre_play_maximized: Option<Option<DockTab>>,
    pub game_aspect: GameAspect,
    pub(crate) game_resolution: crate::game_input::resolution::Draft,
    pub game_show_stats: bool,
    pub game_maximize_on_play: bool,
    pub game_mute_audio: bool,
    pub game_show_gizmos: bool,
    pub(crate) game_canvas_warnings: crate::viewport_tabs::canvas_warnings::WarningMenu,
    pub open_menu: OpenMenu,
    pub submenu_id: Option<String>,
    pub(crate) menu_navigation: crate::menu_engine::navigation::Navigation,
    pub(crate) canvas_picker: Option<String>,
    pub(crate) camera_field_owner: Option<(Entity, me_render::Camera3D)>,
    pub(crate) camera_picker_owner: Option<Entity>,
    pub(crate) scaler_picker: crate::inspector_2d_actions::screen_match::Picker,
    pub(crate) canvas_swap: crate::inspector_canvas_sprite_swap::Inspector,
    pub(crate) canvas_picker_page: usize,
    pub(crate) event_trigger_picker: Option<(Entity, u64)>,
    pub(crate) sprite_browser: crate::inspector_2d::sprite_browser::Browser,
    pub(crate) text_overflow_picker_owner: Option<Entity>,
    pub(crate) inline_sprite_inspector: crate::inspector_2d::inline_sprites::AuthorState,
    pub(crate) standard_dropdown_page: Option<(Entity, usize)>,
    pub(crate) canvas_nav: crate::canvas_nav_actions::CanvasNavView,
    pub(crate) canvas_pick_modifiers: [bool; 2],
    pub(crate) canvas_replace_draft: bool,
    pub(crate) virtual_list_template_caret: usize,
    pub(crate) sprite_ui: crate::sprite_authoring_ui::State,
    pub(crate) sprite_import: Option<crate::sprite_importer::SpriteImportDraft>,
    pub(crate) native_sprite_preview: crate::sprite_importer::native::Preview,
    pub(crate) sprite_live_source: RefCell<crate::sprite_importer::live::Cache>,
    pub(crate) skin2d: crate::inspector_skin2d::State,
    pub(crate) sprite_normal_preview: crate::sprite_importer::normal_map::Preview,
    pub(crate) sprite_normal_search: String,
    pub(crate) sprite_normal_runtime: std::collections::HashMap<me_asset::SpriteKey, me_render::sprite_normal_assets::SpriteNormalStatus>,
    pub(crate) sprite_normal_status: std::cell::RefCell<crate::sprite_importer::normal_map::Catalog>,
    pub(crate) render_texture: crate::render_texture_actions::Authoring,
    pub(crate) sprite_atlas: Option<crate::sprite_atlas_ui::AtlasDraft>,
    pub(crate) pending_sprite_leave: Option<crate::sprite_draft_leave::PendingLeave>,
    pub(crate) project_sprite_slice: u32,
    pub(crate) expanded_project_sprites: crate::project_panel::rows::SheetExpansion,
    pub(crate) layout_inspector: crate::canvas_layout_actions::LayoutInspector,
    pub(crate) canvas_fields_folded: std::collections::HashSet<&'static str>,
    pub(crate) rect_tool: bool,
    pub(crate) rect_tool_status: RefCell<Option<String>>,
    pub(crate) scene_lighting_2d: bool,
    pub(crate) camera_follow: crate::inspector_camera_follow_2d::State,
    pub(crate) virtual_camera: crate::inspector_virtual_camera_2d::State,
    pub(crate) camera_stack: crate::inspector_camera_stack_2d::State,
    pub(crate) lod_inspector: crate::inspector_lod_group::State,
    pub(crate) camera_follow_gizmo: crate::camera_follow_gizmos::State,
    pub(crate) lighting_gizmo: crate::lighting_2d_gizmos::State,
    pub(crate) sprite_mask_samples: crate::canvas_preview::SpriteMaskAuthoringSamples,
    pub(crate) lighting_slider: Option<crate::lighting_2d_actions::SliderBefore2D>,
    pub(crate) sorting_group: crate::inspector_sorting_group::actions::Authoring,
    pub(crate) component_search: crate::component_search::Search,
    /// Only set while executing an enabled command from the top Component menu.
    /// Closing a popup inside a command must not redirect its remaining edits.
    pub(crate) component_command_target: Option<Entity>,
    pub(crate) sorting_scene: crate::sorting_group_gizmos::SceneSortingUi,
    pub(crate) lighting_number: Option<crate::lighting_2d_actions::NumberDrag>,
    pub(crate) lighting_poly_scroll: f32,
    pub(crate) lighting_gizmo_cursor: [f32; 2],
    pub(crate) lighting_view_origin: std::cell::Cell<[f32; 2]>,
    pub(crate) lighting_stats: crate::lighting_2d_panel::PreviewStats,
    pub(crate) lighting_sprite_textures: crate::lighting_2d_geometry::SpriteTextures,
    pub(crate) lighting_game_tooltip: std::cell::Cell<Option<[u32; 2]>>,
    pub(crate) sprite_drop_hint: bool,
    pub(crate) hier_drag_cursor: [f32; 2],
    pub(crate) hier_drop_invalid: bool,
    pub(crate) scene_ctx_point_2d: Option<me_base::Vec3>,
    pub context_anchor_id: String,
    pub focus_panel: FocusPanel,
    pub(crate) tile_asset_draft: crate::inspector_panel::tile_inspector_actions::TileAssetState,
    pub(crate) rule_tile: crate::rule_tile_actions::RuleTileState,
    pub(crate) tile_palette: crate::tile_palette::TilePalette,

    // Legacy sidebar split + component fold states
    pub left_split_ratio: f32,
    pub show_sidebar_assets: bool,
    pub fold_hierarchy: bool,
    pub fold_assets: bool,
    pub fold_transform: bool,
    pub fold_mesh_filter: bool,
    pub fold_mesh: bool,
    pub fold_material: bool,
    pub fold_light: bool,
    pub fold_directional_light: bool,
    pub fold_point_light: bool,
    pub fold_camera: bool,
    pub fold_rigidbody: bool,
    pub fold_collider: bool,
    pub fold_audio: bool,
    pub fold_timeline: bool,
    pub fold_animator: bool,
    pub inspector_locked: bool,
    pub locked_entity: Option<Entity>,
    pub(crate) asset_preview: crate::inspector_components::static_preview::State,
    pub(crate) locked_asset: Option<crate::inspector_panel::asset_lock::LockedAsset>,
    pub uniform_scale_lock: bool,
    pub show_material_preview: bool,
    pub preview_mode: PreviewMode,
    pub preview_debug: DebugViewMode,
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub preview_zoom: f32,
    pub mesh_registry_snapshot: Vec<MeshMetadata>,
    pub inspected_glb_meta: RefCell<Option<(PathBuf, MeshMetadata)>>,
    pub(crate) skin_ui: crate::inspector_skinned_3d::SkinUi,
    pub(crate) surface_preview: crate::surface_preview::Authoring,
    pub custom_textures: Vec<(String, u32, bool)>,

    pub color_target: Option<ColorTarget>,
    pub(crate) canvas_color_owner: Option<(crate::canvas_color::CanvasColor, Entity)>,
    pub(crate) color_wheel: crate::color_picker::wheel::Wheel,
    pub context_comp: Option<CompKind>,
    pub(crate) canvas_control_menu_revision: u64,
    pub(crate) component_menu_owner: Option<crate::inspector_actions::components::MenuOwner>,
    pub(crate) inspector_folds: crate::inspector_actions::folds::State,
    pub(crate) inspector_order: crate::inspector_actions::components::order::State,
    pub copied_entity: Option<SceneSubtree>,
    pub copied_transform: Option<LocalTransform>,
    pub(crate) copied_component: Option<crate::inspector_actions::components::Clipboard>,
    pub(crate) component_paste_new: crate::inspector_actions::components::paste_as_new::State,
    pub clipboard_text: String,
    pub scene_ctx_hit: Option<(Entity, Vec3)>,
    pub(crate) scene_ctx_front: Option<Vec3>,
    pub(crate) scene_ctx_ground: Option<Vec3>,
    pub insp_name_draft: String,
    pub numeric_field: Option<String>,
    pub(crate) transform_number_owner: Option<Entity>,
    pub(crate) raycast_padding_owner: Option<(Entity, u32)>,
    pub numeric_draft: String,
    pub active_scene_name: String,
    pub active_scene_path: Option<std::path::PathBuf>,
    pub(crate) opened_scene_title: Option<(std::path::PathBuf, String)>,
    pub(crate) scene_disk_revision: Option<(std::path::PathBuf, blake3::Hash)>,
    pub(crate) scene_meta_identity: Option<(std::path::PathBuf, SceneMetaIdentity)>,
    pub(crate) recent_scenes: crate::scene_document::open_recent::History,
    pub(crate) scene_open: Option<crate::scene_document::open_recent::Picker>,
    pub(crate) scene_save_as: Option<crate::scene_document::save_as::Draft>,
    pub(crate) scene_save_conflict: Option<&'static str>,

    pub hovered: String,
    pub hier_scroll: f32,
    pub assets_scroll: f32,
    pub project_scroll: f32,
    pub console_scroll: f32,
    pub insp_scroll: f32,
    pub last_click: Option<(String, Instant)>,
    pub scroll_max: Cell<[f32; 4]>,
    pub window_action: Option<WindowAction>,
    pub gpu_label: String,

    pub cam_target: Vec3,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_distance: f32,

    pub focused_input: FocusedInput,
    pub hierarchy_search: String,
    pub(crate) scene_references: Option<crate::asset_db::scene_refs::Results>,
    pub asset_search: String,
    pub project_search: String,
    pub console_search: String,
    pub agent_draft: String,
    pub ime_preedit: String,

    pub collapsed_nodes: HashSet<u64>,
    pub hidden_entities: HashSet<u64>,
    pub locked_entities: HashSet<u64>,
    pub rename_entity: Option<Entity>,
    pub rename_draft: String,
    pub rename_asset_path: Option<PathBuf>,
    pub(crate) rename_asset_source: Option<crate::asset_db::relocation::MoveSource>,
    pub asset_rename_draft: String,
    pub context_pos: [f32; 2],
    pub hier_drag_entity: Option<Entity>,
    pub hier_drop_target: Option<u64>,
    pub visible_hier_order: RefCell<Vec<Entity>>,

    pub project_root: PathBuf,
    pub assets_root: PathBuf,
    pub current_dir: PathBuf,
    pub(crate) project_path_history: crate::project_panel::pathnav::History,
    pub disk_entries: Vec<DiskAssetEntry>,
    pub(crate) expanded_dirs: crate::project_panel::folders::Expansion,
    pub(crate) project_folders: crate::project_panel::folders::Cache,
    pub(crate) asset_refresh: crate::asset_db::refresh::Refresh,
    pub asset_index: Vec<DiskAssetEntry>,
    pub(crate) asset_index_revision: u64,
    pub(crate) pmat_index: crate::physics_material_2d::Index,
    pub(crate) pmat_drafts: crate::physics_material_2d::asset::Drafts,
    pub(crate) project_rows: crate::project_panel::rows::Cache,
    pub(crate) project_footer: crate::project_panel::FooterSelection,
    pub(crate) project_display_revision: crate::project_panel::hit::DisplayRevision,
    pub(crate) project_keyboard_cursor: Option<crate::project_panel::rows::Cursor>,
    pub(crate) project_selection: crate::project_panel::selection::Selection,
    pub(crate) project_results: RefCell<Option<crate::asset_db::ProjectResults>>,
    pub(crate) prefab_asset_inspection: std::cell::RefCell<Option<crate::asset_db::PrefabAssetInspection>>,
    pub(crate) prefab_asset_focus: bool,
    pub(crate) sprite_picker_guid_indices: HashMap<AssetGuid, Option<usize>>,
    pub(crate) project_sprite_sources: HashMap<PathBuf, crate::asset_db::ProjectSpriteSource>,
    pub(crate) missing_sprite_references: HashSet<(Option<AssetGuid>, String, u32)>,
    pub asset_children: HashMap<PathBuf, Vec<usize>>,
    pub project_favorite: Option<AssetFavorite>,
    pub(crate) project_bookmarks: crate::project_panel::favorites::Bookmarks,
    pub project_type_filter: AssetTypeFilter,
    pub project_two_column: bool,
    pub(crate) project_split: crate::project_panel::split::ColumnSplit,
    pub selected_asset: Option<PathBuf>,
    pub project_zoom: f32,

    pub console_show_info: bool,
    pub console_show_warn: bool,
    pub console_show_err: bool,
    pub console_show_timestamp: bool,
    pub(crate) console_page_rows: Cell<usize>,
    pub console_collapse: bool,
    pub console_clear_on_play: bool,
    pub(crate) console_clear_on_build: bool,
    pub(crate) console_clear_on_reload: bool,
    console_log_count: u64,
    pub console_error_pause: bool,
    // log() has no App. Complete world-side cancellation at the diagnostics boundary.
    pub(crate) console_pause_pending: bool,
    pub(crate) console_lookup: Option<crate::console_panel::Lookup>,
    pub console_selected: Option<usize>,
    pub console_logs: VecDeque<ConsoleEntry>,
    pub frame_ms_history: VecDeque<f32>,
    pub profiler_recording: bool,
    pub profiler_target_fps: f32,
    pub tools: ToolWindowState,
    pub(crate) preview_lighting: crate::preview_lighting::History,
    pub(crate) anim2d: crate::timeline_2d_actions::Timeline2D,
    pub(crate) animator2d: crate::inspector_anim2d::ControllerDocuments,
    pub active_modal: ActiveModal,
    pub(crate) undo_history_page: usize,
    pub(crate) pending_asset_delete: Option<crate::asset_db::trash::PendingDelete>,
    pub(crate) restore_probe: RefCell<Option<crate::asset_db::trash::RestoreProbe>>,
    pub settings_category: SettingsCategory,
    pub(crate) build_scenes: crate::build_scenes::Draft,
    pub(crate) player_build: crate::player_build::BuildState,
    pub build_target: BuildTarget,
    pub build_dev: bool,
    started_at: Instant,

    pub agent: AgentOrchestrator,
    pub(crate) agent_ui: agent::AgentUi,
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
        let assets_root = root.join("assets");
        let _ = std::fs::create_dir_all(&assets_root);
        Self::for_project(root, assets_root)
    }
}

impl EditorState {
    pub(crate) fn set_play_paused(&mut self, paused: bool) {
        self.is_paused = paused;
        self.sync_particle_play_pause();
        if !paused { self.console_pause_pending = false; }
    }

    pub(crate) fn sync_particle_play_pause(&self) -> bool {
        let frozen = self.is_playing && !self.game_live();
        self.particle_pause_2d.set(frozen);
        frozen
    }

    pub(crate) fn pause_for_console_error(&mut self) {
        if !self.is_playing || !self.console_error_pause { return; }
        // Closing a frame capture must not undo an error pause.
        self.frame_debug_pause_override();
        self.set_play_paused(true);
        self.play_clock = None;
        self.release_game_input();
        self.console_pause_pending = true;
    }

    pub(crate) fn for_project(root: PathBuf, assets_root: PathBuf) -> Self {
        let snap_increment = snap_step::load(&root);
        let console_clears = crate::console_panel::auto_clear::Preferences::load(&root);
        let project_bookmarks = crate::project_panel::favorites::Bookmarks::load(&root);
        let (project_two_column, project_zoom) = crate::project_panel::split::load_view(&root);
        let (dock, layout, game) = match game_layout::load(&root) {
            Ok(saved) => (saved.dock, EditorLayout::Custom, saved.game),
            Err(_) => (DockWorkspace::default_editor_layout(), EditorLayout::Default, None),
        };
        let mut s = Self {
            external_projects: Default::default(),
            file_drops: Default::default(),
            font_import: Default::default(), font_settings: Default::default(),
            font_watcher: Default::default(), font_ui: Default::default(), localization_authoring: Default::default(),
            dock,
            show_activity_bar: false,
            dock_drag: None,
            dock_leaf_rects: RefCell::new(Vec::new()),
            dock_split_rects: RefCell::new(Vec::new()),
            tile_brush: Default::default(),
            physics_3d_ui: Default::default(),
            tile_preview_clock: Default::default(),
            physics_ui: Default::default(),
            composite_scene: Default::default(),
            polygon_vertices: Default::default(),
            scene_mask_clip: true,
            particle_preview: Default::default(),
            particle_inspector: Default::default(),
            particle_3d_inspector: Default::default(),
            trail_inspector: Default::default(),
            line_renderer_2d: Default::default(),
            graphic_effects: Default::default(),
            image_gradient_draft: None,
            canvas_controls: Default::default(),
            prefab_ui: Default::default(),
            nested_prefab_asset: Default::default(),
            prefab_drag: None,
            raw_image_picker: None,
            raw_image_draft: None,
            raw_image_tint_draft: None,
            canvas_tab_order: RefCell::default(),
            sprite_adaptive: Default::default(),
            context_dock_target: None,
            selected: None,
            entity_selection: Default::default(),
            lod_views: Default::default(),
            gizmo_mode: GizmoMode::Translate,
            handle_space: HandleSpace::Global,
            handle_pivot: HandlePivot::Pivot,
            snap_enabled: false,
            snap_increment,
            snap_draft: None,
            show_grid: true,
            show_gizmos: true,
            scene_gizmo_types: Default::default(),
            ik2d_show_gizmos: true,
            ik2d_drag: None,
            ik2d_hover: None,
            ik2d_expanded_chain: None,
            scene_is_2d: false,
            nav: Default::default(),
            scene_is_iso: false,
            scene_cam_fov: crate::scene_camera::DEFAULT_FOV,
            preferred_scene_fov: crate::scene_camera::DEFAULT_FOV,
            scene_view_aspect: std::cell::Cell::new(16.0 / 9.0),
            hovered_gizmo_axis: None,
            is_playing: false,
            is_paused: false,
            particle_pause_2d: Default::default(),
            play_audio_paused: None,
            play_step_count: 0,
            play_clock: None,
            time_scale: 1.0,
            scene_dirty: false,
            scene_savepoint: None,
            pending_scene_leave: None,
            edit_snapshot: None,
            edit_transactions: None,
            pre_play_dirty: false,
            pending_prefab_reload: false,
            pre_play_insp_scroll: 0.0,
            game_input: Default::default(),
            last_valid_game_slot: None,
            layout,
            viewport_tab: ViewportTab::Scene,
            pre_play_viewport_tab: ViewportTab::Scene,
            pre_play_game_camera: None,
            pre_play_maximized: None,
            game_aspect: GameAspect::Free,
            game_resolution: Default::default(),
            game_show_stats: false,
            game_maximize_on_play: false,
            game_mute_audio: false,
            game_show_gizmos: false,
            game_canvas_warnings: Default::default(),
            open_menu: OpenMenu::None,
            submenu_id: None,
            menu_navigation: Default::default(),
            canvas_picker: None,
            camera_field_owner: None,
            camera_picker_owner: None,
            scaler_picker: Default::default(),
            canvas_swap: Default::default(),
            canvas_picker_page: 0,
            event_trigger_picker: None,
            sprite_browser: Default::default(),
            text_overflow_picker_owner: None,
            inline_sprite_inspector: Default::default(),
            standard_dropdown_page: None,
            canvas_nav: Default::default(),
            canvas_pick_modifiers: [false; 2],
            canvas_replace_draft: false,
            virtual_list_template_caret: 0,
            sprite_ui: Default::default(),
            sprite_import: None,
            native_sprite_preview: Default::default(),
            sprite_live_source: RefCell::default(),
            skin2d: Default::default(),
            sprite_normal_preview: Default::default(),
            sprite_normal_search: String::new(),
            sprite_normal_runtime: Default::default(),
            sprite_normal_status: Default::default(),
            audio: Default::default(),
            mixer: crate::audio_mixer_actions::MixerEditor::load(&root),
            mixer_scroll: 0.0,
            mixer_group_picker: None,
            mixer_group_search: String::new(),
            mixer_group_search_focus: false,
            render_texture: Default::default(),
            sprite_atlas: None,
            pending_sprite_leave: None,
            project_sprite_slice: 0,
            expanded_project_sprites: Default::default(),
            layout_inspector: Default::default(),
            canvas_fields_folded: ["Fold_RectAnchors", "Fold_UiTextExtra", "Fold_ImageRaycastPadding", "Fold_TextRaycastPadding"].into(),
            rect_tool: false,
            rect_tool_status: Default::default(),
            scene_lighting_2d: true,
            camera_follow: Default::default(),
            virtual_camera: Default::default(),
            camera_stack: Default::default(),
            lod_inspector: Default::default(),
            camera_follow_gizmo: Default::default(),
            sprite_mask_samples: Default::default(),
            lighting_gizmo: Default::default(),
            lighting_slider: None,
            sorting_group: Default::default(),
            component_search: Default::default(),
            component_command_target: None,
            sorting_scene: Default::default(),
            lighting_number: None,
            lighting_poly_scroll: 0.0,
            lighting_gizmo_cursor: [0.0; 2],
            lighting_view_origin: Default::default(),
            lighting_stats: Default::default(),
            lighting_sprite_textures: Default::default(),
            lighting_game_tooltip: Default::default(),
            sprite_drop_hint: false,
            hier_drag_cursor: [0.0; 2],
            hier_drop_invalid: false,
            scene_ctx_point_2d: None,
            context_anchor_id: String::new(),
            focus_panel: FocusPanel::Hierarchy,
            tile_asset_draft: Default::default(),
            rule_tile: Default::default(),
            tile_palette: Default::default(),
            left_split_ratio: 0.56,
            show_sidebar_assets: false,
            fold_hierarchy: false,
            fold_assets: false,
            fold_transform: false,
            fold_mesh_filter: false,
            fold_mesh: false,
            fold_material: false,
            fold_light: false,
            fold_directional_light: false,
            fold_point_light: false,
            fold_camera: false,
            fold_rigidbody: false,
            fold_collider: false,
            fold_audio: false,
            fold_timeline: false,
            fold_animator: false,
            inspector_locked: false,
            locked_entity: None,
            asset_preview: Default::default(),
            locked_asset: None,
            uniform_scale_lock: false,
            show_material_preview: true,
            preview_mode: PreviewMode::Mesh,
            preview_debug: DebugViewMode::Lit,
            preview_yaw: 0.42,
            preview_pitch: -0.22,
            preview_zoom: 1.0,
            mesh_registry_snapshot: Vec::new(),
            inspected_glb_meta: RefCell::new(None),
            skin_ui: Default::default(),
            surface_preview: Default::default(),
            custom_textures: Vec::new(),
            color_target: None,
            canvas_color_owner: None,
            color_wheel: Default::default(),
            context_comp: None,
            canvas_control_menu_revision: 0,
            component_menu_owner: None,
            inspector_folds: Default::default(),
            inspector_order: crate::inspector_actions::components::order::State::load(&root),
            copied_entity: None,
            copied_transform: None,
            copied_component: None,
            component_paste_new: Default::default(),
            clipboard_text: String::new(),
            scene_ctx_hit: None,
            scene_ctx_front: None,
            scene_ctx_ground: None,
            insp_name_draft: String::new(),
            numeric_field: None,
            transform_number_owner: None,
            raycast_padding_owner: None,
            numeric_draft: String::new(),
            active_scene_name: "Main.mscene.ron".into(),
            active_scene_path: None,
            opened_scene_title: None,
            scene_disk_revision: None,
            scene_meta_identity: None,
            recent_scenes: Default::default(),
            scene_open: None,
            scene_save_as: None,
            scene_save_conflict: None,
            hovered: String::new(),
            hier_scroll: 0.0,
            assets_scroll: 0.0,
            project_scroll: 0.0,
            script_debug: Default::default(),
            script_reload: Default::default(),
            script_ui: Default::default(),
            console_scroll: 0.0,
            insp_scroll: 0.0,
            last_click: None,
            scroll_max: Cell::new([0.0; 4]),
            window_action: None,
            gpu_label: String::new(),
            cam_target: crate::scene_camera::DEFAULT_TARGET,
            cam_yaw: crate::scene_camera::DEFAULT_ANGLES.0,
            cam_pitch: crate::scene_camera::DEFAULT_ANGLES.1,
            cam_distance: crate::scene_camera::DEFAULT_DISTANCE,
            focused_input: FocusedInput::None,
            hierarchy_search: String::new(),
            scene_references: None,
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
            rename_asset_path: None,
            rename_asset_source: None,
            asset_rename_draft: String::new(),
            context_pos: [120.0, 120.0],
            hier_drag_entity: None,
            hier_drop_target: None,
            visible_hier_order: RefCell::new(Vec::new()),
            input_actions: input_actions_editor::EditorInputActions::new(&root),
            project_split: crate::project_panel::split::ColumnSplit::load(&root),
            project_root: root,
            current_dir: assets_root.clone(),
            project_path_history: Default::default(),
            assets_root,
            disk_entries: Vec::new(),
            expanded_dirs: Default::default(),
            project_folders: Default::default(),
            asset_refresh: Default::default(),
            asset_index: Vec::new(),
            asset_index_revision: 0,
            pmat_index: Default::default(),
            pmat_drafts: Default::default(),
            project_rows: Default::default(),
            project_footer: Default::default(),
            project_display_revision: Default::default(),
            project_keyboard_cursor: None,
            project_selection: Default::default(),
            project_results: RefCell::new(None),
            prefab_asset_inspection: Default::default(),
            prefab_asset_focus: false,
            sprite_picker_guid_indices: HashMap::new(),
            project_sprite_sources: HashMap::new(),
            missing_sprite_references: HashSet::new(),
            asset_children: HashMap::new(),
            project_favorite: None,
            project_bookmarks,
            project_type_filter: AssetTypeFilter::All,
            project_two_column,
            selected_asset: None,
            project_zoom,
            console_show_info: true,
            console_show_warn: true,
            console_show_err: true,
            console_show_timestamp: true,
            console_page_rows: Cell::new(1),
            console_collapse: false,
            console_clear_on_play: console_clears.play,
            console_clear_on_build: console_clears.build,
            console_clear_on_reload: console_clears.reload,
            console_log_count: 0,
            console_error_pause: false,
            console_pause_pending: false,
            console_lookup: None,
            console_selected: None,
            console_logs: VecDeque::with_capacity(256),
            frame_ms_history: VecDeque::with_capacity(64),
            profiler_recording: true,
            profiler_target_fps: 60.0,
            tools: ToolWindowState::default(),
            preview_lighting: Default::default(),
            anim2d: Default::default(),
            animator2d: Default::default(),
            active_modal: ActiveModal::None,
            undo_history_page: 0,
            pending_asset_delete: None,
            restore_probe: Default::default(),
            settings_category: SettingsCategory::QualityUrp,
            build_scenes: Default::default(),
            player_build: Default::default(),
            build_target: BuildTarget::WindowsX64,
            build_dev: true,
            started_at: Instant::now(),
            agent: {
                let mut agent = AgentOrchestrator::new();
                agent.sessions.active_mut().mode = me_agent::AgentMode::Ask;
                agent
            },
            agent_ui: Default::default(),
            agent_kernel: AgentKernel::new(AgentSandboxConfig::default()),
            show_sessions_drawer: false,
            status_message: "Ready".into(),
            last_frame_ms: 0.0,
            render_cpu_ms: 0.0,
            fps_ewma: 0.0,
        };
        if let Some(game) = game { game.install(&mut s); }
        let root_dir = s.assets_root.clone();
        s.expanded_dirs.insert(root_dir.clone());
        let scenes_sub = root_dir.join("scenes");
        if scenes_sub.is_dir() {
            s.expanded_dirs.insert(scenes_sub);
        }
        s.font_settings.reload(&s.project_root);
        s.refresh_assets();
        // Auto-expand top-level asset folders (e.g. orca-bistro / orca-suntemple) and their `scenes`
        // subfolder so all scenes are immediately visible in the left `assets` tree on launch.
        if let Some(top_kids) = s.asset_children.get(&root_dir).cloned() {
            for idx in top_kids {
                let p = s.asset_index[idx].path.clone();
                if s.asset_index[idx].is_dir {
                    s.expanded_dirs.insert(p.clone());
                    let sc = p.join("scenes");
                    if sc.is_dir() {
                        s.expanded_dirs.insert(sc);
                    }
                }
            }
        }
        s.log("INFO", "MEngine v2 Unity-aligned native editor ready");
        s.log("INFO", format!("Asset database mounted at {}", s.rel_path(&s.assets_root.clone())));
        s
    }
    pub fn apply_layout(&mut self, layout: EditorLayout) {
        self.layout = layout;
        self.dock = match layout {
            EditorLayout::Default | EditorLayout::Custom => DockWorkspace::default_editor_layout(),
            EditorLayout::TwoByThree => DockWorkspace::unity_two_by_three_layout(),
            EditorLayout::Tall => DockWorkspace::unity_tall_layout(),
            EditorLayout::Wide => DockWorkspace::unity_wide_layout(),
        };
        self.log("INFO", format!("Switched Unity layout -> {}", layout.label()));
    }

    pub fn open_dock_panel(&mut self, id: &str, title: &str, siblings: &[&str]) {
        self.dock.focus_or_open_tab(DockTab::new(id, title, id != "scene_view"), siblings);
    }

    pub(crate) fn focused_dock_panel(&self) -> (&'static str, &'static str) {
        match self.focus_panel {
            FocusPanel::Scene => ("scene_view", "Scene"),
            FocusPanel::Game => ("game_view", "Game"),
            FocusPanel::Hierarchy => ("hierarchy", "Hierarchy"),
            FocusPanel::Project | FocusPanel::Assets => ("project", "Project"),
            FocusPanel::Inspector | FocusPanel::SpriteAssetInspector => ("inspector", "Inspector"),
            FocusPanel::SpriteEditor => ("sprite_editor", "Sprite Editor"),
            FocusPanel::Console => ("console", "Console"),
            FocusPanel::Timeline => ("timeline", "Timeline"),
            FocusPanel::Animator => ("animator", "Animator"),
            FocusPanel::AudioMixer => ("audio_mixer", "Audio Mixer"),
            FocusPanel::FrameDebugger => ("frame_debugger", "Frame Debugger"),
            FocusPanel::Profiler => ("profiler", "Profiler"),
            FocusPanel::InputActions => (input_actions_editor::ID, input_actions_editor::TITLE),
            FocusPanel::TilePalette => (crate::tile_palette::ID, crate::tile_palette::TITLE),
        }
    }

    pub fn toggle_maximize_focused_panel(&mut self) {
        if self.focus_panel == FocusPanel::Console && !self.dock.is_tab_active("console") {
            crate::console_panel::reconcile_dock_focus(self);
            return;
        }
        let (id, title) = self.focused_dock_panel();
        self.dock.toggle_maximize(DockTab::new(id, title, id != "scene_view"));
        self.log(
            "INFO",
            if self.dock.maximized.is_some() {
                format!("Maximized '{title}' (Shift+Space to restore)")
            } else {
                "Restored Dock layout".into()
            },
        );
    }

    pub(crate) fn clear_scene_context(&mut self) {
        self.scene_ctx_hit = None;
        self.scene_ctx_front = None;
        self.scene_ctx_ground = None;
        self.scene_ctx_point_2d = None;
    }

    pub fn close_menus(&mut self) {
        if crate::inspector_panel::prefab::apply::writing(self) { return; }
        self.restore_probe.get_mut().take();
        self.clear_scene_context();
        if matches!(self.open_menu, OpenMenu::AlbedoTexPick | OpenMenu::NormalTexPick) { self.skin_ui.mesh_menu_owner = None; }
        if crate::inspector_2d::sprite_browser::active(self) { self.ime_preedit.clear(); }
        self.sprite_browser = Default::default();
        self.raw_image_picker = None;
        self.color_wheel.reset_interaction();
        if self.raw_image_tint_draft.take().is_some() { self.color_target = None; }
        crate::inspector_standard_control_actions::close_scrollbar_picker(self);
        crate::canvas_layout_actions::aspect::close_picker(self);
        crate::inspector_2d::text_overflow::close_picker(self);
        crate::inspector_canvas_sprite_swap::close_picker(self);
        self.canvas_controls.mask_picker_owner = None;
        crate::physics_2d::interpolation::close_picker(self);
        crate::inspector_panel::trail::close_popup(self);
        crate::inspector_image_fill::gradient::cancel(self);
        if matches!(self.color_target, Some(ColorTarget::GraphicEffect(_))) { crate::inspector_graphic_effects::cancel(self); }
        self.prefab_ui.apply.close();
        crate::inspector_panel::tile_inspector_actions::input::finish_tint(self);
        self.tile_asset_draft.picker_anchor = None;
        audio::input::closed_clip_picker(self);
        self.audio.search_focused = false;
        crate::rule_tile_actions::finish_tint(self);
        self.tile_brush.menu_open = false;
        if self.open_menu == OpenMenu::AddComponent { self.ime_preedit.clear(); }
        // The search field lives inside the popup. Leaving its id here steals the
        // first Tab from the newly added component, even after the popup is gone.
        if self.canvas_controls.focus.as_deref() == Some(crate::component_search::INPUT) {
            self.canvas_controls.focus = None;
        }
        self.component_search = Default::default();
        self.inspector_folds.menu_owner = None;
        self.component_menu_owner = None;
        self.skin2d.joint_picker = None;
        self.open_menu = OpenMenu::None;
        self.inline_sprite_inspector.close_picker();
        self.event_trigger_picker = None;
        crate::inspector_particle_2d::collision::popup::dismiss(self);
        self.physics_3d_ui.clear_popup();
        self.physics_ui.dismiss_popups();
        self.physics_ui.dismiss_composite_picker();
        self.rule_tile.picker_anchor = None;
        self.script_ui.popup = None;
        self.camera_follow.picker = None;
        crate::render_texture_actions::dismiss(self);
        crate::inspector_camera_stack_2d::dismiss_popup(self);
        if self.font_ui.picker.take().is_some() { self.ime_preedit.clear(); }
        self.localization_authoring.picker = None;
        if self.focused_input == FocusedInput::CameraFollowTargetSearch { self.focused_input = FocusedInput::None; self.ime_preedit.clear(); }
        if self.focused_input == FocusedInput::ScriptMenuSearch { self.focused_input = FocusedInput::None; }
        if matches!(self.focused_input, FocusedInput::PhysicsBodySearch | FocusedInput::PhysicsMaterialSearch) {
            self.focused_input = FocusedInput::None;
            self.ime_preedit.clear();
        }
        self.submenu_id = None;
        self.menu_navigation.reset();
    }

    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.push_console(level, msg.into(), None, true);
    }

    pub(crate) fn push_console(&mut self, level: &'static str, message: String, origin: Option<me_script::ScriptLogOrigin>, auto_pause: bool) {
        let level = match level { "ERROR" => "ERR", "WARNING" => "WARN", other => other };
        self.status_message = message.clone();
        if self.console_logs.len() >= 256 {
            self.console_logs.pop_front();
            if let Some(lookup) = &mut self.console_lookup {
                lookup.evict_first();
            }
            if let Some(index) = self.console_selected {
                self.console_selected = index.checked_sub(1);
                if self.console_selected.is_none() {
                    self.script_ui.console_detail_scroll = 0;
                }
            }
        }
        let t = self.started_at.elapsed();
        let secs = t.as_secs();
        let time = format!("{:02}:{:02}:{:02}.{:03}", secs / 3600, (secs / 60) % 60, secs % 60, t.subsec_millis());
        self.console_logs.push_back(ConsoleEntry { time, level, message, origin });
        self.console_log_count += 1;
        if auto_pause && level == "ERR" { self.pause_for_console_error(); }
    }

    pub fn register_click(&mut self, id: &str) -> bool {
        let now = Instant::now();
        let dbl = matches!(&self.last_click, Some((prev, t)) if prev == id && now.duration_since(*t).as_millis() < 400);
        self.last_click = if dbl { None } else { Some((id.to_owned(), now)) };
        dbl
    }

    pub(crate) fn console_checkpoint(&self) -> u64 {
        self.console_log_count
    }

    /// Discard old history after an asynchronous start while retaining any newer messages.
    pub(crate) fn clear_console_before(&mut self, checkpoint: u64) {
        let retain = self.console_log_count.saturating_sub(checkpoint);
        let old = self.console_logs.len().saturating_sub(usize::try_from(retain).unwrap_or(usize::MAX));
        if old == 0 { return; }
        drop(self.console_logs.drain(..old));
        if self.console_logs.is_empty() {
            crate::console_panel::reset_scroll(self);
        } else if let Some(lookup) = &mut self.console_lookup {
            for _ in 0..old { lookup.evict_first(); }
        }
        if let Some(index) = self.console_selected {
            self.console_selected = index.checked_sub(old);
            if self.console_selected.is_none() { self.script_ui.console_detail_scroll = 0; }
        }
    }

    pub fn clear_console(&mut self) {
        self.console_logs.clear();
        crate::console_panel::reset_scroll(self);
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

    pub(crate) fn component_menu_target(&self) -> Option<Entity> {
        if self.open_menu == OpenMenu::Component {
            self.selected.filter(|_| !self.multi_selected())
        } else {
            self.inspected_entity()
        }
    }

    pub fn inspected_entity(&self) -> Option<Entity> {
        if let Some(target) = self.component_command_target { return Some(target); }
        if self.multi_selected() && !self.inspector_locked { return None; }
        if self.inspector_locked {
            if self.locked_asset.is_some() { None } else { self.locked_entity.or(self.selected) }
        } else {
            self.selected
        }
    }
}
