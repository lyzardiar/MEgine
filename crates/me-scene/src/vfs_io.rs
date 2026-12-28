//! Scene archive loading from the same project mount used by the runtime.

#[cfg(feature = "ron-format")]
use crate::format::decode_scene_ron;
use crate::format::{SceneAsset, SceneFormatError, decode_scene_bin, try_restore_scene_snapshot};
use me_ecs::{Entity, World};
use me_platform::vfs::{Vfs, VfsError};
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum SceneVfsError {
    #[error("read scene {path}: {source}")]
    Read { path: String, source: VfsError },
    #[error("decode or restore scene {path}: {source}")]
    Scene { path: String, source: SceneFormatError },
    #[error("load 2D physics materials for {path}: {reason}")]
    PhysicsMaterials { path: String, reason: String },
    #[error("unsupported scene path {0}: expected .mscene.ron or .mscene.bin")]
    Extension(String),
}

pub fn load_scene_from_vfs(vfs: &Vfs, path: &str) -> Result<SceneAsset, SceneVfsError> {
    let bytes = vfs.read_bytes(path).map_err(|source| SceneVfsError::Read { path: path.into(), source })?;
    let result = if path.ends_with(".mscene.bin") {
        decode_scene_bin(&bytes)
    } else if path.ends_with(".mscene.ron") {
        #[cfg(feature = "ron-format")]
        {
            std::str::from_utf8(&bytes).map_err(|error| SceneFormatError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, error)))
                .and_then(decode_scene_ron)
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err(SceneFormatError::Binary("RON scene format support is disabled; expected .mscene.bin".into()))
        }
    } else {
        return Err(SceneVfsError::Extension(path.into()));
    };
    let mut scene = result.map_err(|source| SceneVfsError::Scene { path: path.into(), source })?;
    if scene.needs_render_texture_guid_backfill() && let Ok(index) = me_asset::RenderTextureAssetIndex::from_mounted_vfs(vfs) {
        scene.backfill_render_texture_guids(&index);
    }
    Ok(scene)
}

/// Decode and validate before replacing the current World scene.
pub fn restore_scene_from_vfs(world: &mut World, vfs: &Vfs, path: &str) -> Result<HashMap<u64, Entity>, SceneVfsError> {
    let scene = load_scene_from_vfs(vfs, path)?;
    let materials = crate::physics_material_2d::prepare_vfs(vfs, &scene)
        .map_err(|reason| SceneVfsError::PhysicsMaterials { path: path.into(), reason })?;
    let entities = try_restore_scene_snapshot(world, &scene).map_err(|source| SceneVfsError::Scene { path: path.into(), source })?;
    materials.install(world);
    crate::set_navmesh_runtime_vfs(world, std::sync::Arc::new(vfs.clone()));
    Ok(entities)
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::{SceneName, UiText, format::encode_scene_bin};
    use me_platform::vfs::MemoryMount;
    use std::sync::Arc;

    #[test]
    fn production_fa_scene_restores_from_vfs_ron_and_binary() {
        const RON: &str = "assets/scenes/Main.mscene.ron";
        const BIN: &str = "assets/scenes/Main.mscene.bin";
        const BROKEN: &str = "assets/scenes/Broken.mscene.bin";
        let mut world = World::new();
        world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            SceneName("Wrap_FA03_Mixed85".into()),
            UiText { text: "Play 按钮测试 OK".into(), ..Default::default() },
        ));
        let mut authored = crate::capture_scene_snapshot(&mut world, "Canvas Font Assets");
        authored.entities[0].stable_id = 301;
        let ron_bytes = ron::to_string(&authored).unwrap().into_bytes();

        let mount = Arc::new(MemoryMount::new());
        mount.insert(RON, ron_bytes).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let authored = load_scene_from_vfs(&vfs, RON).unwrap();
        assert_eq!(authored.schema_version, crate::SCENE_SCHEMA_VERSION);
        mount.insert(BIN, encode_scene_bin(&authored).unwrap()).unwrap();
        mount.insert(BROKEN, b"MSCENE25".to_vec()).unwrap();
        assert_eq!(load_scene_from_vfs(&vfs, BIN).unwrap(), authored);

        let mut world = World::new();
        for path in [RON, BIN] {
            let ids = restore_scene_from_vfs(&mut world, &vfs, path).unwrap();
            let entity = ids[&301];
            assert_eq!(world.get::<SceneName>(entity).unwrap().0, "Wrap_FA03_Mixed85");
            assert_eq!(world.get::<UiText>(entity).unwrap().text, "Play 按钮测试 OK");
            assert!(matches!(
                restore_scene_from_vfs(&mut world, &vfs, BROKEN),
                Err(SceneVfsError::Scene { source: SceneFormatError::UnsupportedVersion(25), .. })
            ));
            assert!(world.get::<UiText>(entity).is_some());
        }
    }
}
