use me_asset::{AssetMeta, RuleTileAsset, SpriteAssetIndex, TileAssetIndex, TileCollision};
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
    asset: RuleTileAsset,
    valid_outputs: HashSet<Option<u32>>,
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

#[derive(Default)]
pub(super) struct AssetChanges {
    pub(super) tiles: HashSet<AssetGuid>,
    pub(super) groups: HashSet<AssetGuid>,
}

impl CollisionAssets {
    pub(super) fn refresh(&mut self, project: Option<&Path>, dirty: bool) -> AssetChanges {
        let Some(project) = project else { return AssetChanges::default() };
        let now = Instant::now();
        if !dirty && self.last_poll.is_some_and(|last| now - last < Duration::from_millis(250)) {
            return AssetChanges::default();
        }
        self.last_poll = Some(now);
        if !dirty && !self.watched.iter().any(|(path, previous)| stamp(path) != *previous) {
            return AssetChanges::default();
        }
        let index = match TileAssetIndex::scan(project) {
            Ok(index) => Some(index),
            Err(error) => {
                tracing::warn!(project = %project.display(), %error, "Tilemap collision asset scan failed");
                None
            }
        };
        let solids: HashSet<_> = index.iter().flat_map(TileAssetIndex::iter)
            .filter(|source| source.asset.collision == TileCollision::SolidCell).map(|source| source.meta.guid).collect();
        let mut changed = AssetChanges { tiles: self.solids.symmetric_difference(&solids).copied().collect(), ..Default::default() };
        let mut groups = RuleTileGroups::new();
        let mut rules = HashMap::new();
        let mut watched = HashSet::new();
        let mut sources = index.iter().flat_map(TileAssetIndex::iter_rule_tiles).peekable();
        let sprites = sources.peek().and_then(|_| SpriteAssetIndex::scan(project).ok());
        let mut validation = RuleSpriteValidation::default();
        for source in sources {
            let guid = source.meta.guid;
            watched.insert(source.path.clone());
            let group = source.asset.match_group();
            if !group.is_empty() { groups.insert(guid, group.to_owned()); }
            let valid_outputs = source.asset.sprite_dependencies().filter_map(|output| {
                if !output.sprite_path.is_empty() { watched.insert(project.join(output.sprite_path)); }
                let sprites = sprites.as_ref()?;
                if let Ok(sprite) = sprites.resolve(Some(output.sprite.guid), output.sprite_path) {
                    watched.insert(sprite.path.clone());
                }
                validation.validate(output, sprites).ok().map(|_| output.rule_id)
            }).collect();
            rules.insert(guid, RuleCollision { asset: source.asset.clone(), valid_outputs });
        }
        changed.tiles.extend(self.rules.keys().chain(rules.keys()).filter(|guid| self.rules.get(guid) != rules.get(guid)).copied());
        changed.groups.extend(self.groups.keys().chain(groups.keys()).filter(|guid| self.groups.get(guid) != groups.get(guid)).copied());
        // Keep watching a temporarily missing rule or moved Sprite until it reappears.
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
        if let Some(rule) = self.rules.get(&tile.tile_guid)
            && self.index.as_ref().is_some_and(|index| index.resolve_rule_tile(tile.tile_guid, &tile.tile_path).is_ok())
        {
            let matched = match_rule_tile(&rule.asset, tile.tile_guid, cell, neighbors, &self.groups);
            return matched.collision == TileCollision::SolidCell && rule.valid_outputs.contains(&matched.rule_id);
        }
        self.solids.contains(&tile.tile_guid)
            && self.index.as_ref().is_some_and(|index| index.resolve(tile.tile_guid, &tile.tile_path).is_ok())
    }
}

type FileStamp = (SystemTime, u64);

fn stamp(path: &Path) -> Option<FileStamp> {
    let meta = path.metadata().ok()?;
    Some((meta.modified().ok()?, meta.len()))
}
