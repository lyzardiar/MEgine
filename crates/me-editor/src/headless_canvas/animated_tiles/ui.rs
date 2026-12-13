//! Replay through computed widget coordinates and the production mouse/key router.

use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput};
use me_base::Vec3;
use me_ecs::{Entity, tilemap::{CellCoord, Tilemap}};
use me_ui::{SplitAxis, UiTree, WidgetKind};
use serde::Deserialize;
use winit::{event::{ElementState::{Pressed, Released}, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const TRANSPORT: [&str; 5] = ["TilePreviewFirstBtn", "TilePreviewPrevFrameBtn", "TilePreviewPlayBtn", "TilePreviewNextFrameBtn", "TilePreviewLastBtn"];

#[derive(Deserialize)]
struct AuthoredTile {
    sprite_slice_id: u32,
    #[serde(default)]
    animation: Option<AuthoredAnimation>,
}

#[derive(Deserialize)]
struct AuthoredAnimation {
    frames: Vec<AuthoredFrame>,
}

#[derive(Deserialize)]
struct AuthoredFrame {
    sprite_slice_id: u32,
    duration_ticks: u32,
}

fn read_tile(path: &Path) -> Result<AuthoredTile, Box<dyn std::error::Error>> { Ok(ron::from_str(&fs::read_to_string(path)?)?) }

fn midpoint(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn text(node: &me_ui::UiNode) -> &str {
    match &node.kind {
        WidgetKind::Label { text, .. } => text,
        WidgetKind::Button { label, .. } | WidgetKind::Toggle { label, .. } => label,
        WidgetKind::TextInput { value, .. } => value,
        _ => "",
    }
}

fn fits(child: UiRect, parent: UiRect) -> bool { child.x >= parent.x - 0.5 && child.x + child.width <= parent.x + parent.width + 0.5 }

impl Replay {
    fn rect(&mut self, id: &str) -> UiRect { find_named_rect(&self.editor.tree(), id).unwrap_or_else(|| panic!("missing {id}")) }

    pub(super) fn has(&mut self, id: &str) -> bool { find_named_rect(&self.editor.tree(), id).is_some() }

    fn expose(&mut self, id: &str) -> [f32; 2] {
        let mut point = midpoint(self.rect(id));
        if hover_name(&self.editor.tree(), point[0], point[1]) != id && self.has("InspectorBody") {
            let layout = self.rect("InspectorBody");
            if point[0] >= layout.x && point[0] <= layout.x + layout.width {
                self.editor.state.insp_scroll = (self.editor.state.insp_scroll + point[1] - layout.y - layout.height * 0.5).max(0.0);
                point = midpoint(self.rect(id));
            }
        }
        point
    }

    pub(super) fn click_control(&mut self, id: &str) {
        let [x, y] = self.expose(id);
        assert_eq!(hover_name(&self.editor.tree(), x, y), id, "covered control {id} at ({x}, {y})");
        self.editor.click_position([x, y]);
    }

    fn click_sequence(&mut self, ids: &[&str]) { for id in ids { self.click_control(id); } }

    fn right_click(&mut self, point: [f32; 2]) {
        self.editor.move_cursor(point);
        for action in [Pressed, Released] {
            let tree = self.editor.tree();
            let e = &mut self.editor;
            e.controls.handle_mouse_button(MouseButton::Right, action, &tree, &mut e.state, &mut e.app, Some(&mut e.compositor.scene_renderer));
        }
    }

    fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        self.editor.pointer(from, Pressed);
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            self.editor.move_cursor([from[0] + t * (to[0] - from[0]), from[1] + t * (to[1] - from[1])]);
        }
        self.editor.pointer(to, Released);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        let e = &mut self.editor;
        e.controls.modifiers = modifiers;
        for pressed in [true, false] {
            e.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut e.state, &mut e.app, Some(&mut e.compositor.scene_renderer));
        }
        e.controls.modifiers = ModifiersState::empty();
        e.app.tick_edit_only();
    }

    fn type_value(&mut self, id: &str, value: &str) {
        self.click_control(id);
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.editor.controls.handle_ime_commit(value, &mut self.editor.state);
    }

    fn set_value(&mut self, id: &str, value: &str) {
        self.type_value(id, value);
        self.key(KeyCode::Enter, ModifiersState::empty());
    }

    pub(super) fn open_asset(&mut self, relative: &str) {
        self.editor.state.open_dock_panel("project", "Project", &["console"]);
        let path = self.root().join(relative);
        self.editor.state.open_folder(path.parent().unwrap().to_owned());
        let id = self.project_item(&path);
        self.click_control(&id);
        assert_eq!(self.editor.state.selected_asset.as_deref(), Some(path.as_path()));
    }

    fn project_item(&self, path: &Path) -> String {
        let i = self.editor.state.project_items().iter().position(|entry| entry.path == path).expect("asset displayed in Project");
        format!("ProjItem_{i}")
    }

    fn palette_item(&self, path: &str, importer: ImporterKind) -> String {
        let guid = AssetMeta::read(&self.root().join(path), path, importer).expect("fixture asset GUID").guid;
        format!("TilePaletteTile_{guid}")
    }

    fn target_palette(&mut self) -> Entity {
        if !self.editor.state.dock.is_tab_active("tile_palette") {
            self.click_sequence(&["Menu_Window", "MenuSub_win-panels", "Win_TilePalette"]);
        }
        let target = self.editor.entity("AnimLayer");
        self.click_sequence(&["TilePaletteTarget", &format!("TilePaletteLayer_{}", target.to_bits())]);
        target
    }

    pub(super) fn creation(mut self) -> VerifyResult {
        self.open_asset(SHEET);
        self.click_sequence(&["Menu_Assets", "MenuSub_assets-create", "MenuNestedSub_assets-create-2d", "AssetCreate_AnimatedTile"]);
        self.confirm_creation("QA Menu Animated", &[1])?;

        self.open_asset(SHEET);
        let grid_id = crate::project_panel::project_grid_id(&self.editor.state);
        let grid = self.rect(&grid_id);
        self.right_click([grid.x + grid.width - 12.0, grid.y + grid.height - 12.0]);
        self.click_sequence(&["MenuSub_create", "MenuNestedSub_assets-create-2d", "AssetCreate_AnimatedTile"]);
        self.confirm_creation("QA Context Animated", &[1])?;

        self.open_asset(SHEET);
        let sheet = self.project_item(&self.root().join(SHEET));
        let point = midpoint(self.rect(&sheet));
        self.right_click(point);
        self.click_control("AssetCreateAnimTileBtn");
        self.confirm_creation("QA Sprite Animated", &[1, 2, 3, 4, 5])?;

        self.open_asset(SHEET);
        self.click_control("SpriteEditorOpenBtn");
        if !self.has("SpriteSliceSelect_1") { self.click_control("SpriteSliceListPickBtn"); }
        self.click_control("SpriteSliceSelect_1");
        if !self.has("SpriteSliceSelect_2") { self.click_control("SpriteSliceListPickBtn"); }
        let slice = self.expose("SpriteSliceSelect_2");
        self.editor.controls.modifiers = ModifiersState::SHIFT;
        self.editor.click_position(slice);
        self.editor.controls.modifiers = ModifiersState::empty();
        let props = self.rect(crate::sprite_authoring_ui::SLICE_PROPERTIES);
        let [x, y] = midpoint(props);
        self.editor.move_cursor([x, y]);
        let tree = self.editor.tree();
        let e = &mut self.editor;
        e.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -24.0), Some(&tree), &mut e.state, &mut e.app);
        self.click_control("SpriteSliceCreateAnimTileBtn");
        self.confirm_creation("QA Slices Animated", &[1, 2])?;

        self.open_asset(LEGACY);
        let path = self.root().join(LEGACY);
        let sidecar = AssetMeta::sidecar_path(&path);
        let (before, meta) = (fs::read(&path)?, fs::read(&sidecar)?);
        self.click_sequence(&["TileAnimAttachBtn", "TileAssetApplyBtn"]);
        assert_eq!(read_tile(&path)?.animation.ok_or("attach did not persist")?.frames[0].sprite_slice_id, 5);
        self.click_sequence(&["TileAnimRemoveBtn", "TileAssetApplyBtn"]);
        assert!(read_tile(&path)?.animation.is_none());
        assert!(fs::read(&path)? == before && fs::read(&sidecar)? == meta, "static downgrade changed bytes or GUID");
        Ok(())
    }

    fn confirm_creation(&mut self, name: &str, slices: &[u32]) -> VerifyResult {
        self.type_value("TileCreateName", name);
        self.click_control("TileCreateConfirm");
        assert!(!self.has("TileCreateName"), "creation dialog did not accept {name}");
        let path = self.editor.state.selected_asset.clone().ok_or("new Tile is not selected")?;
        assert_eq!(path.file_name().unwrap().to_str().unwrap(), format!("{name}.tile.ron"));
        assert!(AssetMeta::sidecar_path(&path).is_file());
        let guid = AssetMeta::read(&path, "", ImporterKind::Tile)?.guid;
        assert!(!guid.is_zero());
        let tile = read_tile(&path)?;
        assert_eq!(tile.sprite_slice_id, slices[0]);
        let frames = tile.animation.ok_or("created Tile has no animation")?.frames;
        assert_eq!(frames.iter().map(|f| f.sprite_slice_id).collect::<Vec<_>>(), slices);
        assert!(frames.iter().all(|frame| frame.duration_ticks == 15));
        Ok(())
    }

    pub(super) fn frame_table(mut self) -> VerifyResult {
        self.open_asset(WAVE);
        self.click_control("TileFrameDown_0");
        let from = self.expose("TileFrameGrip_0");
        let row = self.rect("TileFrameRow_2");
        self.drag(from, [from[0], row.y + row.height * 0.75]);
        self.set_value("TileFrameBatchDurationInput", "12");
        self.click_control("TileFrameBatchApplyBtn");
        self.set_value("TileFrameTicks_0", "0");
        self.click_control("TileAssetApplyBtn");
        let frames = read_tile(&self.root().join(WAVE))?.animation.unwrap().frames;
        assert_eq!(frames.iter().map(|f| f.sprite_slice_id).collect::<Vec<_>>(), [1, 3, 2, 4], "button + grip reorder");
        assert!(frames[0].duration_ticks >= 1 && frames[1..].iter().all(|f| f.duration_ticks == 12));
        for i in (1..=3).rev() { self.click_control(&format!("TileFrameDel_{i}")); }
        let tree = self.editor.tree();
        assert!(!matches!(tree.iter().find(|(_, node)| node.name == "TileFrameDel_0").unwrap().1.kind, WidgetKind::Button { .. }), "last delete is still enabled");

        let sheet = self.root().join(SHEET);
        self.editor.state.open_folder(sheet.parent().unwrap().to_owned());
        let item = self.project_item(&sheet);
        for _ in 0..13 {
            let from = midpoint(self.rect(&item));
            let to = self.expose("TileFrameDropZone");
            self.drag(from, to);
        }
        assert!(self.has("TileFrameRow_63") && !self.has("TileFrameRow_64"), "drop must truncate at 64 frames");
        assert!(self.editor.tree().iter().any(|(_, node)| text(node).contains("capped at 64")));
        self.click_control("TileAssetApplyBtn");
        assert_eq!(read_tile(&self.root().join(WAVE))?.animation.unwrap().frames.len(), 64);
        Ok(())
    }

    fn tick_value(&mut self, last_tick: u32) -> u32 {
        let tree = self.editor.tree();
        match tree.iter().find(|(_, node)| node.name == "Slider_TilePreviewTick").expect("preview slider").1.kind {
            WidgetKind::Slider { value, .. } => (value * last_tick as f32).round() as u32,
            ref other => panic!("unexpected timeline widget: {other:?}"),
        }
    }

    pub(super) fn inspector_preview(mut self) -> VerifyResult {
        self.open_asset(BEACON);
        self.click_control(TRANSPORT[0]);
        let last_tick = 59; // The fixture's 30 ticks run forward and backward.
        assert_eq!(self.tick_value(last_tick), 0);
        self.click_control(TRANSPORT[2]);
        let e = &mut self.editor;
        e.app.tick_edit_only();
        self.click_control(TRANSPORT[2]);
        self.click_control(TRANSPORT[0]);
        self.click_control(TRANSPORT[3]);
        assert_eq!(self.tick_value(last_tick), 10);
        self.click_control(TRANSPORT[1]);
        assert_eq!(self.tick_value(last_tick), 0);
        self.editor.controls.modifiers = ModifiersState::SHIFT;
        self.click_control(TRANSPORT[3]);
        self.editor.controls.modifiers = ModifiersState::empty();
        assert_eq!(self.tick_value(last_tick), 1);
        self.click_control(TRANSPORT[4]);
        assert_eq!(self.tick_value(last_tick), 29);
        self.click_control(TRANSPORT[4]);
        assert_eq!(self.tick_value(last_tick), last_tick);
        let from = self.expose("Slider_TilePreviewTick");
        let slider = self.rect("Slider_TilePreviewTick");
        self.drag(from, [slider.x + 2.0, from[1]]);
        assert!(self.tick_value(last_tick) < 5);

        self.open_asset(WAVE);
        self.set_value("TilePreviewProbeX", "-17");
        self.set_value("TilePreviewProbeY", "-1");
        self.click_control(TRANSPORT[0]);
        assert_eq!(self.tick_value(39), 0);
        assert!(self.editor.tree().iter().any(|(_, node)| text(node).contains("25")), "missing phase 25 readout");
        assert!(self.editor.tree().iter().any(|(_, node)| text(node).contains("#3") || text(node).contains("Blue")), "missing blue slice preview readout");
        Ok(())
    }

    pub(super) fn palette(mut self) -> VerifyResult {
        let target = self.target_palette();
        let wave = self.palette_item(WAVE, ImporterKind::Tile);
        let legacy = self.palette_item(LEGACY, ImporterKind::Tile);
        let rules = self.palette_item(WALL, ImporterKind::RuleTile);
        assert!(self.has(&wave) && self.has(&legacy) && self.has(&rules));
        assert!(self.has(&format!("{rules}::rule_badge")) || self.has(&format!("{rules}::rule_label")));
        assert!(!self.has(&format!("{legacy}::anim_badge")));
        self.type_value("TilePaletteSearch", "WaveLoop");
        assert!(self.has(&wave) && !self.has(&rules) && !self.has(&legacy));
        self.click_sequence(&[&wave, "TilePalettePaint", "TilePaletteEditTileBtn"]);
        assert_eq!(self.editor.state.tile_brush.target(), Some(target));
        assert!(self.has("TileAssetInspector"));
        assert_eq!(self.editor.state.selected_asset.as_deref(), Some(self.root().join(WAVE).as_path()));
        assert!(self.editor.state.tile_brush.status(&self.editor.app, &self.editor.state).is_some(), "Paint was deactivated");
        Ok(())
    }

    fn cell_position(&mut self, x: i32, y: i32) -> [f32; 2] {
        let slot = self.rect("scene_view");
        let camera = self.editor.state.build_scene_camera(slot.width.round().max(64.0) / slot.height.round().max(64.0));
        let world = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0);
        let clip = camera.proj * camera.view * world.extend(1.0);
        let point = [slot.x + (1.0 + clip.x / clip.w) * slot.width * 0.5, slot.y + (1.0 - clip.y / clip.w) * slot.height * 0.5];
        assert_eq!(hover_name(&self.editor.tree(), point[0], point[1]), "scene_view", "cell ({x},{y}) outside Scene");
        point
    }

    pub(super) fn brush(mut self) -> VerifyResult {
        let target = self.target_palette();
        let wave = self.palette_item(WAVE, ImporterKind::Tile);
        self.click_sequence(&[&wave, "TilePalettePaint", "SceneTileAnimToggle", "SceneTileAnimResetBtn"]);
        let history = self.history();
        // Clear the reference row in this isolated fixture so its opaque tiles cannot hide ghost opacity.
        {
            let mut map = self.editor.app.world.get_mut::<Tilemap>(target).ok_or("missing brush target")?;
            for x in -17..=16 { map.set_tile(CellCoord::new(x, -1), None)?; }
        }
        self.editor.app.tick_edit_only();
        self.scene(0)?;
        assert!(self.editor.state.tile_brush.can_paint(), "Scene did not resolve the selected brush");
        let from = self.cell_position(-17, -1);
        self.editor.pointer(from, Pressed);
        for x in -16..=16 {
            let point = self.cell_position(x, -1);
            self.editor.move_cursor(point);
            if x == -1 || x == 0 {
                let tree = self.editor.tree();
                let status = text(tree.iter().find(|(_, node)| node.name == "StatusMsg").unwrap().1);
                assert!(status.contains(if x == -1 { "25" } else { "30" }), "phase at ({x},-1): {status}");
            }
        }
        let end = self.cell_position(16, -1);
        self.assert_brush_ghost()?;
        self.editor.pointer(end, Released);
        let occupied = |replay: &Self| replay.editor.app.world.get::<Tilemap>(target).unwrap().tile_at(CellCoord::new(1, -1)).is_some();
        assert!(occupied(&self));
        assert_eq!(self.history().0, history.0 + 1, "cross-chunk drag is one transaction");
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert!(!occupied(&self));
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        assert!(occupied(&self));
        Ok(())
    }

    pub(super) fn asset_history(mut self) -> VerifyResult {
        self.open_asset(WAVE);
        let path = self.root().join(WAVE);
        let original = fs::read(&path)?;
        let history = self.history();
        let from = self.expose("TileScrub_TileFrameTicks_0");
        self.drag(from, [from[0] + 26.0, from[1]]);
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(self.history(), history);
        assert!(!self.editor.state.scene_dirty);
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        assert_eq!(self.history(), history);
        assert_eq!(fs::read(&path)?, original, "draft edit wrote before Apply");
        self.click_control("TileAssetApplyBtn");
        assert_ne!(read_tile(&path)?.animation.unwrap().frames[0].duration_ticks, 10);
        Ok(())
    }

    pub(super) fn rebind(&mut self, output: &Path) -> VerifyResult {
        self.warm_broken_frame()?;
        self.open_asset(WAVE);
        assert!(self.has("TileAnimBrokenBanner"));
        self.click_control("TileFrameRebind_2");
        let sheet = self.root().join(SHEET);
        let index = self.editor.state.asset_index.iter().position(|entry| entry.path == sheet).ok_or("missing rebind sheet")?;
        let revision = self.editor.state.asset_index_revision;
        let choice = format!("CanvasPick_TileFrameRebind_2_{revision}~{index}-2");
        for _ in 0..self.editor.state.asset_index.len() {
            if self.has(&choice) || !self.has("CanvasPickerNext") { break; }
            self.click_control("CanvasPickerNext");
        }
        assert!(self.has(&choice), "rebind menu does not offer Green #2");
        self.click_sequence(&[&choice, "TileAssetApplyBtn"]);
        assert!(!self.has("TileAnimBrokenBanner"), "rebind warning remained");
        assert_eq!(read_tile(&self.root().join(WAVE))?.animation.unwrap().frames[2].sprite_slice_id, 2);
        self.rebound_frame(output)
    }

    pub(super) fn hit_and_style(mut self) -> VerifyResult {
        self.open_asset(WAVE);
        for id in ["TileFrameUp_1", "TileFrameDown_0", "TileFrameDup_0", "TileFrameDel_0", "TileFrameGrip_0"].into_iter().chain(TRANSPORT) {
            self.expose(id);
            let tree = self.editor.tree();
            let node = tree.iter().find(|(_, n)| n.name == id).unwrap().1;
            let [x, y] = midpoint(node.computed_rect);
            assert_eq!(hover_name(&tree, x, y), id);
            assert!(node.children.iter().all(|&child| tree.get(child).unwrap().name.contains("::")), "dead decoration at {id}");
        }
        assert_square(&self.editor.tree(), "TilePreviewTimelineBar");
        self.target_palette();
        let id = format!("{}::anim_badge", self.palette_item(WAVE, ImporterKind::Tile));
        let tree = self.editor.tree();
        assert_square(&tree, &id);
        let badge = find_named_rect(&tree, &id).unwrap();
        assert_eq!((badge.width, badge.height), (7.0, 7.0));
        let [x, y] = midpoint(badge);
        assert_eq!(hover_name(&tree, x, y), id.split("::").next().unwrap());
        Ok(())
    }

    pub(super) fn narrow_fault(mut self) -> VerifyResult {
        self.open_asset(WAVE);
        let inspector = self.resize_pane("TileAssetInspector")?;
        let mut bottom = f32::NEG_INFINITY;
        for id in ["TileAnimBrokenBanner", "TileFrameRebind_2", "TileFrameUseBase_2"] {
            let rect = self.rect(id);
            assert!(fits(rect, inspector) && rect.y >= bottom - 0.5, "{id} overlaps or exceeds the narrow Inspector");
            bottom = rect.y + rect.height;
        }
        Ok(())
    }

    pub(super) fn narrow(mut self) -> VerifyResult {
        self.open_asset(WAVE);
        let inspector = self.resize_pane("TileAssetInspector")?;
        let row = self.rect("TileFrameRow_0");
        assert!(fits(row, inspector));
        assert!(self.rect("TileFrameTicks_0").y > self.rect("TileFrameGrip_0").y + 10.0, "expected a two-line card");
        let mut right = inspector.x;
        for id in TRANSPORT {
            let [x, y] = self.expose(id);
            let button = self.rect(id);
            assert!(fits(button, inspector) && button.x >= right - 0.5);
            assert!(button.width >= 27.5 && button.height >= 23.5);
            assert_eq!(hover_name(&self.editor.tree(), x, y), id);
            right = button.x + button.width;
        }
        self.target_palette();
        let palette = self.resize_pane("TilePalette")?;
        let id = self.palette_item(WAVE, ImporterKind::Tile);
        assert!(fits(self.rect(&id), palette));
        assert!(self.editor.tree().iter().any(|(_, n)| text(n).contains("Anim · 4f")));
        Ok(())
    }

    fn resize_pane(&mut self, id: &str) -> Result<UiRect, Box<dyn std::error::Error>> {
        let pane = self.rect(id);
        let split = self.editor.state.dock_split_rects.borrow().iter().rev().find_map(|(path, axis, bounds)| {
            if *axis != SplitAxis::Horizontal || pane.y < bounds.y || pane.y + pane.height > bounds.y + bounds.height + 1.0 { return None; }
            let left = (pane.x - bounds.x).abs() < 2.0;
            let right = (pane.x + pane.width - bounds.x - bounds.width).abs() < 2.0;
            (left ^ right).then(|| (path.clone(), left, *bounds))
        });
        let (path, left, parent) = split.ok_or("missing horizontal Dock splitter")?;
        let from = midpoint(self.rect(&format!("DockSplit_{path}")));
        let total = (parent.width - crate::dock_host::DOCK_SPLIT_PX).max(1.0);
        let desired = if left { 200.0 } else { total - 200.0 };
        self.drag(from, [parent.x + (desired + 0.4) / total * parent.width, from[1]]);
        let resized = self.rect(id);
        assert!((resized.width - 200.0).abs() <= 2.0, "{id} width {}", resized.width);
        Ok(resized)
    }
}

fn assert_square(tree: &UiTree, id: &str) {
    let node = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing decoration {id}")).1;
    assert_eq!(node.style.corner_radius, 0.0, "square decoration {id}");
}
