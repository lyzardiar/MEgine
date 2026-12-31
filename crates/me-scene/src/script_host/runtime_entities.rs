use crate::{PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SCENE_SCHEMA_VERSION, animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationRuntime2D}, format::authored_scene_entity, prefab_instance::{spawn_linked_prefab, upgrade_prefab}, scene_switch::{self, SceneInstance}};
use crate::physics_material_2d::{RuntimePrefabAliases, RUNTIME_PREFAB_ALIASES};
use me_asset::{AssetMeta, ImporterKind, meta::ASSET_META_SCHEMA_VERSION};
use me_base::{Vec3, normalize_material_guid};
use me_ecs::{Entity, LocalTransform, ParentEntity, Resource, SceneRecordId, SiblingIndex, With, World};
use me_platform::Vfs;
use me_script::PreparedScriptPrefab;
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}};

#[derive(Resource)]
enum RuntimePrefabs {
    Project(ProjectPrefabs),
    Mounted(MountedPrefabs),
}

#[derive(Resource)]
struct MountedPrefabs(HashMap<String, MountedPrefab>);

struct MountedPrefab {
    template: Arc<PrefabAsset>,
    state: PrefabSourceState,
    animations: Arc<AnimationAssets2D>,
}

struct ProjectPrefabs {
    project: PathBuf,
    registry: Mutex<Option<Result<PrefabSourceRegistry, String>>>,
    materials: OnceLock<Result<RuntimePrefabAliases, String>>,
}

pub(super) fn prepare_mounted(world: &mut World, vfs: &Vfs, paths: &[String]) -> Result<(), String> {
    let indexed: HashSet<_> = paths.iter().map(String::as_str).collect();
    let mut prefabs = HashMap::new();
    for path in paths.iter().filter(|path| path.ends_with(".prefab.ron")) {
        let at_path = |error: String| format!("{path}: {error}");
        if prefab_path(path).as_ref() != Ok(path) { return Err(at_path("invalid mounted Prefab path".into())); }
        let meta_path = format!("{path}.meta");
        if !indexed.contains(meta_path.as_str()) { return Err(at_path(format!("metadata is absent from the package index: {meta_path}"))); }
        let meta_bytes = vfs.read_shared_bytes(&meta_path).map_err(|error| at_path(error.to_string()))?;
        let meta = AssetMeta::parse_bytes(&meta_bytes).map_err(|error| format!("{meta_path}: {error}"))?;
        if meta.importer != ImporterKind::Prefab || meta.guid.is_zero() || !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
            return Err(format!("{meta_path}: invalid Prefab metadata"));
        }
        let bytes = vfs.read_shared_bytes(path).map_err(|error| at_path(error.to_string()))?;
        let text = std::str::from_utf8(&bytes).map_err(|error| at_path(error.to_string()))?;
        let prefab: PrefabAsset = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| at_path(error.to_string()))?;
        if prefab.schema_version != SCENE_SCHEMA_VERSION {
            return Err(at_path(format!("expected Prefab schema {SCENE_SCHEMA_VERSION}, found {}", prefab.schema_version)));
        }
        if prefab.entities.iter().any(|record| record.prefab_link.is_some()) { return Err(at_path("expected a flattened Prefab".into())); }
        let template = upgrade_prefab(prefab).map_err(|error| at_path(error.to_string()))?;
        crate::format::prepare_spawn_records(&template.entities).map_err(|error| at_path(error.to_string()))?;
        let animations = AnimationAssets2D::load_from_vfs(&mut prefab_animation_players(&template), vfs, paths).map_err(&at_path)?;
        animations.validate_packaged_motions().map_err(at_path)?;
        let state = PrefabSourceState::Resolved { resolved_guid: Some(meta.guid), resolved_path: path.clone(), source_schema_version: template.schema_version };
        prefabs.insert(path.clone(), MountedPrefab { template: Arc::new(template), state, animations: Arc::new(animations) });
    }
    world.insert_resource(MountedPrefabs(prefabs));
    Ok(())
}

pub(super) fn begin(world: &mut World, project: &Path) {
    if let Some(mounted) = world.remove_resource::<MountedPrefabs>() {
        world.insert_resource(RuntimePrefabs::Mounted(mounted));
        return;
    }
    let needs_index = world.query::<&me_script::ScriptComponents>().iter(world)
        .flat_map(|scripts| &scripts.slots)
        .filter(|slot| slot.enabled && (slot.script_guid.is_some() || !slot.script_path.is_empty()))
        .flat_map(|slot| &slot.fields)
        .flat_map(|field| field.value.asset_refs())
        .any(|(_, path)| path.ends_with(".prefab.ron"));
    // Move directory I/O out of timed hooks. Only a real spawn request can cache a failure.
    let registry = needs_index.then(|| scan_prefabs(project)).filter(Result::is_ok);
    world.insert_resource(RuntimePrefabs::Project(ProjectPrefabs { project: project.into(), registry: Mutex::new(registry), materials: OnceLock::new() }));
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

struct SpawnPlacement {
    parent: Option<Entity>,
    offset: Vec3,
    caller: Option<Entity>,
}

fn prefab_path(path: &str) -> Result<String, String> {
    let path = me_project::relative_path(Path::new(path)).map_err(|_| "InvalidPrefabPath")?;
    let path = path.to_string_lossy().replace('\\', "/");
    if !path.ends_with(".prefab.ron") || path.split('/').any(|part| part.starts_with('.')) { return Err("InvalidPrefabPath".into()); }
    Ok(path)
}

pub(super) fn prepare_spawn(world: &World, path: &str, parent: Option<Entity>, offset: [f32; 3], caller: Option<Entity>) -> Result<PreparedScriptPrefab, String> {
    let path = prefab_path(path)?;
    let placement = SpawnPlacement { parent, offset: Vec3::from_array(offset), caller };
    match world.get_resource::<RuntimePrefabs>().ok_or("Unavailable")? {
        RuntimePrefabs::Project(assets) => prepare_project(assets, PrefabSourceRef { guid: None, path }, placement),
        RuntimePrefabs::Mounted(assets) => {
            let prefab = assets.0.get(&path).ok_or("PrefabMissing")?;
            check_offset(&prefab.template, placement.offset)?;
            let source = prefab.state.resolved_source().expect("preflight mounted Prefab");
            let animations = Arc::clone(&prefab.animations);
            Ok(spawn(Arc::clone(&prefab.template), source, prefab.state.clone(), placement, move || (*animations).clone(), None))
        }
    }
}

fn prepare_project(assets: &ProjectPrefabs, source: PrefabSourceRef, placement: SpawnPlacement) -> Result<PreparedScriptPrefab, String> {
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
                    for (guid, path) in field.value.asset_refs_mut() { rebind(guid, path); }
                }
            }
        }
        false
    } else {
        prefab.entities.iter().any(|record| !record.collider_2d_material_path.is_empty() || !record.tilemap_collider_2d_material_path.is_empty()
            || record.collider_2d.as_ref().is_some_and(|collider| collider.material.is_some()) || record.tilemap_collider_2d.as_ref().is_some_and(|tilemap| tilemap.material.is_some())
            || record.scripts.iter().flat_map(|slot| &slot.fields).flat_map(|field| field.value.asset_refs()).any(|(_, path)| me_asset::physics_material_2d::is_material_path(Path::new(path))))
    };
    check_offset(&prefab, placement.offset)?;
    crate::format::prepare_spawn_records(&prefab.entities).map_err(|error| error.to_string())?;
    let animations = AnimationAssets2D::load(&mut prefab_animation_players(&prefab), &assets.project)?;
    if let (Some(start), Some(registered)) = (start, registered) {
        tracing::debug!(path = %source.path, register_us = registered.duration_since(start).as_micros() as u64,
            preflight_us = registered.elapsed().as_micros() as u64, "Prepared runtime Prefab");
    }
    Ok(spawn(Arc::new(prefab), source, state, placement, move || animations, Some((assets.project.clone(), refresh_materials))))
}

fn check_offset(prefab: &PrefabAsset, offset: Vec3) -> Result<(), String> {
    if !(Vec3::from_array(prefab.entities[0].translation) + offset).is_finite() { return Err("InvalidPrefabOffset".into()); }
    Ok(())
}

fn prefab_animation_players(prefab: &PrefabAsset) -> World {
    let mut scratch = World::new();
    for player in prefab.entities.iter().filter_map(|record| record.animation_player_2d.as_ref()).filter(|player| player.driver != AnimationDriver2D::Unassigned) {
        scratch.spawn(player.resolve(|_| None));
    }
    scratch
}

fn spawn(prefab: Arc<PrefabAsset>, source: PrefabSourceRef, state: PrefabSourceState, placement: SpawnPlacement, animations: impl FnOnce() -> AnimationAssets2D + Send + Sync + 'static, project: Option<(PathBuf, bool)>) -> PreparedScriptPrefab {
    let SpawnPlacement { parent, offset, caller } = placement;
    Box::new(move |world| {
        if parent.is_some_and(|parent| !authored_scene_entity(world, parent)) { return Err("ParentMissing".into()); }
        let owner = parent.or(caller).and_then(|entity| world.get::<SceneInstance>(entity)).map(|scene| scene.generation)
            .or_else(|| scene_switch::main_generation(world));
        let last_sibling = world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
            .filter_map(|(link, index)| (link.map(|link| link.0) == parent).then_some(index.map_or(0, |index| index.0))).max();
        let entities = spawn_linked_prefab(world, &prefab, &source, &state, offset).map_err(|error| error.to_string())?;
        let root = entities[0];
        world.entity_mut(root).insert(SiblingIndex(last_sibling.map_or(0, |index| index.saturating_add(1))));
        if let Some(parent) = parent { world.entity_mut(root).insert(ParentEntity(parent)); }
        if let Some((project, true)) = &project { crate::physics_material_2d::refresh_world(world, project); }
        for &entity in &entities {
            if let Some(generation) = owner {
                let local_id = world.get::<SceneRecordId>(entity).expect("prefab record id").0;
                world.entity_mut(entity).insert(SceneInstance { generation, local_id });
            }
            if let Some(mut timeline) = world.get_mut::<me_anim::TimelinePlayer>(entity) { timeline.playing = true; }
        }
        let animations = animations();
        let animation_sprites = world.contains_resource::<scene_switch::RuntimePrefabRenderChanges>().then(|| animations.sprite_references().clone());
        if let Some((project, _)) = &project {
            scene_switch::resources::add_scene(world, project, animations, &entities.iter().copied().collect());
        } else {
            AnimationRuntime2D::add_scene(world, animations);
        }
        if let Some(sprites) = animation_sprites { world.resource_mut::<scene_switch::RuntimePrefabRenderChanges>().0.push((entities, sprites)); }
        Ok(root)
    })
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
