use std::collections::{HashMap, VecDeque};

use me_app::Time;
use me_base::{Mat4, Vec2, Vec4};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, Res, ResMut, Resource, SceneHierarchy, WorldTransform};
use me_gpu::{OrderedPrimitive, OrderedQuadSource, ProjectedTriangle};
use serde::{Deserialize, Serialize};

use crate::{World2dDrawKind, World2dOrder, world_sort_key};

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct TrailRenderer2D {
    pub enabled: bool,
    pub min_sample_distance: f32,
    pub lifetime_seconds: f32,
    pub teleport_distance: f32,
    pub head_width: f32,
    pub tail_width: f32,
    pub head_color: [f32; 4],
    pub tail_color: [f32; 4],
    pub max_samples: u32,
    pub sorting_layer: String,
    pub order_in_layer: i32,
}

impl Default for TrailRenderer2D {
    fn default() -> Self {
        Self { enabled: true, min_sample_distance: 0.1, lifetime_seconds: 0.5, teleport_distance: 5.0, head_width: 0.2, tail_width: 0.0,
            head_color: [1.0; 4], tail_color: [1.0, 1.0, 1.0, 0.0], max_samples: 128, sorting_layer: "Default".into(), order_in_layer: 0 }
    }
}

impl TrailRenderer2D {
    /// Width in world units and linear RGBA at a fraction of the strip's length, tail to head.
    pub fn style_at(&self, fraction: f32) -> (f32, [f32; 4]) {
        let u = fraction.clamp(0.0, 1.0);
        let width = self.tail_width * (1.0 - u) + self.head_width * u;
        let color = Vec4::from_array(self.tail_color).lerp(Vec4::from_array(self.head_color), u);
        (width, color.to_array())
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        for (field, value, min, max) in [
            ("min_sample_distance", self.min_sample_distance, 0.0001, 1e6),
            ("lifetime_seconds", self.lifetime_seconds, 0.0001, 600.0),
            ("head_width", self.head_width, 0.0, 1e6),
            ("tail_width", self.tail_width, 0.0, 1e6),
        ] {
            if !(min..=max).contains(&value) { return Err(field); }
        }
        if self.teleport_distance != 0.0 && !(self.min_sample_distance..=1e6).contains(&self.teleport_distance) { return Err("teleport_distance"); }
        for (field, color) in [("head_color", self.head_color), ("tail_color", self.tail_color)] {
            if color.iter().any(|c| !(0.0..=1.0).contains(c)) { return Err(field); }
        }
        if !(2..=4096).contains(&self.max_samples) { return Err("max_samples"); }
        if self.sorting_layer.trim().is_empty() { return Err("sorting_layer"); }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    xy: Vec2,
    birth: f64,
    step: u64,
    strip: u64,
}

#[derive(Default)]
struct Track {
    points: VecDeque<Sample>,
    observed: Option<Vec2>,
    accepted: Vec2,
    strip: Option<u64>,
    last_step: Option<TrailStep>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrailStep {
    pub step: u64,
    pub observed_xy: [f32; 2],
    pub decision: &'static str,
    pub expired_steps: Vec<u64>,
    pub evicted_steps: Vec<u64>,
    pub strips: Vec<TrailStrip>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrailStrip {
    pub id: u64,
    pub samples: Vec<TrailSample>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct TrailSample {
    pub birth_step: u64,
    pub xy: [f32; 2],
    pub width: f32,
    pub rgba_linear: [f32; 4],
}

fn distance(a: Vec2, b: Vec2) -> f64 { (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y)) }

impl Track {
    fn advance(&mut self, config: &TrailRenderer2D, xy: Vec2, now: f64, step: u64) {
        let mut expired_steps = Vec::new();
        while self.points.front().is_some_and(|sample| now - sample.birth >= f64::from(config.lifetime_seconds)) {
            expired_steps.push(self.points.pop_front().unwrap().step);
        }
        let decision = match self.observed {
            None => "seed",
            Some(previous) if config.teleport_distance > 0.0 && distance(previous, xy) > f64::from(config.teleport_distance) => "teleport",
            Some(_) if distance(self.accepted, xy) >= f64::from(config.min_sample_distance) => "sample",
            Some(_) => "skip",
        };
        self.observed = Some(xy);
        if decision != "skip" {
            if self.points.is_empty() || decision != "sample" {
                self.strip = Some(self.strip.map_or(0, |id| id + 1));
            }
            self.points.push_back(Sample { xy, birth: now, step, strip: self.strip.unwrap() });
            self.accepted = xy;
        }
        let mut evicted_steps = Vec::new();
        while self.points.len() > config.max_samples as usize {
            evicted_steps.push(self.points.pop_front().unwrap().step);
        }
        self.last_step = Some(TrailStep { step, observed_xy: xy.to_array(), decision, expired_steps, evicted_steps, strips: Vec::new() });
    }

    fn strips(&self, config: &TrailRenderer2D) -> Vec<TrailStrip> {
        let mut strips: Vec<TrailStrip> = Vec::new();
        for point in &self.points {
            if strips.last().is_none_or(|strip| strip.id != point.strip) {
                strips.push(TrailStrip { id: point.strip, samples: Vec::new() });
            }
            strips.last_mut().unwrap().samples.push(TrailSample { birth_step: point.step, xy: point.xy.to_array(), width: 0.0, rgba_linear: [0.0; 4] });
        }
        for strip in &mut strips {
            let edge_length = |pair: &[TrailSample]| distance(Vec2::from_array(pair[0].xy), Vec2::from_array(pair[1].xy));
            let total: f64 = strip.samples.windows(2).map(edge_length).sum();
            let mut length = 0.0;
            let mut previous = strip.samples[0].xy;
            for sample in &mut strip.samples {
                length += distance(Vec2::from_array(previous), Vec2::from_array(sample.xy));
                let u = if total > 0.0 { (length / total) as f32 } else { 0.0 };
                (sample.width, sample.rgba_linear) = config.style_at(u);
                previous = sample.xy;
            }
        }
        strips
    }
}

/// Session history. Install only in a running world and drop it when the session ends.
#[derive(Resource, Default)]
pub struct TrailRuntime2D {
    now: f64,
    next_step: u64,
    // FixedUpdate and PostUpdate have independent removal readers. Deduplicate
    // their message IDs so a presentation cannot erase a newly seeded track.
    last_removal_id: Option<usize>,
    tracks: HashMap<Entity, Track>,
}

impl TrailRuntime2D {
    fn clear_removed(&mut self, removed: &mut me_ecs::bevy_ecs::lifecycle::RemovedComponents<TrailRenderer2D>) {
        for (entity, id) in removed.read_with_id() {
            if self.last_removal_id.is_none_or(|last| id.id > last) {
                self.tracks.remove(&entity);
                self.last_removal_id = Some(id.id);
            }
        }
    }

    pub fn begin_session(world: &mut me_ecs::World) { world.insert_resource(Self::default()); }

    pub fn end_session(world: &mut me_ecs::World) { world.remove_resource::<Self>(); }

    /// Timestamp the next fixed observation will use, in seconds from Play start.
    pub fn next_sample_time_seconds(&self) -> f64 { self.now }

    pub fn last_step(&self, entity: Entity, config: &TrailRenderer2D) -> Option<TrailStep> {
        let track = self.tracks.get(&entity)?;
        let mut step = track.last_step.clone()?;
        step.strips = track.strips(config);
        Some(step)
    }
}

pub(crate) type TrailQuery<'w, 's> = Query<'w, 's, (Entity, &'static TrailRenderer2D, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

fn active_trail(config: &TrailRenderer2D, world: &WorldTransform) -> bool {
    config.enabled && config.validate().is_ok() && world.translation().is_finite()
}

pub fn prune_trail_history(mut runtime: ResMut<TrailRuntime2D>, trails: TrailQuery, hierarchy: SceneHierarchy,
    mut removed: me_ecs::bevy_ecs::lifecycle::RemovedComponents<TrailRenderer2D>,
) {
    runtime.clear_removed(&mut removed);
    runtime.tracks.retain(|entity, _| trails.get(*entity).is_ok_and(|(_, config, world, _)| hierarchy.is_active(*entity) && active_trail(config, world)));
}

pub fn sample_trails_fixed(mut runtime: ResMut<TrailRuntime2D>, time: Res<Time>, trails: TrailQuery, hierarchy: SceneHierarchy,
    mut removed: me_ecs::bevy_ecs::lifecycle::RemovedComponents<TrailRenderer2D>,
) {
    let now = runtime.now;
    let step = runtime.next_step;
    runtime.clear_removed(&mut removed);
    runtime.tracks.retain(|entity, _| trails.get(*entity).is_ok_and(|(_, config, world, _)| hierarchy.is_active(*entity) && active_trail(config, world)));
    for (entity, config, world, _) in &trails {
        if active_trail(config, world) && hierarchy.is_active(entity) {
            runtime.tracks.entry(entity).or_default().advance(config, world.translation().truncate(), now, step);
        }
    }
    runtime.now += time.effective_fixed_step_seconds();
    runtime.next_step += 1;
}

#[derive(Clone, Debug)]
pub struct ExtractedTrail2D {
    pub order: World2dOrder,
    z: f32,
    triangles: Vec<([Vec2; 3], [[f32; 4]; 2], [f32; 3])>,
}

fn strip_triangles(strip: &TrailStrip, output: &mut Vec<([Vec2; 3], [[f32; 4]; 2], [f32; 3])>) {
    let points = &strip.samples;
    if points.len() < 2 { return; }
    let xy = |sample: &TrailSample| Vec2::from_array(sample.xy);
    let normals: Vec<_> = points.windows(2).map(|p| {
        let [ax, ay] = p[0].xy.map(f64::from);
        let [bx, by] = p[1].xy.map(f64::from);
        let length = (bx - ax).hypot(by - ay);
        Vec2::new(((ay - by) / length) as f32, ((bx - ax) / length) as f32)
    }).collect();
    let join = |i: usize, edge: usize| {
        let h = points[i].width * 0.5;
        let normal = normals[edge];
        if i == 0 || i + 1 == points.len() { return normal * h; }
        let m = (normals[i - 1] + normals[i]).normalize_or_zero();
        let d = m.dot(normals[i - 1]);
        if d > 1e-4 { m * (h / d).min(2.0 * h) } else { normal * h }
    };
    for (edge, pair) in points.windows(2).enumerate() {
        let (p, q) = (xy(&pair[0]), xy(&pair[1]));
        let (a, b) = (join(edge, edge), join(edge + 1, edge));
        let colors = [pair[0].rgba_linear, pair[1].rgba_linear];
        for (positions, uv) in [([p + a, p - a, q + b], [0.0, 0.0, 1.0]), ([p - a, q - b, q + b], [0.0, 1.0, 1.0])] {
            if positions.iter().all(|p| p.is_finite()) && (positions[1] - positions[0]).perp_dot(positions[2] - positions[0]) != 0.0 {
                output.push((positions, colors, uv));
            }
        }
    }
}

impl ExtractedTrail2D {
    pub fn entity(&self) -> Entity { Entity::from_bits(self.order.entity_bits()) }

    pub fn world_triangles(&self) -> impl Iterator<Item = [Vec2; 3]> + '_ {
        self.triangles.iter().map(|(positions, _, _)| *positions)
    }

    pub(crate) fn project(&self, view_proj: Mat4) -> Vec<OrderedPrimitive> {
        let source = OrderedQuadSource { entity_bits: self.order.entity_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(self.order.key) };
        self.triangles.iter().filter_map(|(points, colors, u)| {
            let clip = points.map(|p| view_proj * Vec4::new(p.x, p.y, self.z, 1.0));
            ProjectedTriangle::world_trail(clip, *colors, *u, source).map(OrderedPrimitive::Triangle)
        }).collect()
    }
}

pub(crate) fn extract_trails(out: &mut Vec<ExtractedTrail2D>, trails: &TrailQuery, runtime: Option<&TrailRuntime2D>, hierarchy: &SceneHierarchy) {
    out.clear();
    for (entity, config, transform, hierarchy_order) in trails {
        if !config.enabled || !hierarchy.is_active(entity) { continue; }
        if let Err(field) = config.validate() {
            tracing::warn!(?entity, field, "invalid TrailRenderer2D");
            continue;
        }
        if !transform.translation().is_finite() { continue; }
        let Some(track) = runtime.and_then(|runtime| runtime.tracks.get(&entity)) else { continue; };
        let mut triangles = Vec::new();
        for strip in track.strips(config) { strip_triangles(&strip, &mut triangles); }
        if triangles.is_empty() { continue; }
        let z = transform.translation().z;
        let key = world_sort_key(&config.sorting_layer, config.order_in_layer, z, entity, hierarchy_order);
        out.push(ExtractedTrail2D { order: World2dOrder::new(key, entity, World2dDrawKind::Trail), z, triangles });
    }
}
