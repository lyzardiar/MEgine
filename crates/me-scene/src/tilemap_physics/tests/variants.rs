use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog};
use me_asset::{NeighborCondition, RuleSymmetry, RuleTileAsset, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset, SpriteMode, TilingRule};
use me_ecs::tilemap::TileCellEdit;

const SOURCE: &str = "assets/ground.png";
const COVER: &str = "assets/cover.png";

struct VariantFixture {
    project: Project,
    app: App,
    layer: Entity,
    base: TileRef,
    variant: TileRef,
    rule: RuleTileAsset,
    appearance: RuleTileVariantAsset,
    sprite: AssetMeta,
}

impl VariantFixture {
    fn new() -> Self {
        let project = Project::new();
        let (mut app, _, layer, _) = fixture(&project, TileColliderGeometryMode::MergedRects, [[32, 32]]);
        app.world.entity_mut(layer).insert(TrackSolidCellOutlines2D);
        let mut sprite = AssetMeta::for_path(SOURCE, ImporterKind::Sprite);
        sprite.sprite.mode = SpriteMode::Multiple;
        let default_slice = sprite.sprite.add_slice("Default".into(), [0, 0, 1, 1]).unwrap();
        let rule_slice = sprite.sprite.add_slice("Rule".into(), [1, 0, 1, 1]).unwrap();
        fs::write(project.0.join(SOURCE), RULE_TILE_PNG).unwrap();
        sprite.write(&project.0.join(SOURCE)).unwrap();
        let cover = AssetMeta::for_path(COVER, ImporterKind::Sprite);
        fs::write(project.0.join(COVER), RULE_TILE_PNG).unwrap();
        cover.write(&project.0.join(COVER)).unwrap();
        let mut rule = RuleTileAsset::new(SpriteKey { guid: sprite.guid, slice_id: default_slice }, SOURCE);
        rule.match_group = "terrain".into();
        let mut north = TilingRule { symmetry: RuleSymmetry::Rotate90, sprite_slice_id: rule_slice, collision_override: Some(TileCollision::SolidCell), ..TilingRule::new(10) };
        north.neighbors[1] = NeighborCondition::This;
        let mut east = TilingRule { sprite_slice_id: default_slice, ..TilingRule::new(20) };
        east.neighbors[4] = NeighborCondition::This;
        rule.rules = vec![north, east];
        rule.next_rule_id = 31;
        let base = create_rule(&project, "ground", &rule);
        let mut appearance = RuleTileVariantAsset::new(base_ref(&base));
        appearance.rule_overrides.push(RuleTileRuleOverride { rule_id: 10, sprite: RuleTileOverrideSprite::new(SpriteKey { guid: cover.guid, slice_id: 0 }, COVER) });
        let variant = create_variant(&project, "ground", &appearance);
        edit(&mut app, layer, [-1, 0], Some(base.clone()));
        edit(&mut app, layer, [0, 0], Some(variant.clone()));
        Self { project, app, layer, base, variant, rule, appearance, sprite }
    }

    fn solid(&self, [x, y]: [i32; 2]) -> bool {
        let center = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        !physics(&self.app).intersect_point(center, QueryFilter2D::default()).is_empty()
    }

    fn seam(&self) -> [bool; 2] { [self.solid([-1, 0]), self.solid([0, 0])] }

    fn revisions(&self, chunk: ChunkCoord) -> (u64, Option<u64>) {
        let world = &self.app.world;
        (world.get::<ComputedTileColliderChunks2D>(self.layer).unwrap().chunks[&chunk].revision,
            solid_cell_outlines(world, self.layer).unwrap().chunks().get(&chunk).map(|outline| outline.revision))
    }

    fn set(&mut self, coord: [i32; 2], tile: TileRef) { edit(&mut self.app, self.layer, coord, Some(tile)); }

    fn advance_assets(&mut self, generation: u64) {
        set_tilemap_physics_project(&mut self.app.world, &self.project.0, generation);
        self.app.tick_fixed_once();
    }

    fn write_base(&self) { self.rule.update(&self.project.0, &self.base.tile_path, self.base.tile_guid).unwrap(); }

    fn write_variant(&self) { self.appearance.update(&self.project.0, &self.variant.tile_path, self.variant.tile_guid).unwrap(); }
}

fn base_ref(tile: &TileRef) -> RuleTileBaseRef { RuleTileBaseRef { guid: tile.tile_guid, path: tile.tile_path.clone() } }

fn create_rule(project: &Project, name: &str, asset: &RuleTileAsset) -> TileRef {
    let source = asset.create(&project.0, &format!("assets/{name}.ruletile.ron")).unwrap();
    TileRef { tile_guid: source.meta.guid, tile_path: source.relative }
}

fn create_variant(project: &Project, name: &str, asset: &RuleTileVariantAsset) -> TileRef {
    let source = asset.create(&project.0, &format!("assets/{name}.ruletilevariant.ron")).unwrap();
    TileRef { tile_guid: source.meta.guid, tile_path: source.relative }
}

fn probe(fixture: &VariantFixture, name: &str, condition: NeighborCondition) -> TileRef {
    let mut asset = RuleTileAsset::new(fixture.rule.default_sprite_key(), SOURCE);
    asset.add_rule().unwrap();
    asset.rules[0].neighbors[4] = condition;
    asset.rules[0].sprite_slice_id = fixture.rule.default_sprite_slice_id;
    asset.rules[0].collision_override = Some(TileCollision::SolidCell);
    create_rule(&fixture.project, name, &asset)
}

#[test]
fn rule_tile_variants_match_family_and_specific_across_undo() {
    let mut f = VariantFixture::new();
    let v2 = create_variant(&f.project, "uncovered", &RuleTileVariantAsset::new(base_ref(&f.base)));
    f.set([-1, 4], f.variant.clone());
    f.set([0, 4], v2.clone());
    f.set([4, 0], f.variant.clone());
    let specific = probe(&f, "specific", NeighborCondition::Specific { guid: f.variant.tile_guid, path: f.variant.tile_path.clone() });
    f.set([-1, 8], specific);
    f.set([0, 8], v2.clone());
    f.app.tick_fixed_once();
    assert_eq!(f.seam(), [true; 2]);
    assert!(f.solid([-1, 4]) && f.solid([0, 4]));
    assert!(!f.solid([4, 0]) && !f.solid([-1, 8]));
    let far = f.revisions([2, 2]);
    let left = f.revisions([-1, 0]);

    let mut log = TransactionLog::default();
    log.apply(&mut f.app.world, TransactionBatch { label: "Erase variant".into(), ops: vec![SceneOp::PatchTileCells {
        entity_bits: f.layer.to_bits(), edits: vec![TileCellEdit { coord: CellCoord::new(0, 0), before: Some(f.variant.clone()), after: None }],
    }] }).unwrap();
    f.app.tick_fixed_once();
    assert_eq!(f.seam(), [false; 2]);
    assert_ne!(f.revisions([-1, 0]), left);
    log.undo(&mut f.app.world).unwrap();
    f.app.tick_fixed_once();
    assert_eq!(f.seam(), [true; 2]);

    f.set([0, 8], f.variant.clone());
    f.app.tick_fixed_once();
    assert!(f.solid([-1, 8]));
    let variant_path = f.project.0.join(&f.variant.tile_path);
    let variant_bytes = fs::read(&variant_path).unwrap();
    fs::write(&variant_path, "broken").unwrap();
    f.advance_assets(1);
    assert_eq!(f.seam(), [false; 2]);
    assert!(f.solid([-1, 8]));
    fs::write(&variant_path, variant_bytes).unwrap();
    f.advance_assets(2);
    assert_eq!(f.seam(), [true; 2]);
    f.set([0, 8], f.base.clone());
    f.app.tick_fixed_once();
    assert!(!f.solid([-1, 8]));
    assert_eq!(f.revisions([2, 2]), far);
}

#[test]
fn rule_tile_variants_refresh_rules_and_base_links_on_the_next_fixed_step() {
    let mut f = VariantFixture::new();
    let probe = probe(&f, "group", NeighborCondition::MatchGroup("terrain".into()));
    f.set([-1, 17], probe);
    f.set([0, 17], f.variant.clone());
    let other = create_rule(&f.project, "other", &RuleTileAsset::new(f.rule.default_sprite_key(), SOURCE));
    f.app.tick_fixed_once();
    assert_eq!(f.seam(), [true; 2]);
    assert!(f.solid([-1, 17]));
    let far = f.revisions([2, 2]);

    f.rule.rules.swap(0, 1);
    f.write_base();
    assert_eq!(f.seam(), [true; 2]);
    f.advance_assets(1);
    assert_eq!(f.seam(), [false, true]);
    let north = f.rule.rules.remove(1);
    f.write_base();
    f.advance_assets(2);
    assert_eq!(f.seam(), [false; 2]);
    f.rule.rules.insert(0, north);
    f.write_base();
    f.advance_assets(3);
    assert_eq!(f.seam(), [true; 2]);

    let original = f.appearance.clone();
    f.appearance.base = base_ref(&other);
    f.appearance.rule_overrides.clear();
    f.write_variant();
    f.advance_assets(4);
    assert_eq!(f.seam(), [false; 2]);
    assert!(!f.solid([-1, 17]));
    f.appearance = original;
    f.write_variant();
    f.advance_assets(5);
    assert_eq!(f.seam(), [true; 2]);
    assert!(f.solid([-1, 17]));

    let base_path = f.project.0.join(&f.base.tile_path);
    let meta = AssetMeta::read(&base_path, &f.base.tile_path, ImporterKind::RuleTile).unwrap();
    let mut replacement = meta.clone();
    replacement.guid = AssetGuid([77; 16]);
    replacement.write(&base_path).unwrap();
    f.advance_assets(6);
    assert_eq!(f.seam(), [false; 2]);
    assert!(!f.solid([-1, 17]));
    let map = f.app.world.get::<Tilemap>(f.layer).unwrap();
    assert_eq!(map.tile_at(CellCoord::new(0, 0)), Some(&f.variant));
    meta.write(&base_path).unwrap();
    f.advance_assets(7);
    assert_eq!(f.seam(), [true; 2]);

    let mut sprite = f.sprite.clone();
    sprite.sprite.slices.retain(|slice| slice.id != f.rule.rules[0].sprite_slice_id);
    sprite.write(&f.project.0.join(SOURCE)).unwrap();
    f.advance_assets(8);
    assert_eq!(f.seam(), [false; 2]);
    assert!(f.solid([-1, 17]));
    f.sprite.write(&f.project.0.join(SOURCE)).unwrap();
    f.advance_assets(9);
    assert_eq!(f.seam(), [true; 2]);
    f.rule.rules[0].collision_override = Some(TileCollision::None);
    f.write_base();
    f.advance_assets(10);
    assert_eq!(f.seam(), [false; 2]);
    assert_eq!(f.revisions([2, 2]), far);
}

#[test]
fn rule_tile_variants_ignore_visual_asset_changes_in_collision_revisions() {
    let mut f = VariantFixture::new();
    let cover = f.appearance.rule_overrides[0].sprite.key();
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: cover.guid, path: COVER.into(), slice_id: cover.slice_id }], ..Default::default() };
    let old_atlas = "assets/old.spriteatlas.ron";
    atlas.write(&f.project.0.join(old_atlas)).unwrap();
    AssetMeta::for_path(old_atlas, ImporterKind::SpriteAtlas).write(&f.project.0.join(old_atlas)).unwrap();
    bake_sprite_atlases(&f.project.0, false).unwrap();
    let sprites = SpriteAssetIndex::scan(&f.project.0).unwrap();
    let catalog = SpriteAtlasCatalog::open(&f.project.0, &sprites).unwrap();
    let (manifest, region) = catalog.lookup(cover).unwrap();
    let old_page = catalog.page_path(manifest, region.page_index).unwrap();
    f.app.tick_fixed_once();
    let original = [f.revisions([-1, 0]), f.revisions([0, 0])];
    let mut assets = CollisionAssets::default();
    assets.refresh(Some(&f.project.0), true);

    let new_atlas = "assets/new.spriteatlas.ron";
    fs::remove_file(f.project.0.join(old_atlas)).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&f.project.0.join(old_atlas))).unwrap();
    atlas.write(&f.project.0.join(new_atlas)).unwrap();
    AssetMeta::for_path(new_atlas, ImporterKind::SpriteAtlas).write(&f.project.0.join(new_atlas)).unwrap();
    bake_sprite_atlases(&f.project.0, false).unwrap();
    let catalog = SpriteAtlasCatalog::open(&f.project.0, &sprites).unwrap();
    let (manifest, region) = catalog.lookup(cover).unwrap();
    let new_page = catalog.page_path(manifest, region.page_index).unwrap();
    assert_ne!(old_page, new_page);
    assert!(catalog.load_page(manifest, region.page_index).is_ok());
    assert!(assets.refresh(Some(&f.project.0), true).is_empty());
    f.advance_assets(1);
    assert_eq!([f.revisions([-1, 0]), f.revisions([0, 0])], original);
    fs::remove_file(new_page).unwrap();
    f.advance_assets(2);
    assert_eq!([f.revisions([-1, 0]), f.revisions([0, 0])], original);

    f.appearance.rule_overrides[0].sprite.slice_id = 99;
    f.write_variant();
    f.rule.rules[0].apply_symmetry_to_output = false;
    f.rule.tint[3] = 0.25;
    f.rule.default_sprite_path = "assets/stale.png".into();
    f.write_base();
    let old_base = f.project.0.join(&f.base.tile_path);
    let new_base = f.project.0.join("assets/moved.ruletile.ron");
    fs::rename(&old_base, &new_base).unwrap();
    fs::rename(AssetMeta::sidecar_path(&old_base), AssetMeta::sidecar_path(&new_base)).unwrap();
    assert!(assets.refresh(Some(&f.project.0), true).is_empty());
    f.advance_assets(3);
    assert_eq!(f.seam(), [true; 2]);
    assert_eq!([f.revisions([-1, 0]), f.revisions([0, 0])], original);
}
