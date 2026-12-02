//! Unrounded, stable-identity samples from the shared fixed-step particle runtime.

use me_ecs::{Entity, World};
use me_vfx::{ParticleCollisionHit2D, ParticleCollisionStats2D, ParticleCollisionTraceKind2D, ParticleRuntime2D};
use serde::Serialize;

#[derive(Serialize)]
pub struct Frame {
    frame: u64,
    emitters: Vec<Emitter>,
}

#[derive(Serialize)]
struct Emitter {
    id: u64,
    name: String,
    enabled: bool,
    seed: Option<u32>,
    requested: u64,
    spawned: u64,
    expired: u64,
    dropped_capacity: u64,
    alive: usize,
    collision: Collision,
    diagnostic: Option<String>,
    particles: Vec<Motion>,
    quads: Vec<Quad>,
    hits: Vec<Hit>,
}

#[derive(Serialize)]
struct Motion {
    ordinal: u64,
    age: u64,
    life: u64,
    center: [f32; 3],
    velocity: [f32; 3],
    radius: f32,
}

#[derive(Serialize)]
struct Quad {
    ordinal: u64,
    center: [f32; 3],
    edge_x: [f32; 3],
    edge_y: [f32; 3],
    color: [f32; 4],
    frame_index: Option<u8>,
}

#[derive(Serialize)]
struct Collision {
    step_queries: u32,
    total_queries: u64,
    step_hits: u32,
    total_hits: u64,
    step_killed: u32,
    total_killed: u64,
    step_skipped: u32,
    total_skipped: u64,
    step_clamped: u32,
    total_clamped: u64,
    last_hit: Option<Hit>,
}

#[derive(Serialize)]
struct Hit {
    ordinal: u64,
    entity: u64,
    name: String,
    point: [f32; 2],
    normal: [f32; 2],
}

fn label(world: &World, entity: Entity) -> String {
    world.get::<crate::SceneName>(entity).map_or_else(|| format!("{entity:?}"), |name| name.0.clone())
}

fn identity(world: &World, entity: Entity) -> u64 {
    crate::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits())
}

fn hit(world: &World, sample: ParticleCollisionHit2D) -> Hit {
    Hit { ordinal: sample.particle_ordinal, entity: identity(world, sample.hit_entity),
        name: label(world, sample.hit_entity), point: sample.hit_point, normal: sample.hit_normal }
}

fn collision(world: &World, c: ParticleCollisionStats2D) -> Collision {
    Collision { step_queries: c.step_queries_used, total_queries: c.queries_used, step_hits: c.step_collided_hits,
        total_hits: c.collided_hits, step_killed: c.step_killed_collision, total_killed: c.killed_collision,
        step_skipped: c.step_budget_skipped_particles, total_skipped: c.budget_skipped_particles,
        step_clamped: c.step_budget_clamped_substeps, total_clamped: c.budget_clamped_substeps,
        last_hit: c.last_hit.map(|sample| hit(world, sample)) }
}

pub fn enable(world: &mut World) {
    if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() {
        runtime.simulation_mut().capture_collision_trace(true);
    }
}

pub fn sample(world: &World, frame: u64) -> Option<Frame> {
    let sim = world.get_resource::<ParticleRuntime2D>()?.simulation();
    let mut emitters: Vec<_> = sim.emitters().map(|emitter| {
        let key = emitter.key;
        let entity = Entity::from_bits(key);
        let stats = emitter.stats;
        let particles = sim.motion_samples(key).into_iter().map(|row| Motion { ordinal: row.ordinal, age: row.age_ticks, life: row.life_ticks,
            center: row.center.to_array(), velocity: row.velocity.to_array(), radius: row.radius }).collect();
        let quads = sim.quads(key).into_iter().map(|row| Quad { ordinal: row.ordinal, center: row.center.to_array(),
            edge_x: row.edge_x.to_array(), edge_y: row.edge_y.to_array(), color: row.color, frame_index: row.frame_index }).collect();
        let hits = sim.collision_trace(key).iter().filter_map(|row| row.contact.map(|sample| hit(world, sample))).collect();
        Emitter { id: identity(world, entity), name: label(world, entity), enabled: emitter.config.collision.enabled,
            seed: emitter.actual_seed, requested: stats.requested, spawned: stats.spawned, expired: stats.expired,
            dropped_capacity: stats.dropped_capacity, alive: stats.alive, collision: collision(world, stats.collision),
            diagnostic: emitter.diagnostic.map(ToString::to_string), particles, quads, hits }
    }).collect();
    emitters.sort_unstable_by_key(|emitter| emitter.id);
    Some(Frame { frame, emitters })
}

pub fn summary(world: &World, frame: u64, entity: Entity, name: &str, enabled: bool, c: ParticleCollisionStats2D) -> String {
    let mut hits = world.get_resource::<ParticleRuntime2D>().map_or_else(Vec::new, |runtime| {
        runtime.simulation().collision_trace(entity.to_bits()).iter().filter_map(|row| {
            matches!(row.kind, ParticleCollisionTraceKind2D::Contact | ParticleCollisionTraceKind2D::Killed)
                .then_some(row.contact).flatten().map(|hit| label(world, hit.hit_entity))
        }).collect()
    });
    if hits.is_empty() && let Some(last) = c.last_hit { hits.push(label(world, last.hit_entity)); }
    let hits = if hits.is_empty() { "none".into() } else { hits.join(",") };
    let vector = |pair: [f32; 2]| {
        let [x, y] = pair.map(|v| if v.abs() < 0.00005 { 0.0 } else { v });
        format!("{x:.4},{y:.4}")
    };
    let point = c.last_hit.map_or("none".into(), |hit| vector(hit.hit_point));
    let normal = c.last_hit.map_or("none".into(), |hit| vector(hit.hit_normal));
    format!("Particle2DCollision frame={frame} emitter={name} enabled={enabled} step_queries={} total_queries={} step_hits={} total_hits={} step_killed={} total_killed={} step_skipped={} total_skipped={} step_clamped={} total_clamped={} hit_entities={hits} last_hit_point={point} last_hit_normal={normal}",
        c.step_queries_used, c.queries_used, c.step_collided_hits, c.collided_hits, c.step_killed_collision, c.killed_collision,
        c.step_budget_skipped_particles, c.budget_skipped_particles, c.step_budget_clamped_substeps, c.budget_clamped_substeps)
}
