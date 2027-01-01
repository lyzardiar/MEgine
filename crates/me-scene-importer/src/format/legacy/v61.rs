//! Frozen MSCENE61 layout with the spatial audio listener and five-shape Collider2D, before LineRenderer2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;
use super::UiImageBeforeGradient;

archived_scene!(EntityV61, SceneV61, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, None, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>);

pub(in crate::format) fn decode_bin_v61(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV61, Error>(payload).map_err(super::common::binary_error)?;
    let version = u32::from(root.schema_version);
    if version != 61 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE61 entity layout".into()));
    }
    let row: SceneV61 = rkyv::deserialize::<_, Error>(root).map_err(super::common::binary_error)?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

#[test]
fn edge_archive_migrates_mscene61_five_shapes() {
    use me_app::App;
    use me_base::Vec2;
    use me_physics::{ColliderShape2D, PhysicsPlugin, QueryFilter2D, sync_bodies_and_colliders_2d};

    let shapes = [
        ColliderShape2D::Cuboid { half_extents: [0.5; 2] },
        ColliderShape2D::Ball { radius: 0.5 },
        ColliderShape2D::CapsuleX { half_height: 0.5, radius: 0.5 },
        ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 },
        ColliderShape2D::Polygon { vertices: vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] },
    ];
    let colliders = shapes.map(|shape| Collider2D { shape, friction: 0.75, restitution: 0.25, density: 0.5, collision_mask: 3, ..Default::default() });
    let scene = SceneV61 {
        schema_version: 61, name: "Five old shapes".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: colliders.iter().enumerate().map(|(i, collider)| EntityV61 {
            stable_id: u64::try_from(i).unwrap() + 1, parent_id: (i != 0).then_some(1), active: true,
            translation: [i as f32 * 4.0, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            collider_2d: Some(collider.clone().into()), audio_listener: (i == 0).then_some(SerializedAudioListener { enabled: false }),
            prefab_link: (i == 0).then(|| crate::SerializedPrefabLink {
                source: crate::PrefabSourceRef { guid: None, path: "assets/base.prefab.ron".into() },
                instance_root_id: 1, source_entity_id: 10, overridden_fields: ["collider_2d.shape".into()].into(),
            }),
            ..Default::default()
        }).collect(),
    };
    let mut bytes = b"MSCENE61".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    let actual = decode_scene_bin(&bytes).unwrap();
    assert_eq!(actual.schema_version, SCENE_SCHEMA_VERSION);
    for (row, collider) in actual.entities.iter().zip(&colliders) { assert_eq!(row.collider_2d.as_ref(), Some(collider)); }
    let mut expected_link = scene.entities[0].prefab_link.clone().unwrap();
    expected_link.overridden_fields.insert("@components-before-95.61".into());
    assert_eq!(actual.entities[0].prefab_link, Some(expected_link));
    assert_eq!(actual.entities[0].audio_listener, Some(SerializedAudioListener { enabled: false }));
    let resaved = encode_scene_bin(&actual).unwrap();
    assert!(resaved.starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&resaved).unwrap(), actual);
    let mut legacy_ron = actual.clone();
    legacy_ron.schema_version = 61;
    assert_eq!(decode_scene_ron(&ron::to_string(&legacy_ron).unwrap()).unwrap(), actual);
    for bytes in [&bytes[..8], &bytes[..bytes.len() / 2], &resaved[..8], &resaved[..resaved.len() / 2]] {
        assert!(matches!(decode_scene_bin(bytes), Err(SceneFormatError::Binary(_))));
    }
    bytes[..8].copy_from_slice(b"MSCENEXX");
    assert!(matches!(decode_scene_bin(&bytes), Err(SceneFormatError::Binary(reason)) if reason.contains("unknown MSCENE")));

    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let entities = restore_scene_snapshot(&mut app.world, &actual);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    for (row, toi) in actual.entities.iter().zip([2.5, 2.5, 2.5, 2.0, 2.5]) {
        let hit = physics.raycast(Vec2::new(row.translation[0], 3.0), Vec2::NEG_Y, 4.0, true, QueryFilter2D::default()).unwrap();
        assert_eq!(hit.entity, entities[&row.stable_id]);
        assert!((hit.toi - toi).abs() <= 1e-4);
    }
}

#[test]
fn sprite_ik_2d_reads_frozen_mscene61_with_disabled_audio_listener() {
    let old = SceneV61 {
        schema_version: 61, name: "Before Sprite IK".into(), physics_2d: PhysicsSettings2D::default(),
        physics_3d: PhysicsSettings3D::default(), audio_startup_snapshot: None,
        entities: vec![EntityV61 { stable_id: 71, audio_listener: Some(SerializedAudioListener { enabled: false }), ..Default::default() }],
    };
    let mut bytes = rkyv::util::AlignedVec::<16>::new();
    bytes.extend_from_slice(b"MSCENE61");
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = super::super::binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].audio_listener, Some(SerializedAudioListener { enabled: false }));
    assert!(scene.entities[0].sprite_ik_2d.is_none());
}

#[test]
fn navigation_migrates_mscene61_and_round_trips_current() {
    let v55 = crate::format::binary::decode_scene_bin(include_bytes!("../../../../me-scene/src/format/fixtures/audio_released_v55.bin")).unwrap();
    assert!(v55.entities.iter().all(|row| row.navmesh_surface_3d.is_none() && row.nav_agent_3d.is_none()));
    let legacy = SceneV61 {
        schema_version: 61, name: "Legacy navigation".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV61 { stable_id: 7, name: "Root".into(), active: true,
            scale: [1.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], ..Default::default() }],
    };
    let mut bytes = b"MSCENE61".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&legacy).unwrap());
    let mut current = crate::format::binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(current.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(current.entities[0].stable_id, 7);
    assert!(current.entities[0].navmesh_surface_3d.is_none() && current.entities[0].nav_agent_3d.is_none());
    let plain = ron::to_string(&current).unwrap();
    assert!(!plain.contains("navmesh_surface_3d") && !plain.contains("nav_agent_3d"));
    current.entities[0].navmesh_surface_3d = Some(crate::NavMeshSurface3D::default());
    current.entities[0].nav_agent_3d = Some(crate::NavAgent3D { speed: 2.5, ..Default::default() });
    let bytes = crate::format::binary::encode_scene_bin(&current).unwrap();
    assert!(bytes.starts_with(crate::format::binary::SCENE_BIN_MAGIC));
    assert_eq!(crate::format::binary::decode_scene_bin(&bytes).unwrap(), current);
    assert_eq!(crate::format::decode_scene_ron(&ron::to_string(&current).unwrap()).unwrap(), current);
}
