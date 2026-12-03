//! Route RV-02, RV-03 and RV-06 through Editor commands and inputs.

use super::{observations::*, *};
use crate::state::OpenMenu;
use me_asset::{AssetMeta, ImporterKind, RuleTileAsset, RuleTileOverrideSprite, RuleTileVariantAsset, SpriteKey, TileCollision::{None as Empty, SolidCell}};
use me_ecs::tilemap::CellCoord;

const APPLY: &str = "RuleTileVariantApplyBtn";
const REVERT: &str = "RuleTileVariantRevertBtn";
const CHANGE: &str = "RuleTileVariantChangeBaseBtn";
const CONFIRM: &str = "RuleTileVariantConfirmBaseBtn";
const CHOOSE10: &str = "RuleTileVariantChooseSprite_10";
const CHOOSE_DEFAULT: &str = "RuleTileVariantChooseSprite_Default";
const CLEAR10: &str = "RuleTileVariantClearOverride_10";
const PREVIEW10: &str = "RuleTileVariantPreview_10";
const CLEAR_DEFAULT: &str = "RuleTileVariantClearOverride_Default";
const LOCATE10: &str = "RuleTileVariantLocateSprite_10";
const LOCATE_DEFAULT: &str = "RuleTileVariantLocateSprite_Default";
const LOCATE_BASE: &str = "RuleTileVariantLocateBaseBtn";
const CREATE_BASE: &str = "RuleTileCreateVariantBasePick";
const MOVED_BASE: &str = "assets/Tiles/A-moved.ruletile.ron";

const INITIAL: [Expect; 5] = [
    ([-1, 0], Some(10), BLUE, SolidCell), ([0, 0], Some(10), ORANGE, SolidCell),
    ([-1, 4], Some(10), ORANGE, SolidCell), ([0, 4], Some(10), BLUE, SolidCell), ([4, 0], None, PURPLE, Empty),
];
const REORDERED: [Expect; 4] = [
    ([-1, 0], Some(20), GREEN, Empty), ([0, 0], Some(10), ORANGE, SolidCell),
    ([-1, 4], Some(20), CYAN, Empty), ([0, 4], Some(10), BLUE, SolidCell),
];
const DELETED: [Expect; 4] = [
    REORDERED[0], ([0, 0], None, PURPLE, Empty), REORDERED[2], ([0, 4], None, RED, Empty),
];
const CREATED: [Expect; 4] = [
    REORDERED[0], ([0, 0], Some(31), BLUE, SolidCell), REORDERED[2], ([0, 4], Some(31), BLUE, SolidCell),
];

impl Replay {
    pub(super) fn rule_ids(&mut self) -> VerifyResult {
        self.inspect_asset(VARIANT);
        self.narrow()?;
        let initial = self.frame("initial", &INITIAL, true)?;
        let history = self.driver.history();
        let variant_bytes = fs::read(self.driver.root().join(VARIANT))?;
        let base_path = self.driver.root().join(BASE);
        let base_meta = fs::read(AssetMeta::sidecar_path(&base_path))?;
        self.inspect_asset(BASE);
        let initial_rules = RuleTileAsset::load(&base_path)?;

        self.inspector_click("RuleUp_1");
        self.publish("RuleTileApplyBtn");
        self.attest_base(&[20, 10], [1, 0])?;
        self.inspect_asset(VARIANT);
        self.reveal("RuleTileVariant::slot_10::title");
        self.frame("reordered", &REORDERED, true)?;

        self.inspect_asset(BASE);
        self.inspector_click("RuleDel_1");
        self.publish("RuleTileApplyBtn");
        self.attest_base(&[20], [2, 0])?;
        self.inspect_asset(VARIANT);
        self.dormant_10();
        self.reveal("RuleTileVariant::slot_10::title");
        self.frame("deleted", &DELETED, true)?;

        self.inspect_asset(BASE);
        self.inspector_click("RuleTileAddRuleBtn");
        self.inspector_click("RuleCell_1_1");
        self.inspector_click("RuleCenter_1");
        self.inspector_click("RuleCollisionPick_1");
        self.click("CanvasPick_RuleCollisionPick_1_2");
        let source = self.driver.root().join(SHEET);
        let index = self.driver.editor.state.asset_index.iter().position(|entry| entry.path == source).expect("fixture Sprite indexed");
        self.inspector_click("RuleSlicePick_1");
        self.click(&format!("CanvasPick_RuleSlicePick_1_{index}-2"));
        assert_eq!(crate::rule_tile_actions::draft(&self.driver.editor.state).expect("base RuleTile draft").author.rules[1],
            me_asset::TilingRule { id:31, ..initial_rules.rules[0].clone() }, "rule 31 must match old rule 10's authored fields");
        self.publish("RuleTileApplyBtn");
        self.attest_base(&[20, 31], [7, 0])?;
        self.inspect_asset(VARIANT);
        self.dormant_10();
        self.reveal("RuleTileVariant::slot_10::title");
        self.frame("created31", &CREATED, true)?;

        self.inspect_asset(BASE);
        self.control_key(KeyCode::Digit3);
        // The base editor records the four configuration changes and the insertion separately.
        for remaining in (3..=6).rev() {
            self.undo_base(&[20, 31], [remaining, 7-remaining])?;
        }
        self.undo_base(&[20], [2, 5])?;
        self.frame("undo-create31", &DELETED, false)?;
        self.undo_base(&[20, 10], [1, 6])?;
        self.inspect_asset(VARIANT);
        self.reveal("RuleTileVariant::slot_10::title");
        self.frame("restored10", &REORDERED, true)?;

        self.inspect_asset(BASE);
        self.control_key(KeyCode::Digit3);
        self.undo_base(&[10, 20], [0, 7])?;
        assert_eq!(RuleTileAsset::load(&base_path)?.rules, initial_rules.rules);
        assert_eq!(RuleTileAsset::load(&base_path)?.next_rule_id, 32, "Undo must reserve allocated ID 31");
        assert_eq!(fs::read(AssetMeta::sidecar_path(&base_path))?, base_meta);
        assert_eq!(fs::read(self.driver.root().join(VARIANT))?, variant_bytes, "base edits rewrote variant");
        assert_eq!(self.driver.history(), history, "asset Undo used Scene history");
        assert!(self.frame("undo-reorder", &INITIAL, false)? == initial, "Undo reorder changed the baseline frame");
        self.exhausted_asset_history(KeyCode::KeyZ);
        Ok(())
    }

    fn undo_base(&mut self, ids: &[u32], depth: [usize; 2]) -> VerifyResult {
        assert_eq!(self.driver.editor.state.focus_panel, crate::state::FocusPanel::Inspector, "base asset Undo must start in Inspector");
        let published = self.asset_revision();
        self.control_key(KeyCode::KeyZ);
        assert!(self.asset_revision() > published, "base asset Undo did not publish");
        self.attest_base(ids, depth)
    }

    pub(super) fn palette_seam(&mut self) -> VerifyResult {
        let before_img = self.frame("initial", &INITIAL, false)?;
        let v = self.guid(VARIANT, ImporterKind::RuleTileVariant)?;
        let v2 = self.guid(V2, ImporterKind::RuleTileVariant)?;
        self.driver.palette_target();
        self.palette_search("V2");
        self.click(&format!("TilePaletteTile_{v2}"));
        let brush = self.driver.editor.state.tile_brush.tile().expect("selected Palette brush");
        assert_eq!((brush.tile_guid, brush.tile_path.as_str()), (v2, V2));
        self.click("TilePalettePaint");
        let sheet = self.guid(SHEET, ImporterKind::Sprite)?;
        self.frame_with_editor("palette-ready", &INITIAL, true, |replay, tree, image| {
            let id = format!("TilePaletteTile_{v2}");
            let thumb_id = format!("{id}::thumbnail");
            let (thumb, clip, _) = super::input::geometry(tree, &thumb_id);
            let point = [(thumb.x + thumb.width * 0.375).floor() as u32, (thumb.y + thumb.height * 0.375).floor() as u32];
            assert!(clip.contains(point[0] as f32, point[1] as f32), "V2 default icon sample is clipped");
            let actual_view = tree.iter().find_map(|(_, node)| match node.kind {
                me_ui::WidgetKind::ViewportSlot { view_id, .. } if node.name == thumb_id => Some(view_id),
                _ => None,
            });
            let expected_view = crate::timeline_2d_panel::thumbnail_id(&replay.driver.editor.state, sheet, 7);
            let selected = replay.driver.editor.state.tile_brush.tile().map(|tile| tile.tile_guid);
            let rgba = pixel(image, point);
            replay.steps.push(json!({"checkpoint":"palette-default-icon", "editor_png":"palette-ready-editor.png", "selected_guid":selected.map(|guid| guid.to_string()),
                "control":id, "sprite_guid":sheet.to_string(), "slice_id":7, "point":point, "rgba":rgba, "thumbnail":super::input::bounds(thumb),
                "clip":super::input::bounds(clip), "asset_index_generation":replay.asset_revision()}));
            assert_eq!(selected, Some(v2));
            assert!(actual_view.is_some() && actual_view == expected_view, "V2 thumbnail did not use its default slice");
            assert_eq!(rgba, RED, "V2 default icon is not red");
        })?;
        let history = self.driver.history();
        self.scene_click([1, 1]);
        assert_eq!(self.driver.history(), (history.0 + 1, 0));
        let painted = self.driver.layer().tile_at(CellCoord::new(1, 1)).expect("painted Palette cell");
        assert_eq!((painted.tile_guid, painted.tile_path.as_str()), (v2, V2), "Palette stored the wrong asset identity");
        self.control_key(KeyCode::KeyZ);
        assert_eq!(self.driver.history(), (history.0, 1));
        assert!(self.driver.layer().tile_at(CellCoord::new(1, 1)).is_none());

        self.click("TilePalettePick");
        self.scene_click([0, 0]);
        assert_eq!(self.driver.editor.state.tile_brush.tile().map(|tile| tile.tile_guid), Some(v));
        self.frame("scene-pick", &INITIAL, true)?;
        let readout = self.labels();
        self.steps.push(json!({"checkpoint":"scene-pick", "actual_guid":v.to_string(), "readout":readout}));
        assert!(readout.iter().any(|(_, text)| text.contains("Scene Cell")), "Scene pick did not expose the cell diagnostic");
        self.click("TilePaletteErase");
        let before = self.chunks();
        self.scene_click([0, 0]);
        assert_eq!(self.driver.history(), (history.0 + 1, 0));
        assert!(self.driver.layer().tile_at(CellCoord::new(0, 0)).is_none());
        let erased = self.chunks();
        check_seam(before, erased);
        self.frame("erased", &[([-1, 0], None, WHITE, Empty), ([0, 0], None, BLACK, Empty)], false)?;
        self.control_key(KeyCode::KeyZ);
        assert_eq!(self.driver.history(), (history.0, 1), "one brush Undo");
        let restored = self.chunks();
        check_seam(erased, restored);
        assert!(self.frame("undo-erase", &INITIAL, false)? == before_img, "Undo erase changed the baseline frame");

        self.inspect_asset(BASE);
        self.inspector_click("RuleApplySymmetryToggle_0");
        self.publish("RuleTileApplyBtn");
        let pose = self.frame("upright", &INITIAL, false)?;
        for (cell, at, old, fill) in [([-1, 0], [144, 90], [150, 96], BLUE), ([0, 0], [160, 90], [154, 96], ORANGE)] {
            let decoded = self.cell(cell);
            assert_ne!(decoded["matched_transform"], "Identity");
            assert_eq!(decoded["output_transform"], "Identity");
            assert_eq!(pixel(&pose, at), YELLOW);
            assert_eq!(pixel(&pose, old), fill);
            self.steps.push(json!({"checkpoint":"upright-orientation", "cell":cell, "top":at, "top_rgba":pixel(&pose,at), "former_side":old, "side_rgba":pixel(&pose,old)}));
        }
        assert_eq!(self.driver.history(), (history.0, 1));
        let base = self.guid(BASE, ImporterKind::RuleTile)?;
        let variant_bytes = fs::read(self.driver.root().join(VARIANT))?;
        self.inspect_asset(BASE);
        self.keyboard(KeyCode::F2, ModifiersState::empty());
        for _ in "A.ruletile.ron".chars() { self.keyboard(KeyCode::Backspace, ModifiersState::empty()); }
        self.driver.text("A-moved.ruletile.ron");
        self.keyboard(KeyCode::Enter, ModifiersState::empty());
        assert!(!self.driver.root().join(BASE).exists());
        assert_eq!(self.guid(MOVED_BASE, ImporterKind::RuleTile)?, base);
        assert_eq!(fs::read(self.driver.root().join(VARIANT))?, variant_bytes);
        assert!(self.frame("moved-base", &INITIAL, false)? == pose, "moving the base changed the frame");
        assert_eq!(self.cell([0, 0])["base_guid"], base.to_string());
        assert_eq!(self.driver.history(), (history.0, 1));
        Ok(())
    }

    pub(super) fn variant_authoring(&mut self) -> VerifyResult {
        let base = self.guid(BASE, ImporterKind::RuleTile)?;
        let alternate = self.guid(ALTERNATE, ImporterKind::RuleTile)?;
        let source = self.guid(SHEET, ImporterKind::Sprite)?;
        let stable = self.guid(VARIANT, ImporterKind::RuleTileVariant)?;
        self.create_variant(base)?;
        self.inspect_asset(VARIANT);
        self.narrow()?;
        let path = self.driver.root().join(VARIANT);
        let meta = fs::read(AssetMeta::sidecar_path(&path))?;
        let initial = RuleTileVariantAsset::load(&path)?;
        self.frame("initial", &INITIAL, true)?;
        let scene_history = self.driver.history();
        let logical_chunks = self.chunks();
        let collision_chunks = self.collision_chunks();
        let publication = self.asset_revision();

        self.hit_geometry(&[CHANGE, LOCATE_BASE, CHOOSE_DEFAULT, LOCATE_DEFAULT, CLEAR_DEFAULT, CHOOSE10, LOCATE10, CLEAR10]);
        self.inspector_click(LOCATE_BASE);
        assert_eq!(self.driver.editor.state.selected_asset, Some(self.driver.root().join(BASE)));
        for id in [LOCATE_DEFAULT, LOCATE10] {
            self.inspect_asset(VARIANT);
            self.inspector_click(id);
            assert_eq!(self.driver.editor.state.selected_asset, Some(self.driver.root().join(SHEET)));
        }
        self.inspect_asset(VARIANT);
        self.choose(CHOOSE_DEFAULT, source, 4);
        assert_eq!(self.asset_revision(), publication, "same default Sprite published");
        let mut cyan = initial.clone();
        cyan.rule_overrides.iter_mut().find(|row| row.rule_id == 10).unwrap().sprite = RuleTileOverrideSprite::new(SpriteKey { guid:source, slice_id:6 }, SHEET);

        self.choose(CHOOSE10, source, 6);
        assert_eq!(self.asset_revision(), publication, "draft changed publication");
        self.attest_variant(&initial, &meta, [1, 0])?;
        self.frame("draft-cyan", &[INITIAL[1]], true)?;
        self.hit_geometry(&[APPLY, REVERT]);
        self.publish(APPLY);
        self.attest_variant(&cyan, &meta, [1, 0])?;
        let cyan_sample = [([0, 0], Some(10), CYAN, SolidCell)];
        self.inspector_click(PREVIEW10);
        let cyan_frame = self.frame_with_editor("cyan-applied", &cyan_sample, true, |replay, tree, _| replay.preview_geometry(tree, false))?;
        assert_eq!(self.cell([0, 0])["sprite"]["slice_id"], 6);
        assert_eq!(self.chunks(), logical_chunks, "appearance changed logical revisions");
        assert_eq!(self.collision_chunks(), collision_chunks, "appearance changed collision revisions");

        let publication = self.asset_revision();
        self.inspector_click(CHOOSE10);
        self.keyboard(KeyCode::Escape, ModifiersState::empty());
        assert_eq!(self.driver.editor.state.open_menu, OpenMenu::None, "Esc left selector open");
        self.keyboard(KeyCode::Tab, ModifiersState::empty());
        self.keyboard(KeyCode::Tab, ModifiersState::SHIFT);
        self.keyboard(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(self.driver.editor.state.canvas_picker.as_deref(), Some(CHOOSE10), "Esc did not return keyboard focus");
        self.picker_item(CHOOSE10, format!("{source}~6"));
        self.inspector_click(CHANGE);
        self.picker_item(CHANGE, base);
        assert!(!self.driver.has(CONFIRM), "same base asked for confirmation");
        assert_eq!(self.asset_revision(), publication, "same value or Esc published");
        self.control_key(KeyCode::KeyZ);
        self.attest_variant(&initial, &meta, [0, 1])?;
        self.frame("undo-orange", &[INITIAL[1]], true)?;
        self.exhausted_asset_history(KeyCode::KeyZ);
        self.control_key(KeyCode::KeyY);
        self.attest_variant(&cyan, &meta, [1, 0])?;
        assert!(self.frame("redo-cyan", &cyan_sample, true)? == cyan_frame, "Redo did not restore the cyan frame");
        self.exhausted_asset_history(KeyCode::KeyY);

        let published = fs::read(&path)?;
        self.inspector_click(CLEAR_DEFAULT);
        assert!(self.driver.has(&format!("{CLEAR_DEFAULT}::disabled")), "default override remained active in draft");
        self.inspector_click(CLEAR10);
        self.inspector_click(REVERT);
        assert_eq!(fs::read(&path)?, published, "Revert rewrote the published asset");
        assert!(self.driver.has(CLEAR_DEFAULT) && self.driver.has(CLEAR10), "Revert did not restore both override slots");
        self.attest_variant(&cyan, &meta, [1, 0])?;
        self.inspector_click(CLEAR10);
        self.publish(APPLY);
        let mut cleared = cyan.clone();
        cleared.rule_overrides.retain(|row| row.rule_id != 10);
        self.attest_variant(&cleared, &meta, [2, 0])?;
        self.frame("cleared10", &[([0, 0], Some(10), BLUE, SolidCell)], true)?;
        self.control_key(KeyCode::KeyZ);
        self.attest_variant(&cyan, &meta, [1, 1])?;

        self.inspector_click(CHANGE);
        self.picker_item(CHANGE, alternate);
        self.inspector_click(CONFIRM);
        self.attest_variant(&cyan, &meta, [2, 0])?;
        self.publish(APPLY);
        let mut rebound = cyan.clone();
        rebound.base.guid = alternate;
        rebound.base.path = ALTERNATE.into();
        rebound.rule_overrides.clear();
        self.attest_variant(&rebound, &meta, [2, 0])?;
        self.frame("rebound", &[], true)?;
        assert_eq!(self.cell([0, 0])["family_guid"], alternate.to_string());
        self.control_key(KeyCode::KeyZ);
        self.attest_variant(&cyan, &meta, [1, 1])?;
        self.frame("undo-base", &cyan_sample, true)?;

        self.verify_play(&cyan, &meta, scene_history)?;
        let scene_meta = fs::read(AssetMeta::sidecar_path(&self.driver.root().join(MAIN)))?;
        self.click("Menu_File");
        self.click("SaveSceneBtn");
        assert_eq!(fs::read(AssetMeta::sidecar_path(&self.driver.root().join(MAIN)))?, scene_meta);
        let scene = me_scene::load_scene_ron(&self.driver.root().join(MAIN))?;
        let layer = scene.entities.iter().find(|record| record.name == "WallLayer").and_then(|record| record.tilemap.as_ref()).ok_or("saved WallLayer missing")?;
        assert!(layer.tiles.iter().any(|tile| tile.tile_guid == stable && tile.tile_path == VARIANT));
        self.steps.push(json!({"checkpoint":"scene-saved", "scene":MAIN, "logical_guid":stable.to_string(), "logical_path":VARIANT,
            "scene_meta_blake3":blake3::hash(&scene_meta).to_hex().to_string()}));
        self.reopen_variant()?;
        self.attest_variant(&cyan, &meta, [0, 0])?;
        assert_eq!(self.guid(VARIANT, ImporterKind::RuleTileVariant)?, stable);
        assert!(self.frame("reopened", &cyan_sample, true)? == cyan_frame, "reopening changed the cyan frame");
        assert_eq!(self.cell([0, 0])["actual_guid"], stable.to_string());

        self.inspect_asset(BASE);
        self.inspector_click("RuleDel_0");
        self.publish("RuleTileApplyBtn");
        self.attest_base(&[20], [1, 0])?;
        self.reopen_variant()?;
        self.dormant_10();
        self.attest_variant(&cyan, &meta, [0, 0])?;
        self.reveal("RuleTileVariant::slot_10::title");
        self.frame("reopened-dormant", &[DELETED[1], DELETED[3]], true)?;
        self.inspector_click(PREVIEW10);
        self.frame_with_editor("reopened-dormant-preview", &[DELETED[1], DELETED[3]], true, |replay, tree, _| replay.preview_geometry(tree, true))?;
        assert_eq!(self.cell([0, 0])["actual_guid"], stable.to_string());
        Ok(())
    }

    fn reopen_variant(&mut self) -> VerifyResult {
        self.driver = Driver::with_gpu(self.driver.root(), &self.driver.output, WINDOW, Arc::clone(&self.driver.editor.gpu));
        self.driver.open_at(MAIN)?;
        self.inspect_asset(VARIANT);
        self.narrow()?;
        Ok(())
    }

    fn create_variant(&mut self, base: me_base::AssetGuid) -> VerifyResult {
        self.inspect_asset(BASE);
        for id in ["Menu_Assets", "MenuSub_assets-create", "MenuNestedSub_assets-create-2d", "AssetCreate_RuleTileVariant"] { self.click(id); }
        self.click(CREATE_BASE);
        self.picker_item(CREATE_BASE, base);
        self.click("RuleTileCreateName");
        self.control_key(KeyCode::KeyA);
        self.driver.text("QA Variant");
        self.click("RuleTileCreateConfirm");
        let created = self.driver.editor.state.selected_asset.clone().expect("new variant selected");
        assert_eq!(created.file_name().and_then(|file| file.to_str()), Some("QA Variant.ruletilevariant.ron"));
        let author = RuleTileVariantAsset::load(&created)?;
        assert_eq!(author.base.guid, base);
        assert!(author.rule_overrides.is_empty() && author.default_override.is_none());
        let meta = AssetMeta::read(&created, "", ImporterKind::RuleTileVariant)?;
        assert_eq!(meta.importer, ImporterKind::RuleTileVariant);
        assert!(!meta.guid.is_zero());
        self.steps.push(json!({"checkpoint":"created-variant", "path":created, "guid":meta.guid.to_string(), "base":base.to_string(), "author":author}));
        Ok(())
    }

    fn verify_play(&mut self, cyan: &RuleTileVariantAsset, meta: &[u8], scene_history: (usize, usize)) -> VerifyResult {
        self.control_key(KeyCode::KeyP);
        assert!(self.driver.editor.state.is_playing, "Play toggle failed");
        self.inspect_asset(VARIANT);
        let generation = self.asset_revision();
        for id in [CHANGE, CLEAR10, APPLY, REVERT, CHOOSE10] { self.disabled_pointer(id, id == CHOOSE10); }
        self.keyboard(KeyCode::Tab, ModifiersState::empty());
        self.keyboard(KeyCode::Enter, ModifiersState::empty());
        self.control_key(KeyCode::KeyZ);
        assert_eq!(self.asset_revision(), generation);
        assert_eq!(self.driver.editor.state.open_menu, OpenMenu::None);
        self.frame("play-read-only", &[([0, 0], Some(10), CYAN, SolidCell)], true)?;
        self.click("PauseButton");
        assert!(self.driver.editor.state.is_paused);
        self.disabled_pointer(CHOOSE10, true);
        assert_eq!(self.driver.editor.state.open_menu, OpenMenu::None);
        assert_eq!(self.asset_revision(), generation);
        self.frame("pause-read-only", &[([0, 0], Some(10), CYAN, SolidCell)], true)?;
        self.control_key(KeyCode::KeyP);
        assert!(!self.driver.editor.state.is_playing);
        self.attest_variant(cyan, meta, [1, 1])?;
        assert_eq!(self.driver.history(), scene_history);
        Ok(())
    }

    fn exhausted_asset_history(&mut self, key: KeyCode) {
        let before = (self.asset_revision(), self.driver.history());
        self.control_key(key);
        assert_eq!((self.asset_revision(), self.driver.history()), before, "exhausted {key:?} changed publication or Scene history");
        self.steps.push(json!({"checkpoint":"asset-history-exhausted", "key":format!("{key:?}"), "asset_index_generation":before.0}));
    }

    fn choose(&mut self, id: &str, guid: me_base::AssetGuid, slice: u32) {
        self.inspector_click(id);
        self.picker_item(id, format!("{guid}~{slice}"));
    }

    fn publish(&mut self, id: &str) {
        let before = self.asset_revision();
        self.inspector_click(id);
        assert!(self.asset_revision() > before, "{id} did not publish a new asset generation");
    }

    fn dormant_10(&mut self) {
        let labels = self.labels();
        let dormant: Vec<_> = labels.iter().filter(|(id, text)| id.starts_with("RuleTileVariant::slot_10::status") && text.contains("Dormant")).collect();
        self.steps.push(json!({"checkpoint":"dormant-id-10", "labels":dormant}));
        assert!(!dormant.is_empty(), "Inspector did not mark missing rule 10 dormant");
    }

    fn palette_search(&mut self, text: &str) {
        self.click("TilePaletteSearch");
        self.driver.text(text);
        self.steps.push(json!({"input":"Palette search IME", "text":text}));
    }
}

fn check_seam(before: [u64; 3], after: [u64; 3]) {
    assert!(after[0] > before[0] && after[1] > before[1], "both seam chunks must advance: {before:?} -> {after:?}");
    assert_eq!(after[2], before[2], "distant chunk was revised");
    assert_ne!(after[2], 0, "distant control chunk missing");
}
