use me_asset::{AssetMeta, NeighborCondition, ResolvedTileAsset, RuleTileAsset, RuleSymmetry, SpriteAssetIndex, TileAssetIndex, TileCollision};
use me_base::AssetGuid;
use me_ecs::tilemap::{CellCoord, TileRef};
use me_render::tile_assets::{RuleSpriteValidation, RuleTileGroups, match_rule_tile};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[derive(PartialEq)]
struct RuleCollision {
    default_collision: TileCollision,
    rules: Vec<CollisionRule>,
    valid_outputs: HashSet<Option<u32>>,
}

#[derive(PartialEq)]
struct CollisionRule {
    id: u32,
    neighbors: [NeighborCondition; 8],
    symmetry: RuleSymmetry,
    collision: TileCollision,
}

impl RuleCollision {
    fn new(asset: &RuleTileAsset, valid_outputs: HashSet<Option<u32>>) -> Self {
        // The matcher still uses the original rules. This projection only decides when to rerun it.
        let rules = asset.rules.iter().filter(|rule| rule.enabled).map(|rule| CollisionRule {
            id: rule.id,
            neighbors: std::array::from_fn(|index| match &rule.neighbors[index] {
                NeighborCondition::Specific { guid, .. } => NeighborCondition::Specific { guid: *guid, path: String::new() },
                NeighborCondition::MatchGroup(group) => NeighborCondition::MatchGroup(group.trim().to_owned()),
                condition => condition.clone(),
            }),
            symmetry: rule.symmetry,
            collision: rule.collision_override.unwrap_or(asset.default_collision),
        }).collect();
        Self { default_collision: asset.default_collision, rules, valid_outputs }
    }
}

#[derive(Default)]
pub(super) struct CollisionAssets {
    index: Option<TileAssetIndex>,
    solids: HashSet<AssetGuid>,
    rules: HashMap<AssetGuid, RuleCollision>,
    groups: RuleTileGroups,
    watched: HashMap<PathBuf, Option<FileStamp>>,
    last_poll: Option<Instant>,
}

impl CollisionAssets {
    pub(super) fn refresh(&mut self, project: Option<&Path>, dirty: bool) -> HashSet<AssetGuid> {
        let Some(project) = project else { return HashSet::new() };
        let now = Instant::now();
        if !dirty && self.last_poll.is_some_and(|last| now - last < Duration::from_millis(250)) {
            return HashSet::new();
        }
        self.last_poll = Some(now);
        if !dirty && !self.watched.iter().any(|(path, previous)| stamp(path) != *previous) {
            return HashSet::new();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let snapshot = match me_asset::ProjectFileSnapshot::scan(project) {
            Ok(snapshot) => Some(snapshot),
            Err(error) => {
                tracing::warn!(project = %project.display(), %error, "Tilemap collision asset scan failed");
                None
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let index = snapshot.as_ref().map(TileAssetIndex::from_snapshot);
        #[cfg(target_arch = "wasm32")]
        let index = match TileAssetIndex::scan(project) {
            Ok(index) => Some(index),
            Err(error) => {
                tracing::warn!(project = %project.display(), %error, "Tilemap collision asset scan failed");
                None
            }
        };
        let solids: HashSet<_> = index.iter().flat_map(TileAssetIndex::iter)
            .filter(|source| source.asset.collision == TileCollision::SolidCell).map(|source| source.meta.guid).collect();
        let groups = index.as_ref().map_or_else(RuleTileGroups::new, RuleTileGroups::from_index);
        let mut rules = HashMap::new();
        let mut watched = HashSet::new();
        let mut sources = index.iter().flat_map(TileAssetIndex::iter_rule_tiles).peekable();
        #[cfg(not(target_arch = "wasm32"))]
        let sprites = sources
            .peek()
            .and_then(|_| snapshot.as_ref().and_then(|snap| SpriteAssetIndex::from_snapshot(snap).ok()));
        #[cfg(target_arch = "wasm32")]
        let sprites = sources.peek().and_then(|_| SpriteAssetIndex::scan(project).ok());
        let mut validation = RuleSpriteValidation::default();
        for source in sources {
            let guid = source.meta.guid;
            watched.insert(source.path.clone());
            let valid_outputs = source.asset.sprite_dependencies().filter_map(|output| {
                if !output.sprite_path.is_empty() { watched.insert(project.join(output.sprite_path)); }
                let sprites = sprites.as_ref()?;
                if let Ok(sprite) = sprites.resolve(Some(output.sprite.guid), output.sprite_path) {
                    watched.insert(sprite.path.clone());
                }
                validation.validate(output, sprites).ok().map(|_| output.rule_id)
            }).collect();
            rules.insert(guid, RuleCollision::new(&source.asset, valid_outputs));
        }
        let changed_rules: HashSet<_> = self.rules.keys().chain(rules.keys()).filter(|guid| self.rules.get(guid) != rules.get(guid)).copied().collect();
        let mut changed: HashSet<_> = self.solids.symmetric_difference(&solids).copied().collect();
        if let Some(index) = &index {
            for source in index.iter_rule_tile_variants() {
                watched.insert(source.path.clone());
                if !source.asset.base.path.is_empty() { watched.insert(project.join(&source.asset.base.path)); }
                let guid = source.meta.guid;
                let family = groups.family(guid);
                if changed_rules.contains(&family) { changed.insert(guid); }
            }
        }
        changed.extend(changed_rules);
        changed.extend(self.groups.changed_guids(&groups));
        // Keep watching temporarily missing assets and old paths until their references recover.
        self.watched.retain(|path, _| path.starts_with(project));
        for path in watched.into_iter().flat_map(|path| [AssetMeta::sidecar_path(&path), path]) {
            self.watched.entry(path).or_default();
        }
        for (path, previous) in &mut self.watched { *previous = stamp(path); }
        self.index = index;
        self.solids = solids;
        self.rules = rules;
        self.groups = groups;
        changed
    }

    pub(super) fn solid_at(&self, tile: &TileRef, cell: CellCoord, neighbors: impl FnMut(CellCoord) -> Option<AssetGuid>) -> bool {
        let Some(resolved) = self.index.as_ref().and_then(|index| index.resolve_tile(tile.tile_guid, &tile.tile_path).ok()) else { return false };
        let base = match resolved {
            ResolvedTileAsset::Static(tile) => return tile.source.asset.collision == TileCollision::SolidCell,
            ResolvedTileAsset::Rule(tile) => tile.source,
            ResolvedTileAsset::Variant(tile) => tile.base.source,
        };
        let matched = match_rule_tile(&base.asset, tile.tile_guid, cell, neighbors, &self.groups);
        matched.collision == TileCollision::SolidCell && self.rules[&base.meta.guid].valid_outputs.contains(&matched.rule_id)
    }
}

type FileStamp = (SystemTime, u64);

fn stamp(path: &Path) -> Option<FileStamp> {
    let meta = path.metadata().ok()?;
    Some((meta.modified().ok()?, meta.len()))
}
