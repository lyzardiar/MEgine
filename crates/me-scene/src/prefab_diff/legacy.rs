//! Before v95 some Inspector edits changed the materialized record without registering an override.
use super::{PrefabDiffError, fields};
use crate::{EntityRecord, SerializedPrefabLink};
use std::collections::BTreeSet;

const PREFIX: &str = "@components-before-95.";

pub(super) fn version(key: &str) -> Option<u32> {
    let value = key.strip_prefix(PREFIX)?;
    if value.starts_with('0') || !value.bytes().all(|byte| byte.is_ascii_digit()) { return None; }
    value.parse().ok().filter(|v| (2..95).contains(v))
}

pub(crate) fn mark(link: &mut SerializedPrefabLink, schema: u32) {
    if schema < 95 { link.overridden_fields.insert(format!("{PREFIX}{schema}")); }
}

/// Only compare after projecting the source into this instance's ID space. A source may
/// be unavailable for multiple save/load cycles before we can make this comparison.
pub(super) fn recover(instance: &EntityRecord, source: &EntityRecord, keys: &mut BTreeSet<String>) -> Result<(), PrefabDiffError> {
    let Some(schema) = keys.iter().filter_map(|key| version(key)).min() else { return Ok(()); };
    keys.retain(|key| version(key).is_none());
    for component in fields::components() {
        let key = component.whole.key;
        let first = match key {
            "nav_agent_3d" => 62,
            _ => continue,
        };
        if keys.contains(key) { continue; }
        let local = (component.present)(instance);
        if local != (component.present)(source) {
            // An older format that could not store this component did not author a removal.
            if local || schema >= first { keys.insert(key.into()); }
        } else if local {
            for field in component.fields {
                if (field.read)(instance)? != (field.read)(source)? { keys.insert(field.key.into()); }
            }
        }
    }
    Ok(())
}
