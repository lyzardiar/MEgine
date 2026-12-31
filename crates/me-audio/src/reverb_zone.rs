//! 3D spatial audio reverb zone definitions, presets, and deterministic blending solver.

use crate::{AudioError, MixerReverbDef};
use serde::{Deserialize, Serialize};

pub const MIN_REVERB_ZONE_DECAY_SECONDS: f32 = 0.05;
pub const MAX_REVERB_ZONE_DECAY_SECONDS: f32 = 20.0;

/// Calibrated acoustic presets for 3D reverb zones.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ReverbZonePreset {
    #[default]
    Generic,
    Room,
    Hall,
    Cave,
    Arena,
    Underwater,
    Custom,
}

impl ReverbZonePreset {
    pub const ALL: [Self; 7] = [
        Self::Generic,
        Self::Room,
        Self::Hall,
        Self::Cave,
        Self::Arena,
        Self::Underwater,
        Self::Custom,
    ];

    /// Calibrated `(decay_seconds, wet)` parameters for this preset.
    pub const fn params(self) -> (f32, f32) {
        match self {
            Self::Generic => (1.2, 0.25),
            Self::Room => (0.6, 0.22),
            Self::Hall => (2.4, 0.45),
            Self::Cave => (4.2, 0.62),
            Self::Arena => (3.5, 0.50),
            Self::Underwater => (2.8, 0.78),
            Self::Custom => (1.2, 0.25),
        }
    }
}

/// Authored 3D spherical reverb zone evaluated against the active listener position.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioReverbZoneDef {
    pub id: u64,
    pub enabled: bool,
    pub position: [f32; 3],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub priority: i32,
    pub preset: ReverbZonePreset,
    pub decay_seconds: f32,
    pub wet: f32,
}

pub type AudioReverbZone = AudioReverbZoneDef;

impl Default for AudioReverbZoneDef {
    fn default() -> Self {
        let (decay_seconds, wet) = ReverbZonePreset::Generic.params();
        Self {
            id: 0,
            enabled: true,
            position: [0.0; 3],
            inner_radius: 2.0,
            outer_radius: 10.0,
            priority: 0,
            preset: ReverbZonePreset::Generic,
            decay_seconds,
            wet,
        }
    }
}

impl AudioReverbZoneDef {
    pub fn from_preset(
        id: u64,
        position: [f32; 3],
        inner_radius: f32,
        outer_radius: f32,
        priority: i32,
        preset: ReverbZonePreset,
    ) -> Self {
        let (decay_seconds, wet) = preset.params();
        Self { id, enabled: true, position, inner_radius, outer_radius, priority, preset, decay_seconds, wet }
    }

    pub fn effective_params(&self) -> (f32, f32) {
        if self.preset == ReverbZonePreset::Custom { (self.decay_seconds, self.wet) } else { self.preset.params() }
    }

    pub fn validate(&self) -> Result<(), AudioError> {
        if !self.position.iter().all(|v| v.is_finite()) {
            return Err(AudioError::InvalidMixer("reverb zone position must be finite".into()));
        }
        if !self.inner_radius.is_finite() || !self.outer_radius.is_finite()
            || self.inner_radius < 0.0 || self.outer_radius < self.inner_radius
        {
            return Err(AudioError::InvalidMixer("reverb zone requires 0.0 <= inner_radius <= outer_radius".into()));
        }
        if !self.wet.is_finite() || !(0.0..=1.0).contains(&self.wet) {
            return Err(AudioError::InvalidMixer("reverb zone wet must be in 0.0..=1.0".into()));
        }
        if !self.decay_seconds.is_finite()
            || !(MIN_REVERB_ZONE_DECAY_SECONDS..=MAX_REVERB_ZONE_DECAY_SECONDS).contains(&self.decay_seconds)
        {
            return Err(AudioError::InvalidMixer("reverb zone decay_seconds must be in 0.05..=20.0".into()));
        }
        Ok(())
    }

    /// Spatial falloff weight in `0.0..=1.0`: `1.0` inside `inner_radius`, linear fade to `0.0` at `outer_radius`.
    pub fn weight_at(&self, listener_pos: [f32; 3]) -> f32 {
        if !self.enabled
            || !listener_pos.iter().all(|v| v.is_finite())
            || !self.position.iter().all(|v| v.is_finite())
            || !self.inner_radius.is_finite()
            || !self.outer_radius.is_finite()
            || self.inner_radius < 0.0
            || self.outer_radius < self.inner_radius
            || self.outer_radius <= 0.0
        {
            return 0.0;
        }
        let dx = listener_pos[0] - self.position[0];
        let dy = listener_pos[1] - self.position[1];
        let dz = listener_pos[2] - self.position[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        if distance <= self.inner_radius {
            1.0
        } else if distance >= self.outer_radius {
            0.0
        } else {
            let span = self.outer_radius - self.inner_radius;
            if span <= 0.0 { 0.0 } else { (1.0 - (distance - self.inner_radius) / span).clamp(0.0, 1.0) }
        }
    }
}

/// Deterministic blended spatial reverb parameters for the active listener position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedReverbZone {
    pub wet: f32,
    pub decay_seconds: f32,
    pub active_zone_count: usize,
    pub dominant_priority: Option<i32>,
    pub dominant_zone_id: Option<u64>,
}

impl Default for ResolvedReverbZone {
    fn default() -> Self {
        Self {
            wet: 0.0,
            decay_seconds: ReverbZonePreset::Generic.params().0,
            active_zone_count: 0,
            dominant_priority: None,
            dominant_zone_id: None,
        }
    }
}

impl ResolvedReverbZone {
    /// Convert resolved spatial parameters into a validated `MixerReverbDef` insert target.
    pub fn as_mixer_reverb(&self, bypass: bool) -> MixerReverbDef {
        let wet = if self.wet.is_finite() { self.wet.clamp(0.0, 1.0) } else { 0.0 };
        let decay_seconds = if self.decay_seconds.is_finite() {
            self.decay_seconds.clamp(MixerReverbDef::DECAY_SECONDS.0 as f32, MixerReverbDef::DECAY_SECONDS.1 as f32)
        } else {
            MixerReverbDef::default().decay_seconds
        };
        MixerReverbDef { bypass, wet, decay_seconds }
    }
}

/// Evaluate all active reverb zones deterministically for `listener_pos`.
///
/// Highest-priority active zones take precedence. Overlapping equal-priority zones blend
/// `decay_seconds` and `wet` by normalized weights; `wet` scales by the maximum active weight
/// so a single zone fades smoothly from `0.0` at `outer_radius` to `zone.wet` at `inner_radius`.
pub fn evaluate_reverb_zones(listener_pos: [f32; 3], zones: &[AudioReverbZoneDef]) -> ResolvedReverbZone {
    let mut best_priority: Option<i32> = None;
    let mut weight_sum = 0.0_f64;
    let mut wet_sum = 0.0_f64;
    let mut decay_sum = 0.0_f64;
    let mut max_weight = 0.0_f32;
    let mut active_zone_count = 0_usize;
    let mut dominant: Option<(f32, u64)> = None;

    for zone in zones {
        let weight = zone.weight_at(listener_pos);
        if weight <= 0.0 { continue; }
        let (decay, wet) = zone.effective_params();
        if !decay.is_finite() || !wet.is_finite() { continue; }
        let decay = decay.clamp(MIN_REVERB_ZONE_DECAY_SECONDS, MAX_REVERB_ZONE_DECAY_SECONDS);
        let wet = wet.clamp(0.0, 1.0);

        match best_priority {
            Some(priority) if zone.priority < priority => continue,
            Some(priority) if zone.priority > priority => {
                best_priority = Some(zone.priority);
                weight_sum = 0.0;
                wet_sum = 0.0;
                decay_sum = 0.0;
                max_weight = 0.0;
                active_zone_count = 0;
                dominant = None;
            }
            None => best_priority = Some(zone.priority),
            Some(_) => {}
        }

        let w = f64::from(weight);
        weight_sum += w;
        wet_sum += f64::from(wet) * w;
        decay_sum += f64::from(decay) * w;
        max_weight = max_weight.max(weight);
        active_zone_count += 1;
        let is_better = dominant.is_none_or(|(best_w, best_id)| weight > best_w || (weight == best_w && zone.id < best_id));
        if is_better { dominant = Some((weight, zone.id)); }
    }

    if active_zone_count == 0 || weight_sum <= 0.0 {
        return ResolvedReverbZone::default();
    }

    let blended_wet = (wet_sum / weight_sum) as f32;
    let decay_seconds = (decay_sum / weight_sum) as f32;
    ResolvedReverbZone {
        wet: (blended_wet * max_weight).clamp(0.0, 1.0),
        decay_seconds: decay_seconds.clamp(MIN_REVERB_ZONE_DECAY_SECONDS, MAX_REVERB_ZONE_DECAY_SECONDS),
        active_zone_count,
        dominant_priority: best_priority,
        dominant_zone_id: dominant.map(|(_, id)| id),
    }
}
