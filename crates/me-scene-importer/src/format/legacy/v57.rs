//! Frozen entity layouts with the original unit listener, starting at MSCENE57.
use crate::format::*;
use super::UiImageBeforeGradient;

use super::UiImageBeforeRenderTexture;

// Both parents wrote MSCENE58 with different entity layouts. MSCENE57 shared the
// base field order. MSCENE59 extends the render-texture layout with drag and drop.
macro_rules! archived_scene {
    (@collider [$collider:ty] $($layout:tt)*) => {
        archived_scene!(@particle [$collider] [$crate::format::legacy::particle_v69::ParticleV69] $($layout)*);
    };
    (@particle [$collider:ty] [$particle:ty] $(#[$entity_attr:meta])* $entity:ident, $(#[$scene_attr:meta])* $scene:ident, $image:ty, $listener:ty, $row:ident, $target:expr, $list:expr, $source:expr, $zone:expr, $line:expr, $ik:expr $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@layout [$collider] [$particle] [] $(#[$entity_attr])* $entity, $(#[$scene_attr])* $scene, $image, $listener,
            $row, $target, $list, $source, $zone, $line, $ik $(, $extra: $ty)*);
    };
    (@layout [$collider:ty] [$particle:ty] $($layout:tt)*) => {
        archived_scene!(@with_sprite [$crate::format::legacy::sprite_renderer::LegacySpriteRenderer] [$collider] [$particle] $($layout)*);
    };
    (@with_sprite [$sprite:ty] $($layout:tt)*) => {
        archived_scene!(@with_camera [$crate::format::legacy::CameraFollowV72] [$sprite] $($layout)*);
    };
    (@with_camera $($layout:tt)*) => {
        archived_scene!(@with_text [$crate::format::legacy::v33::InlineTextV37] $($layout)*);
    };
    (@with_text $($layout:tt)*) => {
        archived_scene!(@with_input [$crate::format::legacy::input_field_v84::InputFieldV84] $($layout)*);
    };
    (@with_input [$input:ty] [$text:ty] [$camera:ty] [$sprite:ty] [$collider:ty $(, $material:ty)?] [$particle:ty] $($layout:tt)*) => {
        archived_scene!(@with_input [$input] [$text] [$camera] [$sprite] [$collider $(, $material)?]
            [$particle, $crate::format::legacy::v94::ParticleSystem3DV94] $($layout)*);
    };
    (@with_input [$input:ty] [$text:ty] [$camera:ty] [$sprite:ty] [$collider:ty $(, $material:ty)?] [$particle:ty, $particle_3d:ty] $($layout:tt)*) => {
        archived_scene!(@with_input [$input] [$text] [$camera] [$sprite] [$collider $(, $material)?]
            [$particle, $particle_3d, $crate::format::legacy::common::DirLightRecord] $($layout)*);
    };
    (@with_input [$input:ty] [$text:ty] [$camera:ty] [$sprite:ty] [$collider:ty $(, $material:ty)?] [$particle:ty, $particle_3d:ty, $dir_light:ty] [$($before_snapshot:tt)*] $([$($after_point:tt)*])? $(#[$entity_attr:meta])* $entity:ident, $(#[$scene_attr:meta])* $scene:ident, $image:ty, $listener:ty, $row:ident, $target:expr, $list:expr, $source:expr, $zone:expr, $line:expr, $ik:expr $(, $(#[$extra_attr:meta])* $extra:ident: $ty:ty)*) => {
        #[derive(Archive, RkyvDeserialize)]
        #[cfg_attr(test, derive(Default, rkyv::Serialize))]
        $(#[$entity_attr])*
        struct $entity {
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
            dir_light: Option<$dir_light>,
            point_light: Option<SerializedPointLight>,
            $($($after_point)*)?
            sprite: Option<$sprite>,
            rect_transform: Option<SerializedRectTransform>,
            ui_canvas: Option<SerializedUiCanvas>,
            canvas_scaler: Option<CanvasScaler>,
            ui_image: Option<$image>,
            ui_text: Option<$text>,
            ui_shadow: Option<super::v107_types::UiShadowV107>,
            ui_outline: Option<UiOutline>,
            ui_button: Option<SerializedUiButton>,
            rigid_body_2d: Option<RigidBody2D>,
            $(#[rkyv(with = rkyv::with::Map<$material>)])?
            collider_2d: Option<$collider>,
            $(#[rkyv(with = rkyv::with::Map<$material>)])?
            tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
            animation_player_2d: Option<SerializedAnimationPlayer2D>,
            layout_group: Option<UiLayoutGroup>,
            layout_element: Option<UiLayoutElement>,
            grid_2d: Option<SerializedGrid2D>,
            tilemap: Option<SerializedTilemap>,
            ui_rect_mask_2d: Option<SerializedRectMask2D>,
            ui_scroll_rect: Option<SerializedScrollRect>,
            ui_scrollbar: Option<crate::SerializedUiScrollbar>,
            ui_input_field: Option<$input>,
            ui_navigation: Option<SerializedUiNavigation>,
            scripts: Vec<ScriptSlot>,
            scripts_next_slot_id: Option<u32>,
            light_2d: Option<super::v107_types::Light2DV107>,
            shadow_caster_2d: Option<SerializedShadowCaster2D>,
            particle_system_2d: Option<$particle>,
            particle_system_3d: Option<$particle_3d>,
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
            camera_follow_2d: Option<$camera>,
            rigid_body_3d: Option<RigidBody3D>,
            collider_3d: Option<Collider3D>,
            fixed_joint_3d: Option<SerializedFixedJoint3D>,
            hinge_joint_3d: Option<SerializedHingeJoint3D>,
            audio_source: Option<SerializedAudioSource>,
            audio_listener: Option<$listener>,
            $($before_snapshot)*
            #[rkyv(with = rkyv::with::Skip)]
            snapshot_record_id: Option<u64>,
            prefab_link: Option<crate::SerializedPrefabLink>,
            ui_mask: Option<SerializedUiMask>,
            sprite_mask_2d: Option<SerializedSpriteMask2D>,
            ui_text_links: Option<UiTextLinks>,
            camera_stack_2d: Option<SerializedCameraStack2D>,
            aspect_ratio_fitter: Option<AspectRatioFitter>,
            lod_group: Option<super::v104::SerializedLodGroupV104>,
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
            $($(#[$extra_attr])* $extra: $ty,)*
        }

        #[derive(Archive, RkyvDeserialize)]
        #[cfg_attr(test, derive(Default, rkyv::Serialize))]
        $(#[$scene_attr])*
        struct $scene {
            schema_version: u32,
            name: String,
            physics_2d: PhysicsSettings2D,
            physics_3d: PhysicsSettings3D,
            audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
            entities: Vec<$entity>,
        }

        impl From<$entity> for EntityRecord {
            fn from($row: $entity) -> Self {
                Self {
                    stable_id: $row.stable_id,
                    name: $row.name,
                    tag: $row.tag,
                    active: $row.active,
                    layer: $row.layer,
                    is_static: $row.is_static,
                    parent_id: $row.parent_id,
                    sibling_index: $row.sibling_index,
                    translation: $row.translation,
                    rotation: $row.rotation,
                    scale: $row.scale,
                    mesh: $row.mesh,
                    camera: $row.camera,
                    dir_light: $row.dir_light.map(Into::into),
                    spot_light: None, point_light: $row.point_light,
                    sprite: $row.sprite.map(Into::into),
                    rect_transform: $row.rect_transform,
                    ui_canvas: $row.ui_canvas,
                    canvas_scaler: $row.canvas_scaler,
                    ui_image: $row.ui_image.map(Into::into),
                    ui_text: $row.ui_text.map(Into::into),
                    ui_shadow: $row.ui_shadow.map(Into::into),
                    ui_outline: $row.ui_outline,
                    ui_button: $row.ui_button,
                    rigid_body_2d: $row.rigid_body_2d,
                    collider_2d: $row.collider_2d.map(Into::into),
                    tilemap_collider_2d: $row.tilemap_collider_2d,
                    animation_player_2d: $row.animation_player_2d,
                    layout_group: $row.layout_group,
                    layout_element: $row.layout_element,
                    grid_2d: $row.grid_2d,
                    tilemap: $row.tilemap,
                    ui_rect_mask_2d: $row.ui_rect_mask_2d,
                    ui_scroll_rect: $row.ui_scroll_rect,
                    ui_scrollbar: $row.ui_scrollbar,
                    ui_input_field: $row.ui_input_field.map(Into::into),
                    ui_navigation: $row.ui_navigation,
                    scripts: $row.scripts,
                    scripts_next_slot_id: $row.scripts_next_slot_id,
                    light_2d: $row.light_2d.map(Into::into),
                    shadow_caster_2d: $row.shadow_caster_2d,
                    particle_system_2d: $row.particle_system_2d.map(Into::into),
                    particle_system_3d: $row.particle_system_3d.map(Into::into),
                    content_size_fitter: $row.content_size_fitter,
                    ui_slider: $row.ui_slider,
                    ui_toggle: $row.ui_toggle,
                    ui_toggle_group: $row.ui_toggle_group,
                    ui_dropdown: $row.ui_dropdown,
                    ui_canvas_group: $row.ui_canvas_group,
                    fixed_joint_2d: $row.fixed_joint_2d,
                    hinge_joint_2d: $row.hinge_joint_2d,
                    skinned_mesh_3d: $row.skinned_mesh_3d,
                    sprite_skin_2d: $row.sprite_skin_2d,
                    camera_follow_2d: $row.camera_follow_2d.map(Into::into),
                    rigid_body_3d: $row.rigid_body_3d,
                    collider_3d: $row.collider_3d,
                    fixed_joint_3d: $row.fixed_joint_3d,
                    hinge_joint_3d: $row.hinge_joint_3d,
                    audio_source: $row.audio_source,
                    audio_listener: $row.audio_listener.map(Into::into),
                    snapshot_record_id: $row.snapshot_record_id,
                    prefab_link: $row.prefab_link,
                    ui_mask: $row.ui_mask,
                    sprite_mask_2d: $row.sprite_mask_2d,
                    ui_text_links: $row.ui_text_links,
                    camera_stack_2d: $row.camera_stack_2d,
                    aspect_ratio_fitter: $row.aspect_ratio_fitter,
                    lod_group: $row.lod_group.map(Into::into),
                    ui_text_overflow: $row.ui_text_overflow,
                    composite_collider_2d: $row.composite_collider_2d,
                    composite_member_2d: $row.composite_member_2d,
                    line_renderer_2d: $line, trail_renderer_2d: $row.trail_renderer_2d,
                    sorting_group: $row.sorting_group,
                    area_directional_force_2d: $row.area_directional_force_2d,
                    virtual_camera_2d: $row.virtual_camera_2d,
                    virtual_camera_rig_2d: $row.virtual_camera_rig_2d,
                    shared_sprite_skeleton_2d: $row.shared_sprite_skeleton_2d,
                    localized_text: $row.localized_text,
                    camera_target_texture: $target,
                    ui_virtual_list: $list,
                    sprite_ik_2d: $ik,
                    ui_drag_source: $source,
                    ui_drop_zone: $zone,
                    navmesh_surface_3d: None,
                    nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, sprite_shape_2d: None, buoyancy_effector_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
                    timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
                    collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
                    collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
                    canvas_renderer: None,
                }
            }
        }

    };
    ($($layout:tt)*) => { archived_scene!(@collider [$crate::format::legacy::v33::ColliderV35] $($layout)*); };
}

pub(super) use archived_scene;

archived_scene!(EntityV57, SceneV57, UiImageBeforeRenderTexture, super::common::AudioListenerUnit, row, None, None, None, None, None, None);
archived_scene!(VirtualListEntityV58, VirtualListSceneV58, UiImageBeforeRenderTexture, super::common::AudioListenerUnit, row, None, row.ui_virtual_list, None, None, None, None,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>);
archived_scene!(DragDropEntityV59, DragDropSceneV59, UiImageBeforeGradient, super::common::AudioListenerUnit, row, row.camera_target_texture, None, row.ui_drag_source, row.ui_drop_zone, None, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>);

const _: () = assert!(
    super::v58::ENTITY_SIZE.abs_diff(std::mem::size_of::<ArchivedVirtualListEntityV58>())
        >= std::mem::align_of::<ArchivedVirtualListSceneV58>()
);

pub(in crate::format) fn entity_array_reaches_root<E, S>(entities: &[E], root: &S) -> bool {
    if entities.is_empty() { return true; }
    // The writer serializes the entity array last, immediately before root alignment.
    // Bytecheck alone can accept a smaller array layout that leaves trailing fields unread.
    let end = entities.as_ptr_range().end.addr();
    end.next_multiple_of(std::mem::align_of::<S>()) == std::ptr::from_ref(root).addr()
}

pub(in crate::format) fn decode_bin_v58(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    macro_rules! decode_layout {
        ($archived:ty, $scene:ty) => {
            if let Ok(root) = rkyv::access::<$archived, Error>(payload) {
                if u32::from(root.schema_version) == 58 && entity_array_reaches_root(root.entities.as_slice(), root) {
                    let scene: $scene = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
                    return Ok(SceneAsset { schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d,
                        physics_3d: scene.physics_3d, audio_startup_snapshot: scene.audio_startup_snapshot,
                        entities: scene.entities.into_iter().map(Into::into).collect() });
                }
            }
        };
    }
    if let Ok(scene) = super::v58::decode_bin_v58(payload) { return Ok(scene); }
    decode_layout!(ArchivedVirtualListSceneV58, VirtualListSceneV58);
    Err(SceneFormatError::Binary("unrecognized MSCENE58 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v57(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let row = rkyv::from_bytes::<SceneV57, rkyv::rancor::Error>(payload)
        .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if row.schema_version != 57 { return Err(SceneFormatError::UnsupportedVersion(row.schema_version)); }
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

pub(in crate::format) fn decode_bin_v59(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let row = rkyv::from_bytes::<DragDropSceneV59, rkyv::rancor::Error>(payload)
        .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if row.schema_version != 59 { return Err(SceneFormatError::UnsupportedVersion(row.schema_version)); }
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}

#[cfg(test)]
mod tests;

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

#[cfg(test)]
#[test]
fn mscene58_preserves_both_parent_layouts() {
    use crate::format::binary::{decode_scene_bin, encode_scene_bin};

    let target = crate::CameraTargetTexture { target_path: "assets/camera.rendertexture".into(), ..Default::default() };
    let image = SerializedUiImage { render_texture_path: target.target_path.clone(), ..Default::default() };
    let render_bytes = super::v58::render_texture_v58_bytes(&target, &image);
    let list = crate::SerializedUiVirtualList { row_height: 48.0, ..Default::default() };
    let virtual_list = VirtualListSceneV58 {
        schema_version: 58, name: "VirtualList".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None,
        entities: vec![VirtualListEntityV58 { stable_id: 2, ui_virtual_list: Some(list.clone()),
            audio_listener: Some(super::common::AudioListenerUnit), ..Default::default() }],
    };
    let mut list_bytes = b"MSCENE58".to_vec();
    list_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&virtual_list).unwrap());
    let render_scene = decode_scene_bin(&render_bytes).unwrap();
    let list_scene = decode_scene_bin(&list_bytes).unwrap();
    assert_eq!(render_scene.entities[0].camera_target_texture.as_ref(), Some(&target));
    assert_eq!(render_scene.entities[0].ui_image.as_ref(), Some(&image));
    assert_eq!(list_scene.entities[0].ui_virtual_list, Some(list));
    assert!(render_scene.entities[0].audio_listener.is_none());
    assert_eq!(list_scene.entities[0].audio_listener, Some(SerializedAudioListener { enabled: true }));

    let source = crate::SerializedUiDragSource { channel: "item".into(), ..Default::default() };
    let zone = crate::SerializedUiDropZone { accepted_channels: vec!["item".into()], ..Default::default() };
    let drag_drop = DragDropSceneV59 {
        schema_version: 59, name: "DragDrop".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None,
        entities: vec![DragDropEntityV59 { stable_id: 3, camera_target_texture: Some(target.clone()),
            ui_image: Some(image.clone().into()), ui_drag_source: Some(source.clone()),
            ui_drop_zone: Some(zone.clone()), audio_listener: Some(super::common::AudioListenerUnit), ..Default::default() }],
    };
    let mut drag_bytes = b"MSCENE59".to_vec();
    drag_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&drag_drop).unwrap());
    let drag_scene = decode_scene_bin(&drag_bytes).unwrap();
    let drag = &drag_scene.entities[0];
    assert_eq!(drag.ui_drag_source.as_ref(), Some(&source));
    assert_eq!(drag.ui_drop_zone.as_ref(), Some(&zone));
    assert_eq!(drag.camera_target_texture.as_ref(), Some(&target));
    assert_eq!(drag.ui_image.as_ref(), Some(&image));
    assert_eq!(drag.audio_listener, Some(SerializedAudioListener { enabled: true }));
    assert!(drag.ui_virtual_list.is_none());

    let mut merged = render_scene;
    merged.entities.extend(list_scene.entities);
    merged.entities.extend(drag_scene.entities);
    let bytes = encode_scene_bin(&merged).unwrap();
    assert!(bytes.starts_with(crate::format::binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bytes).unwrap(), merged);
}
