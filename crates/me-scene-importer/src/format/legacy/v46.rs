//! MSCENE46/47 layouts with script execution priorities, before particle noise.

use super::sprite_renderer::LegacySpriteRenderer;
use super::common::AudioSourceV51;
use super::v9::GridV9;
use super::particle_v44::ParticleV44;
use super::v22::ImageV22;
use super::super::*;
use rkyv::{Archive, Deserialize, rancor::Error};

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct PrefabLinkV46 {
    source: PrefabSourceV46,
    instance_root_id: u64,
    source_entity_id: u64,
    overridden_fields: std::collections::BTreeSet<String>,
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct PrefabSourceV46 {
    guid: Option<me_base::AssetGuid>,
    path: String,
}

impl From<PrefabLinkV46> for crate::SerializedPrefabLink {
    fn from(link: PrefabLinkV46) -> Self {
        Self { source: crate::PrefabSourceRef { guid: link.source.guid, path: link.source.path },
            instance_root_id: link.instance_root_id, source_entity_id: link.source_entity_id, overridden_fields: link.overridden_fields }
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV46<Image> {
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
    dir_light: Option<super::common::DirLightRecord>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<LegacySpriteRenderer>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Image,
    ui_text: Option<super::v33::InlineTextV37>,
    ui_shadow: Option<super::v107_types::UiShadowV107>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<super::canvas_sprite_swap::ButtonV52>,
    rigid_body_2d: Option<RigidBody2D>,
    collider_2d: Option<super::v33::ColliderV35>,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<GridV9>,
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
    particle_system_2d: Option<ParticleV44>,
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
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<AudioSourceV51>,
    audio_listener: Option<super::common::AudioListenerUnit>,
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<PrefabLinkV46>,
    ui_mask: Option<SerializedUiMask>,
    sprite_mask_2d: Option<SerializedSpriteMask2D>,
    ui_text_links: Option<UiTextLinks>,
    camera_stack_2d: Option<SerializedCameraStack2D>,
    aspect_ratio_fitter: Option<AspectRatioFitter>,
    lod_group: Option<super::v104::SerializedLodGroupV104>,
    ui_text_overflow: Option<UiTextOverflow>,
    composite_collider_2d: Option<CompositeCollider2D>,
    composite_member_2d: Option<SerializedCompositeMember2D>,
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct SceneV46<Image> {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV46<Image>>,
}

pub(in crate::format) fn decode_bin_v46(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let old = rkyv::from_bytes::<SceneV46<Option<ImageV22>>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    into_current(old, 46)
}

pub(in crate::format) fn decode_bin_v47(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let old = rkyv::from_bytes::<SceneV46<Option<super::UiImageBeforeRenderTexture>>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    into_current(old, 47)
}

fn into_current(old: SceneV46<Option<impl Into<SerializedUiImage>>>, version: u32) -> Result<SceneAsset, SceneFormatError> {
    if old.schema_version != version { return Err(SceneFormatError::UnsupportedVersion(old.schema_version)); }
    Ok(SceneAsset {
        schema_version: old.schema_version,
        name: old.name,
        physics_2d: old.physics_2d,
        physics_3d: old.physics_3d, audio_startup_snapshot: None,
        entities: old.entities.into_iter().map(|row| EntityRecord { line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None, sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
                stable_id: row.stable_id, name: row.name, tag: row.tag,
                active: row.active, layer: row.layer, is_static: row.is_static,
                parent_id: row.parent_id, sibling_index: row.sibling_index, translation: row.translation,
                rotation: row.rotation, scale: row.scale, mesh: row.mesh,
                camera: row.camera, dir_light: row.dir_light.map(Into::into), spot_light: None, point_light: row.point_light,
                sprite: row.sprite.map(Into::into), rect_transform: row.rect_transform, ui_canvas: row.ui_canvas,
                canvas_scaler: row.canvas_scaler, ui_image: row.ui_image.map(Into::into), ui_text: row.ui_text.map(Into::into),
                ui_shadow: row.ui_shadow.map(Into::into), ui_outline: row.ui_outline, ui_button: row.ui_button.map(Into::into),
                rigid_body_2d: row.rigid_body_2d, collider_2d: row.collider_2d.map(Into::into), tilemap_collider_2d: row.tilemap_collider_2d,
                animation_player_2d: row.animation_player_2d, layout_group: row.layout_group, layout_element: row.layout_element,
                grid_2d: row.grid_2d.map(Into::into), tilemap: row.tilemap, ui_rect_mask_2d: row.ui_rect_mask_2d,
                ui_scroll_rect: row.ui_scroll_rect, ui_input_field: row.ui_input_field.map(Into::into), ui_navigation: row.ui_navigation,
                scripts: row.scripts, scripts_next_slot_id: row.scripts_next_slot_id, light_2d: row.light_2d.map(Into::into),
                shadow_caster_2d: row.shadow_caster_2d, particle_system_2d: row.particle_system_2d.map(Into::into), content_size_fitter: row.content_size_fitter,
                ui_slider: row.ui_slider, ui_toggle: row.ui_toggle.map(Into::into), ui_toggle_group: row.ui_toggle_group,
                ui_dropdown: row.ui_dropdown.map(Into::into), ui_canvas_group: row.ui_canvas_group, fixed_joint_2d: row.fixed_joint_2d,
                hinge_joint_2d: row.hinge_joint_2d, skinned_mesh_3d: row.skinned_mesh_3d, sprite_skin_2d: row.sprite_skin_2d.map(Into::into),
                camera_follow_2d: row.camera_follow_2d.map(Into::into), rigid_body_3d: row.rigid_body_3d, collider_3d: row.collider_3d,
                fixed_joint_3d: row.fixed_joint_3d, hinge_joint_3d: row.hinge_joint_3d, audio_source: row.audio_source.map(Into::into),
                audio_listener: row.audio_listener.map(Into::into), snapshot_record_id: row.snapshot_record_id, prefab_link: row.prefab_link.map(Into::into),
                ui_mask: row.ui_mask, sprite_mask_2d: row.sprite_mask_2d, ui_text_links: row.ui_text_links, localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
                sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
                timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
                collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
                collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
                canvas_renderer: None,
                camera_stack_2d: row.camera_stack_2d,
                ui_scrollbar: row.ui_scrollbar,
                aspect_ratio_fitter: row.aspect_ratio_fitter,
                lod_group: row.lod_group.map(Into::into), ui_text_overflow: row.ui_text_overflow, composite_collider_2d: row.composite_collider_2d,
                composite_member_2d: row.composite_member_2d,
        }).collect(),
    })
}

#[test]
fn image_alpha_migrates_v46_linked_image_without_losing_priority_interpolation_or_softness() {
    let body = RigidBody2D { interpolation: me_physics::RigidBodyInterpolation2D::Interpolate, ..Default::default() };
    let mask = SerializedRectMask2D { softness: [7, 11], ..Default::default() };
    let scripts = [ScriptSlot { slot_id: 4, execution_priority: -8, script_path: "assets/ordered.js".into(), ..Default::default() },
        ScriptSlot { slot_id: 6, execution_priority: 12, ..Default::default() }];
    let source = PrefabSourceV46 { guid: Some(me_base::AssetGuid([31; 16])), path: "assets/Legacy.prefab.ron".into() };
    let row = EntityV46 { stable_id: 501, name: "Linked image".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
        rigid_body_2d: Some(body), ui_rect_mask_2d: Some(mask), ui_image: Some(super::v22::alpha_fixture_image()),
        scripts: scripts.to_vec(), scripts_next_slot_id: Some(51), particle_system_2d: Some(ParticleV44::default()), prefab_link: Some(PrefabLinkV46 { source,
            instance_root_id: 501, source_entity_id: 33, overridden_fields: ["ui_image.color".into()].into() }), ..Default::default() };
    let scene = SceneV46 { schema_version: 46, name: "Before Alpha".into(), physics_2d: Default::default(), physics_3d: Default::default(), entities: vec![row] };
    let mut bytes = b"MSCENE46".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&scene).unwrap());

    let loaded = decode_scene_bin(&bytes).unwrap();
    let row = &loaded.entities[0];
    assert_eq!(row.scripts, scripts);
    assert_eq!(row.scripts_next_slot_id, Some(51));
    assert_eq!(row.rigid_body_2d, Some(body));
    assert_eq!(row.ui_rect_mask_2d, Some(mask));
    assert_eq!(row.ui_image, Some(super::v22::alpha_fixture_image().into()));
    assert_eq!(row.particle_system_2d, Some(ParticleV44::default().into()));
    let link = row.prefab_link.as_ref().unwrap();
    assert_eq!(link.source.guid, Some(me_base::AssetGuid([31; 16])));
    assert_eq!(link.source.path, "assets/Legacy.prefab.ron");
    assert_eq!((link.instance_root_id, link.source_entity_id), (501, 33));
    assert_eq!(link.overridden_fields, std::collections::BTreeSet::from(["@components-before-95.46".into(), "ui_image.color".into()]));
    let written = encode_scene_bin(&loaded).unwrap();
    assert!(written.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&written).unwrap(), loaded);
}

#[test]
fn particle_noise_migrates_v47_without_losing_image_alpha() {
    use me_vfx::ParticleNoise2D;

    let image = super::UiImageBeforeRenderTexture { alpha_hit_threshold: Some(0.5), ..Default::default() };
    let particle = ParticleV44 { start_speed: [2.0, 3.0], ..Default::default() };
    let row = EntityV46 { stable_id: 1, name: "Alpha and particles".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
        ui_image: Some(image.clone()), particle_system_2d: Some(particle.clone()), ..Default::default() };
    let scene = SceneV46 { schema_version: 47, name: "Before Noise".into(), physics_2d: Default::default(), physics_3d: Default::default(), entities: vec![row] };
    let mut bytes = b"MSCENE47".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&scene).unwrap());

    let mut current = decode_scene_bin(&bytes).unwrap();
    let row = &mut current.entities[0];
    assert_eq!(row.ui_image, Some(image.into()));
    assert_eq!(row.particle_system_2d, Some(particle.into()));
    let noise = &mut row.particle_system_2d.as_mut().unwrap().noise;
    assert_eq!(*noise, ParticleNoise2D::default());
    *noise = ParticleNoise2D { enabled: true, strength: 16.0, frequency: 2.0, seed: u32::MAX };
    let written = encode_scene_bin(&current).unwrap();
    assert!(written.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&written).unwrap(), current);
}
