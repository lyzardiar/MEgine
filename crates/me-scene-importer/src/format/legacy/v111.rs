//! Frozen v111 scene layout matching `MSCEN111` bit-for-bit.

use super::v105_macro::define_v105_plus_scene;
use crate::format::*;

/// Frozen pre-Wave-11 `ColliderGeometry3D` (3 variants, before `HeightField`).
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub(super) enum ColliderGeometry3DV111 {
    TriMesh {
        vertices: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
    },
    ConvexHull {
        points: Vec<[f32; 3]>,
    },
    Compound {
        parts: Vec<me_physics::CompoundColliderPart3D>,
    },
}

const _: () = assert!(std::mem::size_of::<ArchivedColliderGeometry3DV111>() == 20);

impl From<ColliderGeometry3DV111> for me_physics::ColliderGeometry3D {
    fn from(geom: ColliderGeometry3DV111) -> Self {
        match geom {
            ColliderGeometry3DV111::TriMesh { vertices, indices } => {
                Self::TriMesh { vertices, indices }
            }
            ColliderGeometry3DV111::ConvexHull { points } => Self::ConvexHull { points },
            ColliderGeometry3DV111::Compound { parts } => Self::Compound { parts },
        }
    }
}

// Exact v111 `EntityRecord` layout matching `MSCEN111` before Wave 11
// (`terrain_3d`, `baked_lightmap_3d`).
define_v105_plus_scene! {
    version: 111,
    magic_label: "MSCEN111",
    entity: EntityV111,
    scene: SceneV111,
    archived_scene: ArchivedSceneV111,
    decode_fn: decode_bin_v111,
    preview_fn: preview_v111,
    ui_text: SerializedUiText,
    ui_shadow: UiShadow,
    collider_2d_with: physics_material::WithMaterial,
    collider_2d: Collider2D,
    light_2d: SerializedLight2D,
    particle_system_2d: SerializedParticleSystem2D,
    sprite_shape_2d: SerializedSpriteShape2D,
    animator_controller: SerializedAnimatorController,
    collider_geometry_3d: ColliderGeometry3DV111,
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
    ],
    defaults: [
        terrain_3d, baked_lightmap_3d,
        behavior_tree_3d, ai_perception_3d, ai_stimulus_3d,
        vehicle_3d, cloth_3d, soft_body_3d,
        network_object_3d, network_transform_3d,
    ],
    preview_extra: [
        reflection_probe, water_surface_3d, foliage_sway_3d, instanced_foliage_3d,
        advanced_pbr_3d, morph_targets_3d, humanoid_avatar_3d, timeline_director,
    ],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mscene111_upgrades_preserving_wave10_and_defaults_wave11_fields() {
        let morph = me_anim::MorphTargets3D {
            names: vec!["Smile".into()],
            weights: vec![0.5],
            default_weights: vec![0.0],
        };
        let trimesh_v111 = ColliderGeometry3DV111::TriMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![[0, 1, 2]],
        };
        let expected_trimesh = me_physics::ColliderGeometry3D::from(trimesh_v111.clone());
        let old = SceneV111 {
            schema_version: 111,
            name: "Legacy v111".into(),
            entities: vec![
                EntityV111 {
                    stable_id: 1,
                    name: "MorphMesh".into(),
                    active: true,
                    morph_targets_3d: Some(morph.clone()),
                    collider_geometry_3d: Some(trimesh_v111),
                    ..Default::default()
                },
                EntityV111 {
                    stable_id: 2,
                    name: "Plain".into(),
                    active: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V111.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (111, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());

        assert_eq!(scene.entities[0].morph_targets_3d, Some(morph));
        assert_eq!(scene.entities[0].collider_geometry_3d, Some(expected_trimesh));
        assert!(scene.entities[0].terrain_3d.is_none());
        assert!(scene.entities[0].baked_lightmap_3d.is_none());
        assert!(scene.entities[1].terrain_3d.is_none());
        assert!(scene.entities[1].baked_lightmap_3d.is_none());

        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
        assert!(!preview[1].unsupported_mesh_components);
    }

    #[test]
    fn v111_ron_upgrades_cleanly_to_current_schema() {
        let ron = r#"(
            schema_version: 111,
            name: "Legacy v111 RON",
            entities: [
                (
                    stable_id: 1, name: "Node", tag: "", active: true, parent_id: None,
                    translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                    morph_targets_3d: Some((names: ["Blink"], weights: [0.25], default_weights: [0.0])),
                ),
            ],
        )"#;
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_ron_with_diagnostics(ron, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (111, SCENE_SCHEMA_VERSION));
        assert_eq!(scene.entities[0].morph_targets_3d.as_ref().unwrap().names, vec!["Blink"]);
        assert!(scene.entities[0].terrain_3d.is_none());
        assert!(scene.entities[0].baked_lightmap_3d.is_none());
    }
}
