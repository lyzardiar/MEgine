//! Frozen binary layouts used by the Prefab Apply and 3D joints candidates.

use super::v9::GridV9;
use super::v22::ImageV22;
use super::v11::SlotV11;
use super::common::TextV4;
use super::v6::{ColliderV6, RigidBodyV6};
use crate::format::*;
use super::v14::particle_v23::ParticleV23;
use rkyv::{Archive, Deserialize, Serialize, rancor::Error};

macro_rules! entity_v27 {
    ($name:ident { $($(#[$attr:meta])* $extra:ident: $type:ty,)* }) => {
        #[derive(Archive, Deserialize, Serialize)]
        struct $name {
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
            sprite: Option<super::v25::SpriteV25>,
            rect_transform: Option<SerializedRectTransform>,
            ui_canvas: Option<SerializedUiCanvas>,
            canvas_scaler: Option<CanvasScaler>,
            ui_image: Option<ImageV22>,
            ui_text: Option<TextV4>,
            ui_button: Option<super::canvas_sprite_swap::ButtonV52>,
            rigid_body_2d: Option<RigidBodyV6>,
            collider_2d: Option<ColliderV6>,
            tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
            animation_player_2d: Option<SerializedAnimationPlayer2D>,
            layout_group: Option<UiLayoutGroup>,
            layout_element: Option<UiLayoutElement>,
            grid_2d: Option<GridV9>,
            tilemap: Option<SerializedTilemap>,
            ui_rect_mask_2d: Option<SerializedRectMask2D>,
            ui_scroll_rect: Option<SerializedScrollRect>,
            ui_input_field: Option<crate::format::legacy::input_field_v84::InputFieldV84>,
            ui_navigation: Option<SerializedUiNavigation>,
            scripts: Vec<SlotV11>,
            scripts_next_slot_id: Option<u32>,
            light_2d: Option<super::v107_types::Light2DV107>,
            shadow_caster_2d: Option<SerializedShadowCaster2D>,
            particle_system_2d: Option<ParticleV23>,
            content_size_fitter: Option<ContentSizeFitter>,
            ui_slider: Option<SerializedUiSlider>,
            ui_toggle: Option<super::canvas_sprite_swap::ToggleV52>,
            ui_toggle_group: Option<UiToggleGroup>,
            ui_dropdown: Option<super::DropdownBeforeLocalization>,
            ui_canvas_group: Option<SerializedCanvasGroup>,
            fixed_joint_2d: Option<SerializedFixedJoint2D>,
            hinge_joint_2d: Option<SerializedHingeJoint2D>,
            skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
            sprite_skin_2d: Option<super::SpriteSkinV49>,
            camera_follow_2d: Option<crate::format::legacy::CameraFollowV72>,
            rigid_body_3d: Option<RigidBody3D>,
            collider_3d: Option<Collider3D>,
            $($(#[$attr])* $extra: $type,)*
        }

        impl $name {
            fn into_current(self, prefab_link: Option<crate::SerializedPrefabLink>,
                fixed_joint_3d: Option<SerializedFixedJoint3D>, hinge_joint_3d: Option<SerializedHingeJoint3D>) -> EntityRecord {
                EntityRecord { line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None, sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
                    stable_id: self.stable_id,
                    name: self.name,
                    tag: self.tag,
                    active: self.active,
                    layer: self.layer,
                    is_static: self.is_static,
                    parent_id: self.parent_id,
                    sibling_index: self.sibling_index,
                    translation: self.translation,
                    rotation: self.rotation,
                    scale: self.scale,
                    mesh: self.mesh,
                    camera: self.camera,
                    dir_light: self.dir_light.map(Into::into),
                    spot_light: None, point_light: self.point_light,
                    sprite: self.sprite.map(Into::into),
                    rect_transform: self.rect_transform,
                    ui_canvas: self.ui_canvas,
                    canvas_scaler: self.canvas_scaler,
                    ui_image: self.ui_image.map(Into::into),
                    ui_text: self.ui_text.map(Into::into),
                    ui_button: self.ui_button.map(Into::into),
                    rigid_body_2d: self.rigid_body_2d.map(Into::into),
                    collider_2d: self.collider_2d.map(Into::into),
                    tilemap_collider_2d: self.tilemap_collider_2d,
                    animation_player_2d: self.animation_player_2d,
                    layout_group: self.layout_group,
                    layout_element: self.layout_element,
                    grid_2d: self.grid_2d.map(Into::into),
                    tilemap: self.tilemap,
                    ui_rect_mask_2d: self.ui_rect_mask_2d,
                    ui_scroll_rect: self.ui_scroll_rect,
                    ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None,
                    ui_input_field: self.ui_input_field.map(Into::into),
                    ui_navigation: self.ui_navigation,
                    scripts: self.scripts.into_iter().map(Into::into).collect(),
                    scripts_next_slot_id: self.scripts_next_slot_id,
                    light_2d: self.light_2d.map(Into::into),
                    shadow_caster_2d: self.shadow_caster_2d,
                    particle_system_2d: self.particle_system_2d.map(Into::into),
                    content_size_fitter: self.content_size_fitter,
                    ui_slider: self.ui_slider,
                    ui_toggle: self.ui_toggle.map(Into::into),
                    ui_toggle_group: self.ui_toggle_group,
                    ui_dropdown: self.ui_dropdown.map(Into::into),
                    ui_canvas_group: self.ui_canvas_group,
                    ui_shadow: None,
                    ui_outline: None,
                    ui_mask: None,
                    sprite_mask_2d: None,
                    ui_text_links: None, localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
                    sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
                    timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
                    collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
                    collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
                    canvas_renderer: None,
            camera_stack_2d: None,
                    fixed_joint_2d: self.fixed_joint_2d,
                    hinge_joint_2d: self.hinge_joint_2d,
                    skinned_mesh_3d: self.skinned_mesh_3d,
                    sprite_skin_2d: self.sprite_skin_2d.map(Into::into),
                    camera_follow_2d: self.camera_follow_2d.map(Into::into),
                    rigid_body_3d: self.rigid_body_3d,
                    collider_3d: self.collider_3d,
                    audio_source: None, audio_listener: None,
                    snapshot_record_id: None, prefab_link, fixed_joint_3d, hinge_joint_3d,
                }
            }
        }
    };
}

entity_v27!(PrefabEntityV27 {
    #[rkyv(with = rkyv::with::Skip)] snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
});

entity_v27!(JointEntityV27 {
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    #[rkyv(with = rkyv::with::Skip)] snapshot_record_id: Option<u64>,
});

#[derive(Archive, Deserialize, Serialize)]
struct PrefabSceneV27 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<PrefabEntityV27>,
}

#[derive(Archive, Deserialize, Serialize)]
struct JointSceneV27 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<JointEntityV27>,
}

pub(in crate::format) fn decode_bin_v27(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    // Both candidates used this header. Resolve an overlapping structural decode by
    // checking the original payload against each writer's exact archived layout.
    let prefab = rkyv::from_bytes::<PrefabSceneV27, Error>(payload);
    let joints = rkyv::from_bytes::<JointSceneV27, Error>(payload);
    let (prefab, joints) = match (prefab, joints) {
        (Ok(prefab), Ok(joints)) if !prefab.entities.is_empty() => {
            let matches_prefab = rkyv::to_bytes::<Error>(&prefab).is_ok_and(|bytes| bytes.as_slice() == payload);
            let matches_joints = rkyv::to_bytes::<Error>(&joints).is_ok_and(|bytes| bytes.as_slice() == payload);
            match (matches_prefab, matches_joints) {
                (true, false) => (Some(prefab), None),
                (false, true) => (None, Some(joints)),
                _ => return Err(SceneFormatError::Binary("ambiguous MSCENE27 scene layout".into())),
            }
        }
        (Ok(prefab), _) => (Some(prefab), None),
        (_, Ok(joints)) => (None, Some(joints)),
        (Err(prefab), Err(joints)) => return Err(SceneFormatError::Binary(format!("invalid MSCENE27 scene (Prefab: {prefab}; joints: {joints})"))),
    };
    let scene = if let Some(scene) = prefab {
        SceneAsset { schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d, audio_startup_snapshot: None,
            entities: scene.entities.into_iter().map(|row| { let link = row.prefab_link.clone(); row.into_current(link, None, None) }).collect() }
    } else {
        let scene = joints.expect("one v27 layout decoded");
        SceneAsset { schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d, audio_startup_snapshot: None,
            entities: scene.entities.into_iter().map(|row| { let (fixed, hinge) = (row.fixed_joint_3d, row.hinge_joint_3d); row.into_current(None, fixed, hinge) }).collect() }
    };
    if scene.schema_version != 27 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(scene)
}
