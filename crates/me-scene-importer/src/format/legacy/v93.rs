//! Final layout before four-slot project texture references (MSCENE93).

use super::v57::{archived_scene, entity_array_reaches_root};
use super::v73::archive_scene;
use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use crate::format::*;
use crate::mesh_textures::MeshTextureRefsV93;

macro_rules! decode_scene_layout_v93 {
    ($payload:expr, $version:literal, $archived:ty, $scene:ty $(, $field:ident)+) => {
        if let Ok(root) = rkyv::access::<$archived, rkyv::rancor::Error>($payload) {
            if u32::from(root.schema_version) == $version && entity_array_reaches_root(root.entities.as_slice(), root) {
                let row: $scene = rkyv::deserialize::<_, rkyv::rancor::Error>(root).map_err($crate::format::legacy::common::binary_error)?;
                return Ok(SceneAsset {
                    schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
                    audio_startup_snapshot: row.audio_startup_snapshot,
                    entities: row.entities.into_iter().map(|mut entity| {
                        let mesh_textures = std::mem::take(&mut entity.mesh_textures).map(Into::into);
                        $(let $field = $crate::format::legacy::v62::take_legacy_entity_field!(entity, $field);)+
                        EntityRecord { mesh_textures, $($field,)+ ..entity.into() }
                    }).collect(),
                });
            }
        }
    };
}
pub(super) use decode_scene_layout_v93;

archive_scene!(@controls @material [super::v108_types::WithMaterialV108]
    [SerializedUiInputField] [UiImage] [super::v107_types::UiTextV107]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV93, SceneV93,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>,
    animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<MeshTextureRefsV93>,
    collider_2d_material_path: String,
    tilemap_collider_2d_material_path: String,
    canvas_renderer: Option<CanvasRendererSettings>);

pub(in crate::format) fn decode_bin_v93(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout_v93!(
        payload,
        93,
        ArchivedSceneV93,
        SceneV93,
        navmesh_surface_3d,
        nav_agent_3d,
        ui_event_trigger,
        surface_effector_2d,
        ui_raw_image,
        constant_force_2d,
        relative_joint_2d,
        sprite_shape_2d,
        buoyancy_effector_2d,
        navmesh_link_3d,
        one_way_platform_2d,
        spot_light,
        timeline_player,
        animator_controller,
        collider_material_3d,
        static_mesh_3d,
        prefab_audio_tracked,
        collider_2d_material_path,
        tilemap_collider_2d_material_path,
        canvas_renderer
    );
    Err(SceneFormatError::Binary(
        "unrecognized MSCENE93 entity layout".into(),
    ))
}

crate::format::binary::preview::preview_reader!(preview_v93, ArchivedSceneV93, 93, UiImage, row =>
    crate::format::binary::preview::read_option::<MeshTextureRefsV93>(&row.mesh_textures)?.map(Into::into));

#[test]
fn mscene93_upgrades_two_slot_mesh_textures_to_four_slots() {
    use crate::{MeshTextureRef, MeshTextureRefs};

    let legacy = MeshTextureRefsV93 {
        base: Some(MeshTextureRef { guid: None, path: "assets/base.png".into() }),
        normal: Some(MeshTextureRef { guid: None, path: "assets/normal.png".into() }),
    };
    let expected: MeshTextureRefs = legacy.clone().into();
    let old = SceneV93 {
        schema_version: 93,
        name: "Two-slot textures".into(),
        entities: vec![EntityV93 {
            stable_id: 1,
            mesh: Some(SerializedMeshRenderer::from(&MeshRenderer {
                albedo_tex: 9, normal_tex: 8, orm_tex: 7, emissive_tex: 6, ..Default::default()
            })),
            mesh_textures: Some(legacy),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut bytes = b"MSCENE93".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = read_binary_scene_preview(&bytes, 1, || false).unwrap();
    assert_eq!(preview[0].mesh_textures.as_ref(), Some(&expected));
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let row = &scene.entities[0];
    assert_eq!(row.mesh_textures.as_ref(), Some(&expected));
    let mesh = row.mesh.as_ref().unwrap();
    assert_eq!((mesh.albedo_tex, mesh.normal_tex, mesh.orm_tex, mesh.emissive_tex), (0, 0, 7, 6));
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
    assert!(read_binary_scene_preview(&bytes, 1, || false).is_err());
}
