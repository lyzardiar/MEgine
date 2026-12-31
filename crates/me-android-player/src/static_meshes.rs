//! Bind cooked models from the verified Android payload.
use std::collections::{HashMap, hash_map::Entry};

#[cfg(target_os = "android")]
use std::sync::Arc;
#[cfg(target_os = "android")]
use me_asset::gltf_skin::{ModelAlbedo, PrecompiledGltfModel};
use me_ecs::{Entity, World, bevy_ecs::{entity_disabling::Disabled, query::{Allow, With, Without}}};
#[cfg(target_os = "android")]
use me_platform::{Vfs, VfsError};
#[cfg(target_os = "android")]
use me_project::web_bundle::STATIC_MESH_DIR;
#[cfg(target_os = "android")]
use me_render::SceneRenderer;
use me_project::web_bundle::static_mesh_key;
use me_render::{MeshRenderer, SkinnedMesh3D};
use me_scene::{scene_switch::RuntimePrefabRenderChanges, skinning_3d::StaticMesh3D};

pub(crate) struct StaticMeshes {
    #[cfg(target_os = "android")]
    vfs: Arc<Vfs>,
    resident: HashMap<String, u32>,
}

impl StaticMeshes {
    #[cfg(target_os = "android")]
    pub(crate) fn new(vfs: Arc<Vfs>, world: &mut World, renderer: &mut SceneRenderer) -> Result<Self, String> {
        let mut meshes = Self { vfs: Arc::clone(&vfs), resident: HashMap::new() };
        meshes.bind_startup(world, |key| upload(&vfs, renderer, key))?;
        Ok(meshes)
    }

    #[cfg(target_os = "android")]
    pub(crate) fn sync(&mut self, world: &mut World, renderer: &mut SceneRenderer) -> Result<bool, String> {
        let vfs = Arc::clone(&self.vfs);
        self.bind_pending(world, |key| upload(&vfs, renderer, key))
    }

    fn bind_startup(&mut self, world: &mut World, upload: impl FnMut(&str) -> Result<u32, String>) -> Result<bool, String> {
        let entities: Vec<_> = world.query_filtered::<Entity, (With<StaticMesh3D>, With<MeshRenderer>, Without<SkinnedMesh3D>, Allow<Disabled>)>()
            .iter(world).collect();
        let changed = self.bind(world, entities, upload)?;
        world.resource_mut::<RuntimePrefabRenderChanges>().0.clear();
        Ok(changed)
    }

    fn bind_pending(&mut self, world: &mut World, upload: impl FnMut(&str) -> Result<u32, String>) -> Result<bool, String> {
        let pending = std::mem::take(&mut world.resource_mut::<RuntimePrefabRenderChanges>().0);
        self.bind(world, pending.into_iter().flat_map(|(entities, _)| entities), upload)
    }

    fn bind(&mut self, world: &mut World, entities: impl IntoIterator<Item = Entity>, mut upload: impl FnMut(&str) -> Result<u32, String>) -> Result<bool, String> {
        let mut changed = false;
        for entity in entities {
            let Ok(row) = world.get_entity(entity) else { continue; };
            if row.contains::<SkinnedMesh3D>() { continue; }
            let (Some(binding), Some(mesh)) = (row.get::<StaticMesh3D>(), row.get::<MeshRenderer>()) else { continue; };
            let Some(key) = static_mesh_key(&binding.model_path, binding.model_guid)
                .map_err(|error| format!("static model {:?}: {error}", binding.model_path))? else { continue; };
            let mesh_id = match self.resident.entry(key) {
                Entry::Occupied(slot) => *slot.get(),
                Entry::Vacant(slot) => {
                    let mesh_id = upload(slot.key())?;
                    *slot.insert(mesh_id)
                }
            };
            if mesh.mesh_id == mesh_id { continue; }
            world.get_mut::<MeshRenderer>(entity).expect("queried mesh renderer").mesh_id = mesh_id;
            changed = true;
        }
        Ok(changed)
    }
}

#[cfg(target_os = "android")]
fn upload(vfs: &Vfs, renderer: &mut SceneRenderer, key: &str) -> Result<u32, String> {
    let path = format!("{STATIC_MESH_DIR}/{key}.mcook");
    let bytes = vfs.read_shared_bytes(&path).map_err(|error| format!("read {path}: {error}"))?;
    let decoded = |error| format!("decode {path}: {error}");
    let model = bytes.starts_with(me_base::MEBIN_MAGIC).then(|| PrecompiledGltfModel::decode_bin(&bytes)).transpose().map_err(decoded)?;
    let geometry;
    let mesh = if let Some(model) = &model {
        if model.skin.is_some() { return Err(format!("{path}: static model contains a skin")); }
        &model.mesh
    } else {
        geometry = me_asset::decode_cooked_mesh_bytes(&bytes).map_err(decoded)?;
        &geometry
    };
    if mesh.vertices.is_empty() || mesh.indices.is_empty() { return Err(format!("{path}: cooked mesh has no indexed geometry")); }
    if mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len()) {
        return Err(format!("{path}: cooked mesh index is outside the vertex array"));
    }
    let name = std::path::Path::new(key).file_stem().and_then(|name| name.to_str()).unwrap_or("Model");
    let mesh_id = renderer.upload_named_mesh(name, Some(key.into()), mesh).ok_or_else(|| format!("upload {path}: GPU mesh allocation failed"))?;
    if let Some(model) = model {
        if let Err(error) = renderer.bind_model_sections(mesh_id, &model) { tracing::warn!(%path, %error, "Static model materials unavailable"); }
    } else {
        let path = format!("{STATIC_MESH_DIR}/{key}.albedo");
        if let Err(error) = bind_albedo(vfs, renderer, mesh_id, &path) { tracing::warn!(%path, %error, "Static model base map unavailable"); }
    }
    Ok(mesh_id)
}

#[cfg(target_os = "android")]
fn bind_albedo(vfs: &Vfs, renderer: &mut SceneRenderer, mesh_id: u32, path: &str) -> Result<(), String> {
    let bytes = match vfs.read_shared_bytes(path) {
        Ok(bytes) => bytes,
        Err(VfsError::NotFound(_)) => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    let image = ModelAlbedo::from_encoded(bytes.to_vec())?;
    renderer.bind_model_albedo(mesh_id, Some(&image)).map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(path: &str) -> StaticMesh3D { StaticMesh3D { model_guid: None, model_path: path.into() } }

    #[test]
    fn reuses_startup_upload_and_only_binds_queued_instances() {
        let mut world = World::new();
        world.init_resource::<RuntimePrefabRenderChanges>();
        let mut meshes = StaticMeshes { #[cfg(target_os = "android")] vfs: Arc::new(Vfs::new()), resident: HashMap::new() };
        let first = world.spawn((binding("assets/props/a.glb"), MeshRenderer::default())).id();
        let disabled = world.spawn((binding(r"assets\props\.\a.glb"), MeshRenderer::default(), Disabled)).id();
        let skinned = world.spawn((binding("assets/props/skinned.glb"), MeshRenderer::default(), SkinnedMesh3D::default())).id();
        world.resource_mut::<RuntimePrefabRenderChanges>().0.push((vec![first], Default::default()));
        let mut uploads = Vec::new();
        let mut upload = |key: &str| {
            uploads.push(key.to_owned());
            Ok(16 + uploads.len() as u32)
        };
        assert!(meshes.bind_startup(&mut world, &mut upload).unwrap());
        assert!(world.resource::<RuntimePrefabRenderChanges>().0.is_empty());

        let later = world.spawn((binding("assets/props/a.glb"), MeshRenderer::default())).id();
        let bolt = world.spawn((binding("assets/props/bolt.glb"), MeshRenderer::default())).id();
        let unqueued = world.spawn((binding("assets/props/unqueued.glb"), MeshRenderer::default())).id();
        let removed = world.spawn((binding("assets/props/removed.glb"), MeshRenderer::default())).id();
        world.despawn(removed);
        world.resource_mut::<RuntimePrefabRenderChanges>().0.push((vec![later, bolt, removed], Default::default()));
        assert!(meshes.bind_pending(&mut world, &mut upload).unwrap());
        assert!(!meshes.bind_pending(&mut world, &mut upload).unwrap());
        assert_eq!(uploads, ["assets/props/a.glb", "assets/props/bolt.glb"]);
        for entity in [first, disabled, later] { assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, 17); }
        assert_eq!(world.get::<MeshRenderer>(bolt).unwrap().mesh_id, 18);
        for entity in [unqueued, skinned] { assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, MeshRenderer::default().mesh_id); }
    }
}
