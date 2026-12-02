//! Frozen MSCENE36 scene and entity layout, including polygon colliders and Canvas text links.

use crate::format::*;
use super::v33::TextV36;
use rkyv::rancor::Error;

#[derive(Archive, RkyvDeserialize, RkyvSerialize)]
#[cfg_attr(test, derive(Default))]
struct EntityV36 {
    stable_id: u64,
    name: String,
    tag: String,
    active: bool,
    layer: u8,
    is_static: bool,
    parent_id: Option<u64>,
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<SerializedMeshRenderer>,
    camera: Option<SerializedCamera3D>,
    dir_light: Option<SerializedDirLight>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<SerializedSpriteRenderer>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<SerializedUiImage>,
    ui_text: Option<TextV36>,
    ui_shadow: Option<UiShadow>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<SerializedUiButton>,
    rigid_body_2d: Option<RigidBody2D>,
    collider_2d: Option<Collider2D>,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<SerializedGrid2D>,
    tilemap: Option<SerializedTilemap>,
    ui_rect_mask_2d: Option<SerializedRectMask2D>,
    ui_scroll_rect: Option<SerializedScrollRect>,
    ui_input_field: Option<SerializedUiInputField>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<ScriptSlot>,
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<SerializedLight2D>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<SerializedParticleSystem2D>,
    content_size_fitter: Option<ContentSizeFitter>,
    ui_slider: Option<SerializedUiSlider>,
    ui_toggle: Option<SerializedUiToggle>,
    ui_toggle_group: Option<UiToggleGroup>,
    ui_dropdown: Option<SerializedUiDropdown>,
    ui_canvas_group: Option<SerializedCanvasGroup>,
    fixed_joint_2d: Option<SerializedFixedJoint2D>,
    hinge_joint_2d: Option<SerializedHingeJoint2D>,
    skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    sprite_skin_2d: Option<SerializedSpriteSkin2D>,
    camera_follow_2d: Option<SerializedCameraFollow2D>,
    rigid_body_3d: Option<RigidBody3D>,
    collider_3d: Option<Collider3D>,
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<SerializedAudioSource>,
    audio_listener: Option<SerializedAudioListener>,
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    ui_mask: Option<SerializedUiMask>,
    ui_text_links: Option<UiTextLinks>,
}

#[cfg(test)]
#[test]
fn camera_stack_migrates_mscene36_with_polygon_particles_and_text_links() {
    use me_physics::ColliderShape2D;
    use me_vfx::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};

    let mut particle = SerializedParticleSystem2D::default();
    particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(20), count: 2 });
    let polygon = Collider2D { shape: ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]] },
        offset: [0.5, -0.25], ..Collider2D::default() };
    let text = SerializedUiText { text: "<link=open>Open</link>".into(), rich_text: true, ..Default::default() };
    let links = UiTextLinks { interactable: false, ..Default::default() };
    let historical = SceneV36 {
        schema_version: 36, name: "MSCENE36 text link witness".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![EntityV36 { stable_id: 10, collider_2d: Some(polygon.clone()), particle_system_2d: Some(particle.clone()),
            ui_text: Some(text.clone().into()), ui_text_links: Some(links.clone()), ..Default::default() },
            EntityV36 { stable_id: 20, particle_system_2d: Some(SerializedParticleSystem2D { trigger_only: true, ..Default::default() }), ..Default::default() }],
    };
    let mut bytes = b"MSCENE36".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&historical).unwrap());
    let migrated = decode_scene_bin(&bytes).unwrap();
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert!(migrated.entities.iter().all(|entity| entity.camera_stack_2d.is_none()));
    assert_eq!(migrated.entities[0].collider_2d.as_ref(), Some(&polygon));
    assert_eq!(migrated.entities[0].ui_text.as_ref(), Some(&text));
    assert_eq!(migrated.entities[0].ui_text_links.as_ref(), Some(&links));
    assert_eq!(migrated.entities[0].particle_system_2d.as_ref(), Some(&particle));
    assert_eq!(decode_scene_bin(&encode_scene_bin(&migrated).unwrap()).unwrap(), migrated);
    assert!(migrated.entities[1].particle_system_2d.as_ref().unwrap().trigger_only);
}

#[derive(Archive, RkyvDeserialize, RkyvSerialize)]
struct SceneV36 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV36>,
}

pub(in crate::format) fn decode_bin_v36(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV36, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 36 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        entities: scene.entities.into_iter().map(|row| EntityRecord {
            stable_id: row.stable_id,
            name: row.name,
            tag: row.tag,
            active: row.active,
            layer: row.layer,
            is_static: row.is_static,
            parent_id: row.parent_id,
            sibling_index: row.sibling_index,
            translation: row.translation,
            rotation: row.rotation,
            scale: row.scale,
            mesh: row.mesh,
            camera: row.camera,
            dir_light: row.dir_light,
            point_light: row.point_light,
            sprite: row.sprite,
            rect_transform: row.rect_transform,
            ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image,
            ui_text: row.ui_text.map(Into::into),
            ui_shadow: row.ui_shadow,
            ui_outline: row.ui_outline,
            ui_button: row.ui_button,
            rigid_body_2d: row.rigid_body_2d,
            collider_2d: row.collider_2d,
            tilemap_collider_2d: row.tilemap_collider_2d,
            animation_player_2d: row.animation_player_2d,
            layout_group: row.layout_group,
            layout_element: row.layout_element,
            grid_2d: row.grid_2d,
            tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d,
            ui_scroll_rect: row.ui_scroll_rect,
            ui_input_field: row.ui_input_field,
            ui_navigation: row.ui_navigation,
            scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d,
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d,
            content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider,
            ui_toggle: row.ui_toggle,
            ui_toggle_group: row.ui_toggle_group,
            ui_dropdown: row.ui_dropdown,
            ui_canvas_group: row.ui_canvas_group,
            fixed_joint_2d: row.fixed_joint_2d,
            hinge_joint_2d: row.hinge_joint_2d,
            skinned_mesh_3d: row.skinned_mesh_3d,
            sprite_skin_2d: row.sprite_skin_2d,
            camera_follow_2d: row.camera_follow_2d,
            rigid_body_3d: row.rigid_body_3d,
            collider_3d: row.collider_3d,
            fixed_joint_3d: row.fixed_joint_3d,
            hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source,
            audio_listener: row.audio_listener,
            snapshot_record_id: row.snapshot_record_id,
            prefab_link: row.prefab_link,
            ui_mask: row.ui_mask,
            ui_text_links: row.ui_text_links,
            camera_stack_2d: None,
        }).collect(),
    })
}
