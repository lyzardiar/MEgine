use crate::extract_lighting_2d::LightingDiagnostics2D;
use crate::lighting_frame_2d::{Lighting2DPreview, Lighting2DStats, LightingPlan2D, LitQuadRange, rank_bit};
use crate::lighting_frame_debug::{LightMapTrace, StoppingLightMapObserver};
use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::frame_camera::FrameCamera;
use crate::pbr_pipeline::SceneRenderer;
use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugPass, DebugStencilAttachment, FrameDebug3d, FrameDebugFeatures, elapsed_us, record_clear};
use crate::pixel_perfect::PixelPerfectRenderer;
use crate::tilemap::{TilemapCache, TilemapStats, WorldStream};
use crate::sprite_pass::{append_extracted_sprites, sprite_filter, SpriteQuadLighting, SpriteTexture, World2dDrawKind, World2dOrder};
use crate::LightMode2D;
use crate::sprite_mask::{MaskAssets, WorldMaskPass, WorldMaskRenderer};
use me_asset::{CookedTexture, SpriteImportSettings};
use me_base::AssetGuid;
use me_gpu::{needs_srgb_encoding, wgpu, BindlessTextureTable, GlyphAtlas, GpuDevice, OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadDraw, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, OrderedQuadStreamPass};
use me_gpu::{CanvasEffectStats, CanvasMaskStencil, LightMap2DObserver, LightMap2DRenderer};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

pub(crate) mod sprite_normals;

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

impl CanvasPaint<'_> {
    fn is_empty(&self) -> bool {
        match self {
            Self::Overlay(canvas) => canvas.quads.is_empty(),
            Self::Ordered(canvas) => canvas.primitives.is_empty(),
        }
    }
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
pub struct Frame2dStats {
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
    pub(crate) tilemaps: TilemapCache,
    pub(crate) sprite_binding_generation: u64,
    pub(crate) sprite_slot_generations: HashMap<u16, u64>,
    pub(crate) mask_assets: MaskAssets,
    pub(crate) world_masks: WorldMaskRenderer,
    pub(crate) sprite_debug_revision: u64,
    pub(crate) sprite_debug_lease: std::sync::Arc<()>,
    pub(crate) retired_sprite_slots: Vec<u16>,
    pub(crate) scene_sprite_warmup: Option<crate::sprite_assets::scene_warmup::Warmup>,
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
        self.world_masks = WorldMaskRenderer::default();
    }
}

impl SceneRenderer {
    /// Release removed blocks even when the Editor does not currently present a scene viewport.
    pub fn sync_tilemap_scene(&mut self, scene: &crate::tilemap::ExtractedTilemaps) { self.frame_2d.tilemaps.sync_scene(scene); }

    /// Visit live world Tile surfaces in draw order after resolving their Tile assets.
    /// Visits all occupied cells independent of a camera. Collision owns SolidCell contours.
    pub fn visit_tile_surfaces(&self, scene: &ExtractedScene, visit: impl FnMut(crate::tilemap::TileSurface<'_>)) {
        self.frame_2d.tilemaps.visit_surfaces(&scene.tilemaps, visit);
    }

    pub fn take_tilemap_warnings(&mut self) -> Vec<String> { self.frame_2d.tilemaps.take_warnings() }

    /// Per-chunk sampling and persistent upload measurements for the last viewport.
    pub fn tilemap_chunk_stats(&self) -> &[crate::tilemap::TilemapChunkStats] { &self.frame_2d.tilemaps.chunk_stats }

    /// Resolve the camera for the same extraction and target passed to `render_frame_with_draws`.
    pub fn frame_camera(&self, scene: &ExtractedScene, target_size: [u32; 2]) -> Option<FrameCamera> {
        scene.frame_camera(target_size, self.gpu.device.limits().max_texture_dimension_2d)
    }

    /// Register or refresh an imported texture. The slot also serves Canvas Sprite quads.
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

    pub(crate) fn render_composed_frame_with_debug_lighting(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>, preview: Lighting2DPreview, debug: &mut dyn FrameDebug3d) -> Frame2dStats {
        self.render_composed_frame_with_world(scene, target, canvas, &[], preview, None, Some(debug), None, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_composed_frame_with_world(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasPaint<'_>,
        external: &[World2dDraw<'_>], preview: Lighting2DPreview, mut observer: Option<&mut dyn LightMap2DObserver>, mut debug: Option<&mut dyn FrameDebug3d>,
        stack_load: Option<wgpu::LoadOp<wgpu::Color>>, lod_plan: Option<&crate::LodViewPlan>,
    ) -> Frame2dStats {
        if stack_load.is_none() { self.frame_2d.tilemaps.sync_scene(&scene.tilemaps); }
        self.frame_2d.tilemaps.begin_chunk_stats(&scene.tilemaps);
        let mut stats = Frame2dStats { lighting: Lighting2DStats { active_lights: scene.lighting_2d.active_lights(),
            matched_layers: scene.lighting_2d.matched_layers(), preview, ..Default::default() }, ..Default::default() };
        if target.size.contains(&0) { return stats; }
        let combined;
        let external = if scene.particle_draws_2d.draws().next().is_some() {
            combined = external.iter().copied().chain(scene.particle_draws_2d.draws()).collect::<Vec<_>>();
            &combined
        } else { external };
        let has_mask_receivers = !scene.sprite_mask_receivers.is_empty();
        let has_world_triangles = !scene.trails_2d.is_empty() || !scene.lines_2d.is_empty();
        let has_world_stream = has_world_triangles || !scene.sorting_groups_2d.is_empty() || has_mask_receivers || scene.sprites.iter().any(|sprite| sprite.skin.is_some())
            || TilemapCache::has_visible_layers(&scene.tilemaps) || external.iter().any(|item| !item.draw.is_empty());
        let srgb_world = (requires_srgb_world(target.format, external) || (has_world_triangles && needs_srgb_encoding(target.format)))
            .then(|| self.frame_2d.pixel_perfect.srgb_world_target(&self.gpu, target.size, target.format));
        let (world_color, world_format) = srgb_world.as_ref().map_or((target.color, target.format), |(view, _)| (view, target.format.add_srgb_suffix()));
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
        let mask_target = has_mask_receivers.then(|| self.frame_2d.world_masks.world_target(&self.gpu,
            pixel_layout.map_or(target.size, |layout| layout.reference_resolution), world_format));
        let presented_world_color = world_color;
        let world_color = mask_target.as_ref().filter(|_| pixel_layout.is_none() && stack_load.is_none()).unwrap_or(world_color);
        let pure_ortho = stack_load.is_some() || self.frame_2d.render_texture_label.is_some() && target.depth.is_none() || bypasses_3d_graph(scene);
        let geometry_only = debug.as_ref().is_some_and(|trace| trace.features().contains(FrameDebugFeatures::GEOMETRY_ONLY));
        if pure_ortho && geometry_only && let Some(trace) = debug.as_deref_mut() {
            let auto = (lod_plan.is_none() && !scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(scene, target.size, None));
            trace.geometry_view(None, scene, lod_plan.or(auto.as_ref()));
        }
        if !pure_ortho {
            let target = FrameTarget { color: world_color, format: world_format, ..target };
            let frozen = debug.as_ref().and_then(|trace| trace.frozen_lod_plan());
            if let Some(plan) = lod_plan.or(frozen.as_deref()) {
                if !self.render_urp_with_lod_plan(scene, target, plan, debug.as_mut().map(|trace| &mut **trace as &mut dyn FrameDebug3d)) { return stats; }
            } else if let Some(debug) = debug.as_deref_mut() {
                self.render_urp_with_debug(scene, target, Some(debug));
            } else {
                self.render_urp(scene, world_color, target.depth, target.size[0], target.size[1], world_format);
            }
            if stopped(&debug) || (scene.sprites.is_empty() && !has_world_stream && canvas.is_empty()) { return stats; }
        }
        if geometry_only { debug = None; }

        let frame = if stack_load.is_some() { crate::frame_camera::FrameProjection { view: scene.camera.view, projection: scene.camera.proj, grid: None } }
            else { scene.frame_projection(target.size, pixel_layout) };
        let state = &mut self.frame_2d;
        let view_proj = frame.view_proj();
        let world_triangles: Vec<_> = scene.trails_2d.iter().map(|trail| (trail.order, trail.project(view_proj)))
            .chain(scene.lines_2d.iter().map(|line| (line.order, line.project(view_proj)))).collect();
        let combined;
        let external = if world_triangles.is_empty() { external } else {
            combined = external.iter().copied().chain(world_triangles.iter().map(|(order, geometry)| World2dDraw::new(*order,
                OrderedQuadDraw::Primitives { primitives: geometry, light_slice: None }).with_light_mode(LightMode2D::Unlit))).collect::<Vec<_>>();
            &combined
        };
        let effective_masks = state.mask_assets.prepare(&scene.sprite_masks, frame.grid, debug.is_none());
        let lighting_enabled = preview.enabled() && stats.lighting.active_lights > 0 && view_proj.is_finite();
        state.lit_ranges.clear();
        if !pure_ortho && !has_world_stream {
            state.world_quads.clear();
            append_extracted_sprites(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, debug.is_some(),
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
                if has_world_stream {
                    state.tilemaps.set_mask_receivers(&scene.sprite_mask_receivers);
                    stats.tilemap = state.tilemaps.prepare(WorldStream { gpu, textures, layers: &scene.tilemaps, sprites: &scene.sprites,
                        sorting_groups: &scene.sorting_groups_2d, sprite_textures: &state.sprites, sprite_normals: &state.sprite_normals, projection: &frame, external,
                        capture_sources: debug.is_some(), lit_external: &scene.lighting_2d.lit_external }, &mut state.world_quads,
                        lighting_enabled.then_some(&mut state.lit_ranges));
                } else if pure_ortho {
                    state.world_quads.clear();
                    append_extracted_sprites(&scene.sprites, &state.sprites, &mut state.world_quads, frame.grid, debug.is_some(),
                        lighting_enabled.then_some(SpriteQuadLighting { view_proj, sorting_groups: None, ranges: &mut state.lit_ranges, normals: &state.sprite_normals }));
                }
                let visible = state.lit_ranges.iter().fold(0, |bits, range| bits | rank_bit(range.rank))
                    | if has_world_stream { state.tilemaps.lit_layers() } else { 0 };
                let plan = LightingPlan2D::build(&scene.lighting_2d, &scene.sprites, &state.sprites, frame.grid, visible, &mut state.lighting_diagnostics);
                let lightmap = if plan.is_empty() { None } else {
                    let directional = (has_world_stream && state.tilemaps.lit_normal_layers() != 0)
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
            }

            if !stopped(&debug) && !stopped_by_observer && let (Some(reference), Some(layout)) = (&reference, pixel_layout) {
                state.pixel_perfect.composite(gpu, &mut encoder, reference, world_color, layout, world_format, &mut debug);
                tracing::trace!(?layout, world_quads = stats.world.quads, "pixel-perfect world composition");
            }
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
        me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));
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

fn stack_camera_start(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, target: &FrameTarget<'_>, load: wgpu::LoadOp<wgpu::Color>) {
    let label = "camera_stack_target_2d";
    let mut info = color_pass(label, "target_color", target.color, load);
    let depth_ops = wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store };
    info.depth = target.depth.map(|view| DebugAttachment { name: "target_depth", view, array_layer: None, ops: depth_ops });
    let start = me_gpu::time::Instant::now();
    let debug_info = debug.is_some().then_some(&info);
    let pass = crate::pbr_pipeline::frame_debug_3d::begin_pass(encoder, debug, wgpu::RenderPassDescriptor {
        label: Some(label), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target.color, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: target.depth.map(|view| wgpu::RenderPassDepthStencilAttachment { view, depth_ops: Some(depth_ops), stencil_ops: None }),
        timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    }, debug_info);
    crate::pbr_pipeline::frame_debug_3d::close_pass(pass, debug_info);
    if target.depth.is_some() || matches!(load, wgpu::LoadOp::Clear(_)) { record_clear(debug, label, elapsed_us(Some(start))); }
    if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
}

pub(crate) fn requires_srgb_world(format: wgpu::TextureFormat, draws: &[World2dDraw<'_>]) -> bool {
    needs_srgb_encoding(format) && draws.iter().any(|item| item.order.kind() == World2dDrawKind::Particle && !item.draw.is_empty())
}

pub(crate) fn bypasses_3d_graph(scene: &ExtractedScene) -> bool {
    scene.camera.projection == CameraProjection::Orthographic
        && scene.camera.clear_flags == CameraClearFlags::SolidColor && !scene.has_3d_draws()
}

pub(crate) fn stopped(debug: &Option<&mut dyn FrameDebug3d>) -> bool { debug.as_ref().is_some_and(|debug| debug.stopped()) }

pub(crate) fn color_pass<'a>(label: &'static str, name: &'static str, view: &'a wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> DebugPass<'a> {
    DebugPass { label, graph: None, depth: None, stencil: None, sampled_lightmap: false, directional_colors: None, color: Some(DebugAttachment { name, view, array_layer: None,
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } }) }
}

fn clear_target(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, label: &'static str,
    view: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>,
) {
    if debug.is_none() {
        OrderedQuadRenderer::clear_target(encoder, view, color, depth);
        return;
    }
    let name = if label == "clear_pixel_perfect_ref" { "pixel-perfect reference color" } else { "target_color" };
    let mut info = color_pass(label, name, view, wgpu::LoadOp::Clear(color));
    info.depth = depth.map(|view| DebugAttachment { name: "target_depth", view, array_layer: None,
        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store } });
    let writes = debug.as_deref_mut().and_then(|debug| debug.begin_pass(&info));
    let started = me_gpu::time::Instant::now();
    OrderedQuadRenderer::clear_target_with_timing(encoder, view, color, depth, label, writes);
    record_clear(debug, label, elapsed_us(Some(started)));
    if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
}

struct QuadTrace<'a> { debug: &'a mut dyn FrameDebug3d, stage: &'static str }

impl OrderedDrawObserver for QuadTrace<'_> {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.debug.ordered_draw(self.stage, draw);
        self.debug.stopped()
    }
}

pub(crate) fn ordered_pass(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, info: &DebugPass<'_>,
    stage: &'static str, run: &mut dyn for<'a> FnMut(&mut wgpu::CommandEncoder, Option<OrderedPassTrace<'a>>) -> OrderedQuadStats,
) -> OrderedQuadStats {
    let Some(debug) = debug.as_deref_mut() else { return run(encoder, None); };
    let query = debug.begin_pass(info).map(|writes| (writes.query_set.clone(), writes.beginning_of_pass_write_index, writes.end_of_pass_write_index));
    let writes = query.as_ref().map(|(query_set, begin, end)| wgpu::RenderPassTimestampWrites {
        query_set, beginning_of_pass_write_index: *begin, end_of_pass_write_index: *end,
    });
    let stats = run(encoder, Some(OrderedPassTrace { label: info.label, writes, draws: &mut QuadTrace { debug, stage } }));
    debug.end_pass(gpu, encoder, info);
    stats
}

pub(crate) fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}
