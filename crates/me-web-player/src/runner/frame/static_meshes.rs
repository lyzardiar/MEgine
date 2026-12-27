//! Mount cooked static meshes and optional environment data from the Web scene package.
use std::{collections::BTreeMap, sync::Arc};

use me_ecs::{Entity, World, With, bevy_ecs::{entity_disabling::Disabled, query::Allow}};
use me_platform::{Vfs, VfsError};
use me_render::{MeshRenderer, SceneEnvironment};
use me_scene::skinning_3d::StaticMesh3D;

#[cfg(target_arch = "wasm32")]
pub(super) fn mount(world: &mut World, renderer: &mut me_render::SceneRenderer, vfs: &Vfs, scene_path: &str) -> Result<(), String> {
    let scene_path = me_platform::vfs::normalize_virtual_path(scene_path).map_err(|error| format!("{scene_path}: {error}"))?;
    let models = model_entities(world, &scene_path)?;
    let mut mounted = Vec::with_capacity(models.len());
    for (model_path, entities) in models {
        let path = format!("Library/Cache/web_mesh/{model_path}.mcook");
        let bytes = vfs.read_shared_bytes(&path).map_err(|error| format!("read {path}: {error}"))?;
        let mesh = me_asset::decode_cooked_mesh_bytes(&bytes).map_err(|error| format!("decode {path}: {error}"))?;
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err(format!("{path}: cooked mesh has no indexed geometry"));
        }
        if mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len()) {
            return Err(format!("{path}: cooked mesh index is outside the vertex array"));
        }
        let name = std::path::Path::new(&model_path).file_stem().and_then(|name| name.to_str()).unwrap_or("Model").to_owned();
        let mesh_id = renderer.upload_named_mesh(name, Some(model_path), &mesh)
            .ok_or_else(|| format!("upload {path}: GPU mesh allocation failed"))?;
        mounted.push((mesh_id, entities));
    }

    for (mesh_id, entities) in mounted {
        for entity in entities {
            world.get_mut::<MeshRenderer>(entity).expect("queried mesh renderer").mesh_id = mesh_id;
        }
    }
    Ok(())
}

fn model_entities(world: &mut World, scene_path: &str) -> Result<BTreeMap<String, Vec<Entity>>, String> {
    let mut models = BTreeMap::<String, Vec<Entity>>::new();
    for (entity, model) in world.query_filtered::<(Entity, &StaticMesh3D), (With<MeshRenderer>, Allow<Disabled>)>().iter(world) {
        let key = me_project::web_bundle::static_mesh_key(&model.model_path, model.model_guid)
            .map_err(|error| format!("{scene_path}: static mesh {}: {error}", model.model_path))?;
        if let Some(key) = key { models.entry(key).or_default().push(entity); }
    }
    Ok(models)
}

pub(super) fn read_environment(vfs: &Vfs, scene_path: &str) -> Result<(Option<SceneEnvironment>, Option<Arc<[u8]>>), String> {
    let scene_path = me_platform::vfs::normalize_virtual_path(scene_path).map_err(|error| format!("{scene_path}: {error}"))?;
    let json_path = format!("{scene_path}.environment.json");
    let env = read_optional(vfs, &json_path)?.map(|bytes| {
        serde_json::from_slice(&bytes).map_err(|error| format!("decode {json_path}: {error}"))
    }).transpose()?;
    let hdr_path = format!("{scene_path}.environment.rgba16f");
    let hdr = read_optional(vfs, &hdr_path)?;
    if let Some(bytes) = &hdr {
        let expected = me_render::prepared_env_hdr_byte_len();
        if bytes.len() != expected {
            return Err(format!("{hdr_path}: expected {expected} environment bytes, got {}", bytes.len()));
        }
    }
    Ok((env, hdr))
}

fn read_optional(vfs: &Vfs, path: &str) -> Result<Option<Arc<[u8]>>, String> {
    match vfs.read_shared_bytes(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(VfsError::NotFound(_)) => Ok(None),
        Err(error) => Err(format!("read {path}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::AssetGuid;
    use me_platform::MemoryMount;

    const SCENE: &str = "assets/scenes/main.mscene.ron";

    #[test]
    fn groups_normalized_static_models_and_ignores_empty_unbound_components() {
        let mut world = World::new();
        for model_path in ["assets/props/a.glb", r"assets\props\.\a.glb"] {
            world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: None, model_path: model_path.into() }));
        }
        world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: Some(AssetGuid::ZERO), model_path: String::new() }));
        world.spawn(StaticMesh3D { model_guid: None, model_path: "assets/props/b.glb".into() });
        let models = model_entities(&mut world, SCENE).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models["assets/props/a.glb"].len(), 2);

        let guid = AssetGuid::from_bytes([1; 16]);
        let id = world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: Some(guid), model_path: String::new() }, Disabled)).id();
        assert_eq!(model_entities(&mut world, SCENE).unwrap()[&format!("by-guid/{guid}")], vec![id]);
        world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: None, model_path: "../file.glb".into() }));
        let error = model_entities(&mut world, SCENE).unwrap_err();
        assert!(error.contains(SCENE) && error.contains("../file.glb"));
    }

    #[test]
    fn optional_environment_parses_settings_and_reports_invalid_sidecar_paths() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        assert_eq!(read_environment(&vfs, SCENE).unwrap(), (None, None));

        let json_path = format!("{SCENE}.environment.json");
        mount.insert(&json_path, b"invalid JSON".to_vec()).unwrap();
        assert!(read_environment(&vfs, SCENE).unwrap_err().contains(&json_path));
        let env = SceneEnvironment { ambient_intensity: 0.75, ..Default::default() };
        mount.insert(&json_path, serde_json::to_vec(&env).unwrap()).unwrap();
        assert_eq!(read_environment(&vfs, SCENE).unwrap(), (Some(env), None));
        assert_eq!(read_environment(&vfs, r"assets\scenes\.\main.mscene.ron").unwrap(), (Some(env), None));

        let hdr_path = format!("{SCENE}.environment.rgba16f");
        mount.insert(&hdr_path, vec![0; 8]).unwrap();
        let error = read_environment(&vfs, SCENE).unwrap_err();
        assert!(error.contains(&hdr_path) && error.contains("got 8"));
    }
}
