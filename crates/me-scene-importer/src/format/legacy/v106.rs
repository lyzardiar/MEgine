//! Frozen v106 scene layout matching `MSCEN106` bit-for-bit.

use super::animator::SerializedAnimatorControllerV106;
use super::rig::SerializedRig3DV106;
use super::v107_types::{DecalProjectorV107, Light2DV107, UiShadowV107, UiTextV107};
use super::v108_types::{Collider2DV108, ParticleSystem2DV108, SpriteShape2DV108, WithMaterialV108};
use super::v57::entity_array_reaches_root;
use crate::format::*;

/// Exact v106 `EntityRecord` layout matching `MSCEN106` before
/// `configurable_joint_3d`, `sub_state_machine_3d`, and rig constraints/foot IK.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV106 {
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
    animator_controller: Option<SerializedAnimatorControllerV106>,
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
    rig_3d: Option<SerializedRig3DV106>,
    ragdoll_3d: Option<me_scene::Ragdoll3D>,
    navmesh_obstacle_3d: Option<me_scene::NavMeshObstacle3D>,
    decal_projector: Option<DecalProjectorV107>,
    ui_safe_area: Option<me_scene::UiSafeArea>,
    ui_tooltip: Option<me_scene::UiTooltipTrigger>,
    render_target_layers_3d: Option<me_render::RenderTargetLayers3D>,
    post_process_volume_3d: Option<SerializedPostProcessVolume3D>,
    distance_joint_2d: Option<SerializedDistanceJoint2D>,
    spring_joint_2d: Option<SerializedSpringJoint2D>,
    prismatic_joint_2d: Option<SerializedPrismaticJoint2D>,
    distance_joint_3d: Option<SerializedDistanceJoint3D>,
    spring_joint_3d: Option<SerializedSpringJoint3D>,
    prismatic_joint_3d: Option<SerializedPrismaticJoint3D>,
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct SceneV106 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    entities: Vec<EntityV106>,
}

impl From<EntityV106> for EntityRecord {
    fn from(row: EntityV106) -> Self {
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
            distance_joint_2d: row.distance_joint_2d,
            spring_joint_2d: row.spring_joint_2d,
            prismatic_joint_2d: row.prismatic_joint_2d,
            distance_joint_3d: row.distance_joint_3d,
            spring_joint_3d: row.spring_joint_3d,
            prismatic_joint_3d: row.prismatic_joint_3d,
            configurable_joint_3d: None,
            reflection_probe: None,
            water_surface_3d: None,
            foliage_sway_3d: None,
            instanced_foliage_3d: None,
        advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None,
        }
    }
}

pub(in crate::format) fn decode_bin_v106(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    if let Ok(root) = rkyv::access::<ArchivedSceneV106, rkyv::rancor::Error>(payload)
        && u32::from(root.schema_version) == 106
        && entity_array_reaches_root(root.entities.as_slice(), root)
    {
        let row: SceneV106 = rkyv::deserialize::<_, rkyv::rancor::Error>(root)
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
    Err(SceneFormatError::Binary("unrecognized MSCEN106 entity layout".into()))
}

crate::format::binary::preview::preview_reader!(preview_v106, ArchivedSceneV106, 106, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?,
    visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.render_target_layers_3d.is_some()
        || row.decal_projector.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::controller::{AnimatorController, AnimatorLayer3D, SubStateMachine3D};
    use me_physics::{
        JointLinearLimits2D, JointLinearLimits3D, JointLinearMotor2D, JointLinearMotor3D,
        JointSpringModel, SerializedBodyBinding,
    };
    use me_scene::{RigJointRef3D, RigLayer3D, RigRootMotion3D, RigTwoBoneIk3D};

    fn empty_sub_state_machine_3d() -> SubStateMachine3D {
        SubStateMachine3D {
            next_id: 1,
            root_entry: None,
            groups: Vec::new(),
            leaves: Vec::new(),
            edges: Vec::new(),
        }
    }

    #[test]
    fn mscene106_upgrades_preserving_joints_animator_and_rig_and_defaults_v107_fields() {
        let distance_2d = SerializedDistanceJoint2D {
            enabled: false, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.5, -0.25], local_anchor_b: [-0.5, 0.75],
            auto_configure_distance: false, distance: 3.5, max_distance_only: true,
        };
        let spring_2d = SerializedSpringJoint2D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: false,
            auto_configure_connected_anchor: false, local_anchor_a: [0.2, 0.3], local_anchor_b: [-0.4, 0.1],
            auto_configure_distance: false, rest_length: 2.25, stiffness: 180.0, damping: 14.0,
            spring_model: JointSpringModel::AccelerationBased,
        };
        let prismatic_2d = SerializedPrismaticJoint2D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.0, 0.5], local_anchor_b: [0.0, -0.5],
            local_axis: [0.6, 0.8], reference_angle_deg: 15.0,
            use_limits: true, limits: JointLinearLimits2D { min_distance: -2.0, max_distance: 4.0 },
            use_motor: true, motor: JointLinearMotor2D { target_speed: 3.0, max_force: 250.0 },
        };
        let distance_3d = SerializedDistanceJoint3D {
            enabled: false, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.5, -0.25, 1.0], local_anchor_b: [-0.5, 0.75, -1.0],
            auto_configure_distance: false, distance: 4.5, max_distance_only: true,
        };
        let spring_3d = SerializedSpringJoint3D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: false,
            auto_configure_connected_anchor: false, local_anchor_a: [0.2, 0.3, -0.1], local_anchor_b: [-0.4, 0.1, 0.6],
            auto_configure_distance: false, rest_length: 3.25, stiffness: 220.0, damping: 18.0,
            spring_model: JointSpringModel::AccelerationBased,
        };
        let prismatic_3d = SerializedPrismaticJoint3D {
            enabled: true, connected_body: SerializedBodyBinding::Entity(2), collide_connected: true,
            auto_configure_connected_anchor: false, local_anchor_a: [0.0, 0.5, 0.25], local_anchor_b: [0.0, -0.5, -0.25],
            local_axis_a: [0.0, 0.6, 0.8], local_axis_b: [0.0, 0.8, 0.6], reference_angle_deg: -20.0,
            use_limits: true, limits: JointLinearLimits3D { min_distance: -3.0, max_distance: 5.0 },
            use_motor: true, motor: JointLinearMotor3D { target_speed: -2.5, max_force: 400.0 },
        };

        let mut graph = SerializedAnimatorController::from(&AnimatorController::idle());
        graph.layers_3d.push(AnimatorLayer3D {
            name: "Upper".into(),
            weight: 0.75,
            default_state: "Wave".into(),
            states: vec![me_anim::AnimatorStateNode::empty("Wave".into(), [0.0; 2])],
            ..Default::default()
        });
        let legacy_layer = RigLayer3D { clip_key: "animation#0".into(), weight: 0.6, ..Default::default() };
        let root_motion = RigRootMotion3D {
            enabled: true, joint: RigJointRef3D { path: vec!["Root".into()] }, apply_to_transform: true,
        };
        let two_bone_ik = RigTwoBoneIk3D {
            enabled: true,
            root: RigJointRef3D { path: vec!["Hip".into()] },
            mid: RigJointRef3D { path: vec!["Knee".into()] },
            tip: RigJointRef3D { path: vec!["Ankle".into()] },
            target: [0.0, 0.5, 0.2], pole: [0.0, 0.5, 1.0], weight: 0.8,
        };

        let old = SceneV106 {
            schema_version: 106, name: "Legacy v106".into(),
            entities: vec![
                EntityV106 {
                    stable_id: 1, name: "Host".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                    animator_controller: Some(graph.clone().try_into().unwrap()),
                    rig_3d: Some(SerializedRig3DV106 {
                        layers: vec![legacy_layer.clone()],
                        root_motion: Some(root_motion.clone()),
                        two_bone_ik: Some(two_bone_ik.clone()),
                    }),
                    distance_joint_2d: Some(distance_2d.clone()), spring_joint_2d: Some(spring_2d.clone()), prismatic_joint_2d: Some(prismatic_2d.clone()),
                    distance_joint_3d: Some(distance_3d.clone()), spring_joint_3d: Some(spring_3d.clone()), prismatic_joint_3d: Some(prismatic_3d.clone()),
                    ..Default::default()
                },
                EntityV106 {
                    stable_id: 2, name: "Target".into(), active: true, parent_id: Some(1),
                    rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V106.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (106, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        let host = &scene.entities[0];
        assert_eq!(host.distance_joint_2d, Some(distance_2d));
        assert_eq!(host.spring_joint_2d, Some(spring_2d));
        assert_eq!(host.prismatic_joint_2d, Some(prismatic_2d));
        assert_eq!(host.distance_joint_3d, Some(distance_3d));
        assert_eq!(host.spring_joint_3d, Some(spring_3d));
        assert_eq!(host.prismatic_joint_3d, Some(prismatic_3d));
        assert!(host.configurable_joint_3d.is_none());

        let upgraded_graph = host.animator_controller.as_ref().unwrap();
        assert_eq!(upgraded_graph, &graph);
        assert!(upgraded_graph.sub_state_machine_3d.is_none());
        assert!(upgraded_graph.layers_3d[0].sub_state_machine_3d.is_none());

        let upgraded_rig = host.rig_3d.as_ref().unwrap();
        assert_eq!(upgraded_rig.layers, [legacy_layer]);
        assert_eq!(upgraded_rig.root_motion.as_ref(), Some(&root_motion));
        assert_eq!(upgraded_rig.two_bone_ik.as_ref(), Some(&two_bone_ik));
        assert!(upgraded_rig.constraints.is_empty());
        assert!(upgraded_rig.foot_ik.is_none());

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
    }

    #[test]
    fn v106_ron_upgrades_cleanly_to_current_schema() {
        let text = r#"(
            schema_version: 106,
            name: "Legacy v106 RON",
            entities: [(
                stable_id: 1, name: "RiggedHost", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                rig_3d: Some((layers: [(clip_key: "animation#0", weight: 0.5)])),
            )],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(text, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (106, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());
        let host = &scene.entities[0];
        assert!(host.configurable_joint_3d.is_none());
        let rig = host.rig_3d.as_ref().unwrap();
        assert_eq!(rig.layers[0].clip_key, "animation#0");
        assert!(rig.constraints.is_empty());
        assert!(rig.foot_ik.is_none());
    }

    #[test]
    fn v106_animator_rejects_sub_state_machine_3d() {
        let mut top = SerializedAnimatorController::from(&AnimatorController::idle());
        top.sub_state_machine_3d = Some(empty_sub_state_machine_3d());
        assert!(SerializedAnimatorControllerV106::try_from(top).is_err());

        let mut layered = SerializedAnimatorController::from(&AnimatorController::idle());
        layered.layers_3d.push(AnimatorLayer3D {
            name: "Layer".into(),
            sub_state_machine_3d: Some(empty_sub_state_machine_3d()),
            ..Default::default()
        });
        assert!(SerializedAnimatorControllerV106::try_from(layered).is_err());
    }
}
