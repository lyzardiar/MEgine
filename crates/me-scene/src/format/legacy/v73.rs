//! Frozen MSCENE73 layout before Sprite Renderer adaptive tiling.
use super::particle_v72::ParticleV72;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@layout [Collider2D] [ParticleV72]
    [sprite_shape_2d: Option<SerializedSpriteShape2D>,] EntityV73, SceneV73, SerializedUiImage, SerializedAudioListener,
    row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<SurfaceEffector2D>,
    ui_raw_image: Option<crate::UiRawImage>,
    constant_force_2d: Option<ConstantForce2D>,
    relative_joint_2d: Option<SerializedRelativeJoint2D>);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

#[cfg(test)]
pub(in crate::format) fn encode_particle_limit_legacy_fixture(scene: SceneAsset) -> Vec<u8> {
    let entities = scene.entities.into_iter().map(|row| EntityV73 {
        stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, parent_id: row.parent_id, sibling_index: row.sibling_index,
        translation: row.translation, rotation: row.rotation, scale: row.scale, particle_system_2d: row.particle_system_2d.map(Into::into),
        sprite_shape_2d: row.sprite_shape_2d, relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
    }).collect();
    let old = SceneV73 { schema_version: 73, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities };
    let mut bytes = b"MSCENE73".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    bytes
}

#[test]
fn sprite_adaptive_archive_migrates_v73_with_sprite_shape() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() };
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), edge_sprite_slice_id: 15, ..Default::default() };
    let old = SceneV73 { schema_version: 73, name: "Tiling".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV73 { stable_id: 1, name: "Sprite".into(), active: true,
            sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone()), ..Default::default() }] };
    let mut archive = b"MSCENE73".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&archive).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(scene.entities[0].sprite_shape_2d.as_ref(), Some(&shape));
}
