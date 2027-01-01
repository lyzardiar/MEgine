//! Frozen v105 scene layout matching `MSCEN105` bit-for-bit.

use super::v107_types::{DecalProjectorV107, Light2DV107, UiShadowV107, UiTextV107};
use super::v108_types::{Collider2DV108, ParticleSystem2DV108, SpriteShape2DV108, WithMaterialV108};
use super::v57::entity_array_reaches_root;
use crate::format::*;

/// Exact v105 `EntityRecord` layout. Defined directly rather than through
/// `archive_scene!` because `lod_group`, `navmesh_surface_3d`, and
/// `nav_agent_3d` already use their current layouts in v105.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV105 {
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
    spot_light: Option<me_render::SpotLight>,
    sprite: Option<SerializedSpriteRenderer>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<SerializedUiImage>,
    ui_text: Option<UiTextV107>,
    ui_shadow: Option<UiShadowV107>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<SerializedUiButton>,
    rigid_body_2d: Option<RigidBody2D>,
    #[rkyv(with = rkyv::with::Map<WithMaterialV108>)]
    collider_2d: Option<Collider2DV108>,
    #[rkyv(with = rkyv::with::Map<physics_material::WithMaterial>)]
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
    light_2d: Option<Light2DV107>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<ParticleSystem2DV108>,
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
    sprite_shape_2d: Option<SpriteShape2DV108>,
    #[rkyv(with = rkyv::with::Skip)]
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
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<SurfaceEffector2D>,
    ui_raw_image: Option<crate::UiRawImage>,
    constant_force_2d: Option<ConstantForce2D>,
    relative_joint_2d: Option<SerializedRelativeJoint2D>,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    #[rkyv(with = rkyv::with::Skip)]
    one_way_platform_2d_source: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayer>,
    animator_controller: Option<super::animator::SerializedAnimatorControllerV106>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    physics_combine_3d: Option<me_physics::PhysicsCombine3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<crate::MeshTextureRefs>,
    collider_2d_material_path: String,
    tilemap_collider_2d_material_path: String,
    canvas_renderer: Option<CanvasRendererSettings>,
    collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>,
    character_controller_3d: Option<me_physics::CharacterController3D>,
    mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>,
    particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
    rig_3d: Option<super::rig::SerializedRig3DV106>,
    ragdoll_3d: Option<me_scene::Ragdoll3D>,
    navmesh_obstacle_3d: Option<me_scene::NavMeshObstacle3D>,
    decal_projector: Option<DecalProjectorV107>,
    ui_safe_area: Option<me_scene::UiSafeArea>,
    ui_tooltip: Option<me_scene::UiTooltipTrigger>,
    render_target_layers_3d: Option<me_render::RenderTargetLayers3D>,
    post_process_volume_3d: Option<SerializedPostProcessVolume3D>,
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct SceneV105 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    entities: Vec<EntityV105>,
}

impl From<EntityV105> for EntityRecord {
    fn from(row: EntityV105) -> Self {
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
            spot_light: row.spot_light,
            sprite: row.sprite,
            rect_transform: row.rect_transform,
            ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image,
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
            ui_input_field: row.ui_input_field,
            ui_navigation: row.ui_navigation,
            scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d.map(Into::into),
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d.map(Into::into),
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
            sprite_shape_2d: row.sprite_shape_2d.map(Into::into),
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
            line_renderer_2d: row.line_renderer_2d,
            sprite_ik_2d: row.sprite_ik_2d,
            navmesh_surface_3d: row.navmesh_surface_3d,
            nav_agent_3d: row.nav_agent_3d,
            ui_event_trigger: row.ui_event_trigger,
            surface_effector_2d: row.surface_effector_2d,
            ui_raw_image: row.ui_raw_image,
            constant_force_2d: row.constant_force_2d,
            relative_joint_2d: row.relative_joint_2d,
            buoyancy_effector_2d: row.buoyancy_effector_2d,
            navmesh_link_3d: row.navmesh_link_3d,
            one_way_platform_2d: row.one_way_platform_2d,
            one_way_platform_2d_source: row.one_way_platform_2d_source,
            timeline_player: row.timeline_player,
            animator_controller: row.animator_controller.map(Into::into),
            collider_material_3d: row.collider_material_3d,
            physics_combine_3d: row.physics_combine_3d,
            static_mesh_3d: row.static_mesh_3d,
            prefab_audio_tracked: row.prefab_audio_tracked,
            mesh_textures: row.mesh_textures,
            collider_2d_material_path: row.collider_2d_material_path,
            tilemap_collider_2d_material_path: row.tilemap_collider_2d_material_path,
            canvas_renderer: row.canvas_renderer,
            collider_geometry_3d: row.collider_geometry_3d.map(Into::into),
            character_controller_3d: row.character_controller_3d,
            mesh_surface_shader: row.mesh_surface_shader,
            particle_modules_3d: row.particle_modules_3d,
            rig_3d: row.rig_3d.map(Into::into),
            ragdoll_3d: row.ragdoll_3d,
            navmesh_obstacle_3d: row.navmesh_obstacle_3d,
            decal_projector: row.decal_projector.map(Into::into),
            ui_safe_area: row.ui_safe_area,
            ui_tooltip: row.ui_tooltip,
            render_target_layers_3d: row.render_target_layers_3d,
            post_process_volume_3d: row.post_process_volume_3d,
            distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None,
            distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None,
            configurable_joint_3d: None,
            reflection_probe: None,
            water_surface_3d: None,
            foliage_sway_3d: None,
            instanced_foliage_3d: None,
        advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None,
        }
    }
}

pub(in crate::format) fn decode_bin_v105(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    if let Ok(root) = rkyv::access::<ArchivedSceneV105, rkyv::rancor::Error>(payload)
        && u32::from(root.schema_version) == 105
        && entity_array_reaches_root(root.entities.as_slice(), root)
    {
        let row: SceneV105 = rkyv::deserialize::<_, rkyv::rancor::Error>(root)
            .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
        return Ok(SceneAsset {
            schema_version: row.schema_version,
            name: row.name,
            physics_2d: row.physics_2d,
            physics_3d: row.physics_3d,
            audio_startup_snapshot: row.audio_startup_snapshot,
            entities: row.entities.into_iter().map(Into::into).collect(),
        });
    }
    Err(SceneFormatError::Binary("unrecognized MSCEN105 entity layout".into()))
}

crate::format::binary::preview::preview_reader!(preview_v105, ArchivedSceneV105, 105, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?,
    visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.render_target_layers_3d.is_some()
        || row.decal_projector.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

#[cfg(test)]
mod tests {
    use super::*;
    use me_physics::{
        JointLinearLimits2D, JointLinearLimits3D, JointLinearMotor2D, JointLinearMotor3D,
        JointSpringModel, SerializedBodyBinding,
    };

    #[test]
    fn mscene105_upgrades_preserving_v105_fields_and_defaults_extended_joints() {
        let lod = SerializedLodGroup {
            local_center: [1.0, 2.0, 3.0], local_diameter: 8.0, fade_mode: SerializedLodFadeMode::CrossFade,
            levels: vec![SerializedLodLevel { min_screen_height: 0.4, members: vec![SerializedLodMemberRef::Entity(2)], fade_transition_width: 0.25 }],
        };
        let surface = crate::SerializedNavMeshSurface3D { enabled: true, asset_path: "assets/Nav/main.navmesh.bin".into(), agent_type_id: 2, ..Default::default() };
        let agent = crate::SerializedNavAgent3D { enabled: true, speed: 5.5, agent_type_id: 2, ..Default::default() };
        let volume = SerializedPostProcessVolume3D {
            enabled: true, is_global: false, shape: SerializedPostProcessVolumeShape::Sphere { radius: 6.0 },
            blend_distance: 1.5, weight: 0.8, priority: 3, exposure_ev: Some(0.5), bloom_intensity: Some(0.75),
            color_grading: Some(SerializedColorGradingSettings { enabled: true, saturation: 0.2, ..Default::default() }),
            vignette: Some(SerializedVignetteSettings { enabled: true, intensity: 0.35, ..Default::default() }),
        };
        let old = SceneV105 {
            schema_version: 105, name: "Legacy v105".into(),
            entities: vec![
                EntityV105 {
                    stable_id: 1, name: "Root".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                    lod_group: Some(lod.clone()), navmesh_surface_3d: Some(surface.clone()), nav_agent_3d: Some(agent),
                    post_process_volume_3d: Some(volume), ..Default::default()
                },
                EntityV105 { stable_id: 2, name: "Member".into(), active: true, parent_id: Some(1), rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], ..Default::default() },
            ],
            ..Default::default()
        };
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V105.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (105, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());
        let root = &scene.entities[0];
        assert_eq!((root.lod_group.as_ref(), root.navmesh_surface_3d.as_ref(), root.nav_agent_3d.as_ref(), root.post_process_volume_3d.as_ref()), (Some(&lod), Some(&surface), Some(&agent), Some(&volume)));
        assert!(root.distance_joint_2d.is_none() && root.spring_joint_2d.is_none() && root.prismatic_joint_2d.is_none());
        assert!(root.distance_joint_3d.is_none() && root.spring_joint_3d.is_none() && root.prismatic_joint_3d.is_none());
        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
    }

    #[test]
    fn v106_round_trips_all_six_extended_joints() {
        let mut scene = decode_scene_ron(&format!(r#"(
            schema_version: {SCENE_SCHEMA_VERSION}, name: "Current schema",
            entities: [
                (stable_id: 1, name: "Host", tag: "", parent_id: None, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
                (stable_id: 2, name: "Target", tag: "", parent_id: None, translation: (2.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
            ],
        )"#)).unwrap();
        let row = &mut scene.entities[0];
        row.distance_joint_2d = Some(SerializedDistanceJoint2D {
            enabled: false, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.5, -0.25], local_anchor_b: [-0.5, 0.75],
            auto_configure_distance: false, distance: 3.5, max_distance_only: true,
        });
        row.spring_joint_2d = Some(SerializedSpringJoint2D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: false,
            auto_configure_connected_anchor: false, local_anchor_a: [0.2, 0.3], local_anchor_b: [-0.4, 0.1],
            auto_configure_distance: false, rest_length: 2.25, stiffness: 180.0, damping: 14.0,
            spring_model: JointSpringModel::AccelerationBased,
        });
        row.prismatic_joint_2d = Some(SerializedPrismaticJoint2D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.0, 0.5], local_anchor_b: [0.0, -0.5],
            local_axis: [0.6, 0.8], reference_angle_deg: 15.0,
            use_limits: true, limits: JointLinearLimits2D { min_distance: -2.0, max_distance: 4.0 },
            use_motor: true, motor: JointLinearMotor2D { target_speed: 3.0, max_force: 250.0 },
        });
        row.distance_joint_3d = Some(SerializedDistanceJoint3D {
            enabled: false, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.5, -0.25, 1.0], local_anchor_b: [-0.5, 0.75, -1.0],
            auto_configure_distance: false, distance: 4.5, max_distance_only: true,
        });
        row.spring_joint_3d = Some(SerializedSpringJoint3D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: false,
            auto_configure_connected_anchor: false, local_anchor_a: [0.2, 0.3, -0.1], local_anchor_b: [-0.4, 0.1, 0.6],
            auto_configure_distance: false, rest_length: 3.25, stiffness: 220.0, damping: 18.0,
            spring_model: JointSpringModel::AccelerationBased,
        });
        row.prismatic_joint_3d = Some(SerializedPrismaticJoint3D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.0, 0.5, 0.25], local_anchor_b: [0.0, -0.5, -0.25],
            local_axis_a: [0.0, 0.6, 0.8], local_axis_b: [0.0, 0.8, 0.6], reference_angle_deg: -20.0,
            use_limits: true, limits: JointLinearLimits3D { min_distance: -3.0, max_distance: 5.0 },
            use_motor: true, motor: JointLinearMotor3D { target_speed: -2.5, max_force: 400.0 },
        });
        let bin = encode_scene_bin(&scene).unwrap();
        assert!(bin.starts_with(SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&bin).unwrap(), scene);
        let dir = std::env::temp_dir().join(format!("mengine-v106-roundtrip-{}", std::process::id()));
        let path = dir.join("scene.mscene.ron");
        save_scene_ron(&path, &scene).unwrap();
        let loaded = load_scene_ron(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded, scene);
    }
}
