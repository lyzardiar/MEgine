//! Frozen v106 scene layout matching `MSCEN106` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v106 `EntityRecord` layout matching `MSCEN106` before
// `configurable_joint_3d`, `sub_state_machine_3d`, and rig constraints/foot IK.
define_v105_plus_scene! {
    version: 106,
    magic_label: "MSCEN106",
    entity: EntityV106,
    scene: SceneV106,
    archived_scene: ArchivedSceneV106,
    decode_fn: decode_bin_v106,
    preview_fn: preview_v106,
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
    extras: [
        distance_joint_2d: Option<SerializedDistanceJoint2D>,
        spring_joint_2d: Option<SerializedSpringJoint2D>,
        prismatic_joint_2d: Option<SerializedPrismaticJoint2D>,
        distance_joint_3d: Option<SerializedDistanceJoint3D>,
        spring_joint_3d: Option<SerializedSpringJoint3D>,
        prismatic_joint_3d: Option<SerializedPrismaticJoint3D>,
    ],
    defaults: [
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
    use super::super::animator::SerializedAnimatorControllerV106;
    use super::super::rig::SerializedRig3DV106;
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
