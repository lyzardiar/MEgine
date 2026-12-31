use super::*;
use me_ecs::{Entity, SceneRecordId, World};
use me_platform::{MemoryMount, Vfs};
use me_project::StagingDir;
use me_render::MeshRenderer;
use std::{fs, path::Path, sync::Arc};

fn fixture() -> (StagingDir, App, Entity, String) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_editor_runtime");
    fs::create_dir_all(&parent).unwrap();
    let stage = StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    let mut app = App::new();
    app.add_plugin(crate::ScenePlugin);
    let world = &mut app.world;
    let owner = world.spawn((SceneRecordId(1), NavMeshSurface3D::default())).id();
    world.spawn((SceneRecordId(2), crate::SceneStatic(true), LocalTransform::default(), WorldTransform::IDENTITY, MeshRenderer { mesh_id: 2, ..Default::default() }));
    let (_, path) = bake_scene_navmesh_3d(world, stage.path(), "Areas", owner, |_| None).unwrap();
    (stage, app, owner, path)
}

fn area(world: &World) -> u8 {
    world.resource::<NavMeshRegistry3D>().effective_mesh().unwrap().polygon_area(0).unwrap()
}

#[test]
fn navmesh_areas_reuse_draft_storage_and_preserve_shared_snapshots() {
    let (stage, mut app, _, _) = fixture();
    let world = &mut app.world;
    let table = |world: &World| world.resource::<NavMeshRegistry3D>().effective_mesh().unwrap().polygon_areas().as_ptr();
    let saved = table(world);
    assert!(set_navmesh_polygon_area_3d(world, 0, 5));
    let draft = table(world);
    assert_ne!(draft, saved);
    let revision = world.resource::<NavMeshRegistry3D>().revision;
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert_eq!(world.resource::<NavMeshRegistry3D>().revision, revision);
    assert!(set_navmesh_polygon_area_3d(world, 0, 6));
    assert_eq!(table(world), draft);
    let snapshot = registry::published_navigation(world).mesh.unwrap();
    assert!(set_navmesh_polygon_area_3d(world, 0, 7));
    assert_ne!(table(world), draft);
    assert_eq!(snapshot.polygon_area(0), Some(6));
    assert_eq!(area(world), 7);
    revert_navmesh_areas_3d(world).unwrap();
    assert_eq!(table(world), saved);
    assert_eq!(area(world), 0);
    assert!(!navmesh_areas_dirty_3d(world));
}

#[test]
fn navmesh_areas_save_revision_and_load_from_mounted_package() {
    let (stage, mut app, owner, original) = fixture();
    let world = &mut app.world;
    let base = fs::read(stage.path().join(&original)).unwrap();
    assert!(!set_navmesh_polygon_area_3d(world, 0, 32));
    assert!(set_navmesh_polygon_area_3d(world, 0, 31));
    assert!(navmesh_areas_dirty_3d(world));
    assert!(set_navmesh_polygon_area_3d(world, 0, 0));
    assert!(!navmesh_areas_dirty_3d(world));
    assert!(set_navmesh_polygon_area_3d(world, 0, 31));
    let (guid, path) = publish_navmesh_areas_3d(world, stage.path(), "Areas", owner).unwrap();
    assert_ne!(path, original);
    assert_eq!(fs::read(stage.path().join(&original)).unwrap(), base);
    let binding = NavMeshSurface3D { asset_guid: Some(guid), asset_path: path.clone(), ..Default::default() };
    world.entity_mut(owner).insert(binding.clone());
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert!(!navmesh_areas_dirty_3d(world));
    assert_eq!(area(world), 31);
    let mount = Arc::new(MemoryMount::new());
    for key in [path.clone(), format!("{path}.meta")] {
        mount.insert(&key, fs::read(stage.path().join(&key)).unwrap()).unwrap();
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let mut player = App::new();
    player.add_plugin(crate::ScenePlugin);
    let world = &mut player.world;
    let surface = world.spawn((SceneRecordId(1), binding)).id();
    set_navmesh_runtime_vfs(world, Arc::new(vfs));
    begin_navigation_play(world, Path::new(""), false);
    assert_eq!(area(world), 31);
    assert!(publish_navmesh_areas_3d(world, stage.path(), "Areas", surface).is_err());
    assert!(revert_navmesh_areas_3d(world).is_err());
    assert_eq!(registry::published_navigation(world).mesh.unwrap().polygon_area(0), Some(31));
    end_navigation_play(world);
}

#[test]
fn navmesh_areas_refresh_preserves_draft_until_revert_on_external_changes() {
    let (stage, mut app, owner, path) = fixture();
    let world = &mut app.world;
    let binary = stage.path().join(&path);
    let sidecar = stage.path().join(format!("{path}.meta"));
    let meta = fs::read(&sidecar).unwrap();
    let (archive, mut areas) = me_nav::decode_navmesh_with_areas(&fs::read(&binary).unwrap()).unwrap();
    assert!(set_navmesh_polygon_area_3d(world, 0, 5));
    fs::write(&sidecar, [meta.as_slice(), b"\n"].concat()).unwrap();
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert_eq!(area(world), 5);
    assert!(world.resource::<NavMeshRegistry3D>().diagnostic.is_some());
    assert!(publish_navmesh_areas_3d(world, stage.path(), "Areas", owner).is_err());
    fs::write(&sidecar, meta).unwrap();
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert!(world.resource::<NavMeshRegistry3D>().diagnostic.is_none());
    areas[0] = 17;
    fs::write(&binary, me_nav::encode_navmesh_with_areas(&archive, &areas).unwrap()).unwrap();
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert!(navmesh_areas_dirty_3d(world));
    assert_eq!(area(world), 5);
    assert!(publish_navmesh_areas_3d(world, stage.path(), "Areas", owner).is_err());
    revert_navmesh_areas_3d(world).unwrap();
    refresh_navmesh_editor_3d(world, stage.path(), |_| None);
    assert!(!navmesh_areas_dirty_3d(world));
    assert_eq!(area(world), 17);
}
