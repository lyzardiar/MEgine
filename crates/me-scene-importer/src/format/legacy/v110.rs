//! Frozen v110 scene layout matching `MSCEN110` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v110 `EntityRecord` layout matching `MSCEN110` before Wave 10
// (`morph_targets_3d`, `humanoid_avatar_3d`, `timeline_director`).
define_v105_plus_scene! {
    version: 110,
    magic_label: "MSCEN110",
    entity: EntityV110,
    scene: SceneV110,
    archived_scene: ArchivedSceneV110,
    decode_fn: decode_bin_v110,
    preview_fn: preview_v110,
    ui_text: SerializedUiText,
    ui_shadow: UiShadow,
    collider_2d_with: physics_material::WithMaterial,
    collider_2d: Collider2D,
    light_2d: SerializedLight2D,
    particle_system_2d: SerializedParticleSystem2D,
    sprite_shape_2d: SerializedSpriteShape2D,
    animator_controller: SerializedAnimatorController,
    collider_geometry_3d: super::v111::ColliderGeometry3DV111,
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
    ],
    defaults: [
        morph_targets_3d, humanoid_avatar_3d, timeline_director,
        terrain_3d, baked_lightmap_3d,
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
        network_object_3d, network_transform_3d,
    ],
    preview_extra: [
        reflection_probe, water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d,
    ],
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_render::AdvancedPbr3D;

    #[test]
    fn mscene110_upgrades_preserving_advanced_pbr_and_defaults_wave10_fields() {
        let pbr = AdvancedPbr3D {
            clearcoat: 0.8,
            anisotropy: 0.35,
            ..Default::default()
        };
        let old = SceneV110 {
            schema_version: 110,
            name: "Legacy v110".into(),
            entities: vec![
                EntityV110 {
                    stable_id: 1,
                    name: "ClearcoatMesh".into(),
                    active: true,
                    advanced_pbr_3d: Some(pbr),
                    ..Default::default()
                },
                EntityV110 {
                    stable_id: 2,
                    name: "Plain".into(),
                    active: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V110.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (110, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        assert_eq!(scene.entities[0].advanced_pbr_3d, Some(pbr));
        assert!(scene.entities[0].morph_targets_3d.is_none());
        assert!(scene.entities[0].humanoid_avatar_3d.is_none());
        assert!(scene.entities[0].timeline_director.is_none());
        assert!(scene.entities[1].morph_targets_3d.is_none());

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
        assert!(!preview[1].unsupported_mesh_components);
    }

    #[test]
    fn v110_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 110,
            name: "Legacy v110 RON",
            entities: [
                (
                    stable_id: 1, name: "Node", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    advanced_pbr_3d: Some((clearcoat: 0.6)),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (110, SCENE_SCHEMA_VERSION));
        assert_eq!(scene.entities[0].advanced_pbr_3d.unwrap().clearcoat, 0.6);
        assert!(scene.entities[0].morph_targets_3d.is_none());
        assert!(scene.entities[0].humanoid_avatar_3d.is_none());
        assert!(scene.entities[0].timeline_director.is_none());
    }
}
