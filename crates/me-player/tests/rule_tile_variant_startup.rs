use me_asset::{AssetMeta, ImporterKind, NeighborCondition, RuleTileAsset, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset, SpriteKey, TilingRule};
use me_scene::format::{SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, save_scene_bin};
use std::{fs, path::Path, process::Command};

const SCENE: &str = "assets/Main.mscene.bin";
const BASE: &str = "assets/Base.ruletile.ron";
const VARIANT: &str = "assets/Variant.ruletilevariant.ron";
const SWATCH: &str = "assets/Swatch.png";

fn rejected_before_png(project: &Path, parts: &[&str]) {
    let png = project.join("failed.png");
    let output = Command::new(env!("CARGO_BIN_EXE_me-player")).arg("--project").arg(project)
        .args(["--scene", SCENE, "--headless-capture"]).arg(&png).output().unwrap();
    assert!(!output.status.success());
    assert!(!png.exists());
    let error = String::from_utf8_lossy(&output.stderr);
    for part in parts { assert!(error.contains(part), "missing {part}: {error}"); }
}

#[test]
fn rule_tile_variant_startup_rejects_unmatched_override_bad_base_and_wrong_identity_before_png() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_a4271bab");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let project = stage.path();
    fs::create_dir_all(project.join("assets")).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])).save(project.join(SWATCH)).unwrap();
    let meta = AssetMeta::for_path(SWATCH, ImporterKind::Sprite);
    meta.write(&project.join(SWATCH)).unwrap();
    let key = SpriteKey { guid: meta.guid, slice_id: 0 };
    let mut base = RuleTileAsset::new(key, SWATCH);
    let mut rule = TilingRule::new(10);
    rule.neighbors[1] = NeighborCondition::This;
    base.rules = vec![rule];
    base.next_rule_id = 11;
    let base_source = base.create(project, BASE).unwrap();
    let mut variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base_source.meta.guid, path: BASE.into() });
    let mut overlay = RuleTileOverrideSprite::new(key, SWATCH);
    overlay.slice_id = 123;
    variant.rule_overrides.push(RuleTileRuleOverride { rule_id: 10, sprite: overlay });
    let source = variant.create(project, VARIANT).unwrap();
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Hidden", entities: [(
        stable_id: 1, name: "Hidden", tag: "", parent_id: None, active: false,
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
    )])"#)).unwrap();
    scene.entities[0].tilemap = Some(SerializedTilemap { enabled: false, tiles: vec![SerializedTileRef { tile_guid: source.meta.guid, tile_path: VARIANT.into() }],
        chunks: vec![SerializedTileChunk { coord: [-100, 100], cells: vec![SerializedTileCell { index: 0, tile_index: 0 }] }], ..Default::default() });
    save_scene_bin(&project.join(SCENE), &scene).unwrap();

    let variant_guid = source.meta.guid.to_string();
    let base_guid = base_source.meta.guid.to_string();
    let sprite_guid = key.guid.to_string();
    rejected_before_png(project, &[SCENE.rsplit('/').next().unwrap(), "Hidden", "cell (-1600,1600)", VARIANT, BASE, &variant_guid, &base_guid, &sprite_guid, "rule ID 10 override", "#123"]);

    variant.rule_overrides[0].sprite.slice_id = 0;
    variant.update(project, VARIANT, source.meta.guid).unwrap();
    base.rules[0].sprite_slice_id = 456;
    base.update(project, BASE, base_source.meta.guid).unwrap();
    rejected_before_png(project, &[VARIANT, BASE, &variant_guid, &base_guid, &sprite_guid, "rule ID 10 base", "#456"]);

    let mut wrong = base_source.meta;
    wrong.guid = AssetMeta::for_path("assets/Replacement.ruletile.ron", ImporterKind::RuleTile).guid;
    wrong.write(&project.join(BASE)).unwrap();
    rejected_before_png(project, &[VARIANT, BASE, &variant_guid, &base_guid, "base"]);
}
