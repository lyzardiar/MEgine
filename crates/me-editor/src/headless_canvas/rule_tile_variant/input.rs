//! Query the computed tree and drive the ordinary input handlers.

use super::*;
use crate::{controls_ctx::hover_name, state::OpenMenu};
use me_asset::SpriteKey;
use me_base::AssetGuid;
use me_ui::{UiRect, UiTree, WidgetKind};
use winit::{dpi::PhysicalPosition, event::MouseScrollDelta};

impl Replay {
    pub(super) fn click(&mut self, id: &str) {
        let tree = self.driver.editor.tree();
        let (rect, clip, enabled) = geometry(&tree, id);
        let point = midpoint(rect);
        let hit = hover_name(&tree, point[0], point[1]);
        self.steps.push(json!({"input":"pointer", "control":id, "point":point, "rect":bounds(rect), "clip":bounds(clip), "hit":hit, "button_widget":enabled}));
        assert!(clip.contains(point[0], point[1]), "{id} center clipped: {rect:?} in {clip:?}");
        assert_eq!(hit, id, "covered control {id} at {point:?}");
        self.driver.editor.click_position(point);
    }

    pub(super) fn inspector_click(&mut self, id: &str) {
        self.reveal(id);
        self.click(id);
    }

    pub(super) fn reveal(&mut self, id: &str) {
        for _ in 0..4 {
            let tree = self.driver.editor.tree();
            let (rect, clip, _) = geometry(&tree, id);
            let pane = self.driver.rect("InspectorBody");
            if rect.y >= clip.y - 0.5 && rect.y + rect.height <= clip.y + clip.height + 0.5 { return; }
            let point = midpoint(pane);
            let delta = midpoint(rect)[1] - point[1];
            assert!(delta.abs() > 1.0, "{id} can't fit in Inspector clip");
            self.wheel(point, -delta);
        }
        panic!("{id} was not revealed by Inspector wheel input");
    }

    pub(super) fn wheel(&mut self, point: [f32; 2], scroll_px: f32) {
        self.driver.editor.move_cursor(point);
        let tree = self.driver.editor.tree();
        let editor = &mut self.driver.editor;
        editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, f64::from(scroll_px) * 40.0 / 66.0)),
            Some(&tree), &mut editor.state, &mut editor.app);
        self.steps.push(json!({"input":"wheel", "point":point, "requested_pixels":scroll_px, "inspector_scroll":editor.state.insp_scroll,
            "picker_offset":editor.state.canvas_picker_page}));
    }

    pub(super) fn picker_item(&mut self, anchor: &str, key: impl std::fmt::Display) {
        let id = format!("CanvasPick_{anchor}_{key}");
        for _ in 0..64 {
            if self.driver.has(&id) {
                self.click(&id);
                assert_eq!(self.driver.editor.state.open_menu, OpenMenu::None, "{id} did not close picker");
                return;
            }
            let rect = self.driver.rect("ActivePopoverMenu");
            let before = self.driver.editor.state.canvas_picker_page;
            self.wheel(midpoint(rect), -66.0);
            if self.driver.editor.state.canvas_picker_page == before { break; }
        }
        panic!("picker {anchor} omitted stable choice {id}");
    }

    pub(super) fn narrow(&mut self) -> VerifyResult {
        let pane = self.driver.narrow("RuleTileVariantInspector")?;
        self.steps.push(json!({"input":"dock splitter drag", "panel":"RuleTileVariantInspector", "bounds":bounds(pane)}));
        Ok(())
    }

    pub(super) fn preview_geometry(&mut self, tree: &UiTree, image: &image::RgbaImage, frame: &str, sheet: AssetGuid, dormant: bool) {
        let pane = geometry(tree, "InspectorBody").0;
        assert!((pane.width - 200.0).abs() < 0.1, "expected 200 px Inspector: {pane:?}");
        let mut fields = vec!["RuleTileVariant::preview_title", "RuleTileVariant::preview_base", "RuleTileVariant::preview_rule",
            "RuleTileVariant::preview::base_label", "RuleTileVariant::preview::override_label", "RuleTileVariant::preview::override::thumbnail",
            "RuleTileVariant::preview::override::name", "RuleTileVariant::preview::final_label"];
        if !dormant {
            fields.extend(["RuleTileVariant::preview::base::thumbnail", "RuleTileVariant::preview::base::name", "RuleTileVariant::preview::final::thumbnail",
                "RuleTileVariant::preview::final::name", "RuleTileVariant::preview::final_source", "RuleTileVariant::preview::sampling"]);
        }
        let mut rows = Vec::new();
        for id in fields {
            let (rect, clip) = visible_geometry(tree, id);
            rows.push(json!({"id":id, "rect":bounds(rect), "clip":bounds(clip)}));
        }
        let mut labels = vec![preview_label(tree, "RuleTileVariant::preview_rule", "Rule ID 10")];
        let mut thumbnails = Vec::new();
        for (role, slice_id, rgba) in [("base", 2, super::observations::BLUE), ("override", 6, super::observations::CYAN), ("final", 6, super::observations::CYAN)] {
            if dormant && role != "override" { continue; }
            let id = format!("RuleTileVariant::preview::{role}::thumbnail");
            thumbnails.push(self.thumbnail_sample(tree, image, &id, SpriteKey { guid: sheet, slice_id }, rgba));
        }
        if dormant {
            labels.push(preview_label(tree, "RuleTileVariant::preview::status_0", "Dormant · Rule missing"));
            labels.push(preview_label(tree, "RuleTileVariant::preview::final_value", "—"));
            assert!(!tree.iter().any(|(_, node)| node.name == "RuleTileVariant::preview::final::thumbnail" || node.name == "RuleTileVariant::preview::placeholder"), "dormant slot produced a final image");
        } else {
            labels.push(preview_label(tree, "RuleTileVariant::preview::final_source", "From override"));
        }
        self.steps.push(json!({"checkpoint":"slot-preview-geometry", "editor_png":frame, "asset_index_generation":self.asset_revision(),
            "slot_id":10, "dormant":dormant, "inspector":bounds(pane), "fields":rows, "labels":labels, "thumbnails":thumbnails}));
    }

    pub(super) fn thumbnail_sample(&self, tree: &UiTree, image: &image::RgbaImage, id: &str, sprite: SpriteKey, expected: [u8; 4]) -> Value {
        let (rect, clip) = visible_geometry(tree, id);
        let view = tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::ViewportSlot { view_id, .. } if node.name == id => Some(*view_id),
            _ => None,
        }).unwrap_or_else(|| panic!("{id} omitted its Sprite viewport"));
        let expected_view = crate::timeline_2d_panel::thumbnail_id(&self.driver.editor.state, sprite.guid, sprite.slice_id);
        let point = [(rect.x + rect.width * 0.375).floor() as u32, (rect.y + rect.height * 0.375).floor() as u32];
        assert!(clip.contains(point[0] as f32 + 0.5, point[1] as f32 + 0.5), "{id} sample is clipped");
        let rgba = super::observations::pixel(image, point);
        assert_eq!(Some(view), expected_view, "{id} selected the wrong SpriteKey {sprite:?}");
        assert_eq!(rgba, expected, "{id} original frame pixel at {point:?}");
        json!({"id":id, "sprite_guid":sprite.guid.to_string(), "slice_id":sprite.slice_id, "view_id":view,
            "point":point, "rgba":rgba, "rect":bounds(rect), "clip":bounds(clip)})
    }

    pub(super) fn disabled_pointer(&mut self, id: &str, press: bool) {
        let disabled = format!("{id}::disabled");
        self.reveal(&disabled);
        let tree = self.driver.editor.tree();
        let (rect, clip, button) = geometry(&tree, &disabled);
        let point = midpoint(rect);
        let hit = hover_name(&tree, point[0], point[1]);
        self.steps.push(json!({"input":"disabled pointer", "control":id, "rect":bounds(rect), "clip":bounds(clip),
            "point":point, "hit":hit, "button_widget":button, "pressed":press}));
        assert!(!button && hit != id, "{id} remained actionable in Play/Pause");
        if press { self.driver.editor.click_position(point); }
    }

    pub(super) fn hit_geometry(&mut self, ids: &[&str]) {
        for &id in ids {
            self.reveal(id);
            let tree = self.driver.editor.tree();
            let (rect, clip, enabled) = geometry(&tree, id);
            let center = midpoint(rect);
            let hit = hover_name(&tree, center[0], center[1]);
            assert!(rect.x >= clip.x - 0.5 && rect.x + rect.width <= clip.x + clip.width + 0.5, "{id} horizontally clipped");
            assert!(enabled && rect.height >= 23.9, "{id} is unavailable or shorter than 24 px: {rect:?}");
            assert_eq!(hit, id, "{id} center");
            let outside = [[rect.x - 0.75, center[1]], [rect.x + rect.width + 0.75, center[1]]];
            for point in outside {
                let actual = hover_name(&tree, point[0], point[1]);
                let before = (self.asset_revision(), self.driver.history(), self.driver.editor.state.selected_asset.clone());
                self.steps.push(json!({"input":"edge pointer", "control":id, "rect":bounds(rect), "clip":bounds(clip), "center":center,
                    "center_hit":hit, "button_widget":enabled, "point":point, "hit":actual}));
                assert_ne!(actual, id, "{id} accepted a point outside its bounds");
                self.driver.editor.click_position(point);
                assert_eq!((self.asset_revision(), self.driver.history(), self.driver.editor.state.selected_asset.clone()), before, "outside {id} performed an authoring action");
                assert_eq!(self.driver.editor.state.open_menu, OpenMenu::None, "outside {id} opened a menu");
            }
        }
    }

    pub(super) fn inspect_asset(&mut self, path: &str) {
        self.driver.panel("Win_Project");
        let asset = self.driver.root().join(path);
        self.driver.editor.state.open_folder(asset.parent().expect("fixture asset parent").to_owned());
        let id = self.driver.project_item(&asset);
        for _ in 0..32 {
            let tree = self.driver.editor.tree();
            if let Some(rect) = crate::controls_ctx::find_named_rect(&tree, &id) {
                let [x, y] = midpoint(rect);
                if hover_name(&tree, x, y) == id { break; }
            }
            let project = self.driver.rect("ProjectMain");
            let grid = self.driver.rect(&crate::project_panel::project_grid_id(&self.driver.editor.state));
            let point = midpoint(if grid.height > 0.0 { grid } else { project });
            let before = self.driver.editor.state.project_scroll;
            self.wheel(point, -44.0);
            if before == self.driver.editor.state.project_scroll { break; }
        }
        self.click(&id);
        assert_eq!(self.driver.editor.state.selected_asset.as_deref(), Some(asset.as_path()));
        self.steps.push(json!({"input":"Project asset pointer", "path":path, "focus_panel":format!("{:?}", self.driver.editor.state.focus_panel)}));
    }

    pub(super) fn scene_click(&mut self, cell: [i32; 2]) -> [f32; 2] {
        let layer = self.driver.entity_layer();
        let grid = me_scene::transaction::tilemap_target_geometry(&self.driver.editor.app.world, layer).expect("fixture grid");
        let center = grid.cell_world_center(me_ecs::tilemap::CellCoord::new(cell[0], cell[1])).expect("fixture grid center");
        let point = self.driver.scene_point(center);
        self.driver.editor.click_position(point);
        self.steps.push(json!({"input":"Scene pointer", "cell":cell, "point":point, "scene_history":self.driver.history()}));
        point
    }
}

pub(super) fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn visible_geometry(tree: &UiTree, id: &str) -> (UiRect, UiRect) {
    let (rect, clip, button) = geometry(tree, id);
    assert!(!button && rect.width > 0.0 && rect.height > 0.0 && rect.x >= clip.x - 0.1 && rect.y >= clip.y - 0.1
        && rect.x + rect.width <= clip.x + clip.width + 0.1 && rect.y + rect.height <= clip.y + clip.height + 0.1, "{id} is clipped: {rect:?} in {clip:?}");
    (rect, clip)
}

fn preview_label(tree: &UiTree, prefix: &str, expected: &str) -> Value {
    let id = tree.iter().find_map(|(_, node)| (node.name.starts_with(prefix)
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected)).then_some(node.name.as_str()))
        .unwrap_or_else(|| panic!("{prefix} omitted {expected:?}"));
    let (rect, clip) = visible_geometry(tree, id);
    json!({"id":id, "text":expected, "rect":bounds(rect), "clip":bounds(clip)})
}

fn midpoint(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

pub(super) fn geometry(tree: &UiTree, id: &str) -> (UiRect, UiRect, bool) {
    let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing control {id}"));
    let rect = node.computed_rect;
    let mut clip = UiRect { x: 0.0, y: 0.0, width: WINDOW[0] as f32, height: WINDOW[1] as f32 };
    let mut parent = node.parent;
    while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
        if ancestor.style.clip_children {
            let b = ancestor.computed_rect;
            let right = (clip.x + clip.width).min(b.x + b.width);
            let bottom = (clip.y + clip.height).min(b.y + b.height);
            clip.x = clip.x.max(b.x);
            clip.y = clip.y.max(b.y);
            clip.width = (right - clip.x).max(0.0);
            clip.height = (bottom - clip.y).max(0.0);
        }
        parent = ancestor.parent;
    }
    (rect, clip, matches!(node.kind, WidgetKind::Button { .. }))
}
