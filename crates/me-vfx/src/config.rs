//! Persistent author data for a 2D particle emitter.

use bevy_ecs::prelude::Component;
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::Bound::{Excluded, Included};
use std::ops::RangeBounds;

use crate::flipbook::ParticleFlipbook2D;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleBurst {
    pub time_seconds: f64,
    pub count: u32,
}

impl Default for ParticleBurst {
    fn default() -> Self { Self { time_seconds: 0.0, count: 1 } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleShape {
    #[default]
    Point,
    Box { half_extents: [f32; 2] },
    Disk { inner_radius: f32, radius: f32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSeed {
    Fixed(u32),
    RandomOnPlay,
}

impl Default for ParticleSeed {
    fn default() -> Self { Self::Fixed(1) }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSimulationSpace {
    #[default]
    Local,
    World,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSortMode {
    #[default]
    OldestFirst,
    YoungestFirst,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleBlendMode {
    #[default]
    Alpha,
    Additive,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleLightMode2D {
    #[default]
    Unlit,
    Lit,
}

impl ParticleLightMode2D {
    pub fn is_unlit(&self) -> bool { *self == Self::Unlit }
}

/// Author-selected simulation backend for a 2D particle emitter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSimulationBackend2D {
    #[default]
    Cpu,
    Auto,
    Gpu,
}

impl ParticleSimulationBackend2D {
    pub fn is_cpu(&self) -> bool { *self == Self::Cpu }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ParticleSizeKey {
    pub t: f32,
    pub value: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ParticleColorKey {
    pub t: f32,
    pub value: [f32; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleTrails2D {
    pub max_points_per_particle: u32,
    pub min_vertex_distance: f32,
    pub width: f32,
    /// Linear RGBA from the oldest point to the newest.
    pub color_gradient: Vec<ParticleColorKey>,
}

impl Default for ParticleTrails2D {
    fn default() -> Self {
        Self {
            max_points_per_particle: 16,
            min_vertex_distance: 0.05,
            width: 0.1,
            color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 1.0, 1.0, 0.0] }, ParticleColorKey { t: 1.0, value: [1.0; 4] }],
        }
    }
}

impl ParticleTrails2D {
    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        if !(2..=64).contains(&self.max_points_per_particle) {
            return Err(invalid("trails.max_points_per_particle", ParticleValidationReason::OutOfRange("[2, 64]")));
        }
        check_number(self.min_vertex_distance, &(0.0..=1024.0), "[0, 1024]", "trails.min_vertex_distance")?;
        check_number(self.width, &(0.0..=64.0), "[0, 64]", "trails.width")?;
        check_curve("trails.color_gradient", &self.color_gradient, |key| key.t, |row, key| {
            check_elements(key.value, &(0.0..=1.0), "[0, 1]", format_args!("trails.color_gradient[{row}].value"))
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleRingBuffer2D {
    #[default]
    Disabled,
    PauseUntilReplaced,
    LoopUntilReplaced { start: f32, end: f32 },
}

impl ParticleRingBuffer2D {
    pub fn is_disabled(&self) -> bool { matches!(self, Self::Disabled) }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleSystem2D {
    pub enabled: bool,
    pub play_on_awake: bool,
    pub duration: f64,
    pub looping: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub prewarm: bool,
    pub rate_per_second: f64,
    pub bursts: Vec<ParticleBurst>,
    pub max_particles: u32,
    #[serde(default, skip_serializing_if = "ParticleRingBuffer2D::is_disabled")]
    pub ring_buffer: ParticleRingBuffer2D,
    pub shape: ParticleShape,
    pub direction_degrees: [f32; 2],
    pub start_speed: [f32; 2],
    pub lifetime: [f64; 2],
    pub acceleration: [f32; 2],
    pub start_size: [f32; 2],
    pub size_curve: Vec<ParticleSizeKey>,
    pub start_color: [f32; 4],
    pub color_gradient: Vec<ParticleColorKey>,
    pub seed: ParticleSeed,
    pub simulation_space: ParticleSimulationSpace,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_mode: ParticleSortMode,
    pub blend_mode: ParticleBlendMode,
    #[serde(skip_serializing_if = "ParticleLightMode2D::is_unlit")]
    pub light_mode: ParticleLightMode2D,
    #[serde(default, skip_serializing_if = "ParticleFlipbook2D::is_default")]
    pub flipbook: ParticleFlipbook2D,
    #[serde(default, skip_serializing_if = "crate::ParticleCollision2D::is_default")]
    pub collision: crate::ParticleCollision2D,
    #[serde(skip_serializing_if = "is_false")]
    pub trigger_only: bool,
    #[serde(skip_serializing_if = "crate::ParticleSubEmitters2D::is_empty")]
    pub sub_emitters: crate::ParticleSubEmitters2D,
    #[serde(default, skip_serializing_if = "crate::ParticleNoise2D::is_default")]
    pub noise: crate::ParticleNoise2D,
    #[serde(skip_serializing_if = "crate::ParticleLimitVelocity2D::is_default")]
    pub limit_velocity: crate::ParticleLimitVelocity2D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trails: Option<ParticleTrails2D>,
    #[serde(default, skip_serializing_if = "ParticleSimulationBackend2D::is_cpu")]
    pub simulation_backend: ParticleSimulationBackend2D,
}

fn is_false(value: &bool) -> bool { !value }

/// Scene serialization uses the same author fields as the ECS component.
pub type SerializedParticleSystem2D = ParticleSystem2D;

impl Default for ParticleSystem2D {
    fn default() -> Self {
        Self {
            enabled: true,
            play_on_awake: true,
            duration: 5.0,
            looping: true,
            prewarm: false,
            rate_per_second: 10.0,
            bursts: Vec::new(),
            max_particles: 256,
            ring_buffer: ParticleRingBuffer2D::Disabled,
            shape: ParticleShape::default(),
            direction_degrees: [0.0, 360.0],
            start_speed: [1.0; 2],
            lifetime: [1.0; 2],
            acceleration: [0.0; 2],
            start_size: [0.25; 2],
            size_curve: vec![ParticleSizeKey { t: 0.0, value: 1.0 }, ParticleSizeKey { t: 1.0, value: 1.0 }],
            start_color: [1.0; 4],
            color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0; 4] }, ParticleColorKey { t: 1.0, value: [1.0; 4] }],
            seed: ParticleSeed::default(),
            simulation_space: ParticleSimulationSpace::default(),
            sprite_guid: None,
            sprite_path: String::new(),
            sprite_slice_id: 0,
            sorting_layer: "Default".to_owned(),
            order_in_layer: 0,
            sort_mode: ParticleSortMode::default(),
            blend_mode: ParticleBlendMode::default(),
            light_mode: ParticleLightMode2D::default(),
            flipbook: ParticleFlipbook2D::default(),
            collision: crate::ParticleCollision2D::default(),
            trigger_only: false,
            sub_emitters: crate::ParticleSubEmitters2D::default(),
            noise: crate::ParticleNoise2D::default(),
            trails: None,
            limit_velocity: crate::ParticleLimitVelocity2D::default(),
            simulation_backend: ParticleSimulationBackend2D::Cpu,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleValidationError {
    /// Author field path, with zero-based indices for list rows and array elements.
    pub field: String,
    pub reason: ParticleValidationReason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleValidationReason {
    NonFinite,
    OutOfRange(&'static str),
    ReversedRange,
    EmptyRange,
    DirectionSpan,
    InnerRadiusExceedsRadius,
    KeyTimesNotIncreasing,
    ProjectRelativeSpritePath,
}

impl fmt::Display for ParticleValidationReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite => f.write_str("must be finite"),
            Self::OutOfRange(range) => write!(f, "must be in {range}"),
            Self::EmptyRange => f.write_str("start must be less than end"),
            Self::ReversedRange => f.write_str("minimum must not exceed maximum"),
            Self::DirectionSpan => f.write_str("direction span must not exceed 360 degrees"),
            Self::InnerRadiusExceedsRadius => f.write_str("inner radius must not exceed radius"),
            Self::KeyTimesNotIncreasing => f.write_str("key times must be strictly increasing"),
            Self::ProjectRelativeSpritePath => f.write_str("must be a project-relative path using / without parent traversal"),
        }
    }
}

impl fmt::Display for ParticleValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}: {}", self.field, self.reason) }
}

impl std::error::Error for ParticleValidationError {}

impl ParticleSystem2D {
    /// Checks the author fields in declaration order and reports the first invalid value.
    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        use ParticleValidationReason::*;

        check_number(self.duration, &(Excluded(0.0), Included(300.0)), "(0, 300]", "duration")?;
        check_number(self.rate_per_second, &(0.0..=100_000.0), "[0, 100000]", "rate_per_second")?;
        if self.bursts.len() > 64 { return Err(invalid("bursts", OutOfRange("0 to 64 rows"))); }
        for (row, burst) in self.bursts.iter().enumerate() {
            check_number(burst.time_seconds, &(0.0..self.duration), "[0, duration)", format_args!("bursts[{row}].time_seconds"))?;
            if burst.count > 16_384 { return Err(invalid(format_args!("bursts[{row}].count"), OutOfRange("[0, 16384]"))); }
        }
        if !(1..=16_384).contains(&self.max_particles) { return Err(invalid("max_particles", OutOfRange("[1, 16384]"))); }

        if let ParticleRingBuffer2D::LoopUntilReplaced { start, end } = self.ring_buffer {
            check_number(f64::from(start), &(0.0..=1.0), "[0, 1]", "ring_buffer.start")?;
            check_number(f64::from(end), &(0.0..=1.0), "[0, 1]", "ring_buffer.end")?;
            if start >= end { return Err(invalid("ring_buffer", EmptyRange)); }
        }

        match self.shape {
            ParticleShape::Point => {}
            ParticleShape::Box { half_extents } => {
                check_elements(half_extents, &(0.0..=1024.0), "[0, 1024]", "shape.half_extents")?;
            }
            ParticleShape::Disk { inner_radius, radius } => {
                check_number(inner_radius, &(0.0..=1024.0), "[0, 1024]", "shape.inner_radius")?;
                check_number(radius, &(0.0..=1024.0), "[0, 1024]", "shape.radius")?;
                if inner_radius > radius { return Err(invalid("shape.inner_radius", InnerRadiusExceedsRadius)); }
            }
        }

        check_range(self.direction_degrees, &(..), "finite", "direction_degrees")?;
        let [min, max] = self.direction_degrees.map(f64::from);
        let span_exceeds_limit = if min < 0.0 && max > 0.0 {
            // Subtract the larger magnitude from 360 to preserve tiny opposite-sign endpoints.
            (-min).min(max) > 360.0 - (-min).max(max)
        } else {
            max - min > 360.0
        };
        if span_exceeds_limit { return Err(invalid("direction_degrees[1]", DirectionSpan)); }
        check_range(self.start_speed, &(0.0..=1000.0), "[0, 1000]", "start_speed")?;
        check_range(self.lifetime, &(Excluded(0.0), Included(300.0)), "(0, 300]", "lifetime")?;
        check_elements(self.acceleration, &(-1000.0..=1000.0), "[-1000, 1000]", "acceleration")?;
        check_range(self.start_size, &(0.0..=64.0), "[0, 64]", "start_size")?;

        check_curve("size_curve", &self.size_curve, |key| key.t, |row, key| {
            check_number(key.value, &(0.0..=16.0), "[0, 16]", format_args!("size_curve[{row}].value"))
        })?;
        check_elements(self.start_color, &(0.0..=1.0), "[0, 1]", "start_color")?;
        check_curve("color_gradient", &self.color_gradient, |key| key.t, |row, key| {
            check_elements(key.value, &(0.0..=1.0), "[0, 1]", format_args!("color_gradient[{row}].value"))
        })?;

        check_sprite_path(&self.sprite_path, "sprite_path")?;
        self.flipbook.validate()?;
        let collision = self.collision;
        check_number(collision.radius_scale, &(0.0..=8.0), "[0, 8]", "collision.radius_scale")?;
        check_number(collision.restitution, &(0.0..=1.0), "[0, 1]", "collision.restitution")?;
        check_number(collision.dampen, &(0.0..=1.0), "[0, 1]", "collision.dampen")?;
        check_number(collision.lifetime_loss, &(0.0..=1.0), "[0, 1]", "collision.lifetime_loss")?;
        if !(1..=4).contains(&collision.max_bounces_per_step) { return Err(invalid("collision.max_bounces_per_step", OutOfRange("[1, 4]"))); }
        if !(1..=65_536).contains(&collision.max_queries_per_step) { return Err(invalid("collision.max_queries_per_step", OutOfRange("[1, 65536]"))); }
        self.sub_emitters.validate()?;
        check_number(self.noise.strength, &(0.0..=1000.0), "[0, 1000]", "noise.strength")?;
        check_number(self.noise.frequency, &(0.001..=64.0), "[0.001, 64]", "noise.frequency")?;
        check_number(self.limit_velocity.speed_limit, &(0.0..=1000.0), "[0, 1000]", "limit_velocity.speed_limit")?;
        check_number(self.limit_velocity.dampen, &(0.0..=1.0), "[0, 1]", "limit_velocity.dampen")?;
        if let Some(trails) = &self.trails { trails.validate()?; }
        Ok(())
    }

    pub fn sample_size_curve(&self, t: f32) -> f32 { sample_size_curve(&self.size_curve, t) }

    pub fn sample_color_gradient(&self, t: f32) -> [f32; 4] { sample_color_gradient(&self.color_gradient, t) }

    pub(crate) fn eq_ignoring_max_particles(&self, other: &Self) -> bool {
        let Self {
            enabled, play_on_awake, duration, looping, prewarm, rate_per_second, bursts, max_particles: _,
            ring_buffer, shape, direction_degrees, start_speed, lifetime, acceleration, start_size, size_curve,
            start_color, color_gradient, seed, simulation_space, sprite_guid, sprite_path, sprite_slice_id,
            sorting_layer, order_in_layer, sort_mode, blend_mode, light_mode, flipbook, collision, trigger_only,
            sub_emitters, noise, limit_velocity, trails, simulation_backend,
        } = self;
        *enabled == other.enabled && *play_on_awake == other.play_on_awake && *duration == other.duration
            && *looping == other.looping && *prewarm == other.prewarm && *rate_per_second == other.rate_per_second
            && *bursts == other.bursts && *ring_buffer == other.ring_buffer && *shape == other.shape
            && *direction_degrees == other.direction_degrees && *start_speed == other.start_speed
            && *lifetime == other.lifetime && *acceleration == other.acceleration && *start_size == other.start_size
            && *size_curve == other.size_curve && *start_color == other.start_color
            && *color_gradient == other.color_gradient && *seed == other.seed
            && *simulation_space == other.simulation_space && *sprite_guid == other.sprite_guid
            && *sprite_path == other.sprite_path && *sprite_slice_id == other.sprite_slice_id
            && *sorting_layer == other.sorting_layer && *order_in_layer == other.order_in_layer
            && *sort_mode == other.sort_mode && *blend_mode == other.blend_mode && *light_mode == other.light_mode
            && *flipbook == other.flipbook && *collision == other.collision && *trigger_only == other.trigger_only
            && *sub_emitters == other.sub_emitters && *noise == other.noise
            && *limit_velocity == other.limit_velocity && *trails == other.trails
            && *simulation_backend == other.simulation_backend
    }
}

pub(crate) fn invalid(field: impl fmt::Display, reason: ParticleValidationReason) -> ParticleValidationError {
    ParticleValidationError { field: field.to_string(), reason }
}

pub(crate) fn check_sprite_path(path: &str, field: impl fmt::Display) -> Result<(), ParticleValidationError> {
    if path.starts_with('/') || path.contains(['\\', ':', '\0']) || path.split('/').any(|part| part == "..") {
        return Err(invalid(field, ParticleValidationReason::ProjectRelativeSpritePath));
    }
    Ok(())
}

pub(crate) fn check_number(value: impl Into<f64>, bounds: &impl RangeBounds<f64>, range: &'static str, field: impl fmt::Display) -> Result<(), ParticleValidationError> {
    let value = value.into();
    if !value.is_finite() { return Err(invalid(field, ParticleValidationReason::NonFinite)); }
    if !bounds.contains(&value) { return Err(invalid(field, ParticleValidationReason::OutOfRange(range))); }
    Ok(())
}

pub(crate) fn check_elements<T: Into<f64>, const N: usize>(values: [T; N], bounds: &impl RangeBounds<f64>, range: &'static str, field: impl fmt::Display) -> Result<(), ParticleValidationError> {
    for (index, value) in values.into_iter().enumerate() {
        check_number(value, bounds, range, format_args!("{field}[{index}]"))?;
    }
    Ok(())
}

pub(crate) fn check_range<T: Into<f64> + Copy + PartialOrd>(values: [T; 2], bounds: &impl RangeBounds<f64>, range: &'static str, field: &str) -> Result<(), ParticleValidationError> {
    check_elements(values, bounds, range, field)?;
    if values[0] > values[1] { return Err(invalid(format_args!("{field}[1]"), ParticleValidationReason::ReversedRange)); }
    Ok(())
}

pub(crate) fn check_curve<K>(field: &str, keys: &[K], time: impl Fn(&K) -> f32, check_value: impl Fn(usize, &K) -> Result<(), ParticleValidationError>) -> Result<(), ParticleValidationError> {
    if !(1..=32).contains(&keys.len()) { return Err(invalid(field, ParticleValidationReason::OutOfRange("1 to 32 keys"))); }
    let mut previous = -1.0;
    for (row, key) in keys.iter().enumerate() {
        let t = time(key);
        check_number(t, &(0.0..=1.0), "[0, 1]", format_args!("{field}[{row}].t"))?;
        if t <= previous { return Err(invalid(format_args!("{field}[{row}].t"), ParticleValidationReason::KeyTimesNotIncreasing)); }
        check_value(row, key)?;
        previous = t;
    }
    Ok(())
}

/// Samples a size curve with increasing key times. Empty drafts sample the neutral multiplier.
pub fn sample_size_curve(keys: &[ParticleSizeKey], t: f32) -> f32 {
    sample(keys, t, 1.0, |key| (key.t, key.value), |a, b, weight| a + (b - a) * weight)
}

/// Samples a linear RGBA gradient with increasing key times. Empty drafts sample white.
pub fn sample_color_gradient(keys: &[ParticleColorKey], t: f32) -> [f32; 4] {
    sample(keys, t, [1.0; 4], |key| (key.t, key.value), |a, b, weight| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight))
}

fn sample<K, V>(keys: &[K], t: f32, empty: V, pair: impl Fn(&K) -> (f32, V), interpolate: impl Fn(V, V, f32) -> V) -> V {
    match keys {
        [] => empty,
        [only] => pair(only).1,
        [k0, k1] => {
            let (start, a) = pair(k0);
            if t.is_nan() || t <= start { return a; }
            let (end, b) = pair(k1);
            if t >= end { return b; }
            let span = end - start;
            if !span.is_finite() || span <= 1e-6 { return a; }
            interpolate(a, b, (t - start) / span)
        }
        _ => {
            let first = &keys[0];
            if t.is_nan() { return pair(first).1; }
            let upper = keys.partition_point(|key| pair(key).0 <= t);
            if upper == 0 { return pair(first).1; }
            let (start, a) = pair(&keys[upper - 1]);
            let Some(next) = keys.get(upper) else { return a; };
            let (end, b) = pair(next);
            let span = end - start;
            if !span.is_finite() || span <= 1e-6 { return a; }
            interpolate(a, b, (t - start) / span)
        }
    }
}

#[cfg(test)]
mod tests;
