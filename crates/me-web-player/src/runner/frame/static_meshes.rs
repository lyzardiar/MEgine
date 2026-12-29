//! Mount cooked static meshes and optional environment data from the Web scene package.
use std::{collections::{BTreeMap, btree_map::Entry}, sync::Arc};
use me_asset::gltf_skin::ModelAlbedo;

use me_ecs::{Entity, World, bevy_ecs::{entity_disabling::Disabled, query::Allow}};
use me_platform::{Vfs, VfsError};
use me_project::web_bundle::{PROJECT_ENVIRONMENT_KEY, STATIC_MESH_DIR};
use me_render::{MeshRenderer, SceneEnvironment, pbr_pipeline::MODEL_SOURCE_ALBEDO};
use me_scene::{MeshTextureRefs, skinning_3d::StaticMesh3D};

#[derive(Default)]
pub(super) struct Model {
    entities: Vec<Entity>,
    pub(super) albedo: Option<String>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(super) struct MountedMaterials {
    albedos: Vec<(u32, String)>,
    models: Vec<(u32, me_asset::gltf_skin::CookedGltfModel)>,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn mount(world: &mut World, renderer: &mut me_render::SceneRenderer, vfs: &Vfs, models: BTreeMap<String, Model>) -> Result<MountedMaterials, String> {
    use me_asset::gltf_skin::PrecompiledGltfModel;

    let mut mounted = Vec::with_capacity(models.len());
    for (model_path, model) in models {
        let path = format!("{STATIC_MESH_DIR}/{model_path}.mcook");
        let bytes = vfs.read_shared_bytes(&path).map_err(|error| format!("read {path}: {error}"))?;
        let decoded = |error| format!("decode {path}: {error}");
        let sections = bytes.starts_with(me_base::MEBIN_MAGIC).then(|| PrecompiledGltfModel::decode_bin(&bytes)).transpose().map_err(decoded)?;
        let geometry;
        let mesh = if let Some(model) = &sections {
            if model.skin.is_some() { return Err(format!("{path}: static model contains a skin")); }
            &model.mesh
        } else {
            geometry = me_asset::decode_cooked_mesh_bytes(&bytes).map_err(decoded)?;
            &geometry
        };
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err(format!("{path}: cooked mesh has no indexed geometry"));
        }
        if mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len()) {
            return Err(format!("{path}: cooked mesh index is outside the vertex array"));
        }
        let name = std::path::Path::new(&model_path).file_stem().and_then(|name| name.to_str()).unwrap_or("Model").to_owned();
        let mesh_id = renderer.upload_named_mesh(name, Some(model_path), mesh)
            .ok_or_else(|| format!("upload {path}: GPU mesh allocation failed"))?;
        mounted.push((mesh_id, model, sections));
    }

    let mut materials = MountedMaterials::default();
    for (mesh_id, model, sections) in mounted {
        for entity in model.entities {
            world.get_mut::<MeshRenderer>(entity).expect("queried mesh renderer").mesh_id = mesh_id;
        }
        if let Some(sections) = sections { materials.models.push((mesh_id, sections)); }
        else if let Some(path) = model.albedo { materials.albedos.push((mesh_id, path)); }
    }
    Ok(materials)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn bind_albedos(renderer: &mut me_render::SceneRenderer, vfs: &Vfs, materials: MountedMaterials) {
    for (mesh_id, path) in materials.albedos {
        let result = read_model_albedo(vfs, &path)
            .and_then(|image| image.ok_or_else(|| "Embedded Base Map is missing. Using the base-color factor.".into()))
            .and_then(|image| renderer.bind_model_albedo(mesh_id, Some(&image)).map_err(str::to_owned));
        if let Err(error) = result { web_sys::console::warn_1(&format!("[MEngine] {path}: {error}").into()); }
    }
    for (mesh_id, model) in materials.models {
        if let Err(error) = renderer.bind_model_sections(mesh_id, &model) {
            web_sys::console::warn_1(&format!("[MEngine] Static mesh {mesh_id}: {error}").into());
        }
    }
}

fn read_model_albedo(vfs: &Vfs, path: &str) -> Result<Option<ModelAlbedo>, String> {
    read_optional(vfs, path)?.map(|bytes| ModelAlbedo::from_encoded(bytes.to_vec())).transpose()
}

pub(super) fn model_entities(world: &mut World, scene_path: &str) -> Result<BTreeMap<String, Model>, String> {
    let mut models = BTreeMap::<String, Model>::new();
    for (entity, binding, mesh, refs) in world.query_filtered::<(Entity, &StaticMesh3D, &MeshRenderer, Option<&MeshTextureRefs>), Allow<Disabled>>().iter(world) {
        let Some(key) = me_project::web_bundle::static_mesh_key(&binding.model_path, binding.model_guid)
            .map_err(|error| format!("{scene_path}: static mesh {}: {error}", binding.model_path))? else { continue; };
        let albedo = mesh.albedo_tex == MODEL_SOURCE_ALBEDO && refs.is_none_or(|refs| refs.base.is_none());
        let entry = models.entry(key);
        let path = match &entry {
            Entry::Occupied(row) if row.get().albedo.is_some() => None,
            _ if albedo => Some(format!("{STATIC_MESH_DIR}/{}.albedo", entry.key())),
            _ => None,
        };
        let model = entry.or_default();
        model.entities.push(entity);
        if path.is_some() { model.albedo = path; }
    }
    Ok(models)
}

pub(super) fn read_environment(vfs: &Vfs, scene_path: &str) -> Result<(Option<SceneEnvironment>, Option<Arc<[u8]>>), String> {
    let scene_path = me_platform::vfs::normalize_virtual_path(scene_path).map_err(|error| format!("{scene_path}: {error}"))?;
    let scene = read_environment_pair(vfs, &scene_path)?;
    if scene.0.is_some() || scene.1.is_some() { return Ok(scene); }
    read_environment_pair(vfs, PROJECT_ENVIRONMENT_KEY)
}

fn read_environment_pair(vfs: &Vfs, key: &str) -> Result<(Option<SceneEnvironment>, Option<Arc<[u8]>>), String> {
    let json_path = format!("{key}.environment.json");
    let env = read_optional(vfs, &json_path)?.map(|bytes| {
        serde_json::from_slice(&bytes).map_err(|error| format!("decode {json_path}: {error}"))
    }).transpose()?;
    let hdr_path = format!("{key}.environment.rgba16f");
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
        assert_eq!(models["assets/props/a.glb"].entities.len(), 2);

        let guid = AssetGuid::from_bytes([1; 16]);
        let id = world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: Some(guid), model_path: String::new() }, Disabled)).id();
        assert_eq!(model_entities(&mut world, SCENE).unwrap()[&format!("by-guid/{guid}")].entities, vec![id]);
        world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: None, model_path: "../file.glb".into() }));
        let Err(error) = model_entities(&mut world, SCENE) else { panic!("path traversal must fail"); };
        assert!(error.contains(SCENE) && error.contains("../file.glb"));
    }

    #[test]
    fn static_albedo_selection_keeps_project_overrides_and_disabled_instances() {
        let mut world = World::new();
        let binding = StaticMesh3D { model_guid: None, model_path: "assets/tree.glb".into() };
        let marked = MeshRenderer { albedo_tex: MODEL_SOURCE_ALBEDO, ..Default::default() };
        world.spawn((binding.clone(), marked, Disabled));
        world.spawn((binding.clone(), MeshRenderer::default()));
        let override_binding = StaticMesh3D { model_path: "assets/override.glb".into(), ..binding.clone() };
        world.spawn((override_binding, marked, MeshTextureRefs {
            base: Some(me_scene::MeshTextureRef { guid: None, path: "assets/override.png".into() }),
            ..Default::default()
        }));
        world.spawn((StaticMesh3D { model_path: "assets/plain.glb".into(), ..binding }, MeshRenderer::default()));
        let groups = model_entities(&mut world, SCENE).unwrap();
        assert_eq!(groups["assets/tree.glb"].entities.len(), 2);
        assert_eq!(groups["assets/tree.glb"].albedo.as_deref(), Some("Library/Cache/web_mesh/assets/tree.glb.albedo"));
        assert!(groups["assets/override.glb"].albedo.is_none());
        assert!(groups["assets/plain.glb"].albedo.is_none());
    }

    #[test]
    fn static_albedo_sidecar_accepts_encoded_png_and_legacy_absence() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let path = format!("{STATIC_MESH_DIR}/assets/tree.glb.albedo");
        assert!(read_model_albedo(&vfs, &path).unwrap().is_none());

        mount.insert(&path, b"invalid image".to_vec()).unwrap();
        assert!(read_model_albedo(&vfs, &path).is_err());

        let pixels = image::RgbaImage::from_pixel(2, 1, image::Rgba([32, 64, 96, 128]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(pixels.clone()).write_to(&mut encoded, image::ImageFormat::Png).unwrap();
        mount.insert(&path, encoded.into_inner()).unwrap();
        assert_eq!(read_model_albedo(&vfs, &path).unwrap().unwrap().decode().unwrap(), pixels);
    }

    #[test]
    fn optional_environment_parses_settings_and_reports_invalid_sidecar_paths() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        assert_eq!(read_environment(&vfs, SCENE).unwrap(), (None, None));

        let project = SceneEnvironment { ambient_intensity: 0.5, ..Default::default() };
        mount.insert(&format!("{PROJECT_ENVIRONMENT_KEY}.environment.json"), serde_json::to_vec(&project).unwrap()).unwrap();
        assert_eq!(read_environment(&vfs, SCENE).unwrap(), (Some(project), None));
        let project_hdr = format!("{PROJECT_ENVIRONMENT_KEY}.environment.rgba16f");
        mount.insert(&project_hdr, vec![0; 8]).unwrap();
        assert!(read_environment(&vfs, SCENE).unwrap_err().contains(&project_hdr));

        let json_path = format!("{SCENE}.environment.json");
        mount.insert(&json_path, b"invalid JSON".to_vec()).unwrap();
        assert!(read_environment(&vfs, SCENE).unwrap_err().contains(&json_path));
        let env = SceneEnvironment { ambient_intensity: 0.75, ..Default::default() };
        mount.insert(&json_path, serde_json::to_vec(&env).unwrap()).unwrap();
        assert_eq!(read_environment(&vfs, SCENE).unwrap(), (Some(env), None));
        assert_eq!(read_environment(&vfs, r"assets\scenes\.\main.mscene.ron").unwrap(), (Some(env), None));

        let hdr_only = "assets/scenes/HdrOnly.mscene.bin";
        let expected = me_render::prepared_env_hdr_byte_len();
        mount.insert(&format!("{hdr_only}.environment.rgba16f"), vec![0; expected]).unwrap();
        let (env, hdr) = read_environment(&vfs, hdr_only).unwrap();
        assert!(env.is_none());
        assert_eq!(hdr.unwrap().len(), expected);

        let hdr_path = format!("{SCENE}.environment.rgba16f");
        mount.insert(&hdr_path, vec![0; 8]).unwrap();
        let error = read_environment(&vfs, SCENE).unwrap_err();
        assert!(error.contains(&hdr_path) && error.contains("got 8"));
    }
}
