//! Frozen v112 scene layout matching `MSCEN112` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v112 `EntityRecord` layout matching `MSCEN112` before Wave 12
// (`behavior_tree_3d`, `ai_perception_3d`, `ai_stimulus_3d`, `vehicle_3d`, `cloth_3d`, `soft_body_3d`).
define_v105_plus_scene! {
    version: 112,
    magic_label: "MSCEN112",
    entity: EntityV112,
    scene: SceneV112,
    archived_scene: ArchivedSceneV112,
    decode_fn: decode_bin_v112,
    preview_fn: preview_v112,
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
    ],
    defaults: [
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
        network_object_3d, network_transform_3d,
    ],
    preview_extra: [
        reflection_probe, water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d, morph_targets_3d, humanoid_avatar_3d, timeline_director,
        terrain_3d, baked_lightmap_3d,
    ],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mscene112_upgrades_preserving_wave11_and_defaults_wave12_fields() {
        let mut terrain = me_render::Terrain3D::default();
        terrain.resolution = 9;
        terrain.generate_rolling_hills(4.0, 7);
        let lightmap = me_render::BakedLightmap3D {
            enabled: true,
            slice: 1,
            uv_scale: [0.5, 0.5],
            uv_offset: [0.1, 0.2],
            intensity: 1.5,
            mode: 1,
        };
        let old = SceneV112 {
            schema_version: 112,
            name: "Legacy v112".into(),
            entities: vec![
                EntityV112 {
                    stable_id: 1,
                    name: "TerrainNode".into(),
                    active: true,
                    terrain_3d: Some(terrain.clone()),
                    baked_lightmap_3d: Some(lightmap),
                    ..Default::default()
                },
                EntityV112 {
                    stable_id: 2,
                    name: "Plain".into(),
                    active: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V112.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (112, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        assert_eq!(scene.entities[0].terrain_3d.as_ref(), Some(&terrain));
        assert_eq!(scene.entities[0].baked_lightmap_3d, Some(lightmap));
        assert!(scene.entities[0].behavior_tree_3d.is_none());
        assert!(scene.entities[0].ai_perception_3d.is_none());
        assert!(scene.entities[0].ai_stimulus_3d.is_none());
        assert!(scene.entities[0].vehicle_3d.is_none());
        assert!(scene.entities[0].cloth_3d.is_none());
        assert!(scene.entities[0].soft_body_3d.is_none());

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
        assert!(!preview[1].unsupported_mesh_components);
    }

    #[test]
    fn v112_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 112,
            name: "Legacy v112 RON",
            entities: [
                (
                    stable_id: 1, name: "LitMesh", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    baked_lightmap_3d: Some((enabled: true, slice: 0, uv_scale: (1.0, 1.0), uv_offset: (0.0, 0.0), intensity: 1.0, mode: 0)),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (112, SCENE_SCHEMA_VERSION));
        assert!(scene.entities[0].baked_lightmap_3d.is_some());
        assert!(scene.entities[0].behavior_tree_3d.is_none());
        assert!(scene.entities[0].vehicle_3d.is_none());
        assert!(scene.entities[0].cloth_3d.is_none());
        assert!(scene.entities[0].soft_body_3d.is_none());
    }
}
