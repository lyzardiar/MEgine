//! Frozen MSCENE57 layout from the baseline containing mixer and Canvas localization.

use super::{Archive, Deserialize};
use crate::format::*;

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV57 {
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
    ui_text: Option<SerializedUiText>,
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
    ui_scrollbar: Option<crate::SerializedUiScrollbar>,
    ui_input_field: Option<SerializedUiInputField>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<ScriptSlot>,
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<SerializedLight2D>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<SerializedParticleSystem2D>,
    particle_system_3d: Option<SerializedParticleSystem3D>,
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
    _snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    ui_mask: Option<SerializedUiMask>,
    sprite_mask_2d: Option<SerializedSpriteMask2D>,
    ui_text_links: Option<UiTextLinks>,
    camera_stack_2d: Option<SerializedCameraStack2D>,
    aspect_ratio_fitter: Option<AspectRatioFitter>,
    lod_group: Option<SerializedLodGroup>,
    ui_text_overflow: Option<UiTextOverflow>,
    composite_collider_2d: Option<CompositeCollider2D>,
    composite_member_2d: Option<SerializedCompositeMember2D>,
    trail_renderer_2d: Option<me_render::TrailRenderer2D>,
    sorting_group: Option<me_render::SortingGroup>,
    area_directional_force_2d: Option<AreaDirectionalForce2D>,
    virtual_camera_2d: Option<me_render::VirtualCamera2D>,
    virtual_camera_rig_2d: Option<SerializedVirtualCameraRig2D>,
    shared_sprite_skeleton_2d: Option<SharedSpriteSkeleton2D>,
    localized_text: Option<crate::LocalizedTextBinding>,
}

impl From<EntityV57> for EntityRecord {
    fn from(value: EntityV57) -> Self {
        let EntityV57 {
            stable_id, name, tag, active, layer, is_static,
            parent_id, sibling_index, translation, rotation, scale, mesh,
            camera, dir_light, point_light, sprite, rect_transform, ui_canvas,
            canvas_scaler, ui_image, ui_text, ui_shadow, ui_outline, ui_button,
            rigid_body_2d, collider_2d, tilemap_collider_2d, animation_player_2d, layout_group, layout_element,
            grid_2d, tilemap, ui_rect_mask_2d, ui_scroll_rect, ui_scrollbar, ui_input_field,
            ui_navigation, scripts, scripts_next_slot_id, light_2d, shadow_caster_2d, particle_system_2d,
            particle_system_3d, content_size_fitter, ui_slider, ui_toggle, ui_toggle_group, ui_dropdown,
            ui_canvas_group, fixed_joint_2d, hinge_joint_2d, skinned_mesh_3d, sprite_skin_2d, camera_follow_2d,
            rigid_body_3d, collider_3d, fixed_joint_3d, hinge_joint_3d, audio_source, audio_listener,
            prefab_link, ui_mask, sprite_mask_2d, ui_text_links, camera_stack_2d, aspect_ratio_fitter,
            lod_group, ui_text_overflow, composite_collider_2d, composite_member_2d, trail_renderer_2d, sorting_group,
            area_directional_force_2d, virtual_camera_2d, virtual_camera_rig_2d, shared_sprite_skeleton_2d, localized_text,
            _snapshot_record_id: _,
        } = value;
        Self {
            stable_id, name, tag, active, layer, is_static,
            parent_id, sibling_index, translation, rotation, scale, mesh,
            camera, dir_light, point_light, sprite, rect_transform, ui_canvas,
            canvas_scaler, ui_image, ui_text, ui_shadow, ui_outline, ui_button,
            rigid_body_2d, collider_2d, tilemap_collider_2d, animation_player_2d, layout_group, layout_element,
            grid_2d, tilemap, ui_rect_mask_2d, ui_scroll_rect, ui_scrollbar, ui_input_field,
            ui_navigation, scripts, scripts_next_slot_id, light_2d, shadow_caster_2d, particle_system_2d,
            particle_system_3d, content_size_fitter, ui_slider, ui_toggle, ui_toggle_group, ui_dropdown,
            ui_canvas_group, fixed_joint_2d, hinge_joint_2d, skinned_mesh_3d, sprite_skin_2d, camera_follow_2d,
            rigid_body_3d, collider_3d, fixed_joint_3d, hinge_joint_3d, audio_source, audio_listener,
            prefab_link, ui_mask, sprite_mask_2d, ui_text_links, camera_stack_2d, aspect_ratio_fitter,
            lod_group, ui_text_overflow, composite_collider_2d, composite_member_2d, trail_renderer_2d, sorting_group,
            area_directional_force_2d, virtual_camera_2d, virtual_camera_rig_2d, shared_sprite_skeleton_2d, localized_text,
            snapshot_record_id: None,
            ui_virtual_list: None,
        }
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct SceneV57 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    entities: Vec<EntityV57>,
}

pub(in crate::format) fn decode_bin_v57(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene: SceneV57 = rkyv::from_bytes::<_, rkyv::rancor::Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 57 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset { schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities: scene.entities.into_iter().map(Into::into).collect() })
}

#[cfg(test)]
#[test]
fn virtual_list_upgrade_reads_mscene57_scroll_rect_without_changes() {
    let scroll = SerializedScrollRect { horizontal: true, vertical: false, viewport: crate::CanvasEntityBinding::Entity(6),
        content: crate::CanvasEntityBinding::Missing(90), scroll_sensitivity: 12.5, normalized_position: [0.2, 0.8], ..Default::default() };
    let old = SceneV57 {
        schema_version: 57, name: "Before Virtual List".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityV57 { stable_id: 6, name: "Scroll".into(), ui_scroll_rect: Some(scroll), ..Default::default() }],
    };
    let mut bytes = b"MSCENE57".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = crate::format::binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].ui_scroll_rect, Some(scroll));
    assert!(scene.entities[0].ui_virtual_list.is_none());
}
