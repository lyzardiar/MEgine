//! Client-side prediction/reconciliation buffer and snapshot transform interpolation.

use std::collections::{HashMap, VecDeque};

use crate::protocol::{ClientInputFrame, NetId, NetTransformSample, ReplicatedEntityState, seq_gt, seq_le};

pub const DEFAULT_PREDICTION_CAPACITY: usize = 64;
pub const DEFAULT_SNAPSHOT_HISTORY: usize = 32;
pub const DEFAULT_MAX_EXTRAPOLATION_SECS: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PredictionEntry {
    pub input: ClientInputFrame,
    pub predicted_position: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReconciliationOutcome {
    pub corrected: bool,
    pub error: f32,
    pub authoritative_pos: [f32; 3],
    pub replay_inputs: Vec<ClientInputFrame>,
}

/// Bounded ring of unacknowledged client inputs paired with predicted positions.
#[derive(Clone, Debug)]
pub struct PredictionBuffer {
    entries: VecDeque<PredictionEntry>,
    max_capacity: usize,
}

impl Default for PredictionBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_PREDICTION_CAPACITY)
    }
}

impl PredictionBuffer {
    pub fn new(max_capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max_capacity: max_capacity.max(1),
        }
    }

    pub fn push(&mut self, input: ClientInputFrame, predicted_position: [f32; 3]) {
        if self.entries.len() >= self.max_capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(PredictionEntry {
            input,
            predicted_position,
        });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns up to the most recent `count` unacknowledged inputs in chronological order.
    pub fn recent_inputs(&self, count: usize) -> Vec<ClientInputFrame> {
        let skip = self.entries.len().saturating_sub(count);
        self.entries
            .iter()
            .skip(skip)
            .map(|entry| entry.input)
            .collect()
    }

    /// Discards acknowledged entries and reports whether unacked inputs must be replayed.
    pub fn reconcile(
        &mut self,
        last_processed_input: u32,
        authoritative_pos: [f32; 3],
        threshold: f32,
    ) -> ReconciliationOutcome {
        self.reconcile_inner(last_processed_input, authoritative_pos, None, threshold)
    }

    /// Reconciles against the matched prediction entry, or `current_pos` when the buffer is empty/evicted.
    pub fn reconcile_with_current(
        &mut self,
        last_processed_input: u32,
        authoritative_pos: [f32; 3],
        current_pos: [f32; 3],
        threshold: f32,
    ) -> ReconciliationOutcome {
        self.reconcile_inner(
            last_processed_input,
            authoritative_pos,
            Some(current_pos),
            threshold,
        )
    }

    fn reconcile_inner(
        &mut self,
        last_processed_input: u32,
        authoritative_pos: [f32; 3],
        fallback_pos: Option<[f32; 3]>,
        threshold: f32,
    ) -> ReconciliationOutcome {
        let mut matched_predicted = None;
        while let Some(front) = self.entries.front() {
            if seq_le(front.input.input_seq, last_processed_input) {
                let entry = self.entries.pop_front().expect("checked front");
                if entry.input.input_seq == last_processed_input {
                    matched_predicted = Some(entry.predicted_position);
                }
            } else {
                break;
            }
        }

        let Some(predicted_pos) = matched_predicted.or(fallback_pos) else {
            return ReconciliationOutcome {
                corrected: false,
                error: 0.0,
                authoritative_pos,
                replay_inputs: Vec::new(),
            };
        };

        let error = vec3_distance(authoritative_pos, predicted_pos);
        if error > threshold {
            let replay_inputs = self.entries.iter().map(|entry| entry.input).collect();
            ReconciliationOutcome {
                corrected: true,
                error,
                authoritative_pos,
                replay_inputs,
            }
        } else {
            ReconciliationOutcome {
                corrected: false,
                error,
                authoritative_pos,
                replay_inputs: Vec::new(),
            }
        }
    }
}

#[derive(Clone, Debug)]
struct TimedSnapshot {
    server_time: f64,
    server_tick: u32,
    transforms: HashMap<NetId, NetTransformSample>,
}

/// Time-ordered buffer of server snapshots supporting slerp interpolation and bounded extrapolation.
#[derive(Clone, Debug)]
pub struct SnapshotInterpolator {
    snapshots: VecDeque<TimedSnapshot>,
    recycled_map: Option<HashMap<NetId, NetTransformSample>>,
    anchor: Option<(u32, f64)>,
    max_history: usize,
}

impl Default for SnapshotInterpolator {
    fn default() -> Self {
        Self::new(DEFAULT_SNAPSHOT_HISTORY)
    }
}

impl SnapshotInterpolator {
    pub fn new(max_history: usize) -> Self {
        Self {
            snapshots: VecDeque::new(),
            recycled_map: None,
            anchor: None,
            max_history: max_history.max(1),
        }
    }

    pub fn push_snapshot(
        &mut self,
        server_tick: u32,
        tick_rate_hz: f32,
        states: &[ReplicatedEntityState],
    ) {
        let rate = f64::from(tick_rate_hz.max(1.0));
        let (anchor_tick, anchor_time) = match self.anchor {
            Some(anchor) => anchor,
            None => {
                let anchor = (server_tick, f64::from(server_tick) / rate);
                self.anchor = Some(anchor);
                anchor
            }
        };
        let delta_ticks = server_tick.wrapping_sub(anchor_tick) as i32;
        let server_time = anchor_time + f64::from(delta_ticks) / rate;

        if let Some(existing) = self
            .snapshots
            .iter_mut()
            .find(|snap| snap.server_tick == server_tick)
        {
            for state in states {
                if let Some(tf) = state.transform {
                    existing.transforms.insert(state.net_id, tf);
                }
            }
            return;
        }

        let mut transforms = self
            .recycled_map
            .take()
            .unwrap_or_else(|| HashMap::with_capacity(states.len()));
        transforms.clear();
        for state in states {
            if let Some(tf) = state.transform {
                transforms.insert(state.net_id, tf);
            }
        }

        let snap = TimedSnapshot {
            server_time,
            server_tick,
            transforms,
        };

        let insert_at = self
            .snapshots
            .iter()
            .position(|existing| seq_gt(existing.server_tick, server_tick));
        match insert_at {
            Some(idx) => self.snapshots.insert(idx, snap),
            None => {
                self.anchor = Some((server_tick, server_time));
                self.snapshots.push_back(snap);
            }
        }

        while self.snapshots.len() > self.max_history {
            if let Some(mut evicted) = self.snapshots.pop_front() {
                evicted.transforms.clear();
                self.recycled_map = Some(evicted.transforms);
            }
        }
    }

    pub fn latest_time(&self) -> Option<f64> {
        self.snapshots.back().map(|snap| snap.server_time)
    }

    pub fn latest_tick(&self) -> Option<u32> {
        self.snapshots.back().map(|snap| snap.server_tick)
    }

    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }

    pub fn clear(&mut self) {
        if let Some(mut evicted) = self.snapshots.pop_front() {
            evicted.transforms.clear();
            self.recycled_map = Some(evicted.transforms);
        }
        self.snapshots.clear();
        self.anchor = None;
    }

    pub fn sample(
        &self,
        net_id: NetId,
        render_time: f64,
        max_extrapolation_secs: f64,
    ) -> Option<NetTransformSample> {
        let earliest = self.snapshots.front()?;

        if render_time <= earliest.server_time
            && let Some(sample) = earliest.transforms.get(&net_id).copied()
        {
            return Some(sample);
        }

        let mut before: Option<(f64, NetTransformSample)> = None;
        let mut after: Option<(f64, NetTransformSample)> = None;
        for snap in &self.snapshots {
            if let Some(&sample) = snap.transforms.get(&net_id) {
                if snap.server_time <= render_time {
                    before = Some((snap.server_time, sample));
                } else {
                    after = Some((snap.server_time, sample));
                    break;
                }
            }
        }

        match (before, after) {
            (Some((t0, a)), Some((t1, b))) => {
                if render_time <= t0 {
                    return Some(a);
                }
                let span = (t1 - t0).max(1e-6);
                let alpha = ((render_time - t0) / span).clamp(0.0, 1.0) as f32;
                Some(interpolate_sample(a, b, alpha))
            }
            (Some((t0, a)), None) => {
                let dt = (render_time - t0).clamp(0.0, max_extrapolation_secs.max(0.0));
                Some(extrapolate_sample(a, dt as f32))
            }
            (None, Some((_, b))) => Some(b),
            (None, None) => None,
        }
    }
}

fn interpolate_sample(
    a: NetTransformSample,
    b: NetTransformSample,
    t: f32,
) -> NetTransformSample {
    NetTransformSample {
        position: lerp3(a.position, b.position, t),
        rotation: quat_slerp(a.rotation, b.rotation, t),
        scale: lerp3(a.scale, b.scale, t),
        linear_velocity: lerp3(a.linear_velocity, b.linear_velocity, t),
    }
}

fn extrapolate_sample(mut sample: NetTransformSample, dt: f32) -> NetTransformSample {
    sample.position[0] += sample.linear_velocity[0] * dt;
    sample.position[1] += sample.linear_velocity[1] * dt;
    sample.position[2] += sample.linear_velocity[2] * dt;
    sample
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn vec3_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq < 1e-12 || !len_sq.is_finite() {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = len_sq.sqrt().recip();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

/// Shortest-arc spherical linear interpolation between two quaternions `[x, y, z, w]`.
pub fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let qa = normalize_quat(a);
    let mut qb = normalize_quat(b);
    let mut dot = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
    if dot < 0.0 {
        qb = [-qb[0], -qb[1], -qb[2], -qb[3]];
        dot = -dot;
    }
    if dot > 0.9995 {
        return normalize_quat([
            qa[0] + (qb[0] - qa[0]) * t,
            qa[1] + (qb[1] - qa[1]) * t,
            qa[2] + (qb[2] - qa[2]) * t,
            qa[3] + (qb[3] - qa[3]) * t,
        ]);
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin().max(1e-6);
    let w0 = ((1.0 - t) * theta).sin() / sin_theta;
    let w1 = (t * theta).sin() / sin_theta;
    normalize_quat([
        qa[0] * w0 + qb[0] * w1,
        qa[1] * w0 + qb[1] * w1,
        qa[2] * w0 + qb[2] * w1,
        qa[3] * w0 + qb[3] * w1,
    ])
}
