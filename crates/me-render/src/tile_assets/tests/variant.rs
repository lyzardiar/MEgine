use super::*;
use me_asset::{NeighborCondition, QuadTransform2D, RuleSymmetry, RuleTileAsset, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, TileCollision};

fn resolved<'a>(assets: &'a TileAssets, map: &Tilemap, cell: CellCoord) -> ResolvedTileCell<'a> {
    assets.resolve_cell(cell, |point| map.tile_at(point)).unwrap()
}

#[test]
fn variants_match_across_chunks_and_preserve_base_failure_precedence() {
    let fixture = Fixture::new();
    let project = &fixture.0;
    let source = project.join(SWATCHES);
    image::RgbaImage::from_fn(4, 1, |x, _| image::Rgba([[255; 4], [0, 0, 255, 255], [255, 128, 0, 255], [128, 0, 255, 255]][x as usize]))
        .save(&source).unwrap();
    let mut meta = AssetMeta::for_path(SWATCHES, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let [white, blue, orange, purple] = ["White", "Blue", "Orange", "Purple"].map(|name| {
        let x = meta.sprite.slices.len() as u32;
        let slice_id = meta.sprite.add_slice(name.into(), [x, 0, 1, 1]).unwrap();
        SpriteKey { guid: meta.guid, slice_id }
    });
    meta.write(&source).unwrap();

    let mut base = RuleTileAsset::new(white, SWATCHES);
    let specific = base.add_rule().unwrap();
    let family = base.add_rule().unwrap();
    base.rules[0].sprite_slice_id = blue.slice_id;
    base.rules[1].sprite_slice_id = blue.slice_id;
    base.rules[1].neighbors[1] = NeighborCondition::This;
    base.rules[1].symmetry = RuleSymmetry::Rotate90;
    base.rules[1].apply_symmetry_to_output = true;
    base.rules[1].collision_override = Some(TileCollision::SolidCell);
    let base_path = "assets/Base.ruletile.ron";
    let first = base.create(project, base_path).unwrap();
    let mut variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: first.meta.guid, path: base_path.into() });
    variant.default_override = Some(RuleTileOverrideSprite::new(purple, SWATCHES));
    variant.rule_overrides.push(RuleTileRuleOverride { rule_id: family, sprite: RuleTileOverrideSprite::new(orange, SWATCHES) });
    let v = variant.create(project, "assets/V.ruletilevariant.ron").unwrap();
    let plain = RuleTileVariantAsset::new(variant.base.clone()).create(project, "assets/V2.ruletilevariant.ron").unwrap();
    base.rules[0].neighbors[4] = NeighborCondition::Specific { guid: v.meta.guid, path: v.relative.clone() };
    base.update(project, base_path, first.meta.guid).unwrap();

    let base_ref = TileRef { tile_guid: first.meta.guid, tile_path: base_path.into() };
    let variant_ref = TileRef { tile_guid: v.meta.guid, tile_path: v.relative.clone() };
    let plain_ref = TileRef { tile_guid: plain.meta.guid, tile_path: plain.relative };
    let left = CellCoord::new(-1, 0);
    let right = CellCoord::new(0, 0);
    let isolated = CellCoord::new(3, 0);
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let grid = app.world.spawn((Grid2D::default(), WorldTransform::IDENTITY)).id();
    let mut map = Tilemap::default();
    for (cell, tile) in [(left, &base_ref), (right, &variant_ref), (isolated, &variant_ref), (CellCoord::new(5, 0), &plain_ref)] {
        map.set_tile(cell, Some(tile.clone())).unwrap();
    }
    let layer = app.world.spawn((map, ParentEntity(grid))).id();
    let used = authored_tile_references(&mut app.world);
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 10.0), Vec3::NEG_Z, Vec3::Y, 11.25, 320.0 / 180.0);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut assets = TileAssets::default();
    let mut sprites = SpriteAssets::open(project);
    let reload = |assets: &mut TileAssets, renderer: &mut SceneRenderer, sprites: &mut Result<SpriteAssets, String>| {
        sprites.as_mut().unwrap().refresh().unwrap();
        assets.invalidate();
        assets.sync(project, renderer, sprites, &used);
    };
    reload(&mut assets, &mut renderer, &mut sprites);
    let capture = |renderer: &mut SceneRenderer| renderer.render_headless_capture(&scene, 320, 180).unwrap().1.frame_2d.tilemap;
    let map = app.world.get::<Tilemap>(layer).unwrap();
    assert_eq!(resolved(&assets, map, left).matched.unwrap().rule_id, Some(specific));
    assert_eq!(resolved(&assets, map, isolated).sprite(), Some(purple));
    let hit = resolved(&assets, map, right);
    assert_eq!((hit.actual_guid, hit.family_guid, hit.base_sprite(), hit.sprite()), (v.meta.guid, first.meta.guid, Some(blue), Some(orange)));
    assert_eq!((hit.matched.unwrap().rule_id, hit.transform(), hit.rule_collision()), (Some(family), QuadTransform2D::Rotate270CW, Some(TileCollision::SolidCell)));
    assert_eq!(capture(&mut renderer).uploaded_chunks, 2);

    let mut replacement = map.clone();
    replacement.set_tile(right, Some(plain_ref)).unwrap();
    assert_eq!(resolved(&assets, &replacement, left).matched.unwrap().rule_id, Some(family));
    assert_eq!(resolved(&assets, &replacement, right).sprite(), Some(blue));

    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: orange.guid, path: SWATCHES.into(), slice_id: orange.slice_id }], ..Default::default() };
    let atlas_meta = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
    atlas.write(&project.join(ATLAS)).unwrap();
    atlas_meta.write(&project.join(ATLAS)).unwrap();
    bake_sprite_atlases(project, false).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    assert!(matches!(resolved(&assets, map, right).sampling(), Some(SpriteSampling::Atlas(_))));
    let catalog = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project).unwrap()).unwrap();
    let manifest = catalog.manifest(atlas_meta.guid).unwrap();
    for page in &manifest.pages {
        fs::remove_file(catalog.page_path(manifest, page.page_index).unwrap()).unwrap();
    }
    reload(&mut assets, &mut renderer, &mut sprites);
    let hit = resolved(&assets, map, right);
    assert!(matches!(hit.sampling(), Some(SpriteSampling::SourceFallback { .. })));
    assert_eq!((hit.status, hit.sprite(), hit.rule_collision()), (TileCellStatus::Override, Some(orange), Some(TileCollision::SolidCell)));
    assert!(assets.preflight(&used).is_ok());
    capture(&mut renderer);

    let bad = SpriteKey { slice_id: u32::MAX, ..orange };
    variant.rule_overrides.push(RuleTileRuleOverride { rule_id: specific, sprite: RuleTileOverrideSprite::new(bad, SWATCHES) });
    variant.update(project, &v.relative, v.meta.guid).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    assert_eq!(resolved(&assets, map, right).sprite(), Some(orange));
    assert!(assets.preflight(&used).unwrap_err().contains(&format!("rule ID {specific} override")), "preflight checks an active slot that no variant cell hits");
    assert_eq!(capture(&mut renderer).uploaded_chunks, 0);
    variant.rule_overrides.pop();

    variant.rule_overrides[0].sprite.slice_id = u32::MAX;
    variant.update(project, &v.relative, v.meta.guid).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    let hit = resolved(&assets, map, right);
    assert_eq!((hit.status, hit.sprite(), hit.rule_collision()), (TileCellStatus::OverrideFallback, Some(blue), Some(TileCollision::SolidCell)));
    assert!(assets.preflight(&used).unwrap_err().contains(&format!("rule ID {family} override")));
    assert_eq!(capture(&mut renderer).uploaded_chunks, 1, "only the variant block changes geometry");
    assert_eq!(renderer.take_tilemap_warnings().len(), 1);
    capture(&mut renderer);
    assert!(renderer.take_tilemap_warnings().is_empty(), "repeat draws do not repeat the same fault");

    base.rules[1].enabled = false;
    base.update(project, base_path, first.meta.guid).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    let reference = (v.meta.guid, v.relative.clone());
    assert_eq!(assets.rule_state(&reference).unwrap().overrides[&Some(family)].state, RuleTileOverrideState::Dormant(DormantRuleOverride::RuleDisabled));
    assert_eq!(resolved(&assets, map, right).sprite(), Some(purple));
    assert!(assets.preflight(&used).is_ok());
    let mut original = base.rules.remove(1);
    original.enabled = true;
    let new_id = base.add_rule().unwrap();
    base.rules[1] = me_asset::TilingRule { id: new_id, ..original.clone() };
    base.update(project, base_path, first.meta.guid).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    assert_eq!(assets.rule_state(&reference).unwrap().overrides[&Some(family)].state, RuleTileOverrideState::Dormant(DormantRuleOverride::RuleMissing));
    let hit = resolved(&assets, map, right);
    assert_eq!((hit.matched.unwrap().rule_id, hit.sprite()), (Some(new_id), Some(blue)));
    base.rules[1] = original;
    base.update(project, base_path, first.meta.guid).unwrap();

    variant.rule_overrides[0].sprite.slice_id = orange.slice_id;
    variant.update(project, &v.relative, v.meta.guid).unwrap();
    let mut broken = meta.clone();
    broken.sprite.slices.retain(|slice| slice.id != blue.slice_id);
    broken.write(&source).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    let hit = resolved(&assets, map, right);
    assert_eq!((hit.status, hit.base_sprite(), hit.sprite(), hit.rule_collision()), (TileCellStatus::InvalidBaseSprite, Some(blue), None, Some(TileCollision::None)));
    assert_eq!(hit.override_slot.unwrap().sprite, orange);

    fs::remove_file(project.join(base_path)).unwrap();
    reload(&mut assets, &mut renderer, &mut sprites);
    let hit = resolved(&assets, map, right);
    assert_eq!((hit.status, hit.family_guid, hit.base.unwrap().0), (TileCellStatus::MissingBase, v.meta.guid, first.meta.guid));
    assert_eq!(hit.rule_collision(), Some(TileCollision::None));
}
