//! Per-viewport Canvas paint packets and Sprite asset resolution for the editor compositor.

use crate::controls::tile_brush;
use crate::game_input::{GameScreenPlan, game_view, layout_game_canvas};
use crate::inspector_particle_2d::flipbook_actions::sync_frame_assets;
use crate::inspector_panel::tile_inspector_actions::preview as tile_preview;
use crate::state::{EditorState, ViewportTab};
use crate::tile_anim_scene_preview::BrushAnimation;
use me_app::App;
use me_asset::{AssetMeta, CookCache, ImporterKind, SpriteAtlasCatalog};
use me_base::AssetGuid;
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, OrderedQuad, QuadFilter};
use me_render::particle_2d_assets::ParticleSpritePolicy;
use me_render::particle_2d_frame::{ExtractedParticles2D, ParticleDrawFrame2D};
use me_render::particle_3d_frame::ParticleDrawFrame3D;
use me_render::{SceneRenderer, SpriteMask2D, SpriteMaskPreviewSample};
use me_render::tile_assets::TileAssets;
use me_render::sprite_assets::{AtlasPageTexture, LoadedSprite, SpriteAssets, SpriteMaskAssets, SpriteReference, SpriteSampling, cook_source, sprite_filter};
use me_scene::UiImage;
use me_ui::{PaintOutput, TextEngine};
use me_ui_bridge::{CanvasInlineSpriteAssets, CanvasMaskAssets, CanvasRuntime, CanvasScreenPresentation, CanvasScreenSpan};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

mod geometry;
mod render_texture;
pub(crate) use geometry::{PreviewCamera, PreviewTransform};

#[derive(Default)]
pub(crate) struct CanvasPreview {
    views: HashMap<u32, Vec<OrderedQuad>>,
    textures: HashMap<(Option<AssetGuid>, u32), HashMap<String, SpriteCacheEntry>>,
    scene_runtime: CanvasRuntime,
    scene_glyphs: SceneGlyphs,
    ghost_scene_runtime: CanvasRuntime,
    scene_without_camera_runtime: CanvasRuntime,
    overlay_scene_runtime: CanvasRuntime,
    canvas_primitives: HashMap<u32, Vec<OrderedPrimitive>>,
    pub(crate) game_screen: Option<Arc<CanvasScreenPresentation>>,
    pub(crate) game_spans: Vec<CanvasScreenSpan>,
    assets: Option<Result<SpriteAssets, String>>,
    particle_3d_warnings: HashSet<String>,
    sprite_masks: SpriteMaskAssets,
    pub(crate) tiles: TileAssets,
    pub(crate) tile_brush_active: bool,
    asset_index_revision: u64,
    sprite_assets_epoch: u64,
    catalog_stamp: Option<SystemTime>,
    refresh_check: Option<Instant>,
    pub(crate) native_previews: crate::sprite_importer::native::Worker,
    preview_cache: Option<CookCache>,
    source_previews: HashMap<u32, SourcePreview>,
    normal_preview: ImporterNormalPreview,
    project_root: PathBuf,
    play_scene_revision: Option<u64>,
    play_scene_changed: bool,
    render_textures: me_ui_bridge::render_texture::RenderTextureFrame,
    render_texture_index: render_texture::IndexRefresh,
    render_texture_edit_frame: u64,
    render_texture_logged: Option<(Option<u64>, bool)>,
    pub(crate) render_texture_preview: Option<AssetGuid>,
}

mod normal_orbit;

#[derive(Default)]
struct SceneGlyphs {
    atlas: Option<GlyphAtlas>,
    publication: Option<(u64, usize)>,
    saturated: bool,
}

impl SceneGlyphs {
    fn enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("MENGINE_SCENE_TEXT_RASTER").is_none_or(|value| value != "0"))
    }

    fn bind(&mut self, frame: &me_ui_bridge::CanvasFrame, gpu: &GpuDevice, wanted: Option<bool>) {
        let Some(dense) = wanted else {
            self.release(frame);
            self.publication = None;
            self.saturated = false;
            return;
        };
        let publication = frame.font_publication_identity();
        if self.publication != Some(publication) {
            self.release(frame);
            self.publication = Some(publication);
            self.saturated = false;
        }
        if self.saturated || (!dense && self.atlas.is_none()) { return; }
        let atlas = self.atlas.get_or_insert_with(|| GlyphAtlas::new(gpu, 2048));
        atlas.begin_frame();
        frame.with_layout_text(|text| text.set_scene_canvas_atlas(Some(atlas)));
    }

    fn release(&mut self, frame: &me_ui_bridge::CanvasFrame) {
        if self.atlas.take().is_some() { frame.with_layout_text(|text| text.set_scene_canvas_atlas(None)); }
    }

    fn fallback(&mut self, frame: &me_ui_bridge::CanvasFrame) {
        // Replay the unfinished paint with the original atlas. Avoid repeatedly
        // allocating a full auxiliary atlas while the same publication is visible.
        self.release(frame);
        self.saturated = true;
    }
}

use normal_orbit::NormalPreview as ImporterNormalPreview;

type SpriteStamp = (Option<SystemTime>, Option<SystemTime>);

struct SpriteCacheEntry {
    path: PathBuf,
    stamp: SpriteStamp,
    sprite: Option<LoadedSprite>,
    #[cfg(any(test, feature = "qa-harness"))]
    atlas: Option<me_render::sprite_assets::SpriteAtlasBinding>,
    world_normal_bound: bool,
    diagnostic: Option<SpriteAssetProblem>,
}

#[derive(Clone)]
pub(crate) enum SpriteAssetProblem {
    Missing(String),
    SourceFallback(String),
}

/// The native resolver's last published result for the exact authored reference.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) enum SpriteMaskSamplingFeedback {
    #[default]
    Unresolved,
    Resolved { sampling: SpriteSampling, generation: u64 },
    Missing(String),
}

#[derive(Default)]
pub(crate) struct SpriteMaskAuthoringSamples(Vec<(SpriteReference, SpriteMaskSamplingFeedback, Option<SpriteMaskPreviewSample>)>);

impl SpriteMaskAuthoringSamples {
    pub(crate) fn references(app: &App, state: &EditorState) -> Vec<SpriteReference> {
        let mut references = Vec::new();
        for entity in [state.selected, state.inspected_entity()].into_iter().flatten() {
            let Some(mask) = app.world.get::<SpriteMask2D>(entity) else { continue; };
            let reference = mask.reference();
            if !reference.is_empty() && !references.contains(&reference) { references.push(reference); }
        }
        references
    }

    pub(crate) fn feedback(&self, reference: &SpriteReference) -> &SpriteMaskSamplingFeedback {
        self.0.iter().find(|(key, ..)| key == reference).map_or(&SpriteMaskSamplingFeedback::Unresolved, |(_, status, _)| status)
    }

    pub(crate) fn sample(&self, reference: &SpriteReference) -> Option<&SpriteMaskPreviewSample> {
        self.0.iter().find(|(key, ..)| key == reference)?.2.as_ref()
    }
}

struct SourceRevision {
    path: PathBuf,
    pixels: Option<crate::sprite_importer::live::Stamp>,
    srgb: bool,
}

struct SourcePreview {
    source: SourceRevision,
    reimport_revision: u64,
    publication: Option<u64>,
    texture: Option<AtlasPageTexture>,
    slot: Option<u16>,
    error: Option<String>,
}

impl SourcePreview {
    fn retry(&self, path: &Path, live: &crate::sprite_importer::live::Source, revision: u64, dirty: bool) -> bool {
        let same_path = self.source.path == path;
        if same_path && dirty && self.texture.is_some() { return false; }
        !same_path || self.source.pixels != live.stamps[0] || self.source.srgb != live.srgb()
            || self.error.is_some() && self.reimport_revision != revision
    }
}

impl CanvasPreview {
    pub(crate) fn quads(&self, view_id: u32) -> &[OrderedQuad] {
        self.views.get(&view_id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn importer_lit_scene(&self) -> Option<&me_render::ExtractedScene> { self.normal_preview.scene() }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn scene_canvas_runtime(&self) -> &CanvasRuntime { &self.scene_runtime }

    pub(crate) fn resolved_sprite(&self, reference: &SpriteReference) -> Option<LoadedSprite> {
        self.textures.get(&(reference.guid, reference.slice_id))?.get(&reference.path)?.sprite
    }

    pub(crate) fn sync_adaptive_inspector(&mut self, app: &mut App, state: &mut EditorState, renderer: &mut SceneRenderer) {
        crate::scene_sprite_adaptive::sync_textures(state, app, |state, reference| {
            self.refresh_assets_if_changed(state, renderer);
            self.sync_sprite(state, renderer, reference.clone(), true);
            self.resolved_sprite(&reference).map(|sprite| sprite.texture)
        });
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn sprite_atlas_binding(&self, reference: &SpriteReference) -> Option<&me_render::sprite_assets::SpriteAtlasBinding> {
        self.textures.get(&(reference.guid, reference.slice_id))?.get(&reference.path)?.atlas.as_ref()
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn set_replay_atlas_draw_filter(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, reference: &SpriteReference,
        filter: me_asset::SpriteFilterMode) -> Result<me_gpu::QuadFilter, String>
    {
        let assets = self.assets.as_mut().ok_or("Editor Canvas Sprite assets are unpublished")?.as_mut().map_err(|error| error.clone())?;
        assets.set_atlas_draw_filter(reference, filter)?;
        if let Some(paths) = self.textures.get_mut(&(reference.guid, reference.slice_id)) { paths.remove(&reference.path); }
        self.sync_sprite(state, renderer, reference.clone(), false);
        self.resolved_sprite(reference).map(|sprite| sprite.texture.filter).ok_or("Editor Canvas draw binding is unavailable".into())
    }

    pub(crate) fn scene_glyph_atlas(&self) -> Option<&GlyphAtlas> { self.scene_glyphs.atlas.as_ref() }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn scene_frame(&self) -> &me_ui_bridge::CanvasFrame { self.scene_runtime.frame() }

    pub(crate) fn primitives(&self, view_id: u32) -> &[OrderedPrimitive] {
        self.canvas_primitives.get(&view_id).map_or(&[], Vec::as_slice)
    }

    fn prepare_preview_particles(&mut self, app: &App, state: &EditorState, renderer: &mut SceneRenderer) -> ParticleDrawFrame2D {
        let batches = crate::particle_preview::scene_batches(state, app, 0).map(|batch| (batch.order, batch.config, batch.quads, batch.trails));
        ParticleDrawFrame2D::prepare_preview_emitters_with_trails(batches, renderer, &mut self.assets, &state.project_root)
            .expect("Editor particle assets use the missing Sprite fallback")
    }

    pub(crate) fn resolve_sprite_for_particle_3d(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<me_render::SpriteTexture, String> {
        self.refresh_assets_if_changed(state, renderer);
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
        match assets.as_mut().map_err(|error| error.clone()).and_then(|assets| assets.resolve(renderer, reference)) {
            Ok(sprite) => Ok(sprite.texture),
            Err(_) => Ok(me_render::SpriteTexture::default()),
        }
    }

    pub(crate) fn prepare_game_particles_3d(&mut self, app: &App, state: &mut EditorState, renderer: &mut SceneRenderer, paint: &PaintOutput) -> ParticleDrawFrame3D {
        if !state.is_playing || !paint.viewports.iter().any(|slot| matches!(slot.view_id, 0 | 2)) { return ParticleDrawFrame3D::default(); }
        let simulation = app.world.get_resource::<me_vfx::ParticleRuntime3D>().map(me_vfx::ParticleRuntime3D::simulation);
        let Some(simulation) = simulation.filter(|simulation| simulation.emitters().next().is_some()) else { return ParticleDrawFrame3D::default(); };
        self.refresh_assets_if_changed(state, renderer);
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
        ParticleDrawFrame3D::prepare_editor(simulation, renderer, assets)
    }

    fn prepare_scene_particles_3d(&mut self, app: &App, state: &mut EditorState, renderer: &mut SceneRenderer) -> ParticleDrawFrame3D {
        let reference = crate::particle_preview::texture_reference(&state.particle_preview);
        let snapshot = crate::particle_preview::scene_simulation_3d(state, app, 0);
        if reference.is_none() && snapshot.is_none() {
            state.particle_preview.sprite_warning = false;
            return ParticleDrawFrame3D::default();
        }
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
        let frame = snapshot.map_or_else(ParticleDrawFrame3D::default, |snapshot| ParticleDrawFrame3D::prepare_editor(snapshot, renderer, assets));
        state.particle_preview.sprite_warning = reference.is_some_and(|reference| {
            !frame.warnings().is_empty() || assets.as_mut().map_or(true, |assets| assets.resolve(renderer, &reference).is_err())
        });
        frame
    }

    pub(crate) fn advance_scene(&mut self, app: &mut App, state: &mut EditorState, renderer: &mut SceneRenderer) -> bool {
        self.advance_scene_with(app, state, renderer, || Ok(()))
    }

    pub(crate) fn advance_scene_with(&mut self, app: &mut App, state: &mut EditorState, renderer: &mut SceneRenderer, check_staged: impl FnOnce() -> Result<(), String>) -> bool {
        app.world.insert_resource(me_scene::scene_switch::RenderDrivenSceneSwitch);
        if self.project_root != state.project_root { self.refresh_assets_if_changed(state, renderer); }
        let mut prepared = None;
        let changed = crate::play_scene_switch::advance_with(&mut app.world, |scratch, project| {
            // The scratch world contains every scene that will remain resident after commit.
            let checked = me_scene::scene_switch::take_checked_sprite_assets(scratch, project);
            prepared = Some(renderer.stage_sprite_scene_with_assets(project, self.assets.as_ref().and_then(|assets| assets.as_ref().ok()), checked, |renderer, assets| {
                me_ui_bridge::scene_sprite_warmup::prepare(scratch, project, renderer, assets)?;
                check_staged()
            })?);
            Ok(())
        });
        if let Some(kind) = changed {
            self.assets = renderer.commit_sprite_scene(prepared.expect("scene resources prepared before commit"));
            self.reset_scene_bindings(app, state, kind == me_scene::scene_switch::SceneChangeKind::Single);
            self.play_scene_revision = app.world.get_resource::<me_script::SceneSwitchQueue>().map(|queue| queue.revision);
            self.play_scene_changed = true;
            self.sync_mask_assets(app, state, renderer);
        }
        changed.is_some()
    }

    fn reset_scene_bindings(&mut self, app: &mut App, state: &mut EditorState, reset_canvas: bool) {
        state.close_frame_debugger(Some("Runtime scene changed"));
        self.views.clear();
        self.canvas_primitives.clear();
        self.game_screen = None;
        self.game_spans.clear();
        self.sprite_assets_epoch += 1;
        self.textures.clear();
        state.sorting_scene.samples.clear();
        // Inspector previews belong to the project and keep their renderer slots on scene switches.
        self.normal_preview.clear();
        self.tiles = TileAssets::default();
        self.sprite_masks = SpriteMaskAssets::default();
        state.sprite_normal_runtime.clear();
        state.particle_inspector.frame_assets.clear();
        if reset_canvas {
            app.world.remove_resource::<CanvasInlineSpriteAssets>();
            app.world.remove_resource::<CanvasMaskAssets>();
            app.world.remove_resource::<me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets>();
        }
    }

    pub(crate) fn sync_mask_assets(&mut self, app: &mut App, state: &mut EditorState, renderer: &mut SceneRenderer) {
        let revision = app.world.get_resource::<me_script::SceneSwitchQueue>().map(|queue| queue.revision);
        let stopped_after_change = !state.is_playing && std::mem::take(&mut self.play_scene_changed);
        if stopped_after_change || self.play_scene_revision != revision && (self.play_scene_revision.is_some_and(|old| old > 1) || revision.is_some_and(|new| new > 1)) {
            renderer.reset_sprite_assets();
            self.source_previews.clear();
            self.assets = None;
            self.reset_scene_bindings(app, state, true);
        }
        self.play_scene_revision = revision;
        self.refresh_assets_if_changed(state, renderer);
        renderer.sync_sprite_shape_assets(&mut app.world, &mut self.assets, &state.project_root);
        crate::inspector_2d::inspector_sprite_shape_2d::sprites::sync(&mut app.world, renderer);
        CanvasInlineSpriteAssets::sync(&mut app.world, renderer, &mut self.assets, &state.project_root, Some(self.sprite_assets_epoch));
        me_ui_bridge::CanvasRawImageAssets::sync(&mut app.world, renderer, &state.project_root);
        CanvasMaskAssets::sync(&mut app.world, renderer, &mut self.assets, &state.project_root);
        state.finish_mask_checks(app);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(&mut app.world, renderer, &mut self.assets, &state.project_root, Some(self.sprite_assets_epoch));
    }

    pub(crate) fn prepare(&mut self, app: &mut App, state: &mut EditorState, paint: &PaintOutput, scenes: [Option<&mut crate::ViewportSceneSlot>; 2], mut resources: CanvasResources<'_>, authoring_masks: Vec<SpriteReference>, playing_particles_3d: ParticleDrawFrame3D) {
        crate::localization_preview::sync(state, &mut app.world);
        if self.scene_glyphs.publication.is_some()
            && (!state.scene_is_2d || !paint.viewports.iter().any(|slot| slot.view_id == 0)
                || scenes[0].as_ref().is_none_or(|scene| scene.is_none()))
        {
            self.scene_glyphs.bind(self.scene_runtime.frame(), resources.gpu, None);
        }
        crate::sprite_atlas_ui::poll_pack(state);
        self.sync_mask_assets(app, state, resources.renderer);
        for quads in self.views.values_mut() { quads.clear(); }
        for primitives in self.canvas_primitives.values_mut() { primitives.clear(); }
        self.game_screen = None;
        self.game_spans.clear();
        self.normal_preview.begin_frame();
        self.prepare_asset_previews(app, state, paint, resources.renderer);
        let inspected = crate::inspector_particle_2d::inspected_sprite(state, app);
        state.particle_inspector.sprite_diagnostic = inspected.and_then(|reference| {
            self.sync_sprite(state, resources.renderer, reference.clone(), false);
            let issue = self.textures.get(&(reference.guid, reference.slice_id))?.get(&reference.path)?.diagnostic.clone()?;
            Some((reference, issue))
        });
        let inspected = crate::inspector_particle_3d::inspected_sprite(state, app);
        state.particle_3d_inspector.texture_diagnostic = inspected.map(|reference| {
            self.sync_sprite(state, resources.renderer, reference.clone(), false);
            let issue = self.textures.get(&(reference.guid, reference.slice_id)).and_then(|entries| entries.get(&reference.path)).and_then(|entry| entry.diagnostic.clone());
            (reference, issue)
        });
        sync_frame_assets(state, app, resources.renderer, &mut self.assets);
        let mut references = Vec::new();
        for scene in scenes.iter().flatten().filter_map(|s| s.as_ref()) {
            references.extend(scene.0.sprites.iter().filter(|sprite| !sprite.missing_texture).map(|s| SpriteReference { guid: s.sprite_guid, path: s.sprite_path.clone(), slice_id: s.sprite_slice_id }));
        }
        me_scene::tilemap_physics::set_tilemap_physics_project(&mut app.world, &state.project_root, state.asset_index_revision);
        if !state.is_playing { me_scene::tilemap_physics::sync_edit_tilemap_physics(&mut app.world); }
        let tilemaps = &app.world.resource::<me_render::ExtractedScene>().tilemaps;
        resources.renderer.sync_tilemap_scene(tilemaps);
        for warning in resources.renderer.take_tilemap_warnings() { state.log("WARN", warning); }
        let selected = state.tile_brush.tile().map(|tile| (tile.tile_guid, tile.tile_path.clone()));
        let mut used_tiles = Cow::Borrowed(tilemaps.used_references());
        if let Some(reference) = &selected && !used_tiles.contains_key(reference) {
            used_tiles.to_mut().insert(reference.clone(), me_render::tilemap::TileUse {
                layer: state.tile_brush.target().unwrap_or(me_ecs::Entity::PLACEHOLDER),
                cell: me_ecs::tilemap::CellCoord::new(0, 0),
            });
        }
        if !used_tiles.is_empty() || self.assets.is_some() {
            let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
            for message in self.tiles.sync(&state.project_root, resources.renderer, assets, &used_tiles) { state.log("WARN", message); }
        }
        state.tile_brush.set_asset_state(selected.as_ref().and_then(|reference| self.tiles.state(reference)));
        state.tile_brush.set_rule_state(selected.as_ref().and_then(|reference| self.tiles.rule_state(reference)).map(|_| state.asset_index_revision));
        tile_brush::validate(state, app);
        self.tile_brush_active = state.tile_brush.mode().is_some();
        if !paint.viewports.iter().any(|slot| slot.view_id == 0) || state.tools.frame_dbg.frozen(0) {
            state.tile_brush.cancel("Scene view closed");
            state.tile_brush.pointer_left();
        }
        tile_brush::sync_scene_cell(state, app, &self.tiles);
        if !scenes.iter().flatten().any(|scene| scene.is_some()) {
            self.sync_world_sprite_masks(app, state, resources.renderer, authoring_masks);
            return;
        }
        let brush_animation = if self.tile_brush_active && !state.is_playing && state.scene_is_2d && !state.tools.frame_dbg.frozen(0) {
            state.tile_brush.tile().and_then(|tile| BrushAnimation::for_tile(state, tile))
        } else { None };
        if let Some(animation) = &brush_animation { references.extend(animation.frames.iter().cloned()); }
        // Match Player texture residency order across world and Canvas references.
        let mut authored = std::collections::BTreeMap::new();
        for reference in references {
            if !reference.is_empty() { authored.insert(reference, true); }
        }
        for (image, mask) in app.world.query::<(&UiImage, Option<&me_scene::UiMask>)>().iter(&app.world) {
            if mask.is_some_and(|mask| mask.enabled) { continue; }
            let reference = SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id };
            if !reference.is_empty() { authored.entry(reference).or_insert(false); }
        }
        for (reference, world) in authored { self.sync_sprite(state, resources.renderer, reference, world); }
        let playing_particles = if state.is_playing {
            ParticleDrawFrame2D::prepare(app.world.resource::<ExtractedParticles2D>(), resources.renderer, &mut self.assets,
                &state.project_root, ParticleSpritePolicy::Editor, |_| true).expect("Editor particle assets use the missing Sprite fallback")
        } else { ParticleDrawFrame2D::default() };
        let mut preview_particles = None;
        let mut scene_particles_3d = playing_particles_3d;
        if state.is_playing { state.particle_preview.sprite_warning = false; }
        if scenes[0].as_ref().is_some_and(|scene| scene.is_some()) {
            if !state.is_playing {
                preview_particles = Some(self.prepare_preview_particles(app, state, resources.renderer));
                scene_particles_3d = self.prepare_scene_particles_3d(app, state, resources.renderer);
            } else if !state.hidden_entities.is_empty() {
                preview_particles = Some(ParticleDrawFrame2D::prepare(app.world.resource::<ExtractedParticles2D>(), resources.renderer, &mut self.assets,
                    &state.project_root, ParticleSpritePolicy::Editor, |entity| !state.hidden_entities.contains(&entity.to_bits()))
                    .expect("Editor particle assets use the missing Sprite fallback"));
            }
        }
        for warning in scene_particles_3d.warnings() {
            if !self.particle_3d_warnings.contains(warning) { state.log("WARN", warning); }
        }
        self.particle_3d_warnings = scene_particles_3d.warnings().iter().cloned().collect();
        self.sync_world_sprite_masks(app, state, resources.renderer, authoring_masks);
        for warning in resources.renderer.take_particle_sprite_warnings() { state.log("WARN", warning); }
        if let Some(Ok(assets)) = &mut self.assets {
            for warning in assets.take_warnings() { state.log("WARN", warning); }
        }
        if let Some(Some((scene, width, height))) = scenes[1].as_deref()
            && let Some(view) = paint.viewports.iter().find(|slot| slot.view_id == 2)
        {
            state.remember_game_view(game_view(&app.world, view.rect, [*width, *height], scene).viewport);
        }
        self.prepare_render_textures(app, state, paint, &mut resources, &playing_particles, &scene_particles_3d);
        let restore_effect = crate::inspector_graphic_effects::apply_preview(state, &mut app.world);
        let scene_only = scenes[1].as_ref().is_none_or(|slot| slot.is_none()) || !paint.viewports.iter().any(|slot| slot.view_id == 2);
        for (index, slot) in scenes.into_iter().enumerate().rev() {
            let Some((scene, width, height)) = slot.and_then(Option::as_mut) else { continue };
            let tab = if index == 0 { ViewportTab::Scene } else { ViewportTab::Game };
            scene.tilemaps.set_animation_clock(crate::tile_anim_scene_preview::view_clock(state, app, tab));
            scene.particle_draws_2d = if index == 0 { preview_particles.take().unwrap_or_else(|| playing_particles.clone()) }
                else if scene.active_camera.is_some() { playing_particles.clone() } else { ParticleDrawFrame2D::default() };
            if index == 0 {
                scene.particle_draws_3d = std::mem::take(&mut scene_particles_3d);
                for layer in &mut scene.tilemaps.layers {
                    if state.hidden_entities.contains(&layer.entity.to_bits()) || layer.grid_entity.is_some_and(|grid| state.hidden_entities.contains(&grid.to_bits())) {
                        layer.visible = false;
                    }
                }
            }
            for sprite in &mut scene.sprites {
                if sprite.missing_texture { continue; }
                if let Some(entry) = self.textures.get(&(sprite.sprite_guid, sprite.sprite_slice_id)).and_then(|paths| paths.get(&sprite.sprite_path)) {
                    sprite.missing_texture = entry.sprite.is_none();
                    if let Some(resolved) = entry.sprite {
                        sprite.sprite_guid = Some(resolved.key.guid);
                    }
                }
            }
            let id = [0, 2][index];
            let Some(view) = paint.viewports.iter().find(|slot| slot.view_id == id) else { continue };
            let target = [*width, *height];
            let primitives = self.canvas_primitives.entry(id).or_default();
            let resolve = |guid, path: &str, slice_id| self.textures.get(&(guid, slice_id)).and_then(|paths| paths.get(path)).and_then(|entry| entry.sprite.map(|sprite| sprite.texture));
            if id == 0 {
                let local = me_ui::UiRect { x: 0.0, y: 0.0, ..view.rect };
                crate::rect_tool::append_scene_grid(app, state, local, target, primitives);
                let authoring = crate::rect_tool_projection::scene_view(&mut app.world, state, local, target, scene);
                let show_camera_planes = !state.scene_is_2d && authoring.camera.is_some()
                    && app.world.query::<&me_scene::UiCanvas>().iter(&app.world).any(|canvas| canvas.render_mode == me_scene::CanvasRenderMode::ScreenSpaceCamera);
                if scene_only && (app.world.query::<&me_scene::UiVirtualList>().iter(&app.world).next().is_some()
                    || app.world.query::<&me_scene::TransientSceneEntity>().iter(&app.world).next().is_some()) {
                    app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| { runtime.layout_frame(world, authoring); });
                }
                self.scene_runtime.layout_frame_with_text(&mut app.world, authoring, &mut *resources.text);
                let wants_scene_atlas = (state.scene_is_2d && SceneGlyphs::enabled())
                    .then(|| self.scene_runtime.scene_text_atlas_requirement(&app.world)).flatten();
                self.scene_glyphs.bind(self.scene_runtime.frame(), resources.gpu, wants_scene_atlas);
                for issue in self.scene_runtime.take_diagnostics().into_iter().filter(|issue| issue.reason.is_image_mask()) {
                    state.log_canvas_diagnostic(issue);
                }
                state.log_content_fit_diagnostics(self.scene_runtime.take_content_fit_diagnostics());
                crate::inspector_image_fill::gradient::with_scene_preview(state, &mut app.world, |world| {
                    if !show_camera_planes {
                        let mut append = |resources: &mut CanvasResources<'_>, primitives: &mut Vec<OrderedPrimitive>| {
                            let mut image_ghosts = Vec::new();
                            if state.scene_is_2d && !state.scene_mask_clip {
                                self.ghost_scene_runtime.prepare_visual_subpass(self.scene_runtime.frame());
                                crate::canvas_clip_ghost::append(self.scene_runtime.frame(), &mut self.ghost_scene_runtime, world, resources, resolve, primitives, &mut image_ghosts);
                            }
                            self.scene_runtime.append_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, primitives);
                            primitives.extend(image_ghosts);
                        };
                        let scene_start = primitives.len();
                        if let Some(atlas) = self.scene_glyphs.atlas.as_mut() {
                            let mut preview = CanvasResources { gpu: resources.gpu, atlas: &mut *atlas,
                                renderer: &mut *resources.renderer, text: &mut *resources.text };
                            append(&mut preview, primitives);
                            if atlas.allocation_failures() > 0 {
                                primitives.truncate(scene_start);
                                self.scene_glyphs.fallback(self.scene_runtime.frame());
                                append(&mut resources, primitives);
                            }
                        } else {
                            append(&mut resources, primitives);
                        }
                    } else {
                        // Build the World/Overlay stream separately so Camera falls between both bands.
                        let mut without_camera_planes = authoring;
                        if let Some(camera) = &mut without_camera_planes.camera { camera.visible_rect = [0; 4]; }
                        self.scene_without_camera_runtime.prepare_visual_subpass(self.scene_runtime.frame());
                        self.scene_without_camera_runtime.layout_frame_with_text(world, without_camera_planes, &mut *resources.text);
                        self.scene_without_camera_runtime.append_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, primitives);
                        // A zero-visible camera and disabled World preview leave the Overlay suffix.
                        let mut overlay_only = without_camera_planes;
                        overlay_only.world_preview = None;
                        self.overlay_scene_runtime.prepare_visual_subpass(self.scene_runtime.frame());
                        self.overlay_scene_runtime.layout_frame_with_text(world, overlay_only, &mut *resources.text);
                        let mut suffix = Vec::new();
                        self.overlay_scene_runtime.append_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, &mut suffix);
                        primitives.truncate(primitives.len().saturating_sub(suffix.len()));
                        crate::canvas_scene_camera::append(&self.scene_runtime, world, &mut resources, resolve, primitives);
                        primitives.extend(suffix);
                    }
                });
                let brush_texture = |cell| {
                    let frame = brush_animation.as_ref()?.frame(cell)?;
                    resolve(frame.guid, &frame.path, frame.slice_id)
                };
                tile_brush::overlay::append(app, state, view.rect, target, scene, &self.tiles, brush_texture, primitives);
                crate::canvas_clip_gizmos::append_bands(self.scene_runtime.frame(), &app.world, state, primitives);
            } else {
                let view = game_view(&app.world, view.rect, target, scene);
                self.game_screen = app.world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.clone());
                app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                    layout_game_canvas(world, &mut runtime, view);
                    if self.game_screen.is_some() {
                        runtime.append_screen_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, primitives, &mut self.game_spans);
                    } else { runtime.append_primitives(world, resources.gpu, resources.atlas, resources.text, resolve, primitives); }
                });
                state.log_canvas_diagnostics(app);
                state.finish_mask_checks(app);
            }
        }
        if let Some(restore) = restore_effect { restore.restore(&mut app.world); }
    }

    fn sync_world_sprite_masks(&mut self, app: &App, state: &mut EditorState, renderer: &mut SceneRenderer, authoring: Vec<SpriteReference>) {
        let references = app.world.resource::<me_render::ExtractedScene>().sprite_masks.iter().map(|mask| mask.authored.reference());
        let mut warnings = Vec::new();
        self.sprite_masks.sync(&state.project_root, renderer, &mut self.assets, references.chain(authoring.iter().cloned()),
            SceneRenderer::bind_sprite_mask_sample, |warning| warnings.push(warning));
        for warning in warnings { state.log("WARN", warning); }
        state.sprite_mask_samples.0 = authoring.into_iter().map(|reference| {
            let preview = renderer.sprite_mask_preview_sample(&reference);
            let status = if let Some(sample) = self.sprite_masks.get(&reference) && let Some(generation) = renderer.sprite_mask_sample_generation(&reference) {
                SpriteMaskSamplingFeedback::Resolved { sampling: sample.sampling.clone(), generation }
            } else if let Some(reason) = self.sprite_masks.missing(&reference) {
                SpriteMaskSamplingFeedback::Missing(reason.into())
            } else { SpriteMaskSamplingFeedback::Unresolved };
            (reference, status, preview)
        }).collect();
    }

    fn refresh_assets_if_changed(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer) {
        if self.project_root != state.project_root {
            self.sprite_assets_epoch += 1;
            if !self.project_root.as_os_str().is_empty() {
                if state.tools.frame_dbg.session.is_some() { state.close_frame_debugger(Some("Project assets changed")); }
                renderer.reset_sprite_assets();
            }
            self.project_root.clone_from(&state.project_root);
            self.textures.clear();
            state.sorting_scene.samples.clear();
            self.particle_3d_warnings.clear();
            state.sprite_normal_runtime.clear();
            state.canvas_controls.mask_fallbacks.clear();
            state.particle_inspector.frame_assets.clear();
            self.assets = None;
            self.tiles = TileAssets::default();
            self.preview_cache = None;
            self.source_previews.clear();
            self.normal_preview.clear();
            self.refresh_check = None;
            state.missing_sprite_references.clear();
        }
        let revision_changed = self.asset_index_revision != state.asset_index_revision;
        let now = Instant::now();
        if !revision_changed && self.refresh_check.is_some_and(|prior| now - prior < Duration::from_millis(250)) { return; }
        self.refresh_check = Some(now);
        crate::sprite_importer::poll_disk(state);
        let atlas_inputs_changed = crate::sprite_atlas_ui::inputs_changed(state);
        let catalog_stamp = modified(&SpriteAtlasCatalog::index_path(&state.project_root));
        let source_changed = self.textures.values().flat_map(HashMap::values).any(|entry| entry.stamp != sprite_stamp(&entry.path));
        let sprite_assets_changed = self.assets.as_ref().and_then(|assets| assets.as_ref().ok())
            .is_some_and(|assets| assets.atlas_pages_changed() || assets.flipbook_sources_changed() || assets.normal_files_changed());
        if revision_changed || catalog_stamp != self.catalog_stamp || source_changed || sprite_assets_changed || atlas_inputs_changed || self.tiles.files_changed() {
            self.sprite_assets_epoch += 1;
            if state.tools.frame_dbg.session.as_ref().is_some_and(|session| !session.retains_sprite_bindings()) {
                state.close_frame_debugger(Some("Render assets reloaded"));
            }
            self.asset_index_revision = state.asset_index_revision;
            self.catalog_stamp = catalog_stamp;
            self.textures.clear();
            state.sorting_scene.samples.clear();
            state.sprite_normal_runtime.clear();
            state.canvas_controls.mask_fallbacks.clear();
            state.particle_inspector.frame_assets.clear();
            self.tiles.invalidate();
            match &mut self.assets {
                Some(Ok(assets)) => if let Err(error) = assets.refresh() { self.assets = Some(Err(error)); },
                Some(Err(_)) | None => self.assets = None,
            }
        }
    }

    pub(crate) fn sync_swap_inspector(&mut self, app: &mut App, state: &mut EditorState, renderer: &mut SceneRenderer) {
        use crate::inspector_canvas_sprite_swap as swap;
        swap::sync_preview(state, app);
        let kinds = [swap::Control::Button, swap::Control::Toggle];
        let Some(owner) = state.inspected_entity() else { return; };
        if !kinds.iter().any(|kind| kind.read(&app.world, owner).is_some_and(|(mode, _, _)| mode == me_scene::SelectableTransition::SpriteSwap)) { return; }
        self.refresh_assets_if_changed(state, renderer);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(&mut app.world, renderer, &mut self.assets, &state.project_root, Some(self.sprite_assets_epoch));
        for kind in kinds {
            state.canvas_swap.authored[kind as usize] = swap::authored_reference(state, app, kind).map(|reference| {
                self.sync_sprite(state, renderer, reference.clone(), false);
                let sample = self.resolved_sprite(&reference);
                (reference, sample)
            });
        }
    }

    pub(crate) fn prepare_swap_thumbnails(&mut self, app: &App, state: &EditorState, paint: &PaintOutput) {
        use crate::inspector_canvas_sprite_swap as swap;
        for kind in [swap::Control::Button, swap::Control::Toggle] {
            let view_id = kind.view_id();
            let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == view_id) else { continue; };
            let Some((sprite, color)) = swap::thumbnail(state, app, kind) else { continue; };
            let rect = [0.0, 0.0, slot.rect.width, slot.rect.height];
            let texture = sprite.texture;
            let source = texture.source_rect();
            let quad = OrderedQuad::sprite(rect, texture.uv_rect(), color, texture.texture, texture.filter, None);
            self.views.entry(view_id).or_default().push(texture.isolate_sampling(quad, source, source));
        }
    }

    fn prepare_asset_previews(&mut self, app: &App, state: &mut EditorState, paint: &PaintOutput, renderer: &mut SceneRenderer) {
        for slot in &paint.viewports {
            let id = slot.view_id;
            let size = [slot.rect.width.round(), slot.rect.height.round()];
            let is_editor = id == crate::sprite_importer::EDITOR_VIEW_ID;
            let sprite_preview = if id == tile_preview::VIEW_ID { tile_preview::sprite(state) }
            else if id == crate::inspector_2d::sprite_browser::IMAGE_VIEW {
                state.inspected_entity().and_then(|e| app.world.get::<me_scene::UiImage>(e))
                    .map(|image| (SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }, image.color))
            } else if crate::inspector_2d::sprite_browser::slot(id) {
                crate::inspector_2d::sprite_browser::reference(state, id).map(|reference| (reference, [1.0; 4]))
            } else {
                crate::timeline_2d_panel::thumbnail(state, id).map(|(path, slice_id)| (SpriteReference { guid: None, path: state.rel_path(path), slice_id }, [1.0; 4]))
            };
            if let Some((reference, tint)) = sprite_preview {
                if self.views.get(&id).is_some_and(|quads| !quads.is_empty()) { continue; }
                let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
                let Ok(sprite) = assets.as_mut().map_err(|_| ()).and_then(|assets| assets.resolve(renderer, &reference).map_err(|_| ())) else { continue };
                let (uv, source_size) = (sprite.texture.uv_rect(), sprite.texture.size());
                let scale = (size[0] / source_size[0] as f32).min(size[1] / source_size[1] as f32);
                let [w, h] = source_size.map(|axis| axis as f32 * scale);
                let quads = self.views.entry(id).or_default();
                checkerboard(quads, size);
                quads.push(OrderedQuad::sprite([(size[0] - w) * 0.5, (size[1] - h) * 0.5, w, h], uv, tint, sprite.texture.texture, QuadFilter::Nearest, None));
            } else if id == crate::sprite_atlas_ui::ATLAS_VIEW_ID {
                let Some((path, page_index)) = crate::sprite_atlas_ui::preview_atlas_page(state) else { continue };
                let page = asset_meta(&path).ok_or_else(|| format!("Missing atlas sidecar for {}", state.rel_path(&path))).and_then(|meta| {
                    let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
                    let assets = assets.as_mut().map_err(|error| error.clone())?;
                    let linear = assets.preview_publication(meta.guid).is_some_and(|(manifest, stale_reason)| {
                        crate::sprite_atlas_ui::set_preview_publication(state, manifest, stale_reason);
                        manifest.pages.get(page_index as usize).is_some_and(|page| !page.srgb)
                    });
                    let page = assets.preview_page(renderer, meta.guid, page_index)?;
                    if !linear { return Ok(page); }
                    let source = crate::sprite_importer::normal_map::linear_atlas_page(state, meta.guid, page_index).ok_or("Missing linear atlas page path")?;
                    self.normal_preview.atlas_page(renderer, &source).ok_or_else(|| "Could not display linear atlas page".into())
                });
                crate::sprite_atlas_ui::set_page_preview_error(state, &path, page_index, page.as_ref().err().cloned());
                let quads = self.views.entry(id).or_default();
                checkerboard(quads, size);
                let Ok(page) = page else { continue };
                let Some(transform) = state.sprite_atlas.as_ref().and_then(|draft| draft.preview_transform(local_rect(slot.rect))) else { continue };
                quads.push(OrderedQuad::sprite(transform.image(page.size), [0.0, 0.0, 1.0, 1.0], [1.0; 4], page.texture, QuadFilter::Nearest, None));
            } else if is_editor || id == crate::sprite_importer::VIEW_ID {
                let path = if is_editor { state.sprite_import.as_ref().map(|draft| draft.path()) } else { state.selected_asset.as_deref() };
                if let Some(path) = path { self.prepare_sprite_preview(state, renderer, id, path, local_rect(slot.rect), is_editor); }
            }
        }
    }

    fn prepare_sprite_preview(&mut self, state: &EditorState, renderer: &mut SceneRenderer, id: u32, path: &Path, view: me_ui::UiRect, is_editor: bool) {
        let native = !is_editor && state.native_sprite_preview.enabled;
        let background = state.native_sprite_preview.ready(state, path);
        if native && background.is_none() { return; }
        let live = if native { Arc::clone(&background.unwrap().live) }
            else { crate::sprite_importer::live::disk_read(state, path) };
        let draft = state.sprite_import.as_ref().filter(|draft| draft.path() == path);
        let dirty = draft.is_some_and(|draft| draft.dirty());
        let publication = native.then(|| background.unwrap().serial);
        if self.source_previews.get(&id).is_none_or(|preview| preview.retry(path, &live, state.asset_index_revision, dirty)
            || native && preview.publication != publication && (!dirty || preview.texture.is_none())) {
            let srgb = live.srgb();
            let settings = me_asset::SpriteImportSettings { srgb, ..Default::default() };
            let previous = self.source_previews.get(&id).and_then(|preview| preview.slot);
            let attempt = if native {
                background.unwrap().pixels.as_ref().map_err(Clone::clone)
                    .and_then(|cooked| renderer.upload_sprite_page(previous, cooked))
            } else if live.size.is_some() {
                cook_source(&state.project_root, &mut self.preview_cache, path, &settings)
                    .and_then(|cooked| renderer.upload_sprite_page(previous, &cooked))
            } else {
                Err("Image source is missing or unreadable".into())
            };
            let (texture, error) = match attempt {
                Ok(texture) => (Some(texture), None),
                Err(error) => (None, Some(error)),
            };
            self.source_previews.insert(id, SourcePreview {
                source: SourceRevision { path: path.to_owned(), pixels: live.stamps[0], srgb },
                reimport_revision: state.asset_index_revision, publication,
                slot: texture.map(|texture| texture.texture).or(previous), texture, error,
            });
        }
        let Some(preview) = self.source_previews.get(&id) else { return };
        if native {
            let ready = background.unwrap();
            if *ready.upload_error.borrow() != preview.error { ready.upload_error.replace(preview.error.clone()); }
        } else if let Some(error) = &preview.error {
            live.preview_error.get_or_init(|| error.clone());
        }
        let Some(image) = preview.texture else { return };
        let (pivot, filter) = draft.map_or_else(|| live.sampling(), |draft| (draft.settings.pivot, draft.settings.filter_mode));
        if is_editor && draft.is_none_or(|draft| draft.source_size != image.size) { return; }
        let filter = if is_editor && draft.is_some_and(|draft| draft.preview.is_one_to_one()) { QuadFilter::Nearest } else { sprite_filter(filter) };
        let rect = crate::sprite_importer::preview_image_rect(state, path, image.size, [view.width, view.height], is_editor);
        use crate::sprite_importer::normal_map::{self as normal, PreviewMode};
        let mode = normal_orbit::mode(state, path, is_editor);
        if mode != PreviewMode::Albedo {
            let size = [view.width.round(), view.height.round()];
            let settings = crate::sprite_importer::draft_settings(state, path);
            let binding = normal::preview_binding(state, path, &settings);
            if mode == PreviewMode::LitOrbit {
                self.normal_preview.orbit(renderer, &state.sprite_normal_preview, &binding, image, filter, size);
                return;
            }
            let normal_image = binding.path().filter(|_| binding.usable()).and_then(|path| self.normal_preview.texture(renderer, Some(path), true))
                .or_else(|| self.normal_preview.texture(renderer, None, true));
            let output = self.views.entry(id).or_default();
            checkerboard(output, size);
            if let Some(image) = normal_image {
                output.push(OrderedQuad::sprite(rect, [0.0, 0.0, 1.0, 1.0], [1.0; 4], image.texture, QuadFilter::Nearest, None));
            }
            return;
        }
        let output = self.views.entry(id).or_default();
        checkerboard(output, [view.width.round(), view.height.round()]);
        if !is_editor && state.sprite_normal_preview.alpha_only {
            output.push(OrderedQuad::sprite_alpha_preview(rect, image.texture, filter));
            return;
        }
        output.push(OrderedQuad::sprite(rect, [0.0, 0.0, 1.0, 1.0], [1.0; 4], image.texture, filter, None));
        if !is_editor {
            let [x, y, w, h] = rect;
            let pivot = [x + pivot[0] * w, y + (1.0 - pivot[1]) * h];
            for rect in [[pivot[0] - 7.0, pivot[1], 15.0, 1.0], [pivot[0], pivot[1] - 7.0, 1.0, 15.0]] {
                output.push(OrderedQuad::solid(rect, crate::theme_ext::pk::IC_CANVAS, 0.0, None));
            }
        }
    }

    fn sync_sprite(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, reference: SpriteReference, world: bool) {
        let entries = self.textures.entry((reference.guid, reference.slice_id)).or_default();
        if let Some(entry) = entries.get_mut(&reference.path) {
            if world && !entry.world_normal_bound && let Some(sprite) = entry.sprite && let Some(Ok(assets)) = &mut self.assets {
                bind_world_normal(state, renderer, assets, sprite.key);
                entry.world_normal_bound = true;
            }
            return;
        }
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&state.project_root));
        let path = assets.as_ref().ok().and_then(|assets| assets.source_path(&reference)).map(Path::to_path_buf)
            .unwrap_or_else(|| state.project_root.join(&reference.path));
        let missing_key = (reference.guid, reference.path.clone(), reference.slice_id);
        let mut sprite = None;
        #[cfg(any(test, feature = "qa-harness"))]
        let mut atlas = None;
        let mut diagnostic = None;
        match assets.as_mut().map_err(|error| error.clone()).and_then(|assets| {
            let loaded = assets.resolve_with_alpha(renderer, &reference)?;
            if world { bind_world_normal(state, renderer, assets, loaded.sprite.key); }
            state.sorting_scene.samples.publish(&reference, loaded.sprite.texture, loaded.alpha);
            Ok((loaded.sprite, loaded.sampling))
        }) {
            Ok((loaded, sampling)) => {
                match sampling {
                    #[cfg(any(test, feature = "qa-harness"))]
                    SpriteSampling::Atlas(sample) => atlas = Some(me_render::sprite_assets::SpriteAtlasBinding {
                        guid: sample.guid, generation: sample.content_key, page: sample.page,
                    }),
                    #[cfg(not(any(test, feature = "qa-harness")))]
                    SpriteSampling::Atlas(_) => {}
                    SpriteSampling::SourceFallback { atlas, reason, .. } => {
                        state.canvas_controls.mask_fallbacks.insert(reference.clone(), (atlas.guid, reason.clone()));
                        diagnostic = Some(SpriteAssetProblem::SourceFallback(reason));
                    }
                    SpriteSampling::Source { .. } => {}
                }
                state.missing_sprite_references.remove(&missing_key);
                renderer.bind_sprite_asset(loaded);
                sprite = Some(loaded);
            }
            Err(error) => {
                state.sorting_scene.samples.remove(&reference);
                if state.missing_sprite_references.insert(missing_key) {
                    let description = sprite_reference_label(reference.guid, &reference.path);
                    let message = format!("Could not load Sprite reference: {description} (slice {}): {error}", reference.slice_id);
                    tracing::warn!("{message}");
                    state.log("WARN", message);
                }
                diagnostic = Some(SpriteAssetProblem::Missing(error));
            },
        }
        let stamp = sprite_stamp(&path);
        entries.insert(reference.path, SpriteCacheEntry { path, stamp, sprite, #[cfg(any(test, feature = "qa-harness"))] atlas, diagnostic, world_normal_bound: world });
    }
}

fn bind_world_normal(state: &mut EditorState, renderer: &mut SceneRenderer, assets: &mut SpriteAssets, key: me_asset::SpriteKey) {
    assets.bind_world_normal(renderer, key);
    if let Some(status) = assets.normal_status(key) { state.sprite_normal_runtime.insert(key, status); }
}

fn local_rect(rect: me_ui::UiRect) -> me_ui::UiRect { me_ui::UiRect { x: 0.0, y: 0.0, ..rect } }

fn checkerboard(output: &mut Vec<OrderedQuad>, [width, height]: [f32; 2]) {
    for y in 0..(height as u32).div_ceil(12) {
        for x in 0..(width as u32).div_ceil(12) {
            let color = if (x + y) % 2 == 0 { [0.17, 0.18, 0.21, 1.0] } else { [0.22, 0.23, 0.26, 1.0] };
            output.push(OrderedQuad::solid([x as f32 * 12.0, y as f32 * 12.0, 12.0, 12.0], color, 0.0, None));
        }
    }
}

pub(crate) struct CanvasResources<'a> {
    pub gpu: &'a GpuDevice,
    pub renderer: &'a mut SceneRenderer,
    pub atlas: &'a mut GlyphAtlas,
    pub text: &'a mut TextEngine,
}

pub(crate) fn asset_meta(path: &Path) -> Option<AssetMeta> {
    me_asset::project_scan::sprite_meta(path)
}

pub(crate) fn resolve_sprite_source(state: &EditorState, guid: Option<AssetGuid>, relative: &str) -> Option<PathBuf> {
    let hint = (!relative.is_empty()).then(|| Path::new(relative));
    if hint.is_some_and(|hint| !hint.starts_with("assets") || hint.components().any(|part| !matches!(part, std::path::Component::Normal(_)))) { return None; }
    let allowed = |path: &Path| {
        path.canonicalize().ok().zip(state.assets_root.canonicalize().ok()).is_some_and(|(path, root)| path.is_file() && path.starts_with(root))
    };
    let path = hint.map(|path| state.project_root.join(path)).filter(|path| allowed(path));
    let meta = path.as_deref().and_then(asset_meta).filter(|meta| meta.importer == ImporterKind::Sprite);
    let Some(guid) = guid else { return meta.map(|_| path.unwrap()) };
    if meta.as_ref().is_some_and(|meta| meta.guid == guid) { return path; }
    // A missing hint used to re-open every image sidecar on each preview frame.
    // Only accept a unique indexed identity and still validate the chosen file.
    let index = state.sprite_picker_guid_indices.get(&guid).copied().flatten()?;
    let path = &state.asset_index.get(index)?.path;
    (allowed(path) && asset_meta(path).is_some_and(|meta| meta.guid == guid && meta.importer == ImporterKind::Sprite))
        .then(|| path.clone())
}

pub(crate) fn sprite_preview_source_slice(state: &EditorState, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> Option<PathBuf> {
    if state.missing_sprite_references.contains(&(guid, path.to_owned(), slice_id)) { return None; }
    let source = resolve_sprite_source(state, guid, path)?;
    if slice_id != 0 && !asset_meta(&source)?.sprite.slices.iter().any(|slice| slice.id == slice_id) { return None; }
    Some(source)
}

pub(crate) fn sprite_reference_label(guid: Option<AssetGuid>, path: &str) -> String {
    if path.is_empty() { guid.map_or_else(String::new, |guid| guid.to_string()) } else { path.to_owned() }
}

fn modified(path: &Path) -> Option<SystemTime> { std::fs::metadata(path).and_then(|m| m.modified()).ok() }

fn sprite_stamp(path: &Path) -> SpriteStamp {
    (modified(path), modified(&AssetMeta::sidecar_path(path)))
}

#[cfg(test)]
#[test]
fn sprite_live_preview_upload_key_uses_pixels_and_srgb_and_caches_errors() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    std::fs::create_dir_all(&artifacts).unwrap();
    let temp = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let path = temp.path().join("Source.png");
    image::RgbaImage::new(16, 16).save(&path).unwrap();
    let other = path.with_file_name("Other.png");
    let mut state = EditorState::default();
    let original = crate::sprite_importer::live::read(&state, &path);
    let mut preview = SourcePreview {
        source: SourceRevision { path: path.clone(), pixels: original.stamps[0], srgb: original.srgb() },
        reimport_revision: state.asset_index_revision, publication: None,
        texture: Some(AtlasPageTexture { texture: 1, size: [16, 16] }),
        slot: Some(1),
        error: None,
    };
    assert!(!preview.retry(&path, &original, state.asset_index_revision, false));
    assert!(preview.retry(&other, &original, state.asset_index_revision, false));

    let mut meta = AssetMeta::for_path("Source.png", ImporterKind::Sprite);
    meta.sprite.pivot = [0.2, 0.9];
    meta.sprite.pixels_per_unit = 17.0;
    let sidecar = AssetMeta::sidecar_path(&path);
    std::fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();
    state.asset_index_revision += 1;
    let settings = crate::sprite_importer::live::read(&state, &path);
    assert!(!preview.retry(&path, &settings, state.asset_index_revision, false));
    assert_eq!(settings.sampling().0, [0.2, 0.9]);

    meta.sprite.srgb = false;
    std::fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();
    state.asset_index_revision += 1;
    let linear = crate::sprite_importer::live::read(&state, &path);
    assert!(!preview.retry(&path, &linear, state.asset_index_revision, true));
    assert!(preview.retry(&path, &linear, state.asset_index_revision, false));

    preview.texture = None;
    preview.error = Some("upload failed".into());
    assert!(!preview.retry(&path, &original, preview.reimport_revision, false));
    assert!(preview.retry(&path, &original, state.asset_index_revision, false));
}

#[cfg(test)]
mod scene_text_raster_tests {
    use super::*;

    #[test]
    fn scene_glyph_raster_atlas_is_lazy_reused_released_and_suppresses_pressure() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else { return; };
        let runtime = CanvasRuntime::default();
        let frame = runtime.frame();
        let mut scene = SceneGlyphs::default();
        scene.bind(frame, &gpu, Some(false));
        assert!(scene.atlas.is_none());
        scene.bind(frame, &gpu, Some(true));
        let atlas = scene.atlas.as_ref().unwrap();
        let stamp = atlas.cache_stamp();
        assert_eq!([atlas.texture.width(), atlas.texture.height()], [2048, 2048]);
        scene.bind(frame, &gpu, Some(false));
        assert_eq!(scene.atlas.as_ref().unwrap().cache_stamp(), stamp);
        // No room for padding around an atlas-sized glyph.
        let atlas = scene.atlas.as_mut().unwrap();
        assert!(atlas.allocate_and_upload(&gpu, 2048, 2048, &[]).is_none());
        assert_eq!(atlas.allocation_failures(), 1);
        scene.fallback(frame);
        scene.bind(frame, &gpu, Some(true));
        assert!(scene.atlas.is_none());

        scene.bind(frame, &gpu, None);
        assert!(scene.publication.is_none());
        scene.bind(frame, &gpu, Some(true));
        assert_ne!(scene.atlas.as_ref().unwrap().cache_stamp(), stamp);
        scene.bind(frame, &gpu, None);
        assert!(scene.atlas.is_none());
    }
}
