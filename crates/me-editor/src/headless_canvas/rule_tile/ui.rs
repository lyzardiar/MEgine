//! RuleTile authoring replay through computed controls and ordinary input routing.

use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput};
use me_asset::{NeighborCondition, RuleSymmetry, RuleTileAsset, TileCollision};
use me_base::{AssetGuid, Vec3};
use me_ui::{SplitAxis, UiTree, WidgetKind};
use winit::event::{MouseButton, MouseScrollDelta};

impl Replay {
    pub(in crate::headless_canvas) fn rect(&mut self, id: &str) -> UiRect { rect(&self.editor.tree(), id) }

    pub(in crate::headless_canvas) fn has(&mut self, id: &str) -> bool { find_named_rect(&self.editor.tree(), id).is_some() }

    pub(super) fn click(&mut self, id: &str) {
        let point = midpoint(self.rect(id));
        self.click_at(id, point, MouseButton::Left);
    }

    fn click_at(&mut self, id: &str, point: [f32; 2], button: MouseButton) {
        let tree = self.editor.tree();
        assert_eq!(hover_name(&tree, point[0], point[1]), id, "covered control {id} at {point:?}");
        if button == MouseButton::Left {
            self.editor.click_position(point);
        } else {
            self.editor.move_cursor(point);
            for action in [Pressed, Released] {
                let tree = self.editor.tree();
                let editor = &mut self.editor;
                editor.controls.handle_mouse_button(button, action, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
            }
        }
    }

    pub(in crate::headless_canvas) fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        let _ = self.editor.tree();
        let editor = &mut self.editor;
        editor.controls.modifiers = modifiers;
        for pressed in [true, false] {
            editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        }
        editor.controls.modifiers = ModifiersState::empty();
        editor.app.tick_edit_only();
    }

    pub(in crate::headless_canvas) fn text(&mut self, text: &str) {
        self.editor.controls.handle_ime_commit(text, &mut self.editor.state);
    }

    pub(in crate::headless_canvas) fn panel(&mut self, id: &str) {
        self.click("Menu_Window");
        self.click("MenuSub_win-panels");
        self.click(id);
    }

    pub(super) fn open_asset(&mut self, relative: &str) {
        self.panel("Win_Project");
        let path = self.root().join(relative);
        self.editor.state.open_folder(path.parent().unwrap().to_owned());
        let item = self.project_item(&path);
        self.click(&item);
        assert_eq!(self.editor.state.selected_asset.as_deref(), Some(path.as_path()));
    }

    pub(in crate::headless_canvas) fn project_item(&self, path: &Path) -> String {
        let index = self.editor.state.project_items().iter().position(|entry| entry.path == path).expect("asset displayed in Project");
        format!("ProjItem_{index}")
    }

    pub(super) fn cell_point(&mut self, x: i32, y: i32) -> [f32; 2] {
        self.scene_point(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0))
    }

    pub(in crate::headless_canvas) fn scene_point(&mut self, world: Vec3) -> [f32; 2] {
        let slot = self.rect("scene_view");
        let camera = self.editor.state.build_scene_camera(slot.width.round().max(64.0) / slot.height.round().max(64.0));
        let clip = camera.proj * camera.view * world.extend(1.0);
        let point = [slot.x + (1.0 + clip.x / clip.w) * slot.width * 0.5, slot.y + (1.0 - clip.y / clip.w) * slot.height * 0.5];
        assert_eq!(hover_name(&self.editor.tree(), point[0], point[1]), "scene_view", "world point {world:?} outside Scene");
        point
    }

    pub(in crate::headless_canvas) fn palette_target(&mut self) -> me_ecs::Entity {
        self.panel("Win_TilePalette");
        let target = self.editor.entity("WallLayer");
        self.click("TilePaletteTarget");
        self.click(&format!("TilePaletteLayer_{}", target.to_bits()));
        assert_eq!(self.editor.state.tile_brush.target(), Some(target));
        target
    }

    pub(in crate::headless_canvas) fn guid(&self, path: &str, kind: ImporterKind) -> Result<AssetGuid, Box<dyn std::error::Error>> {
        Ok(AssetMeta::read(&self.root().join(path), path, kind)?.guid)
    }

    pub(super) fn choose_wall_brush(&mut self, mode: &str) -> VerifyResult {
        if !self.editor.state.dock.is_tab_active("scene_view") { self.panel("Win_Scene"); }
        self.palette_target();
        self.click(&format!("TilePaletteTile_{}", self.guid(WALL, ImporterKind::RuleTile)?));
        self.click(&format!("TilePalette{mode}"));
        Ok(())
    }

    pub(super) fn verify_static_neighbor(&mut self, initial: &image::RgbaImage) -> VerifyResult {
        self.palette_target();
        let gold = self.guid(GOLD, ImporterKind::Tile)?;
        self.click(&format!("TilePaletteTile_{gold}"));
        self.click("TilePalettePaint");
        let _ = self.capture(2, "mixed-brush-ready")?;
        let neighbor = self.cell_point(6, 0);
        self.editor.click_position(neighbor);
        assert_eq!(self.layer().tile_at(CellCoord::new(6, 0)).map(|tile| tile.tile_guid), Some(gold));
        let painted = self.capture(2, "mixed-not-this")?.0;
        pixel(&painted, center(5, 0), RED);
        pixel(&painted, center(6, 0), initial.get_pixel(GOLD_POINT[0], GOLD_POINT[1]).0);
        self.click("TilePalettePick");
        let isolated = self.cell_point(5, 0);
        self.editor.click_position(isolated);
        assert_eq!(self.editor.state.tile_brush.tile().map(|tile| tile.tile_guid), Some(self.guid(WALL, ImporterKind::RuleTile)?));
        self.open()
    }

    pub(super) fn verify_creation(&mut self) -> VerifyResult {
        let sprite = self.guid(SWATCH, ImporterKind::Sprite)?;
        self.open_asset(SWATCH);
        self.create_menu();
        self.submit_creation("QA Menu", sprite, 0)?;
        self.open_asset(SWATCH);
        let item = self.project_item(&self.root().join(SWATCH));
        let point = midpoint(self.rect(&item));
        self.click_at(&item, point, MouseButton::Right);
        self.click("AssetCreateRuleTileBtn");
        let path = self.submit_creation("QA Context", sprite, 0)?;

        self.open_asset(SWATCH);
        self.click("SpriteEditorOpenBtn");
        if !self.has("SpriteSliceSelect_3") { self.click("SpriteSliceListPickBtn"); }
        self.click("SpriteSliceSelect_3");
        let button = "SpriteSliceCreateRuleTileBtn";
        let panel = crate::sprite_authoring_ui::SLICE_PROPERTIES;
        let clip = self.rect(panel);
        let before = self.rect(button);
        let inside = |rect: UiRect| rect.y >= clip.y && rect.y + rect.height <= clip.y + clip.height;
        if !inside(before) {
            let cursor = midpoint(clip);
            self.editor.move_cursor(cursor);
            let tree = self.editor.tree();
            assert_eq!(crate::controls_ctx::region_at(&tree, cursor[0], cursor[1], &[panel]).as_deref(), Some(panel));
            let lines = (cursor[1] - midpoint(before)[1]) / crate::sprite_authoring_ui::ROW;
            let editor = &mut self.editor;
            editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut editor.state, &mut editor.app);
        }
        let after = self.rect(button);
        assert!(inside(after) && after.x >= clip.x && after.x + after.width <= clip.x + clip.width,
            "{button} stayed outside the Sprite Editor properties clip: {before:?} -> {after:?}, clip {clip:?}");
        self.click(button);
        let slice_path = self.submit_creation("QA Slice", sprite, 3)?;
        println!("RT-02 Editor: {button} center {:?} -> {:?}, hit verified; {} saved Sprite {sprite} #3",
            midpoint(before), midpoint(after), slice_path.file_name().unwrap().to_string_lossy());

        let original = fs::read(&path)?;
        let sidecar = AssetMeta::sidecar_path(&path);
        let meta = fs::read(&sidecar)?;
        self.open_asset(SWATCH);
        self.create_menu();
        self.fill_creation("QA Context");
        self.click("RuleTileCreateConfirm");
        assert!(self.has("RuleTileCreateError") && self.has("RuleTileCreateName"), "duplicate must stay in the dialog");
        assert_eq!(fs::read(path)?, original);
        assert_eq!(fs::read(sidecar)?, meta);
        self.click("RuleTileCreateCancel");

        let empty = self.output.join("empty-source/project");
        fs::create_dir_all(empty.join("assets"))?;
        let mut replay = Self::with_gpu(&empty, &self.output, [1600, 900], self.editor.gpu.clone());
        replay.create_menu();
        replay.click("RuleTileCreateConfirm");
        assert!(replay.has("RuleTileCreateError") && replay.has("RuleTileCreateName"), "missing source must stay in the dialog");
        assert_eq!(fs::read_dir(empty.join("assets"))?.count(), 0);
        println!("RT-02 Editor: three creation routes, sidecars, duplicate rejection, missing source");
        Ok(())
    }

    fn create_menu(&mut self) {
        for id in ["Menu_Assets", "MenuSub_assets-create", "MenuNestedSub_assets-create-2d", "AssetCreate_RuleTile"] { self.click(id); }
    }

    fn fill_creation(&mut self, name: &str) {
        self.click("RuleTileCreateName");
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.text(name);
    }

    fn submit_creation(&mut self, name: &str, guid: AssetGuid, slice: u32) -> Result<PathBuf, Box<dyn std::error::Error>> {
        self.fill_creation(name);
        self.click("RuleTileCreateConfirm");
        assert!(!self.has("RuleTileCreateName"), "{name} did not close creation dialog");
        let path = self.editor.state.selected_asset.clone().ok_or("new RuleTile is not selected")?;
        assert_eq!(path.file_name().and_then(|name| name.to_str()), Some(format!("{name}.ruletile.ron").as_str()));
        let asset = RuleTileAsset::load(&path)?;
        assert_eq!((asset.default_sprite_guid, asset.default_sprite_slice_id), (guid, slice));
        assert!(AssetMeta::sidecar_path(&path).is_file());
        let meta = AssetMeta::read(&path, "", ImporterKind::RuleTile)?;
        assert_eq!(meta.importer, ImporterKind::RuleTile);
        assert!(!meta.guid.is_zero());
        Ok(path)
    }

    pub(super) fn verify_rule_authoring(&mut self) -> VerifyResult {
        let target = self.palette_target();
        let wall = format!("TilePaletteTile_{}", self.guid(WALL, ImporterKind::RuleTile)?);
        let gold = format!("TilePaletteTile_{}", self.guid(GOLD, ImporterKind::Tile)?);
        assert!(self.has(&wall) && self.has(&gold), "static and RuleTile assets must share the Palette");
        let badge = format!("{wall}::rule_badge");
        let label = format!("{wall}::rule_label");
        let tree = self.editor.tree();
        let marker = tree.iter().find(|(_, node)| node.name == badge || node.name == label).expect("RuleTile badge or list label").1;
        if marker.name == badge { assert_eq!(marker.style.corner_radius, 0.0); }
        self.click_at(&wall, midpoint(marker.computed_rect), MouseButton::Left);
        self.click("TilePaletteSearch");
        self.text("Wall");
        assert!(self.has(&wall) && !self.has(&gold), "Palette search must filter both asset kinds");
        self.click("TilePaletteClearFilter");
        self.click(&wall);
        self.click("TilePalettePing");
        assert_eq!(self.editor.state.selected_asset.as_deref(), Some(self.root().join(WALL).as_path()));
        self.panel("Win_TilePalette");
        self.click("TilePaletteEditRulesBtn");
        assert!(self.has("RuleTileInspector") && self.editor.state.tile_brush.target() == Some(target));
        println!("RT-03 Editor: mixed Palette, search, Ping, and Edit Rules target retention");

        self.click("Fold_RuleTileDefaults");
        self.verify_matrix()?;
        self.scroll_inspector_to("RulePromoteAbove_1");
        assert!(self.has("RuleShadowWarn_1"));
        let path = self.root().join(WALL);
        let original = RuleTileAsset::load(&path)?;
        let meta = fs::read(AssetMeta::sidecar_path(&path))?;
        let history = self.history();
        let dirty = self.editor.state.scene_dirty;
        self.click("RulePromoteAbove_1");
        self.scroll_inspector_to("RuleTileApplyBtn");
        self.click("RuleTileApplyBtn");
        let mut reordered = original.clone();
        reordered.rules.swap(0, 1);
        assert_eq!(RuleTileAsset::load(&path)?, reordered);
        for (key, label, expected, asset) in [
            (None, "rule-reordered", GREEN, &reordered),
            (Some(KeyCode::KeyZ), "rule-undo", RED, &original),
            (Some(KeyCode::KeyY), "rule-redo", GREEN, &reordered),
            (Some(KeyCode::KeyZ), "rule-restored", RED, &original),
        ] {
            if let Some(key) = key { self.key(key, ModifiersState::CONTROL); }
            assert_eq!((self.history(), self.editor.state.scene_dirty), (history, dirty), "{label} changed Scene undo or dirty state");
            assert_eq!(fs::read(AssetMeta::sidecar_path(&path))?, meta, "{label} changed RuleTile sidecar");
            assert_eq!(&RuleTileAsset::load(&path)?, asset, "{label} persisted wrong rule order");
            pixel(&self.capture(2, label)?.0, center(5, 0), expected);
        }
        println!("RT-05/06 Editor: red/green priority, stable IDs and sidecar, isolated asset Undo/Redo");
        Ok(())
    }

    fn verify_matrix(&mut self) -> VerifyResult {
        use NeighborCondition as Cond;
        let cell = "RuleCell_0_0";
        for expected in [Cond::This, Cond::NotThis, Cond::Empty, Cond::DontCare] {
            self.click(cell);
            assert_eq!(self.rule_draft().rules[0].neighbors[0], expected);
        }
        let point = midpoint(self.rect(cell));
        self.click_at(cell, point, MouseButton::Right);
        self.click("CanvasPick_RuleCell_0_0_4");
        assert_eq!(self.rule_draft().rules[0].neighbors[0], Cond::AnyNonEmpty);
        self.click("RuleAdvancedCondBtn_0");
        self.click("CanvasPick_RuleAdvancedCondBtn_0_5");
        let gold_path = self.root().join(GOLD);
        let index = self.editor.state.asset_index.iter().position(|entry| entry.path == gold_path).unwrap();
        let revision = self.editor.state.asset_index_revision;
        self.click(&format!("CanvasPick_RuleSpecificPicker_{revision}~{index}"));
        assert_eq!(self.rule_draft().rules[0].neighbors[0], Cond::Specific { guid: self.guid(GOLD, ImporterKind::Tile)?, path: GOLD.into() });
        self.click("RuleAdvancedCondBtn_0");
        self.click("CanvasPick_RuleAdvancedCondBtn_0_6");
        self.text("StoneWall");
        self.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(self.rule_draft().rules[0].neighbors[0], Cond::MatchGroup("StoneWall".into()));
        for expected in [RuleSymmetry::Rotate90, RuleSymmetry::MirrorX, RuleSymmetry::MirrorY, RuleSymmetry::MirrorXY, RuleSymmetry::Fixed] {
            self.click("RuleCenter_0");
            assert_eq!(self.rule_draft().rules[0].symmetry, expected);
        }
        self.click("RuleSymmetryPick_0");
        self.click("CanvasPick_RuleSymmetryPick_0_1");
        assert_eq!(self.rule_draft().rules[0].symmetry, RuleSymmetry::Rotate90);
        self.click("RuleApplySymmetryToggle_0");
        assert!(!self.rule_draft().rules[0].apply_symmetry_to_output);
        self.click("RuleCollisionPick_0");
        self.click("CanvasPick_RuleCollisionPick_0_2");
        assert_eq!(self.rule_draft().rules[0].collision_override, Some(TileCollision::SolidCell));
        self.click("RuleTileRevertBtn");
        assert_eq!(self.rule_draft(), &RuleTileAsset::load(&self.root().join(WALL))?);
        println!("RT-04 Editor: seven predicates, five symmetry states, output transform and collision override");
        Ok(())
    }

    fn rule_draft(&self) -> &RuleTileAsset { &crate::rule_tile_actions::draft(&self.editor.state).expect("RuleTile inspector draft").author }

    fn scroll_inspector_to(&mut self, id: &str) {
        let current = self.rect(id);
        let pane = self.rect("InspectorBody");
        self.editor.state.insp_scroll = (self.editor.state.insp_scroll + current.y - pane.y - 32.0).max(0.0);
    }

    pub(super) fn verify_play_save_reopen(&mut self, initial: &image::RgbaImage) -> VerifyResult {
        let wall = self.root().join(WALL);
        let bytes = fs::read(&wall)?;
        self.scroll_inspector_to("RuleCell_0_0");
        self.click("RuleCell_0_0");
        self.scroll_inspector_to("RuleTileApplyBtn");
        self.choose_wall_brush("Paint")?;
        let before = self.editor.snapshot();
        let history = self.history();
        self.key(KeyCode::KeyP, ModifiersState::CONTROL);
        assert!(self.editor.state.is_playing);
        self.open_asset(WALL);
        let tree = self.editor.tree();
        assert!(matches!(tree.iter().find(|(_, node)| node.name == "RuleTileApplyBtn").unwrap().1.kind, WidgetKind::Panel));
        self.click("RuleTileApplyBtn");
        assert_eq!(fs::read(&wall)?, bytes);
        if !self.has("scene_view") { self.panel("Win_Scene"); }
        let point = self.cell_point(1, 1);
        self.editor.click_position(point);
        assert!(self.layer().tile_at(CellCoord::new(1, 1)).is_none(), "Play allowed Scene paint");
        self.key(KeyCode::KeyP, ModifiersState::CONTROL);
        assert!(!self.editor.state.is_playing);
        assert_eq!(self.editor.snapshot(), before);
        assert_eq!(self.history(), history);
        equal_frame(&self.capture(2, "stopped")?.0, initial, "Play/Stop");

        // Persist one real Scene redo and check the production text and binary documents.
        self.editor.state.focus_panel = crate::state::FocusPanel::Scene;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        assert!(self.layer().tile_at(CellCoord::new(1, 1)).is_some());
        let edited = self.capture(2, "before-save")?.0;
        let path = self.root().join(MAIN);
        let sidecar = AssetMeta::sidecar_path(&path);
        let original_meta = fs::read(&sidecar)?;
        self.click("Menu_File");
        self.click("SaveSceneBtn");
        assert!(!self.editor.state.scene_dirty);
        assert_eq!(fs::read(sidecar)?, original_meta);
        let document = me_scene::load_scene_ron(&path)?;
        let expected = [(self.guid(WALL, ImporterKind::RuleTile)?, WALL), (self.guid(GOLD, ImporterKind::Tile)?, GOLD)];
        check_serialized_scene(&document, &fs::read_to_string(path)?, expected)?;
        let archive = self.output.join("rule-tile-roundtrip.mscene.bin");
        me_scene::save_scene_bin(&archive, &document)?;
        assert_eq!(me_scene::load_scene_bin(&archive)?, document);
        self.open()?;
        assert_eq!(self.layer().occupied_count(), 21);
        equal_frame(&self.capture(2, "reopened")?.0, &edited, "saved Scene reopen");
        println!("RT-06/12 Editor: Play write/paint lock, Stop history, logical-only RON and binary round trip");
        Ok(())
    }

    pub(super) fn verify_narrow(&mut self) -> VerifyResult {
        self.open_asset(WALL);
        let inspector = self.narrow("RuleTileInspector")?;
        self.click("Fold_RuleTileDefaults");
        let tree = self.editor.tree();
        let card = rect(&tree, "RuleCard_0");
        let card_top = rect(&tree, "RuleCell_0_0");
        let card_bottom = rect(&tree, "RuleCell_0_7");
        let [mut left, mut top, mut right, mut bottom] = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for id in (0..8).map(|i| format!("RuleCell_0_{i}")).chain(["RuleCenter_0".into()]) {
            let cell = rect(&tree, &id);
            let [x, y] = midpoint(cell);
            assert!(cell.width >= 25.9 && cell.height >= 25.9, "{id} shrank: {cell:?}");
            assert_eq!(hover_name(&tree, x, y), id, "cell center must hit through decoration");
            let glyph = tree.iter().find(|(_, node)| node.name == format!("{id}::glyph")).unwrap().1;
            assert_eq!(glyph.parent.and_then(|parent| tree.get(parent)).unwrap().name, id);
            assert_eq!(tree.iter().find(|(_, node)| node.name == id).unwrap().1.style.corner_radius, 0.0);
            left = left.min(cell.x); top = top.min(cell.y); right = right.max(cell.x + cell.width); bottom = bottom.max(cell.y + cell.height);
        }
        assert!(left >= card.x && top >= card.y && right <= card.x + card.width && bottom <= card.y + card.height);
        assert!(card_top.y < card_bottom.y && rect(&tree, "RuleSymmetryPick_0").y >= bottom, "expected stacked output fields");
        let dividers: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("RuleCard_0::line")).map(|(_, node)| node).collect();
        assert_eq!(dividers.len(), 4);
        assert!(dividers.iter().all(|node| node.style.corner_radius == 0.0));
        let warn = rect(&tree, "RuleShadowWarn_1");
        let promote = rect(&tree, "RulePromoteAbove_1");
        assert!(promote.y >= warn.y + warn.height - 0.5, "warning and repair should occupy separate rows");
        for id in ["RuleCard_0", "RuleCard_1", "RuleShadowWarn_1", "RulePromoteAbove_1", "RuleTileApplyBtn"] {
            assert_inside_width(rect(&tree, id), inspector, id);
        }

        self.palette_target();
        let palette = self.narrow("TilePalette")?;
        let tree = self.editor.tree();
        for id in ["TilePaletteTarget", "TilePalettePaint", "TilePaletteSearch"] {
            let control = rect(&tree, id);
            assert_inside_width(control, palette, id);
            let [x, y] = midpoint(control);
            assert_eq!(hover_name(&tree, x, y), id);
        }
        for (path, kind) in [(WALL, ImporterKind::RuleTile), (GOLD, ImporterKind::Tile)] {
            let id = format!("TilePaletteTile_{}", self.guid(path, kind)?);
            let row = rect(&tree, &id);
            assert_inside_width(row, palette, &id);
            assert!((row.height - 22.0).abs() <= 0.5, "expected a 22 px Palette row: {row:?}");
        }
        Ok(())
    }

    pub(in crate::headless_canvas) fn narrow(&mut self, id: &str) -> Result<UiRect, Box<dyn std::error::Error>> {
        let pane = self.rect(id);
        let split = self.editor.state.dock_split_rects.borrow().iter().rev().find_map(|(path, axis, bounds)| {
            if *axis != SplitAxis::Horizontal || pane.y < bounds.y || pane.y + pane.height > bounds.y + bounds.height + 1.0 { return None; }
            let left = (pane.x - bounds.x).abs() < 2.0;
            let right = (pane.x + pane.width - bounds.x - bounds.width).abs() < 2.0;
            (left ^ right).then(|| (path.clone(), left, *bounds))
        });
        let (path, left, parent) = split.ok_or("RuleTile panel needs a horizontal Dock splitter")?;
        let from = midpoint(self.rect(&format!("DockSplit_{path}")));
        let total = (parent.width - crate::dock_host::DOCK_SPLIT_PX).max(1.0);
        let desired = if left { 200.0 } else { total - 200.0 };
        let to = [parent.x + (desired + 0.4) / total * parent.width, from[1]];
        self.editor.pointer(from, Pressed);
        self.editor.move_cursor(to);
        self.editor.pointer(to, Released);
        let resized = self.rect(id);
        assert!((resized.width - 200.0).abs() <= 2.0, "{id}: measured width {} px", resized.width);
        Ok(resized)
    }
}

fn check_serialized_scene(document: &me_scene::SceneAsset, source: &str, expected: [(AssetGuid, &str); 2]) -> VerifyResult {
    let layers: Vec<_> = document.entities.iter().filter_map(|record| record.tilemap.as_ref()).collect();
    assert_eq!(layers.len(), 1);
    let layer = layers[0];
    assert_eq!(layer.tiles.len(), 2);
    for (guid, path) in expected { assert!(layer.tiles.iter().any(|tile| tile.tile_guid == guid && tile.tile_path == path)); }
    assert_eq!(layer.chunks.iter().map(|chunk| chunk.cells.len()).sum::<usize>(), 21);
    #[derive(serde::Deserialize)]
    struct Document { entities: Vec<Record> }
    #[derive(serde::Deserialize)]
    struct Record { #[serde(default)] tilemap: Option<Box<ron::value::RawValue>> }
    let raw: Document = ron::from_str(source)?;
    let raw: Vec<_> = raw.entities.into_iter().filter_map(|record| record.tilemap).collect();
    assert_eq!(raw.len(), 1);
    for forbidden in ["sprite_guid", "sprite_path", "slice_id", "rotation", "transform", "collision", "revision", "rule_id", "derived", "sampling", "uv_rect"] {
        assert!(!raw[0].get_ron().contains(forbidden), "derived field {forbidden} leaked into serialized Tilemap");
    }
    Ok(())
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing control {id}")) }

fn midpoint(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn assert_inside_width(control: UiRect, pane: UiRect, id: &str) {
    assert!(control.x >= pane.x - 0.5 && control.x + control.width <= pane.x + pane.width + 0.5, "{id} horizontally clipped: {control:?} in {pane:?}");
}
