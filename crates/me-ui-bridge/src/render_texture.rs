//! Shared pre-screen production and Canvas sampling for native and packaged players.

use crate::{CanvasFrame, CanvasRuntime, CanvasScreenPresentation, CanvasView, CanvasViewport};
use bevy_ecs::{prelude::*, system::SystemState};
use me_asset::{RenderTextureAssetIndex, RenderTextureAssetSource, RenderTextureRef};
use me_base::AssetGuid;
use me_ecs::{HierarchyOrder, SceneHierarchy, WorldTransform, transform::RuntimeDisplayTransforms};
use me_gpu::{GlyphAtlas, GpuDevice};
use me_render::{Camera3D, CameraFollow2D, CameraStackTarget2D, CameraTargetTexture, CanvasDraw, ExtractedCamera, ExtractedScene, RenderTextureFrameState, RenderTextureState,
    RenderTextureStatus, SceneRenderer, SpriteTexture};
use me_scene::UiImage;
use me_script::RenderTextureIdentifier;
use std::{collections::{BTreeMap, HashSet}, sync::Mutex};

pub const AUX_CANVAS_VIEW: u64 = u64::MAX;
pub const RT_PREVIEW_VIEW_ID: u32 = 10;

#[derive(Resource, Default)]
pub struct RenderTexturePreview(pub Option<AssetGuid>);

#[derive(Resource)]
struct ActiveWrite {
    guid: AssetGuid,
    visible_feedback: Mutex<HashSet<Entity>>,
}

pub(crate) enum CanvasSample { Sprite(SpriteTexture), Missing, Feedback }

pub(crate) fn sample_guid(world: &World, entity: Entity) -> Option<AssetGuid> {
    world.get_resource::<RenderTextureFrameState>()?.consumer(entity)?.guid
}

pub(crate) fn sample(world: &World, entity: Entity) -> Option<CanvasSample> {
    let frame = world.get_resource::<RenderTextureFrameState>()?;
    let state = frame.consumer(entity)?;
    let Some(guid) = state.guid else {
        return matches!(state.status, RenderTextureStatus::InvalidTarget(_)).then_some(CanvasSample::Missing);
    };
    if world.get_resource::<ActiveWrite>().is_some_and(|write| write.guid == guid) { return Some(CanvasSample::Feedback); }
    Some(frame.sample(guid).map_or(CanvasSample::Missing, CanvasSample::Sprite))
}

pub(crate) fn note_feedback(world: &World, entity: Entity) {
    if let Some(write) = world.get_resource::<ActiveWrite>() {
        write.visible_feedback.lock().unwrap_or_else(|e| e.into_inner()).insert(entity);
    }
}

pub(crate) fn auxiliary_presented(world: &World, entity: Entity) -> bool {
    world.get_resource::<RenderTextureFrameState>().and_then(|frame| frame.camera(entity))
        .is_some_and(|state| state.producer == Some(entity))
}

pub fn has_bindings(world: &mut World) -> bool {
    world.query::<&CameraTargetTexture>().iter(world).any(|target| target.target_guid.is_some_and(|guid| !guid.is_zero()) || !target.target_path.trim().is_empty())
        || world.query::<&UiImage>().iter(world).any(UiImage::has_render_texture)
}

pub fn validate_player(world: &mut World, index: &RenderTextureAssetIndex) -> Result<(), String> {
    let targets: Vec<_> = world.query::<&CameraTargetTexture>().iter(world).map(CameraTargetTexture::target).collect();
    for reference in targets.into_iter().chain(world.query::<&UiImage>().iter(world).filter(|image| image.has_render_texture()).map(UiImage::render_texture)) {
        index.resolve_ref(&reference).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[derive(Default)]
pub struct RenderTextureFrame {
    stamp: Option<(u64, bool)>,
    production_serial: u64,
    canvas: CanvasRuntime,
    warnings: HashSet<String>,
    overrides: BTreeMap<AssetGuid, [u32; 2]>,
}

impl RenderTextureFrame {
    pub fn invalidate(&mut self) { self.stamp = None; }

    #[inline(always)]
    pub fn prepare(&mut self, world: &mut World, scene: &ExtractedScene, renderer: &mut SceneRenderer, gpu: &GpuDevice, atlas: &mut GlyphAtlas,
        mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<SpriteTexture>, index: &RenderTextureAssetIndex, frame: u64, playing: bool,
        preview: Option<AssetGuid>, viewport: CanvasViewport) {
        self.prepare_dyn(world, scene, renderer, gpu, atlas, &mut resolve_sprite, index, frame, playing, preview, viewport);
    }

    #[inline(never)]
    fn prepare_dyn(&mut self, world: &mut World, scene: &ExtractedScene, renderer: &mut SceneRenderer, gpu: &GpuDevice, atlas: &mut GlyphAtlas,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<SpriteTexture>, index: &RenderTextureAssetIndex, frame: u64, playing: bool,
        preview: Option<AssetGuid>, viewport: CanvasViewport) {
        if self.stamp == Some((frame, playing)) { return; }
        self.stamp = Some((frame, playing));
        let mut warnings = HashSet::new();
        let resizes = world.remove_resource::<me_script::RenderTextureResizes>().unwrap_or_default();
        if playing {
            for (identifier, size) in resizes.0 {
                match resolve_script_target(world, index, &identifier) {
                    Ok(source) => { self.overrides.insert(source.guid, size); }
                    Err(error) => { warnings.insert(format!("MissingRenderTexture: {error}")); }
                }
            }
        } else { self.overrides.clear(); }
        let mut state = RenderTextureFrameState::new(frame);
        let mut sources = BTreeMap::new();
        let mut cameras = Vec::new();
        let mut consumers = Vec::new();
        let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
        let mut camera_query = world.query::<(Entity, &CameraTargetTexture, Option<&Camera3D>, Option<&WorldTransform>, Option<&CameraFollow2D>)>();
        let mut image_query = world.query::<(Entity, &UiImage)>();
        let hierarchy = hierarchy.get(world).expect("read-only hierarchy");
        let display = scene.uses_runtime_display.then(|| world.get_resource::<RuntimeDisplayTransforms>()).flatten();
        for (entity, target, camera, transform, follow) in camera_query.iter(world) {
            let resolved = resolve(index, &target.target(), &mut warnings);
            let guid = resolved.as_ref().ok().and_then(|source| source.map(|source| source.guid));
            if let Some(source) = resolved.as_ref().ok().copied().flatten()
                && let (Some(camera), Some(transform)) = (camera, transform)
                && camera.active && hierarchy.is_active(entity)
                && !world.get::<me_render::VirtualCamera2D>(entity).is_some_and(|camera| camera.enabled) {
                sources.insert(source.guid, source);
                let order = world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0);
                cameras.push((order, entity.to_bits(), entity, source.guid, *camera, *me_render::display_transform(display, entity, transform),
                    follow.and_then(|follow| follow.active_bounds(camera))));
            }
            state.set_camera(entity, reference_state(resolved, guid));
        }
        for (entity, image) in image_query.iter(world).filter(|(_, image)| image.has_render_texture()) {
            let resolved = resolve(index, &image.render_texture(), &mut warnings);
            let guid = resolved.as_ref().ok().and_then(|source| source.map(|source| source.guid));
            if let Some(source) = resolved.as_ref().ok().copied().flatten() { consumers.push((entity, source, image.color[3])); }
            state.set_consumer(entity, reference_state(resolved, guid));
        }
        me_base::sort::sort_unstable_by_key(&mut cameras, |entry| (entry.0, entry.1));
        let requested = |source: &RenderTextureAssetSource| self.overrides.get(&source.guid).copied().unwrap_or([source.descriptor.width, source.descriptor.height]);
        let limit = renderer.render_texture_limit();
        let producer_sources = cameras.iter().map(|entry| sources[&entry.3]);
        let eligible = renderer.plan_render_texture_residency(producer_sources.clone().map(|source| (source, requested(source))));
        let mut auxiliary = None;
        if let Some(&(_, _, entity, guid, camera, pose, follow)) = cameras.iter().find(|entry| eligible.contains(&entry.3)) {
            let size = requested(sources[&guid]).map(|side| side.min(limit));
            let aspect = size[0] as f32 / size[1] as f32;
            let camera = ExtractedCamera::from_component(&camera, &pose, aspect, follow);
            let scene = ExtractedScene { camera, active_camera: Some(entity), aspect, ..scene.clone() };
            let view = CanvasView::from_extracted(AUX_CANVAS_VIEW, CanvasViewport::from_target(size[0], size[1], 1.0), &scene, limit);
            self.canvas.frame.rebuild_paint_only(world, view);
            auxiliary = Some((entity, scene));
        }
        if !consumers.is_empty() {
            let mut screen = CanvasFrame::default();
            let target = CameraStackTarget2D { size: viewport.target_size, max_texture_side: limit, has_depth: true };
            let mut view = CanvasView::from_extracted(1, viewport, scene, limit);
            if let Some(presentation) = CanvasScreenPresentation::build(world, scene, target) {
                let plan = presentation.canvas_plan();
                view = plan.view(view.id, viewport);
                screen.screen = Some(plan);
            }
            screen.rebuild_paint_only(world, view);
            for &(entity, source, alpha) in &consumers {
                if alpha > 0.0 && (visible_image(&screen, entity) || auxiliary.is_some() && visible_image(self.canvas.frame(), entity)) {
                    sources.insert(source.guid, source);
                }
            }
        }
        if let Some(guid) = preview && let Ok(Some(source)) = index.resolve(Some(guid), "") { sources.insert(guid, source); }
        let allocation_order = cameras.iter().map(|entry| sources[&entry.3]).chain(sources.values().copied());
        let admitted = renderer.plan_render_texture_residency(allocation_order.clone().map(|source| (source, requested(source))));
        renderer.retain_render_textures(&admitted);
        renderer.prepare_render_texture_replacements(sources.values().map(|source| (*source, requested(source))));
        let mut sizes = me_script::RenderTextureSizes::default();
        let mut allocated = HashSet::new();
        for source in allocation_order.filter(|source| allocated.insert(source.guid)) {
            let guid = source.guid;
            let Some((mut asset, sample)) = admitted.contains(&guid).then(|| renderer.ensure_render_texture(source, requested(source))).flatten() else {
                warnings.insert(format!("RenderTextureVramBudgetExceeded: {}", source.descriptor.name));
                continue;
            };
            if asset.requested_size != asset.effective_size { warnings.insert(format!("RenderTextureClampedToDeviceLimit: {}", source.descriptor.name)); }
            asset.status = RenderTextureStatus::IdleCleared;
            state.set_asset(guid, asset);
            state.set_sample(guid, sample);
            sizes.identifiers.extend([guid.to_string(), source.path.clone(), source.descriptor.name.clone()].map(|key| (key, sample.texture_size)));
        }
        let winner = cameras.iter().find(|entry| state.asset(entry.3).is_some()).map(|entry| (entry.2, entry.3));
        for &(_, _, entity, guid, ..) in &cameras {
            let Some(mut camera) = state.asset(guid).cloned() else { continue; };
            if let Some((producer, target)) = winner {
                camera.auxiliary_limit_exceeded = entity != producer;
                if entity != producer {
                    let code = if target == guid { "DuplicateRenderTextureProducer" } else { "AuxiliaryCameraLimitExceeded" };
                    warnings.insert(format!("{code}: {entity:?} -> {guid}"));
                }
                if target == guid { camera.producer = Some(producer); }
            }
            if let Some(size) = camera.effective_size { sizes.entities.insert(entity, size); }
            state.set_camera(entity, camera);
        }
        for &(entity, source, _) in &consumers {
            if let Some(asset) = state.asset(source.guid) {
                if let Some(size) = asset.effective_size { sizes.entities.entry(entity).or_insert(size); }
                state.set_consumer(entity, asset.clone());
            }
        }
        for (&guid, source) in &sources {
            if winner.is_none_or(|(_, target)| target != guid) { renderer.publish_render_texture(guid, &source.descriptor.name, None); }
        }
        world.insert_resource(state);
        world.insert_resource(sizes);
        if let Some((entity, guid)) = winner && let Some((laid_out, mut auxiliary)) = auxiliary {
            let source = sources[&guid];
            let size = world.resource::<RenderTextureFrameState>().asset(guid).and_then(|asset| asset.effective_size).expect("allocated producer");
            if laid_out != entity {
                let &(_, _, _, _, camera, pose, follow) = cameras.iter().find(|entry| entry.2 == entity).expect("ranked producer");
                auxiliary.aspect = size[0] as f32 / size[1] as f32;
                auxiliary.active_camera = Some(entity);
                auxiliary.camera = ExtractedCamera::from_component(&camera, &pose, auxiliary.aspect, follow);
                let view = CanvasView::from_extracted(AUX_CANVAS_VIEW, CanvasViewport::from_target(size[0], size[1], 1.0), &auxiliary, limit);
                self.canvas.frame.rebuild_paint_only(world, view);
            }
            if !source.descriptor.has_depth && (auxiliary.has_3d_draws() || !auxiliary.lod_groups.is_empty() || auxiliary.camera.clear_flags == me_render::CameraClearFlags::Skybox) {
                warnings.insert(format!("RenderTextureDepthRequired: {}", source.descriptor.name));
                auxiliary.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
                auxiliary.draws.clear();
                auxiliary.lod_groups = Default::default();
                auxiliary.clear_particles_3d();
            }
            world.insert_resource(ActiveWrite { guid, visible_feedback: Mutex::default() });
            self.canvas.frame().prepare_font_atlas(gpu, atlas);
            let mut primitives = Vec::new();
            self.canvas.frame().with_layout_text(|text| {
                self.canvas.append_primitives(world, gpu, atlas, text, resolve_sprite, &mut primitives);
            });
            let feedback = world.remove_resource::<ActiveWrite>()
                .map(|write| write.visible_feedback.into_inner().unwrap_or_else(|e| e.into_inner()))
                .unwrap_or_default();
            renderer.publish_render_texture(guid, &source.descriptor.name, Some((&auxiliary, CanvasDraw { primitives: &primitives, glyph_atlas: Some(atlas) })));
            self.production_serial = self.production_serial.wrapping_add(1);
            let mut state = world.resource_mut::<RenderTextureFrameState>();
            if let Some(mut asset) = state.asset(guid).cloned() {
                asset.status = if feedback.is_empty() { RenderTextureStatus::LiveProduced } else { RenderTextureStatus::CycleTruncated };
                asset.producer = Some(entity);
                state.set_asset(guid, asset.clone());
                state.set_camera(entity, asset.clone());
                if let Some(frame) = auxiliary.frame_camera(size, limit) { state.set_camera_frame(entity, frame); }
                for (consumer, target, _) in consumers {
                    if target.guid == guid {
                        let mut sample = asset.clone();
                        if !feedback.contains(&consumer) { sample.status = RenderTextureStatus::LiveProduced; }
                        state.set_consumer(consumer, sample);
                    }
                }
            }
            for consumer in feedback { warnings.insert(format!("RenderTextureFeedbackLoop: {entity:?} -> {guid} -> {consumer:?}")); }
        }
        let mut emitted: Vec<_> = warnings.difference(&self.warnings).cloned().collect();
        emitted.sort_unstable();
        for warning in &emitted { tracing::warn!("{warning}"); }
        let mut state = world.resource_mut::<RenderTextureFrameState>();
        state.production_serial = self.production_serial;
        state.warnings_emitted = emitted;
        self.warnings = warnings;
    }
}

fn visible_image(frame: &CanvasFrame, entity: Entity) -> bool {
    frame.node(entity).is_some_and(|node| node.effective_group.effective_alpha > 0.0) && frame.clipped_screen_rect(entity).is_some()
}

fn resolve_script_target<'a>(world: &World, index: &'a RenderTextureAssetIndex, target: &RenderTextureIdentifier) -> Result<&'a RenderTextureAssetSource, me_asset::RenderTextureError> {
    let reference = match target {
        RenderTextureIdentifier::Name(name) => return index.resolve_identifier(name),
        RenderTextureIdentifier::Asset(reference) => reference.clone(),
        RenderTextureIdentifier::Entity(entity) => world.get::<CameraTargetTexture>(*entity).map(CameraTargetTexture::target)
            .or_else(|| world.get::<UiImage>(*entity).map(UiImage::render_texture)).unwrap_or_default(),
    };
    index.resolve_ref(&reference)?.ok_or_else(|| me_asset::RenderTextureError::MissingRenderTexture(format!("{target:?}")))
}

type Resolved<'a> = Result<Option<&'a RenderTextureAssetSource>, me_asset::RenderTextureError>;

fn resolve<'a>(index: &'a RenderTextureAssetIndex, reference: &RenderTextureRef, warnings: &mut HashSet<String>) -> Resolved<'a> {
    let resolved = index.resolve_ref(reference);
    if let Err(error) = &resolved { warnings.insert(format!("MissingRenderTexture: {error}")); }
    resolved
}

fn reference_state(resolved: Resolved<'_>, guid: Option<AssetGuid>) -> RenderTextureState {
    match resolved {
        Ok(Some(source)) => RenderTextureState { guid, requested_size: Some([source.descriptor.width, source.descriptor.height]),
            status: RenderTextureStatus::IdleCleared, ..Default::default() },
        Ok(None) => RenderTextureState::default(),
        Err(error) => RenderTextureState { status: RenderTextureStatus::InvalidTarget(error), ..Default::default() },
    }
}
