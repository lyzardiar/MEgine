//! Frozen MSCENE60 layout with render textures, drag and drop, and virtual lists.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;
use super::UiImageBeforeGradient;

archived_scene!(EntityV60, SceneV60, UiImageBeforeGradient, super::common::AudioListenerUnit, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, None, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>);

pub(in crate::format) fn decode_bin_v60(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV60, Error>(payload).map_err(super::common::binary_error)?;
    let version = u32::from(root.schema_version);
    if version != 60 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE60 entity layout".into()));
    }
    let row: SceneV60 = rkyv::deserialize::<_, Error>(root).map_err(super::common::binary_error)?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

#[test]
fn audio_scene_migrates_mscene60_and_keeps_canvas_and_mixer_data() {
    use crate::format::binary::{decode_scene_bin, encode_scene_bin};
    use crate::{CanvasEntityBinding, SerializedUiDragSource, SerializedUiDropZone, SerializedUiVirtualList};
    use me_base::AssetGuid;
    use me_project::audio_mixer::{MixerGroupId, MixerGroupRef, MixerSnapshotId};

    let guid = AssetGuid::from_hash(b"mscene60-mixer");
    let snapshot = MixerSnapshotId(guid);
    let route = MixerGroupRef { id: MixerGroupId(guid), name_hint: "Legacy route".into() };
    let audio = SerializedAudioSource { output_group: Some(route), ..Default::default() };
    let target = crate::CameraTargetTexture { target_guid: Some(guid), target_path: "assets/camera.rendertexture.ron".into() };
    let image = SerializedUiImage { render_texture_guid: Some(guid), render_texture_path: target.target_path.clone(), ..Default::default() };
    let source = SerializedUiDragSource { channel: "item".into(), ..Default::default() };
    let zone = SerializedUiDropZone { accepted_channels: vec!["item".into()], ..Default::default() };
    let list = SerializedUiVirtualList { row_template: CanvasEntityBinding::Entity(2), row_height: 32.0, item_count: 20, ..Default::default() };
    let old = SceneV60 {
        schema_version: 60, name: "Before spatial audio".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: Some(snapshot),
        entities: vec![EntityV60 { stable_id: 1, active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            audio_listener: Some(super::common::AudioListenerUnit), audio_source: Some(audio.clone()), camera_target_texture: Some(target.clone()),
            ui_image: Some(image.clone().into()), ui_virtual_list: Some(list.clone()), ui_drag_source: Some(source.clone()), ui_drop_zone: Some(zone.clone()),
            ..Default::default() }, EntityV60 { stable_id: 2, parent_id: Some(1), rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], ..Default::default() }],
    };
    let mut bytes = b"MSCENE60".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.audio_startup_snapshot, Some(snapshot));
    let owner = &scene.entities[0];
    assert_eq!(owner.audio_listener, Some(SerializedAudioListener { enabled: true }));
    assert!(scene.entities[1].audio_listener.is_none());
    assert_eq!(owner.audio_source.as_ref(), Some(&audio));
    assert_eq!(owner.camera_target_texture.as_ref(), Some(&target));
    assert_eq!(owner.ui_image.as_ref(), Some(&image));
    assert_eq!(owner.ui_drag_source.as_ref(), Some(&source));
    assert_eq!(owner.ui_drop_zone.as_ref(), Some(&zone));
    assert_eq!(owner.ui_virtual_list.as_ref(), Some(&list));

    scene.entities[0].audio_listener = Some(SerializedAudioListener { enabled: false });
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(crate::format::binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name, entities: scene.entities };
    let reopened = crate::prefab_instance::upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    assert_eq!(reopened, prefab);
}
