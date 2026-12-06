//! Frozen MSCENE61 layout, including the spatial audio listener flag.
use crate::format::*;
use super::v57::entity_array_reaches_root;

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, RkyvSerialize))]
struct EntityV61 {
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
    snapshot_record_id: Option<u64>,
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
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(RkyvSerialize))]
struct SceneV61 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    entities: Vec<EntityV61>,
}

impl From<EntityV61> for EntityRecord {
    fn from(row: EntityV61) -> Self {
        Self {
            stable_id: row.stable_id, name: row.name,
            tag: row.tag, active: row.active,
            layer: row.layer, is_static: row.is_static,
            parent_id: row.parent_id, sibling_index: row.sibling_index,
            translation: row.translation, rotation: row.rotation,
            scale: row.scale, mesh: row.mesh,
            camera: row.camera, dir_light: row.dir_light,
            point_light: row.point_light, sprite: row.sprite,
            rect_transform: row.rect_transform, ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler, ui_image: row.ui_image,
            ui_text: row.ui_text, ui_shadow: row.ui_shadow,
            ui_outline: row.ui_outline, ui_button: row.ui_button,
            rigid_body_2d: row.rigid_body_2d, collider_2d: row.collider_2d,
            tilemap_collider_2d: row.tilemap_collider_2d, animation_player_2d: row.animation_player_2d,
            layout_group: row.layout_group, layout_element: row.layout_element,
            grid_2d: row.grid_2d, tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d, ui_scroll_rect: row.ui_scroll_rect,
            ui_scrollbar: row.ui_scrollbar, ui_input_field: row.ui_input_field,
            ui_navigation: row.ui_navigation, scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id, light_2d: row.light_2d,
            shadow_caster_2d: row.shadow_caster_2d, particle_system_2d: row.particle_system_2d,
            particle_system_3d: row.particle_system_3d, content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider, ui_toggle: row.ui_toggle,
            ui_toggle_group: row.ui_toggle_group, ui_dropdown: row.ui_dropdown,
            ui_canvas_group: row.ui_canvas_group, fixed_joint_2d: row.fixed_joint_2d,
            hinge_joint_2d: row.hinge_joint_2d, skinned_mesh_3d: row.skinned_mesh_3d,
            sprite_skin_2d: row.sprite_skin_2d, camera_follow_2d: row.camera_follow_2d,
            rigid_body_3d: row.rigid_body_3d, collider_3d: row.collider_3d,
            fixed_joint_3d: row.fixed_joint_3d, hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source, audio_listener: row.audio_listener,
            snapshot_record_id: row.snapshot_record_id, prefab_link: row.prefab_link,
            ui_mask: row.ui_mask, sprite_mask_2d: row.sprite_mask_2d,
            ui_text_links: row.ui_text_links, camera_stack_2d: row.camera_stack_2d,
            aspect_ratio_fitter: row.aspect_ratio_fitter, lod_group: row.lod_group,
            ui_text_overflow: row.ui_text_overflow, composite_collider_2d: row.composite_collider_2d,
            composite_member_2d: row.composite_member_2d, trail_renderer_2d: row.trail_renderer_2d,
            sorting_group: row.sorting_group, area_directional_force_2d: row.area_directional_force_2d,
            virtual_camera_2d: row.virtual_camera_2d, virtual_camera_rig_2d: row.virtual_camera_rig_2d,
            shared_sprite_skeleton_2d: row.shared_sprite_skeleton_2d, localized_text: row.localized_text,
            camera_target_texture: row.camera_target_texture, ui_drag_source: row.ui_drag_source,
            ui_drop_zone: row.ui_drop_zone, ui_virtual_list: row.ui_virtual_list,
            sprite_ik_2d: None,
        }
    }
}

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
    assert_eq!(scene.schema_version, 62);
    assert_eq!(scene.entities[0].audio_listener, Some(SerializedAudioListener { enabled: false }));
    assert!(scene.entities[0].sprite_ik_2d.is_none());
}
