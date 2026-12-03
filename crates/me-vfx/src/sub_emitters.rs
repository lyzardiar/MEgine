use me_base::Vec3;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use crate::config::{ParticleValidationError, ParticleValidationReason, invalid};

pub const MAX_SUB_EMITTER_COUNT_2D: u32 = 64;
pub const MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D: u32 = 4096;

/// Stable scene record identities. A missing record remains rebindable to that same identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleSubEmitterTarget2D { Entity(u64), Missing(u64) }

impl ParticleSubEmitterTarget2D {
    pub const fn record_id(self) -> u64 { match self { Self::Entity(id) | Self::Missing(id) => id } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ParticleSubEmitterSlot2D {
    pub target: ParticleSubEmitterTarget2D,
    #[serde(default = "one")]
    pub count: u32,
}

fn one() -> u32 { 1 }

impl ParticleSubEmitterSlot2D {
    pub const fn new(target: ParticleSubEmitterTarget2D) -> Self { Self { target, count: 1 } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleSubEmitters2D {
    pub on_collision: Option<ParticleSubEmitterSlot2D>,
    pub on_lifetime_end: Option<ParticleSubEmitterSlot2D>,
}

impl ParticleSubEmitters2D {
    pub const fn is_empty(&self) -> bool { self.on_collision.is_none() && self.on_lifetime_end.is_none() }

    pub(crate) fn validate(self) -> Result<(), ParticleValidationError> {
        for (slot, field) in [(self.on_collision, "sub_emitters.on_collision.count"), (self.on_lifetime_end, "sub_emitters.on_lifetime_end.count")] {
            if slot.is_some_and(|slot| !(1..=MAX_SUB_EMITTER_COUNT_2D).contains(&slot.count)) {
                return Err(invalid(field, ParticleValidationReason::OutOfRange("[1, 64]")));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSubEmitterTrigger2D { Collision, LifetimeEnd }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSubEmitterRejection2D {
    SubEmitterSelfReference,
    SubEmitterTargetMissing,
    SubEmitterTargetIneligible,
    SubEmitterTargetInactive,
    SubEmitterInvalidTransform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSubEmitterDrop2D { TargetCapacity, SessionCapacity, StepBudget }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleSubEmitterStep2D {
    /// Simulation-wide fixed step. The synchronized F0 snapshot is step zero.
    pub step: u64,
    /// Number of child particles requested by batches with an eligible target and pose.
    pub requested: u64,
    pub born: u32,
    /// Surviving children across all trigger-only targets at the end of this step.
    pub alive: usize,
    pub(crate) dropped: [u64; 3],
    pub(crate) rejected: [u64; 5],
}

impl ParticleSubEmitterStep2D {
    pub fn dropped(self, reason: ParticleSubEmitterDrop2D) -> u64 { self.dropped[reason as usize] }
    /// Rejected batches never reserve target ordinals or enter `requested`.
    pub fn rejected(self, reason: ParticleSubEmitterRejection2D) -> u64 { self.rejected[reason as usize] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleSubEmitterRequest2D {
    pub step: u64,
    /// Source scene record identity, if the source has a persistent record.
    pub parent_id: Option<u64>,
    pub parent_ordinal: u64,
    pub trigger: ParticleSubEmitterTrigger2D,
    pub target_id: u64,
    pub count: u32,
    pub first_target_ordinal: Option<u64>,
    pub born: u32,
    pub dropped: Option<ParticleSubEmitterDrop2D>,
    pub rejected: Option<ParticleSubEmitterRejection2D>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSubEmitterBirth2D {
    pub step: u64,
    pub parent_id: Option<u64>,
    pub parent_ordinal: u64,
    pub trigger: ParticleSubEmitterTrigger2D,
    pub target_id: u64,
    pub target_ordinal: u64,
    pub world_xyz: Vec3,
    /// Position read from the live pool for a Local-space birth.
    pub local_xyz: Option<Vec3>,
    pub actual_seed: u32,
    pub age_ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleSubEmitterWarning2D {
    pub parent_id: Option<u64>,
    pub slot: ParticleSubEmitterTrigger2D,
    pub target_id: u64,
    pub reason: ParticleSubEmitterRejection2D,
}
