//! Published cell, render and document observations.

mod physics;

use super::*;
use me_asset::{AssetMeta, ImporterKind, RuleTileAsset, RuleTileVariantAsset, TileCollision};
use me_base::AssetGuid;
use me_ecs::tilemap::CellCoord;
use me_ui::{UiTree, WidgetKind};
use me_render::sprite_assets::SpriteSampling;
pub(super) use physics::PhysicsFrame;

pub(super) const WHITE: [u8; 4] = [255, 255, 255, 255];
pub(super) const BLUE: [u8; 4] = [0, 0, 255, 255];
pub(super) const GREEN: [u8; 4] = [0, 255, 0, 255];
pub(super) const PURPLE: [u8; 4] = [128, 0, 255, 255];
pub(super) const ORANGE: [u8; 4] = [255, 128, 0, 255];
pub(super) const CYAN: [u8; 4] = [0, 255, 255, 255];
pub(super) const RED: [u8; 4] = [255, 0, 0, 255];
pub(super) const YELLOW: [u8; 4] = [255, 255, 0, 255];
pub(super) const BLACK: [u8; 4] = [0, 0, 0, 255];

pub(super) type Expect = ([i32; 2], Option<u32>, [u8; 4], TileCollision);

impl Replay {
    pub(super) fn frame(&mut self, name: &str, expected: &[Expect], inspector: bool) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.frame_with_editor(name, expected, inspector, |_, _, _| {})
    }

    pub(super) fn frame_with_editor(&mut self, name: &str, expected: &[Expect], inspector: bool,
        inspect: impl FnOnce(&mut Self, &UiTree, &image::RgbaImage)) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        let generation = self.asset_revision();
        let probes: std::collections::BTreeSet<_> = [[-1, 0], [0, 0], [-1, 4], [0, 4], [4, 0], [32, 0], [33, 0]].into_iter()
            .chain(expected.iter().map(|(cell, ..)| *cell))
            .chain(self.driver.layer().chunks().flat_map(|(coord, chunk)| chunk.cells().map(move |(index, _)| {
                let cell = CellCoord::from_chunk_index(coord, index).expect("fixture cell in bounds");
                [cell.x, cell.y]
            }))).collect();
        let mut physics = match self.observe_physics(&probes.iter().copied().collect::<Vec<_>>()) {
            Ok(physics) => physics,
            Err(error) => {
                self.steps.push(json!({"checkpoint":name, "physics":{"status":"missing_evidence","error":error.to_string()}}));
                return Err(error);
            }
        };
        let (image, stats) = self.driver.capture(2, &format!("{name}-game"))?;
        let cells: Vec<_> = probes.into_iter().map(|cell| {
            let mut sample = self.cell(cell);
            let solid = sample["collision"] == "SolidCell";
            let (computed, published) = physics.check_cell(cell, solid);
            sample["physical_solid"] = json!({"computed":computed,"published":published});
            sample
        }).collect();
        let chunks = self.chunks();
        let (labels, editor_hash) = if inspector {
            let tree = self.driver.editor.tree();
            let path = self.driver.output.join(format!("{name}-editor.png"));
            let image = self.driver.editor.capture_tree(&tree, None, &path)?;
            assert_eq!([image.width(), image.height()], WINDOW, "{name}: incorrect whole-window capture size");
            inspect(self, &tree, &image);
            (view_labels(&tree), Some(hash(&path)?))
        } else { (Vec::new(), None) };
        assert_eq!(self.asset_revision(), generation, "{name}: Game and Editor captured different publication generations");
        self.steps.push(json!({"checkpoint":name, "game_png":format!("{name}-game.png"), "editor_png":inspector.then(|| format!("{name}-editor.png")), "editor_blake3":editor_hash,
            "asset_index_generation":generation, "scene_history":self.driver.history(), "chunks":chunks,
            "collision_chunks":physics.receipt()["chunks"], "physics":physics.receipt(), "cells":cells, "inspector_labels":labels,
            "uploaded_chunks":stats.uploaded_chunks, "visible_chunks":stats.visible_chunks, "quads":stats.quads,
            "pixels":expected.iter().map(|(cell, _, _, _)| json!({"cell":cell, "point":center(*cell), "rgba":pixel(&image, center(*cell))})).collect::<Vec<_>>() }));
        physics.validate(name)?;
        self.physics = Some(physics);
        for &(cell, id, color, collision) in expected {
            assert_eq!(pixel(&image, center(cell)), color, "{name} cell {cell:?} pixel");
            let sample = self.cell(cell);
            assert_eq!(sample["rule_id"], id.map_or(Value::Null, |id| json!(id)), "{name} cell {cell:?} rule");
            if sample["actual_guid"].is_string() {
                assert_eq!(sample["collision"], format!("{collision:?}"), "{name} cell {cell:?} collision");
            } else {
                assert_eq!(color, BLACK, "{name} cell {cell:?} is unexpectedly empty");
            }
            let solid = collision == TileCollision::SolidCell;
            assert_eq!(self.physics_frame().cell(cell), Some((solid, solid)), "{name} cell {cell:?} physical coverage");
        }
        Ok(image)
    }

    pub(super) fn cell(&mut self, [x, y]: [i32; 2]) -> Value {
        let point = CellCoord::new(x, y);
        let coord = [x.div_euclid(16), y.div_euclid(16)];
        let editor = &mut self.driver.editor;
        let layer = editor.entity("WallLayer");
        let map = editor.app.world.get::<me_ecs::tilemap::Tilemap>(layer).expect("fixture Tilemap");
        let Some(reference) = map.tile_at(point) else { return json!({"cell":[x,y], "chunk":coord}); };
        let assets = &editor.compositor.canvas.tiles;
        let resolved = assets.resolve_cell(point, |cell| map.tile_at(cell)).expect("occupied cell resolves");
        assert_eq!(resolved.actual_guid, reference.tile_guid);
        let matched = resolved.matched;
        let sprite_key = |sprite: me_asset::SpriteKey| json!({"guid":sprite.guid.to_string(), "slice_id":sprite.slice_id});
        let sampling = resolved.sampling().map(|sampling| match sampling {
            SpriteSampling::Atlas(_) => "Atlas",
            SpriteSampling::Source { .. } => "Source Sprite",
            SpriteSampling::SourceFallback { .. } => "Source Sprite fallback",
        });
        json!({"cell":[x,y], "chunk":coord, "chunk_revision":map.chunk(coord).map(|chunk| chunk.revision()),
            "actual_guid":resolved.actual_guid.to_string(), "actual_path":reference.tile_path, "family_guid":resolved.family_guid.to_string(),
            "base_guid":resolved.base.map(|base| base.0.to_string()), "base_path":resolved.base.map(|base| &base.1),
            "rule_id":matched.and_then(|matched| matched.rule_id), "rule_index":matched.and_then(|matched| matched.rule_index),
            "matched_transform":matched.map(|matched| format!("{:?}", matched.matched_transform)), "output_transform":format!("{:?}", resolved.transform()),
            "base_sprite":resolved.base_sprite().map(sprite_key), "override":resolved.override_slot.map(|slot| sprite_key(slot.sprite)),
            "sprite":resolved.sprite().map(sprite_key), "sampling":sampling, "sampling_detail":resolved.sampling().map(|mode| format!("{mode:?}")),
            "sampling_binding":resolved.sampling(),
            "binding_generation":resolved.sample().map(|sample| sample.gpu.generation), "collision":resolved.rule_collision().map(|collision| format!("{collision:?}")),
            "status":format!("{:?}",resolved.status), "reason":resolved.reason()})
    }

    pub(super) fn chunks(&mut self) -> [u64; 3] {
        let map = self.driver.layer();
        [[-1, 0], [0, 0], [2, 0]].map(|coord| map.chunk(coord).map_or(0, |chunk| chunk.revision()))
    }

    pub(super) fn physics_frame(&self) -> &PhysicsFrame { self.physics.as_ref().expect("capture a fixed-step observation first") }

    pub(super) fn labels(&mut self) -> Vec<(String, String)> {
        view_labels(&self.driver.editor.tree())
    }

    pub(super) fn attest_base(&mut self, ids: &[u32], asset_depth: [usize; 2]) -> VerifyResult {
        let asset = RuleTileAsset::load(&self.driver.root().join(BASE))?;
        let rule_ids = asset.rules.iter().map(|rule| rule.id).collect::<Vec<_>>();
        self.steps.push(json!({"disk":BASE, "rule_ids":rule_ids, "next_rule_id":asset.next_rule_id, "asset_history_from_input":[asset_depth[0],asset_depth[1]],
            "asset_index_generation":self.asset_revision(), "scene_history":self.driver.history()}));
        assert_eq!(rule_ids, ids, "published rule IDs");
        Ok(())
    }

    pub(super) fn attest_variant(&mut self, expected: &RuleTileVariantAsset, meta: &[u8], asset_depth: [usize; 2]) -> VerifyResult {
        let path = self.driver.root().join(VARIANT);
        let actual = RuleTileVariantAsset::load(&path)?;
        let sidecar = AssetMeta::read(&path, VARIANT, ImporterKind::RuleTileVariant)?;
        self.steps.push(json!({"disk":VARIANT, "asset":actual, "sidecar_guid":sidecar.guid.to_string(), "asset_history_from_input":asset_depth,
            "asset_index_generation":self.asset_revision(), "scene_history":self.driver.history()}));
        assert_eq!(&actual, expected);
        assert_eq!(fs::read(AssetMeta::sidecar_path(&path))?, meta, "variant sidecar bytes changed");
        Ok(())
    }

    pub(super) fn guid(&self, relative: &str, kind: ImporterKind) -> Result<AssetGuid, Box<dyn std::error::Error>> {
        self.driver.guid(relative, kind)
    }
}

pub(super) fn view_labels(tree: &UiTree) -> Vec<(String, String)> {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("RuleTileVariant") || node.name.starts_with("SceneCell::") || text.contains("Scene Cell") => Some((node.name.clone(), text.clone())),
        _ => None,
    }).collect()
}

pub(super) fn center([x, y]: [i32; 2]) -> [u32; 2] { [(160 + 16 * x) as u32, (96 - 16 * y) as u32] }

pub(super) fn pixel(image: &image::RgbaImage, [x, y]: [u32; 2]) -> [u8; 4] { image.get_pixel(x, y).0 }
