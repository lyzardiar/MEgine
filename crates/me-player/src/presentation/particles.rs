use super::{Path, SceneRenderer, SpriteAssets};
#[cfg(any(test, feature = "qa-harness"))]
use super::{App, ExtractedScene};
use me_ecs::Entity;
use me_render::particle_2d_frame::preflight_particle_sprites;
#[cfg(any(test, feature = "qa-harness"))]
use me_render::particle_2d_frame::ParticleEmitterDrawStats2D;
use me_scene::SceneName;
use me_vfx::ParticleSystem2D;
#[cfg(any(test, feature = "qa-harness"))]
use std::fmt::Write;

pub(super) fn preflight(world: &mut me_ecs::World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path) -> Result<(), String> {
    let mut emitters: Vec<_> = world.query::<(Entity, &ParticleSystem2D)>().iter(world).collect();
    emitters.sort_unstable_by_key(|(entity, _)| (me_scene::scene_record_id(world, *entity).unwrap_or(entity.to_bits()), entity.to_bits()));
    preflight_particle_sprites(renderer, assets, project, emitters).map_err(|error| {
        if let Some(index) = error.frame_index {
            let name = world.get::<SceneName>(error.entity).map(|name| name.0.as_str()).unwrap_or_default();
            let record = me_scene::scene_record_id(world, error.entity);
            return format!("Particle Flipbook preflight failed for {name:?} (scene ID {record:?}, slot {index}): {error}");
        }
        error.to_string()
    })
}

#[cfg(any(test, feature = "qa-harness"))]
fn report_line(frame: u64, name: &str, emitter: &ParticleEmitterDrawStats2D, indices: Option<&[u8]>) -> String {
    fn decimal(value: Option<impl ToString>) -> String { value.map_or_else(|| "none".into(), |value| value.to_string()) }
    let [first, last] = emitter.alive_ordinals.map_or([None; 2], |bounds| bounds.map(Some));
    let stats = emitter.stats;
    let mut line = format!("Particle2D frame={frame} emitter={name} seed={} requested={} spawned={} expired={} dropped_capacity={} alive={} quads={} first_ordinal={} last_ordinal={}",
        decimal(emitter.seed), stats.requested, stats.spawned, stats.expired, stats.dropped_capacity, stats.alive, emitter.quads, decimal(first), decimal(last));
    if let Some(indices) = indices {
        line.push_str(" frame_indices=[");
        for (i, frame_index) in indices.iter().enumerate() {
            if i != 0 { line.push(','); }
            write!(line, "{frame_index}").unwrap();
        }
        let remaining = emitter.quads.saturating_sub(indices.len());
        if remaining != 0 { write!(line, ",+{remaining}").unwrap(); }
        line.push(']');
    }
    if emitter.trail_segments != 0 { write!(line, " trail_segments={}", emitter.trail_segments).unwrap(); }
    line
}

#[cfg(any(test, feature = "qa-harness"))]
pub fn report_particles(app: &App, frame: u64) {
    let draws = &app.world.resource::<ExtractedScene>().particle_draws_2d;
    for emitter in draws.stats() {
        let name = app.world.get::<SceneName>(emitter.entity).map_or_else(|| format!("{:?}", emitter.entity), |name| name.0.clone());
        println!("{}", report_line(frame, &name, emitter, draws.frame_indices(emitter.entity)));
        let enabled = app.world.get::<ParticleSystem2D>(emitter.entity).is_some_and(|value| value.collision.enabled);
        println!("{}", me_scene::particle_collision_evidence::summary(&app.world, frame, emitter.entity, &name, enabled, emitter.stats.collision));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particle_flipbook_report_keeps_the_legacy_line_and_caps_the_slot_suffix() {
        let mut emitter = ParticleEmitterDrawStats2D { entity: Entity::PLACEHOLDER, frame: 0, seed: Some(7),
            stats: Default::default(), alive_ordinals: None, quads: 0, trail_segments: 0 };
        let legacy = "Particle2D frame=0 emitter=Test seed=7 requested=0 spawned=0 expired=0 dropped_capacity=0 alive=0 quads=0 first_ordinal=none last_ordinal=none";
        assert_eq!(report_line(0, "Test", &emitter, None), legacy);
        assert_eq!(report_line(0, "Test", &emitter, Some(&[])), format!("{legacy} frame_indices=[]"));
        emitter.quads = 66;
        let indices = std::array::from_fn::<_, 64, _>(|i| (i % 4) as u8);
        let line = report_line(2, "Test", &emitter, Some(&indices));
        let suffix = line.split_once(" frame_indices=").unwrap().1;
        assert!(suffix.starts_with("[0,1,2,3,0,1,2,3,"));
        assert!(suffix.ends_with(",+2]"));
        assert_eq!(suffix.matches(',').count(), 64);
        emitter.trail_segments = 5;
        assert!(report_line(4, "Test", &emitter, Some(&indices)).ends_with(",+2] trail_segments=5"));
    }
}
