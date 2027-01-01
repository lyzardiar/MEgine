//! Final layout before per-entity CanvasRenderer settings (MSCENE90).

use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v93::decode_scene_layout_v93;
use super::v73::archive_scene;
use super::v91::{ImageV91, TextV91};
use crate::format::*;
use crate::mesh_textures::MeshTextureRefsV93;

// MSCENE90 stores a GUID next to each archived 2D collider. Applying this
// adapter to any earlier layout would change the offsets of subsequent fields.
archive_scene!(@controls @material [super::v108_types::WithMaterialV108]
    [super::input_field_v84::InputFieldV92] [ImageV91] [TextV91]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV90, SceneV90,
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
    tilemap_collider_2d_material_path: String);

crate::format::binary::preview::preview_reader!(preview_v90, ArchivedSceneV90, 90, ImageV91, row =>
    crate::format::binary::preview::read_option::<MeshTextureRefsV93>(&row.mesh_textures)?.map(Into::into));

pub(in crate::format) fn decode_bin_v90(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout_v93!(
        payload,
        90,
        ArchivedSceneV90,
        SceneV90,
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
        tilemap_collider_2d_material_path
    );
    Err(SceneFormatError::Binary(
        "unrecognized MSCENE90 entity layout".into(),
    ))
}

#[test]
fn canvas_renderer_mscene90_preserves_materials_and_omits_implicit_settings() {
    let material = Some(me_base::AssetGuid([23; 16]));
    let tile_material = Some(me_base::AssetGuid([44; 16]));
    let old = SceneV90 {
        schema_version: 90,
        name: "Before CanvasRenderer".into(),
        entities: vec![
            EntityV90 {
                stable_id: 27,
                name: "Materials".into(),
                collider_2d: Some(Collider2D {
                    material,
                    ..Default::default()
                }.into()),
                tilemap_collider_2d: Some(SerializedTilemapCollider2D {
                    material: tile_material,
                    ..Default::default()
                }),
                collider_2d_material_path: "assets/ice.pmat2d.ron".into(),
                tilemap_collider_2d_material_path: "assets/stone.pmat2d.ron".into(),
                prefab_audio_tracked: true,
                ..Default::default()
            },
            EntityV90 {
                stable_id: 28,
                name: "Image".into(),
                ui_image: Some(UiImage::default().into()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE90".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = binary::read_binary_scene_preview(&bytes, 2, || false).unwrap();
    assert_eq!(preview[1].ui_image.as_ref(), Some(&UiImage::default()));
    assert!(binary::read_binary_scene_preview(&bytes, 1, || false).is_err());
    let mut wrong = bytes.clone();
    wrong[..8].copy_from_slice(b"MSCENE89");
    assert!(binary::read_binary_scene_preview(&wrong, 2, || false).is_err());
    let loaded = decode_scene_bin(&bytes).unwrap();
    assert_eq!(loaded.schema_version, SCENE_SCHEMA_VERSION);
    let row = &loaded.entities[0];
    assert!(row.prefab_audio_tracked);
    assert_eq!(row.collider_2d.as_ref().unwrap().material, material);
    assert_eq!(row.tilemap_collider_2d.unwrap().material, tile_material);
    assert_eq!(row.collider_2d_material_path, "assets/ice.pmat2d.ron");
    assert_eq!(
        row.tilemap_collider_2d_material_path,
        "assets/stone.pmat2d.ron"
    );
    assert!(loaded.entities[1].ui_image.is_some());
    assert!(
        loaded
            .entities
            .iter()
            .all(|row| row.canvas_renderer.is_none())
    );

    let mut legacy_ron = loaded.clone();
    legacy_ron.schema_version = 90;
    let text = ron::to_string(&legacy_ron).unwrap();
    assert!(!text.contains("canvas_renderer"));
    assert_eq!(decode_scene_ron(&text).unwrap(), loaded);
    let saved = encode_scene_bin(&loaded).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap(), loaded);
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
}

#[test]
fn mscene90_original_upgrades_canvas() {
    // Written by the scene writer at 054c05d767a0faaa922ab6b54b3f7c8d2583b413.
    let scene = assert_original_mscene90(include_bytes!("fixtures/mscene90-original.bin"));
    assert_eq!(scene.entities.len(), 3);
    assert!(scene.entities.iter().any(|row| row.ui_canvas.is_some()));
    assert!(scene.entities.iter().any(|row| row.ui_image.is_some()));
    assert!(scene.entities.iter().any(|row| row.ui_text.as_ref().is_some_and(|text| text.text == "Historical Canvas label")));
}

#[test]
#[ignore = "set ME_MSCENE90_PROBE to a scene saved by the v90 writer"]
fn canvas_renderer_load_original_mscene90_probe() {
    let path = std::env::var_os("ME_MSCENE90_PROBE").expect("a v90 scene path");
    let bytes = std::fs::read(path).unwrap();
    assert_original_mscene90(&bytes);
}

#[cfg(test)]
fn assert_original_mscene90(bytes: &[u8]) -> SceneAsset {
    assert!(bytes.starts_with(b"MSCENE90"));
    let mut diagnostics = SceneLoadDiagnostics::default();
    let loaded = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, loaded.schema_version), (90, SCENE_SCHEMA_VERSION));
    assert!(diagnostics.upgraded_from_legacy());
    assert!(
        loaded
            .entities
            .iter()
            .all(|row| row.canvas_renderer.is_none())
    );
    let upgraded = encode_scene_bin(&loaded).unwrap();
    assert!(upgraded.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&upgraded).unwrap(), loaded);
    loaded
}
