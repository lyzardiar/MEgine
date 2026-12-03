use super::*;
use crate::{ResolvedTileAsset, SpriteMode, TileAsset};
use std::fs;

const TILE: &str = "assets/Wall.ruletile.ron";
const SPRITE: &str = "assets/Swatches.png";

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("mengine-rule-tile-{}", crate::file::unique_name()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn asset(&self) -> RuleTileAsset {
        let path = self.0.join(SPRITE);
        image::RgbaImage::new(16, 8).save(&path).unwrap();
        let mut meta = AssetMeta::for_path(SPRITE, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        let first = meta.sprite.add_slice("First".into(), [0, 0, 8, 8]).unwrap();
        meta.sprite.add_slice("Second".into(), [8, 0, 8, 8]).unwrap();
        meta.write(&path).unwrap();
        RuleTileAsset::new(SpriteKey { guid: meta.guid, slice_id: first }, SPRITE)
    }

    fn move_pair(&self, from: &str, to: &str) {
        let from = self.0.join(from);
        let to = self.0.join(to);
        fs::rename(AssetMeta::sidecar_path(&from), AssetMeta::sidecar_path(&to)).unwrap();
        fs::rename(from, to).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn guid(value: u8) -> AssetGuid { AssetGuid::from_bytes([value; 16]) }

fn occupied(guid: AssetGuid, match_group: &str) -> RuleTileNeighbor<'_> {
    RuleTileNeighbor::Occupied { guid, match_group }
}

const VARIANT: &str = "assets/WallSkin.ruletilevariant.ron";

#[test]
fn variant_asset_writes_sorted_stable_ids_and_keeps_dormant_overrides() {
    use crate::{RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset};
    let project = Project::new();
    let mut asset = project.asset();
    let first = asset.add_rule().unwrap();
    let second = asset.add_rule().unwrap();
    asset.rules[1].enabled = false;
    let base = asset.create(&project.0, TILE).unwrap();
    let mut variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base.meta.guid, path: TILE.into() });
    let sprite = RuleTileOverrideSprite::new(asset.default_sprite_key(), SPRITE);
    variant.default_override = Some(sprite.clone());
    variant.rule_overrides = [100, second, first].map(|rule_id| RuleTileRuleOverride { rule_id, sprite: sprite.clone() }).into();
    let created = variant.create(&project.0, VARIANT).unwrap();
    assert_ne!(created.meta.guid, base.meta.guid);
    assert_eq!(created.meta.importer, ImporterKind::RuleTileVariant);
    let loaded = RuleTileVariantAsset::load(&created.path).unwrap();
    assert_eq!(loaded.rule_overrides.iter().map(|entry| entry.rule_id).collect::<Vec<_>>(), [first, second, 100]);
    assert_eq!(loaded.sprite_override(Some(100)), Some(&sprite));
    let index = TileAssetIndex::scan(&project.0).unwrap();
    let ResolvedTileAsset::Variant(resolved) = index.resolve_tile(created.meta.guid, VARIANT).unwrap() else { panic!("expected variant"); };
    assert_eq!(resolved.active_overrides().map(|slot| (slot.rule_id, slot.sprite)).collect::<Vec<_>>(), [(None, sprite.key()), (Some(first), sprite.key())]);
    let sidecar = AssetMeta::sidecar_path(&created.path);
    let original_asset = fs::read(&created.path).unwrap();
    let original_sidecar = fs::read(&sidecar).unwrap();
    let moved = "assets/MovedSkin.ruletilevariant.ron";
    project.move_pair(VARIANT, moved);
    let updated = variant.update(&project.0, VARIANT, created.meta.guid).unwrap();
    assert_eq!(updated.relative, moved);
    assert_eq!(fs::read(&updated.path).unwrap(), original_asset);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&updated.path)).unwrap(), original_sidecar);

    variant.rule_overrides[0].rule_id = 0;
    assert!(variant.validate().unwrap_err().to_string().contains("rule ID 0"));
    variant.rule_overrides[0].rule_id = first;
    assert!(variant.validate().unwrap_err().to_string().contains("duplicate rule ID"));
    variant.rule_overrides = (1..=128).map(|rule_id| RuleTileRuleOverride { rule_id, sprite: sprite.clone() }).collect();
    assert!(variant.validate().is_ok());
    variant.rule_overrides.push(RuleTileRuleOverride { rule_id: 129, sprite });
    assert!(variant.validate().unwrap_err().to_string().contains("at most 128"));
}

#[test]
fn variant_index_uses_guid_and_preserves_occupied_cells_on_broken_bases() {
    use crate::{ResolvedTileAsset, RuleTileBaseRef, RuleTileVariantAsset};
    use NeighborCondition::*;
    let project = Project::new();
    let mut asset = project.asset();
    asset.match_group = "wall".into();
    let rule_id = asset.add_rule().unwrap();
    asset.rules[0].neighbors[1] = This;
    let base = asset.create(&project.0, TILE).unwrap();
    let base_guid = base.meta.guid;
    let variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base_guid, path: TILE.into() });
    let skin = variant.create(&project.0, VARIANT).unwrap();
    let skin_guid = skin.meta.guid;
    let moved = "assets/Moved.ruletile.ron";
    project.move_pair(TILE, moved);
    let replacement = asset.create(&project.0, TILE).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    let ResolvedTileAsset::Variant(resolved) = index.resolve_tile(skin_guid, VARIANT).unwrap() else { panic!("expected variant"); };
    assert!(!resolved.stale_path_hint && resolved.base.stale_path_hint);
    assert_eq!(resolved.base.source.relative, moved);
    assert_eq!(index.rule_tile_group(skin_guid), "wall");
    assert_eq!(index.rule_tile_family(skin_guid), base_guid);
    let neighbor = index.rule_tile_neighbor(Some(skin_guid));
    assert!(This.matches(base_guid, neighbor));
    assert!(!NotThis.matches(base_guid, neighbor));
    assert!(MatchGroup("other".into()).matches(base_guid, neighbor));
    assert!(MatchGroup("wall".into()).matches(replacement.meta.guid, neighbor));
    assert!(Specific { guid: skin_guid, path: String::new() }.matches(base_guid, neighbor));
    assert!(!Specific { guid: base_guid, path: String::new() }.matches(base_guid, neighbor));
    let neighbors = |north| std::array::from_fn(|i| if i == 1 { north } else { RuleTileNeighbor::Empty });
    let legacy = asset.evaluate(base_guid, &neighbors(occupied(base_guid, "wall")));
    assert_eq!(legacy.rule_id, Some(rule_id));
    assert_eq!(asset.evaluate(index.rule_tile_family(skin_guid), &neighbors(neighbor)), legacy);

    let duplicate_path = project.0.join("assets/duplicate.png");
    base.meta.write(&duplicate_path).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert!(index.resolve_tile(skin_guid, VARIANT).unwrap_err().to_string().contains("duplicate RuleTile GUID"));
    fs::remove_file(AssetMeta::sidecar_path(&duplicate_path)).unwrap();
    fs::write(project.0.join(moved), "invalid RON").unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert!(index.resolve_tile(skin_guid, VARIANT).unwrap_err().to_string().contains(moved));
    fs::remove_file(AssetMeta::sidecar_path(&project.0.join(moved))).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert!(index.resolve_tile(skin_guid, VARIANT).unwrap_err().to_string().contains("identity conflict"));
    assert_eq!(index.rule_tile_family(skin_guid), skin_guid);
    assert_eq!(index.rule_tile_group(skin_guid), "");
    let broken = index.rule_tile_neighbor(Some(skin_guid));
    assert!(AnyNonEmpty.matches(base_guid, broken));
    assert!(!Empty.matches(base_guid, broken));
    assert!(NotThis.matches(base_guid, broken));
    assert!(!MatchGroup("wall".into()).matches(base_guid, broken));

    let chain = RuleTileVariantAsset::new(RuleTileBaseRef { guid: skin_guid, path: VARIANT.into() });
    assert!(chain.create(&project.0, "assets/Chain.ruletilevariant.ron").unwrap_err().to_string().contains("expected RuleTile"));
    // A manually authored chain is rejected during strict resolution and remains readable for repair.
    fs::write(&skin.path, ron::to_string(&chain).unwrap()).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert!(index.resolve_tile(skin_guid, VARIANT).unwrap_err().to_string().contains("expected RuleTile"));
    assert_eq!(index.resolve_rule_tile_variant_source(skin_guid, VARIANT).unwrap().asset, chain);
}

#[test]
fn seven_predicates_distinguish_empty_static_missing_and_group_members() {
    use NeighborCondition::*;
    let self_id = guid(1);
    let missing = guid(3);
    let states = [
        RuleTileNeighbor::Empty, occupied(self_id, ""), occupied(guid(2), ""),
        occupied(missing, ""), occupied(guid(4), "Stone"), occupied(guid(5), "Earth"),
    ];
    for (predicate, truth) in [
        (DontCare, [true; 6]),
        (This, [false, true, false, false, false, false]),
        (NotThis, [true, false, true, true, true, true]),
        (Empty, [true, false, false, false, false, false]),
        (AnyNonEmpty, [false, true, true, true, true, true]),
        (Specific { guid: missing, path: "assets/Old.ruletile.ron".into() }, [false, false, false, true, false, false]),
        (MatchGroup("Stone".into()), [false, true, false, false, true, false]),
        (MatchGroup(" ".into()), [false; 6]),
    ] {
        assert_eq!(states.map(|state| predicate.matches(self_id, state)), truth, "{predicate:?}");
    }
}

#[test]
fn terrain_truth_table_and_first_match_stay_stable_after_reordering() {
    use NeighborCondition::{DontCare as D, NotThis as N, This as T};
    use QuadTransform2D::*;
    let self_id = guid(1);
    let mut tile = RuleTileAsset::new(SpriteKey { guid: guid(2), slice_id: 1 }, SPRITE);
    tile.default_collision = TileCollision::SolidCell;
    let samples = [
        ([D, N, D, N, N, D, N, D], RuleSymmetry::Fixed, 6),
        ([D, N, D, N, N, D, N, D], RuleSymmetry::Fixed, 5),
        ([D, N, D, N, T, D, T, D], RuleSymmetry::Rotate90, 3),
        ([D, N, D, T, T, D, T, D], RuleSymmetry::Rotate90, 2),
        ([D, T, N, T, T, D, T, D], RuleSymmetry::Rotate90, 4),
        ([T, T, T, T, T, T, T, T], RuleSymmetry::Rotate90, 5),
    ];
    for (neighbors, symmetry, sprite_slice_id) in samples {
        let id = tile.allocate_rule_id().unwrap();
        tile.rules.push(TilingRule { neighbors, symmetry, sprite_slice_id, ..TilingRule::new(id) });
    }
    for (neighbors, index, pose, slice) in [
        (&[][..], Some(0), Identity, 6),
        (&[4, 6], Some(2), Identity, 3), (&[3, 6], Some(2), Rotate90CW, 3),
        (&[1, 3], Some(2), Rotate180, 3), (&[1, 4], Some(2), Rotate270CW, 3),
        (&[3, 4, 6], Some(3), Identity, 2), (&[1, 3, 6], Some(3), Rotate90CW, 2),
        (&[1, 3, 4], Some(3), Rotate180, 2), (&[1, 4, 6], Some(3), Rotate270CW, 2),
        (&[0, 1, 3, 4, 5, 6, 7], Some(4), Identity, 4),
        (&[0, 1, 2, 3, 4, 5, 6], Some(4), Rotate90CW, 4),
        (&[0, 1, 2, 3, 4, 6, 7], Some(4), Rotate180, 4),
        (&[1, 2, 3, 4, 5, 6, 7], Some(4), Rotate270CW, 4),
        (&[0, 1, 2, 3, 4, 5, 6, 7], Some(5), Identity, 5),
        (&[1, 6], None, Identity, 1),
    ] {
        let input = std::array::from_fn(|slot| if neighbors.contains(&slot) { occupied(self_id, "") } else { RuleTileNeighbor::Empty });
        let hit = tile.evaluate(self_id, &input);
        assert_eq!((hit.rule_index, hit.rule_id, hit.transform, hit.sprite.slice_id), (index, index.map(|i| tile.rules[i].id), pose, slice), "{neighbors:?}");
        assert_eq!(hit.collision, TileCollision::SolidCell);
        assert_eq!(hit.sprite.guid, guid(2));
    }
    let empty = [RuleTileNeighbor::Empty; 8];
    tile.rules.swap(0, 1);
    assert_eq!(tile.evaluate(self_id, &empty).rule_id, Some(2));
    tile.rules[0].enabled = false;
    assert_eq!(tile.evaluate(self_id, &empty).rule_id, Some(1));
}

#[test]
fn symmetry_pose_order_and_output_override_share_grid_orientation() {
    use QuadTransform2D::*;
    let self_id = guid(1);
    let mut tile = RuleTileAsset::new(SpriteKey { guid: guid(2), slice_id: 1 }, SPRITE);
    tile.default_collision = TileCollision::SolidCell;
    tile.add_rule().unwrap();
    let rule = &mut tile.rules[0];
    rule.neighbors[0] = NeighborCondition::This;
    rule.sprite_guid = Some(guid(9));
    rule.sprite_slice_id = 7;
    rule.collision_override = Some(TileCollision::None);
    let input = |slots: &[usize]| std::array::from_fn(|slot| if slots.contains(&slot) { occupied(self_id, "") } else { RuleTileNeighbor::Empty });
    for (symmetry, matching, expect) in [
        (RuleSymmetry::MirrorX, &[2][..], FlipX),
        (RuleSymmetry::MirrorY, &[5], FlipY),
        (RuleSymmetry::MirrorXY, &[7], FlipXY),
        (RuleSymmetry::MirrorXY, &[2, 5, 7], FlipX),
        (RuleSymmetry::MirrorXY, &[0, 2, 5, 7], Identity),
    ] {
        tile.rules[0].symmetry = symmetry;
        let hit = tile.evaluate(self_id, &input(matching));
        assert_eq!(hit.transform, expect);
        assert_eq!(hit.sprite, SpriteKey { guid: guid(9), slice_id: 7 });
        assert_eq!(hit.collision, TileCollision::None);
    }
    tile.rules[0].apply_symmetry_to_output = false;
    let hit = tile.evaluate(self_id, &input(&[7]));
    assert_eq!((hit.matched_transform, hit.transform), (FlipXY, Identity));
    assert_eq!(Rotate90CW.quad_corner_indices(), [3, 0, 1, 2]);
    assert_eq!(Rotate180.quad_corner_indices(), FlipXY.quad_corner_indices());
    assert_eq!(FlipX.quad_corner_indices(), [1, 0, 3, 2]);
    assert_eq!(FlipY.quad_corner_indices(), [3, 2, 1, 0]);
}

#[test]
fn shadow_diagnostics_use_predicate_implication_and_all_poses() {
    use NeighborCondition::*;
    let mut tile = RuleTileAsset::new(SpriteKey { guid: guid(2), slice_id: 0 }, "");
    for (slot, condition, symmetry) in [
        (1, NotThis, RuleSymmetry::Fixed),
        (1, Empty, RuleSymmetry::Fixed),
        (1, Empty, RuleSymmetry::Rotate90),
        (4, Specific { guid: guid(3), path: "assets/Old.tile.ron".into() }, RuleSymmetry::Fixed),
        (4, Specific { guid: guid(3), path: "assets/Moved.tile.ron".into() }, RuleSymmetry::Fixed),
        (4, MatchGroup("".into()), RuleSymmetry::Fixed),
    ] {
        tile.add_rule().unwrap();
        let rule = tile.rules.last_mut().unwrap();
        rule.neighbors[slot] = condition;
        rule.symmetry = symmetry;
    }
    let warnings = tile.shadowed_rules(guid(1));
    assert_eq!(warnings.iter().map(|warn| (warn.rule_id, warn.shadowing_rule_id)).collect::<Vec<_>>(), [(2, 1), (5, 4)]);
    tile.rules[0].symmetry = RuleSymmetry::Rotate90;
    assert!(tile.shadowed_rules(guid(1)).iter().any(|warn| warn.rule_id == 3 && warn.shadowing_rule_id == 1));
    tile.rules[0].enabled = false;
    assert!(tile.shadowed_rules(guid(1)).iter().all(|warn| warn.shadowing_rule_id != 1));
    tile.rules.insert(0, TilingRule::new(20));
    assert!(tile.shadowed_rules(guid(1)).iter().all(|warn| warn.shadowing_rule_id == 20));

    // A clockwise This -> NotThis transition is guaranteed between N and S.
    // No single pose of the first rule covers the second one by itself.
    let mut earlier = TilingRule::new(1);
    earlier.symmetry = RuleSymmetry::Rotate90;
    earlier.neighbors[1] = This;
    earlier.neighbors[4] = NotThis;
    let mut later = TilingRule::new(2);
    later.neighbors[1] = This;
    later.neighbors[6] = NotThis;
    tile.rules = vec![earlier, later];
    assert_eq!(tile.shadowed_rules(guid(1)), [RuleTileShadow { rule_index: 1, rule_id: 2, shadowing_rule_index: 0, shadowing_rule_id: 1 }]);
}

#[test]
fn author_defaults_and_validation_cover_ids_paths_tint_groups_and_limit() {
    let project = Project::new();
    let path = project.0.join(TILE);
    let sprite = ron::to_string(&guid(2)).unwrap();
    fs::write(&path, format!("(default_sprite_guid: {sprite}, next_rule_id: 2, rules: [(id: 1)])")).unwrap();
    let tile = RuleTileAsset::load(&path).unwrap();
    assert_eq!(tile.rules, [TilingRule::new(1)]);
    assert_eq!(tile.version, 1);
    assert_eq!(tile.tint, [1.0; 4]);
    assert_eq!(tile.default_sprite_key().slice_id, 0);
    fs::write(&path, format!("(version: 2, default_sprite_guid: {sprite})")).unwrap();
    assert!(matches!(RuleTileAsset::load(&path), Err(AssetError::UnsupportedRuleTileVersion(2))));

    let edits: [fn(&mut RuleTileAsset); 13] = [
        |value: &mut RuleTileAsset| value.tint[0] = f32::NAN,
        |value| value.tint[3] = f32::INFINITY,
        |value| value.tint[2] = -0.01,
        |value| value.default_sprite_guid = guid(0),
        |value| value.default_sprite_path = "assets/../sprite.png".into(),
        |value| value.match_group = "墙".repeat(65),
        |value| value.rules[0].id = 0,
        |value| value.next_rule_id = 1,
        |value| value.rules.push(value.rules[0].clone()),
        |value| value.rules[0].sprite_guid = Some(guid(0)),
        |value| value.rules[0].sprite_path = "C:/sprite.png".into(),
        |value| value.rules[0].neighbors[0] = NeighborCondition::Specific { guid: guid(0), path: String::new() },
        |value| value.rules[0].neighbors[0] = NeighborCondition::Specific { guid: guid(2), path: "assets/.secret".into() },
    ];
    for edit in edits {
        let mut invalid = tile.clone();
        edit(&mut invalid);
        assert!(invalid.validate().is_err(), "{invalid:?}");
    }
    let mut tile = tile;
    for expected in 2..=128 {
        assert_eq!(tile.add_rule().unwrap(), expected);
    }
    tile.validate().unwrap();
    assert!(tile.add_rule().is_err());
    tile.rules.remove(0);
    assert_eq!(tile.add_rule().unwrap(), 129);
    tile.rules.push(TilingRule::new(130));
    tile.next_rule_id = 131;
    assert!(tile.validate().is_err());
}

#[test]
fn create_update_and_move_preserve_identity_and_sidecar_bytes() {
    let project = Project::new();
    let mut tile = project.asset();
    tile.match_group = " Stone ".into();
    tile.default_sprite_path = "assets\\Old.png".into();
    let first = tile.create(&project.0, TILE).unwrap();
    assert_eq!(first.asset.default_sprite_path, SPRITE);
    assert_eq!(first.meta.importer, ImporterKind::RuleTile);
    assert_eq!(first.asset.match_group, "Stone");
    let sidecar = AssetMeta::sidecar_path(&first.path);
    let sidecar_bytes = format!("\u{feff}// Preserve the author note.\r\n{}\r\n", ron::to_string(&first.meta).unwrap()).into_bytes();
    fs::write(&sidecar, &sidecar_bytes).unwrap();
    let original_asset = fs::read(&first.path).unwrap();
    assert!(tile.create(&project.0, TILE).is_err());
    assert!(tile.update(&project.0, TILE, guid(7)).unwrap_err().to_string().contains("identity conflict"));
    assert_eq!(fs::read(&first.path).unwrap(), original_asset);

    let moved = "assets/Moved.ruletile.ron";
    project.move_pair(TILE, moved);
    let replacement = tile.create(&project.0, TILE).unwrap();
    assert_ne!(replacement.meta.guid, first.meta.guid);
    let mut index = TileAssetIndex::scan(&project.0).unwrap();
    let resolved = index.resolve_rule_tile(first.meta.guid, TILE).unwrap();
    assert!(resolved.stale_path_hint);
    assert_eq!(resolved.source.relative, moved);
    tile.tint = [0.5; 4];
    assert_eq!(tile.add_rule().unwrap(), 1);
    let updated = tile.update(&project.0, TILE, first.meta.guid).unwrap();
    assert_eq!(updated.relative, moved);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&updated.path)).unwrap(), sidecar_bytes);
    assert_eq!(fs::read(&replacement.path).unwrap(), original_asset);
    index.refresh().unwrap();
    let stored = &index.resolve_rule_tile(first.meta.guid, "").unwrap().source.asset;
    assert_eq!(stored.tint, [0.5; 4]);
    assert_eq!(stored.default_sprite_path, "assets/Old.png");
    assert_eq!(stored.rules[0].sprite_slice_id, 1);
}

#[test]
fn concurrent_create_leaves_a_single_complete_pair() {
    let project = Project::new();
    let tile = project.asset();
    let gate = std::sync::Barrier::new(2);
    let (left, right) = std::thread::scope(|scope| {
        let create = || { gate.wait(); tile.create(&project.0, TILE) };
        let left = scope.spawn(create);
        let right = scope.spawn(create);
        (left.join().unwrap(), right.join().unwrap())
    });
    assert_ne!(left.is_ok(), right.is_ok());
    let winner = left.or(right).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert_eq!(index.resolve_rule_tile(winner.meta.guid, TILE).unwrap().source.asset, winner.asset);
    assert_eq!(fs::read_dir(project.0.join("assets")).unwrap().count(), 4);
}

#[test]
fn mixed_index_checks_pair_integrity_and_global_guid_conflicts() {
    let project = Project::new();
    let tile = project.asset();
    let rule = tile.create(&project.0, TILE).unwrap();
    let static_tile = TileAsset::new(tile.default_sprite_key(), SPRITE).create(&project.0, "assets/Static.tile.ron").unwrap();
    let mut index = TileAssetIndex::scan(&project.0).unwrap();
    assert!(matches!(index.resolve_tile(rule.meta.guid, "").unwrap(), ResolvedTileAsset::Rule(_)));
    assert!(matches!(index.resolve_tile(static_tile.meta.guid, "").unwrap(), ResolvedTileAsset::Static(_)));
    assert_eq!((index.iter().count(), index.iter_rule_tiles().count()), (1, 1));
    let mismatched = AssetMeta { guid: rule.meta.guid, ..static_tile.meta.clone() };
    mismatched.write(&static_tile.path).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve_tile(rule.meta.guid, TILE).unwrap_err().to_string().contains("duplicate RuleTile GUID"));
    static_tile.meta.write(&static_tile.path).unwrap();

    let other = project.0.join("assets/Other.ron");
    let sidecar = AssetMeta { guid: rule.meta.guid, ..AssetMeta::for_path("assets/Other.ron", ImporterKind::Raw) };
    sidecar.write(&other).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve_rule_tile(rule.meta.guid, TILE).unwrap_err().to_string().contains("Other.ron"));
    fs::remove_file(AssetMeta::sidecar_path(&other)).unwrap();
    fs::remove_file(&rule.path).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve_rule_tile(rule.meta.guid, "").unwrap_err().to_string().contains("missing or non-regular RuleTile file"));
    assert_eq!(index.rule_tile_neighbor(Some(rule.meta.guid)), occupied(rule.meta.guid, ""));
    assert_eq!(index.rule_tile_neighbor(None), RuleTileNeighbor::Empty);
    fs::write(&rule.path, ron::to_string(&tile).unwrap()).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&rule.path)).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve_rule_tile(rule.meta.guid, TILE).unwrap_err().to_string().contains("missing or non-regular RuleTile sidecar"));
}

#[test]
fn dependency_preflight_checks_default_and_all_enabled_rules_with_exact_slice() {
    let project = Project::new();
    let mut tile = project.asset();
    tile.add_rule().unwrap();
    tile.add_rule().unwrap();
    tile.rules[0].sprite_slice_id = 2;
    tile.rules[1].sprite_slice_id = 99;
    tile.rules[1].enabled = false;
    let source = tile.create(&project.0, TILE).unwrap();
    project.move_pair(SPRITE, "assets/Moved.png");
    let mut tiles = TileAssetIndex::scan(&project.0).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let deps = tiles.validate_rule_tile_sprite_dependencies(&sprites).unwrap();
    assert_eq!(deps.iter().map(|item| (item.rule_id, item.sprite.slice_id, item.stale_sprite_path_hint)).collect::<Vec<_>>(), [(None, 1, true), (Some(1), 2, true)]);
    tile.rules[1].enabled = true;
    tile.update(&project.0, TILE, source.meta.guid).unwrap();
    tiles.refresh().unwrap();
    let error = tiles.validate_rule_tile_sprite_dependencies(&sprites).unwrap_err().to_string();
    assert!(error.contains(TILE) && error.contains("rule ID 2") && error.contains("missing slice ID 99"), "{error}");
    assert_eq!(tiles.resolve_rule_tile(source.meta.guid, TILE).unwrap().source.asset.evaluate(source.meta.guid, &[RuleTileNeighbor::Empty; 8]).sprite.slice_id, 2);
}
