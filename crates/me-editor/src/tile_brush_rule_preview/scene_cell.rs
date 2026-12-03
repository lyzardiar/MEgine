//! Inspector and probe readout from the published TileAssets snapshot.

use super::pose;
use crate::{canvas_binding_ui::wrapped_label, state::EditorState, theme_ext::pk};
use me_asset::{RuleTileMatch, SpriteKey, TileCollision};
use me_ecs::tilemap::{CellCoord, TileRef, Tilemap};
use me_render::{sprite_assets::SpriteSampling, tile_assets::{ResolvedTileCell, TileAssetState, TileAssets, TileCellStatus}, tilemap::TileAssetRef};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SceneCellDiagnostic {
    pub cell: CellCoord,
    pub actual: TileAssetRef,
    pub base: Option<TileAssetRef>,
    pub matched: Option<RuleTileMatch>,
    pub base_sprite_path: Option<String>,
    pub override_sprite: Option<(SpriteKey, String)>,
    pub final_sprite: Option<SpriteKey>,
    pub sampling: Option<SpriteSampling>,
    pub collision: Option<TileCollision>,
    pub status: TileCellStatus,
    pub reason: Option<String>,
    base_ready: bool,
    override_ready: bool,
}

pub(crate) fn scene_cell(assets: &TileAssets, map: &Tilemap, cell: CellCoord) -> Option<SceneCellDiagnostic> {
    let tile = map.tile_at(cell)?;
    let resolved = assets.resolve_cell(cell, |neighbor| map.tile_at(neighbor))?;
    if matches!(resolved.status, TileCellStatus::Static | TileCellStatus::MissingAsset) { return None; }
    let rule = assets.rule_state(&(tile.tile_guid, tile.tile_path.clone()));
    let rule_index = resolved.matched.and_then(|matched| matched.rule_index);
    let base_sprite_path = rule.and_then(|rule| rule.asset.sprite_reference(rule_index)).map(|output| output.sprite_path);
    let base_ready = rule.zip(resolved.matched).is_some_and(|(rule, matched)| matches!(rule.outputs.get(&matched.rule_id), Some(TileAssetState::Ready(_))));
    Some(SceneCellDiagnostic::from_resolved(cell, tile, resolved, base_sprite_path, base_ready))
}

impl SceneCellDiagnostic {
    fn from_resolved(cell: CellCoord, tile: &TileRef, resolved: ResolvedTileCell<'_>, base_sprite_path: Option<&str>, base_ready: bool) -> Self {
        let reason = resolved.reason().filter(|_| {
            !matches!(resolved.sampling(), Some(SpriteSampling::SourceFallback { .. })) || resolved.status == TileCellStatus::OverrideFallback
        });
        Self {
            cell, actual: (resolved.actual_guid, tile.tile_path.clone()), base: resolved.base.cloned(), matched: resolved.matched,
            base_sprite_path: base_sprite_path.map(str::to_owned), override_sprite: resolved.override_slot.map(|slot| (slot.sprite, slot.path.clone())),
            final_sprite: resolved.sprite(), sampling: resolved.sampling().cloned(), collision: resolved.rule_collision(), status: resolved.status,
            reason: reason.map(str::to_owned), base_ready,
            override_ready: resolved.override_slot.is_some_and(|slot| matches!(slot.output(), Some(TileAssetState::Ready(_)))),
        }
    }

    pub(crate) fn title(&self) -> String { format!("Scene Cell ({},{})", self.cell.x, self.cell.y) }

    fn output_label(&self) -> &'static str {
        match self.status {
            TileCellStatus::Base => "From base",
            TileCellStatus::Override => "From override",
            TileCellStatus::OverrideFallback => "Fallback · Base Sprite",
            TileCellStatus::InvalidBaseSprite => "Invalid base sprite",
            TileCellStatus::MissingBase => "Missing base",
            TileCellStatus::InvalidVariant => "Invalid variant",
            TileCellStatus::Static | TileCellStatus::MissingAsset => "Placeholder",
        }
    }

    fn sampling_label(&self) -> String {
        match &self.sampling {
            Some(SpriteSampling::Source { path }) => format!("Source Sprite · {path}"),
            Some(SpriteSampling::Atlas(atlas)) => format!("Atlas · {} · Page {} · {}", atlas.guid, atlas.page, atlas.generation),
            Some(SpriteSampling::SourceFallback { path, atlas, reason }) => {
                format!("Source Sprite fallback · {path} · Atlas {} · Page {} · {} · {reason}", atlas.guid, atlas.page, atlas.generation)
            }
            None => "Placeholder".into(),
        }
    }
}

pub(crate) fn build_scene_cell(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, cell: &SceneCellDiagnostic, width: f32) {
    let width = (width - 32.0).max(1.0);
    let title = cell.title();
    wrapped_label(tree, parent, "SceneCell::title", &title, pk::HI, width);
    let base = cell.base.as_ref().map_or_else(|| "—".into(), |(guid, path)| format!("{guid} · {path}"));
    let rule = cell.matched.map_or_else(|| "—".into(), |matched| matched.rule_id.map_or_else(|| "Default".into(), |id| format!("Rule ID {id}")));
    wrapped_label(tree, parent, "SceneCell::base", &format!("Base · {base}"), pk::MUTED, width);
    wrapped_label(tree, parent, "SceneCell::rule", &format!("Rule · {rule}"), pk::MUTED, width);
    let base = cell.matched.map(|matched| (matched.sprite, cell.base_sprite_path.as_deref().unwrap_or("")));
    let cover = cell.override_sprite.as_ref().map(|(key, path)| (*key, path.as_str()));
    let final_sprite = cell.final_sprite.map(|key| (key, ""));
    for (id, label, sprite, thumb) in [
        ("base_sprite", "Base Sprite", base, cell.base_ready),
        ("override", "Override", cover, cell.override_ready),
        ("final", "Final Sprite", final_sprite, cell.final_sprite.is_some()),
    ] {
        let empty = match id {
            "override" if cell.matched.is_some() => "Inherited",
            "final" => "Placeholder",
            _ => "—",
        };
        let value = sprite.map_or_else(|| empty.into(), |(key, path)| {
            let path = if path.is_empty() { String::new() } else { format!(" · {path}") };
            let error = if id == "override" && !thumb { "Missing override · " } else { "" };
            format!("{error}{} #{}{path}", key.guid, key.slice_id)
        });
        let view_id = sprite.filter(|_| thumb).and_then(|(key, _)| crate::timeline_2d_panel::thumbnail_id(state, key.guid, key.slice_id));
        let placeholder = id == "final" && sprite.is_none();
        let (text, line_width) = if view_id.is_some() || placeholder {
            let row = tree.spawn(format!("SceneCell::{id}::row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 6.0, ..Default::default() });
            tree.add_child(parent, row);
            let kind = view_id.map_or(WidgetKind::Panel, |view_id| WidgetKind::ViewportSlot { view_id, title: label.into() });
            let fill_color = if placeholder { [1.0, 0.0, 1.0, 1.0] } else { pk::INPUT };
            let preview = tree.spawn(format!("SceneCell::{id}::{}", if placeholder { "placeholder" } else { "thumbnail" }), kind, UiStyle {
                width: Some(16.0), height: Some(16.0), fill_color, ..Default::default()
            });
            tree.add_child(row, preview);
            let line_width = (width - 22.0).max(1.0);
            let text = tree.spawn(format!("SceneCell::{id}::text"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(line_width), ..Default::default() });
            tree.add_child(row, text);
            (text, line_width)
        } else { (parent, width) };
        wrapped_label(tree, text, &format!("SceneCell::{id}"), &format!("{label} · {value}"), pk::MUTED, line_width);
    }
    let color = if matches!(cell.status, TileCellStatus::Base | TileCellStatus::Override) { pk::MUTED } else { pk::WARN };
    wrapped_label(tree, parent, "SceneCell::output", cell.output_label(), color, width);
    if let Some(reason) = &cell.reason { wrapped_label(tree, parent, "SceneCell::reason", reason, pk::WARN, width); }
    wrapped_label(tree, parent, "SceneCell::sampling", &cell.sampling_label(), pk::MUTED, width);
    wrapped_label(tree, parent, "SceneCell::actual", &format!("Actual · {} · {}", cell.actual.0, cell.actual.1), pk::MUTED, width);
    if let Some(matched) = cell.matched {
        wrapped_label(tree, parent, "SceneCell::match_pose", &format!("Match Pose · {}", pose(matched.matched_transform)), pk::MUTED, width);
        wrapped_label(tree, parent, "SceneCell::output_pose", &format!("Output Pose · {}", pose(matched.transform)), pk::MUTED, width);
    }
    let collision = match cell.collision { Some(TileCollision::SolidCell) => "SolidCell", Some(TileCollision::None) => "None", None => "—" };
    wrapped_label(tree, parent, "SceneCell::collision", &format!("Collision · {collision}"), pk::MUTED, width);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::QuadTransform2D;
    use me_base::AssetGuid;
    use me_render::{SpriteTexture, sprite_assets::AtlasSample, tile_assets::{ReadyTile, RuleTileOverride, RuleTileOverrideState, TileGpuBinding}};
    use std::sync::Arc;

    #[test]
    fn rule_tile_variant_scene_diagnostic_separates_output_and_sampling_fallbacks() {
        let tile = TileRef { tile_guid: AssetGuid([1; 16]), tile_path: "assets/VeryLongVariantNameForReadout.ruletilevariant.ron".into() };
        let base = (AssetGuid([2; 16]), "assets/VeryLongGroundNameForReadout.ruletile.ron".into());
        let base_sprite = SpriteKey { guid: AssetGuid([3; 16]), slice_id: 7 };
        let override_sprite = SpriteKey { guid: AssetGuid([4; 16]), slice_id: 21 };
        let matched = RuleTileMatch { rule_id: Some(10), rule_index: Some(0), sprite: base_sprite, collision: TileCollision::SolidCell,
            matched_transform: QuadTransform2D::Rotate90CW, transform: QuadTransform2D::Identity };
        let sample = TileAssetState::Ready(Arc::new(ReadyTile {
            source_size_px: [1, 1], tile_path: tile.tile_path.clone(), sprite: base_sprite, tint: [1.0; 4], normal: None,
            texture: SpriteTexture { texture: 1, texture_size: [1; 2], rect_px: [0, 0, 1, 1], pixels_per_unit: 1.0,
                pivot: [0.5; 2], border: [0.0; 4], filter: me_gpu::QuadFilter::Nearest },
            gpu: TileGpuBinding { slot: 1, binding_page: 0, generation: 1 },
            sampling: SpriteSampling::SourceFallback { path: "assets/VeryLongSourceNameForReadout.png".into(),
                atlas: AtlasSample { guid: AssetGuid([5; 16]), generation: "published-generation".into(), content_key: "hash".into(), page: 3 }, reason: "Atlas page missing".into() },
        }));
        let bad = RuleTileOverride { sprite: override_sprite, path: "assets/Override.png".into(), state: RuleTileOverrideState::Active(TileAssetState::Missing {
            sprite: Some(override_sprite), reason: "Slice 21 missing".into(),
        }) };
        let resolved = ResolvedTileCell { actual_guid: tile.tile_guid, family_guid: base.0, base: Some(&base), matched: Some(matched),
            state: Some(&sample), status: TileCellStatus::OverrideFallback, override_slot: Some(&bad) };
        let coord = CellCoord::new(-1, 0);
        let cell = SceneCellDiagnostic::from_resolved(coord, &tile, resolved, Some("assets/Ground.png"), true);
        assert_eq!(cell.title(), "Scene Cell (-1,0)");
        assert_eq!((cell.actual.0, cell.base.as_ref().unwrap().0), (tile.tile_guid, base.0));
        assert_eq!((cell.matched, cell.final_sprite, cell.collision), (Some(matched), Some(base_sprite), Some(TileCollision::SolidCell)));
        assert_eq!(cell.override_sprite.as_ref().unwrap().0, override_sprite);
        assert_eq!(cell.output_label(), "Fallback · Base Sprite");
        assert_eq!(cell.reason.as_deref(), Some("Slice 21 missing"));
        assert!(cell.sampling_label().contains("Source Sprite fallback"));
        assert!(cell.sampling_label().contains("Page 3 · published-generation · Atlas page missing"));

        let missing = TileAssetState::Missing { sprite: Some(base_sprite), reason: "Base slice missing".into() };
        let broken = SceneCellDiagnostic::from_resolved(coord, &tile, ResolvedTileCell { state: Some(&missing), status: TileCellStatus::InvalidBaseSprite, ..resolved }, Some("assets/Ground.png"), false);
        assert_eq!((broken.final_sprite, broken.collision), (None, Some(TileCollision::None)));
        let mut tree = UiTree::new();
        let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(200.0), direction: FlexDir::Column, ..Default::default() });
        tree.set_root(root);
        build_scene_cell(&mut tree, &EditorState::default(), root, &broken, 200.0);
        tree.compute_layout(200.0, 640.0);
        assert!(tree.iter().any(|(_, node)| node.name == "SceneCell::actual::line_1"));
        assert!(tree.iter().any(|(_, node)| node.name == "SceneCell::final::placeholder" && node.style.fill_color == [1.0, 0.0, 1.0, 1.0]));
        for (_, node) in tree.iter() {
            if let WidgetKind::Label { text, font_size } = &node.kind {
                assert!(crate::kit::measure(text, *font_size, me_ui::FontKind::Sans) <= 168.0, "unwrapped Scene Cell label: {text}");
            }
        }
    }
}
