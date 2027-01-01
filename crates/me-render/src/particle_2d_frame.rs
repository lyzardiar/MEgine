//! Production particle extraction and per-view draw packets.

mod ribbons;
mod sprites;
pub use sprites::{preflight_particle_sprites, warm_particle_sprites};
pub(crate) use sprites::ParticleSpriteWarnings;

use self::ribbons::ParticleRibbons;
use self::sprites::{ParticleSprites, SpriteFrameResolver};
use crate::particle_2d_assets::{ParticleSpriteError, ParticleSpritePolicy, ParticleSpriteState, ordered_quad, particle_quad_blend};
use crate::sprite_assets::{SpriteAssets, SpriteReference};
use crate::{LightMode2D, SceneRenderer, World2dDraw, World2dDrawKind, World2dOrder, world_sort_key};
use me_ecs::{Entity, HierarchyOrder, Resource, Res, ResMut};
use me_gpu::{OrderedQuad, OrderedQuadDraw, OrderedQuadSource, QuadBlend};
use me_vfx::{EmitterTrails2D, ParticleBlendMode, ParticleLightMode2D, ParticleQuad2D, ParticleRuntime2D, ParticleSortMode, ParticleStats2D, ParticleSystem2D};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

const MAX_REPORTED_PARTICLE_FRAMES: usize = 64;

/// Statistics and the submitted sampling count for one emitter in a prepared frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleEmitterDrawStats2D {
    pub entity: Entity,
    pub frame: u64,
    pub seed: Option<u32>,
    pub stats: ParticleStats2D,
    pub alive_ordinals: Option<[u64; 2]>,
    pub quads: usize,
    /// Geometry submitted before viewport clipping, in pairs of triangles.
    pub trail_segments: usize,
}

pub struct ExtractedParticleEmitter2D {
    pub order: World2dOrder,
    pub quads: Vec<ParticleQuad2D>,
    pub blend: ParticleBlendMode,
    pub light_mode: ParticleLightMode2D,
    sort_mode: ParticleSortMode,
    ribbons: Option<Arc<ParticleRibbons>>,
    sprites: ParticleSprites,
    /// Simulation statistics. The submitted quad count is populated during frame preparation.
    pub stats: ParticleEmitterDrawStats2D,
}

#[derive(Resource, Default)]
pub struct ExtractedParticles2D {
    emitters: Vec<ExtractedParticleEmitter2D>,
}

impl ExtractedParticles2D {
    pub fn emitters(&self) -> &[ExtractedParticleEmitter2D] { &self.emitters }
}

pub(crate) fn extract_particles_2d(mut out: ResMut<ExtractedParticles2D>, runtime: Option<Res<ParticleRuntime2D>>) {
    out.emitters.clear();
    let Some(runtime) = runtime else { return };
    let simulation = runtime.simulation();
    for emitter in simulation.emitters() {
        let entity = Entity::from_bits(emitter.key);
        let hierarchy = (emitter.hierarchy_order != u32::MAX).then_some(HierarchyOrder(emitter.hierarchy_order));
        let key = world_sort_key(&emitter.config.sorting_layer, emitter.config.order_in_layer, emitter.world_z, entity, hierarchy.as_ref());
        let order = World2dOrder::new(key, entity, World2dDrawKind::Particle);
        out.emitters.push(ExtractedParticleEmitter2D {
            order,
            quads: simulation.quads(emitter.key),
            blend: emitter.config.blend_mode,
            light_mode: emitter.config.light_mode,
            sort_mode: emitter.config.sort_mode,
            ribbons: ParticleRibbons::extract(order, simulation.trails(emitter.key)),
            sprites: ParticleSprites::from(emitter.config),
            stats: ParticleEmitterDrawStats2D { entity, frame: emitter.frame, seed: emitter.actual_seed,
                stats: emitter.stats, alive_ordinals: simulation.alive_ordinals(emitter.key), quads: 0, trail_segments: 0 },
        });
    }
    me_base::sort::sort_by_key(&mut out.emitters, |emitter| emitter.order);
}

#[derive(Clone, Default)]
pub struct ParticleDrawFrame2D(Option<Arc<ParticleDrawData2D>>, Vec<GpuDraw>);

#[derive(Clone)]
struct GpuDraw { order: World2dOrder, packet: Arc<me_gpu::particle_compute::ParticleGpuDrawPacket> }

#[derive(Default)]
struct ParticleDrawData2D {
    quads: Vec<OrderedQuad>,
    ribbons: Vec<Arc<ParticleRibbons>>,
    groups: Vec<ParticleDrawGroup2D>,
    stats: Vec<ParticleEmitterDrawStats2D>,
    frame_indices: HashMap<Entity, Vec<u8>>,
}

struct ParticleDrawGroup2D {
    order: World2dOrder,
    geometry: ParticleDrawRange,
    blend: QuadBlend,
    light_mode: ParticleLightMode2D,
}

enum ParticleDrawRange {
    Quads(Range<usize>),
    Ribbons { emitter: usize, triangles: Range<usize> },
}

struct ParticleDrawInput<'a> {
    order: World2dOrder,
    blend: ParticleBlendMode,
    light_mode: ParticleLightMode2D,
    samples: &'a [ParticleQuad2D],
    sprites: &'a ParticleSprites,
    sort_mode: ParticleSortMode,
    ribbons: Option<&'a Arc<ParticleRibbons>>,
}

impl ParticleDrawData2D {
    fn append(&mut self, input: ParticleDrawInput<'_>, resolver: &mut SpriteFrameResolver<'_>) -> Result<usize, ParticleSpriteError> {
        let ParticleDrawInput { order, blend, light_mode, samples, sprites, sort_mode, ribbons } = input;
        let entity = Entity::from_bits(order.entity_bits());
        let blend = particle_quad_blend(blend);
        let start = self.quads.len();
        let mut quad_start = start;
        let ribbon_emitter = self.ribbons.len();
        let mut ribbons = ribbons.map_or(&[][..], |geometry| {
            self.ribbons.push(Arc::clone(geometry));
            &geometry.particles[..]
        });
        let groups = &mut self.groups;
        let quads = &mut self.quads;
        let quad_group = |range| ParticleDrawGroup2D { order, geometry: ParticleDrawRange::Quads(range), blend, light_mode };
        let ribbon_group = |runs: &[(u64, Range<usize>)]| ParticleDrawGroup2D { order,
            geometry: ParticleDrawRange::Ribbons { emitter: ribbon_emitter, triangles: runs[0].1.start..runs[runs.len() - 1].1.end },
            blend, light_mode: ParticleLightMode2D::Unlit };
        let mut submit_quad = |quad: OrderedQuad, sample: &ParticleQuad2D, guid, slice_id| {
            // Merge by ordinal after sprite/size rejection. Histories of omitted bodies keep their paint slot.
            let count = ribbons.iter().take_while(|(ordinal, _)| match sort_mode {
                ParticleSortMode::OldestFirst => *ordinal <= sample.ordinal,
                ParticleSortMode::YoungestFirst => *ordinal >= sample.ordinal,
            }).count();
            if count > 0 {
                if quad_start < quads.len() { groups.push(quad_group(quad_start..quads.len())); }
                let (before, rest) = ribbons.split_at(count);
                groups.push(ribbon_group(before));
                ribbons = rest;
                quad_start = quads.len();
            }
            let source = OrderedQuadSource { entity_bits: order.entity_bits(), sprite_guid: guid, sprite_slice_id: slice_id, sprite_sort_key: Some(order.key) };
            quads.push(quad.with_particle_2d_debug_source(source, sample.ordinal, sample.frame_index));
        };
        match sprites {
            ParticleSprites::Single { reference, empty_table } => {
                if *empty_table { resolver.warn_empty_table(entity); }
                if !samples.is_empty() {
                    let sprite = resolver.resolve(entity, reference, None)?;
                    let guid = sprite.sprite_key().map(|key| key.guid);
                    for sample in samples {
                        if let Some(quad) = ordered_quad(sample, &sprite) { submit_quad(quad, sample, guid, reference.slice_id); }
                    }
                }
            }
            ParticleSprites::Flipbook(frames) => {
                let indices = self.frame_indices.entry(entity).or_default();
                if !samples.is_empty() {
                    let mut resolved = vec![None; frames.len()];
                    for sample in samples {
                        let Some(index) = sample.frame_index else { continue };
                        let Some(slot) = resolved.get_mut(usize::from(index)) else { continue };
                        if slot.is_none() { *slot = Some(resolver.resolve(entity, &frames[usize::from(index)], Some(index))?); }
                        let sprite = slot.as_ref().unwrap();
                        if let Some(quad) = ordered_quad(sample, sprite) {
                            let (guid, slice_id) = match sprite {
                                ParticleSpriteState::Solid => (None, 0),
                                ParticleSpriteState::Sampled { key, .. } => (Some(key.guid), key.slice_id),
                                ParticleSpriteState::Missing(err) => (err.reference.guid, err.reference.slice_id),
                            };
                            submit_quad(quad, sample, guid, slice_id);
                            if indices.len() < MAX_REPORTED_PARTICLE_FRAMES { indices.push(index); }
                        }
                    }
                }
            }
        }
        let end = quads.len();
        if quad_start < end { groups.push(quad_group(quad_start..end)); }
        if !ribbons.is_empty() { groups.push(ribbon_group(ribbons)); }
        Ok(end - start)
    }
}

impl ParticleDrawFrame2D {
    pub fn prepare(extracted: &ExtractedParticles2D, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>,
        project: &Path, policy: ParticleSpritePolicy, mut include: impl FnMut(Entity) -> bool,
    ) -> Result<Self, ParticleSpriteError> {
        if extracted.emitters.is_empty() { return Ok(Self::default()); }
        let mut data = ParticleDrawData2D::default();
        let mut resolver = SpriteFrameResolver::new(renderer, assets, project, policy);
        for emitter in &extracted.emitters {
            let mut stats = emitter.stats;
            if !include(stats.entity) { continue; }
            stats.quads = data.append(ParticleDrawInput { order: emitter.order, blend: emitter.blend, light_mode: emitter.light_mode,
                samples: &emitter.quads, sprites: &emitter.sprites, sort_mode: emitter.sort_mode, ribbons: emitter.ribbons.as_ref() }, &mut resolver)?;
            stats.trail_segments = emitter.ribbons.as_ref().map_or(0, |ribbons| ribbons.triangles.len() / 2);
            data.stats.push(stats);
        }
        Ok(Self(Some(Arc::new(data)), Vec::new()))
    }

    /// Draw an independent paused or playing Scene preview with the same slot resolution as Game.
    pub fn prepare_preview(order: World2dOrder, system: &ParticleSystem2D, samples: &[ParticleQuad2D],
        renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    ) -> Result<Self, ParticleSpriteError> {
        Self::prepare_preview_emitters([(order, system, samples)], renderer, assets, project)
    }

    pub fn prepare_preview_emitters<'a>(emitters: impl IntoIterator<Item = (World2dOrder, &'a ParticleSystem2D, &'a [ParticleQuad2D])>,
        renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    ) -> Result<Self, ParticleSpriteError> {
        Self::prepare_preview_emitters_with_trails(emitters.into_iter().map(|(order, system, samples)| (order, system, samples, None)), renderer, assets, project)
    }

    /// Prepare quads and read-only histories from the same completed simulation step.
    /// Inputs for each emitter use the painter order of `system.sort_mode`.
    pub fn prepare_preview_emitters_with_trails<'a>(
        emitters: impl IntoIterator<Item = (World2dOrder, &'a ParticleSystem2D, &'a [ParticleQuad2D], Option<EmitterTrails2D<'a>>)>,
        renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    ) -> Result<Self, ParticleSpriteError> {
        let mut emitters = emitters.into_iter().peekable();
        if emitters.peek().is_none() { return Ok(Self::default()); }
        let mut data = ParticleDrawData2D::default();
        let mut resolver = SpriteFrameResolver::new(renderer, assets, project, ParticleSpritePolicy::Editor);
        for (order, system, samples, histories) in emitters {
            let ribbons = ParticleRibbons::extract(order, histories);
            data.append(ParticleDrawInput { order, blend: system.blend_mode, light_mode: system.light_mode,
                samples, sprites: &ParticleSprites::from(system), sort_mode: system.sort_mode, ribbons: ribbons.as_ref() }, &mut resolver)?;
        }
        Ok(Self(Some(Arc::new(data)), Vec::new()))
    }

    /// Adapt preview quads with the default unlit particle mode.
    pub fn from_preview(quads: Vec<OrderedQuad>, order: World2dOrder, blend: QuadBlend) -> Self {
        Self::from_preview_with_light_mode(quads, order, blend, ParticleLightMode2D::default())
    }

    /// Adapt the independent Edit Scene preview with its authored mode.
    pub fn from_preview_with_light_mode(quads: Vec<OrderedQuad>, order: World2dOrder, blend: QuadBlend, light_mode: ParticleLightMode2D) -> Self {
        if quads.is_empty() { return Self::default(); }
        let range = 0..quads.len();
        Self(Some(Arc::new(ParticleDrawData2D { quads, groups: vec![ParticleDrawGroup2D { order, geometry: ParticleDrawRange::Quads(range), blend, light_mode }], ..Default::default() })), Vec::new())
    }

    pub fn stats(&self) -> &[ParticleEmitterDrawStats2D] { self.0.as_ref().map_or(&[], |data| data.stats.as_slice()) }

    /// Total ribbon segments prepared for the view, including independent preview emitters.
    pub fn trail_segments(&self) -> usize { self.0.as_ref().map_or(0, |data| data.ribbons.iter().map(|ribbons| ribbons.triangles.len() / 2).sum()) }

    /// The first 64 submitted slots, in paint order. Inactive and empty tables have no slot list.
    pub fn frame_indices(&self, entity: Entity) -> Option<&[u8]> {
        self.0.as_ref()?.frame_indices.get(&entity).map(Vec::as_slice)
    }

    pub fn draws(&self) -> impl Iterator<Item = World2dDraw<'_>> {
        self.0.iter().flat_map(|data| data.groups.iter().map(|group| {
            let light_mode = match group.light_mode { ParticleLightMode2D::Lit => LightMode2D::Lit, ParticleLightMode2D::Unlit => LightMode2D::Unlit };
            let draw = match &group.geometry {
                ParticleDrawRange::Quads(range) => OrderedQuadDraw::stream(&data.quads[range.clone()], group.blend),
                ParticleDrawRange::Ribbons { emitter, triangles } => OrderedQuadDraw::triangles(&data.ribbons[*emitter].triangles[triangles.clone()], group.blend),
            };
            World2dDraw::new(group.order, draw).with_light_mode(light_mode)
        }))
    }

    /// Replace the emitter's visual output for this frame. Keep CPU geometry for
    /// Frame Debugger, camera stacks and any other unsupported presentation.
    pub fn attach_gpu_draw(&mut self, order: World2dOrder, packet: Arc<me_gpu::particle_compute::ParticleGpuDrawPacket>) -> bool {
        if !self.stats().iter().any(|stats| stats.entity.to_bits() == order.entity_bits()) { return false; }
        let entity_bits = order.entity_bits();
        if let Some(existing) = self.1.iter_mut().find(|draw| draw.order.entity_bits() == entity_bits) {
            existing.order = order;
            existing.packet = packet;
        } else {
            self.1.push(GpuDraw { order, packet });
        }
        self.1.sort_by_key(|draw| draw.order);
        true
    }

    /// Attach multiple concurrent GPU particle draws, replacing any existing entry per emitter.
    /// Entries are kept sorted by `World2dOrder`. Returns the number of matching emitters attached.
    pub fn attach_gpu_draws(&mut self, draws: impl IntoIterator<Item = (World2dOrder, Arc<me_gpu::particle_compute::ParticleGpuDrawPacket>)>) -> usize {
        let mut attached = 0;
        for (order, packet) in draws {
            if !self.stats().iter().any(|stats| stats.entity.to_bits() == order.entity_bits()) { continue; }
            let entity_bits = order.entity_bits();
            if let Some(existing) = self.1.iter_mut().find(|draw| draw.order.entity_bits() == entity_bits) {
                existing.order = order;
                existing.packet = packet;
            } else {
                self.1.push(GpuDraw { order, packet });
            }
            attached += 1;
        }
        if attached > 0 { self.1.sort_by_key(|draw| draw.order); }
        attached
    }

    pub fn gpu_draw_count(&self) -> usize { self.1.len() }

    pub fn clear_gpu_draws(&mut self) { self.1.clear(); }

    pub(crate) fn draws_for_view(&self, allow_gpu: bool) -> impl Iterator<Item = World2dDraw<'_>> {
        let gpu = if allow_gpu { self.1.as_slice() } else { &[] };
        let mut cpu_iter = self.draws()
            .filter(move |draw| !gpu.iter().any(|entry| entry.order.entity_bits() == draw.order.entity_bits()))
            .peekable();
        let mut gpu_iter = gpu.iter()
            .map(|entry| World2dDraw::new(entry.order, OrderedQuadDraw::Particle(entry.packet.draw())).with_light_mode(LightMode2D::Unlit))
            .peekable();
        std::iter::from_fn(move || {
            match (cpu_iter.peek(), gpu_iter.peek()) {
                (Some(cpu), Some(gpu_draw)) if cpu.order <= gpu_draw.order => cpu_iter.next(),
                (_, Some(_)) => gpu_iter.next(),
                (Some(_), None) => cpu_iter.next(),
                (None, None) => None,
            }
        })
    }

    pub(crate) fn has_gpu_draw(&self) -> bool { !self.1.is_empty() }
}

impl SceneRenderer {
    /// Reuse the exact texture table consumed by the ordered 2D stream.
    pub fn particle_gpu_textures(&mut self) -> &me_gpu::BindlessTextureTable {
        self.frame_2d.textures.get_or_insert_with(|| me_gpu::BindlessTextureTable::new(&self.gpu, 128))
    }
}

pub fn resolve_frame_sprite(renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    entity: Entity, reference: &SpriteReference, policy: ParticleSpritePolicy,
) -> Result<ParticleSpriteState, ParticleSpriteError> {
    SpriteFrameResolver::new(renderer, assets, project, policy).resolve(entity, reference, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::App;
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_vfx::{ParticleBurst, ParticlePlugin2D, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D, initialize_particle_simulation_2d, reset_particle_simulation_2d};

    #[test]
    fn particle_world_sort_key_and_ordinals_follow_the_production_snapshot() {
        let mut app = App::new();
        app.add_plugin(crate::RenderPlugin).add_plugin(ParticlePlugin2D);
        let mut spawn = |layer: &str, order, z, preorder, sort_mode| {
            app.world.spawn((
                ParticleSystem2D { sorting_layer: layer.into(), order_in_layer: order, sort_mode, rate_per_second: 0.0,
                    bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], simulation_space: ParticleSimulationSpace::World,
                    start_speed: [0.0; 2], ..Default::default() },
                LocalTransform::from_translation(Vec3::new(0.0, 0.0, z)), WorldTransform::IDENTITY, HierarchyOrder(preorder),
            )).id()
        };
        let oldest = ParticleSortMode::OldestFirst;
        let youngest = ParticleSortMode::YoungestFirst;
        let parent_order_wins = spawn("Default", 70_000, 0.00004, 11, oldest);
        let child = spawn("Default", 70_000, 0.0, 12, youngest);
        let higher_z = spawn("Default", 70_000, 0.00006, 1, oldest);
        let low_order = spawn("Default", -70_000, 9.0, 99, oldest);
        let first_layer = spawn("Background", i32::MAX, 9.0, 99, oldest);
        let last_layer = spawn("Foreground", i32::MIN, -9.0, 0, oldest);

        app.tick_edit_only();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        app.tick_edit_only();
        let emitters = app.world.resource::<ExtractedParticles2D>().emitters();
        assert_eq!(emitters.len(), 6);
        assert!(emitters.iter().all(|emitter| emitter.stats.frame == 0 && emitter.quads.is_empty()));
        app.tick_fixed_once();
        let emitters = app.world.resource::<ExtractedParticles2D>().emitters();
        assert_eq!(emitters.iter().map(|emitter| emitter.stats.entity).collect::<Vec<_>>(), [first_layer, low_order, parent_order_wins, child, higher_z, last_layer]);
        assert_eq!(emitters.iter().map(|emitter| emitter.order.key).collect::<Vec<_>>(), [
            (-100, i32::MAX, 90_000, 99), (0, -70_000, 90_000, 99), (0, 70_000, 0, 11),
            (0, 70_000, 0, 12), (0, 70_000, 1, 1), (200, i32::MIN, -90_000, 0),
        ]);
        assert_eq!(emitters[2].quads.iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(emitters[3].quads.iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(emitters[3].stats.alive_ordinals, Some([0, 1]));
        app.tick_edit_only();
        assert_eq!(app.world.resource::<ExtractedParticles2D>().emitters()[3].stats.frame, 1);

        *app.world.get_mut::<LocalTransform>(parent_order_wins).unwrap() = LocalTransform::from_translation(Vec3::new(3.0, 0.0, 0.00015));
        app.tick_fixed_once();
        let emitters = app.world.resource::<ExtractedParticles2D>().emitters();
        assert_eq!(emitters[4].stats.entity, parent_order_wins);
        assert_eq!(emitters[4].order.key, (0, 70_000, 2, 11));
        assert!(emitters[4].quads.iter().all(|quad| quad.center == Vec3::new(0.0, 0.0, 0.00004)));
        reset_particle_simulation_2d(&mut app.world);
        app.tick_edit_only();
        assert!(app.world.resource::<ExtractedParticles2D>().emitters().is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn multi_emitter_gpu_draws_interleave_and_preserve_cpu_emitters_in_painter_order() {
        use me_gpu::{GpuDevice, GpuDeviceConfig, OrderedQuad};
        use me_gpu::particle_compute::{
            ParticleGpuBudget, ParticleGpuConfig, ParticleGpuOptions, ParticleGpuPlane,
            ParticleGpuRender, ParticleGpuSession, ParticleGpuShape, ParticleGpuStep,
        };
        use me_vfx::{ParticleFlipbook2D, ParticleSimulationBackend2D};

        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let mut renderer = SceneRenderer::new(Arc::clone(&gpu), me_gpu::wgpu::TextureFormat::Rgba8Unorm);

        let mut app = App::new();
        app.add_plugin(crate::RenderPlugin).add_plugin(ParticlePlugin2D);
        let spawn = |app: &mut App, order_in_layer, light_mode, flipbook_enabled| {
            app.world.spawn((
                ParticleSystem2D {
                    order_in_layer,
                    rate_per_second: 0.0,
                    bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
                    light_mode,
                    flipbook: ParticleFlipbook2D { enabled: flipbook_enabled, ..Default::default() },
                    simulation_backend: if light_mode == ParticleLightMode2D::Unlit && !flipbook_enabled {
                        ParticleSimulationBackend2D::Gpu
                    } else {
                        ParticleSimulationBackend2D::Cpu
                    },
                    ..Default::default()
                },
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            )).id()
        };
        let gpu_a = spawn(&mut app, 0, ParticleLightMode2D::Unlit, false);
        let cpu_lit = spawn(&mut app, 1, ParticleLightMode2D::Lit, false);
        let gpu_b = spawn(&mut app, 2, ParticleLightMode2D::Unlit, false);
        let cpu_flipbook = spawn(&mut app, 3, ParticleLightMode2D::Unlit, true);

        app.tick_edit_only();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        app.tick_fixed_once();

        let extracted = app.world.resource::<ExtractedParticles2D>();
        let mut frame = ParticleDrawFrame2D::prepare(extracted, &mut renderer, &mut None, Path::new("."), ParticleSpritePolicy::Editor, |_| true).unwrap();
        let order_of = |entity: Entity| extracted.emitters().iter().find(|e| e.stats.entity == entity).unwrap().order;

        let mut session = ParticleGpuSession::new(Arc::clone(&gpu), 1, ParticleGpuOptions::default());
        let mut encoder = gpu.device.create_command_encoder(&me_gpu::wgpu::CommandEncoderDescriptor { label: Some("test-multi-gpu-draws") });
        let cfg = ParticleGpuConfig {
            seed: 1,
            shape: ParticleGpuShape::Point,
            world_space: false,
            youngest_first: false,
            direction_degrees: [0.0; 2],
            start_speed: [0.0; 2],
            lifetime: [1.0; 2],
            acceleration: [0.0; 2],
            start_size: [1.0; 2],
            start_color: [1.0; 4],
            size_curve: &[],
            color_gradient: &[],
        };
        let Ok(em_a) = session.allocate(&mut encoder, 4, &cfg) else { return; };
        let Ok(em_b) = session.allocate(&mut encoder, 4, &cfg) else { return; };
        session.encode_step(&mut encoder, 1.0 / 60.0, ParticleGpuBudget::default(), &[
            ParticleGpuStep { emitter: em_a, plane: ParticleGpuPlane::default(), request_count: 1, request_base_ordinal: 0, cpu_demand_before: 0 },
            ParticleGpuStep { emitter: em_b, plane: ParticleGpuPlane::default(), request_count: 1, request_base_ordinal: 0, cpu_demand_before: 1 },
        ]).unwrap();
        let template = OrderedQuad::solid([0.0, 0.0, 1.0, 1.0], [1.0; 4], 0.0, None);
        session.encode_instances(&mut encoder, renderer.particle_gpu_textures(), &[
            ParticleGpuRender { emitter: em_a, plane: ParticleGpuPlane::default(), material: &template },
            ParticleGpuRender { emitter: em_b, plane: ParticleGpuPlane::default(), material: &template },
        ]).unwrap();
        let pkt_a = Arc::new(session.indirect(em_a, QuadBlend::Alpha, None).unwrap().retain_for_frame());
        let pkt_b = Arc::new(session.indirect(em_b, QuadBlend::Alpha, None).unwrap().retain_for_frame());
        me_gpu::submit_render_commands(&gpu.queue, Some(encoder.finish()));

        // Attach out of order to verify deterministic World2dOrder sorting.
        assert_eq!(frame.attach_gpu_draws([(order_of(gpu_b), Arc::clone(&pkt_b)), (order_of(gpu_a), Arc::clone(&pkt_a))]), 2);
        assert_eq!(frame.gpu_draw_count(), 2);
        assert!(frame.has_gpu_draw());
        // Replacing an existing emitter updates in place without duplicating.
        assert!(frame.attach_gpu_draw(order_of(gpu_a), Arc::clone(&pkt_a)));
        assert_eq!(frame.gpu_draw_count(), 2);

        let gpu_view: Vec<_> = frame.draws_for_view(true).map(|draw| (Entity::from_bits(draw.order.entity_bits()), matches!(draw.draw, OrderedQuadDraw::Particle(_)), draw.light_mode)).collect();
        assert_eq!(gpu_view, vec![
            (gpu_a, true, Some(LightMode2D::Unlit)),
            (cpu_lit, false, Some(LightMode2D::Lit)),
            (gpu_b, true, Some(LightMode2D::Unlit)),
            (cpu_flipbook, false, Some(LightMode2D::Unlit)),
        ]);

        let cpu_view: Vec<_> = frame.draws_for_view(false).map(|draw| (Entity::from_bits(draw.order.entity_bits()), matches!(draw.draw, OrderedQuadDraw::Particle(_)))).collect();
        assert_eq!(cpu_view, vec![
            (gpu_a, false),
            (cpu_lit, false),
            (gpu_b, false),
            (cpu_flipbook, false),
        ]);

        frame.clear_gpu_draws();
        assert_eq!(frame.gpu_draw_count(), 0);
        assert!(!frame.has_gpu_draw());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod trail_tests;
