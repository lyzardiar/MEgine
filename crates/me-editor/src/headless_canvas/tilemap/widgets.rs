//! Widget contracts used by the scripted Editor input.

use super::{Replay, center};
use crate::controls_ctx::hover_name;
use crate::keyboard::EditorKeyInput;
use me_asset::AssetMeta;
use me_base::AssetGuid;
use me_ecs::{LocalTransform, tilemap::CellCoord};
use me_ui::{UiRect, WidgetKind};
use std::{io::Write, path::PathBuf};
use winit::event::{ElementState::{Pressed, Released}, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

impl Replay {
    pub(super) fn palette(&mut self) {
        self.click("Menu_Window");
        self.click("MenuSub_win-panels");
        self.click("Win_TilePalette");
        assert!(self.ui.state.dock.is_tab_active("tile_palette"));
    }

    pub(super) fn create_layer(&mut self) {
        self.click("Menu_GameObject");
        self.click("MenuSub_go-2d");
        self.click("MenuNestedSub_TilemapLayout");
        self.click("Menu_CreateTilemap_Rect");
    }

    pub(super) fn create_layer_from_palette(&mut self) {
        self.click("TilePaletteCreate");
        self.click("Menu_CreateTilemap_Rect");
    }

    pub(super) fn open_asset(&mut self, relative: &str) {
        self.click("Menu_Window");
        self.click("MenuSub_win-panels");
        self.click("Win_Project");
        let path = self.root().join(relative);
        self.ui.state.open_folder(path.parent().unwrap().to_owned());
        let index = self.ui.state.project_items().iter().position(|entry| entry.path == path).expect("asset displayed by Project browser");
        self.click(&format!("ProjItem_{index}"));
        assert_eq!(self.ui.state.selected_asset.as_deref(), Some(path.as_path()));
    }

    pub(super) fn open_selected_asset(&mut self, expected: &str) {
        let path = self.root().join(expected);
        let index = self.ui.state.project_items().iter().position(|entry| entry.path == path).expect("scene displayed by Project browser");
        let id = format!("ProjItem_{index}");
        self.click(&id);
        self.click(&id);
        assert_eq!(self.ui.state.active_scene_path.as_deref(), Some(path.as_path()));
        self.frame_cells();
    }

    pub(super) fn create_tile_from_project(&mut self) {
        let asset = self.ui.state.selected_asset.as_ref().unwrap();
        let index = self.ui.state.project_items().iter().position(|entry| &entry.path == asset).unwrap();
        let point = center(self.rect(&format!("ProjItem_{index}")));
        self.mouse_button(point, MouseButton::Right, Pressed);
        self.mouse_button(point, MouseButton::Right, Released);
        self.click("AssetCreateTileBtn");
        assert!(self.tile_create_is_open());
    }

    pub(super) fn select_blue_slice(&mut self) {
        if !self.has("SpriteSliceSelect_7") { self.click("SpriteSliceListPickBtn"); }
        self.click("SpriteSliceSelect_7");
        assert_eq!(self.ui.state.sprite_import.as_ref().unwrap().selected_slice, 7);
    }

    pub(super) fn create_tile_from_slice(&mut self) {
        const BUTTON: &str = "SpriteSliceCreateTileBtn";
        let panel = crate::sprite_authoring_ui::SLICE_PROPERTIES;
        let clip = self.rect(panel);
        let before = self.rect(BUTTON);
        let inside = |rect: UiRect| rect.y >= clip.y && rect.y + rect.height <= clip.y + clip.height;
        assert!(self.ui.tree().iter().any(|(_, node)| node.name == panel && node.style.clip_children));
        if !inside(before) {
            let cursor = center(clip);
            self.move_to(cursor);
            let tree = self.ui.tree();
            assert_eq!(crate::controls_ctx::region_at(&tree, cursor[0], cursor[1], &[panel]).as_deref(), Some(panel));
            let lines = (cursor[1] - center(before)[1]) / crate::sprite_authoring_ui::ROW;
            let ui = &mut self.ui;
            ui.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut ui.state, &mut ui.app);
        }
        let after = self.rect(BUTTON);
        assert!(inside(after) && after.x >= clip.x && after.x + after.width <= clip.x + clip.width,
            "{BUTTON} stayed outside the Sprite Editor properties clip: {before:?} -> {after:?}, clip {clip:?}");
        writeln!(self.trace, "slice-create-reveal\tbefore={before:?}\tafter={after:?}\tclip={clip:?}").unwrap();
        self.click(BUTTON);
        assert!(self.tile_create_is_open());
    }

    pub(super) fn confirm_new_tile(&mut self, name: &str) -> PathBuf {
        self.fill_tile_name(name);
        self.submit_tile_name();
        assert!(!self.tile_create_is_open(), "valid Tile creation must close its dialog");
        let expected = format!("{name}.tile.ron");
        let path = self.ui.state.asset_index.iter().find(|entry| entry.path.file_name().is_some_and(|file| file == expected.as_str()))
            .expect("new Tile was not indexed").path.clone();
        assert!(path.is_file() && AssetMeta::sidecar_path(&path).is_file(), "Tile and sidecar must be created as a pair");
        path
    }

    pub(super) fn fill_tile_name(&mut self, name: &str) {
        self.click("TileCreateName");
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.text(name);
    }

    pub(super) fn submit_tile_name(&mut self) { self.click("TileCreateConfirm"); }
    pub(super) fn cancel_tile_name(&mut self) { self.click("TileCreateCancel"); }
    pub(super) fn tile_create_is_open(&mut self) -> bool { self.has("TileCreateName") }
    pub(super) fn click_palette_search(&mut self) { self.click("TilePaletteSearch"); }
    pub(super) fn clear_filter(&mut self) { self.click("TilePaletteClearFilter"); }
    pub(super) fn reset_local_transform(&mut self) { self.click("TilemapResetLocalTransform"); }
    pub(super) fn ping_tile(&mut self) { self.click("TilePalettePing"); }

    pub(super) fn target(&mut self, name: &str) {
        self.palette();
        self.click("TilePaletteTarget");
        let layer = self.ui.entity(name);
        self.click(&format!("TilePaletteLayer_{}", layer.to_bits()));
        assert_eq!(self.ui.state.selected, Some(layer));
    }

    pub(super) fn choose_tile(&mut self, label: &str) {
        if !self.ui.state.dock.is_tab_active("tile_palette") { self.palette(); }
        let path = match label { "Red" => super::RED, "Blue" => super::BLUE, _ => panic!("invalid fixture label {label}") };
        let guid = self.guid(path);
        self.click(&format!("TilePaletteTile_{guid}"));
        assert!(self.selection_available(), "selecting a valid Tile should make Ping available");
    }

    pub(super) fn palette_has_thumbnail(&mut self, guid: AssetGuid) -> bool {
        self.has(&format!("TilePaletteTile_{guid}::thumbnail"))
    }

    pub(super) fn tool(&mut self, name: &str) {
        if !self.ui.state.dock.is_tab_active("tile_palette") { self.palette(); }
        self.click(&format!("TilePalette{name}"));
        let tree = self.ui.tree();
        let paint = self.ui.compositor.collect_ui_paint(&tree);
        self.ui.compositor.prepare_views(&mut self.ui.app, &mut self.ui.state, &paint);
    }

    pub(super) fn selection_available(&mut self) -> bool { self.has("TilePalettePing") }

    pub(super) fn assert_selected_asset(&mut self, expected: &std::path::Path) {
        self.ping_tile();
        assert_eq!(self.ui.state.selected_asset.as_deref(), Some(expected), "Palette selection identity after Ping");
        self.palette();
    }

    pub(super) fn palette_search(&mut self) -> String {
        self.ui.tree().iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::TextInput { value, .. } if node.name == "TilePaletteSearch" => Some(value.clone()),
            _ => None,
        }).expect("Palette search input")
    }

    pub(super) fn brush_status(&self) -> String {
        self.ui.state.tile_brush.status(&self.ui.app, &self.ui.state).unwrap_or_else(|| self.ui.state.status_message.clone())
    }

    pub(super) fn hover_cell(&self) -> Option<CellCoord> {
        let status = self.brush_status();
        let (_, coord) = status.split_once("Cell")?;
        let (_, coord) = coord.split_once('(')?;
        let (coord, _) = coord.split_once(')')?;
        let (x, y) = coord.split_once(',')?;
        Some(CellCoord { x: x.trim().parse().ok()?, y: y.trim().parse().ok()? })
    }

    pub(super) fn preview(&self) -> Option<(usize, usize)> {
        let status = self.brush_status();
        if !status.contains("in progress") { return None; }
        let counts = status.split(|ch: char| !ch.is_ascii_digit()).filter_map(|part| part.parse().ok()).collect::<Vec<usize>>();
        let (cells, chunks) = counts.last_chunk::<2>().copied().map(|[cells, chunks]| (cells, chunks))?;
        Some((cells, chunks))
    }

    pub(super) fn brush_captured(&self) -> bool { self.ui.state.tile_brush.captured() }

    pub(super) fn assert_outline(&self, image: &image::RgbaImage, corners: &[[f32; 2]; 4]) {
        for &[x, y] in corners {
            let x = x.round() as i32;
            let y = y.round() as i32;
            let cyan = (-3..=3).any(|dy| (-3..=3).any(|dx| {
                let (col, row) = ((x + dx) as u32, (y + dy) as u32);
                col < image.width() && row < image.height() && {
                    let [red, green, blue, _] = image.get_pixel(col, row).0;
                    green > 150 && blue > 150 && u16::from(red) + 35 < u16::from(green.min(blue))
                }
            }));
            assert!(cyan, "Pick outline missing near projected corner ({x},{y})");
        }
    }

    pub(super) fn focus_lost(&mut self) {
        self.ui.controls.handle_window_focus_lost(&mut self.ui.state, &mut self.ui.app);
    }

    pub(super) fn has_text(&mut self, expected: &str) -> bool {
        let expected = expected.to_lowercase();
        self.ui.tree().iter().any(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } => text.to_lowercase().contains(&expected),
            WidgetKind::Button { label, .. } => label.to_lowercase().contains(&expected),
            _ => false,
        })
    }

    pub(super) fn diagnostic_count(&self, guid: &str) -> usize {
        self.ui.state.console_logs.iter().filter(|entry| entry.message.contains(guid)).count()
    }

    pub(super) fn palette_bounds(&mut self) -> UiRect { self.rect("TilePalette") }

    pub(super) fn scroll_palette(&mut self, lines: f32) {
        let point = center(self.palette_bounds());
        self.move_to(point);
        let tree = self.ui.tree();
        writeln!(self.trace, "palette-wheel\t{lines}").unwrap();
        self.ui.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut self.ui.state, &mut self.ui.app);
    }

    pub(super) fn assert_palette_controls(&mut self, pane: UiRect) {
        let mut previous_bottom = pane.y;
        for name in ["TilePaletteTarget", "TilePalettePaint", "TilePaletteSearch"] {
            let rect = self.rect(name);
            assert!(rect.x >= pane.x - 0.5 && rect.x + rect.width <= pane.x + pane.width + 0.5, "{name} horizontally clipped");
            assert!(rect.y >= previous_bottom - 0.5, "{name} overlaps the previous row");
            let [x, y] = center(rect);
            assert_eq!(hover_name(&self.ui.tree(), x, y), name);
            previous_bottom = rect.y + rect.height;
        }
    }

    pub(super) fn space_pan(&mut self, from: [f32; 2]) {
        let before = self.ui.state.cam_target;
        self.ui.controls.route_key(EditorKeyInput { code: Some(KeyCode::Space), pressed: true, repeat: false, text: None },
            &mut self.ui.state, &mut self.ui.app, None);
        self.pointer(from, Pressed);
        self.pointer([from[0] + 20.0, from[1]], Released);
        self.ui.controls.route_key(EditorKeyInput { code: Some(KeyCode::Space), pressed: false, repeat: false, text: None },
            &mut self.ui.state, &mut self.ui.app, None);
        assert_ne!(self.ui.state.cam_target, before, "Space+left drag should pan Scene");
    }

    pub(super) fn test_other_viewports(&mut self) {
        self.click("ToggleGizmosBtn");
        if !self.has("game_view") { self.open_view("Win_Game"); }
        let game = center(self.rect("game_view"));
        self.pointer(game, Pressed);
        self.pointer(game, Released);
        if !self.has("scene_view") { self.open_view("Win_Scene"); }
        self.frame_cells();
    }

    pub(super) fn open_view(&mut self, id: &str) {
        self.click("Menu_Window");
        self.click("MenuSub_win-panels");
        self.click(id);
    }

    pub(super) fn show_scene_for_play(&mut self) {
        if self.ui.state.dock.maximized.is_some() { self.key(KeyCode::Space, ModifiersState::SHIFT); }
        self.open_view("Win_Scene");
        assert!(self.has_text("Tile editing is available in Edit Mode"), "read-only Tile controls remain visible");
        self.frame_cells();
    }

    pub(super) fn game_tile_stats(&self) -> me_render::tilemap::TilemapStats {
        self.ui.app.world.resource::<crate::compositor::GameFrameStats>().0.expect("Game frame is present").tilemap
    }

    pub(super) fn shift_game_camera(&mut self) {
        let entity = self.ui.entity("MainCamera2D");
        self.ui.app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] += 1.0;
        self.ui.app.tick_edit_only();
    }
}
