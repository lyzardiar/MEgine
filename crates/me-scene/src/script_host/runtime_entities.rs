use crate::{PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, animation_2d::{AnimationAssets2D, AnimationDriver2D}, format::authored_scene_entity, prefab_instance::spawn_linked_prefab, scene_switch::{self, SceneInstance}};
use crate::physics_material_2d::{RuntimePrefabAliases, RUNTIME_PREFAB_ALIASES};
use me_base::{Vec3, normalize_material_guid};
use me_ecs::{Entity, LocalTransform, ParentEntity, Resource, SceneRecordId, SiblingIndex, With, World};
use me_script::{PreparedScriptPrefab, ScriptFieldValue};
use std::{path::{Path, PathBuf}, sync::{Mutex, OnceLock}};

#[derive(Resource)]
struct RuntimePrefabs {
    project: PathBuf,
    registry: Mutex<Option<Result<PrefabSourceRegistry, String>>>,
    materials: OnceLock<Result<RuntimePrefabAliases, String>>,
}

pub(super) fn begin(world: &mut World, project: &Path) {
    let needs_index = world.query::<&me_script::ScriptComponents>().iter(world)
        .flat_map(|scripts| &scripts.slots)
        .filter(|slot| slot.enabled && (slot.script_guid.is_some() || !slot.script_path.is_empty()))
        .flat_map(|slot| &slot.fields)
        .any(|field| matches!(&field.value, ScriptFieldValue::AssetRef { path, .. } if path.ends_with(".prefab.ron")));
    // Move directory I/O out of timed hooks. Only a real spawn request can cache a failure.
    let registry = needs_index.then(|| scan_prefabs(project)).filter(Result::is_ok);
    world.insert_resource(RuntimePrefabs { project: project.into(), registry: Mutex::new(registry), materials: OnceLock::new() });
}

pub(super) fn end(world: &mut World) { world.remove_resource::<RuntimePrefabs>(); }

fn scan_prefabs(project: &Path) -> Result<PrefabSourceRegistry, String> {
    let start = tracing::enabled!(tracing::Level::DEBUG).then(std::time::Instant::now);
    let result = PrefabSourceRegistry::scan(project).map_err(|error| error.to_string());
    if let Some(start) = start {
        tracing::debug!(scan_us = start.elapsed().as_micros() as u64, ok = result.is_ok(), "Runtime Prefab index");
    }
    result
}

pub(super) fn prepare_spawn(world: &World, path: &str, parent: Option<Entity>, offset: [f32; 3], caller: Option<Entity>) -> Result<PreparedScriptPrefab, String> {
    let path = me_project::relative_path(Path::new(path)).map_err(|_| "InvalidPrefabPath")?;
    let path = path.to_string_lossy().replace('\\', "/");
    if !path.ends_with(".prefab.ron") || path.split('/').any(|part| part.starts_with('.')) { return Err("InvalidPrefabPath".into()); }
    let source = PrefabSourceRef { guid: None, path };
    let assets = world.get_resource::<RuntimePrefabs>().ok_or("Unavailable")?;
    let mut cache = assets.registry.lock().map_err(|_| "PrefabRegistryUnavailable")?;
    if let Some(Ok(index)) = cache.as_ref() && index.first_request_needs_rescan(&source.path) {
        // The first requested asset may have been created or repaired since installation.
        *cache = None;
    }
    let registry = cache.get_or_insert_with(|| scan_prefabs(&assets.project)).as_mut().map_err(|reason| reason.clone())?;
    let start = tracing::enabled!(tracing::Level::DEBUG).then(std::time::Instant::now);
    let entry = registry.register(&source);
    if let Some(issue) = &entry.variant_issue { return Err(issue.to_string()); }
    if let Some(issue) = &entry.nested_issue { return Err(issue.to_string()); }
    let mut prefab = entry.template.as_ref().ok_or_else(|| match &entry.state {
        PrefabSourceState::MissingAsset => "PrefabMissing".into(),
        PrefabSourceState::InvalidAsset { reason } => format!("InvalidPrefab: {reason}"),
        PrefabSourceState::UnsupportedVersion { found_version, max_supported } => format!("UnsupportedPrefabVersion: {found_version}, maximum {max_supported}"),
        PrefabSourceState::Resolved { .. } => "InvalidPrefab".into(),
    })?.clone();
    let state = entry.state.clone();
    drop(cache);
    let registered = start.map(|_| std::time::Instant::now());
    let source = state.resolved_source().unwrap_or(source);
    let packaged = assets.project.join("build-manifest.ron").is_file();
    let refresh_materials = if packaged {
        let aliases = assets.materials.get_or_init(|| read_material_aliases(&assets.project)).as_ref().map_err(Clone::clone)?;
        let rebind = |guid: &mut Option<me_base::AssetGuid>, hint: &str| {
            if let Some(&resolved) = aliases.get(&(normalize_material_guid(*guid), hint.into())) { *guid = Some(resolved); }
        };
        if !aliases.is_empty() {
            for record in &mut prefab.entities {
                if let Some(collider) = &mut record.collider_2d { rebind(&mut collider.material, &record.collider_2d_material_path); }
                if let Some(tilemap) = &mut record.tilemap_collider_2d { rebind(&mut tilemap.material, &record.tilemap_collider_2d_material_path); }
                for field in record.scripts.iter_mut().flat_map(|slot| &mut slot.fields) {
                    if let ScriptFieldValue::AssetRef { guid, path } = &mut field.value { rebind(guid, path); }
                }
            }
        }
        false
    } else {
        prefab.entities.iter().any(|record| !record.collider_2d_material_path.is_empty() || !record.tilemap_collider_2d_material_path.is_empty()
            || record.collider_2d.as_ref().is_some_and(|collider| collider.material.is_some()) || record.tilemap_collider_2d.as_ref().is_some_and(|tilemap| tilemap.material.is_some())
            || record.scripts.iter().flat_map(|slot| &slot.fields).any(|field| matches!(&field.value, ScriptFieldValue::AssetRef { path, .. } if me_asset::physics_material_2d::is_material_path(Path::new(path)))))
    };
    let offset = Vec3::from_array(offset);
    if !(Vec3::from_array(prefab.entities[0].translation) + offset).is_finite() { return Err("InvalidPrefabOffset".into()); }
    crate::format::prepare_spawn_records(&prefab.entities).map_err(|error| error.to_string())?;
    let mut scratch = World::new();
    for player in prefab.entities.iter().filter_map(|record| record.animation_player_2d.as_ref()).filter(|player| player.driver != AnimationDriver2D::Unassigned) {
        scratch.spawn(player.resolve(|_| None));
    }
    let animations = AnimationAssets2D::load(&mut scratch, &assets.project)?;
    if let (Some(start), Some(registered)) = (start, registered) {
        tracing::debug!(path = %source.path, register_us = registered.duration_since(start).as_micros() as u64,
            preflight_us = registered.elapsed().as_micros() as u64, "Prepared runtime Prefab");
    }
    let project = assets.project.clone();
    Ok(Box::new(move |world| {
        if parent.is_some_and(|parent| !authored_scene_entity(world, parent)) { return Err("ParentMissing".into()); }
        let owner = parent.or(caller).and_then(|entity| world.get::<SceneInstance>(entity)).map(|scene| scene.generation)
            .or_else(|| scene_switch::main_generation(world));
        let last_sibling = world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
            .filter_map(|(link, index)| (link.map(|link| link.0) == parent).then_some(index.map_or(0, |index| index.0))).max();
        let entities = spawn_linked_prefab(world, &prefab, &source, &state, offset).map_err(|error| error.to_string())?;
        let root = entities[0];
        world.entity_mut(root).insert(SiblingIndex(last_sibling.map_or(0, |index| index.saturating_add(1))));
        if let Some(parent) = parent { world.entity_mut(root).insert(ParentEntity(parent)); }
        if refresh_materials { crate::physics_material_2d::refresh_world(world, &project); }
        for &entity in &entities {
            if let Some(generation) = owner {
                let local_id = world.get::<SceneRecordId>(entity).expect("prefab record id").0;
                world.entity_mut(entity).insert(SceneInstance { generation, local_id });
            }
            if let Some(mut timeline) = world.get_mut::<me_anim::TimelinePlayer>(entity) { timeline.playing = true; }
        }
        let animation_sprites = world.contains_resource::<scene_switch::RuntimePrefabRenderChanges>().then(|| animations.sprite_references().clone());
        scene_switch::resources::add_scene(world, &project, animations, &entities.iter().copied().collect());
        if let Some(sprites) = animation_sprites { world.resource_mut::<scene_switch::RuntimePrefabRenderChanges>().0.push((entities, sprites)); }
        Ok(root)
    }))
}

fn read_material_aliases(project: &Path) -> Result<RuntimePrefabAliases, String> {
    let relative = Path::new("Library/Cache").join(RUNTIME_PREFAB_ALIASES);
    match std::fs::symlink_metadata(project.join(&relative)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(RuntimePrefabAliases::new()),
        Err(error) => Err(format!("{}: {error}", relative.display())),
        Ok(_) => {
            let root = project.canonicalize().map_err(|error| error.to_string())?;
            let file = me_project::contained_file(&root, &relative, "PhysicsMaterial2DAliasesMissing").map_err(|error| error.to_string())?;
            let data = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
            ron::from_str(&data).map_err(|error| format!("{}: {error}", file.display()))
        }
    }
}

#[cfg(test)]
mod tests;
