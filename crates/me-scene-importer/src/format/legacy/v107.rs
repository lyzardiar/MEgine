//! Frozen v107 scene layout matching `MSCEN107` bit-for-bit.

use super::v107_types::{DecalProjectorV107, Light2DV107, UiShadowV107, UiTextV107};
use super::v108_types::{Collider2DV108, ParticleSystem2DV108, SpriteShape2DV108, WithMaterialV108};
use super::v57::entity_array_reaches_root;
use crate::format::*;

/// Exact v107 `EntityRecord` layout matching `MSCEN107` before
/// `reflection_probe`, multi-channel `DecalProjector`, Spot/Freeform `Light2D`,
/// SDF `UiText`, and soft `UiShadow`.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV107 {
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
    animator_controller: Option<SerializedAnimatorController>,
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
    rig_3d: Option<me_scene::SerializedRig3D>,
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
    configurable_joint_3d: Option<me_scene::SerializedConfigurableJoint3D>,
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct SceneV107 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    entities: Vec<EntityV107>,
}

impl From<EntityV107> for EntityRecord {
    fn from(row: EntityV107) -> Self {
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
            animator_controller: row.animator_controller,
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
            rig_3d: row.rig_3d,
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
            configurable_joint_3d: row.configurable_joint_3d,
            reflection_probe: None,
            water_surface_3d: None,
            foliage_sway_3d: None,
            instanced_foliage_3d: None,
        advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None,
        }
    }
}

pub(in crate::format) fn decode_bin_v107(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    if let Ok(root) = rkyv::access::<ArchivedSceneV107, rkyv::rancor::Error>(payload)
        && u32::from(root.schema_version) == 107
        && entity_array_reaches_root(root.entities.as_slice(), root)
    {
        let row: SceneV107 = rkyv::deserialize::<_, rkyv::rancor::Error>(root)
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
    Err(SceneFormatError::Binary("unrecognized MSCEN107 entity layout".into()))
}

crate::format::binary::preview::preview_reader!(preview_v107, ArchivedSceneV107, 107, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?,
    visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.render_target_layers_3d.is_some()
        || row.decal_projector.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

#[cfg(test)]
mod tests {
    use super::super::v107_types::Light2DKindV107;
    use super::*;
    use me_render::{DECAL_CHANNEL_ALBEDO, DecalBlendMode, Light2DKind};
    use me_scene::UiTextRenderMode;

    #[test]
    fn mscene107_upgrades_preserving_decals_lights_text_shadow_and_defaults_v108_fields() {
        let decal = DecalProjectorV107 {
            enabled: true,
            size: [3.0, 2.0, 1.5],
            albedo_tex: 9,
            albedo_path: "assets/decals/scorch.png".into(),
            base_color: [0.9, 0.7, 0.5, 1.0],
            opacity: 0.65,
            fade_angle: 0.3,
            sort_order: 2,
        };
        let light = Light2DV107 {
            kind: Light2DKindV107::Point,
            intensity: 2.25,
            outer_radius: 9.0,
            height: 3.0,
            ..Default::default()
        };
        let text = UiTextV107 {
            text: "Legacy label".into(),
            font_size: 28.0,
            ..Default::default()
        };
        let shadow = UiShadowV107 {
            enabled: true,
            color: [0.1, 0.2, 0.3, 0.8],
            offset: [4.0, -2.0],
        };
        let old = SceneV107 {
            schema_version: 107,
            name: "Legacy v107".into(),
            entities: vec![
                EntityV107 {
                    stable_id: 1,
                    name: "DecalAndLight".into(),
                    active: true,
                    decal_projector: Some(decal),
                    light_2d: Some(light),
                    ..Default::default()
                },
                EntityV107 {
                    stable_id: 2,
                    name: "Text".into(),
                    active: true,
                    ui_text: Some(text),
                    ui_shadow: Some(shadow),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V107.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (107, SCENE_SCHEMA_VERSION));

        let d = scene.entities[0].decal_projector.as_ref().unwrap();
        assert_eq!(d.albedo_path, "assets/decals/scorch.png");
        assert_eq!((d.albedo_tex, d.normal_tex, d.orm_tex), (0, 0, 0));
        assert_eq!(d.normal_path, "");
        assert_eq!(d.orm_path, "");
        assert_eq!(d.normal_strength, 1.0);
        assert_eq!(d.roughness, 0.85);
        assert_eq!(d.metallic, 0.0);
        assert_eq!(d.channel_mask, DECAL_CHANNEL_ALBEDO);
        assert_eq!(d.blend_mode, DecalBlendMode::Alpha);
        assert!(scene.entities[0].reflection_probe.is_none());

        let l = scene.entities[0].light_2d.as_ref().unwrap();
        assert_eq!((l.kind, l.intensity, l.outer_radius, l.height), (Light2DKind::Point, 2.25, 9.0, 3.0));
        assert_eq!((l.inner_angle_deg, l.outer_angle_deg, l.falloff_distance, l.shadow_softness), (30.0, 60.0, 1.0, 0.0));
        assert!(l.shape_vertices.is_empty());
        assert_eq!(l.global_normal_dir, [0.0, 0.0, 1.0]);

        let t = scene.entities[1].ui_text.as_ref().unwrap();
        assert_eq!(t.text, "Legacy label");
        assert_eq!((t.render_mode, t.sdf_dilation, t.sdf_softness), (UiTextRenderMode::Bitmap, 0.0, 0.0));
        let s = scene.entities[1].ui_shadow.unwrap();
        assert_eq!((s.enabled, s.color, s.offset, s.softness), (true, [0.1, 0.2, 0.3, 0.8], [4.0, -2.0], 0.0));
    }

    #[test]
    fn v107_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 107,
            name: "Legacy v107 RON",
            entities: [
                (
                    stable_id: 1, name: "Node", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    decal_projector: Some((albedo_path: "assets/decals/a.png", opacity: 0.5)),
                    ui_shadow: Some((enabled: true, color: (0.0, 0.0, 0.0, 0.5), offset: (2.0, 2.0))),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (107, SCENE_SCHEMA_VERSION));
        assert!(scene.entities[0].reflection_probe.is_none());
        assert_eq!(scene.entities[0].decal_projector.as_ref().unwrap().blend_mode, DecalBlendMode::Alpha);
        assert_eq!(scene.entities[0].ui_shadow.unwrap().softness, 0.0);
    }
}
