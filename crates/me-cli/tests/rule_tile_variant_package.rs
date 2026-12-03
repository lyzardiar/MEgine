use me_asset::{AssetMeta, ImporterKind, NeighborCondition, ResolvedTileAsset, RuleTileAsset, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, TileAssetIndex, TilingRule};
use me_base::AssetGuid;
use me_render::tile_assets::RuleSpriteValidation;
use me_scene::format::{SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
use me_scene::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, load_scene_bin, save_scene_ron};
use std::{fs, path::Path, process::{Command, Output}};

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const DISABLED_SCENE: &str = "assets/scenes/Disabled.mscene.ron";
const PREFAB: &str = "assets/Hidden.prefab.ron";
const BASE: &str = "assets/Base.ruletile.ron";
const SPECIFIC: &str = "assets/scenes/Specific.ruletile.ron";
const SCENE_VARIANT: &str = "assets/Scene.ruletilevariant.ron";
const PREFAB_VARIANT: &str = "assets/Prefab.ruletilevariant.ron";
const ATLAS: &str = "assets/Override.spriteatlas.ron";

fn sprite(project: &Path, relative: &str) -> RuleTileOverrideSprite {
    let path = project.join(relative);
    image::RgbaImage::from_pixel(2, 2, image::Rgba([137, 35, 240, 255])).save(&path).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.write(&path).unwrap();
    RuleTileOverrideSprite::new(SpriteKey { guid: meta.guid, slice_id: 0 }, relative)
}

fn document(guid: AssetGuid, path: &str) -> SceneAsset {
    let mut document: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Tiles", entities: [(
        stable_id: 1, name: "Hidden", tag: "", parent_id: None, active: false,
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
    )])"#)).unwrap();
    document.entities[0].tilemap = Some(SerializedTilemap { enabled: false, tiles: vec![SerializedTileRef { tile_guid: guid, tile_path: path.into() }],
        chunks: vec![SerializedTileChunk { coord: [-100, 100], cells: vec![SerializedTileCell { index: 0, tile_index: 0 }] }], ..Default::default() });
    document
}

fn command(project: &Path, package: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_me-cli"));
    command.arg(if package.is_some() { "build" } else { "cook" }).arg(project);
    if let Some(package) = package { command.args(["--target", "windows", "--out"]).arg(package); }
    command.output().unwrap()
}

fn assert_success(output: Output) { assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr)); }

#[test]
fn rule_tile_variant_package_includes_reachable_active_slots_and_source_fallback() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_a4271bab");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let project = stage.path().join("author");
    let package = stage.path().join("package");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    let default = sprite(&project, "assets/Default.png");
    let rule_sprite = sprite(&project, "assets/Rule.png");
    let overlay = sprite(&project, "assets/Overlay.png");
    let prefab_only = sprite(&project, "assets/PrefabOnly.png");
    let dormant = sprite(&project, "assets/Dormant.png");
    let compare_sprite = sprite(&project, "assets/Comparison.png");
    let compare = RuleTileAsset::new(compare_sprite.key(), &compare_sprite.path).create(&project, SPECIFIC).unwrap();
    let mut base = RuleTileAsset::new(default.key(), &default.path);
    let mut rule = TilingRule::new(10);
    rule.neighbors[1] = NeighborCondition::Specific { guid: compare.meta.guid, path: SPECIFIC.into() };
    rule.sprite_guid = Some(rule_sprite.guid);
    rule.sprite_path = rule_sprite.path.clone();
    let mut disabled = TilingRule::new(20);
    disabled.enabled = false;
    base.rules = vec![rule, disabled];
    base.next_rule_id = 21;
    let base_source = base.create(&project, BASE).unwrap();
    let mut variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base_source.meta.guid, path: BASE.into() });
    let missing = RuleTileOverrideSprite { slice_id: 777, ..dormant.clone() };
    variant.rule_overrides = vec![RuleTileRuleOverride { rule_id: 10, sprite: overlay.clone() },
        RuleTileRuleOverride { rule_id: 20, sprite: missing.clone() }, RuleTileRuleOverride { rule_id: 99, sprite: missing }];
    let source = variant.create(&project, SCENE_VARIANT).unwrap();
    let mut template = RuleTileVariantAsset::new(variant.base.clone());
    template.default_override = Some(prefab_only.clone());
    let prefab_variant = template.create(&project, PREFAB_VARIANT).unwrap();
    let scene = document(source.meta.guid, "assets/Stale.ruletilevariant.ron");
    save_scene_ron(&project.join(SCENE), &scene).unwrap();
    let scene_meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
    scene_meta.write(&project.join(SCENE)).unwrap();
    let disabled_meta = AssetMeta::for_path(DISABLED_SCENE, ImporterKind::Scene);
    let missing_variant = "assets/Missing.ruletilevariant.ron";
    let missing_guid = AssetMeta::for_path(missing_variant, ImporterKind::RuleTileVariant).guid;
    save_scene_ron(&project.join(DISABLED_SCENE), &document(missing_guid, missing_variant)).unwrap();
    disabled_meta.write(&project.join(DISABLED_SCENE)).unwrap();
    let settings = format!(r#"(name: "Tiles", engine_version: "2.0.0-alpha.0", startup_scene: {SCENE:?}, scenes: Some([
        (guid: {}, path: {SCENE:?}, enabled: true), (guid: {}, path: {DISABLED_SCENE:?}, enabled: false),
    ]))"#, ron::to_string(&scene_meta.guid).unwrap(), ron::to_string(&disabled_meta.guid).unwrap());
    fs::write(project.join(me_project::PROJECT_FILE), settings).unwrap();
    let mut repeated = document(source.meta.guid, SCENE_VARIANT).entities.remove(0);
    repeated.stable_id = 2;
    repeated.parent_id = Some(1);
    let mut entities = document(prefab_variant.meta.guid, PREFAB_VARIANT).entities;
    entities.push(repeated);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Hidden".into(), entities };
    fs::write(project.join(PREFAB), ron::to_string(&prefab).unwrap()).unwrap();
    AssetMeta::for_path(PREFAB, ImporterKind::Prefab).write(&project.join(PREFAB)).unwrap();
    let entries = vec![SpriteAtlasEntry::Sprite { guid: overlay.guid, path: overlay.path.clone(), slice_id: 0 }];
    SpriteAtlas { entries, ..Default::default() }.write(&project.join(ATLAS)).unwrap();
    AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas).write(&project.join(ATLAS)).unwrap();

    assert_success(command(&project, None));
    let author_atlas = SpriteAtlasCatalog::open(&project, &SpriteAssetIndex::scan(&project).unwrap()).unwrap();
    let (manifest, entry) = author_atlas.lookup(overlay.key()).unwrap();
    fs::remove_file(author_atlas.page_path(manifest, entry.page_index).unwrap()).unwrap();
    assert_success(command(&project, Some(&package)));
    let manifest = fs::read_to_string(package.join("build-manifest.ron")).unwrap();
    assert_eq!(manifest.matches("variant_guid:").count(), 2, "{manifest}");
    for path in [BASE, SCENE_VARIANT, PREFAB_VARIANT, ATLAS, &default.path, &rule_sprite.path, &overlay.path, &prefab_only.path] {
        assert!(package.join(path).is_file() && AssetMeta::sidecar_path(&package.join(path)).is_file(), "{path}");
    }
    for path in [SPECIFIC, DISABLED_SCENE, &compare_sprite.path, &dormant.path] {
        assert!(!package.join(path).exists(), "unexpected dependency {path}");
    }
    let archived = load_scene_bin(&package.join(SCENE).with_extension("bin")).unwrap();
    assert_eq!(archived.entities[0].tilemap.as_ref().unwrap().tiles[0].tile_guid, source.meta.guid);

    // Resolve solely inside the published directory, including after a published page goes missing.
    let offline_author = stage.path().join("offline-author");
    fs::rename(&project, &offline_author).unwrap();
    let sprites = SpriteAssetIndex::scan(&package).unwrap();
    let tiles = TileAssetIndex::scan(&package).unwrap();
    let ResolvedTileAsset::Variant(tile) = tiles.resolve_tile(source.meta.guid, "assets/Stale.ruletilevariant.ron").unwrap() else { panic!("expected variant"); };
    let atlas = SpriteAtlasCatalog::open(&package, &sprites).unwrap();
    let (manifest, entry) = atlas.lookup(overlay.key()).unwrap();
    assert!(atlas.load_page(manifest, entry.page_index).is_ok());
    fs::remove_file(atlas.page_path(manifest, entry.page_index).unwrap()).unwrap();
    assert!(atlas.load_page(manifest, entry.page_index).is_err());
    let mut validation = RuleSpriteValidation::default();
    let outputs = validation.validate_variant(tile, &sprites).collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(outputs.iter().map(|output| (output.rule_id, output.is_override, output.sprite.key)).collect::<Vec<_>>(),
        [(None, false, default.key()), (Some(10), false, rule_sprite.key()), (Some(10), true, overlay.key())]);

    fs::rename(offline_author, &project).unwrap();
    variant.rule_overrides[0].sprite.slice_id = 777;
    variant.update(&project, SCENE_VARIANT, source.meta.guid).unwrap();
    let rejected = stage.path().join("rejected");
    for output in [command(&project, None), command(&project, Some(&rejected))] {
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        for item in [SCENE_VARIANT, BASE, "rule ID 10", "#777", &source.meta.guid.to_string(), &base_source.meta.guid.to_string(), &overlay.guid.to_string()] {
            assert!(error.contains(item), "missing {item}: {error}");
        }
    }
    assert!(!rejected.exists());

    variant.rule_overrides[0].sprite = overlay.clone();
    variant.update(&project, SCENE_VARIANT, source.meta.guid).unwrap();
    base.rules[0].sprite_slice_id = 888;
    base.update(&project, BASE, base_source.meta.guid).unwrap();
    let failure = command(&project, None);
    assert!(!failure.status.success());
    let error = String::from_utf8_lossy(&failure.stderr);
    assert!(error.contains(SCENE_VARIANT) || error.contains(PREFAB_VARIANT), "{error}");
    for item in [BASE, "rule ID 10 base", "#888", &base_source.meta.guid.to_string(), &rule_sprite.guid.to_string()] {
        assert!(error.contains(item), "missing {item}: {error}");
    }

    base.rules[0].enabled = false;
    base.update(&project, BASE, base_source.meta.guid).unwrap();
    let moved = "assets/Relocated.ruletile.ron";
    fs::rename(project.join(BASE), project.join(moved)).unwrap();
    fs::rename(AssetMeta::sidecar_path(&project.join(BASE)), AssetMeta::sidecar_path(&project.join(moved))).unwrap();
    fs::write(package.join("keep.txt"), "unrelated").unwrap();
    assert_success(command(&project, Some(&package)));
    assert!(package.join(moved).is_file());
    for path in [BASE, overlay.path.as_str(), rule_sprite.path.as_str()] {
        assert!(!package.join(path).exists() && !AssetMeta::sidecar_path(&package.join(path)).exists(), "obsolete dependency {path}");
    }
    assert_eq!(fs::read_to_string(package.join("keep.txt")).unwrap(), "unrelated");
    let tiles = TileAssetIndex::scan(&package).unwrap();
    assert!(matches!(tiles.resolve_tile(source.meta.guid, SCENE_VARIANT), Ok(ResolvedTileAsset::Variant(tile)) if tile.base.source.relative == moved));
    let sprites = SpriteAssetIndex::scan(&package).unwrap();
    assert!(SpriteAtlasCatalog::open(&package, &sprites).unwrap().lookup(overlay.key()).is_none());
}
