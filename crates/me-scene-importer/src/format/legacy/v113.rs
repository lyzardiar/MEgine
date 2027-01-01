//! Frozen v113 scene layout matching `MSCEN113` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v113 `EntityRecord` layout matching `MSCEN113` before Wave 13
// (`network_object_3d`, `network_transform_3d`).
define_v105_plus_scene! {
    version: 113,
    magic_label: "MSCEN113",
    entity: EntityV113,
    scene: SceneV113,
    archived_scene: ArchivedSceneV113,
    decode_fn: decode_bin_v113,
    preview_fn: preview_v113,
    ui_text: SerializedUiText,
    ui_shadow: UiShadow,
    collider_2d_with: physics_material::WithMaterial,
    collider_2d: Collider2D,
    light_2d: SerializedLight2D,
    particle_system_2d: SerializedParticleSystem2D,
    sprite_shape_2d: SerializedSpriteShape2D,
    animator_controller: SerializedAnimatorController,
    collider_geometry_3d: me_physics::ColliderGeometry3D,
    rig_3d: me_scene::SerializedRig3D,
    decal_projector: me_render::DecalProjector,
    extras: [
        distance_joint_2d: Option<SerializedDistanceJoint2D>,
        spring_joint_2d: Option<SerializedSpringJoint2D>,
        prismatic_joint_2d: Option<SerializedPrismaticJoint2D>,
        distance_joint_3d: Option<SerializedDistanceJoint3D>,
        spring_joint_3d: Option<SerializedSpringJoint3D>,
        prismatic_joint_3d: Option<SerializedPrismaticJoint3D>,
        configurable_joint_3d: Option<me_scene::SerializedConfigurableJoint3D>,
        reflection_probe: Option<me_render::ReflectionProbe3D>,
        water_surface_3d: Option<me_render::WaterSurface3D>,
        foliage_sway_3d: Option<me_render::FoliageSway3D>,
        instanced_foliage_3d: Option<me_render::InstancedFoliage3D>,
        advanced_pbr_3d: Option<me_render::AdvancedPbr3D>,
        morph_targets_3d: Option<me_anim::MorphTargets3D>,
        humanoid_avatar_3d: Option<me_scene::HumanoidAvatar3D>,
        timeline_director: Option<me_scene::SerializedTimelineDirector>,
        terrain_3d: Option<me_render::Terrain3D>,
        baked_lightmap_3d: Option<me_render::BakedLightmap3D>,
        behavior_tree_3d: Option<me_scene::BehaviorTreeAgent3D>,
        ai_perception_3d: Option<me_scene::AiPerception3D>,
        ai_stimulus_3d: Option<me_scene::AiStimulusSource3D>,
        vehicle_3d: Option<me_physics::Vehicle3D>,
        cloth_3d: Option<me_physics::Cloth3D>,
        soft_body_3d: Option<me_physics::SoftBody3D>,
    ],
    defaults: [network_object_3d, network_transform_3d],
    preview_extra: [
        reflection_probe, water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d, morph_targets_3d, humanoid_avatar_3d, timeline_director,
        terrain_3d, baked_lightmap_3d,
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
    ],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mscene113_upgrades_preserving_wave12_and_defaults_wave13_fields() {
        let bt = me_scene::BehaviorTreeAgent3D {
            enabled: true,
            tick_interval_secs: 0.25,
            asset_path: "assets/ai/patrol.mbt.ron".into(),
            ..Default::default()
        };
        let vehicle = me_physics::Vehicle3D::default();
        let cloth = me_physics::Cloth3D::default();
        let soft = me_physics::SoftBody3D::default();
        let old = SceneV113 {
            schema_version: 113,
            name: "Legacy v113".into(),
            entities: vec![
                EntityV113 {
                    stable_id: 1,
                    name: "Wave12Node".into(),
                    active: true,
                    behavior_tree_3d: Some(bt.clone()),
                    vehicle_3d: Some(vehicle.clone()),
                    cloth_3d: Some(cloth.clone()),
                    soft_body_3d: Some(soft.clone()),
                    ..Default::default()
                },
                EntityV113 {
                    stable_id: 2,
                    name: "Plain".into(),
                    active: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V113.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (113, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        assert_eq!(scene.entities[0].behavior_tree_3d.as_ref(), Some(&bt));
        assert_eq!(scene.entities[0].vehicle_3d.as_ref(), Some(&vehicle));
        assert_eq!(scene.entities[0].cloth_3d.as_ref(), Some(&cloth));
        assert_eq!(scene.entities[0].soft_body_3d.as_ref(), Some(&soft));
        assert!(scene.entities[0].network_object_3d.is_none());
        assert!(scene.entities[0].network_transform_3d.is_none());

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
        assert!(!preview[1].unsupported_mesh_components);
    }

    #[test]
    fn v113_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 113,
            name: "Legacy v113 RON",
            entities: [
                (
                    stable_id: 1, name: "Agent", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    ai_stimulus_3d: Some((enabled: true, team_id: 2, visible: true, visibility_multiplier: 1.0, noise_radius: 5.0, noise_loudness: 0.5, target_offset: (0.0, 1.0, 0.0))),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (113, SCENE_SCHEMA_VERSION));
        assert!(scene.entities[0].ai_stimulus_3d.is_some());
        assert!(scene.entities[0].network_object_3d.is_none());
        assert!(scene.entities[0].network_transform_3d.is_none());
    }
}
