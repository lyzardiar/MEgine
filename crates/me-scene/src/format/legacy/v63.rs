//! Frozen MSCENE63 layout with SpriteIk2D and the five original 2D collider shapes.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;

archived_scene!(EntityV63, SceneV63, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>);

pub(in crate::format) fn decode_bin_v63(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV63, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = u32::from(root.schema_version);
    if version != 63 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE63 entity layout".into()));
    }
    let row: SceneV63 = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

#[test]
fn edge_archive_migrates_mscene63_with_line_renderer_and_sprite_ik() {
    let collider = Collider2D {
        shape: me_physics::ColliderShape2D::Polygon { vertices: vec![[0., 0.], [1., 0.], [0., 1.]] },
        offset: [0.25, -0.5], collision_mask: 7, ..Default::default()
    };
    let line = LineRenderer2D { points: vec![[0., 0.], [2., 3.]], ..Default::default() };
    let ik = SerializedSpriteIk2D { weight: 0.5, ..Default::default() };
    let old = SceneV63 {
        schema_version: 63, name: "Before Edge Collider".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityV63 { stable_id: 1, collider_2d: Some(collider.clone().into()),
            line_renderer_2d: Some(line.clone()), sprite_ik_2d: Some(ik.clone()), ..Default::default() }],
    };
    let mut bytes = b"MSCENE63".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let entity = &scene.entities[0];
    assert_eq!(entity.collider_2d.as_ref(), Some(&collider));
    assert_eq!(entity.line_renderer_2d.as_ref(), Some(&line));
    assert_eq!(entity.sprite_ik_2d.as_ref(), Some(&ik));
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
}
