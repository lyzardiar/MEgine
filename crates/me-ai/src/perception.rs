//! AI Perception solver (vision cone, peripheral sense, line of sight, hearing, memory decay).

use crate::blackboard::Blackboard;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const BB_HAS_TARGET: &str = "ai.has_target";
pub const BB_TARGET_ENTITY: &str = "ai.target_entity";
pub const BB_TARGET_POS: &str = "ai.target_pos";
pub const BB_AWARENESS: &str = "ai.awareness";
pub const BB_TARGET_VISIBLE: &str = "ai.target_visible";
pub const BB_LAST_NOISE_POS: &str = "ai.last_noise_pos";

/// Maximum number of perceived records retained per agent.
pub const MAX_PERCEIVED_RECORDS: usize = 32;

/// Configuration describing an AI agent's visual, auditory, and memory sensors.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(default)]
pub struct AiSenseConfig {
    pub vision_enabled: bool,
    pub vision_range: f32,
    pub vision_half_angle_deg: f32,
    pub peripheral_range: f32,
    pub eye_offset: [f32; 3],
    pub require_line_of_sight: bool,
    pub vision_gain_rate: f32,
    pub hearing_enabled: bool,
    pub hearing_range: f32,
    pub hearing_threshold: f32,
    pub memory_duration_secs: f32,
    pub awareness_decay_rate: f32,
    pub team_id: u32,
    pub detect_teams_mask: u32,
}

impl Default for AiSenseConfig {
    fn default() -> Self {
        Self {
            vision_enabled: true,
            vision_range: 18.0,
            vision_half_angle_deg: 55.0,
            peripheral_range: 3.5,
            eye_offset: [0.0, 1.6, 0.0],
            require_line_of_sight: true,
            vision_gain_rate: 1.5,
            hearing_enabled: true,
            hearing_range: 14.0,
            hearing_threshold: 0.15,
            memory_duration_secs: 6.0,
            awareness_decay_rate: 0.35,
            team_id: 1,
            detect_teams_mask: 1,
        }
    }
}

impl AiSenseConfig {
    /// Clamp invalid or non-finite parameters into safe solver ranges.
    pub fn sanitize(&mut self) {
        self.vision_range = finite_non_neg(self.vision_range, 18.0);
        self.vision_half_angle_deg = finite_non_neg(self.vision_half_angle_deg, 55.0).clamp(0.0, 180.0);
        self.peripheral_range = finite_non_neg(self.peripheral_range, 3.5);
        for c in &mut self.eye_offset {
            if !c.is_finite() {
                *c = 0.0;
            }
        }
        self.vision_gain_rate = finite_non_neg(self.vision_gain_rate, 1.5);
        self.hearing_range = finite_non_neg(self.hearing_range, 14.0);
        self.hearing_threshold = finite_non_neg(self.hearing_threshold, 0.15).clamp(0.0, 1.0);
        self.memory_duration_secs = finite_non_neg(self.memory_duration_secs, 6.0);
        self.awareness_decay_rate = finite_non_neg(self.awareness_decay_rate, 0.35);
    }
}

fn finite_non_neg(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { fallback }
}

/// Primary sense modality that most recently detected a target.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum StimulusKind {
    Visual,
    Auditory,
}

/// Potential stimulus source evaluated against an observer's sensors.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct StimulusCandidate {
    pub entity_id: u64,
    pub position: [f32; 3],
    pub team_id: u32,
    pub visible: bool,
    pub visibility_multiplier: f32,
    pub ambient_noise_radius: f32,
    pub ambient_noise_loudness: f32,
}

/// Transient auditory event emitted into the perception solver.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct NoiseEvent {
    pub source_entity_id: u64,
    pub position: [f32; 3],
    pub radius: f32,
    pub loudness: f32,
    pub team_id: u32,
}

/// Tracked memory record for a perceived entity.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct PerceivedRecord {
    pub target_id: u64,
    pub last_known_pos: [f32; 3],
    pub last_seen_time: f32,
    pub awareness: f32,
    pub currently_visible: bool,
    pub currently_heard: bool,
    pub stimulus_kind: StimulusKind,
}

/// Persistent perception state owned by an AI agent.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(default)]
pub struct AiPerceptionState {
    pub records: Vec<PerceivedRecord>,
    pub primary_target: Option<PerceivedRecord>,
    pub last_noise_pos: Option<[f32; 3]>,
    #[serde(default)]
    pub last_noise_age: f32,
}

impl AiPerceptionState {
    pub fn clear(&mut self) {
        self.records.clear();
        self.primary_target = None;
        self.last_noise_pos = None;
        self.last_noise_age = 0.0;
    }

    pub fn clear_last_noise(&mut self) {
        self.last_noise_pos = None;
        self.last_noise_age = 0.0;
    }
}

/// Advance an agent's perception state for a single simulation step.
///
/// `has_los(eye_pos, target_pos, target_entity_id)` is invoked lazily only after
/// a candidate passes team, visibility, range, and vision cone/peripheral checks.
#[allow(clippy::too_many_arguments)]
pub fn step_perception<F>(
    observer_pos: [f32; 3],
    observer_forward: [f32; 3],
    observer_entity_id: u64,
    config: &AiSenseConfig,
    candidates: &[StimulusCandidate],
    noises: &[NoiseEvent],
    mut has_los: F,
    dt: f32,
    elapsed_time: f32,
    state: &mut AiPerceptionState,
) where
    F: FnMut([f32; 3], [f32; 3], u64) -> bool,
{
    let mut cfg = *config;
    cfg.sanitize();
    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let now = if elapsed_time.is_finite() { elapsed_time } else { 0.0 };

    if !all_finite(observer_pos) {
        return;
    }

    let eye = [
        observer_pos[0] + cfg.eye_offset[0],
        observer_pos[1] + cfg.eye_offset[1],
        observer_pos[2] + cfg.eye_offset[2],
    ];
    if !all_finite(eye) {
        return;
    }
    let fwd = normalize_vec3(observer_forward);
    let cos_half_angle = cfg.vision_half_angle_deg.to_radians().cos();
    let peripheral_range_sq = cfg.peripheral_range * cfg.peripheral_range;
    let hearing_range_sq = cfg.hearing_range * cfg.hearing_range;
    let mut heard_this_step = false;

    for rec in &mut state.records {
        rec.currently_visible = false;
        rec.currently_heard = false;
    }

    for candidate in candidates {
        if (observer_entity_id != 0 && candidate.entity_id == observer_entity_id)
            || !team_matches(cfg.detect_teams_mask, candidate.team_id)
        {
            continue;
        }
        let check_vision = cfg.vision_enabled
            && candidate.visible
            && candidate.visibility_multiplier.is_finite()
            && candidate.visibility_multiplier > 0.0;
        let check_hearing = cfg.hearing_enabled
            && candidate.ambient_noise_radius.is_finite()
            && candidate.ambient_noise_loudness.is_finite()
            && candidate.ambient_noise_radius > 0.0
            && candidate.ambient_noise_loudness > 0.0;
        if (!check_vision && !check_hearing) || !all_finite(candidate.position) {
            continue;
        }
        let diff = sub_vec3(candidate.position, observer_pos);
        let dist_sq = dot_vec3(diff, diff);

        if check_vision {
            let vision_diff = sub_vec3(candidate.position, eye);
            let vision_dist_sq = dot_vec3(vision_diff, vision_diff);
            let eff_range = cfg.vision_range * candidate.visibility_multiplier;
            let in_peripheral = vision_dist_sq <= peripheral_range_sq;
            let in_cone = if !in_peripheral && vision_dist_sq <= eff_range * eff_range {
                if vision_dist_sq <= 1e-8 {
                    true
                } else if let Some(fwd) = fwd {
                    dot_vec3(fwd, vision_diff) >= cos_half_angle * vision_dist_sq.sqrt()
                } else {
                    false
                }
            } else {
                false
            };

            if (in_peripheral || in_cone)
                && (!cfg.require_line_of_sight || has_los(eye, candidate.position, candidate.entity_id))
            {
                let rec = get_or_insert_record(state, candidate.entity_id, candidate.position, now, StimulusKind::Visual);
                let gain = cfg.vision_gain_rate * dt;
                rec.awareness = (rec.awareness + gain).clamp(0.0, 1.0);
                rec.last_known_pos = candidate.position;
                rec.last_seen_time = now;
                rec.currently_visible = true;
                rec.stimulus_kind = StimulusKind::Visual;
            }
        }

        if check_hearing {
            heard_this_step |= evaluate_noise_sq(
                &cfg,
                hearing_range_sq,
                candidate.entity_id,
                candidate.position,
                dist_sq,
                candidate.ambient_noise_radius,
                candidate.ambient_noise_loudness,
                now,
                state,
            );
        }
    }

    if cfg.hearing_enabled {
        for noise in noises {
            if (observer_entity_id != 0 && noise.source_entity_id == observer_entity_id)
                || !team_matches(cfg.detect_teams_mask, noise.team_id)
                || !noise.radius.is_finite()
                || !noise.loudness.is_finite()
                || noise.radius <= 0.0
                || noise.loudness <= 0.0
                || !all_finite(noise.position)
            {
                continue;
            }
            let diff = sub_vec3(noise.position, observer_pos);
            let dist_sq = dot_vec3(diff, diff);
            heard_this_step |= evaluate_noise_sq(
                &cfg,
                hearing_range_sq,
                noise.source_entity_id,
                noise.position,
                dist_sq,
                noise.radius,
                noise.loudness,
                now,
                state,
            );
        }
    }

    for rec in &mut state.records {
        if !rec.currently_visible && !rec.currently_heard {
            rec.awareness = (rec.awareness - cfg.awareness_decay_rate * dt).max(0.0);
        }
    }

    state.records.retain(|rec| {
        rec.currently_visible
            || rec.currently_heard
            || (now - rec.last_seen_time <= cfg.memory_duration_secs && rec.awareness > 0.0)
    });

    if !heard_this_step && state.last_noise_pos.is_some() {
        if !state.last_noise_age.is_finite() || state.last_noise_age < 0.0 {
            state.last_noise_age = 0.0;
        }
        state.last_noise_age += dt;
        let has_auditory_record = state
            .records
            .iter()
            .any(|r| r.currently_heard || r.stimulus_kind == StimulusKind::Auditory);
        if !has_auditory_record && state.last_noise_age > cfg.memory_duration_secs {
            state.last_noise_pos = None;
            state.last_noise_age = 0.0;
        }
    }

    state.records.sort_by(|a, b| {
        b.currently_visible
            .cmp(&a.currently_visible)
            .then_with(|| b.awareness.partial_cmp(&a.awareness).unwrap_or(Ordering::Equal))
            .then_with(|| b.last_seen_time.partial_cmp(&a.last_seen_time).unwrap_or(Ordering::Equal))
            .then_with(|| a.target_id.cmp(&b.target_id))
    });
    state.records.truncate(MAX_PERCEIVED_RECORDS);
    state.primary_target = state.records.first().cloned();
}

/// Synchronize standard `ai.*` perception keys into a [`Blackboard`].
pub fn sync_perception_to_blackboard(state: &AiPerceptionState, bb: &mut Blackboard) {
    if let Some(target) = &state.primary_target {
        bb.set_bool(BB_HAS_TARGET, true);
        bb.set_entity_id(BB_TARGET_ENTITY, target.target_id);
        bb.set_vec3(BB_TARGET_POS, target.last_known_pos);
        bb.set_float(BB_AWARENESS, target.awareness);
        bb.set_bool(BB_TARGET_VISIBLE, target.currently_visible);
    } else {
        bb.set_bool(BB_HAS_TARGET, false);
        bb.remove(BB_TARGET_ENTITY);
        bb.remove(BB_TARGET_POS);
        bb.set_float(BB_AWARENESS, 0.0);
        bb.set_bool(BB_TARGET_VISIBLE, false);
    }

    if let Some(noise_pos) = state.last_noise_pos {
        bb.set_vec3(BB_LAST_NOISE_POS, noise_pos);
    } else {
        bb.remove(BB_LAST_NOISE_POS);
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_noise_sq(
    cfg: &AiSenseConfig,
    hearing_range_sq: f32,
    source_entity_id: u64,
    position: [f32; 3],
    dist_sq: f32,
    radius: f32,
    loudness: f32,
    now: f32,
    state: &mut AiPerceptionState,
) -> bool {
    if radius <= 0.0 || loudness <= 0.0 || dist_sq > hearing_range_sq || dist_sq > radius * radius {
        return false;
    }
    let dist = dist_sq.sqrt();
    let strength = loudness * (1.0 - dist / radius);
    if strength < cfg.hearing_threshold {
        return false;
    }

    state.last_noise_pos = Some(position);
    state.last_noise_age = 0.0;
    if source_entity_id != 0 {
        let rec = get_or_insert_record(state, source_entity_id, position, now, StimulusKind::Auditory);
        rec.currently_heard = true;
        rec.awareness = rec.awareness.max(strength.clamp(0.0, 1.0));
        if !rec.currently_visible {
            rec.last_known_pos = position;
            rec.last_seen_time = now;
            rec.stimulus_kind = StimulusKind::Auditory;
        }
    }
    true
}

fn get_or_insert_record<'a>(
    state: &'a mut AiPerceptionState,
    target_id: u64,
    position: [f32; 3],
    now: f32,
    kind: StimulusKind,
) -> &'a mut PerceivedRecord {
    if let Some(idx) = state.records.iter().position(|r| r.target_id == target_id) {
        return &mut state.records[idx];
    }
    state.records.push(PerceivedRecord {
        target_id,
        last_known_pos: position,
        last_seen_time: now,
        awareness: 0.0,
        currently_visible: false,
        currently_heard: false,
        stimulus_kind: kind,
    });
    state.records.last_mut().expect("just pushed record")
}

fn team_matches(detect_teams_mask: u32, target_team_id: u32) -> bool {
    target_team_id < 32 && (detect_teams_mask & (1u32 << target_team_id)) != 0
}

fn all_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sub_vec3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot_vec3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize_vec3(v: [f32; 3]) -> Option<[f32; 3]> {
    if !all_finite(v) {
        return None;
    }
    let len_sq = dot_vec3(v, v);
    if len_sq <= 1e-8 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}
