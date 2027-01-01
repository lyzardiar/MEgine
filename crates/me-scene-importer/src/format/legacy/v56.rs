//! The baseline mixer and task-local localization builds both wrote MSCENE56.

use super::sprite_renderer::LegacySpriteRenderer;
use super::{Archive, Deserialize};
use crate::format::*;

macro_rules! archived_scene_with_unit_listener {
    ($version:literal, $scene:ident, $entity:ident, $dropdown:ty, $audio:ty, $decode:ident, $read_binding:expr,
        [$($snapshot:ident: $snapshot_ty:ty)?], [$($binding:ident: $binding_ty:ty)?]) => {
        #[derive(Archive, Deserialize)]
        #[cfg_attr(test, derive(Default, rkyv::Serialize))]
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
            dir_light: Option<$crate::format::legacy::common::DirLightRecord>,
            point_light: Option<SerializedPointLight>,
            sprite: Option<LegacySpriteRenderer>,
            rect_transform: Option<SerializedRectTransform>,
            ui_canvas: Option<SerializedUiCanvas>,
            canvas_scaler: Option<CanvasScaler>,
            ui_image: Option<super::UiImageBeforeRenderTexture>,
            ui_text: Option<super::v33::InlineTextV37>,
            ui_shadow: Option<super::v107_types::UiShadowV107>,
            ui_outline: Option<UiOutline>,
            ui_button: Option<SerializedUiButton>,
            rigid_body_2d: Option<RigidBody2D>,
            collider_2d: Option<super::v33::ColliderV35>,
            tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
            animation_player_2d: Option<SerializedAnimationPlayer2D>,
            layout_group: Option<UiLayoutGroup>,
            layout_element: Option<UiLayoutElement>,
            grid_2d: Option<SerializedGrid2D>,
            tilemap: Option<SerializedTilemap>,
            ui_rect_mask_2d: Option<SerializedRectMask2D>,
            ui_scroll_rect: Option<SerializedScrollRect>,
            ui_scrollbar: Option<crate::SerializedUiScrollbar>,
            ui_input_field: Option<crate::format::legacy::input_field_v84::InputFieldV84>,
            ui_navigation: Option<SerializedUiNavigation>,
            scripts: Vec<ScriptSlot>,
            scripts_next_slot_id: Option<u32>,
            light_2d: Option<super::v107_types::Light2DV107>,
            shadow_caster_2d: Option<SerializedShadowCaster2D>,
            particle_system_2d: Option<super::particle_v69::ParticleV69>,
            particle_system_3d: Option<super::v94::ParticleSystem3DV94>,
            content_size_fitter: Option<ContentSizeFitter>,
            ui_slider: Option<SerializedUiSlider>,
            ui_toggle: Option<SerializedUiToggle>,
            ui_toggle_group: Option<UiToggleGroup>,
            ui_dropdown: Option<$dropdown>,
            ui_canvas_group: Option<SerializedCanvasGroup>,
            fixed_joint_2d: Option<SerializedFixedJoint2D>,
            hinge_joint_2d: Option<SerializedHingeJoint2D>,
            skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
            sprite_skin_2d: Option<SerializedSpriteSkin2D>,
            camera_follow_2d: Option<crate::format::legacy::CameraFollowV72>,
            rigid_body_3d: Option<RigidBody3D>,
            collider_3d: Option<Collider3D>,
            fixed_joint_3d: Option<SerializedFixedJoint3D>,
            hinge_joint_3d: Option<SerializedHingeJoint3D>,
            audio_source: Option<$audio>,
            audio_listener: Option<super::common::AudioListenerUnit>,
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
            $($binding: $binding_ty,)?
        }

        #[derive(Archive, Deserialize)]
        #[cfg_attr(test, derive(rkyv::Serialize))]
        struct $scene {
            schema_version: u32,
            name: String,
            physics_2d: PhysicsSettings2D,
            physics_3d: PhysicsSettings3D,
            $($snapshot: $snapshot_ty,)?
            entities: Vec<$entity>,
        }

        impl From<$entity> for EntityRecord {
            fn from(mut row: $entity) -> Self {
                let localized_text = $read_binding(&mut row);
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
                    dir_light: row.dir_light.map(Into::into),
                    spot_light: None, point_light: row.point_light,
                    sprite: row.sprite.map(Into::into),
                    rect_transform: row.rect_transform,
                    ui_canvas: row.ui_canvas,
                    canvas_scaler: row.canvas_scaler,
                    ui_image: row.ui_image.map(Into::into),
                    ui_text: row.ui_text.map(Into::into),
                    ui_shadow: row.ui_shadow.map(Into::into),
                    ui_outline: row.ui_outline,
                    ui_button: row.ui_button,
                    rigid_body_2d: row.rigid_body_2d,
                    collider_2d: row.collider_2d.map(Into::into),
                    tilemap_collider_2d: row.tilemap_collider_2d,
                    animation_player_2d: row.animation_player_2d,
                    layout_group: row.layout_group,
                    layout_element: row.layout_element,
                    grid_2d: row.grid_2d,
                    tilemap: row.tilemap,
                    ui_rect_mask_2d: row.ui_rect_mask_2d,
                    ui_scroll_rect: row.ui_scroll_rect,
                    ui_scrollbar: row.ui_scrollbar,
                    ui_input_field: row.ui_input_field.map(Into::into),
                    ui_navigation: row.ui_navigation,
                    scripts: row.scripts,
                    scripts_next_slot_id: row.scripts_next_slot_id,
                    light_2d: row.light_2d.map(Into::into),
                    shadow_caster_2d: row.shadow_caster_2d,
                    particle_system_2d: row.particle_system_2d.map(Into::into),
                    particle_system_3d: row.particle_system_3d.map(Into::into),
                    content_size_fitter: row.content_size_fitter,
                    ui_slider: row.ui_slider,
                    ui_toggle: row.ui_toggle,
                    ui_toggle_group: row.ui_toggle_group,
                    ui_dropdown: row.ui_dropdown.map(Into::into),
                    ui_canvas_group: row.ui_canvas_group,
                    fixed_joint_2d: row.fixed_joint_2d,
                    hinge_joint_2d: row.hinge_joint_2d,
                    skinned_mesh_3d: row.skinned_mesh_3d,
                    sprite_skin_2d: row.sprite_skin_2d,
                    camera_follow_2d: row.camera_follow_2d.map(Into::into),
                    rigid_body_3d: row.rigid_body_3d,
                    collider_3d: row.collider_3d,
                    fixed_joint_3d: row.fixed_joint_3d,
                    hinge_joint_3d: row.hinge_joint_3d,
                    audio_source: row.audio_source.map(Into::into),
                    audio_listener: row.audio_listener.map(Into::into),
                    snapshot_record_id: row.snapshot_record_id,
                    prefab_link: row.prefab_link,
                    ui_mask: row.ui_mask,
                    sprite_mask_2d: row.sprite_mask_2d,
                    ui_text_links: row.ui_text_links,
                    camera_stack_2d: row.camera_stack_2d,
                    aspect_ratio_fitter: row.aspect_ratio_fitter,
                    lod_group: row.lod_group.map(Into::into),
                    ui_text_overflow: row.ui_text_overflow,
                    composite_collider_2d: row.composite_collider_2d,
                    composite_member_2d: row.composite_member_2d,
                    line_renderer_2d: None, trail_renderer_2d: row.trail_renderer_2d,
                    sorting_group: row.sorting_group,
                    area_directional_force_2d: row.area_directional_force_2d,
                    virtual_camera_2d: row.virtual_camera_2d,
                    virtual_camera_rig_2d: row.virtual_camera_rig_2d,
                    shared_sprite_skeleton_2d: row.shared_sprite_skeleton_2d,
                    localized_text,
                    camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
                    sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
                    timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
                    collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
                    collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
                    canvas_renderer: None,
                }
            }
        }

        fn $decode(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
            let scene = rkyv::from_bytes::<$scene, rkyv::rancor::Error>(payload)
                .map_err(|err| SceneFormatError::Binary(err.to_string()))?;
            if scene.schema_version != $version { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
            let audio_startup_snapshot = [None, $(scene.$snapshot,)?].into_iter().flatten().next();
            Ok(SceneAsset {
                schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d,
                physics_3d: scene.physics_3d, audio_startup_snapshot,
                entities: scene.entities.into_iter().map(Into::into).collect(),
            })
        }
    };
}

archived_scene_with_unit_listener!(56, MixerSceneV56, MixerEntityV56, super::DropdownBeforeLocalization, SerializedAudioSource, decode_mixer,
    |_: &mut MixerEntityV56| None, [audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>], []);
archived_scene_with_unit_listener!(56, LocalizationSceneV56, LocalizationEntityV56, SerializedUiDropdown, super::common::AudioSourceV51, decode_localization,
    |row: &mut LocalizationEntityV56| row.localized_text.take(), [], [localized_text: Option<crate::LocalizedTextBinding>]);

pub(in crate::format) fn decode_bin_v56(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_mixer(payload).or_else(|_| decode_localization(payload))
}

#[cfg(test)]
#[test]
fn mscene56_preserves_both_parent_layouts() {
    let snapshot = me_project::audio_mixer::MixerSnapshotId(me_base::AssetGuid::from_bytes([7; 16]));
    let source = SerializedAudioSource::default();
    let mixer = MixerSceneV56 {
        schema_version: 56, name: "Mixer".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: Some(snapshot),
        entities: vec![MixerEntityV56 { stable_id: 1, audio_source: Some(source.clone()), ..Default::default() }],
    };
    let binding = crate::LocalizedTextBinding { enabled: true, key: "hud.title".into(), ..Default::default() };
    let localization = LocalizationSceneV56 {
        schema_version: 56, name: "Localization".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![LocalizationEntityV56 { stable_id: 2, localized_text: Some(binding.clone()),
            audio_source: Some(source.clone().into()), ..Default::default() }],
    };
    let mut mixer_bytes = b"MSCENE56".to_vec();
    mixer_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&mixer).unwrap());
    let mut localization_bytes = b"MSCENE56".to_vec();
    localization_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&localization).unwrap());
    let mixer = decode_scene_bin(&mixer_bytes).unwrap();
    assert_eq!(mixer.audio_startup_snapshot, Some(snapshot));
    assert_eq!(mixer.entities[0].audio_source.as_ref(), Some(&source));
    let localization = decode_scene_bin(&localization_bytes).unwrap();
    assert_eq!(localization.entities[0].localized_text, Some(binding));
    assert_eq!(localization.entities[0].audio_source.as_ref(), Some(&source));
    assert!(encode_scene_bin(&localization).unwrap().starts_with(crate::format::binary::SCENE_BIN_MAGIC));
}
