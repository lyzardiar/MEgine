use crate::extract_lighting_2d::LightingDiagnostics2D;
use crate::lighting_frame_2d::{Lighting2DPreview, Lighting2DStats, LightingPlan2D, LitQuadRange, rank_bit};
use crate::lighting_frame_debug::{LightMapTrace, StoppingLightMapObserver};
use crate::extract::ExtractedScene;
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::SceneRenderer;
use crate::pbr_pipeline::frame_debug_3d::{DebugStencilAttachment, FrameDebug3d, FrameDebugFeatures};
use crate::pixel_perfect::PixelPerfectRenderer;
#[cfg(feature = "assets")]
use crate::tilemap::{TilemapCache, TilemapStats, WorldStream};
#[cfg(not(feature = "assets"))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TileSamplingStats {
    pub source: usize,
    pub atlas: usize,
    pub source_fallback: usize,
    pub missing: usize,
}
#[cfg(not(feature = "assets"))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TilemapStats {
    pub visible_chunks: usize,
    pub culled_chunks: usize,
    pub uploaded_chunks: usize,
    pub quads: usize,
    pub batches: usize,
    pub sampling: TileSamplingStats,
}
use crate::sprite_pass::{append_extracted_sprites, sprite_filter, SpriteQuadLighting, SpriteTexture, World2dOrder};
use crate::LightMode2D;
#[cfg(feature = "assets")]
use crate::sprite_mask::{MaskAssets, WorldMaskPass, WorldMaskRenderer};
#[cfg(feature = "assets")]
use me_asset::SpriteImportSettings;
use me_base::CookedTexture;
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, OrderedPassTrace, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass};
use me_gpu::{CanvasEffectStats, CanvasMaskStencil, LightMap2DObserver, LightMap2DRenderer};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

mod pass_helpers;
pub(crate) mod sprite_normals;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod hud_submit_tests;

pub(crate) use pass_helpers::{bypasses_3d_graph, camera_clear_color, color_pass, ordered_pass, requires_srgb_world, stopped};
use pass_helpers::{clear_target, stack_camera_start};

pub struct FrameTarget<'a> {
    pub color: &'a wgpu::TextureView,
    pub depth: Option<&'a wgpu::TextureView>,
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
}

/// Canvas bridge packet in back-to-front paint order, expressed in target pixels.
#[derive(Default)]
pub struct CanvasOverlay<'a> {
    pub quads: &'a [OrderedQuad],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
}

/// Canvas primitives in paint order (World, Camera, then Overlay), on the final target.
#[derive(Default)]
pub struct CanvasDraw<'a> {
    pub primitives: &'a [OrderedPrimitive],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
}

pub(crate) enum CanvasPaint<'a> {
    Overlay(CanvasOverlay<'a>),
    Ordered(CanvasDraw<'a>),
}

/// One caller-ordered world group, for example the Alpha or Additive quads of an emitter.
#[derive(Clone, Copy)]
pub struct World2dDraw<'a> {
    pub order: World2dOrder,
    pub draw: OrderedQuadDraw<'a>,
    /// An explicit receiver mode overrides the source entity's ECS mode for this group only.
    pub light_mode: Option<LightMode2D>,
}

impl<'a> World2dDraw<'a> {
    pub fn new(order: World2dOrder, draw: OrderedQuadDraw<'a>) -> Self { Self { order, draw, light_mode: None } }

    pub fn with_light_mode(mut self, light_mode: LightMode2D) -> Self {
        self.light_mode = Some(light_mode);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeometryFrameStats {
    /// Logical mesh draws in the forward color pass, including wireframe.
    pub mesh_draws: usize,
    /// Indexed multi-draw calls and their logical draws in the forward pass.
    pub mesh_mdi_calls: usize,
    pub mesh_mdi_draws: usize,
    /// Instances submitted to the forward pass. Wire overlays count separately.
    pub mesh_instances: usize,
    /// Submitted indexed triangles across all forward instances, excluding lines.
    pub mesh_triangles: u64,
    /// Color candidates rejected by frustum or occlusion culling tests.
    pub culled_meshes: usize,
    /// Color candidates rejected by Hi-Z or CPU occlusion culling (subset of `culled_meshes` on CPU path).
    pub occluded_meshes: usize,
    /// Shadow work summed across active cascades and local lights.
    pub shadow_draws: usize,
    /// Indexed multi-draw calls and their logical draws across all shadow views.
    pub shadow_mdi_calls: usize,
    pub shadow_mdi_draws: usize,
    pub shadow_instances: usize,
    pub culled_shadow_instances: usize,
    /// Shadow views sampled from the previous frame without issuing a depth pass.
    pub reused_shadow_views: usize,
    /// Point and spot lights uploaded to the camera's forward shader.
    pub local_lights_uploaded: usize,
    /// The viewport depth attachment contains the nearest sample from a 4x MSAA resolve.
    pub resolved_msaa_depth: bool,
}

impl GeometryFrameStats {
    pub fn saved_mesh_draws(self) -> usize { self.mesh_instances.saturating_sub(self.mesh_draws) }

    pub(crate) fn accumulate(&mut self, other: Self) {
        self.mesh_draws += other.mesh_draws;
        self.mesh_mdi_calls += other.mesh_mdi_calls;
        self.mesh_mdi_draws += other.mesh_mdi_draws;
        self.mesh_instances += other.mesh_instances;
        self.mesh_triangles += other.mesh_triangles;
        self.culled_meshes += other.culled_meshes;
        self.occluded_meshes += other.occluded_meshes;
        self.shadow_draws += other.shadow_draws;
        self.shadow_mdi_calls += other.shadow_mdi_calls;
        self.shadow_mdi_draws += other.shadow_mdi_draws;
        self.shadow_instances += other.shadow_instances;
        self.culled_shadow_instances += other.culled_shadow_instances;
        self.reused_shadow_views += other.reused_shadow_views;
        self.local_lights_uploaded += other.local_lights_uploaded;
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Frame2dStats {
    /// Indirect GPU particle geometry is not included in the CPU world primitive count.
    pub gpu_particle_indirect: bool,
    /// Absent when a viewport does not encode a forward 3D pass.
    pub geometry: Option<GeometryFrameStats>,
    pub world: OrderedQuadStats,
    pub tilemap: TilemapStats,
    pub lighting: Lighting2DStats,
    /// Canvas draw calls and primitives, across all Canvas modes.
    pub overlay: OrderedQuadStats,
    /// Effect work and whole-host bypasses on this target.
    pub canvas_effects: CanvasEffectStats,
}

impl Frame2dStats {
    pub fn sprite_stats(self) -> OrderedQuadStats {
        OrderedQuadStats { quads: self.world.quads.saturating_sub(self.tilemap.quads), batches: self.world.batches.saturating_sub(self.tilemap.batches) }
    }
}

#[derive(Default)]
pub(crate) struct Frame2d {
    pub(crate) textures: Option<BindlessTextureTable>,
    pipelines: HashMap<wgpu::TextureFormat, OrderedQuadRenderer>,
    pub(crate) sprites: HashMap<(AssetGuid, u32), SpriteTexture>,
    pub(crate) sprite_normals: HashMap<(AssetGuid, u32), SpriteTexture>,
    #[cfg(feature = "assets")]
    pub(crate) tilemaps: TilemapCache,
    pub(crate) sprite_binding_generation: u64,
    pub(crate) sprite_slot_generations: HashMap<u16, u64>,
    #[cfg(feature = "assets")]
    pub(crate) mask_assets: MaskAssets,
    #[cfg(feature = "assets")]
    pub(crate) world_masks: WorldMaskRenderer,
    pub(crate) sprite_debug_revision: u64,
    pub(crate) sprite_debug_lease: std::sync::Arc<()>,
    pub(crate) retired_sprite_slots: Vec<u16>,
    #[cfg(feature = "assets")]
    pub(crate) scene_sprite_warmup: Option<crate::sprite_assets::scene_warmup::Warmup>,
    #[cfg(feature = "assets")]
    pub(crate) sprite_shapes: crate::sprite_shape_pass::ShapeCache,
    #[cfg(feature = "vfx")]
    pub(crate) particle_sprite_warnings: crate::particle_2d_frame::ParticleSpriteWarnings,
    standalone_slots: HashMap<AssetGuid, u16>,
    world_quads: Vec<OrderedQuad>,
    lit_ranges: Vec<LitQuadRange>,
    lighting_diagnostics: LightingDiagnostics2D,
    pub(crate) game_lightmap: Option<LightMap2DRenderer>,
    pub(crate) render_texture_label: Option<String>,
    scene_lightmap: Option<LightMap2DRenderer>,
    pub(crate) pixel_perfect: PixelPerfectRenderer,
    pixel_perfect_warnings: HashSet<(me_ecs::Entity, &'static str)>,
    canvas_effect_budget_warnings: HashSet<u64>,
}

impl Frame2d {
    pub(crate) fn release_frame_targets(&mut self) {
        self.game_lightmap = None;
        self.scene_lightmap = None;
        self.pixel_perfect = PixelPerfectRenderer::default();
        #[cfg(feature = "assets")]
        { self.world_masks = WorldMaskRenderer::default(); }
    }
}

impl SceneRenderer {
    /// Release removed blocks even when the Editor does not currently present a scene viewport.
    #[cfg(feature = "assets")]
    pub fn sync_tilemap_scene(&mut self, scene: &crate::tilemap::ExtractedTilemaps) { self.frame_2d.tilemaps.sync_scene(scene); }

    /// Visit live world Tile surfaces in draw order after resolving their Tile assets.
    /// Visits all occupied cells independent of a camera. Collision owns SolidCell contours.
    #[cfg(feature = "assets")]
    pub fn visit_tile_surfaces(&self, scene: &ExtractedScene, visit: impl FnMut(crate::tilemap::TileSurface<'_>)) {
        self.frame_2d.tilemaps.visit_surfaces(&scene.tilemaps, visit);
    }

    #[cfg(feature = "assets")]
    pub fn take_tilemap_warnings(&mut self) -> Vec<String> { self.frame_2d.tilemaps.take_warnings() }

    /// Per-chunk sampling and persistent upload measurements for the last viewport.
    #[cfg(feature = "assets")]
    pub fn tilemap_chunk_stats(&self) -> &[crate::tilemap::TilemapChunkStats] { &self.frame_2d.tilemaps.chunk_stats }

    /// Resolve the camera for the same extraction and target passed to `render_frame_with_draws`.
    pub fn frame_camera(&self, scene: &ExtractedScene, target_size: [u32; 2]) -> Option<FrameCamera> {
        scene.frame_camera(target_size, self.gpu.device.limits().max_texture_dimension_2d)
    }

    /// Register or refresh an imported texture. The slot also serves Canvas Sprite quads.
    #[cfg(feature = "assets")]
    pub fn upload_sprite_texture(&mut self, guid: AssetGuid, cooked: &CookedTexture, settings: SpriteImportSettings) -> u16 {
        self.sprite_bindings_changed();
        let previous = self.frame_2d.standalone_slots.get(&guid).copied();
        let reusable = self.reusable_sprite_slot(previous);
        let table = self.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&self.gpu, 128));
        let key = (guid, 0);
        let retained = reusable.filter(|&slot| table.replace_cooked(&self.gpu, slot, cooked));
        let slot = retained.unwrap_or_else(|| table.upload_cooked(&self.gpu, cooked));
        if slot != 0 {
            self.record_sprite_slot(slot, previous);
            self.frame_2d.standalone_slots.insert(guid, slot);
            self.frame_2d.sprites.insert(key, SpriteTexture {
                texture: slot, texture_size: [cooked.width, cooked.height], rect_px: [0, 0, cooked.width, cooked.height],
                pixels_per_unit: settings.pixels_per_unit, pivot: settings.pivot, border: settings.border, filter: sprite_filter(settings.filter_mode),
            });
        }
        slot
    }

    /// Legacy screen-quad Canvas composition entry.
    pub fn render_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasOverlay<'_>) -> Frame2dStats {
        self.render_composed_frame(scene, target, CanvasPaint::Overlay(canvas))
    }

    /// Shared Editor, Player and offscreen composition entry for all Canvas modes.
    pub fn render_frame_with_draws(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>) -> Frame2dStats {
        self.render_composed_frame(scene, target, CanvasPaint::Ordered(canvas))
    }

    /// Override lighting for this viewport render only. Game and Player use the default entry.
    pub fn render_frame_with_draws_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, preview: Lighting2DPreview, observer: Option<&mut dyn LightMap2DObserver>) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), &[], preview, observer, None, None, None)
    }

    /// Compose a viewport using the same prepared 3D plan as its overlay and frame capture.
    pub fn render_frame_with_draws_lod_plan(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>,
        preview: Lighting2DPreview, plan: &crate::LodViewPlan,
    ) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), &[], preview, None, None, None, Some(plan))
    }

    /// Merge additional groups into the world stream before pixel-camera and Canvas composition.
    /// Equal keys retain caller order. Returns the combined world draw counts.
    /// Streamed groups sample the sorting layer selected by their `World2dOrder`
    /// when their explicit mode or the source entity's fallback ECS mode is Lit.
    pub fn render_frame_with_world_draws(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, draws: &[World2dDraw<'_>]) -> OrderedQuadStats {
        self.render_frame_with_world_draws_lighting(scene, target, canvas, draws, Lighting2DPreview::Enabled).world
    }

    pub fn render_frame_with_world_draws_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, draws: &[World2dDraw<'_>], preview: Lighting2DPreview) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), draws, preview, None, None, None, None)
    }

    pub(crate) fn render_composed_frame(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>) -> Frame2dStats {
        self.render_composed_frame_with_debug(scene, target, canvas, None)
    }

    pub(crate) fn render_composed_frame_with_debug(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, debug: Option<&mut dyn FrameDebug3d>) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, canvas, &[], Lighting2DPreview::Enabled, None, debug, None, None)
    }

    /// Record the actual viewport's Pass timestamps through the same composed-frame path.
    pub fn render_frame_with_live_gpu_timings(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, preview: Lighting2DPreview, timing: &mut crate::gpu_profiler::LiveGpuTimingSink<'_>) -> Frame2dStats {
        self.render_composed_frame_with_debug_lighting(scene, target, CanvasPaint::Ordered(canvas), preview, timing)
    }

    pub fn render_frame_profiled_lod(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>, preview: Lighting2DPreview, timing: &mut crate::gpu_profiler::LiveGpuTimingSink<'_>, lod: Option<&crate::LodViewPlan>) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, CanvasPaint::Ordered(canvas), &[], preview, None, Some(timing), None, lod)
    }

    pub(crate) fn render_composed_frame_with_debug_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, preview: Lighting2DPreview, debug: &mut dyn FrameDebug3d) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, canvas, &[], preview, None, Some(debug), None, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_composed_frame_with_world(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>,
        external: &[World2dDraw<'_>], preview: Lighting2DPreview, mut observer: Option<&mut dyn LightMap2DObserver>, mut debug: Option<&mut dyn FrameDebug3d>,
        stack_load: Option<wgpu::LoadOp<wgpu::Color>>, lod_plan: Option<&crate::LodViewPlan>,
    ) -> Frame2dStats {
        use crate::render_cpu_profile::{self, Phase};
        let composition = Phase::Composition.enter();
        #[cfg(feature = "assets")]
        {
            if stack_load.is_none() { self.frame_2d.tilemaps.sync_scene(&scene.tilemaps); }
            self.frame_2d.tilemaps.begin_chunk_stats(&scene.tilemaps);
        }
        let mut stats = Frame2dStats { lighting: Lighting2DStats { active_lights: scene.lighting_2d.active_lights(),
            spot_lights: scene.lighting_2d.spot_lights(), freeform_lights: scene.lighting_2d.freeform_lights(),
            soft_shadow_lights: scene.lighting_2d.soft_shadow_lights(),
            matched_layers: scene.lighting_2d.matched_layers(), preview, ..Default::default() }, ..Default::default() };
        if target.size.contains(&0) { return stats; }
        let max_texture_side = self.gpu.device.limits().max_texture_dimension_2d;
        let pixel_layout = match scene.pixel_perfect_layout(target.size, max_texture_side) {
            Ok(layout) => layout,
            Err(reason) => {
                if let Some(entity) = scene.active_camera && self.frame_2d.pixel_perfect_warnings.insert((entity, reason)) {
                    tracing::warn!(?entity, reason, "pixel-perfect camera fell back to the normal world viewport");
                }
                None
            }
        };
        #[cfg(feature = "vfx")]
        let use_gpu_particles = scene.particle_draws_2d.has_gpu_draw() && pixel_layout.is_none() && stack_load.is_none() && self.frame_2d.render_texture_label.is_none()
            && scene.sprite_mask_receivers.is_empty()
            && debug.as_ref().is_none_or(|trace| !trace.captures_draw_events() && !trace.wants_geometry_evidence());
        #[cfg(not(feature = "vfx"))]
        let use_gpu_particles = false;
        #[cfg(feature = "vfx")]
        let combined;
        #[cfg(feature = "vfx")]
        let external = if use_gpu_particles {
            combined = external.iter().copied().chain(scene.particle_draws_2d.draws_for_view(true)).collect::<Vec<_>>();
            &combined
        } else if scene.particle_draws_2d.draws().next().is_some() {
            combined = external.iter().copied().chain(scene.particle_draws_2d.draws()).collect::<Vec<_>>();
            &combined
        } else { external };
        stats.gpu_particle_indirect = use_gpu_particles;
        let frame = if stack_load.is_some() { crate::frame_camera::FrameProjection { view: scene.camera.view, projection: scene.camera.proj, grid: None } }
            else { scene.frame_projection(target.size, pixel_layout) };
        let view_proj = frame.view_proj();
        #[cfg(feature = "assets")]
        let shapes = self.frame_2d.sprite_shapes.project(&scene.sprite_shapes_2d, view_proj, &self.frame_2d.sprite_slot_generations, debug.as_ref().is_some_and(|trace| !trace.features().contains(FrameDebugFeatures::GEOMETRY_ONLY)));
        #[cfg(not(feature = "assets"))]
        let shapes: Vec<()> = Vec::new();
        let has_mask_receivers = cfg!(feature = "assets") && !scene.sprite_mask_receivers.is_empty();
        let has_world_triangles = !shapes.is_empty() || !scene.trails_2d.is_empty() || !scene.lines_2d.is_empty();
        #[cfg(feature = "assets")]
        let has_visible_tilemaps = TilemapCache::has_visible_layers(&scene.tilemaps);
        #[cfg(not(feature = "assets"))]
        let has_visible_tilemaps = false;
        #[cfg(all(feature = "anim", feature = "assets"))]
        let has_skinned_sprites = scene.sprites.iter().any(|sprite| sprite.skin.is_some());
        #[cfg(not(all(feature = "anim", feature = "assets")))]
        let has_skinned_sprites = false;
        let has_world_stream = has_world_triangles || !scene.sorting_groups_2d.is_empty() || has_mask_receivers || has_skinned_sprites
            || has_visible_tilemaps || external.iter().any(|item| !item.draw.is_empty());
        let srgb_world = (requires_srgb_world(target.format, external) || (has_world_triangles && needs_srgb_encoding(target.format)))
            .then(|| self.frame_2d.pixel_perfect.srgb_world_target(&self.gpu, target.size, target.format));
        let (world_color, world_format) = srgb_world.as_ref().map_or((target.color, target.format), |(view, _)| (view, target.format.add_srgb_suffix()));
        #[cfg(feature = "assets")]
        let mask_target = has_mask_receivers.then(|| self.frame_2d.world_masks.world_target(&self.gpu,
            pixel_layout.map_or(target.size, |layout| layout.reference_resolution), world_format));
        #[cfg(not(feature = "assets"))]
        let mask_target: Option<wgpu::TextureView> = None;
        let presented_world_color = world_color;
        let world_color = mask_target.as_ref().filter(|_| pixel_layout.is_none() && stack_load.is_none()).unwrap_or(world_color);
        let pure_ortho = stack_load.is_some() || self.frame_2d.render_texture_label.is_some() && target.depth.is_none() || bypasses_3d_graph(scene);
        let geometry_only = debug.as_ref().is_some_and(|trace| trace.features().contains(FrameDebugFeatures::GEOMETRY_ONLY));
        #[cfg(feature = "editor-gizmos")]
        if pure_ortho && geometry_only && let Some(trace) = debug.as_deref_mut() {
            let auto = (lod_plan.is_none() && !scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(scene, target.size, None));
            trace.geometry_view(None, scene, lod_plan.or(auto.as_ref()));
        }
        if !pure_ortho {
            let target = FrameTarget { color: world_color, format: world_format, ..target };
            if composition.is_active() && render_cpu_profile::combine_hud_on(target.color)
                && debug.is_none() && observer.is_none() && pixel_layout.is_none() && srgb_world.is_none()
                && !has_world_stream && scene.sprites.is_empty() && canvas.can_append_to_urp(&self.frame_2d, scene, &target)
            {
                if let Ok(geometry) = self.render_urp_with_hud(scene, target, lod_plan, None, Some((canvas, &mut stats))) {
                    stats.geometry = geometry;
                }
                return stats;
            }
            let frozen = debug.as_ref().and_then(|trace| trace.frozen_lod_plan());
            let Ok(geometry) = self.render_urp_frame(scene, target, lod_plan.or(frozen.as_deref()), debug.as_mut().map(|trace| &mut **trace as &mut dyn FrameDebug3d)) else {
                return stats;
            };
            stats.geometry = geometry;
            if stopped(&debug) || (scene.sprites.is_empty() && !has_world_stream && canvas.is_empty()) { return stats; }
        }
        if geometry_only { debug = None; }
        // Frozen preview replays use the draw cursor without contributing evidence to the capture.
        let capture_sources = debug.as_ref().is_some_and(|trace| trace.wants_geometry_evidence());

        let state = &mut self.frame_2d;
        let world_triangles: Vec<_> = scene.trails_2d.iter().map(|trail| (trail.order, trail.project(view_proj)))
            .chain(scene.lines_2d.iter().map(|line| (line.order, line.project(view_proj)))).collect();
        let combined;
        let external = if world_triangles.is_empty() && shapes.is_empty() { external } else {
            let iter = external.iter().copied().chain(world_triangles.iter().map(|(order, geometry)| World2dDraw::new(*order,
                OrderedQuadDraw::Primitives { primitives: geometry, light_slice: None }).with_light_mode(LightMode2D::Unlit)));
            #[cfg(feature = "assets")]
            { combined = iter.chain(shapes.iter().map(crate::sprite_shape_pass::ProjectedShapeChannel::draw)).collect::<Vec<_>>(); }
            #[cfg(not(feature = "assets"))]
            { combined = iter.collect::<Vec<_>>(); }
            &combined
        };
        #[cfg(feature = "assets")]
        let effective_masks = state.mask_assets.prepare(&scene.sprite_masks, frame.grid, debug.is_none());
        let lighting_enabled = preview.enabled() && stats.lighting.active_lights > 0 && view_proj.is_finite();
        state.lit_ranges.clear();
        if !pure_ortho && !has_world_stream {
            state.world_quads.clear();
            append_extracted_sprites(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, capture_sources,
                lighting_enabled.then_some(SpriteQuadLighting { view_proj, sorting_groups: None, ranges: &mut state.lit_ranges, normals: &state.sprite_normals }));
            if state.world_quads.is_empty() && canvas.is_empty() { return stats; }
        }
        let gpu = &self.gpu;
        let mut stopped_by_observer = false;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: state.render_texture_label.as_deref().or(Some("me-render-2d-frame")) });
        if let Some(debug) = debug.as_deref_mut() { debug.begin_submit("me-render-2d-frame"); }
        if let Some(load) = stack_load { stack_camera_start(gpu, &mut encoder, &mut debug, &target, load); }
        if !stopped(&debug) && (pixel_layout.is_some() || !scene.sprites.is_empty() || has_world_stream || !canvas.is_empty()) {
            let textures = state.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
            let pipeline = state.pipelines.entry(world_format).or_insert_with(|| OrderedQuadRenderer::new(gpu, world_format, textures));
            let reference = pixel_layout.map(|layout| mask_target.clone().unwrap_or_else(|| state.pixel_perfect.reference_target(gpu, layout.reference_resolution, world_format)));
            if !stopped(&debug) {
                let view = reference.as_ref().unwrap_or(world_color);
                let space = OrderedQuadSpace::World(view_proj);
                let attachment = if reference.is_some() { "pixel-perfect reference color" } else { "target_color" };
                let mut info = color_pass("world_sprites_2d", attachment, view, wgpu::LoadOp::Load);
                info.color_camera_local = reference.is_some();
                #[cfg(feature = "assets")]
                if has_world_stream {
                    state.tilemaps.set_mask_receivers(&scene.sprite_mask_receivers);
                    stats.tilemap = state.tilemaps.prepare(WorldStream { gpu, textures, layers: &scene.tilemaps, sprites: &scene.sprites,
                        sorting_groups: &scene.sorting_groups_2d, sprite_textures: &state.sprites, sprite_normals: &state.sprite_normals, projection: &frame, external,
                        capture_sources, lit_external: &scene.lighting_2d.lit_external }, &mut state.world_quads,
                        lighting_enabled.then_some(&mut state.lit_ranges));
                } else if pure_ortho {
                    state.world_quads.clear();
                    append_extracted_sprites(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, capture_sources,
                        lighting_enabled.then_some(SpriteQuadLighting { view_proj, sorting_groups: None, ranges: &mut state.lit_ranges, normals: &state.sprite_normals }));
                }
                #[cfg(not(feature = "assets"))]
                {
                    state.world_quads.clear();
                    append_extracted_sprites(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, capture_sources,
                        lighting_enabled.then_some(SpriteQuadLighting { view_proj, sorting_groups: None, ranges: &mut state.lit_ranges, normals: &state.sprite_normals }));
                }
                #[cfg(feature = "assets")]
                let tilemap_lit_layers = if has_world_stream { state.tilemaps.lit_layers() } else { 0 };
                #[cfg(not(feature = "assets"))]
                let tilemap_lit_layers = 0;
                let visible = state.lit_ranges.iter().fold(0, |bits, range| bits | rank_bit(range.rank)) | tilemap_lit_layers;
                let plan = LightingPlan2D::build(&scene.lighting_2d, &scene.sprites, &state.sprites, frame.grid, visible, &mut state.lighting_diagnostics);
                let lightmap = if plan.is_empty() { None } else {
                    #[cfg(feature = "assets")]
                    let tilemap_directional = has_world_stream && state.tilemaps.lit_normal_layers() != 0;
                    #[cfg(not(feature = "assets"))]
                    let tilemap_directional = false;
                    let directional = tilemap_directional
                        || state.lit_ranges.iter().any(|range| state.world_quads[range.quads.clone()].iter().any(|quad| sprite_normals::visible(quad, textures, view_proj)));
                    let size = pixel_layout.map_or(target.size, |layout| layout.reference_resolution);
                    let cache = match preview { Lighting2DPreview::Scene { .. } => &mut state.scene_lightmap, Lighting2DPreview::Enabled => &mut state.game_lightmap };
                    let renderer = cache.get_or_insert_with(|| LightMap2DRenderer::new(gpu));
                    let mut trace;
                    let mut stopping;
                    let map = if let Some(debug) = debug.as_deref_mut() {
                        trace = LightMapTrace { debug };
                        Some(&mut trace as &mut dyn LightMap2DObserver)
                    } else if let Some(observer) = observer.take() {
                        stopping = StoppingLightMapObserver { observer, stopped: &mut stopped_by_observer };
                        Some(&mut stopping as &mut dyn LightMap2DObserver)
                    } else { None };
                    let map = plan.render(gpu, &mut encoder, renderer, size, view_proj, directional, map);
                    if let Some(map) = map {
                        stats.lighting.lightmap_slices = plan.len();
                        stats.lighting.lightmap_stride = map.layer_stride();
                        plan.encode_quads(&mut state.world_quads, &state.lit_ranges);
                        info.sampled_lightmap = true;
                    }
                    map
                };
                if !stopped(&debug) && !stopped_by_observer {
                    let color = || camera_clear_color(scene.camera.clear_color, world_format);
                    if let Some(reference) = &reference {
                        clear_target(gpu, &mut encoder, &mut debug, "clear_pixel_perfect_ref", reference, color(), None);
                    } else if pure_ortho && stack_load.is_none() {
                        clear_target(gpu, &mut encoder, &mut debug, "clear_2d_target", world_color, color(), target.depth);
                    }
                }
                #[cfg(feature = "assets")]
                if !stopped(&debug) && !stopped_by_observer && has_world_stream {
                    if lightmap.is_some() { stats.tilemap.uploaded_chunks += state.tilemaps.prepare_lit_blocks(gpu, textures, &plan); }
                    let draws = state.tilemaps.draws(&state.world_quads, external, &plan);
                    if has_mask_receivers {
                        let modes = state.tilemaps.mask_draws().collect::<Vec<_>>();
                        stats.world = state.world_masks.render(gpu, &mut encoder, textures, WorldMaskPass {
                            pipeline, info: &info, target: view, space, draws: &draws, modes: &modes, lightmap,
                        }, &effective_masks, &mut debug);
                    } else if !draws.is_empty() {
                        let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| pipeline.render_stream_lit_with_trace(gpu, encoder, textures, OrderedQuadStreamPass {
                            target: view, space, draws: &draws, glyph_atlas: None, clear: None,
                        }, lightmap, trace);
                        stats.world = ordered_pass(gpu, &mut encoder, &mut debug, &info, "world_sprite_batch", &mut run);
                    }
                } else if !stopped(&debug) && !stopped_by_observer && !state.world_quads.is_empty() {
                    let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| pipeline.render_lit_with_trace(gpu, encoder, textures, OrderedQuadPass {
                        target: view, space, quads: &state.world_quads, glyph_atlas: None, clear: None,
                    }, lightmap, trace);
                    stats.world = ordered_pass(gpu, &mut encoder, &mut debug, &info, "world_sprite_batch", &mut run);
                }
                #[cfg(not(feature = "assets"))]
                if !stopped(&debug) && !stopped_by_observer && !state.world_quads.is_empty() {
                    let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| pipeline.render_lit_with_trace(gpu, encoder, textures, OrderedQuadPass {
                        target: view, space, quads: &state.world_quads, glyph_atlas: None, clear: None,
                    }, lightmap, trace);
                    stats.world = ordered_pass(gpu, &mut encoder, &mut debug, &info, "world_sprite_batch", &mut run);
                }
            }

            if !stopped(&debug) && !stopped_by_observer && let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, world_color, layout, world_format, &mut debug);
                tracing::trace!(?layout, world_quads = stats.world.quads, "pixel-perfect world composition");
            }
            #[cfg(feature = "assets")]
            if !stopped(&debug) && !stopped_by_observer && stack_load.is_none() && pixel_layout.is_none() && let Some(source) = &mask_target {
                state.world_masks.present(gpu, &mut encoder, source, presented_world_color, &mut debug);
            }
            if !stopped(&debug) && !stopped_by_observer && let Some((_, encoded)) = &srgb_world {
                state.pixel_perfect.resolve_srgb_world(gpu, &mut encoder, encoded, target.color, target.format, wgpu::LoadOp::Clear(wgpu::Color::BLACK), &mut debug);
            }
            if !stopped(&debug) && !stopped_by_observer && !canvas.is_empty() {
                (stats.overlay, stats.canvas_effects) = state.paint_canvas(gpu, &mut encoder, &target, canvas, &mut debug);
            }
        } else if pure_ortho && stack_load.is_none() && !stopped(&debug) {
            let color = camera_clear_color(scene.camera.clear_color, target.format);
            clear_target(gpu, &mut encoder, &mut debug, "clear_2d_target", target.color, color, target.depth);
        }
        if let Some(debug) = debug { debug.end_submit(&mut encoder); }
        render_cpu_profile::submit(&gpu.queue, encoder, render_cpu_profile::Submission::Render2d);
        stats
    }
}

impl Frame2d {
    pub(crate) fn paint_canvas(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, target: &FrameTarget<'_>, canvas: CanvasPaint<'_>,
        debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> (OrderedQuadStats, CanvasEffectStats) {
        let textures = self.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
        let pipeline = self.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
        let space = OrderedQuadSpace::Screen(target.size);
        let mut info = color_pass("canvas_overlay_2d", "target_color", target.color, wgpu::LoadOp::Load);
        let stencil = match &canvas {
            CanvasPaint::Overlay(_) => None,
            CanvasPaint::Ordered(canvas) => CanvasMaskStencil::for_primitives(gpu, target.color, canvas.primitives, debug.is_some()),
        };
        if let Some(stencil) = &stencil {
            info.stencil = Some(DebugStencilAttachment { name: CanvasMaskStencil::NAME, size: target.size,
                format: CanvasMaskStencil::FORMAT, ops: stencil.ops(), view: Some(stencil.view()) });
        }
        let mut effects = CanvasEffectStats::default();
        let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| match &canvas {
            CanvasPaint::Overlay(canvas) => pipeline.render_with_trace(gpu, encoder, textures, OrderedQuadPass {
                target: target.color, space, quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
            }, trace),
            CanvasPaint::Ordered(canvas) => {
                let (draws, result) = pipeline.render_canvas_primitives_with_stencil(gpu, encoder, textures, OrderedPrimitivePass {
                    target: target.color, space, primitives: canvas.primitives, glyph_atlas: canvas.glyph_atlas, clear: None,
                }, None, stencil.as_ref(), trace);
                effects = result;
                draws
            }
        };
        let draws = ordered_pass(gpu, encoder, debug, &info, "canvas_quad_batch", &mut run);
        if effects.budget_bypassed_hosts != 0
            && self.canvas_effect_budget_warnings.insert(BuildHasherDefault::<DefaultHasher>::default().hash_one(target.color.texture()))
        {
            tracing::warn!(target: "me_render::canvas_effects", size = ?target.size, hosts = effects.budget_bypassed_hosts,
                samples = effects.coverage_samples, temporary_bytes = effects.temporary_bytes, "Canvas graphic effects budget exceeded");
        }
        (draws, effects)
    }
}
