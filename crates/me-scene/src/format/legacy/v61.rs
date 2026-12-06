//! Frozen MSCENE61 layout with the spatial audio listener, before LineRenderer2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;

archived_scene!(EntityV61, SceneV61, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>);

pub(in crate::format) fn decode_bin_v61(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV61, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = u32::from(root.schema_version);
    if version != 61 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE61 entity layout".into()));
    }
    let row: SceneV61 = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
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
