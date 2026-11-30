use super::{NeighborCondition, RuleTileAsset, RuleTileNeighbor, TilingRule};
use me_base::AssetGuid;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuleTileShadow {
    pub rule_index: usize,
    pub rule_id: u32,
    pub shadowing_rule_index: usize,
    pub shadowing_rule_id: u32,
}

impl RuleTileAsset {
    /// Report the first earlier enabled rule that covers every pose of each later rule.
    /// An impossible rule (such as a blank MatchGroup) has no shadow warning.
    pub fn shadowed_rules(&self, guid: AssetGuid) -> Vec<RuleTileShadow> {
        let enabled: Vec<_> = self.rules.iter().enumerate().filter(|(_, rule)| rule.enabled)
            .map(|(index, rule)| (index, rule, patterns(rule))).collect();
        let mut warnings = Vec::new();
        for (position, (index, rule, later)) in enabled.iter().enumerate() {
            if rule.neighbors.iter().any(|condition| matches!(condition, NeighborCondition::MatchGroup(group) if group.trim().is_empty())) {
                continue;
            }
            for (earlier_index, earlier_rule, earlier) in &enabled[..position] {
                if shadows(guid, rule, later, earlier_rule, earlier) {
                    warnings.push(RuleTileShadow { rule_index: *index, rule_id: rule.id, shadowing_rule_index: *earlier_index, shadowing_rule_id: earlier_rule.id });
                    break;
                }
            }
        }
        warnings
    }
}

type Pattern<'a> = [&'a NeighborCondition; 8];

fn patterns(rule: &TilingRule) -> Vec<Pattern<'_>> {
    rule.symmetry.transforms().iter().map(|transform| {
        let mut world = [&rule.neighbors[0]; 8];
        for (condition, slot) in rule.neighbors.iter().zip(transform.neighbor_permutation()) {
            world[slot] = condition;
        }
        world
    }).collect()
}

fn shadows(guid: AssetGuid, later_rule: &TilingRule, later: &[Pattern<'_>], earlier_rule: &TilingRule, earlier: &[Pattern<'_>]) -> bool {
    if later.iter().all(|pattern| earlier.contains(pattern)) || earlier_rule.neighbors.iter().all(|condition| *condition == NeighborCondition::DontCare) {
        return true;
    }
    // These representatives cover every truth assignment observable by the two rules.
    // GUID and group are independent, while a self match never examines its group.
    let mut guids = BTreeSet::from([guid]);
    let mut groups = BTreeSet::from([""]);
    for condition in earlier_rule.neighbors.iter().chain(&later_rule.neighbors) {
        match condition {
            NeighborCondition::Specific { guid, .. } => { guids.insert(*guid); }
            NeighborCondition::MatchGroup(group) => { groups.insert(group.trim()); }
            _ => {}
        }
    }
    let other = (1..=255).map(|byte| AssetGuid::from_bytes([byte; 16])).find(|guid| !guids.contains(guid)).expect("at most 17 explicit GUIDs");
    guids.insert(other);
    let examples: Vec<_> = std::iter::once(RuleTileNeighbor::Empty).chain(guids.into_iter().flat_map(|neighbor_guid| {
        groups.iter().copied().map(move |match_group| RuleTileNeighbor::Occupied { guid: neighbor_guid, match_group })
    })).collect();
    later.iter().all(|pattern| covered(guid, pattern, earlier, &examples))
}

fn covered(guid: AssetGuid, later: &Pattern<'_>, earlier: &[Pattern<'_>], examples: &[RuleTileNeighbor<'_>]) -> bool {
    // At most four earlier poses. Track all masks of poses that could still
    // match as each neighbor is fixed. Mask zero supplies a counterexample.
    let mask_count = 1 << earlier.len();
    let mut reachable = [false; 16];
    reachable[mask_count - 1] = true;
    for (slot, condition) in later.iter().enumerate() {
        let mut slot_masks = [false; 16];
        for &neighbor in examples.iter().filter(|&&neighbor| condition.matches(guid, neighbor)) {
            let mut mask = 0;
            for (pose, pattern) in earlier.iter().enumerate() {
                mask |= usize::from(pattern[slot].matches(guid, neighbor)) << pose;
            }
            slot_masks[mask] = true;
        }
        let mut next = [false; 16];
        for (survivors, _) in reachable[..mask_count].iter().enumerate().filter(|(_, possible)| **possible) {
            for (mask, _) in slot_masks[..mask_count].iter().enumerate().filter(|(_, possible)| **possible) {
                next[survivors & mask] = true;
            }
        }
        // A later pattern has independent slots and all its predicates are satisfiable.
        if next[0] { return false; }
        reachable = next;
    }
    true
}
