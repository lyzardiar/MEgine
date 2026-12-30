use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields};
use crate::{EntityRecord, SerializedAnimationBinding2D};
use me_script::model::{ScriptComponents, ScriptFieldEntry, ScriptSlot};
use std::collections::{BTreeSet, HashSet};

pub(super) const ANIMATION_BINDING: &str = "animation_player_2d.bindings.";

pub(super) fn slot_id(text: &str) -> Option<u32> {
    let id = text.parse::<u32>().ok()?;
    (id > 0 && id.to_string() == text).then_some(id)
}

// Both local additions and inherited whole-slot overrides use scripts.<id>.
// Only local additions are relocated when an upstream slot claims the same ID.
pub(super) fn inherited_slot_marker(key: &str) -> String { format!("{key}.@inherited") }

#[derive(Clone, Copy)]
pub(super) enum ScriptField<'a> { Slot, Enabled, Asset, Export(&'a str) }

pub(super) fn script_path(key: &str) -> Option<(u32, ScriptField<'_>)> {
    let name = key.strip_prefix("scripts.")?;
    let Some((id, field)) = name.split_once('.') else { return Some((slot_id(name)?, ScriptField::Slot)); };
    let field = match field {
        "@enabled" => ScriptField::Enabled,
        "@script" => ScriptField::Asset,
        _ if me_script::is_valid_script_field_name(field) => ScriptField::Export(field),
        _ => return None,
    };
    Some((slot_id(id)?, field))
}

pub(super) fn binding_slots(left: &EntityRecord, right: &EntityRecord) -> BTreeSet<u32> {
    [left, right].into_iter().filter_map(|record| record.animation_player_2d.as_ref())
        .flat_map(|player| player.bindings.iter().map(|binding| binding.slot)).collect()
}

pub(super) fn read_binding(record: &EntityRecord, slot: u32) -> Result<Option<Value>, Error> {
    record.animation_player_2d.as_ref().and_then(|player| player.bindings.iter().find(|entry| entry.slot == slot))
        .map(|entry| Value::new(&entry.target)).transpose()
}

pub(super) fn write_binding(record: &mut EntityRecord, slot: u32, value: Option<&Value>) -> Result<(), Error> {
    let target = value.map(Value::decode).transpose()?;
    let player = record.animation_player_2d.as_mut().ok_or(Error::ComponentMissing)?;
    if let Some(index) = player.bindings.iter().position(|entry| entry.slot == slot) {
        if let Some(target) = target { player.bindings[index].target = target; } else { player.bindings.remove(index); }
    } else if let Some(target) = target {
        player.bindings.push(SerializedAnimationBinding2D { slot, target });
        me_base::sort::sort_by_key(&mut player.bindings, |entry| entry.slot);
    }
    Ok(())
}

pub(super) fn script_slots(left: &EntityRecord, right: &EntityRecord) -> BTreeSet<u32> {
    left.scripts.iter().chain(&right.scripts).filter_map(|slot| (slot.slot_id != 0).then_some(slot.slot_id)).collect()
}

pub(super) fn script_fields(left: &EntityRecord, right: &EntityRecord, id: u32) -> BTreeSet<String> {
    let mut keys = BTreeSet::from([format!("scripts.{id}.@enabled"), format!("scripts.{id}.@script")]);
    for slot in left.scripts.iter().chain(&right.scripts).filter(|slot| slot.slot_id == id) {
        keys.extend(slot.fields.iter().map(|field| format!("scripts.{id}.{}", field.name)).filter(|key| script_path(key).is_some()));
    }
    keys
}

pub(super) fn read_script(record: &EntityRecord, id: u32, field: ScriptField<'_>) -> Result<Option<Value>, Error> {
    let Some(slot) = record.scripts.iter().find(|slot| slot.slot_id == id) else { return Ok(None); };
    match field {
        ScriptField::Slot => Value::read(slot),
        ScriptField::Enabled => Value::read(&slot.enabled),
        ScriptField::Asset => {
            let asset = (slot.script_guid, slot.script_path.as_str());
            let (guid, path, _) = fields::asset_identity((asset.0, asset.1, 0));
            Value::project(&asset, &(guid, path)).map(Some)
        }
        ScriptField::Export(name) => slot.fields.iter().find(|entry| entry.name == name).map(|entry| {
            if entry.value.asset_refs().next().is_none() { return Value::new(&entry.value); }
            let mut normalized = entry.value.clone();
            for (guid, path) in normalized.asset_refs_mut() {
                let (identity, hint, _) = fields::asset_identity((*guid, path, 0));
                *guid = identity;
                if path.as_str() != hint { *path = hint.into(); }
            }
            Value::project(&entry.value, &normalized)
        }).transpose(),
    }
}

pub(super) fn write_script(record: &mut EntityRecord, id: u32, field: ScriptField<'_>, value: Option<&Value>) -> Result<(), Error> {
    let index = record.scripts.iter().position(|slot| slot.slot_id == id);
    if let ScriptField::Slot = field {
        let previous_next = record.scripts_next_slot_id.unwrap_or(0).max(ScriptComponents::inferred_next_slot_id(&record.scripts));
        let slot = value.map(Value::decode::<ScriptSlot>).transpose()?;
        match (index, slot) {
            (Some(index), None) => { record.scripts.remove(index); }
            (index, Some(mut slot)) => {
                validate_slot(&slot)?;
                slot.slot_id = id;
                if let Some(index) = index { record.scripts[index] = slot; } else { record.scripts.push(slot); }
            }
            (None, None) => {}
        }
        let inferred = ScriptComponents::inferred_next_slot_id(&record.scripts);
        record.scripts_next_slot_id = (previous_next > inferred).then_some(previous_next);
        return Ok(());
    }
    let missing = Error::ComponentMissing;
    match field {
        ScriptField::Enabled => {
            let value = fields::required(value)?.decode()?;
            record.scripts[index.ok_or(missing)?].enabled = value;
        }
        ScriptField::Asset => {
            let value = fields::required(value)?.decode()?;
            let slot = &mut record.scripts[index.ok_or(missing)?];
            (slot.script_guid, slot.script_path) = value;
        }
        ScriptField::Export(name) => {
            let value = value.map(Value::decode).transpose()?;
            let slot = &mut record.scripts[index.ok_or(missing)?];
            let index = slot.fields.iter().position(|entry| entry.name == name);
            match (index, value) {
                (Some(index), Some(value)) => slot.fields[index].value = value,
                (Some(index), None) => { slot.fields.remove(index); }
                (None, Some(value)) => slot.fields.push(ScriptFieldEntry { name: name.into(), value }),
                (None, None) => {}
            }
        }
        ScriptField::Slot => unreachable!("slot handled above"),
    }
    Ok(())
}

fn validate_slot(slot: &ScriptSlot) -> Result<(), Error> {
    let mut names = HashSet::new();
    for field in &slot.fields {
        let key = format!("scripts.1.{}", field.name);
        if !matches!(script_path(&key), Some((_, ScriptField::Export(_)))) || !names.insert(&field.name) {
            return Err(Error::InvalidValue(format!("invalid or duplicate script field {}", field.name)));
        }
    }
    Ok(())
}

pub(super) fn validate_slots(record: &EntityRecord) -> Result<(), Error> {
    let mut ids = HashSet::new();
    for slot in &record.scripts {
        if slot.slot_id == 0 || !ids.insert(slot.slot_id) {
            return Err(Error::InvalidValue(format!("invalid or duplicate script slot {}", slot.slot_id)));
        }
        validate_slot(slot)?;
    }
    Ok(())
}

pub(super) fn relocate_colliding_slots(instance: &mut EntityRecord, source: &EntityRecord, keys: &mut BTreeSet<String>) -> Result<(), Error> {
    let mut occupied = script_slots(instance, source);
    if let Some(next) = instance.scripts_next_slot_id {
        // The high-water mark also reserves all previously assigned lower IDs.
        if next > 1 { occupied.insert(next - 1); }
    }
    let mut next = occupied.last().copied().unwrap_or(0);
    for slot in &mut instance.scripts {
        let previous = format!("scripts.{}", slot.slot_id);
        if !keys.contains(&previous) || keys.contains(&inherited_slot_marker(&previous))
            || !source.scripts.iter().any(|entry| entry.slot_id == slot.slot_id) { continue; }
        next = next.checked_add(1).ok_or(Error::ScriptSlotExhausted)?;
        slot.slot_id = next;
        let target = format!("scripts.{next}");
        let mut affected = Vec::new();
        keys.retain(|key| {
            if let Some(suffix) = key.strip_prefix(&previous).filter(|suffix| suffix.is_empty() || suffix.starts_with('.')) {
                affected.push(format!("{target}{suffix}"));
                false
            } else { true }
        });
        keys.extend(affected);
        instance.scripts_next_slot_id = Some(next.checked_add(1).ok_or(Error::ScriptSlotExhausted)?);
    }
    Ok(())
}
