//! Authored script slots, field values, and scene-local entity references.

use me_base::AssetGuid;
use me_ecs::{Component, Entity, World};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

mod lists;

/// Bound the work needed to inspect, resolve and inject a single authored list.
pub const MAX_SCRIPT_LIST_LEN: usize = 256;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ScriptComponents {
    pub slots: Vec<ScriptSlot>,
    /// Next available ID (1-based). u32::MAX is the exhausted water mark.
    #[serde(default = "first_slot_id")]
    pub next_slot_id: u32,
}

const fn first_slot_id() -> u32 { 1 }
const fn default_enabled() -> bool { true }

impl Default for ScriptComponents {
    fn default() -> Self { Self { slots: Vec::new(), next_slot_id: first_slot_id() } }
}

impl ScriptComponents {
    pub fn from_slots(slots: Vec<ScriptSlot>, next_slot_id: u32) -> Self {
        let next_slot_id = next_slot_id.max(Self::inferred_next_slot_id(&slots));
        Self { slots, next_slot_id }
    }

    pub fn inferred_next_slot_id(slots: &[ScriptSlot]) -> u32 {
        slots.iter().map(|slot| slot.slot_id).max().unwrap_or_default().saturating_add(1)
    }

    /// Assign a fresh ID and append a slot. Exhaustion leaves the component unchanged.
    pub fn add_slot(&mut self, mut slot: ScriptSlot) -> Option<u32> {
        let slot_id = self.next_slot_id.max(Self::inferred_next_slot_id(&self.slots));
        let next_slot_id = slot_id.checked_add(1)?;
        slot.slot_id = slot_id;
        self.slots.push(slot);
        self.next_slot_id = next_slot_id;
        Some(slot_id)
    }

    pub fn entity_refs_mut(&mut self) -> impl Iterator<Item = &mut ScriptEntityRef> {
        self.slots.iter_mut().flat_map(|slot| &mut slot.fields).flat_map(|field| field.value.entity_refs_mut())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ScriptSlot {
    pub slot_id: u32,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Lower values dispatch first in fixed and frame updates.
    #[serde(default)]
    pub execution_priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_guid: Option<AssetGuid>,
    #[serde(default)]
    pub script_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ScriptFieldEntry>,
}

impl Default for ScriptSlot {
    fn default() -> Self {
        Self { slot_id: 0, enabled: true, execution_priority: 0, script_guid: None, script_path: String::new(), fields: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ScriptFieldEntry {
    pub name: String,
    pub value: ScriptFieldValue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScriptFieldValue {
    Bool(bool),
    I32(i32),
    F32(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Str(String),
    EntityRef(ScriptEntityRef),
    AssetRef { guid: Option<AssetGuid>, path: String },
    // Keep the existing archive discriminants. Lists are homogeneous and never recursive.
    BoolList(Vec<bool>),
    I32List(Vec<i32>),
    F32List(Vec<f32>),
    Vec2List(Vec<[f32; 2]>),
    Vec3List(Vec<[f32; 3]>),
    ColorList(Vec<[f32; 4]>),
    StringList(Vec<String>),
    EntityList(Vec<ScriptEntityRef>),
    AssetList(Vec<ScriptAssetItem>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ScriptAssetItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    #[serde(default)]
    pub path: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScriptEntityRef {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
    /// Resolved in a World. Scene archives store the stable ID variants instead.
    Bound { entity_bits: u64, stable_id: u64 },
}

#[derive(Serialize, Deserialize)]
enum SavedEntityRef {
    Unassigned,
    Entity(u64),
    Missing(u64),
}

impl Serialize for ScriptEntityRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let saved = match *self {
            Self::Unassigned => SavedEntityRef::Unassigned,
            Self::Entity(id) | Self::Bound { stable_id: id, .. } => SavedEntityRef::Entity(id),
            Self::Missing(id) => SavedEntityRef::Missing(id),
        };
        saved.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ScriptEntityRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match SavedEntityRef::deserialize(deserializer)? {
            SavedEntityRef::Unassigned => Self::Unassigned,
            SavedEntityRef::Entity(id) => Self::Entity(id),
            SavedEntityRef::Missing(id) => Self::Missing(id),
        })
    }
}

impl ScriptEntityRef {
    pub fn bind(entity: Entity) -> Self { Self::bind_stable(entity, entity.to_bits()) }

    pub fn bind_stable(entity: Entity, stable_id: u64) -> Self {
        Self::Bound { entity_bits: entity.to_bits(), stable_id }
    }

    pub fn target(self, world: &World) -> Option<Entity> {
        let Self::Bound { entity_bits, .. } = self else { return None };
        let entity = Entity::try_from_bits(entity_bits)?;
        world.get_entity(entity).ok().map(|_| entity)
    }
}
