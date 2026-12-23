//! Dedicated state & telemetry snapshots for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: 300-frame multi-module ring buffer, Frame Freeze cursor, and hierarchical Call Tree
//! - `Timeline / Animation`: `🔴` Auto-Keying Record mode, `Dopesheet | Curves` view, and keyframe selection/drag
//! - `Animator`: Blueprint state-machine pan/selection, `Layers | Parameters` sidebar, interactive transition authoring
//! - `Lighting`: 3-tab `Environment | Realtime Lights | Post-Processing` controls (Fog, IBL, Bloom, SSAO, Exposure).

use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_ecs::Entity;
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_PROFILER_FRAMES: usize = 300;

#[derive(Clone, Debug)]
pub struct ProfileCallRow {
    pub depth: u8,
    pub id: &'static str,
    pub parent_id: Option<&'static str>,
    pub name: &'static str,
    /// `0 = Root`, `1 = Render`, `2 = Scripts/ECS`, `3 = Physics`, `4 = Animation`, `5 = UI/Editor`
    pub category: u8,
    pub total_ms: f32,
    pub self_ms: f32,
    pub calls: u32,
    pub gc_kb: f32,
}

#[derive(Clone, Debug)]
pub struct ProfilerFrameSample {
    pub frame_no: u64,
    pub total_ms: f32,
    pub render_ms: f32,
    pub scripts_ms: f32,
    pub physics_ms: f32,
    pub anim_ms: f32,
    pub ui_ms: f32,
    pub draw_calls: u32,
    pub triangles: u32,
    pub vram_kb: f32,
    pub entities: u32,
    pub rb_count: u32,
    pub call_tree: Vec<ProfileCallRow>,
}

impl ProfilerFrameSample {
    /// Construct a realistic hierarchical frame breakdown from live frame measurements.
    #[allow(clippy::too_many_arguments)]
    pub fn from_live(
        frame_no: u64,
        total_ms: f32,
        ui_ms: f32,
        draw_calls: u32,
        triangles: u32,
        vram_kb: f32,
        entities: u32,
        rb_count: u32,
        is_playing: bool,
    ) -> Self {
        let tot = total_ms.max(0.15);
        let ui = ui_ms.clamp(0.06, (tot * 0.36).max(0.06));
        let sim_budget = (tot - ui).max(0.08);
        let phys = if is_playing || rb_count > 0 { sim_budget * 0.16 } else { sim_budget * 0.04 };
        let anim = if is_playing { sim_budget * 0.12 } else { sim_budget * 0.05 };
        let scripts = if is_playing { sim_budget * 0.22 } else { sim_budget * 0.11 };
        let render = (tot - ui - phys - anim - scripts).max(0.05);

        let shadow_ms = render * 0.24;
        let pbr_ms = render * 0.48;
        let overlay_ms = render * 0.16;
        let tonemap_ms = render * 0.12;
        let sim_total = scripts + phys + anim;

        let call_tree = vec![
            ProfileCallRow {
                depth: 0,
                id: "PlayerLoop",
                parent_id: None,
                name: "PlayerLoop (Main Thread)",
                category: 0,
                total_ms: tot,
                self_ms: (tot * 0.02).max(0.01),
                calls: 1,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 1,
                id: "RenderGraph",
                parent_id: Some("PlayerLoop"),
                name: "RenderGraph.Execute (Vulkan)",
                category: 1,
                total_ms: render,
                self_ms: render * 0.03,
                calls: 1,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "PbrForward",
                parent_id: Some("RenderGraph"),
                name: "ForwardPbrPassNode.DrawBatches",
                category: 1,
                total_ms: pbr_ms,
                self_ms: pbr_ms,
                calls: draw_calls.max(1),
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "ShadowCsm",
                parent_id: Some("RenderGraph"),
                name: "ShadowPassNode.CascadeCSM4",
                category: 1,
                total_ms: shadow_ms,
                self_ms: shadow_ms,
                calls: draw_calls.max(1),
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "OverlayDepth",
                parent_id: Some("RenderGraph"),
                name: "EditorOverlay.DepthGridAndGizmo",
                category: 1,
                total_ms: overlay_ms,
                self_ms: overlay_ms,
                calls: 2,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "AgxTonemap",
                parent_id: Some("RenderGraph"),
                name: "ToneMapPassNode.AgXAndBlit",
                category: 1,
                total_ms: tonemap_ms,
                self_ms: tonemap_ms,
                calls: 2,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 1,
                id: "SimLoop",
                parent_id: Some("PlayerLoop"),
                name: "Simulation.WorldScheduleTick",
                category: 2,
                total_ms: sim_total,
                self_ms: sim_total * 0.05,
                calls: 1,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "QuickJs",
                parent_id: Some("SimLoop"),
                name: "ScriptRuntime.QuickJSPodBatch",
                category: 2,
                total_ms: scripts,
                self_ms: scripts,
                calls: entities.max(1),
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "Rapier3D",
                parent_id: Some("SimLoop"),
                name: "PhysicsWorld3D.RapierStep",
                category: 3,
                total_ms: phys,
                self_ms: phys,
                calls: rb_count.max(1),
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 2,
                id: "AnimSys",
                parent_id: Some("SimLoop"),
                name: "AnimPlugin.ControllerAndTimeline",
                category: 4,
                total_ms: anim,
                self_ms: anim,
                calls: 2,
                gc_kb: 0.0,
            },
            ProfileCallRow {
                depth: 1,
                id: "EditorUi",
                parent_id: Some("PlayerLoop"),
                name: "DockHost.TaffyLayoutAndSdfPaint",
                category: 5,
                total_ms: ui,
                self_ms: ui,
                calls: 1,
                gc_kb: 0.0,
            },
        ];

        Self {
            frame_no,
            total_ms: tot,
            render_ms: render,
            scripts_ms: scripts,
            physics_ms: phys,
            anim_ms: anim,
            ui_ms: ui,
            draw_calls,
            triangles,
            vram_kb,
            entities,
            rb_count,
            call_tree,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProfilerSortCol {
    #[default]
    TotalPct,
    SelfMs,
    Calls,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProfilerViewMode {
    #[default]
    Hierarchy,
    TimelineBars,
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
        if let Some(key) = state.tools.tl_selected_key && app.world.get::<TimelinePlayer>(key.owner).is_none_or(|tl| !key.matches(state.inspected_entity(), tl)) {
            state.tools.tl_selected_key = None;
        }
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
    pub timelines: Vec<(u64, TimelinePlayer)>,
    pub animators: Vec<(u64, AnimatorController)>,
    pub particles: Vec<(u64, me_vfx::ParticleSystem2D)>,
}

impl PlayModeRuntimeBackup {
    pub fn capture(app: &App, selected: Option<Entity>) -> Self {
        let mut out = Self {
            selected_stable_id: selected.map(|e| e.to_bits()),
            ..Default::default()
        };
        for arch in app.world.archetypes().iter() {
            for ent in arch.entities() {
                let e = ent.id();
                let bits = e.to_bits();
                if let Some(tl) = app.world.get::<TimelinePlayer>(e) {
                    out.timelines.push((bits, tl.clone()));
                }
                if let Some(config) = app.world.get::<me_vfx::ParticleSystem2D>(e) { out.particles.push((bits, config.clone())); }
                if let Some(ctrl) = app.world.get::<AnimatorController>(e) {
                    out.animators.push((bits, ctrl.clone()));
                }
            }
        }
        out
    }

    pub fn restore(self, app: &mut App, id_map: &HashMap<u64, Entity>) -> Option<Entity> {
        for (bits, tl) in self.timelines {
            if let Some(&e) = id_map.get(&bits) {
                app.world.entity_mut(e).insert(tl);
            }
        }
        for (bits, ctrl) in self.animators {
            if let Some(&e) = id_map.get(&bits) {
                app.world.entity_mut(e).insert(ctrl);
            }
        }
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
    HierarchySearch,
    HierarchyRename,
    ProjectRename,
    InspectorName,
    InspectorNumber,
    InspectorCanvas,
    InspectorScript,
    ScriptMenuSearch,
    CameraFollowTargetSearch,
    RenderTextureSearch,
    CameraStackSearch,
    PhysicsBodySearch,
    AssetSearch,
    ProjectSearch,
    ConsoleSearch,
    FrameDebugSearch,
    FrameDebugGraphSearch,
    TilePaletteSearch,
    TileCreateName,
    RuleTileCreateName,
    RuleTileMatchGroup,
    RuleTileConditionGroup,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusPanel {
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

pub struct ToolWindowState {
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
    pub prof_deep: bool,
    pub prof_view: ProfilerViewMode,
    pub prof_sort: ProfilerSortCol,
    pub prof_collapsed: HashSet<String>,
    pub prof_mod_cpu: bool,
    pub prof_mod_render: bool,
    pub prof_mod_mem: bool,
    pub prof_mod_phys: bool,

    // Timeline / Animation
    pub(crate) tl_preview: Option<crate::timeline_panel::preview::Preview>,
    pub tl_auto_key: bool,
    pub tl_view: TimelineViewMode,
    pub tl_selected_key: Option<SelectedKeyframe>,
    pub tl_expand_pos: bool,
    pub tl_scroll: f32,
    pub tl_curve_track: u8,

    // Animator Graph
    pub anim_sidebar: AnimatorSidebarTab,
    pub anim_pan: [f32; 2],
    pub anim_selected: AnimatorSelection,
    pub anim_live_link: bool,
    pub anim_pending_src: Option<String>,

    // Lighting Environment & PostFX
    pub light_tab: LightingTab,
    pub light_scroll: f32,
    pub light_scroll_max: Cell<f32>,
    pub light_folded: HashSet<String>,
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
    pub exposure_ev: f32,
    pub play_backup: Option<PlayModeRuntimeBackup>,
}

impl Default for ToolWindowState {
    fn default() -> Self {
        let env = me_render::SceneEnvironment::default();
        Self {
            frame_dbg: Default::default(),
            localization: Default::default(),
            scene_mask_aperture_preview: false,
            sprite_shape: Default::default(),
            prof_frame_counter: 1,
            prof_frames: VecDeque::with_capacity(MAX_PROFILER_FRAMES),
            prof_selected_frame_no: None,
            gpu_profiler: Default::default(),
            live_gpu_profiler: Default::default(),
            prof_deep: false,
            prof_view: ProfilerViewMode::Hierarchy,
            prof_sort: ProfilerSortCol::TotalPct,
            prof_collapsed: HashSet::new(),
            prof_mod_cpu: true,
            prof_mod_render: true,
            prof_mod_mem: true,
            prof_mod_phys: true,
            tl_preview: None,
            tl_auto_key: false,
            tl_view: TimelineViewMode::Dopesheet,
            tl_selected_key: None,
            tl_expand_pos: false,
            tl_scroll: 0.0,
            tl_curve_track: 0,
            anim_sidebar: AnimatorSidebarTab::Parameters,
            anim_pan: [16.0, 14.0],
            anim_selected: AnimatorSelection::State(0),
            anim_live_link: true,
            anim_pending_src: None,
            light_tab: LightingTab::Environment,
            light_scroll: 0.0,
            light_scroll_max: Cell::new(0.0),
            light_folded: HashSet::new(),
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
            exposure_ev: env.exposure_ev,
            play_backup: None,
        }
    }
}
