//! Dedicated state & telemetry snapshots for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: 300-frame redraw stage history and frame selection
//! - `Timeline / Animation`: `🔴` Auto-Keying Record mode, `Dopesheet | Curves` view, and keyframe selection/drag
//! - `Animator`: Blueprint state-machine pan/selection, `Layers | Parameters` sidebar, interactive transition authoring
//! - `Lighting`: 3-tab `Environment | Realtime Lights | Post-Processing` controls (Fog, IBL, Bloom, SSAO, Exposure).

use me_anim::TimelinePlayer;
use me_app::App;
use me_ecs::Entity;
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_PROFILER_FRAMES: usize = 300;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CpuStage {
    Update,
    Ui,
    PrepareViews,
    Acquire,
    EncodeSubmit,
    Present,
}

impl CpuStage {
    pub(crate) const ALL: [Self; 6] = [
        Self::Update, Self::Ui, Self::PrepareViews, Self::Acquire, Self::EncodeSubmit, Self::Present,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Update => "Editor update",
            Self::Ui => "Build UI and collect paint",
            Self::PrepareViews => "Prepare views",
            Self::Acquire => "Acquire surface texture",
            Self::EncodeSubmit => "Encode and submit",
            Self::Present => "Present",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Update => "Update",
            Self::Ui => "Ui",
            Self::PrepareViews => "PrepareViews",
            Self::Acquire => "Acquire",
            Self::EncodeSubmit => "EncodeSubmit",
            Self::Present => "Present",
        }
    }
}

#[derive(Default, Clone, Debug)]
pub(crate) struct CpuStageTimes {
    stages: [Option<f32>; 6],
    pub(crate) details: crate::profiler_cpu::Details,
    pub(crate) workers: Option<crate::profiler_cpu::workers::Frame>,
}

impl CpuStageTimes {
    pub(crate) fn stage_ms(&self, stage: CpuStage) -> Option<f32> { self.stages[stage as usize] }

    pub(crate) fn stages(&self) -> impl Iterator<Item = (CpuStage, f32)> + '_ {
        CpuStage::ALL.into_iter().zip(self.stages).filter_map(|(stage, ms)| Some((stage, ms?)))
    }

    #[cfg(test)]
    pub(crate) fn first_stage(ms: f32) -> Self {
        Self { stages: [Some(ms), None, None, None, None, None], ..Default::default() }
    }

    pub(crate) fn from_stages(stages: [Option<f32>; 6], details: crate::profiler_cpu::Details) -> Self {
        Self { stages, details, workers: None }
    }
}

/// Sequential wall-clock checkpoints of a redraw. Worker samples allocate only on overlap.
pub(crate) struct CpuStageTimer {
    checkpoint: std::time::Instant,
    times: CpuStageTimes,
    capture: Option<crate::profiler_cpu::Capture>,
    native_start: Option<std::time::Instant>,
}

impl CpuStageTimer {
    pub(crate) fn new(start: std::time::Instant) -> Self {
        Self { checkpoint: start, times: CpuStageTimes::default(), capture: None, native_start: None }
    }

    pub(crate) fn new_native(start: std::time::Instant) -> Self {
        Self { capture: crate::profiler_cpu::Capture::begin(), native_start: Some(start), ..Self::new(start) }
    }

    pub(crate) fn finish_stage(&mut self, stage: CpuStage, end: std::time::Instant) {
        self.times.stages[stage as usize] = Some(end.duration_since(self.checkpoint).as_secs_f32() * 1000.0);
        self.checkpoint = end;
        if let Some(capture) = &self.capture { capture.next_stage(stage); }
    }

    #[cfg(test)]
    pub(crate) fn skip_scope_stage(&self, stage: CpuStage) {
        if let Some(capture) = &self.capture { capture.next_stage(stage); }
    }

    pub(crate) fn finish(mut self) -> CpuStageTimes {
        if let Some(capture) = self.capture.take() { self.times.details = capture.finish(); }
        if let Some(start) = self.native_start { self.times.workers = Some(crate::profiler_cpu::workers::finish_frame(start, self.checkpoint)); }
        self.times
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProfilerCounters {
    pub(crate) draw_items: usize,
    pub(crate) mesh_bytes: u64,
    pub(crate) entities: u32,
    pub(crate) rigid_bodies_3d: Option<usize>,
}

impl ProfilerCounters {
    pub(crate) fn capture(app: &App, meshes: &[me_render::MeshMetadata]) -> Self {
        Self {
            draw_items: app.world.resource::<me_render::ExtractedScene>().draws.len(),
            mesh_bytes: meshes.iter().map(|mesh| mesh.vram_bytes).sum(),
            entities: app.world.entities().len(),
            rigid_bodies_3d: app.world.get_resource::<me_physics::PhysicsWorld3D>()
                .map(|physics| physics.rigid_body_set.len()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProfilerFrameSample {
    pub frame_no: u64,
    pub total_ms: f32,
    pub(crate) times: CpuStageTimes,
    pub(crate) counters: ProfilerCounters,
    pub(crate) demo: bool,
}

impl ProfilerFrameSample {
    pub(crate) fn new(frame_no: u64, times: CpuStageTimes, counters: ProfilerCounters) -> Self {
        let total_ms = times.stages().map(|(_, ms)| ms).sum();
        Self { frame_no, total_ms, times, counters, demo: false }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProfilerViewMode {
    #[default]
    Hierarchy,
    Timeline,
    Flat,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TimelineViewMode {
    #[default]
    Dopesheet,
    Curves,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectedKeyframe {
    pub owner: Entity,
    pub track: u8,
    pub index: usize,
    pub time: f32,
}

impl SelectedKeyframe {
    pub fn read(state: &crate::state::EditorState, app: &App, track: u8, index: usize) -> Option<Self> {
        let owner = state.inspected_entity()?;
        let time = Self::time_at(app.world.get::<TimelinePlayer>(owner)?, track, index)?;
        Some(Self { owner, track, index, time })
    }

    fn time_at(tl: &TimelinePlayer, track: u8, index: usize) -> Option<f32> {
        Some(match track {
            0 => tl.translation_keys.get(index)?.0,
            1 => tl.rotation_keys.get(index)?.0,
            2 => tl.scale_keys.get(index)?.0,
            _ => return None,
        })
    }

    pub fn sync(state: &mut crate::state::EditorState, app: &App) {
        let owner = state.inspected_entity();
        let keys = &mut state.tools.tl_selected_keys;
        let primary = keys.last().copied();
        keys.retain(|key| owner.and_then(|owner| app.world.get::<TimelinePlayer>(owner)).is_some_and(|tl| key.matches(owner, tl) && crate::timeline_curves::key_visible(key.time, tl.duration)));
        if primary.as_ref() != keys.last() || keys.len() != 1 { state.tools.tl_curve_axis = None; }
    }

    pub fn matches(self, owner: Option<Entity>, tl: &TimelinePlayer) -> bool {
        Some(self.owner) == owner && Self::time_at(tl, self.track, self.index) == Some(self.time)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AnimatorSidebarTab {
    #[default]
    Parameters,
    Layers,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AnimatorSelection {
    #[default]
    None,
    State(usize),
    Transition(usize),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LightingTab {
    #[default]
    Environment,
    RealtimeLights,
    PostProcessing,
}

#[derive(Default)]
pub struct PlayModeRuntimeBackup {
    pub selected_stable_id: Option<u64>,
    pub particles: Vec<(u64, me_vfx::ParticleSystem2D)>,
}

impl PlayModeRuntimeBackup {
    pub fn capture(app: &mut App, selected: Option<Entity>) -> Self {
        let mut out = Self {
            selected_stable_id: selected.map(|e| e.to_bits()),
            ..Default::default()
        };
        if app.world.components().component_id::<me_vfx::ParticleSystem2D>().is_some() {
            let mut query = app.world.query::<(Entity, &me_vfx::ParticleSystem2D)>();
            for (e, config) in query.iter(&app.world) {
                out.particles.push((e.to_bits(), config.clone()));
            }
        }
        out
    }

    pub fn restore(self, app: &mut App, id_map: &HashMap<u64, Entity>) -> Option<Entity> {
        for (bits, config) in self.particles {
            if let Some(&e) = id_map.get(&bits) { app.world.entity_mut(e).insert(config); }
        }
        self.selected_stable_id.and_then(|b| id_map.get(&b).copied())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusedInput {
    #[default]
    None,
    AgentPrompt,
    CodeEditor,
    HierarchySearch,
    HierarchyRename,
    ProjectRename,
    InspectorName,
    InspectorNumber,
    InspectorCanvas,
    InspectorScript,
    InspectorSearch,
    ScriptMenuSearch,
    CameraFollowTargetSearch,
    RenderTextureSearch,
    CameraStackSearch,
    PhysicsBodySearch,
    PhysicsMaterialSearch,
    AssetSearch,
    ProjectSearch,
    ConsoleSearch,
    ConsolePath,
    GitCommitMessage,
    FrameDebugSearch,
    FrameDebugGraphSearch,
    ProfRemoteAddr,
    TilePaletteSearch,
    TileCreateName,
    RuleTileCreateName,
    RuleTileMatchGroup,
    RuleTileConditionGroup,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusPanel {
    CodeEditor,
    AudioMixer,
    #[default]
    Hierarchy,
    Assets,
    Project,
    Scene,
    Game,
    Inspector,
    SpriteAssetInspector,
    SpriteEditor,
    Console,
    Timeline,
    Animator,
    FrameDebugger,
    Profiler,
    TilePalette,
    InputActions,
    GitVcs,
}

#[path = "frame_debugger_actions.rs"]
pub(crate) mod frame_debugger_actions;
#[path = "frame_debugger_panel.rs"]
pub(crate) mod frame_debugger_panel;
#[path = "frame_debugger_graph_actions.rs"]
pub(crate) mod frame_debugger_graph_actions;
#[path = "frame_debugger_input.rs"]
mod frame_debugger_input;
#[path = "frame_debugger_pixel_history.rs"]
pub(crate) mod frame_debugger_pixel_history;
#[path = "remote_profiler_client.rs"]
pub(crate) mod remote_profiler_client;
#[cfg(test)]
#[path = "remote_profiler_tests.rs"]
mod remote_profiler_tests;

pub struct ToolWindowState {
    pub(crate) layout_profiles: Option<Box<crate::state::game_layout::profiles::Manager>>,
    pub(crate) extensions: Option<Box<crate::extensions::Manager>>,
    pub(crate) localization: crate::localization_preview::LocalePreview,
    pub(crate) frame_dbg: frame_debugger_actions::FrameDebuggerUiState,
    pub(crate) scene_mask_aperture_preview: bool,
    pub(crate) sprite_shape: crate::sprite_shape_gizmo::State,
    // Profiler
    pub prof_frame_counter: u64,
    pub prof_frames: VecDeque<ProfilerFrameSample>,
    pub prof_selected_frame_no: Option<u64>,
    pub(crate) gpu_profiler: crate::gpu_profiler_ui::View,
    pub(crate) live_gpu_profiler: me_render::gpu_profiler::LiveGpuProfiler,
    pub(crate) remote_profiler: remote_profiler_client::RemoteProfilerClient,
    pub prof_view: ProfilerViewMode,
    pub prof_collapsed: HashSet<String>,

    // Timeline / Animation
    pub(crate) legacy_animation: crate::legacy_animation::State,
    pub(crate) tl_preview: Option<crate::timeline_panel::preview::Preview>,
    pub tl_auto_key: bool,
    pub tl_view: TimelineViewMode,
    pub tl_selected_keys: Vec<SelectedKeyframe>,
    pub tl_expand_pos: bool,
    pub tl_scroll: f32,
    pub tl_curve_track: u8,
    pub tl_curve_axis: Option<u8>,

    // Animator Graph
    pub anim_sidebar: AnimatorSidebarTab,
    pub anim_pan: [f32; 2],
    pub anim_selected: AnimatorSelection,
    pub anim_live_link: bool,
    pub anim_pending_src: Option<String>,

    // Lighting Environment & PostFX
    pub light_tab: LightingTab,
    pub light_scroll: Cell<f32>,
    pub light_scroll_max: Cell<f32>,
    pub light_folded: HashSet<String>,
    pub(crate) reflection_probe: crate::lighting_panel::probe::State,
    pub(crate) lightmap_gi: crate::lighting_panel::lightmap_gi::State,
    pub(crate) terrain_brush: crate::controls::terrain_brush::TerrainBrushState,
    pub(crate) terrain: Option<Box<crate::sprite_importer::terrain::Panel>>,
    pub ambient_intensity: f32,
    pub fog_enabled: bool,
    pub fog_color: [f32; 4],
    pub fog_density: f32,
    pub ibl_intensity: f32,
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub ssao_enabled: bool,
    pub ssao_radius: f32,
    pub dof: me_render::DofSettings,
    pub motion_blur: me_render::MotionBlurSettings,
    pub color_grading: me_render::ColorGradingSettings,
    pub vignette: me_render::VignetteSettings,
    pub procedural_sky: me_render::ProceduralSkySettings,
    pub foliage_wind: me_render::FoliageWindSettings,
    pub ssr: me_render::SsrSettings,
    pub volumetric_fog: me_render::VolumetricFogSettings,
    pub transparency_mode: me_render::TransparencyMode,
    pub exposure_ev: f32,
    pub play_backup: Option<PlayModeRuntimeBackup>,
}

impl ToolWindowState {
    pub(crate) fn push_profiler_frame(&mut self, sample: ProfilerFrameSample) {
        if self.remote_profiler.is_connected() {
            return;
        }
        self.push_profiler_frame_inner(sample);
    }

    pub(crate) fn push_remote_profiler_frame(&mut self, sample: ProfilerFrameSample) {
        self.push_profiler_frame_inner(sample);
    }

    fn push_profiler_frame_inner(&mut self, sample: ProfilerFrameSample) {
        if self.prof_frames.len() >= MAX_PROFILER_FRAMES {
            self.prof_frames.pop_front();
        }
        self.prof_frames.push_back(sample);
        if let Some(oldest) = self.prof_frames.front() {
            self.gpu_profiler.prune_before(oldest.frame_no);
        }
    }
}

impl ToolWindowState {
    pub(crate) fn select_timeline_keys(&mut self, keys: Vec<SelectedKeyframe>, axis: Option<u8>) {
        self.tl_curve_axis = if keys.len() == 1 { axis } else { None };
        self.tl_selected_keys = keys;
    }

    pub(crate) fn clear_timeline_selection(&mut self) {
        self.select_timeline_keys(Vec::new(), None);
    }
}

impl Default for ToolWindowState {
    fn default() -> Self {
        let env = me_render::SceneEnvironment::default();
        Self {
            layout_profiles: None,
            extensions: None,
            frame_dbg: Default::default(),
            localization: Default::default(),
            scene_mask_aperture_preview: false,
            sprite_shape: Default::default(),
            prof_frame_counter: 1,
            prof_frames: VecDeque::with_capacity(MAX_PROFILER_FRAMES),
            prof_selected_frame_no: None,
            gpu_profiler: Default::default(),
            live_gpu_profiler: Default::default(),
            remote_profiler: Default::default(),
            prof_view: ProfilerViewMode::Hierarchy,
            prof_collapsed: HashSet::new(),
            legacy_animation: Default::default(),
            tl_preview: None,
            tl_auto_key: false,
            tl_view: TimelineViewMode::Dopesheet,
            tl_selected_keys: Vec::new(),
            tl_expand_pos: false,
            tl_scroll: 0.0,
            tl_curve_track: 0,
            tl_curve_axis: None,
            anim_sidebar: AnimatorSidebarTab::Parameters,
            anim_pan: [16.0, 14.0],
            anim_selected: AnimatorSelection::State(0),
            anim_live_link: true,
            anim_pending_src: None,
            light_tab: LightingTab::Environment,
            light_scroll: Cell::new(0.0),
            light_scroll_max: Cell::new(0.0),
            light_folded: HashSet::new(),
            reflection_probe: Default::default(),
            lightmap_gi: Default::default(),
            terrain_brush: Default::default(),
            terrain: None,
            ambient_intensity: env.ambient_intensity,
            fog_enabled: env.fog_enabled,
            fog_color: [env.fog_color[0], env.fog_color[1], env.fog_color[2], 1.0],
            fog_density: env.fog_density,
            ibl_intensity: env.ibl_intensity,
            bloom_enabled: env.bloom_enabled,
            bloom_intensity: env.bloom_intensity,
            bloom_threshold: env.bloom_threshold,
            ssao_enabled: env.ssao_enabled,
            ssao_radius: env.ssao_radius,
            dof: env.dof,
            motion_blur: env.motion_blur,
            color_grading: env.color_grading,
            vignette: env.vignette,
            procedural_sky: env.procedural_sky,
            foliage_wind: env.foliage_wind,
            ssr: env.ssr,
            volumetric_fog: env.volumetric_fog,
            transparency_mode: env.transparency_mode,
            exposure_ev: env.exposure_ev,
            play_backup: None,
        }
    }
}
