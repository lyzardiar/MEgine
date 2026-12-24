use super::{decode_scene_bin, encode_scene_bin, read_binary_scene_preview};
use crate::{MeshTextureRef, MeshTextureRefs, format::{SCENE_SCHEMA_VERSION, capture_scene_snapshot, decode_scene_ron, restore_scene_snapshot}};
use me_base::AssetGuid;
use me_ecs::{LocalTransform, World};
use me_render::{MeshRenderer, pbr_pipeline::MODEL_SOURCE_ALBEDO};

#[test]
fn mesh_textures_round_trip_sources_without_resident_layers() {
    let base = MeshTextureRef { guid: Some(AssetGuid::from_bytes([7; 16])), path: "assets/stone.png".into() };
    let normal = MeshTextureRef { guid: None, path: "assets/stone-n.png".into() };
    for (base_ref, normal_ref) in [(Some(base.clone()), None), (None, Some(normal.clone())), (Some(base), Some(normal)), (None, None)] {
        let refs = MeshTextureRefs { base: base_ref, normal: normal_ref, ..Default::default() };
        let mut world = World::new();
        let owner = world.spawn((LocalTransform::IDENTITY, MeshRenderer {
            albedo_tex: MODEL_SOURCE_ALBEDO, normal_tex: 41, orm_tex: 5, emissive_tex: 6, ..Default::default()
        }, refs.clone())).id();
        let mut snapshot = capture_scene_snapshot(&mut world, "Mesh textures");
        let row = &mut snapshot.entities[0];
        let mesh = row.mesh.as_mut().unwrap();
        let expected = (if refs.base.is_some() { 0 } else { MODEL_SOURCE_ALBEDO }, if refs.normal.is_some() { 0 } else { 41 });
        assert_eq!((mesh.albedo_tex, mesh.normal_tex), expected);
        assert_eq!(row.mesh_textures.as_ref(), (!refs.is_empty()).then_some(&refs));
        assert_eq!(world.get::<MeshRenderer>(owner).unwrap().normal_tex, 41);

        let bytes = encode_scene_bin(&snapshot).unwrap();
        assert!(bytes.starts_with(super::SCENE_BIN_MAGIC));
        let preview = read_binary_scene_preview(&bytes, 1, || false).unwrap();
        assert!(!preview[0].unsupported_mesh_components);
        assert_eq!(preview[0].mesh_textures.as_ref(), (!refs.is_empty()).then_some(&refs));
        let ron = ron::to_string(&snapshot).unwrap();
        for mut loaded in [decode_scene_bin(&bytes).unwrap(), decode_scene_ron(&ron).unwrap()] {
            assert_eq!(loaded, snapshot);
            // A hand-edited document can still contain an obsolete layer beside a valid source.
            let stale = loaded.entities[0].mesh.as_mut().unwrap();
            if refs.base.is_some() { stale.albedo_tex = 77; }
            if refs.normal.is_some() { stale.normal_tex = 78; }
            let mut reopened = World::new();
            let restored = restore_scene_snapshot(&mut reopened, &loaded)[&owner.to_bits()];
            let live = reopened.get::<MeshRenderer>(restored).unwrap();
            assert_eq!((live.albedo_tex, live.normal_tex), expected);
            assert_eq!((live.orm_tex, live.emissive_tex), (5, 6));
            assert_eq!(reopened.get::<MeshTextureRefs>(restored), (!refs.is_empty()).then_some(&refs));
        }
    }
}

#[test]
fn mesh_textures_require_a_mesh_on_capture_and_restore() {
    let refs = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: None, path: "assets/check.png".into() }), ..Default::default()
    };
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, refs.clone())).id();
    let mut snapshot = capture_scene_snapshot(&mut world, "Orphan");
    assert!(snapshot.entities[0].mesh_textures.is_none());
    snapshot.entities[0].mesh_textures = Some(refs);
    let restored = restore_scene_snapshot(&mut world, &snapshot)[&entity.to_bits()];
    assert!(world.get::<MeshTextureRefs>(restored).is_none());
}

#[test]
#[ignore = "set ME_MSCENE88_PROBE to a scene saved by the v88 writer"]
fn mesh_textures_load_original_mscene88_probe() {
    let path = std::env::var_os("ME_MSCENE88_PROBE").expect("ME_MSCENE88_PROBE must name a v88 scene");
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(b"MSCENE88"));
    let loaded = decode_scene_bin(&bytes).unwrap();
    assert_eq!(loaded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(loaded.entities.iter().all(|row| row.mesh_textures.is_none()));
    assert_eq!(decode_scene_bin(&encode_scene_bin(&loaded).unwrap()).unwrap(), loaded);
}
