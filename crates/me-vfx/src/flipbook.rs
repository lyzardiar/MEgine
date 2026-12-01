//! Persistent frame tables and fixed-step frame sampling for 2D particles.

use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::ops::Bound::{Excluded, Included};

use crate::config::{check_number, check_sprite_path, invalid};
use crate::sampling::sample_unit;
use crate::{ParticleValidationError, ParticleValidationReason::OutOfRange};

pub const MAX_PARTICLE_FLIPBOOK_FRAMES: usize = 64;
pub const MAX_PARTICLE_FLIPBOOK_CYCLES: u32 = 64;
pub const MAX_PARTICLE_FLIPBOOK_FPS: f32 = 240.0;
pub const FLIPBOOK_FPS_EPSILON: f64 = 1.0e-9;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleFlipbookFrame2D {
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
}

impl ParticleFlipbookFrame2D {
    pub fn is_empty(&self) -> bool { self.sprite_guid.is_none() && self.sprite_path.is_empty() }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleFlipbookMode2D {
    OverLifetime { cycles: u32 },
    FixedFps { fps: f32 },
    Static,
}

impl Default for ParticleFlipbookMode2D {
    fn default() -> Self { Self::OverLifetime { cycles: 1 } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FlipbookStartPhase2D {
    FixedFrame(u32),
    RandomFrame,
}

impl Default for FlipbookStartPhase2D {
    fn default() -> Self { Self::FixedFrame(0) }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FlipbookWrap2D {
    #[default]
    Loop,
    Clamp,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleFlipbook2D {
    pub enabled: bool,
    pub frames: Vec<ParticleFlipbookFrame2D>,
    pub mode: ParticleFlipbookMode2D,
    pub start_phase: FlipbookStartPhase2D,
    pub wrap: FlipbookWrap2D,
}

impl ParticleFlipbook2D {
    pub fn is_default(&self) -> bool { *self == Self::default() }
    pub fn is_active(&self) -> bool { self.enabled && !self.frames.is_empty() }

    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        if self.frames.len() > MAX_PARTICLE_FLIPBOOK_FRAMES { return Err(invalid("flipbook.frames", OutOfRange("0 to 64 frames"))); }
        for (index, frame) in self.frames.iter().enumerate() {
            check_sprite_path(&frame.sprite_path, format_args!("flipbook.frames[{index}].sprite_path"))?;
        }
        match self.mode {
            ParticleFlipbookMode2D::OverLifetime { cycles } if !(1..=MAX_PARTICLE_FLIPBOOK_CYCLES).contains(&cycles) => {
                return Err(invalid("flipbook.mode.cycles", OutOfRange("[1, 64]")));
            }
            ParticleFlipbookMode2D::FixedFps { fps } => {
                check_number(fps, &(Excluded(0.0), Included(f64::from(MAX_PARTICLE_FLIPBOOK_FPS))), "(0, 240]", "flipbook.mode.fps")?;
            }
            _ => {}
        }
        if let FlipbookStartPhase2D::FixedFrame(index) = self.start_phase {
            if index as usize >= MAX_PARTICLE_FLIPBOOK_FRAMES { return Err(invalid("flipbook.start_phase", OutOfRange("[0, 63]"))); }
            if self.is_active() && index as usize >= self.frames.len() { return Err(invalid("flipbook.start_phase", OutOfRange("[0, frames.len())"))); }
        }
        Ok(())
    }

    pub(crate) fn sample_start_offset(&self, seed: u32, ordinal: u64) -> u8 {
        if !self.is_active() { return 0; }
        let frame_count = self.frames.len();
        let index = match self.start_phase {
            FlipbookStartPhase2D::FixedFrame(index) => index as usize,
            // Birth attributes already own slots 0 through 5.
            FlipbookStartPhase2D::RandomFrame => (sample_unit(seed, ordinal, 6) * frame_count as f64).floor() as usize,
        };
        index.min(frame_count - 1) as u8
    }

    pub(crate) fn frame_index(&self, start_offset: u8, age_ticks: u64, life_ticks: u64, fixed_dt: f64) -> Option<u8> {
        if !self.is_active() { return None; }
        let frame_count = self.frames.len();
        let index = u64::from(start_offset) + eval_flipbook_raw_step(self.mode, age_ticks, life_ticks, fixed_dt, frame_count);
        Some(match self.wrap {
            FlipbookWrap2D::Loop => (index % frame_count as u64) as u8,
            FlipbookWrap2D::Clamp => index.min((frame_count - 1) as u64) as u8,
        })
    }
}

/// Evaluates the unwrapped frame advance for a live particle with a validated active frame table.
pub fn eval_flipbook_raw_step(mode: ParticleFlipbookMode2D, age_ticks: u64, life_ticks: u64, fixed_dt: f64, frame_count: usize) -> u64 {
    debug_assert!(age_ticks < life_ticks && (1..=MAX_PARTICLE_FLIPBOOK_FRAMES).contains(&frame_count));
    match mode {
        ParticleFlipbookMode2D::OverLifetime { cycles } => age_ticks * u64::from(cycles) * frame_count as u64 / life_ticks,
        ParticleFlipbookMode2D::FixedFps { fps } => {
            let age_seconds = age_ticks as f64 * fixed_dt;
            (age_seconds * f64::from(fps) + FLIPBOOK_FPS_EPSILON).floor() as u64
        }
        ParticleFlipbookMode2D::Static => 0,
    }
}
