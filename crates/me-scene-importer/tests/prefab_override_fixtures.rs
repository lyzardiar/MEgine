//! Author: MiYu. Static checks for the acceptance fixtures specified in Prefab overrides sections 4.1 and 4.2.

use me_scene_importer::load_scene_ron;

use me_asset::{AssetMeta, ImporterKind};
use me_base::{AssetGuid, SpriteDrawMode};
use me_render::{CameraClearFlags, CameraProjection};
use me_scene::{
    CanvasEntityBinding, CanvasRenderMode, EntityRecord, NavigationMode, PrefabAsset, PrefabSourceRef,
    PrefabSourceRegistry, PrefabSourceState, SceneAsset, upgrade_prefab,
};
use me_scene::prefab_diff::{diff_prefab_instance, reconcile_scene_prefabs};
use me_scene::prefab_instance::remap_prefab_record_references;
use std::{collections::HashMap, fs, path::Path};

const ROOT: &str = "assets/prefab-instance-overrides/";
const BANNER: &str = "Prefabs/BannerUnit.prefab.ron";
const LEGACY: &str = "Prefabs/LegacyV4Unit.prefab.ron";
const DUAL_SCENE: &str = "scenes/DualInstances.mscene.ron";
const LEGACY_SCENE: &str = "scenes/LegacyV4Check.mscene.ron";
const BANNER_GUID: &str = "637faf51-0515-5897-8d7a-b7b96c6614a3";
const LEGACY_GUID: &str = "01f1ab21-931a-50fe-b74e-c9f2db70efe4";
const WHITE: [f32; 4] = [1.0; 4];
const CYAN: [f32; 4] = [0.0, 1.0, 1.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const ORIGIN: [f32; 3] = [0.0; 3];

fn project() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    fs::read_to_string(project().join(format!("{ROOT}{relative}"))).expect(relative)
}

fn prefab(relative: &str) -> PrefabAsset {
    ron::from_str(&read(relative)).expect(relative)
}

fn scene(relative: &str) -> SceneAsset {
    load_scene_ron(&project().join(format!("{ROOT}{relative}"))).expect(relative)
}

fn record(records: &[EntityRecord], id: u64) -> &EntityRecord {
    records.iter().find(|record| record.stable_id == id).unwrap_or_else(|| panic!("missing stable ID {id}"))
}

fn topology(records: &[EntityRecord], expected: &[(u64, Option<u64>, u32)]) {
    let actual: Vec<_> = records.iter().map(|record| (record.stable_id, record.parent_id, record.sibling_index)).collect();
    assert_eq!(actual, expected);
}

#[test]
fn asset_pairs_and_fixed_guids() {
    for (relative, importer, guid, version) in [
        (BANNER, ImporterKind::Prefab, BANNER_GUID, 17),
        (LEGACY, ImporterKind::Prefab, LEGACY_GUID, 4),
        (DUAL_SCENE, ImporterKind::Scene, "8f2040f9-0a14-5c60-953e-942492af8385", 23),
        (LEGACY_SCENE, ImporterKind::Scene, "e18eb4da-8451-588a-b21c-582108b8f9a2", 23),
    ] {
        let meta: AssetMeta = ron::from_str(&read(&format!("{relative}.meta"))).expect(relative);
        assert_eq!(meta.schema_version, 2, "{relative}");
        assert_eq!(meta.importer, importer, "{relative}");
        assert_eq!(meta.guid.as_bytes(), guid.parse::<AssetGuid>().unwrap().as_bytes(), "{relative}");
        assert_eq!(meta.guid.to_string(), guid, "{relative}");
        let header: SceneAsset = ron::from_str(&read(relative)).expect(relative);
        assert_eq!(header.schema_version, version, "{relative}");
        println!("{relative} {guid}");
    }
}

fn assert_instance_group(
    source: &PrefabAsset, scene: &SceneAsset, roots: &[(u64, &str, f32)], path: &str, guid: &str,
) {
    let source_ref = PrefabSourceRef { guid: Some(guid.parse().unwrap()), path: format!("{ROOT}{path}") };
    assert_eq!(scene.entities.len(), 1 + roots.len() * source.entities.len());
    for &(root, name, x) in roots {
        let source_root = source.entities[0].stable_id;
        let ids = HashMap::from_iter(source.entities.iter().map(|node| (node.stable_id, root + node.stable_id - source_root)));
        for node in &source.entities {
            let id = ids[&node.stable_id];
            let member = record(&scene.entities, id);
            let link = member.prefab_link.as_ref().expect("member source link");
            assert_eq!((&link.source, link.instance_root_id, link.source_entity_id), (&source_ref, root, node.stable_id));
            let renamed = id == root && node.name != name;
            let placed = id == root && x != 0.0;
            assert!(link.overridden_fields.contains("@components-before-95.23"));
            let overrides: Vec<_> = link.overridden_fields.iter().map(String::as_str).filter(|key| !me_scene::prefab_diff::is_override_metadata(key)).collect();
            assert_eq!(overrides, if renamed { &["name"][..] } else { &[] }, "stable ID {id}");

            let diff = diff_prefab_instance(member, Some(node), &ids).unwrap();
            let reported: Vec<_> = diff.iter().map(|item| (item.field.as_str(), item.is_root_placement)).collect();
            let expected: Vec<_> = [(renamed, ("name", false)), (placed, ("transform.translation", true))]
                .into_iter().filter_map(|(present, field)| present.then_some(field)).collect();
            assert_eq!(reported, expected, "stable ID {id}");

            let mut expected_record = node.clone();
            remap_prefab_record_references(&mut expected_record, &ids);
            expected_record.stable_id = id;
            if id == root {
                expected_record.name = name.into();
                expected_record.translation = [x, 0.0, 0.0];
            }
            expected_record.prefab_link = Some(link.clone());
            assert!(*member == expected_record, "materialized record differs at stable ID {id}");
        }
    }
}

#[test]
fn banner_topology_components_and_instance_local_references() {
    let source = prefab(BANNER);
    topology(&source.entities, &[(10, None, 0), (11, Some(10), 0), (12, Some(11), 0), (13, Some(10), 1), (14, Some(13), 0)]);
    assert!(source.entities.iter().all(|node| node.active && node.prefab_link.is_none() && node.rotation == [0.0, 0.0, 0.0, 1.0]));
    let root = record(&source.entities, 10);
    assert_eq!((root.name.as_str(), root.translation, root.scale), ("BannerUnit", ORIGIN, [1.0; 3]));
    for (id, name, size, color, order) in [
        (11, "Banner", 1.25, [0.0, 0.0, 1.0, 1.0], 0), (12, "Crest", 0.25, CYAN, 2),
    ] {
        let node = record(&source.entities, id);
        let sprite = node.sprite.as_ref().unwrap();
        assert_eq!((node.name.as_str(), node.translation, node.scale), (name, ORIGIN, [size, size, 1.0]));
        assert_eq!((sprite.color, sprite.order_in_layer, sprite.draw_mode), (color, order, SpriteDrawMode::Simple));
        assert!(sprite.enabled && sprite.sprite_guid.is_none() && sprite.sprite_path.is_empty() && sprite.size.is_none());
    }
    let hud = record(&source.entities, 13);
    let rect = hud.rect_transform.unwrap();
    let canvas = hud.ui_canvas.unwrap();
    assert_eq!((hud.name.as_str(), hud.translation, hud.scale), ("UnitHud", [0.0, -1.25, 0.0], [1.0; 3]));
    assert_eq!((rect.size_delta, rect.pivot), ([100.0, 75.0], [0.5; 2]));
    assert_eq!((canvas.render_mode, canvas.world_pixels_per_unit, canvas.first_selected),
        (CanvasRenderMode::WorldSpace, 100.0, CanvasEntityBinding::Entity(14)));
    let node = record(&source.entities, 14);
    let rect = node.rect_transform.unwrap();
    let nav = node.ui_navigation.unwrap();
    let button = node.ui_button.as_ref().unwrap();
    assert_eq!((node.name.as_str(), node.translation, node.scale), ("ActionBtn", ORIGIN, [1.0; 3]));
    assert_eq!((rect.anchor_min, rect.anchor_max, rect.size_delta, rect.anchored_position), ([0.0; 2], [1.0; 2], [0.0; 2], [0.0; 2]));
    assert_eq!(node.ui_image.as_ref().unwrap().color, [1.0, 0.0, 1.0, 1.0]);
    assert_eq!([button.normal_color, button.hovered_color, button.pressed_color, button.disabled_color, button.focused_color], [WHITE; 5]);
    assert_eq!((nav.mode, nav.select_on_up, nav.select_on_down),
        (NavigationMode::Explicit, CanvasEntityBinding::Entity(14), CanvasEntityBinding::Entity(14)));

    let scene = scene(DUAL_SCENE);
    let ids: Vec<_> = scene.entities.iter().map(|node| node.stable_id).collect();
    assert_eq!(ids, [1, 100, 101, 102, 103, 104, 200, 201, 202, 203, 204]);
    assert_instance_group(&upgrade_prefab(source).unwrap(), &scene,
        &[(100, "Instance_Left", -2.0), (200, "Instance_Right", 2.0)], BANNER, BANNER_GUID);
}

#[test]
fn frozen_v4_migrates_without_diffs_or_writes() {
    let raw_source = read(LEGACY);
    let raw_meta = read(&format!("{LEGACY}.meta"));
    for newer_field in ["focused_color", "camera_binding", "plane_distance", "world_pixels_per_unit",
        "first_selected", "send_navigation_events", "ui_navigation", "prefab_link", "light_mode", "fill:"] {
        assert!(!raw_source.contains(newer_field), "v4 source includes {newer_field}");
    }
    let source = prefab(LEGACY);
    topology(&source.entities, &[(40, None, 0), (41, Some(40), 0), (42, Some(40), 1), (43, Some(42), 0)]);
    assert_eq!(record(&source.entities, 41).sprite.as_ref().unwrap().color, CYAN);
    assert_eq!(record(&source.entities, 42).ui_canvas.unwrap().render_mode, CanvasRenderMode::ScreenSpaceOverlay);
    let node = record(&source.entities, 43);
    let button = node.ui_button.as_ref().unwrap();
    assert_eq!(node.name, "LegacyBtn");
    assert_eq!(node.ui_image.as_ref().unwrap().color, [1.0, 1.0, 0.0, 1.0]);
    assert_eq!([button.normal_color, button.hovered_color, button.pressed_color, button.disabled_color], [GREEN; 4]);
    assert_ne!(button.focused_color, GREEN);

    let mut scene = scene(LEGACY_SCENE);
    let instance_button = record(&scene.entities, 403);
    assert_eq!(instance_button.ui_button.as_ref().unwrap().focused_color, GREEN);
    assert!(read(LEGACY_SCENE).contains("focused_color: (0.0, 1.0, 0.0, 1.0)"));
    let link = instance_button.prefab_link.as_ref().unwrap();
    let mut registry = PrefabSourceRegistry::scan(&project()).unwrap();
    assert_eq!(registry.register(&link.source).state, PrefabSourceState::Resolved {
        resolved_guid: Some(LEGACY_GUID.parse().unwrap()), resolved_path: format!("{ROOT}{LEGACY}"), source_schema_version: 4,
    });
    assert_instance_group(&upgrade_prefab(source).unwrap(), &scene, &[(400, "LegacyV4Unit", 0.0)], LEGACY, LEGACY_GUID);
    let report = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert_eq!(report.resolved_instances, 1);
    assert!(!report.has_effective_change && !report.has_link_change, "{report:?}");
    assert_eq!(report.migrated_links, 4);
    assert!(scene.entities.iter().filter_map(|row| row.prefab_link.as_ref()).all(|link| link.overridden_fields.is_empty()));
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().migrated_links, 0);
    assert_eq!(read(LEGACY), raw_source);
    assert_eq!(read(&format!("{LEGACY}.meta")), raw_meta);
}

#[test]
fn orthographic_projection_matches_twenty_probe_coordinates() {
    let scene = scene(DUAL_SCENE);
    let camera_record = record(&scene.entities, 1);
    let camera = camera_record.camera.unwrap();
    assert_eq!((camera_record.name.as_str(), camera_record.translation, camera_record.rotation),
        ("MainCamera", [0.0, 0.0, 10.0], [0.0, 0.0, 0.0, 1.0]));
    assert!(camera_record.parent_id.is_none() && camera_record.prefab_link.is_none() && camera_record.active && camera.active);
    assert_eq!(camera.projection, CameraProjection::Orthographic);
    assert_eq!(camera.orthographic_size, 3.0);
    assert_eq!((camera.clear_flags, camera.clear_color, camera.pixel_perfect_2d.is_none()),
        (CameraClearFlags::SolidColor, [0.0, 0.0, 0.0, 1.0], true));
    let left = record(&scene.entities, 100).translation[0];
    let right = record(&scene.entities, 200).translation[0];
    let left_hud = record(&scene.entities, 103).translation[1];
    let right_hud = record(&scene.entities, 203).translation[1];
    let probes = [
        ("P_L_Center", [left, 0.0], [[400., 360.], [256., 384.]]),
        ("P_L_Body", [left, 0.375], [[400., 315.], [256., 336.]]),
        ("P_L_Wing", [left - 0.75, 0.0], [[310., 360.], [160., 384.]]),
        ("P_L_Upper", [left, 1.75], [[400., 150.], [256., 160.]]),
        ("P_L_Hud", [left, left_hud - 0.25], [[400., 540.], [256., 576.]]),
        ("P_R_Center", [right, 0.0], [[880., 360.], [768., 384.]]),
        ("P_R_Body", [right, 0.375], [[880., 315.], [768., 336.]]),
        ("P_R_Upper", [right, 1.25], [[880., 210.], [768., 224.]]),
        ("P_R_Hud", [right, right_hud - 0.25], [[880., 540.], [768., 576.]]),
        ("P_Bg", [(left + right) * 0.5, 0.0], [[640., 360.], [512., 384.]]),
    ];
    for (name, [x, y], expected) in probes {
        let actual = [[1280.0, 720.0], [1024.0, 768.0]].map(|[w, h]| {
            let ppu = h / (2.0 * camera.orthographic_size);
            [w * 0.5 + x * ppu, h * 0.5 - y * ppu]
        });
        assert_eq!(actual, expected, "{name}");
        println!("{name} {actual:?}");
    }
}
