//! Frozen v108 scene layout matching `MSCEN108` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v108 `EntityRecord` layout matching `MSCEN108` before Wave 8
// (`water_surface_3d`, `foliage_sway_3d`, `instanced_foliage_3d`,
// `ColliderShape2D::MultiPolygon`, `ParticleSystem2D.simulation_backend`,
// and open/capped/collider-synced `SpriteShape2D`).
define_v105_plus_scene! {
    version: 108,
    magic_label: "MSCEN108",
    entity: EntityV108,
    scene: SceneV108,
    archived_scene: ArchivedSceneV108,
    decode_fn: decode_bin_v108,
    preview_fn: preview_v108,
    ui_text: SerializedUiText,
    ui_shadow: UiShadow,
    collider_2d_with: super::v108_types::WithMaterialV108,
    collider_2d: super::v108_types::Collider2DV108,
    light_2d: SerializedLight2D,
    particle_system_2d: super::v108_types::ParticleSystem2DV108,
    sprite_shape_2d: super::v108_types::SpriteShape2DV108,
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
    ],
    defaults: [
        water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d, morph_targets_3d, humanoid_avatar_3d, timeline_director,
        terrain_3d, baked_lightmap_3d,
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
        network_object_3d, network_transform_3d,
    ],
    preview_extra: [reflection_probe],
}

#[cfg(test)]
mod tests {
    use super::super::v108_types::{
        Collider2DV108, ColliderShape2DV108, ParticleSystem2DV108, SpriteShape2DV108,
    };
    use super::*;
    use me_base::spline_shape_2d::SplineEndCapMode2D;
    use me_physics::ColliderShape2D;
    use me_render::{ReflectionProbe3D, SpriteShapeColliderSync};
    use me_vfx::ParticleSimulationBackend2D;

    #[test]
    fn mscene108_upgrades_preserving_wave7_fields_and_defaults_wave8_fields() {
        let probe = ReflectionProbe3D::default();
        let collider = Collider2DV108 {
            shape: ColliderShape2DV108::Edge { vertices: vec![[0.0, 0.0], [2.0, 1.0]] },
            material: Some(me_base::AssetGuid([7; 16])),
            friction: 0.72,
            ..Default::default()
        };
        let particle = ParticleSystem2DV108 {
            rate_per_second: 42.0,
            ..Default::default()
        };
        let shape = SpriteShape2DV108 {
            edge_width: 0.65,
            ..Default::default()
        };
        let old = SceneV108 {
            schema_version: 108,
            name: "Legacy v108".into(),
            entities: vec![
                EntityV108 {
                    stable_id: 1,
                    name: "ProbeAndPhysics".into(),
                    active: true,
                    reflection_probe: Some(probe),
                    collider_2d: Some(collider),
                    collider_2d_material_path: "assets/ice.pmat2d.ron".into(),
                    ..Default::default()
                },
                EntityV108 {
                    stable_id: 2,
                    name: "VfxAndShape".into(),
                    active: true,
                    particle_system_2d: Some(particle),
                    sprite_shape_2d: Some(shape),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V108.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (108, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        let e0 = &scene.entities[0];
        assert_eq!(e0.reflection_probe, Some(probe));
        assert!(e0.water_surface_3d.is_none());
        assert!(e0.foliage_sway_3d.is_none());
        assert!(e0.instanced_foliage_3d.is_none());
        let c = e0.collider_2d.as_ref().unwrap();
        assert_eq!(c.shape, ColliderShape2D::Edge { vertices: vec![[0.0, 0.0], [2.0, 1.0]] });
        assert_eq!(c.material, Some(me_base::AssetGuid([7; 16])));
        assert_eq!(c.friction, 0.72);
        assert_eq!(e0.collider_2d_material_path, "assets/ice.pmat2d.ron");

        let e1 = &scene.entities[1];
        let p = e1.particle_system_2d.as_ref().unwrap();
        assert_eq!(p.rate_per_second, 42.0);
        assert_eq!(p.simulation_backend, ParticleSimulationBackend2D::Cpu);
        let s = e1.sprite_shape_2d.as_ref().unwrap();
        assert_eq!(s.edge_width, 0.65);
        assert!(s.is_closed);
        assert_eq!(s.end_cap_mode, SplineEndCapMode2D::None);
        assert_eq!(s.end_cap_length, 0.0);
        assert_eq!(s.collider_sync, SpriteShapeColliderSync::None);
        assert!((s.collider_simplify_tolerance - 0.05).abs() <= f32::EPSILON);

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
    }

    #[test]
    fn v108_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 108,
            name: "Legacy v108 RON",
            entities: [
                (
                    stable_id: 1, name: "Node", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    reflection_probe: Some(()),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (108, SCENE_SCHEMA_VERSION));
        assert!(scene.entities[0].reflection_probe.is_some());
        assert!(scene.entities[0].water_surface_3d.is_none());
        assert!(scene.entities[0].foliage_sway_3d.is_none());
        assert!(scene.entities[0].instanced_foliage_3d.is_none());
    }
}
