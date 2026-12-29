//! Resolve authored references at scene and asset publication boundaries.
use me_asset::physics_material_2d::MaterialIndex;
use me_base::{AssetGuid, PhysicsMaterial2DData};
use me_ecs::{Resource, World};
use me_physics::PhysicsMaterial2DRegistry;
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

mod bindings;
mod cooked;
pub use bindings::has_bindings;
pub(crate) use cooked::prepare_vfs;
pub use cooked::RuntimeSource;
#[cfg(feature = "ron-format")]
pub const RUNTIME_PREFAB_ALIASES: &str = "physics_materials_2d/runtime-prefab-aliases.ron";
#[cfg(feature = "ron-format")]
pub type RuntimePrefabAliases = BTreeMap<(Option<AssetGuid>, String), AssetGuid>;
#[cfg(test)]
mod tests;

type Materials = BTreeMap<AssetGuid, PhysicsMaterial2DData>;

#[derive(Resource)]
struct EditorPlayIndex(Result<MaterialIndex, String>);

pub fn begin_editor_play(world: &mut World, index: Result<MaterialIndex, String>) {
    world.insert_resource(EditorPlayIndex(index));
}

pub fn editor_play_active(world: &World) -> bool { world.contains_resource::<EditorPlayIndex>() }

pub fn end_editor_play(world: &mut World) {
    world.remove_resource::<EditorPlayIndex>();
}

#[derive(Default, Resource)]
struct Publication {
    owned: BTreeSet<AssetGuid>,
    warnings: BTreeSet<String>,
}

fn publish(world: &mut World, entries: Materials, warnings: BTreeSet<String>) -> Vec<String> {
    let previous = world.remove_resource::<Publication>().unwrap_or_default();
    if !entries.is_empty() || !previous.owned.is_empty() {
        let mut registry = world.get_resource_or_insert_with(PhysicsMaterial2DRegistry::default);
        for guid in previous.owned.iter().filter(|guid| !entries.contains_key(*guid)) {
            registry.remove(*guid);
        }
        for (&guid, &data) in &entries { registry.insert(guid, data); }
    }
    let new: Vec<_> = warnings.difference(&previous.warnings).cloned().collect();
    for warning in &new { tracing::warn!("{warning}"); }
    if !entries.is_empty() || !warnings.is_empty() {
        world.insert_resource(Publication { owned: entries.into_keys().collect(), warnings });
    }
    new
}

pub fn clear(world: &mut World) {
    publish(world, Materials::new(), BTreeSet::new());
}

pub fn refresh_failed(world: &mut World, error: &str) -> Vec<String> {
    publish(world, Materials::new(), BTreeSet::from([format!("PhysicsMaterial2D index: {error}. Using inline collider values.")]))
}

pub fn refresh_world(world: &mut World, project: &Path) -> Vec<String> {
    if !has_bindings(world) {
        clear(world);
        return Vec::new();
    }
    if editor_play_active(world) {
        return world.resource_scope(|world, index: me_ecs::Mut<EditorPlayIndex>| match &index.0 {
            Ok(index) => refresh_from_index(world, index),
            Err(error) => refresh_failed(world, error),
        });
    }
    match MaterialIndex::scan(project) {
        Ok(index) => refresh_from_index(world, &index),
        Err(error) => refresh_failed(world, &error),
    }
}

pub fn refresh_from_index(world: &mut World, index: &MaterialIndex) -> Vec<String> {
    let mut entries = Materials::new();
    let mut warnings = BTreeSet::new();
    let mut resolved = BTreeMap::new();
    let data_sources = world.get_resource::<me_script::ScriptAssetSources>().cloned();
    for binding in bindings::collect(world) {
        if binding.untyped() && !binding.guid.is_some_and(|g| index.contains_guid(g)) { continue; }
        if binding.is_script() && binding.guid.is_some_and(|guid| data_sources.as_ref().is_some_and(|data| data.contains_typed_guid(guid))) { continue; }
        let result = resolved.entry((binding.guid, binding.hint.clone())).or_insert_with(||
            index.resolve(binding.guid, &binding.hint).map(|(guid, hint, asset)| (guid, hint, asset.data()))
        );
        let entity = crate::scene_record_id(world, binding.entity).unwrap_or_else(|| binding.entity.to_bits());
        match result {
            Ok((guid, hint, data)) => {
                if let Some(old) = binding.guid.filter(|old| *old != *guid) {
                    if binding.is_script() && data_sources.is_none() {
                        match index.contains_typed_data_guid(old) {
                            Ok(false) => {}
                            Ok(true) => continue,
                            Err(error) => {
                                warnings.insert(format!("PhysicsMaterial2D: entity {entity}, retaining script GUID {old} because the data index is unavailable: {error}"));
                                continue;
                            }
                        }
                    }
                    warnings.insert(format!("PhysicsMaterial2DReboundByPath: entity {entity}, {old} -> {guid} at {hint}"));
                }
                binding.update(world, *guid, hint);
                entries.insert(*guid, *data);
            }
            Err(error) => {
                warnings.insert(format!("PhysicsMaterial2D: entity {entity}, {:?} ({}): {error}. Using inline collider values.",
                    binding.guid, binding.hint));
            }
        }
    }
    publish(world, entries, warnings)
}
