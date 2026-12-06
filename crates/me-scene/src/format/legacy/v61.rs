//! Frozen MSCENE61 entity and scene archive layouts.

use crate::format::*;

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, RkyvSerialize))]
struct EntityV61 {
    pub stable_id: u64,
    pub name: String,
    pub tag: String,
    pub active: bool,
    pub layer: u8,
    pub is_static: bool,
    pub parent_id: Option<u64>,
    pub sibling_index: u32,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh: Option<SerializedMeshRenderer>,
    pub camera: Option<SerializedCamera3D>,
    pub dir_light: Option<SerializedDirLight>,
    pub point_light: Option<SerializedPointLight>,
    pub sprite: Option<SerializedSpriteRenderer>,
    pub rect_transform: Option<SerializedRectTransform>,
    pub ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    pub canvas_scaler: Option<CanvasScaler>,
    pub ui_image: Option<SerializedUiImage>,
    pub ui_text: Option<SerializedUiText>,
    pub ui_shadow: Option<UiShadow>,
    pub ui_outline: Option<UiOutline>,
    pub ui_button: Option<SerializedUiButton>,
    pub rigid_body_2d: Option<RigidBody2D>,
    pub collider_2d: Option<Collider2D>,
    pub tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    pub animation_player_2d: Option<SerializedAnimationPlayer2D>,
    pub layout_group: Option<UiLayoutGroup>,
    pub layout_element: Option<UiLayoutElement>,
    pub grid_2d: Option<SerializedGrid2D>,
    pub tilemap: Option<SerializedTilemap>,
    pub ui_rect_mask_2d: Option<SerializedRectMask2D>,
    pub ui_scroll_rect: Option<SerializedScrollRect>,
    pub ui_scrollbar: Option<crate::SerializedUiScrollbar>,
    pub ui_input_field: Option<SerializedUiInputField>,
    pub ui_navigation: Option<SerializedUiNavigation>,
    pub scripts: Vec<ScriptSlot>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    pub scripts_next_slot_id: Option<u32>,
    pub light_2d: Option<SerializedLight2D>,
    pub shadow_caster_2d: Option<SerializedShadowCaster2D>,
    pub particle_system_2d: Option<SerializedParticleSystem2D>,
    pub particle_system_3d: Option<SerializedParticleSystem3D>,
    pub content_size_fitter: Option<ContentSizeFitter>,
    pub ui_slider: Option<SerializedUiSlider>,
    pub ui_toggle: Option<SerializedUiToggle>,
    pub ui_toggle_group: Option<UiToggleGroup>,
    pub ui_dropdown: Option<SerializedUiDropdown>,
    pub ui_canvas_group: Option<SerializedCanvasGroup>,
    pub fixed_joint_2d: Option<SerializedFixedJoint2D>,
    pub hinge_joint_2d: Option<SerializedHingeJoint2D>,
    pub skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    pub sprite_skin_2d: Option<SerializedSpriteSkin2D>,
    pub camera_follow_2d: Option<SerializedCameraFollow2D>,
    pub rigid_body_3d: Option<RigidBody3D>,
    pub collider_3d: Option<Collider3D>,
    pub fixed_joint_3d: Option<SerializedFixedJoint3D>,
    pub hinge_joint_3d: Option<SerializedHingeJoint3D>,
    pub audio_source: Option<SerializedAudioSource>,
    pub audio_listener: Option<SerializedAudioListener>,
    /// Authored ID for an in-memory snapshot keyed by ECS handles.
    #[doc(hidden)]
    #[rkyv(with = rkyv::with::Skip)]
    pub snapshot_record_id: Option<u64>,
    pub prefab_link: Option<crate::SerializedPrefabLink>,
    pub ui_mask: Option<SerializedUiMask>,
    pub sprite_mask_2d: Option<SerializedSpriteMask2D>,
    pub ui_text_links: Option<UiTextLinks>,
    pub camera_stack_2d: Option<SerializedCameraStack2D>,
    pub aspect_ratio_fitter: Option<AspectRatioFitter>,
    pub lod_group: Option<SerializedLodGroup>,
    pub ui_text_overflow: Option<UiTextOverflow>,
    pub composite_collider_2d: Option<CompositeCollider2D>,
    pub composite_member_2d: Option<SerializedCompositeMember2D>,
    pub trail_renderer_2d: Option<me_render::TrailRenderer2D>,
    pub sorting_group: Option<me_render::SortingGroup>,
    pub area_directional_force_2d: Option<AreaDirectionalForce2D>,
    pub virtual_camera_2d: Option<me_render::VirtualCamera2D>,
    pub virtual_camera_rig_2d: Option<SerializedVirtualCameraRig2D>,
    pub shared_sprite_skeleton_2d: Option<SharedSpriteSkeleton2D>,
    pub localized_text: Option<crate::LocalizedTextBinding>,
    pub camera_target_texture: Option<crate::CameraTargetTexture>,
    pub ui_drag_source: Option<crate::SerializedUiDragSource>,
    pub ui_drop_zone: Option<crate::SerializedUiDropZone>,
    pub ui_virtual_list: Option<crate::SerializedUiVirtualList>,
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(RkyvSerialize))]
struct SceneV61 {
    pub schema_version: u32,
    pub name: String,
    pub physics_2d: PhysicsSettings2D,
    pub physics_3d: PhysicsSettings3D,
    /// Explicit initial mixer snapshot override, resolved by the scene load caller.
    pub audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    pub entities: Vec<EntityV61>,
}

pub(in crate::format) fn decode_bin_v61(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV61, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = u32::from(root.schema_version);
    if version != 61 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !super::v57::entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE61 entity layout".into()));
    }
    let row: SceneV61 = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(EntityRecord::from).collect(),
    })
}

#[test]
fn navigation_migrates_mscene61_and_round_trips_mscene62() {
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
    assert_eq!(current.schema_version, 62);
    assert_eq!(current.entities[0].stable_id, 7);
    assert!(current.entities[0].navmesh_surface_3d.is_none() && current.entities[0].nav_agent_3d.is_none());
    let plain = ron::to_string(&current).unwrap();
    assert!(!plain.contains("navmesh_surface_3d") && !plain.contains("nav_agent_3d"));
    current.entities[0].navmesh_surface_3d = Some(crate::NavMeshSurface3D::default());
    current.entities[0].nav_agent_3d = Some(crate::NavAgent3D { speed: 2.5, ..Default::default() });
    let bytes = crate::format::binary::encode_scene_bin(&current).unwrap();
    assert!(bytes.starts_with(b"MSCENE62"));
    assert_eq!(crate::format::binary::decode_scene_bin(&bytes).unwrap(), current);
    assert_eq!(crate::format::decode_scene_ron(&ron::to_string(&current).unwrap()).unwrap(), current);
}

impl From<EntityV61> for EntityRecord {
    fn from(row: EntityV61) -> Self {
        Self {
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
            ui_text: row.ui_text,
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
            ui_scrollbar: row.ui_scrollbar,
            ui_input_field: row.ui_input_field,
            ui_navigation: row.ui_navigation,
            scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d,
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d,
            particle_system_3d: row.particle_system_3d,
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
            sprite_mask_2d: row.sprite_mask_2d,
            ui_text_links: row.ui_text_links,
            camera_stack_2d: row.camera_stack_2d,
            aspect_ratio_fitter: row.aspect_ratio_fitter,
            lod_group: row.lod_group,
            ui_text_overflow: row.ui_text_overflow,
            composite_collider_2d: row.composite_collider_2d,
            composite_member_2d: row.composite_member_2d,
            trail_renderer_2d: row.trail_renderer_2d,
            sorting_group: row.sorting_group,
            area_directional_force_2d: row.area_directional_force_2d,
            virtual_camera_2d: row.virtual_camera_2d,
            virtual_camera_rig_2d: row.virtual_camera_rig_2d,
            shared_sprite_skeleton_2d: row.shared_sprite_skeleton_2d,
            localized_text: row.localized_text,
            camera_target_texture: row.camera_target_texture,
            ui_drag_source: row.ui_drag_source,
            ui_drop_zone: row.ui_drop_zone,
            ui_virtual_list: row.ui_virtual_list,
            navmesh_surface_3d: None,
            nav_agent_3d: None,
        }
    }
}
