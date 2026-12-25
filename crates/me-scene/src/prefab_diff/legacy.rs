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

/// An old 3D joint could retain its template ID and bind an unrelated scene entity.
/// Repair only exact, unclaimed Entity references. Never revive an explicit Missing.
pub(crate) fn remap_joints(instance: &mut EntityRecord, template: &EntityRecord, projected: &EntityRecord) {
    use me_physics::SerializedBodyBinding::Entity;
    let Some(link) = &instance.prefab_link else { return; };
    if !link.overridden_fields.iter().any(|key| version(key).is_some()) { return; }
    for (component, field, local, raw, mapped) in [
        ("fixed_joint_3d", "fixed_joint_3d.connected_body", instance.fixed_joint_3d.as_mut().map(|j| &mut j.connected_body),
            template.fixed_joint_3d.map(|j| j.connected_body), projected.fixed_joint_3d.map(|j| j.connected_body)),
        ("hinge_joint_3d", "hinge_joint_3d.connected_body", instance.hinge_joint_3d.as_mut().map(|j| &mut j.connected_body),
            template.hinge_joint_3d.map(|j| j.connected_body), projected.hinge_joint_3d.map(|j| j.connected_body)),
    ] {
        if let (Some(local), Some(Entity(old)), Some(Entity(new))) = (local, raw, mapped)
            && *local == Entity(old) && !link.overridden_fields.contains(component) && !link.overridden_fields.contains(field) {
            *local = Entity(new);
        }
    }
}

/// Only compare after projecting the source into this instance's ID space. A source may
/// be unavailable for multiple save/load cycles before we can make this comparison.
pub(super) fn recover(instance: &EntityRecord, source: &EntityRecord, keys: &mut BTreeSet<String>) -> Result<(), PrefabDiffError> {
    let Some(schema) = keys.iter().filter_map(|key| version(key)).min() else { return Ok(()); };
    keys.retain(|key| version(key).is_none());
    for component in fields::components() {
        let key = component.whole.key;
        let first = match key {
            "fixed_joint_2d" | "hinge_joint_2d" | "rigid_body_3d" | "collider_3d" => 27,
            // The two v27 binary layouts could store links or 3D joints, never both.
            "fixed_joint_3d" | "hinge_joint_3d" => 28,
            "nav_agent_3d" | "line_renderer_2d" => 62,
            "one_way_platform_2d" => 80,
            "collider_material_3d" => 81,
            "rigid_body_2d" | "particle_system_2d" | "light_2d" | "ui_text" | "ui_button" | "ui_toggle" => {
                // Presence was already tracked. A default in an older layout is not an authored leaf.
                if !keys.contains(key) && (component.present)(instance) && (component.present)(source) {
                    for field in component.fields {
                        if stored_leaf(instance, field.key, schema) && (field.read)(instance)? != (field.read)(source)? {
                            keys.insert(field.key.into());
                        }
                    }
                }
                continue;
            }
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

fn stored_leaf(local: &EntityRecord, key: &str, schema: u32) -> bool {
    match key {
        "rigid_body_2d.interpolation" => schema >= 45 || local.rigid_body_2d.is_some_and(|body| body.interpolation != Default::default()),
        "light_2d.height" => schema >= 26 || local.light_2d.as_ref().is_some_and(|light| light.height != 1.0),
        "particle_system_2d.collision" => schema >= 33 || local.particle_system_2d.as_ref().is_some_and(|particle| !particle.collision.is_default()),
        "ui_text.font" => schema >= 30 || local.ui_text.as_ref().is_some_and(|text| text.font.is_some()),
        "ui_text.fallback_fonts" => schema >= 30 || local.ui_text.as_ref().is_some_and(|text| !text.fallback_fonts.is_empty()),
        "ui_button.transition" => schema >= 54 || local.ui_button.as_ref().is_some_and(|button| button.transition != Default::default()),
        "ui_button.sprites" => schema >= 54 || local.ui_button.as_ref().is_some_and(|button| button.sprites != Default::default()),
        "ui_toggle.transition" => schema >= 54 || local.ui_toggle.as_ref().is_some_and(|toggle| toggle.transition != Default::default()),
        "ui_toggle.sprites" => schema >= 54 || local.ui_toggle.as_ref().is_some_and(|toggle| toggle.sprites != Default::default()),
        "ui_toggle.on_sprites" => schema >= 54 || local.ui_toggle.as_ref().is_some_and(|toggle| toggle.on_sprites != Default::default()),
        _ => false,
    }
}
