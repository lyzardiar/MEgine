//! Frozen v107 scene layout matching `MSCEN107` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

// Exact v107 `EntityRecord` layout matching `MSCEN107` before
// `reflection_probe`, multi-channel `DecalProjector`, Spot/Freeform `Light2D`,
// SDF `UiText`, and soft `UiShadow`.
define_v105_plus_scene! {
    version: 107,
    magic_label: "MSCEN107",
    entity: EntityV107,
    scene: SceneV107,
    archived_scene: ArchivedSceneV107,
    decode_fn: decode_bin_v107,
    preview_fn: preview_v107,
    ui_text: super::v107_types::UiTextV107,
    ui_shadow: super::v107_types::UiShadowV107,
    collider_2d_with: super::v108_types::WithMaterialV108,
    collider_2d: super::v108_types::Collider2DV108,
    light_2d: super::v107_types::Light2DV107,
    particle_system_2d: super::v108_types::ParticleSystem2DV108,
    sprite_shape_2d: super::v108_types::SpriteShape2DV108,
    animator_controller: SerializedAnimatorController,
    collider_geometry_3d: super::v111::ColliderGeometry3DV111,
    rig_3d: me_scene::SerializedRig3D,
    decal_projector: super::v107_types::DecalProjectorV107,
    extras: [
        distance_joint_2d: Option<SerializedDistanceJoint2D>,
        spring_joint_2d: Option<SerializedSpringJoint2D>,
        prismatic_joint_2d: Option<SerializedPrismaticJoint2D>,
        distance_joint_3d: Option<SerializedDistanceJoint3D>,
        spring_joint_3d: Option<SerializedSpringJoint3D>,
        prismatic_joint_3d: Option<SerializedPrismaticJoint3D>,
        configurable_joint_3d: Option<me_scene::SerializedConfigurableJoint3D>,
    ],
    defaults: [
        reflection_probe,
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
    use super::super::v107_types::{
        DecalProjectorV107, Light2DKindV107, Light2DV107, UiShadowV107, UiTextV107,
    };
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
