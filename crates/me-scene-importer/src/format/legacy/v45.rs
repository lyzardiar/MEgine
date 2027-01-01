//! MSCENE45 layout with rigid body interpolation, before script priority and particle noise.

use super::sprite_renderer::LegacySpriteRenderer;
use super::common::AudioSourceV51;
use super::v9::GridV9;
use super::v22::ImageV22;
use super::v11::SlotV11;
use super::{super::*, particle_v44::ParticleV44};
use rkyv::{Archive, Deserialize, rancor::Error};

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV45 {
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
    ui_image: Option<ImageV22>,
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
    scripts: Vec<SlotV11>,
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
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct SceneV45 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV45>,
}

pub(in crate::format) fn decode_bin_v45(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let old = rkyv::from_bytes::<SceneV45, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if old.schema_version != 45 { return Err(SceneFormatError::UnsupportedVersion(old.schema_version)); }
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
                scripts: row.scripts.into_iter().map(Into::into).collect(), scripts_next_slot_id: row.scripts_next_slot_id, light_2d: row.light_2d.map(Into::into),
                shadow_caster_2d: row.shadow_caster_2d, particle_system_2d: row.particle_system_2d.map(Into::into), content_size_fitter: row.content_size_fitter,
                ui_slider: row.ui_slider, ui_toggle: row.ui_toggle.map(Into::into), ui_toggle_group: row.ui_toggle_group,
                ui_dropdown: row.ui_dropdown.map(Into::into), ui_canvas_group: row.ui_canvas_group, fixed_joint_2d: row.fixed_joint_2d,
                hinge_joint_2d: row.hinge_joint_2d, skinned_mesh_3d: row.skinned_mesh_3d, sprite_skin_2d: row.sprite_skin_2d.map(Into::into),
                camera_follow_2d: row.camera_follow_2d.map(Into::into), rigid_body_3d: row.rigid_body_3d, collider_3d: row.collider_3d,
                fixed_joint_3d: row.fixed_joint_3d, hinge_joint_3d: row.hinge_joint_3d, audio_source: row.audio_source.map(Into::into),
                audio_listener: row.audio_listener.map(Into::into), snapshot_record_id: row.snapshot_record_id, prefab_link: row.prefab_link,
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
fn script_priority_migrates_v45_slots_and_keeps_interpolation() {
    use me_physics::RigidBodyInterpolation2D;
    let body = RigidBody2D { interpolation: RigidBodyInterpolation2D::Interpolate, linear_velocity: [2.0, -1.0], ..Default::default() };
    let mask = SerializedRectMask2D { softness: [7, 11], ..Default::default() };
    let row = EntityV45 { stable_id: 501, name: "Interpolated slots".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
        rigid_body_2d: Some(body), ui_rect_mask_2d: Some(mask), ui_image: Some(super::v22::alpha_fixture_image()),
        scripts: super::v11::priority_fixture_slots(), scripts_next_slot_id: Some(51), ..Default::default() };
    let scene = SceneV45 { schema_version: 45, name: "V45 slots".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), entities: vec![row] };
    let mut bytes = b"MSCENE45".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&scene).unwrap());
    let loaded = super::assert_priority_migration(&bytes);
    assert_eq!(loaded.entities[0].rigid_body_2d, Some(body));
    assert_eq!(loaded.entities[0].ui_rect_mask_2d, Some(mask));
    assert_eq!(loaded.entities[0].ui_image, Some(super::v22::alpha_fixture_image().into()));
}

#[test]
fn particle_noise_legacy_v44_and_current_roundtrip() {
    use me_physics::RigidBodyInterpolation2D;
    use me_vfx::{ParticleBurst, ParticleNoise2D, ParticleSeed, ParticleShape, ParticleSimulationSpace};

    let particle = ParticleV44 {
        duration: 1.0, looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
        shape: ParticleShape::Point, direction_degrees: [0.0; 2], start_speed: [1.0; 2], lifetime: [1.0; 2],
        acceleration: [0.0, -8.0], seed: ParticleSeed::Fixed(1), simulation_space: ParticleSimulationSpace::World,
        max_particles: 4, ..Default::default()
    };
    let witness44 = super::v44::particle_noise_witness(particle.clone());
    let body = RigidBody2D { enabled: false, interpolation: RigidBodyInterpolation2D::Interpolate, ..Default::default() };
    let scene45 = SceneV45 {
        schema_version: 45, name: "Particle Noise and Interpolation Legacy".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![EntityV45 {
            stable_id: 1, name: "Legacy45".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            rigid_body_2d: Some(body), particle_system_2d: Some(particle.clone()), ..Default::default()
        }],
    };
    let mut witness45 = b"MSCENE45".to_vec();
    witness45.extend_from_slice(&rkyv::to_bytes::<Error>(&scene45).unwrap());
    let expected = SerializedParticleSystem2D::from(particle);
    for (witness, expected_body) in [(&witness44, None), (&witness45, Some(body))] {
        let mut current = decode_scene_bin(witness).unwrap();
        assert_eq!(current.schema_version, SCENE_SCHEMA_VERSION);
        let row = &mut current.entities[0];
        assert_eq!(row.rigid_body_2d, expected_body);
        let imported = row.particle_system_2d.as_mut().unwrap();
        assert_eq!(*imported, expected);
        assert_eq!(imported.noise, ParticleNoise2D::default());
        imported.noise = ParticleNoise2D { enabled: true, strength: 16.0, frequency: 2.0, seed: u32::MAX };
        let cooked = encode_scene_bin(&current).unwrap();
        assert!(cooked.starts_with(super::super::binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&cooked).unwrap(), current);
        assert_eq!(decode_scene_ron(&ron::to_string(&current).unwrap()).unwrap(), current);
    }
    let partial: SerializedParticleSystem2D = ron::from_str("(noise:(seed:4294967295))").unwrap();
    assert_eq!(partial.noise, ParticleNoise2D { seed: u32::MAX, ..Default::default() });
    for (variable, witness) in [("ME_PARTICLE_NOISE_LEGACY_WITNESS", witness44), ("ME_PARTICLE_NOISE_INTERPOLATION_WITNESS", witness45)] {
        if let Some(path) = std::env::var_os(variable) { std::fs::write(path, witness).unwrap(); }
    }
}
