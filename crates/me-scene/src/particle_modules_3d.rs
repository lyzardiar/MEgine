//! Resolve authored 3D particle modules when their scene or asset binding changes.

use std::{collections::HashMap, path::{Path, PathBuf}};

use me_base::{AssetGuid, CookedMesh};
use me_ecs::{Entity, With, World, bevy_ecs::{entity_disabling::Disabled, prelude::Component, query::{Allow, Or}}};
use me_platform::Vfs;
use me_project::web_bundle::{STATIC_MESH_DIR, static_mesh_key};
use me_vfx::{ParticleModules3D, ParticleSystem3D, SerializedParticleModules3D};

#[derive(Component)]
struct BoundParticleModules3D {
    authored: SerializedParticleModules3D,
    revision: u64,
    project: Option<PathBuf>,
    mesh_problem: Option<String>,
}

pub fn mesh_problem(world: &World, entity: Entity) -> Option<&str> {
    let bound = world.get::<BoundParticleModules3D>(entity)?;
    (world.get::<SerializedParticleModules3D>(entity) == Some(&bound.authored)).then_some(bound.mesh_problem.as_deref()).flatten()
}

pub fn sync_project(world: &mut World, project: &Path, revision: u64) -> Result<(), String> {
    #[cfg(feature = "gltf-import")]
    let mut source = None;
    sync(world, Some(project), revision, |guid, hint| {
        #[cfg(feature = "gltf-import")]
        {
            let (index, cache) = source.get_or_insert_with(|| {
                (me_asset::ModelAssetIndex::scan(project).map_err(|error| error.to_string()), crate::skinning_3d::gltf_cook_cache(&project.join("Library/Cache")))
            });
            let model = index.as_ref().map_err(Clone::clone)?.resolve(guid, hint)?;
            if guid.is_some() && model.guid != guid { return Err(format!("Model no longer has particle mesh GUID {guid:?}: {}", model.relative)); }
            let cache = cache.as_ref().map_err(Clone::clone)?;
            let cooked = me_asset::gltf_skin::cached_cook_gltf_model(cache, &model.path, 0).map_err(|error| error.to_string())?;
            Ok(cooked.mesh)
        }
        #[cfg(not(feature = "gltf-import"))]
        { Err(format!("glTF import is disabled for particle mesh {guid:?} ({hint}) in {}", project.display())) }
    })
}

pub fn sync_mounted(world: &mut World, vfs: &Vfs) -> Result<(), String> {
    sync(world, None, 0, |guid, hint| {
        let key = static_mesh_key(hint, guid).map_err(|error| error.to_string())?.ok_or("particle mesh reference is empty")?;
        let path = format!("{STATIC_MESH_DIR}/{key}.mcook");
        let bytes = vfs.read_shared_bytes(&path).map_err(|error| format!("read {path}: {error}"))?;
        if bytes.starts_with(me_base::MEBIN_MAGIC) {
            me_asset::gltf_skin::PrecompiledGltfModel::decode_bin(&bytes).map(|model| model.mesh).map_err(|error| format!("decode {path}: {error}"))
        } else {
            me_asset::decode_cooked_mesh_bytes(&bytes).map_err(|error| format!("decode {path}: {error}"))
        }
    })
}

fn sync(world: &mut World, project: Option<&Path>, revision: u64, mut load: impl FnMut(Option<AssetGuid>, &str) -> Result<CookedMesh, String>) -> Result<(), String> {
    let updates: Vec<_> = world.query_filtered::<(Entity, Option<&ParticleSystem3D>, Option<&SerializedParticleModules3D>, Option<&BoundParticleModules3D>, Option<&ParticleModules3D>),
        (Or<(With<SerializedParticleModules3D>, With<BoundParticleModules3D>)>, Allow<Disabled>)>().iter(world).filter_map(|(entity, emitter, authored, old, runtime)| {
        let authored = emitter.and(authored);
        match authored {
            Some(authored) if old.is_none_or(|old| old.revision != revision || old.project.as_deref() != project || old.authored != *authored) || runtime.is_none() => Some((entity, Some(authored.clone()))),
            None if old.is_some() => Some((entity, None)),
            _ => None,
        }
    }).collect();
    let mut resolved = HashMap::<_, Result<ParticleModules3D, String>>::new();
    let mut errors = Vec::new();
    for (entity, authored) in updates {
        let Some(authored) = authored else {
            world.entity_mut(entity).remove::<(BoundParticleModules3D, ParticleModules3D)>();
            continue;
        };
        let mut runtime = authored.to_runtime(None);
        let mut mesh_problem = None;
        if authored.mesh_is_bound() {
            let guid = authored.mesh_guid.filter(|guid| !guid.is_zero());
            let key = (guid, authored.mesh_path.clone(), authored.render_mesh);
            let prepared = resolved.entry(key).or_insert_with(|| {
                let mesh = load(guid, &authored.mesh_path)?;
                let prepared = authored.to_runtime(Some(&mesh));
                if prepared.mesh.is_none() || authored.render_mesh && prepared.render_mesh.is_none() {
                    return Err("mesh has no valid indexed particle geometry".into());
                }
                Ok(prepared)
            });
            match prepared {
                Ok(prepared) => { runtime.mesh.clone_from(&prepared.mesh); runtime.render_mesh.clone_from(&prepared.render_mesh); }
                Err(error) => {
                    errors.push(format!("ParticleSystem3D {entity:?} mesh {:?} ({:?}): {error}", guid, authored.mesh_path));
                    mesh_problem = Some(error.clone());
                }
            }
        }
        world.entity_mut(entity).insert((runtime, BoundParticleModules3D { authored, revision, project: project.map(Path::to_path_buf), mesh_problem }));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}
