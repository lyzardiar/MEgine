use crate::PhysicsMaterial2DPaths;
use me_asset::physics_material_2d::is_material_path;
use me_base::{AssetGuid, normalize_material_guid};
use me_ecs::{Entity, Or, With, World};
use me_physics::{Collider2D, TilemapCollider2D};
use me_script::ScriptComponents;
use std::path::Path;

#[derive(Clone, Copy)]
enum Slot {
    Collider,
    Tilemap,
    Script(usize, usize, usize),
}

pub(super) struct Binding {
    pub entity: Entity,
    slot: Slot,
    pub guid: Option<AssetGuid>,
    pub hint: String,
}

impl Binding {
    pub fn is_script(&self) -> bool { matches!(self.slot, Slot::Script(..)) }

    pub fn untyped(&self) -> bool {
        self.is_script() && !is_material_path(Path::new(&self.hint))
    }

    pub fn update(&self, world: &mut World, guid: AssetGuid, hint: &str) {
        if self.guid == Some(guid) && self.hint == hint { return; }
        match self.slot {
            Slot::Script(slot, field, index) => {
                if let Some(mut scripts) = world.get_mut::<ScriptComponents>(self.entity)
                    && let Some((current_guid, current_path)) = scripts.slots[slot].fields[field].value.asset_refs_mut().nth(index)
                {
                    *current_guid = Some(guid);
                    *current_path = hint.into();
                }
            }
            Slot::Collider | Slot::Tilemap => {
                if self.guid != Some(guid) {
                    match self.slot {
                        Slot::Collider => world.get_mut::<Collider2D>(self.entity).unwrap().material = Some(guid),
                        Slot::Tilemap => world.get_mut::<TilemapCollider2D>(self.entity).unwrap().material = Some(guid),
                        Slot::Script(..) => unreachable!(),
                    }
                }
                if self.hint != hint {
                    let mut paths = world.get::<PhysicsMaterial2DPaths>(self.entity).cloned().unwrap_or_default();
                    if matches!(self.slot, Slot::Collider) { paths.collider = hint.into(); }
                    else { paths.tilemap = hint.into(); }
                    world.entity_mut(self.entity).insert(paths);
                }
            }
        }
    }
}

fn visit(world: &mut World, mut take: impl FnMut(Entity, Slot, Option<AssetGuid>, &str) -> bool) -> bool {
    let mut colliders = world.query_filtered::<(Entity, Option<&Collider2D>, Option<&TilemapCollider2D>, Option<&PhysicsMaterial2DPaths>),
        Or<(With<Collider2D>, With<TilemapCollider2D>)>>();
    for (entity, collider, tilemap, paths) in colliders.iter(world) {
        if let Some(collider) = collider {
            let guid = normalize_material_guid(collider.material);
            let hint = paths.map_or("", |p| &p.collider);
            if (guid.is_some() || !hint.is_empty()) && take(entity, Slot::Collider, guid, hint) { return true; }
        }
        if let Some(tilemap) = tilemap {
            let guid = normalize_material_guid(tilemap.material);
            let hint = paths.map_or("", |p| &p.tilemap);
            if (guid.is_some() || !hint.is_empty()) && take(entity, Slot::Tilemap, guid, hint) { return true; }
        }
    }
    for (entity, scripts) in world.query::<(Entity, &ScriptComponents)>().iter(world) {
        for (si, slot) in scripts.slots.iter().enumerate() {
            for (fi, field) in slot.fields.iter().enumerate() {
                for (index, (guid, path)) in field.value.asset_refs().enumerate() {
                    let guid = normalize_material_guid(guid);
                    if (is_material_path(Path::new(path)) || guid.is_some())
                        && take(entity, Slot::Script(si, fi, index), guid, path) { return true; }
                }
            }
        }
    }
    false
}

pub fn has_bindings(world: &mut World) -> bool {
    visit(world, |_, _, _, _| true)
}

pub(super) fn collect(world: &mut World) -> Vec<Binding> {
    let mut bindings = Vec::new();
    visit(world, |entity, slot, guid, hint| {
        bindings.push(Binding { entity, slot, guid, hint: hint.into() });
        false
    });
    bindings
}
