//! Parallel send/return bus definitions and combined output+send DAG validation.

use super::{MixerGroupDef, MixerGroupId};
use crate::{ProjectError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_MIXER_SENDS_PER_GROUP: usize = 8;

/// Parallel send tap from a group to another non-Master group (such as a shared reverb return bus).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerSendDef {
    pub target: MixerGroupId,
    pub level: f32,
    #[serde(default)]
    pub pre_fader: bool,
}

impl MixerSendDef {
    pub const LEVEL: (f32, f32) = (0.0, 2.0);

    pub fn new(target: MixerGroupId) -> Self { Self { target, level: 0.5, pre_fader: false } }

    pub fn is_valid(self) -> bool {
        self.level.is_finite() && (Self::LEVEL.0..=Self::LEVEL.1).contains(&self.level)
    }
}

pub(super) fn validate_sends(groups: &[MixerGroupDef], parents: &BTreeMap<MixerGroupId, Option<MixerGroupId>>) -> Result<()> {
    for group in groups {
        if group.id == MixerGroupId::MASTER && !group.sends.is_empty() {
            return Err(ProjectError::new("InvalidMixerMasterSends", format!("{} ({:?})", group.id.0, group.name)));
        }
        if group.sends.len() > MAX_MIXER_SENDS_PER_GROUP {
            return Err(ProjectError::new("InvalidMixerSendCount", format!("{} ({})", group.name, group.sends.len())));
        }
        let mut seen = BTreeSet::new();
        for send in &group.sends {
            if !send.is_valid() {
                return Err(ProjectError::new("InvalidMixerSendLevel", format!("{} -> {}: {}", group.name, send.target.0, send.level)));
            }
            if send.target == group.id || send.target == MixerGroupId::MASTER || !parents.contains_key(&send.target) {
                return Err(ProjectError::new("InvalidMixerSendTarget", format!("{} -> {}", group.name, send.target.0)));
            }
            if !seen.insert(send.target) {
                return Err(ProjectError::new("DuplicateMixerSendTarget", format!("{} -> {}", group.name, send.target.0)));
            }
        }
    }
    if groups.iter().all(|group| group.sends.is_empty()) { return Ok(()); }

    // Combined output + send DAG cycle check (3-color DFS: 0/absent=white, 1=gray, 2=black).
    // Output-only cycles were already rejected with CycleDetected.
    let by_id: BTreeMap<MixerGroupId, &MixerGroupDef> = groups.iter().map(|group| (group.id, group)).collect();
    let mut state: BTreeMap<MixerGroupId, u8> = BTreeMap::new();
    for group in groups {
        visit_combined(group.id, &by_id, &mut state)?;
    }
    Ok(())
}

fn visit_combined(
    id: MixerGroupId,
    by_id: &BTreeMap<MixerGroupId, &MixerGroupDef>,
    state: &mut BTreeMap<MixerGroupId, u8>,
) -> Result<()> {
    match state.get(&id).copied() {
        Some(2) => return Ok(()),
        Some(1) => return Err(ProjectError::new("MixerSendCycle", id.0.to_string())),
        _ => {}
    }
    state.insert(id, 1);
    let group = by_id[&id];
    if let Some(parent) = group.output {
        visit_combined(parent, by_id, state)?;
    }
    for send in &group.sends {
        visit_combined(send.target, by_id, state)?;
    }
    state.insert(id, 2);
    Ok(())
}
