//! Time-sliced scheduling state machine and pure math helpers for realtime reflection probes.

use std::ops::Range;
use me_ecs::Entity;
use super::{
    ExtractedReflectionProbe, MAX_REFLECTION_PROBES, ReflectionProbeMode,
    ReflectionProbeRefreshMode, ReflectionProbeTimeSlicing,
};

pub(crate) const PROBE_FACE_COUNT: u8 = 6;
pub(crate) const PROBE_PREFILTER_MIPS: u8 = 8;

/// Phase of an in-flight GPU reflection probe capture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProbeUpdatePhase {
    /// Capturing cubemap faces starting at the given face index (`0..6`).
    Faces(u8),
    /// Prefiltering equirectangular mip chain starting at the given mip level (`0..8`).
    Prefilter(u8),
    /// All faces and mips are rendered and ready to copy-commit into the resident atlas.
    ReadyToCommit,
}

/// Active GPU capture job tracked across frames by `RealtimeProbeScheduler`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveProbeJob {
    pub slot: usize,
    pub entity: Entity,
    pub position: [f32; 3],
    pub radius: f32,
    pub resolution: u32,
    pub near: f32,
    pub far: f32,
    pub time_slicing: ReflectionProbeTimeSlicing,
    pub phase: ProbeUpdatePhase,
}

/// Summary telemetry for realtime reflection probe scheduling.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RealtimeProbeStats {
    pub active_realtime_count: usize,
    pub pending_queue_len: usize,
    pub active_phase: Option<ProbeUpdatePhase>,
    pub total_commits: u64,
}

/// Commands the scheduler asks the GPU backend to execute during a single frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProbeStepPlan {
    pub job: ActiveProbeJob,
    pub faces: Range<u8>,
    pub prefilter_mips: Range<u8>,
    pub commit: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ProbeKey {
    entity_bits: u64,
    pos_bits: [u32; 3],
    radius_bits: u32,
    resolution: u32,
    near_clip_bits: u32,
    far_clip_bits: u32,
}

impl ProbeKey {
    fn from_extracted(item: &ExtractedReflectionProbe) -> Self {
        Self {
            entity_bits: item.entity.to_bits(),
            pos_bits: item.position.map(f32::to_bits),
            radius_bits: item.probe.radius.to_bits(),
            resolution: item.probe.resolution,
            near_clip_bits: item.probe.near_clip.to_bits(),
            far_clip_bits: item.probe.far_clip.to_bits(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SlotState {
    dirty: bool,
    requested: bool,
    last_key: Option<ProbeKey>,
    importance: i32,
    latest: Option<ExtractedReflectionProbe>,
    committed_bounds: Option<[f32; 4]>,
}

/// Pure CPU scheduler controlling refresh triggers, priority ordering, and time-slicing.
#[derive(Clone, Debug)]
pub struct RealtimeProbeScheduler {
    slots: [SlotState; MAX_REFLECTION_PROBES],
    active: Option<ActiveProbeJob>,
    total_commits: u64,
    pending_entity_requests: Vec<Entity>,
    pending_slot_requests: [bool; MAX_REFLECTION_PROBES],
}

impl Default for RealtimeProbeScheduler {
    fn default() -> Self {
        Self {
            slots: [SlotState::default(); MAX_REFLECTION_PROBES],
            active: None,
            total_commits: 0,
            pending_entity_requests: Vec::new(),
            pending_slot_requests: [false; MAX_REFLECTION_PROBES],
        }
    }
}

impl RealtimeProbeScheduler {
    /// Request an explicit re-render for the probe attached to `entity` (used by `ViaScripting` or manual refresh).
    pub fn request_entity(&mut self, entity: Entity) {
        let mut matched = false;
        for slot in &mut self.slots {
            if slot.latest.is_some_and(|p| p.entity == entity) {
                slot.dirty = true;
                slot.requested = true;
                matched = true;
            }
        }
        if !matched && !self.pending_entity_requests.contains(&entity) {
            self.pending_entity_requests.push(entity);
        }
    }

    /// Request an explicit re-render for the probe assigned to `slot`.
    pub fn request_slot(&mut self, slot_index: usize) {
        if slot_index >= MAX_REFLECTION_PROBES {
            return;
        }
        let slot = &mut self.slots[slot_index];
        slot.requested = true;
        if slot.latest.is_some() {
            slot.dirty = true;
        } else {
            self.pending_slot_requests[slot_index] = true;
        }
    }

    /// Clear scheduler state (e.g. on scene switch or asset reset).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Current committed sphere bounds per slot, if any realtime probe has committed into that slot.
    pub fn committed_bounds(&self, slot_index: usize) -> Option<[f32; 4]> {
        self.slots.get(slot_index).and_then(|s| s.committed_bounds)
    }

    /// Record that a slot has committed into the GPU atlas with the given sphere bounds.
    pub fn mark_committed(&mut self, slot_index: usize, bounds: [f32; 4]) {
        if let Some(slot) = self.slots.get_mut(slot_index) {
            slot.committed_bounds = Some(bounds);
        }
    }

    /// Abort any in-flight capture job and requeue its slot for capture from face 0.
    pub(crate) fn abort_active(&mut self) -> Option<ActiveProbeJob> {
        let job = self.active.take()?;
        if let Some(slot) = self.slots.get_mut(job.slot) {
            slot.dirty = true;
        }
        Some(job)
    }

    /// Reconcile extracted scene probes against tracked slot states.
    /// Returns authored slot indices whose previously committed realtime reflections must be cleared.
    pub fn reconcile(&mut self, extracted: &[ExtractedReflectionProbe]) -> Vec<usize> {
        let mut seen = [false; MAX_REFLECTION_PROBES];
        let mut cleared = Vec::new();

        for item in extracted {
            if !item.probe.enabled || item.probe.mode != ReflectionProbeMode::Realtime {
                continue;
            }
            let normalized = item.probe.normalized();
            let slot_idx = normalized.slot as usize;
            if seen[slot_idx] {
                // `extracted` is sorted by (-importance, slot, entity); first entry wins per slot.
                continue;
            }
            seen[slot_idx] = true;
            let normalized_item = ExtractedReflectionProbe { probe: normalized, ..*item };
            let key = ProbeKey::from_extracted(&normalized_item);
            if self.active.as_ref().is_some_and(|job| job.slot == slot_idx && job.entity != item.entity) {
                self.active = None;
            }
            let active_for_slot = self.active.as_ref().is_some_and(|j| j.slot == slot_idx);
            let slot = &mut self.slots[slot_idx];
            slot.importance = normalized.importance;
            slot.latest = Some(normalized_item);

            if self.pending_slot_requests[slot_idx] {
                self.pending_slot_requests[slot_idx] = false;
                slot.dirty = true;
                slot.requested = true;
            }
            if let Some(pos) = self.pending_entity_requests.iter().position(|&e| e == item.entity) {
                self.pending_entity_requests.remove(pos);
                slot.dirty = true;
                slot.requested = true;
            }

            match normalized.refresh_mode {
                ReflectionProbeRefreshMode::OnAwake => {
                    if slot.last_key != Some(key) && !active_for_slot {
                        slot.dirty = true;
                    }
                }
                ReflectionProbeRefreshMode::EveryFrame => {
                    if !active_for_slot {
                        slot.dirty = true;
                    }
                }
                ReflectionProbeRefreshMode::ViaScripting => {
                    // Explicit requests only.
                }
            }
        }

        for (idx, was_seen) in seen.iter().enumerate() {
            if !was_seen {
                if self.active.as_ref().is_some_and(|job| job.slot == idx) {
                    self.active = None;
                }
                let slot = &mut self.slots[idx];
                slot.latest = None;
                slot.dirty = false;
                slot.requested = false;
                slot.last_key = None;
                if slot.committed_bounds.take().is_some() {
                    cleared.push(idx);
                }
            }
        }
        cleared
    }

    /// Advance the scheduler by one frame and return the GPU work to execute, if any.
    #[cfg(test)]
    pub(crate) fn step(&mut self, extracted: &[ExtractedReflectionProbe]) -> Option<ProbeStepPlan> {
        self.step_with_cleared(extracted).0
    }

    /// Advance the scheduler by one frame, returning both any GPU work and cleared realtime slots.
    pub(crate) fn step_with_cleared(&mut self, extracted: &[ExtractedReflectionProbe]) -> (Option<ProbeStepPlan>, Vec<usize>) {
        let cleared = self.reconcile(extracted);

        if self.active.is_none() {
            let best_slot = (0..MAX_REFLECTION_PROBES)
                .filter(|&i| self.slots[i].dirty && self.slots[i].latest.is_some())
                .max_by_key(|&i| (self.slots[i].requested, self.slots[i].importance, std::cmp::Reverse(i)));
            if let Some(slot_idx) = best_slot {
                let slot = &mut self.slots[slot_idx];
                let item = slot.latest.expect("filtered by is_some");
                slot.dirty = false;
                slot.requested = false;
                slot.last_key = Some(ProbeKey::from_extracted(&item));
                self.active = Some(ActiveProbeJob {
                    slot: slot_idx,
                    entity: item.entity,
                    position: item.position,
                    radius: item.probe.radius,
                    resolution: item.probe.resolution,
                    near: item.probe.near_clip,
                    far: item.probe.far_clip,
                    time_slicing: item.probe.time_slicing,
                    phase: ProbeUpdatePhase::Faces(0),
                });
            }
        }

        let Some(job) = self.active else {
            return (None, cleared);
        };
        let plan = match job.time_slicing {
            ReflectionProbeTimeSlicing::NoTimeSlicing => {
                self.active = None;
                self.total_commits = self.total_commits.wrapping_add(1);
                ProbeStepPlan {
                    job,
                    faces: 0..PROBE_FACE_COUNT,
                    prefilter_mips: 0..PROBE_PREFILTER_MIPS,
                    commit: true,
                }
            }
            ReflectionProbeTimeSlicing::AllFacesAtOnce => match job.phase {
                ProbeUpdatePhase::Faces(_) => {
                    if let Some(active) = &mut self.active {
                        active.phase = ProbeUpdatePhase::Prefilter(0);
                    }
                    ProbeStepPlan {
                        job,
                        faces: 0..PROBE_FACE_COUNT,
                        prefilter_mips: 0..0,
                        commit: false,
                    }
                }
                ProbeUpdatePhase::Prefilter(_) => {
                    self.active = None;
                    self.total_commits = self.total_commits.wrapping_add(1);
                    ProbeStepPlan {
                        job,
                        faces: 0..0,
                        prefilter_mips: 0..PROBE_PREFILTER_MIPS,
                        commit: true,
                    }
                }
                ProbeUpdatePhase::ReadyToCommit => {
                    self.active = None;
                    self.total_commits = self.total_commits.wrapping_add(1);
                    ProbeStepPlan {
                        job,
                        faces: 0..0,
                        prefilter_mips: 0..0,
                        commit: true,
                    }
                }
            },
            ReflectionProbeTimeSlicing::IndividualFaces => match job.phase {
                ProbeUpdatePhase::Faces(face) if face < PROBE_FACE_COUNT => {
                    let next = face + 1;
                    if let Some(active) = &mut self.active {
                        active.phase = if next < PROBE_FACE_COUNT {
                            ProbeUpdatePhase::Faces(next)
                        } else {
                            ProbeUpdatePhase::Prefilter(0)
                        };
                    }
                    ProbeStepPlan {
                        job,
                        faces: face..next,
                        prefilter_mips: 0..0,
                        commit: false,
                    }
                }
                ProbeUpdatePhase::Faces(_) | ProbeUpdatePhase::Prefilter(0..=3) => {
                    if let Some(active) = &mut self.active {
                        active.phase = ProbeUpdatePhase::Prefilter(4);
                    }
                    ProbeStepPlan {
                        job,
                        faces: 0..0,
                        prefilter_mips: 0..4,
                        commit: false,
                    }
                }
                ProbeUpdatePhase::Prefilter(_) => {
                    self.active = None;
                    self.total_commits = self.total_commits.wrapping_add(1);
                    ProbeStepPlan {
                        job,
                        faces: 0..0,
                        prefilter_mips: 4..PROBE_PREFILTER_MIPS,
                        commit: true,
                    }
                }
                ProbeUpdatePhase::ReadyToCommit => {
                    self.active = None;
                    self.total_commits = self.total_commits.wrapping_add(1);
                    ProbeStepPlan {
                        job,
                        faces: 0..0,
                        prefilter_mips: 0..0,
                        commit: true,
                    }
                }
            },
        };

        if plan.commit {
            let [x, y, z] = plan.job.position;
            self.mark_committed(plan.job.slot, [x, y, z, plan.job.radius]);
        }
        (Some(plan), cleared)
    }

    /// Snapshot scheduler statistics.
    pub fn stats(&self) -> RealtimeProbeStats {
        let active_realtime_count = self.slots.iter().filter(|s| s.latest.is_some()).count();
        let pending_queue_len = self.slots.iter().filter(|s| s.dirty && s.latest.is_some()).count();
        RealtimeProbeStats {
            active_realtime_count,
            pending_queue_len,
            active_phase: self.active.map(|j| j.phase),
            total_commits: self.total_commits,
        }
    }

    /// Compute GPU `reflection_probe_boxes_min` / `reflection_probe_boxes_max` arrays indexed by authored slot.
    pub fn probe_boxes(&self, extracted: &[ExtractedReflectionProbe]) -> ([[f32; 4]; MAX_REFLECTION_PROBES], [[f32; 4]; MAX_REFLECTION_PROBES]) {
        let identity = std::array::from_fn(|i| Some(i as u8));
        self.probe_boxes_for_bands(extracted, &identity)
    }

    /// Compute GPU `reflection_probe_boxes_min` / `reflection_probe_boxes_max` arrays mapped to resident atlas bands.
    pub fn probe_boxes_for_bands(
        &self,
        extracted: &[ExtractedReflectionProbe],
        band_for_slot: &[Option<u8>; MAX_REFLECTION_PROBES],
    ) -> ([[f32; 4]; MAX_REFLECTION_PROBES], [[f32; 4]; MAX_REFLECTION_PROBES]) {
        let mut mins = [[0.0; 4]; MAX_REFLECTION_PROBES];
        let mut maxs = [[0.0; 4]; MAX_REFLECTION_PROBES];
        let mut seen = [false; MAX_REFLECTION_PROBES];
        for item in extracted {
            if !item.probe.enabled {
                continue;
            }
            let normalized = item.probe.normalized();
            let slot = normalized.slot as usize;
            if seen[slot] {
                continue;
            }
            seen[slot] = true;
            if normalized.box_projection
                && let Some(band) = band_for_slot[slot].map(usize::from)
                && band < MAX_REFLECTION_PROBES
            {
                let (bmin, bmax) = normalized.box_bounds(item.position);
                mins[band] = bmin;
                maxs[band] = bmax;
            }
        }
        (mins, maxs)
    }
}

/// Resolve the destination atlas band for an authored `slot`, returning `(band, new_count, grew)`.
pub(crate) fn resolve_slot_band(
    band_for_slot: &[Option<u8>; MAX_REFLECTION_PROBES],
    count: u32,
    slot: usize,
) -> Option<(u32, u32, bool)> {
    if slot >= MAX_REFLECTION_PROBES {
        return None;
    }
    if let Some(band) = band_for_slot[slot] {
        let band = u32::from(band);
        return (band < count).then_some((band, count, false));
    }
    ((count as usize) < MAX_REFLECTION_PROBES).then_some((count, count + 1, true))
}

/// CPU mirror of `pbr_forward.wgsl::box_project_reflection` for validation and unit tests.
pub fn project_reflection_box(pos: [f32; 3], r: [f32; 3], probe_pos: [f32; 3], bmin: [f32; 3], bmax: [f32; 3]) -> [f32; 3] {
    let mut t_min = f32::INFINITY;
    for i in 0..3 {
        let d = if r[i].abs() < 1e-6 {
            if r[i] >= 0.0 { 1e-6 } else { -1e-6 }
        } else {
            r[i]
        };
        let inv = 1.0 / d;
        let t0 = (bmin[i] - pos[i]) * inv;
        let t1 = (bmax[i] - pos[i]) * inv;
        t_min = t_min.min(t0.max(t1));
    }
    if t_min <= 0.0 {
        return r;
    }
    let corrected = [
        pos[0] + r[0] * t_min - probe_pos[0],
        pos[1] + r[1] * t_min - probe_pos[1],
        pos[2] + r[2] * t_min - probe_pos[2],
    ];
    let len = (corrected[0] * corrected[0] + corrected[1] * corrected[1] + corrected[2] * corrected[2]).sqrt();
    if len <= 1e-5 {
        return r;
    }
    [corrected[0] / len, corrected[1] / len, corrected[2] / len]
}

/// CPU mirror of `pbr_forward.wgsl::probe_box_weight` for validation and unit tests.
pub fn probe_box_weight(pos: [f32; 3], bmin: [f32; 3], bmax: [f32; 3], blend_distance: f32) -> f32 {
    let mut edge_dist = f32::INFINITY;
    for i in 0..3 {
        let half_ext = (bmax[i] - bmin[i]) * 0.5;
        let center = (bmax[i] + bmin[i]) * 0.5;
        edge_dist = edge_dist.min(half_ext - (pos[i] - center).abs());
    }
    if edge_dist <= 0.0 {
        return 0.0;
    }
    if blend_distance <= 1e-4 {
        return 1.0;
    }
    let t = (edge_dist / blend_distance).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
