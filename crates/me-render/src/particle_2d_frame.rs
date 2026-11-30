//! Production particle extraction and per-view draw packets.

use crate::particle_2d_assets::{ParticleSpriteError, ParticleSpritePolicy, ParticleSpriteState, append_particle_quads, particle_sprite_reference, resolve_particle_sprite_reference};
use crate::sprite_assets::{SpriteAssets, SpriteReference};
use crate::{LightMode2D, SceneRenderer, World2dDraw, World2dDrawKind, World2dOrder, world_sort_key};
use me_ecs::{Entity, HierarchyOrder, Resource, Res, ResMut};
use me_gpu::{OrderedQuad, OrderedQuadDraw, OrderedQuadSource, QuadBlend};
use me_vfx::{ParticleBlendMode, ParticleLightMode2D, ParticleQuad2D, ParticleRuntime2D, ParticleStats2D};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// Statistics and the submitted sampling count for one emitter in a prepared frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleEmitterDrawStats2D {
    pub entity: Entity,
    pub frame: u64,
    pub seed: Option<u32>,
    pub stats: ParticleStats2D,
    pub alive_ordinals: Option<[u64; 2]>,
    pub quads: usize,
}

pub struct ExtractedParticleEmitter2D {
    pub order: World2dOrder,
    pub quads: Vec<ParticleQuad2D>,
    pub blend: ParticleBlendMode,
    pub light_mode: ParticleLightMode2D,
    pub sprite: SpriteReference,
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
        out.emitters.push(ExtractedParticleEmitter2D {
            order: World2dOrder::new(key, entity, World2dDrawKind::Particle),
            quads: simulation.quads(emitter.key),
            blend: emitter.config.blend_mode,
            light_mode: emitter.config.light_mode,
            sprite: particle_sprite_reference(emitter.config),
            stats: ParticleEmitterDrawStats2D { entity, frame: emitter.frame, seed: emitter.actual_seed,
                stats: emitter.stats, alive_ordinals: simulation.alive_ordinals(emitter.key), quads: 0 },
        });
    }
    out.emitters.sort_by_key(|emitter| emitter.order);
}

#[derive(Clone, Default)]
pub struct ParticleDrawFrame2D(Option<Arc<ParticleDrawData2D>>);

#[derive(Default)]
struct ParticleDrawData2D {
    quads: Vec<OrderedQuad>,
    groups: Vec<ParticleDrawGroup2D>,
    stats: Vec<ParticleEmitterDrawStats2D>,
}

struct ParticleDrawGroup2D {
    order: World2dOrder,
    range: Range<usize>,
    blend: QuadBlend,
    light_mode: ParticleLightMode2D,
}

impl ParticleDrawFrame2D {
    pub fn prepare(extracted: &ExtractedParticles2D, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>,
        project: &Path, policy: ParticleSpritePolicy, mut include: impl FnMut(Entity) -> bool,
    ) -> Result<Self, ParticleSpriteError> {
        if extracted.emitters.is_empty() { return Ok(Self::default()); }
        let mut data = ParticleDrawData2D::default();
        for emitter in &extracted.emitters {
            let mut stats = emitter.stats;
            if !include(stats.entity) { continue; }
            if !emitter.quads.is_empty() {
                let sprite = resolve_frame_sprite(renderer, assets, project, stats.entity, &emitter.sprite, policy)?;
                if let Some(batch) = append_particle_quads(&mut data.quads, &emitter.quads, emitter.blend, &sprite) {
                    stats.quads = batch.quad_range.len();
                    let source = OrderedQuadSource { entity_bits: stats.entity.to_bits(), sprite_guid: sprite.sprite_key().map(|key| key.guid),
                        sprite_slice_id: emitter.sprite.slice_id, sprite_sort_key: Some(emitter.order.key) };
                    for quad in &mut data.quads[batch.quad_range.clone()] { *quad = quad.with_debug_source(source); }
                    data.groups.push(ParticleDrawGroup2D { order: emitter.order, range: batch.quad_range, blend: batch.blend, light_mode: emitter.light_mode });
                }
            }
            data.stats.push(stats);
        }
        Ok(Self(Some(Arc::new(data))))
    }

    /// Adapt preview quads with the default unlit particle mode.
    pub fn from_preview(quads: Vec<OrderedQuad>, order: World2dOrder, blend: QuadBlend) -> Self {
        Self::from_preview_with_light_mode(quads, order, blend, ParticleLightMode2D::default())
    }

    /// Adapt the independent Edit Scene preview with its authored mode.
    pub fn from_preview_with_light_mode(quads: Vec<OrderedQuad>, order: World2dOrder, blend: QuadBlend, light_mode: ParticleLightMode2D) -> Self {
        if quads.is_empty() { return Self::default(); }
        let range = 0..quads.len();
        Self(Some(Arc::new(ParticleDrawData2D { quads, groups: vec![ParticleDrawGroup2D { order, range, blend, light_mode }], stats: Vec::new() })))
    }

    pub fn stats(&self) -> &[ParticleEmitterDrawStats2D] { self.0.as_ref().map_or(&[], |data| data.stats.as_slice()) }

    pub fn draws(&self) -> impl Iterator<Item = World2dDraw<'_>> {
        self.0.iter().flat_map(|data| data.groups.iter().map(|group| {
            let light_mode = match group.light_mode { ParticleLightMode2D::Lit => LightMode2D::Lit, ParticleLightMode2D::Unlit => LightMode2D::Unlit };
            World2dDraw::new(group.order, OrderedQuadDraw::stream(&data.quads[group.range.clone()], group.blend)).with_light_mode(light_mode)
        }))
    }
}

pub fn resolve_frame_sprite(renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path,
    entity: Entity, reference: &SpriteReference, policy: ParticleSpritePolicy,
) -> Result<ParticleSpriteState, ParticleSpriteError> {
    if reference.is_empty() { return Ok(ParticleSpriteState::Solid); }
    match assets.get_or_insert_with(|| SpriteAssets::open(project)) {
        Ok(assets) => resolve_particle_sprite_reference(assets, renderer, entity, reference, policy),
        Err(reason) => {
            let error = ParticleSpriteError { entity, reference: reference.clone(), reason: reason.clone() };
            match policy {
                ParticleSpritePolicy::Editor => Ok(ParticleSpriteState::Missing(error)),
                ParticleSpritePolicy::Player => Err(error),
            }
        }
    }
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
}
