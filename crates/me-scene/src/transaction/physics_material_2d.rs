use super::{CanvasComponentEdit, InverseOp, TxError, entity_from_bits};
use crate::PhysicsMaterial2DPaths;
use bevy_ecs::prelude::{Entity, EntityWorldMut, World};
use me_base::{AssetGuid, normalize_material_guid};
use me_physics::{Collider2D, TilemapCollider2D};
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Binding<'a> {
    pub material: Option<AssetGuid>,
    pub path: &'a str,
}

pub(super) fn path_hint(paths: Option<&PhysicsMaterial2DPaths>, tilemap: bool) -> &str {
    paths.map_or("", |paths| if tilemap { &paths.tilemap } else { &paths.collider })
}

pub(super) fn read(world: &World, entity: Entity, tilemap: bool) -> Option<Binding<'_>> {
    let material = if tilemap {
        world.get::<TilemapCollider2D>(entity)?.material
    } else {
        world.get::<Collider2D>(entity)?.material
    };
    Some(Binding { material, path: path_hint(world.get::<PhysicsMaterial2DPaths>(entity), tilemap) })
}

/// For whole-component edits, distinguish an absent collider from an inline collider.
pub(super) fn canvas_material(edit: &CanvasComponentEdit) -> Option<(bool, Option<Option<AssetGuid>>)> {
    match edit {
        CanvasComponentEdit::Collider2D(value) => Some((false, value.as_ref().map(|collider| collider.material))),
        CanvasComponentEdit::TilemapCollider2D(value) => Some((true, value.as_ref().map(|collider| collider.material))),
        _ => None,
    }
}

pub(super) fn write_path(owner: &mut EntityWorldMut<'_>, tilemap: bool, path: String) {
    let mut paths = owner.get::<PhysicsMaterial2DPaths>().cloned().unwrap_or_default();
    let slot = if tilemap { &mut paths.tilemap } else { &mut paths.collider };
    if *slot == path { return; }
    *slot = path;
    if paths.collider.is_empty() && paths.tilemap.is_empty() {
        owner.remove::<PhysicsMaterial2DPaths>();
    } else {
        owner.insert(paths);
    }
}

pub(super) fn missing_collider(entity: Entity, tilemap: bool) -> TxError {
    TxError::MissingPhysicsMaterial2DCollider {
        entity: entity.to_bits(),
        component: if tilemap { "Tilemap Collider 2D" } else { "Collider 2D" },
    }
}

pub(super) fn validate_path(path: &str) -> Result<(), TxError> {
    if path.is_empty() { return Ok(()); }
    // Asset existence and symlink containment are resolved by the project's material index.
    if !path.starts_with("assets/")
        || !me_asset::physics_material_2d::is_material_path(Path::new(path))
        || path.split('/').any(|part| part.is_empty() || part == "." || part == ".."
            || part.contains(['\\', ':']) || part.chars().any(char::is_control))
    {
        return Err(TxError::InvalidPhysicsMaterial2DPath);
    }
    Ok(())
}

pub(super) fn restore(world: &mut World, entity: Entity, tilemap: bool, material: Option<AssetGuid>, path: String) {
    let Ok(mut owner) = world.get_entity_mut(entity) else { return; };
    if tilemap {
        let Some(mut collider) = owner.get_mut::<TilemapCollider2D>() else { return; };
        collider.material = material;
    } else {
        let Some(mut collider) = owner.get_mut::<Collider2D>() else { return; };
        collider.material = material;
    }
    write_path(&mut owner, tilemap, path);
}

pub(super) fn apply(world: &mut World, bits: u64, tilemap: bool, material: Option<AssetGuid>, path: &str) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(bits)); }
    let before = read(world, entity, tilemap).ok_or_else(|| missing_collider(entity, tilemap))?;
    validate_path(path)?;
    let material = normalize_material_guid(material);
    if before == (Binding { material, path }) { return Ok(InverseOp::Noop); }
    let inverse = InverseOp::RestorePhysicsMaterial2D(entity, tilemap, before.material, before.path.to_owned());
    restore(world, entity, tilemap, material, path.to_owned());
    Ok(inverse)
}

#[cfg(test)]
mod tests;
