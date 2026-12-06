//! Frozen MSCENE61 and both parent MSCENE62 layouts.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;

archived_scene!(EntityV61, SceneV61, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone,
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

archived_scene!(LineEntityV62, LineSceneV62, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>);

archived_scene!(NavEntityV62, NavSceneV62, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>);

pub(in crate::format) fn decode_bin_v62(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    macro_rules! decode_layout {
        ($archived:ty, $scene:ty, $($field:ident),+) => {
            if let Ok(root) = rkyv::access::<$archived, Error>(payload) {
                if u32::from(root.schema_version) == 62 && entity_array_reaches_root(root.entities.as_slice(), root) {
                    let row: $scene = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
                    return Ok(SceneAsset {
                        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
                        audio_startup_snapshot: row.audio_startup_snapshot,
                        entities: row.entities.into_iter().map(|mut entity| {
                            $(let $field = entity.$field.take();)+
                            EntityRecord { $($field,)+ ..entity.into() }
                        }).collect(),
                    });
                }
            }
        };
    }
    decode_layout!(ArchivedLineSceneV62, LineSceneV62, line_renderer_2d);
    decode_layout!(ArchivedNavSceneV62, NavSceneV62, navmesh_surface_3d, nav_agent_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE62 entity layout".into()))
}

#[test]
fn navigation_migrates_mscene61_and_round_trips_current() {
    let v55 = crate::format::binary::decode_scene_bin(include_bytes!("../fixtures/audio_released_v55.bin")).unwrap();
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

#[test]
fn archive_migrates_both_mscene62_parent_layouts() {
    let line = LineRenderer2D { points: vec![[0.0, 0.0], [2.0, 1.0]], ..Default::default() };
    let nav = crate::NavAgent3D { speed: 2.5, ..Default::default() };
    let line_scene = LineSceneV62 {
        schema_version: 62, name: "Line".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![LineEntityV62 { stable_id: 1, line_renderer_2d: Some(line.clone()), ..Default::default() }],
    };
    let nav_scene = NavSceneV62 {
        schema_version: 62, name: "Nav".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![NavEntityV62 { stable_id: 1, nav_agent_3d: Some(nav), ..Default::default() }],
    };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE62".to_vec();
        bytes.extend_from_slice(payload);
        crate::format::binary::decode_scene_bin(&bytes).unwrap().entities.remove(0)
    };
    let line_row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&line_scene).unwrap());
    assert_eq!(line_row.line_renderer_2d, Some(line));
    assert!(line_row.nav_agent_3d.is_none());
    let nav_row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&nav_scene).unwrap());
    assert_eq!(nav_row.nav_agent_3d, Some(nav));
    assert!(nav_row.line_renderer_2d.is_none());
}
