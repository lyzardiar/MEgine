//! Authored Canvas text bindings.

use bevy_ecs::prelude::Component;
use me_ecs::{Entity, World};
use crate::UiText;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use me_project::localization_settings::StringTableRef;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum LocalizedParamValue {
    Text(String),
    Int(i64),
    Float { value: f64, precision: u8 },
}

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct LocalizedTextBinding {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<StringTableRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<u64>,
    pub key: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, LocalizedParamValue>,
}

/// An explicit gameplay write switches a text component to literal mode.
pub fn set_literal_text(world: &mut World, entity: Entity, value: String) -> bool {
    let Some(mut text) = world.get_mut::<UiText>(entity) else { return false; };
    let mut changed = text.text != value;
    if changed { text.text = value; }
    if let Some(mut binding) = world.get_mut::<LocalizedTextBinding>(entity) && binding.enabled {
        binding.enabled = false;
        changed = true;
    }
    changed
}
