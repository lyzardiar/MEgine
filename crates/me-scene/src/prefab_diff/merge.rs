use super::{PrefabDiffError as Error, PrefabFieldId, clear_component_fields, fields, is_root, normalize, read_raw, slots, write_raw};
use crate::{EntityRecord, prefab_image_fill::{PrefabImageFillField, merge_prefab_image_fill}};
use std::collections::BTreeSet;

pub(super) fn inherit(instance: &mut EntityRecord, source: &EntityRecord) -> Result<(), Error> {
    inherit_with_keys(instance, source, false)
}

pub(crate) fn inherit_with_keys(instance: &mut EntityRecord, source: &EntityRecord, retain_keys: bool) -> Result<(), Error> {
    let root = is_root(instance);
    let mut keys = instance.prefab_link.as_mut().map(|link| std::mem::take(&mut link.overridden_fields)).unwrap_or_default();
    if root {
        for key in super::ROOT_PLACEMENT_KEYS { keys.remove(*key); }
    }
    super::legacy::recover(instance, source, &mut keys)?;
    let authored = retain_keys.then(|| keys.clone());
    for field in fields::HEADER {
        merge_field(instance, source, field.key, root, &mut keys)?;
    }
    for component in fields::components() {
        let key = component.whole.key;
        let (local, inherited) = ((component.present)(instance), (component.present)(source));
        let audio = matches!(key, "audio_source" | "audio_listener");
        let preserve_local = audio || matches!(key, "timeline_player" | "animator_controller");
        if component.optional && keys.contains(key) {
            if retain_keys || local != inherited { continue; }
            keys.remove(key);
            // An offline addition/replacement can meet a source that now has the
            // same component. Describe the local differences as actionable fields.
            if local {
                keys.extend(super::compare_fields(source, instance, root)?.into_iter()
                    .filter(|diff| !diff.is_root_placement && diff.field.component_key() == Some(key)).map(|diff| diff.field.as_str().to_owned()));
            }
        }
        if preserve_local {
            // Existing files have no way to distinguish inherited audio from
            // untracked edits (including a removal). Keep the materialized value
            // until the user edits or explicitly reverts this component.
            let has_override = component.fields.iter().any(|field| keys.contains(field.key));
            if audio && !instance.prefab_audio_tracked && !has_override { continue; }
            if has_override && local && !inherited {
                // An upstream removal cannot discard local authoring values.
                clear_component_fields(&mut keys, key);
                keys.insert(key.into());
                continue;
            }
        }
        if component.optional && local != inherited {
            let root_anchor = root.then(|| instance.rect_transform.map(|rect| rect.anchored_position)).flatten();
            let value = (component.whole.read)(source)?;
            (component.whole.write)(instance, value.as_ref())?;
            if key == "rect_transform" && root && let Some(rect) = &mut instance.rect_transform {
                rect.anchored_position = root_anchor.unwrap_or([0.0; 2]);
            }
            if !inherited { clear_component_fields(&mut keys, key); }
            continue;
        }
        if !local {
            clear_component_fields(&mut keys, key);
            continue;
        }
        for field in component.fields {
            if PrefabImageFillField::from_key(field.key).is_none() { merge_field(instance, source, field.key, root, &mut keys)?; }
        }
        if let ("ui_image", Some(local), Some(inherited)) = (key, &mut instance.ui_image, &source.ui_image) {
            local.fill = merge_prefab_image_fill(inherited.fill, local.fill, &mut keys);
        }
        if key == "animation_player_2d" {
            let mut bindings = slots::binding_slots(instance, source);
            bindings.extend(keys.iter().filter_map(|key| super::animation_slot(key)));
            for slot in bindings { merge_field(instance, source, &format!("{}{slot}", slots::ANIMATION_BINDING), root, &mut keys)?; }
        }
    }
    merge_scripts(instance, source, &mut keys)?;
    if instance.collider_3d.is_none() {
        instance.collider_material_3d = None;
        instance.physics_combine_3d = None;
        for (component, inherited) in [("collider_material_3d", source.collider_material_3d.is_some()), ("physics_combine_3d", source.physics_combine_3d.is_some())] {
            clear_component_fields(&mut keys, component);
            if inherited { keys.insert(component.into()); } else { keys.remove(component); }
        }
    }
    normalize(instance);
    super::validate_timeline(instance)?;
    let coupled_keys: Vec<_> = keys.iter().filter(|key| key.starts_with("ui_slider.") || key.starts_with("ui_dropdown."))
        .filter(|key| fields::field(key).is_some()).cloned().collect();
    for key in coupled_keys {
        if read_raw(instance, &key)? == read_raw(source, &key)? { keys.remove(&key); }
    }
    if let Some(link) = &mut instance.prefab_link { link.overridden_fields = authored.unwrap_or(keys); }
    Ok(())
}

fn merge_field(instance: &mut EntityRecord, source: &EntityRecord, key: &str, root: bool, overrides: &mut BTreeSet<String>) -> Result<(), Error> {
    if PrefabFieldId(key.to_owned()).is_root_placement(root) { return Ok(()); }
    let (local, upstream) = (read_raw(instance, key)?, read_raw(source, key)?);
    if local == upstream {
        overrides.remove(key);
    } else if !overrides.contains(key) {
        write_raw(instance, key, upstream.as_ref())?;
    }
    Ok(())
}

fn merge_scripts(instance: &mut EntityRecord, source: &EntityRecord, keys: &mut BTreeSet<String>) -> Result<(), Error> {
    slots::relocate_colliding_slots(instance, source, keys)?;
    let mut script_ids = slots::script_slots(instance, source);
    script_ids.extend(keys.iter().filter_map(|key| slots::script_path(key).map(|path| path.0)));
    for slot in script_ids {
        let key = format!("scripts.{slot}");
        let marker = slots::inherited_slot_marker(&key);
        let (local, upstream) = (read_raw(instance, &key)?, read_raw(source, &key)?);
        if !keys.contains(&key) || local == upstream { keys.remove(&marker); }
        else if keys.contains(&marker) { continue; }
        if local.is_some() && local == upstream { keys.remove(&key); }
        if local.is_some() != upstream.is_some() {
            if !keys.contains(&key) {
                write_raw(instance, &key, upstream.as_ref())?;
                if upstream.is_none() { clear_component_fields(keys, &key); }
            }
        } else if local.is_some() {
            let incoming = source.scripts.iter().find(|entry| entry.slot_id == slot).expect("present source slot");
            let current = instance.scripts.iter_mut().find(|entry| entry.slot_id == slot).expect("present instance slot");
            current.execution_priority = incoming.execution_priority;
            let mut fields = slots::script_fields(instance, source, slot);
            fields.extend(keys.iter().filter(|field| field.strip_prefix(&key).is_some_and(|suffix| suffix.starts_with('.')) && slots::script_path(field).is_some()).cloned());
            for field in fields { merge_field(instance, source, &field, false, keys)?; }
        } else {
            keys.remove(&key);
            clear_component_fields(keys, &key);
        }
    }
    Ok(())
}
