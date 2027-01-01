//! Frozen v105 scene layout matching `MSCEN105` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v105 `EntityRecord` layout (`lod_group`, `navmesh_surface_3d`, and
// `nav_agent_3d` already use their current layouts in v105).
define_v105_plus_scene! {
    version: 105,
    magic_label: "MSCEN105",
    entity: EntityV105,
    scene: SceneV105,
    archived_scene: ArchivedSceneV105,
    decode_fn: decode_bin_v105,
    preview_fn: preview_v105,
    ui_text: super::v107_types::UiTextV107,
    ui_shadow: super::v107_types::UiShadowV107,
    collider_2d_with: super::v108_types::WithMaterialV108,
    collider_2d: super::v108_types::Collider2DV108,
    light_2d: super::v107_types::Light2DV107,
    particle_system_2d: super::v108_types::ParticleSystem2DV108,
    sprite_shape_2d: super::v108_types::SpriteShape2DV108,
    animator_controller: super::animator::SerializedAnimatorControllerV106,
    collider_geometry_3d: super::v111::ColliderGeometry3DV111,
    rig_3d: super::rig::SerializedRig3DV106,
    decal_projector: super::v107_types::DecalProjectorV107,
    extras: [],
    defaults: [
        distance_joint_2d, spring_joint_2d, prismatic_joint_2d,
        distance_joint_3d, spring_joint_3d, prismatic_joint_3d,
        configurable_joint_3d, reflection_probe,
        water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d, morph_targets_3d, humanoid_avatar_3d, timeline_director,
        terrain_3d, baked_lightmap_3d,
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
        network_object_3d, network_transform_3d,
    ],
    preview_extra: [],
}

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
