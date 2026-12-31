//! Lock-free, zero-allocation parallel send/return bus accumulation and DAG track ordering.

use crate::{AudioBus, Frame, MixerGroupId, headless_backend::MIX_BLOCK, mixer_insert::{InsertBoundary, InsertRamp, transition_frames}};
use me_project::audio_mixer::{AudioMixerAsset, MAX_MIXER_GROUPS, MAX_MIXER_SENDS_PER_GROUP};
use std::collections::{BTreeMap, BTreeSet};

const SEND_RING_LEN: usize = MIX_BLOCK * 4;

/// Fixed-capacity ring accumulator attached to each group targeted by at least one send.
/// Uses sample clock timestamps so multiple sources sum cleanly without audio-thread allocations.
pub(crate) struct SendBusAccumulator {
    samples: [Frame; SEND_RING_LEN],
    stamps: [u64; SEND_RING_LEN],
    boundary: InsertBoundary,
}

impl Default for SendBusAccumulator {
    fn default() -> Self {
        Self { samples: [Frame::ZERO; SEND_RING_LEN], stamps: [u64::MAX; SEND_RING_LEN], boundary: InsertBoundary::default() }
    }
}

impl SendBusAccumulator {
    pub fn write(&mut self, start_clock: u64, frames: &[Frame], gain: f32, boundary: InsertBoundary) {
        if self.boundary != boundary {
            self.stamps.fill(u64::MAX);
            self.boundary = boundary;
        }
        for (offset, &frame) in frames.iter().enumerate() {
            let stamp = start_clock + offset as u64;
            let idx = stamp as usize % SEND_RING_LEN;
            let scaled = if gain == 0.0 { Frame::ZERO } else if gain == 1.0 { frame } else { frame * gain };
            if self.stamps[idx] == stamp {
                self.samples[idx] += scaled;
            } else {
                self.samples[idx] = scaled;
                self.stamps[idx] = stamp;
            }
        }
    }

    pub fn write_ramped(&mut self, start_clock: u64, frames: &[Frame], ramp: &mut InsertRamp, duration: u32, boundary: InsertBoundary) {
        if self.boundary != boundary {
            self.stamps.fill(u64::MAX);
            self.boundary = boundary;
        }
        for (offset, &frame) in frames.iter().enumerate() {
            let gain = ramp.value(duration);
            ramp.advance();
            let stamp = start_clock + offset as u64;
            let idx = stamp as usize % SEND_RING_LEN;
            let scaled = if gain == 0.0 { Frame::ZERO } else if gain == 1.0 { frame } else { frame * gain };
            if self.stamps[idx] == stamp {
                self.samples[idx] += scaled;
            } else {
                self.samples[idx] = scaled;
                self.stamps[idx] = stamp;
            }
        }
    }

    pub fn mix_into(&self, start_clock: u64, frames: &mut [Frame], boundary: InsertBoundary) {
        if self.boundary != boundary { return; }
        for (offset, frame) in frames.iter_mut().enumerate() {
            let stamp = start_clock + offset as u64;
            let idx = stamp as usize % SEND_RING_LEN;
            if self.stamps[idx] == stamp { *frame += self.samples[idx]; }
        }
    }
}

#[derive(Clone, Copy)]
struct SendEntry {
    target_slot: usize,
    pre_fader: bool,
    delay: u64,
    ramp: InsertRamp,
}

/// Per-source send taps holding smoothed levels and statically determined cross-track delays.
pub(crate) struct GroupSends {
    entries: Vec<SendEntry>,
    serial: u64,
    duration: u32,
}

impl GroupSends {
    pub fn new(defs: &[(usize, bool, u64, f32)], sample_rate: u32) -> Option<Self> {
        if defs.is_empty() { return None; }
        let entries = defs.iter().map(|&(target_slot, pre_fader, delay, level)| SendEntry {
            target_slot,
            pre_fader,
            delay,
            ramp: InsertRamp::steady(level),
        }).collect();
        Some(Self { entries, serial: 0, duration: transition_frames(sample_rate) })
    }

    pub fn change_sample_rate(&mut self, sample_rate: u32) {
        self.duration = transition_frames(sample_rate);
    }

    pub fn apply_command(&mut self, command: Option<(u64, [f32; MAX_MIXER_SENDS_PER_GROUP])>) {
        let Some((serial, levels)) = command else { return; };
        if serial <= self.serial { return; }
        self.serial = serial;
        for (idx, entry) in self.entries.iter_mut().enumerate() {
            entry.ramp.retarget(levels[idx], self.duration);
        }
    }

    pub fn tap(
        &mut self,
        pre_fader: bool,
        frames: &[Frame],
        buses: &mut [Option<Box<SendBusAccumulator>>; MAX_MIXER_GROUPS],
        start_clock: u64,
        boundary: InsertBoundary,
        muted_by_editor: bool,
    ) {
        for entry in &mut self.entries {
            if entry.pre_fader != pre_fader { continue; }
            if muted_by_editor {
                entry.ramp.advance_by(frames.len());
                continue;
            }
            let Some(bus) = buses[entry.target_slot].as_mut() else {
                entry.ramp.advance_by(frames.len());
                continue;
            };
            let target_clock = start_clock + entry.delay;
            if entry.ramp.is_finished() {
                bus.write(target_clock, frames, entry.ramp.target, boundary);
            } else {
                bus.write_ramped(target_clock, frames, &mut entry.ramp, self.duration, boundary);
            }
        }
    }
}

/// Deterministic track creation order (parents before children) plus per-send delay table.
///
/// Built-in sibling order (`Music`, `Sfx`, `Ui`) is always preserved so legacy 4-bus mixing
/// remains bit-exact. Custom return buses are ordered after their send sources whenever acyclic;
/// any remaining cross-subtree or reverse built-in send edge receives a static `MIX_BLOCK` delay.
pub(crate) fn build_track_order(
    asset: &AudioMixerAsset,
    slots: &BTreeMap<MixerGroupId, usize>,
) -> (Vec<MixerGroupId>, [[u64; MAX_MIXER_SENDS_PER_GROUP]; MAX_MIXER_GROUPS]) {
    let mut children: BTreeMap<Option<MixerGroupId>, Vec<MixerGroupId>> = BTreeMap::new();
    for group in &asset.groups {
        children.entry(group.output).or_default().push(group.id);
    }

    // Collect sibling ordering constraints induced by send edges.
    let mut sibling_edges: BTreeMap<MixerGroupId, BTreeMap<MixerGroupId, BTreeSet<MixerGroupId>>> = BTreeMap::new();
    for group in &asset.groups {
        for send in &group.sends {
            if let Some((parent, src_child, dst_child)) = lift_to_lca(group.id, send.target, asset, slots) {
                if !is_builtin(src_child) || !is_builtin(dst_child) {
                    sibling_edges.entry(parent).or_default().entry(src_child).or_default().insert(dst_child);
                }
            }
        }
    }

    let mut ordered_children: BTreeMap<MixerGroupId, Vec<MixerGroupId>> = BTreeMap::new();
    for (&parent, list) in &children {
        let Some(parent_id) = parent else { continue; };
        ordered_children.insert(parent_id, sort_siblings(list, sibling_edges.get(&parent_id), slots));
    }

    // Creation order (BFS / depth ascending): parents created before children.
    // Kira stores sibling sub-tracks in `atomic_arena::Arena`, which prepends new entries
    // to the head of its occupied list, so siblings are rendered in reverse creation order.
    // Create each parent's children in reverse `ordered_children` order so runtime iteration
    // matches `ordered_children` (and `render_rank`) exactly.
    let mut creation_order = Vec::with_capacity(asset.groups.len().saturating_sub(1));
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(MixerGroupId::MASTER);
    while let Some(parent) = queue.pop_front() {
        if let Some(kids) = ordered_children.get(&parent) {
            for &kid in kids.iter().rev() {
                creation_order.push(kid);
                queue.push_back(kid);
            }
        }
    }

    // Render order (post-order DFS): Kira processes children before parents in sibling order.
    let mut render_rank = BTreeMap::new();
    assign_render_rank(MixerGroupId::MASTER, &ordered_children, &mut render_rank);

    let mut delays = [[0_u64; MAX_MIXER_SENDS_PER_GROUP]; MAX_MIXER_GROUPS];
    for (src_slot, group) in asset.groups.iter().enumerate() {
        let src_rank = render_rank.get(&group.id).copied().unwrap_or(usize::MAX);
        for (idx, send) in group.sends.iter().enumerate() {
            let dst_rank = render_rank.get(&send.target).copied().unwrap_or(0);
            if src_rank >= dst_rank {
                delays[src_slot][idx] = MIX_BLOCK as u64;
            }
        }
    }
    (creation_order, delays)
}

fn is_builtin(id: MixerGroupId) -> bool {
    AudioBus::ALL.iter().any(|&bus| MixerGroupId::from(bus) == id)
}

fn builtin_rank(id: MixerGroupId) -> usize {
    AudioBus::ALL.iter().position(|&bus| MixerGroupId::from(bus) == id).unwrap_or(4)
}

fn lift_to_lca(
    a: MixerGroupId,
    b: MixerGroupId,
    asset: &AudioMixerAsset,
    slots: &BTreeMap<MixerGroupId, usize>,
) -> Option<(MixerGroupId, MixerGroupId, MixerGroupId)> {
    let path = |mut id: MixerGroupId| {
        let mut nodes = vec![id];
        while let Some(parent) = asset.groups[slots[&id]].output {
            nodes.push(parent);
            id = parent;
        }
        nodes.reverse();
        nodes
    };
    let pa = path(a);
    let pb = path(b);
    let mut common = 0;
    while common < pa.len() && common < pb.len() && pa[common] == pb[common] {
        common += 1;
    }
    if common == 0 || common >= pa.len() || common >= pb.len() { return None; }
    Some((pa[common - 1], pa[common], pb[common]))
}

fn sort_siblings(
    siblings: &[MixerGroupId],
    edges: Option<&BTreeMap<MixerGroupId, BTreeSet<MixerGroupId>>>,
    slots: &BTreeMap<MixerGroupId, usize>,
) -> Vec<MixerGroupId> {
    let key = |id: MixerGroupId| (builtin_rank(id), slots[&id]);
    let mut result = Vec::with_capacity(siblings.len());
    let Some(edges) = edges else {
        result.extend_from_slice(siblings);
        result.sort_by_key(|&id| key(id));
        return result;
    };

    let member: BTreeSet<MixerGroupId> = siblings.iter().copied().collect();
    let mut indegree: BTreeMap<MixerGroupId, usize> = siblings.iter().map(|&id| (id, 0)).collect();
    for (&src, targets) in edges {
        if !member.contains(&src) { continue; }
        for &dst in targets {
            if member.contains(&dst) { *indegree.entry(dst).or_default() += 1; }
        }
    }
    let mut ready: BTreeSet<((usize, usize), MixerGroupId)> = indegree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some((key(id), id)))
        .collect();
    let mut remaining = member;
    while !remaining.is_empty() {
        let next = if let Some(entry) = ready.pop_first() {
            entry.1
        } else {
            // Break cross-subtree mutual preference deterministically; back-edges get MIX_BLOCK delay.
            let fallback = *remaining.iter().min_by_key(|&&id| key(id)).expect("non-empty");
            fallback
        };
        if !remaining.remove(&next) { continue; }
        result.push(next);
        if let Some(targets) = edges.get(&next) {
            for &dst in targets {
                if !remaining.contains(&dst) { continue; }
                let deg = indegree.get_mut(&dst).unwrap();
                *deg = deg.saturating_sub(1);
                if *deg == 0 { ready.insert((key(dst), dst)); }
            }
        }
    }
    result
}

fn assign_render_rank(
    node: MixerGroupId,
    ordered_children: &BTreeMap<MixerGroupId, Vec<MixerGroupId>>,
    ranks: &mut BTreeMap<MixerGroupId, usize>,
) {
    if let Some(kids) = ordered_children.get(&node) {
        for &kid in kids {
            assign_render_rank(kid, ordered_children, ranks);
        }
    }
    let next = ranks.len();
    ranks.insert(node, next);
}
