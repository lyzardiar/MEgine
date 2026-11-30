//! Authored tile animation and shared integer frame sampling.

use super::{TileAsset, diagnostic, invalid, path_hint};
use crate::{AssetError, SpriteKey};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum TileAnimationLoopMode {
    #[default]
    Loop,
    PingPong,
    Once,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum TilePhaseMode {
    #[default]
    Synchronized,
    SpatialLinear { step_ticks_x: i32, step_ticks_y: i32 },
    CellHash { seed: u32 },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileAnimationFrame {
    #[serde(default)]
    pub sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub sprite_path: String,
    #[serde(default)]
    pub sprite_slice_id: u32,
    #[serde(default = "default_duration")]
    pub duration_ticks: u32,
}

impl Default for TileAnimationFrame {
    fn default() -> Self {
        Self { sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, duration_ticks: default_duration() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileAnimation {
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default = "default_tps")]
    pub ticks_per_second: u32,
    #[serde(default = "normal_speed")]
    pub speed: f32,
    #[serde(default)]
    pub loop_mode: TileAnimationLoopMode,
    #[serde(default)]
    pub phase_mode: TilePhaseMode,
    pub frames: Vec<TileAnimationFrame>,
}

impl Default for TileAnimation {
    fn default() -> Self { Self::from_base_slice(0) }
}

impl TileAnimation {
    pub const MAX_FRAMES: usize = 64;
    pub const MAX_TICKS_PER_SECOND: u32 = 240;
    pub const MAX_SPEED: f32 = 16.0;
    pub const MAX_PHASE_STEP: i32 = 65_536;

    pub fn from_base_slice(sprite_slice_id: u32) -> Self {
        Self {
            enabled: enabled(), ticks_per_second: default_tps(), speed: normal_speed(), loop_mode: TileAnimationLoopMode::Loop,
            phase_mode: TilePhaseMode::Synchronized, frames: vec![TileAnimationFrame { sprite_slice_id, ..Default::default() }],
        }
    }

    /// Whether a running or opted-in viewport should use this frame table.
    pub fn plays_at_runtime(&self) -> bool { self.enabled && self.speed > 0.0 }

    pub(super) fn validate_for_tile(&self, tile: &TileAsset) -> Result<(), AssetError> {
        self.validate_timing()?;
        for (index, frame) in self.frames.iter().enumerate() {
            let error = |reason: &str| invalid(format!("animation frame #{index}: {reason}"));
            if frame.sprite_guid.is_some_and(|guid| guid.is_zero()) { return Err(error("Sprite GUID must be nonzero")); }
            path_hint(&frame.sprite_path).map_err(|err| error(&diagnostic(&err)))?;
            if frame.sprite_guid.is_none() && !frame.sprite_path.is_empty() && frame.sprite_path != tile.sprite_path {
                return Err(error("inherited Sprite path must be empty or equal to the base Sprite path"));
            }
        }
        Ok(())
    }

    fn validate_timing(&self) -> Result<(), AssetError> {
        if !(1..=Self::MAX_TICKS_PER_SECOND).contains(&self.ticks_per_second) {
            return Err(invalid("animation ticks_per_second must be in 1..=240"));
        }
        if !(0.0..=Self::MAX_SPEED).contains(&self.speed) { return Err(invalid("animation speed must be finite and in 0..=16")); }
        if let TilePhaseMode::SpatialLinear { step_ticks_x, step_ticks_y } = self.phase_mode {
            let range = -Self::MAX_PHASE_STEP..=Self::MAX_PHASE_STEP;
            if !range.contains(&step_ticks_x) || !range.contains(&step_ticks_y) {
                return Err(invalid("animation phase steps must be in -65536..=65536"));
            }
        }
        if !(1..=Self::MAX_FRAMES).contains(&self.frames.len()) { return Err(invalid("animation requires 1..=64 frames")); }
        let max_duration = self.ticks_per_second * 3600;
        let mut total = 0u64;
        for (index, frame) in self.frames.iter().enumerate() {
            if !(1..=max_duration).contains(&frame.duration_ticks) {
                return Err(invalid(format!("animation frame #{index}: duration_ticks must be in 1..={max_duration}")));
            }
            total += u64::from(frame.duration_ticks);
        }
        if total > u64::from(u32::MAX / 2) { return Err(invalid("animation total duration exceeds u32::MAX / 2")); }
        Ok(())
    }
}

fn enabled() -> bool { true }
fn default_tps() -> u32 { 60 }
fn normal_speed() -> f32 { 1.0 }
fn default_duration() -> u32 { 15 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileAnimationClock {
    pub completed_steps: u64,
    pub fixed_dt: f64,
}

impl Default for TileAnimationClock {
    fn default() -> Self { Self { completed_steps: 0, fixed_dt: 1.0 / 60.0 } }
}

impl TileAnimationClock {
    /// Convert from total fixed steps in one operation. The standard clock keeps all 64 bits exact.
    pub fn tick(self, animation: &TileAnimation) -> u64 {
        self.tick_at_rate(animation.speed, animation.ticks_per_second)
    }

    fn tick_at_rate(self, speed: f32, ticks_per_second: u32) -> u64 {
        if speed == 0.0 { return 0; }
        if self.fixed_dt == 1.0 / 60.0 && speed == 1.0 && ticks_per_second == 60 { return self.completed_steps; }
        let raw = self.completed_steps as f64 * self.fixed_dt * f64::from(speed) * f64::from(ticks_per_second);
        let nearest = raw.round();
        if (raw - nearest).abs() <= 1e-8 { nearest as u64 } else { raw.floor() as u64 }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TileAnimationSample {
    pub phase_ticks: i64,
    pub local_tick: u32,
    pub frame_index: usize,
}

/// Precomputed before sampling cells, then reused across ticks and viewports.
#[derive(Clone, Debug)]
pub struct TileAnimationSampler {
    timing: TileAnimationTiming,
    prefix_ticks: Box<[u32]>,
}

#[derive(Clone, Copy, Debug)]
struct TileAnimationTiming {
    enabled: bool,
    speed: f32,
    ticks_per_second: u32,
    loop_mode: TileAnimationLoopMode,
    phase_mode: TilePhaseMode,
}

impl TileAnimationSampler {
    /// A draft can be sampled once it has a valid timeline, even if its Sprite bindings need repair.
    pub fn new(animation: &TileAnimation) -> Result<Self, AssetError> {
        animation.validate_timing()?;
        let mut prefix_ticks = Vec::with_capacity(animation.frames.len() + 1);
        prefix_ticks.push(0);
        for frame in &animation.frames {
            prefix_ticks.push(prefix_ticks.last().unwrap() + frame.duration_ticks);
        }
        let timing = TileAnimationTiming {
            enabled: animation.enabled, speed: animation.speed, ticks_per_second: animation.ticks_per_second,
            loop_mode: animation.loop_mode, phase_mode: animation.phase_mode,
        };
        Ok(Self { timing, prefix_ticks: prefix_ticks.into_boxed_slice() })
    }

    /// Frame starts followed by the one-way duration.
    pub fn prefix_ticks(&self) -> &[u32] { &self.prefix_ticks }

    pub fn total_ticks(&self) -> u32 { *self.prefix_ticks.last().unwrap() }

    pub fn period_ticks(&self) -> u32 {
        match self.timing.loop_mode {
            TileAnimationLoopMode::PingPong => 2 * self.total_ticks(),
            _ => self.total_ticks(),
        }
    }

    /// The inspector can collapse a single-frame PingPong timeline to one selectable tick.
    pub fn preview_period_ticks(&self) -> u32 {
        if self.timing.loop_mode == TileAnimationLoopMode::PingPong && self.prefix_ticks.len() == 2 { 1 } else { self.period_ticks() }
    }

    pub fn phase_ticks(&self, x: i32, y: i32) -> i64 {
        let period = i64::from(self.period_ticks());
        match self.timing.phase_mode {
            TilePhaseMode::Synchronized => 0,
            TilePhaseMode::SpatialLinear { step_ticks_x, step_ticks_y } => {
                (i64::from(x) * i64::from(step_ticks_x) + i64::from(y) * i64::from(step_ticks_y)).rem_euclid(period)
            }
            TilePhaseMode::CellHash { seed } => cell_hash_phase(seed, x, y, period as u64),
        }
    }

    /// Sample an explicit tick, including tick zero for a frozen or disabled draft.
    pub fn sample(&self, tick: u64, x: i32, y: i32) -> TileAnimationSample {
        let phase_ticks = self.phase_ticks(x, y);
        let duration = u64::from(self.total_ticks());
        let period = u64::from(self.period_ticks());
        let phase = phase_ticks as u64;
        let local_tick = match self.timing.loop_mode {
            TileAnimationLoopMode::Loop => ((tick % period + phase) % period) as u32,
            TileAnimationLoopMode::PingPong => {
                let wrapped = (tick % period + phase) % period;
                if wrapped < duration { wrapped as u32 } else { (period - 1 - wrapped) as u32 }
            }
            TileAnimationLoopMode::Once => tick.saturating_sub(phase).min(duration - 1) as u32,
        };
        let frame_index = self.prefix_ticks.partition_point(|&start| start <= local_tick) - 1;
        TileAnimationSample { phase_ticks, local_tick, frame_index }
    }

    /// A viewport with an active clock uses the base Sprite when this returns None.
    pub fn sample_runtime(&self, clock: TileAnimationClock, x: i32, y: i32) -> Option<TileAnimationSample> {
        (self.timing.enabled && self.timing.speed > 0.0).then(|| self.sample(clock.tick_at_rate(self.timing.speed, self.timing.ticks_per_second), x, y))
    }
}

pub const fn cell_hash_phase(seed: u32, x: i32, y: i32, period: u64) -> i64 {
    if period <= 1 { return 0; }
    let ux = (x as u32) as u64;
    let uy = (y as u32) as u64;
    let s = (seed as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let mut z = ((ux << 32) | uy) ^ s;
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % period) as i64
}

impl TileAnimationFrame {
    pub fn sprite_key(&self, tile: &TileAsset) -> SpriteKey {
        SpriteKey { guid: self.sprite_guid.unwrap_or(tile.sprite_guid), slice_id: self.sprite_slice_id }
    }

    pub fn sprite_path<'a>(&'a self, tile: &'a TileAsset) -> &'a str {
        if self.sprite_guid.is_some() { &self.sprite_path } else { &tile.sprite_path }
    }
}
