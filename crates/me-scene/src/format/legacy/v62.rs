//! Frozen MSCENE62 layout with LineRenderer2D, before SpriteIk2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;

archived_scene!(EntityV62, SceneV62, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>);

pub(in crate::format) fn decode_bin_v62(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV62, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = u32::from(root.schema_version);
    if version != 62 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE62 entity layout".into()));
    }
    let row: SceneV62 = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

#[test]
fn sprite_ik_2d_reads_frozen_mscene62_with_line_renderer() {
    let line = LineRenderer2D { points: vec![[0.0, 0.0], [2.0, 3.0]], ..Default::default() };
    let old = SceneV62 {
        schema_version: 62, name: "Line before Sprite IK".into(), physics_2d: PhysicsSettings2D::default(),
        physics_3d: PhysicsSettings3D::default(), audio_startup_snapshot: None,
        entities: vec![EntityV62 { stable_id: 71, line_renderer_2d: Some(line.clone()), ..Default::default() }],
    };
    let mut bytes = rkyv::util::AlignedVec::<16>::new();
    bytes.extend_from_slice(b"MSCENE62");
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = super::super::binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].line_renderer_2d.as_ref(), Some(&line));
    assert!(scene.entities[0].sprite_ik_2d.is_none());
}
