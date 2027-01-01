//! Final layout before 2D material identities and path hints (MSCENE89).

use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v93::decode_scene_layout_v93;
use super::v73::archive_scene;
use super::v91::{ImageV91, TextV91};
use crate::format::*;
use crate::mesh_textures::MeshTextureRefsV93;

archive_scene!(@controls [super::input_field_v84::InputFieldV92] [ImageV91] [TextV91]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV89, SceneV89,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>,
    animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<MeshTextureRefsV93>);

crate::format::binary::preview::preview_reader!(preview_v89, ArchivedSceneV89, 89, ImageV91, row =>
    crate::format::binary::preview::read_option::<MeshTextureRefsV93>(&row.mesh_textures)?.map(Into::into));

pub(in crate::format) fn decode_bin_v89(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout_v93!(payload, 89, ArchivedSceneV89, SceneV89, navmesh_surface_3d,
        nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image, constant_force_2d,
        relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller,
        collider_material_3d, static_mesh_3d, prefab_audio_tracked);
    Err(SceneFormatError::Binary("unrecognized MSCENE89 entity layout".into()))
}

#[test]
fn physics_material_mscene89_keeps_inline_bits_mesh_and_audio_tracking() {
    let refs_v93 = MeshTextureRefsV93 {
        base: Some(crate::MeshTextureRef { guid: None, path: "assets/stone.png".into() }),
        normal: None,
    };
    let refs: crate::MeshTextureRefs = refs_v93.clone().into();
    // A non-empty in-memory GUID must never change the frozen collider layouts.
    let material = Some(me_base::AssetGuid([19; 16]));
    let mut old = SceneV89 {
        schema_version: 89,
        entities: vec![
            EntityV89 {
                stable_id: 7,
                name: "inline".into(),
                collider_2d: Some(Collider2D {
                    friction: 0.75, restitution: 0.1, material, ..Default::default()
                }.into()),
                tilemap_collider_2d: Some(SerializedTilemapCollider2D {
                    friction: 0.375, restitution: -0.0, material, ..Default::default()
                }),
                mesh: Some(SerializedMeshRenderer::from(&MeshRenderer::default())),
                mesh_textures: Some(refs_v93),
                prefab_audio_tracked: true,
                ..Default::default()
            },
            EntityV89 { stable_id: 8, name: "empty".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE89".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = binary::read_binary_scene_preview(&bytes, 2, || false).unwrap();
    assert_eq!(preview[0].mesh_textures.as_ref(), Some(&refs));
    assert_eq!(preview[1].stable_id, 8);
    old.entities[0].collider_2d.as_mut().unwrap().material = None;
    old.entities[0].tilemap_collider_2d.as_mut().unwrap().material = None;
    assert_eq!(&bytes[8..], rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap().as_slice());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let row = &scene.entities[0];
    assert!(row.canvas_renderer.is_none());
    assert!(row.prefab_audio_tracked);
    assert_eq!(row.mesh_textures.as_ref(), Some(&refs));
    assert_eq!(scene.entities[1].name, "empty");
    let collider = row.collider_2d.as_ref().unwrap();
    let tilemap = row.tilemap_collider_2d.unwrap();
    assert_eq!((collider.material, tilemap.material), (None, None));
    assert!(row.collider_2d_material_path.is_empty());
    assert!(row.tilemap_collider_2d_material_path.is_empty());
    assert_eq!(collider.friction.to_bits(), 0.75_f32.to_bits());
    assert_eq!(collider.restitution.to_bits(), 0.1_f32.to_bits());
    assert_eq!(tilemap.friction.to_bits(), 0.375_f32.to_bits());
    assert_eq!(tilemap.restitution.to_bits(), (-0.0_f32).to_bits());
    let mut text_scene = scene.clone();
    text_scene.schema_version = 89;
    let text = ron::to_string(&text_scene).unwrap();
    assert!(!text.contains("material_path"));
    assert!(!text.contains("material:"));
    assert_eq!(decode_scene_ron(&text).unwrap(), scene);
    assert_eq!(decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);
    bytes[..8].copy_from_slice(b"MSCENE90");
    assert!(decode_scene_bin(&bytes).is_err());
}

#[test]
#[ignore = "set ME_MSCENE89_PROBE to a scene saved by the v89 writer"]
fn physics_material_load_original_mscene89_probe() {
    let path = std::env::var_os("ME_MSCENE89_PROBE").expect("a v89 scene path");
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(b"MSCENE89"));
    let loaded = decode_scene_bin(&bytes).unwrap();
    for row in &loaded.entities {
        assert_eq!(row.collider_2d.as_ref().and_then(|c| c.material), None);
        assert_eq!(row.tilemap_collider_2d.and_then(|c| c.material), None);
        assert!(PhysicsMaterial2DPaths::from_record(row).is_none());
    }
    assert_eq!(decode_scene_bin(&encode_scene_bin(&loaded).unwrap()).unwrap(), loaded);
}
