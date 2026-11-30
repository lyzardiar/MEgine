//! Source-pixel slice authoring in the central Sprite Editor dock.

use crate::canvas_preview::{PreviewCamera, PreviewTransform};
use crate::inspector_2d::{action, picker};
use crate::sprite_draft_feedback::{edit_field, guarded_action};
use crate::kit;
use crate::sprite_authoring_ui::leave::{self, Leave};
use crate::sprite_importer::{EDITOR_VIEW_ID, SpriteImportDraft, apply_draft};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{SpriteImportSettings, SpriteMode, SpriteSlice};
use std::path::PathBuf;
use me_ui::{FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

mod validation;

const RECT_FIELDS: [&str; 4] = ["SliceRectX", "SliceRectY", "SliceRectW", "SliceRectH"];
const BORDER_FIELDS: [&str; 4] = ["SliceLeft", "SliceBottom", "SliceRight", "SliceTop"];
const PIVOT_FIELDS: [&str; 2] = ["SlicePivotX", "SlicePivotY"];
const PIVOTS: &[&str] = &["Inherit", "Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right", "Custom"];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    use crate::sprite_authoring_ui as layout;
    let panel = tree.spawn("SpriteEditorPane", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let Some(draft) = &state.sprite_import else { return panel };
    let settings = &draft.settings;
    let selected = settings.slices.iter().find(|slice| slice.id == draft.selected_slice);
    let wide = w >= 760.0;
    let compact = w < 520.0;

    let title = kit::row(tree, "SpriteEditorHeader", layout::HEADER, 6.0, [6.0; 2]);
    layout::title(tree, state, title, "SpriteEditorTitle", &draft.path().file_name().unwrap_or_default().to_string_lossy(), draft.path());
    layout::action_enabled(tree, state, title, "SpriteEditorApplyBtn", "Apply", draft.can_apply());
    action(tree, state, title, "SpriteEditorCancelBtn", "Cancel");
    tree.add_child(panel, title);

    let mut used_h = layout::HEADER;
    if state.sprite_ui.leave.is_some() {
        let leave = kit::row(tree, "SpriteEditorLeave", layout::HEADER, 3.0, [6.0; 2]);
        let note = kit::text_grow(tree, "SpriteEditorLeaveNote", "Unapplied changes", 11.0, pk::WARN, FontKind::Sans);
        tree.add_child(leave, note);
        layout::action_enabled(tree, state, leave, "SpriteLeaveApply", "Apply", validation.is_none());
        action(tree, state, leave, "SpriteLeaveDiscard", "Discard");
        action(tree, state, leave, "SpriteLeaveStay", "Stay");
        tree.add_child(panel, leave);
        used_h += layout::HEADER;
    }

    let toolbar = kit::row(tree, "SpriteEditorToolbar", layout::HEADER, 3.0, [6.0; 2]);
    if !wide {
        let caption = selected.map_or_else(|| "Slices".into(), |slice| format!("Slices · {} #{}", slice.name, slice.id));
        let button = crate::insp_widgets::picker_field(tree, state, "SpriteSliceListPickBtn", None, &caption, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some("SpriteSliceListPickBtn"));
        tree.add_child(toolbar, button);
        layout::hint(state, "SpriteSliceListPickBtn", &caption, draft.path());
    }
    if wide { tools(tree, state, toolbar, draft); }
    action(tree, state, toolbar, "SpriteSliceFitBtn", "Fit");
    action(tree, state, toolbar, "SpriteSliceOneToOneBtn", "1:1");
    if compact {
        let more = kit::text_btn(tree, state, "SpriteSliceMoreBtn", None, "…", false, layout::ROW, true, false, pk::HI);
        tree.add_child(toolbar, more);
    }
    tree.add_child(panel, toolbar);
    used_h += layout::HEADER;
    if !compact && !wide {
        let second = kit::row(tree, "SpriteEditorTools", layout::HEADER, 3.0, [6.0; 2]);
        tools(tree, state, second, draft);
        tree.add_child(panel, second);
        used_h += layout::HEADER;
    }
    if let Some([cw, ch]) = draft.grid {
        used_h += grid_options(tree, state, panel, w, draft, [cw, ch]);
    }

    let side = if wide { 240.0 } else { w };
    let list = if wide { 160.0 } else { 0.0 };
    let view_w = if wide { w - side - list } else { w };
    let free_h = (h - used_h).max(0.0);
    let view_h = if wide { free_h } else { free_h * 0.48 };
    let body = tree.spawn("SpriteEditorBody", WidgetKind::Panel, UiStyle { direction: if wide { FlexDir::Row } else { FlexDir::Column }, width: Some(w), height: Some(free_h), gap: 0.0, flex_shrink: 0.0, clip_children: true, ..Default::default() });
    tree.add_child(panel, body);
    if wide {
        let sidebar = tree.spawn(layout::SLICE_LIST, WidgetKind::Panel, UiStyle { width: Some(list), height: Some(free_h), flex_shrink: 0.0, clip_children: true, border_color: pk::LINE, border_width: 1.0, ..Default::default() });
        tree.add_child(body, sidebar);
        let list_content = layout::content(tree, sidebar, "SpriteSliceListContent", list, state.sprite_ui.list_scroll, 5.0);
        let heading = kit::text(tree, "SpriteSliceListTitle", "Slices", 12.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(list_content, heading);
        for slice in &settings.slices {
            let id = format!("SpriteSliceSelect_{}", slice.id);
            let label = format!("{} #{}", slice.name, slice.id);
            let button = kit::text_btn(tree, state, &id, None, &label, false, layout::LIST_ROW, false, slice.id == draft.selected_slice, pk::HI);
            let style = tree.get(button).unwrap().style;
            tree.set_style(button, UiStyle { width: Some(list - 10.0), ..style });
            tree.add_child(list_content, button);
            layout::hint(state, &id, &label, draft.path());
        }
    }
    let view = tree.spawn("SpriteSliceCanvas", WidgetKind::ViewportSlot { view_id: EDITOR_VIEW_ID, title: "Sprite source".into() }, UiStyle { width: Some(view_w), height: Some(view_h), clip_children: true, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default() });
    let canvas = UiRect { x: 0.0, y: 0.0, width: view_w, height: view_h };
    let transform = draft.preview_transform(canvas);
    let dpi = crate::game_input::game_viewport_metrics(&app.world).dpi_scale;
    if let Some([cw, ch]) = draft.grid {
        for rect in visible_grid_rects(draft.source_size, [cw, ch], canvas, transform).take(4096) {
            overlay(tree, view, "Grid", transform.rect(rect.map(|side| side as f32)), pk::IC_CANVAS, true);
        }
    } else {
        for slice in settings.slices.iter().take(4096) {
            let bounds = transform.rect(slice.rect_px.map(|side| side as f32));
            let chosen = slice.id == draft.selected_slice;
            overlay(tree, view, "Rect", bounds, if chosen { pk::WARN } else { pk::RECT_OUTLINE }, true);
            if chosen { draw_handles(tree, view, canvas, bounds, slice, settings, draft.show_border, dpi); }
        }
    }
    tree.add_child(body, view);
    let props = tree.spawn(layout::SLICE_PROPERTIES, WidgetKind::Panel, UiStyle { width: Some(side), height: Some(free_h - if wide { 0.0 } else { view_h }), flex_shrink: 0.0, clip_children: true, border_width: 1.0, border_color: pk::LINE, ..Default::default() });
    tree.add_child(body, props);
    let content = layout::content(tree, props, "SpriteSlicePropertyContent", side, state.sprite_ui.properties_scroll, 6.0);
    for (i, error) in draft.diagnostics().enumerate() {
        layout::error(tree, content, &format!("SpriteSliceValidation_{i}"), &error);
    }
    if let Some(slice) = selected { properties(tree, state, content, slice, draft, !wide && !compact); }
    panel
}

fn tools(tree: &mut UiTree, state: &EditorState, row: UiNodeId, draft: &SpriteImportDraft) {
    for (id, label, enabled) in tool_actions(draft) {
        crate::sprite_authoring_ui::action_enabled(tree, state, row, id, label, enabled);
    }
}

fn tool_actions(draft: &SpriteImportDraft) -> [(&'static str, &'static str, bool); 5] {
    [
        ("SpriteSliceCreateBtn", if draft.create_rect { "Drag to Create" } else { "Create Rect" }, true),
        ("SpriteSliceGridBtn", "Grid Slice…", true),
        ("SpriteSliceBorderToggle", if draft.show_border { "Hide Border" } else { "Show Border" }, true),
        ("SpriteSliceUndoBtn", "Undo", !draft.undo.is_empty()),
        ("SpriteSliceRedoBtn", "Redo", !draft.redo.is_empty()),
    ]
}

fn grid_options(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, width: f32, draft: &SpriteImportDraft, [cw, ch]: [u32; 2]) -> f32 {
    let [iw, ih] = draft.source_size;
    let compact = width < 520.0;
    let height = if compact { 79.0 } else { 61.0 };
    let grid = tree.spawn("SpriteGridOptions", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), height: Some(height), gap: 2.0, pad: Some([6.0, 2.0, 6.0, 2.0]), fill_color: pk::INPUT, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(panel, grid);
    let inputs = columns(tree, grid, "SpriteGridFields", 2);
    for (cell, (id, label, value)) in inputs.into_iter().zip([("SliceCellW", "Cell W", cw), ("SliceCellH", "Cell H", ch)]) {
        let invalid = draft.field_raw(id);
        edit_field(tree, state, cell, id, label, invalid.unwrap_or(&value.to_string()), invalid.is_some());
    }
    let actions = kit::row(tree, "SpriteGridActions", 24.0, 3.0, [0.0; 2]);
    guarded_action(tree, state, actions, "SpriteSliceUseGridBtn", "Use Grid", ["SliceCellW", "SliceCellH"].into_iter().all(|id| draft.field_raw(id).is_none()));
    action(tree, state, actions, "SpriteSliceCancelGridBtn", "Cancel Grid");
    let desc = format!("{} columns × {} rows · right margin {} px · bottom margin {} px", iw / cw, ih / ch, iw % cw, ih % ch);
    if !compact {
        let summary = kit::text_grow(tree, "SpriteGridSummary", &desc, 11.0, pk::MUTED, FontKind::Sans);
        tree.add_child(actions, summary);
    }
    tree.add_child(grid, actions);
    if compact {
        let summary = kit::text(tree, "SpriteGridSummary", &desc, 11.0, pk::MUTED, FontKind::Sans, Some((width - 12.0).max(1.0)));
        tree.add_child(grid, summary);
    }
    height
}

fn columns(tree: &mut UiTree, parent: UiNodeId, id: &str, count: usize) -> Vec<UiNodeId> {
    let width = (crate::sprite_authoring_ui::inner_width(tree, parent) - 6.0 * (count - 1) as f32) / count as f32;
    let row = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 6.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, row);
    (0..count).map(|_| {
        let cell = tree.spawn(format!("{id}::cell"), WidgetKind::Panel, UiStyle { width: Some(width), flex_shrink: 0.0, ..Default::default() });
        tree.add_child(row, cell);
        cell
    }).collect()
}

fn properties(tree: &mut UiTree, state: &EditorState, props: UiNodeId, slice: &SpriteSlice, draft: &SpriteImportDraft, two_columns: bool) {
    use crate::sprite_authoring_ui as layout;
    let width = layout::inner_width(tree, props);
    let name = draft.field_raw("SliceName");
    edit_field(tree, state, props, "SliceName", "Name", name.unwrap_or(&slice.name), name.is_some());
    let mut rows = Vec::new();
    rows.extend(RECT_FIELDS.into_iter().zip(["X (px)", "Y (px)", "Width (px)", "Height (px)"]).zip(slice.rect_px).map(|((id, label), v)| (id, label, v.to_string())));
    let pivot = slice.pivot.unwrap_or(draft.settings.pivot);
    let border = slice.border.unwrap_or(draft.settings.border);
    picker(tree, state, props, "SpriteSlicePivotPickBtn", "Pivot", if slice.pivot.is_some() { "Custom / Preset" } else { "Inherit" });
    rows.extend(PIVOT_FIELDS.into_iter().zip(["Pivot X", "Pivot Y"]).zip(pivot).map(|((id, label), v)| (id, label, v.to_string())));
    rows.extend(BORDER_FIELDS.into_iter().zip(["Left (px)", "Bottom (px)", "Right (px)", "Top (px)"]).zip(border).map(|((id, label), v)| (id, label, v.to_string())));
    for pair in rows.chunks(if two_columns { 2 } else { 1 }) {
        let cells = if two_columns { columns(tree, props, pair[0].0, 2) } else { vec![props] };
        for (cell, (id, label, value)) in cells.into_iter().zip(pair) {
            let invalid = draft.field_raw(id);
            edit_field(tree, state, cell, id, label, invalid.unwrap_or(value), invalid.is_some());
        }
    }
    layout::buttons(tree, state, props, "SlicePropertyActions", width, &[
        ("SpriteSliceBorderInheritBtn", if slice.border.is_none() { "Custom Border" } else { "Inherit Border" }),
        ("SpriteSliceDeleteBtn", "Remove"),
    ]);
    let saved = crate::canvas_preview::asset_meta(draft.path()).is_some_and(|meta| meta.sprite.slices.iter().any(|saved| saved.id == slice.id));
    if !state.is_playing && saved {
        layout::buttons(tree, state, props, "SpriteSliceCreation", width, &[("SpriteSliceCreateTileBtn", "Create Tile…"), ("SpriteSliceCreateRuleTileBtn", "Create Rule Tile…")]);
    } else {
        let row = kit::row(tree, "SpriteSliceCreation", 24.0, 3.0, [0.0; 2]);
        tree.add_child(props, row);
        layout::action_enabled(tree, state, row, "SpriteSliceCreateTileBtn", "Create Tile…", false);
        layout::action_enabled(tree, state, row, "SpriteSliceCreateRuleTileBtn", "Create Rule Tile…", false);
    }
}

fn overlay(tree: &mut UiTree, parent: UiNodeId, name: &str, [x, y, w, h]: [f32; 4], color: [f32; 4], border: bool) {
    let style = &tree.get(parent).unwrap().style;
    if x + w <= 0.0 || y + h <= 0.0 || x >= style.width.unwrap() || y >= style.height.unwrap() { return; }
    let node = tree.spawn(format!("SpriteSliceCanvas::{name}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w.max(0.0)), height: Some(h.max(0.0)), overlay: true, corner_radius: 0.0, fill_color: if border { [0.0; 4] } else { color }, border_color: color, border_width: if border { 1.0 } else { 0.0 }, ..Default::default() });
    tree.add_child(parent, node);
}

const HANDLES: [([f32; 2], [i8; 2]); 8] = [
    ([0.0, 0.0], [-1, -1]), ([0.5, 0.0], [0, -1]), ([1.0, 0.0], [1, -1]), ([0.0, 0.5], [-1, 0]),
    ([1.0, 0.5], [1, 0]), ([0.0, 1.0], [-1, 1]), ([0.5, 1.0], [0, 1]), ([1.0, 1.0], [1, 1]),
];

fn draw_handles(tree: &mut UiTree, view: UiNodeId, canvas: UiRect, [x, y, w, h]: [f32; 4], slice: &SpriteSlice, settings: &SpriteImportSettings, show_border: bool, dpi: f32) {
    let [px, py] = slice.pivot.unwrap_or(settings.pivot);
    let (px, py) = (x + w * px, y + h * (1.0 - py));
    overlay(tree, view, "PivotX", [px - 6.0 * dpi, py, 13.0 * dpi, dpi], pk::IC_CANVAS, false);
    overlay(tree, view, "PivotY", [px, py - 6.0 * dpi, dpi, 13.0 * dpi], pk::IC_CANVAS, false);
    for ([hx, hy], _) in HANDLES {
        overlay(tree, view, "Handle", [x + w * hx - 2.0 * dpi, y + h * hy - 2.0 * dpi, 5.0 * dpi, 5.0 * dpi], pk::WARN, false);
    }
    if show_border {
        let border = slice.border.unwrap_or(settings.border);
        let [l, b, r, t] = border;
        let [left, bottom, right, top] = border_lines([x, y, w, h], slice.rect_px, border);
        for (edge, xx, yy, value) in [("L", left, y + 2.0, l), ("R", right, y + h - 18.0, r)] {
            if xx + dpi <= 0.0 || xx >= canvas.width || y + h <= 0.0 || y >= canvas.height { continue; }
            for dy in visible_dashes(y, h, canvas.height, dpi) {
                overlay(tree, view, "BorderV", [xx, y + dy, dpi, (h - dy).clamp(0.0, 4.0 * dpi)], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx + 3.0, yy]);
        }
        for (edge, xx, yy, value) in [("T", x + w * 0.75, top, t), ("B", x + w * 0.25, bottom, b)] {
            if yy + dpi <= 0.0 || yy >= canvas.height || x + w <= 0.0 || x >= canvas.width { continue; }
            for dx in visible_dashes(x, w, canvas.width, dpi) {
                overlay(tree, view, "BorderH", [x + dx, yy, (w - dx).clamp(0.0, 4.0 * dpi), dpi], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx, yy + 3.0]);
        }
    }
}

fn border_lines([x, y, w, h]: [f32; 4], [_, _, iw, ih]: [u32; 4], [l, b, r, t]: [f32; 4]) -> [f32; 4] {
    let (sx, sy) = (w / iw.max(1) as f32, h / ih.max(1) as f32);
    [x + l * sx, y + h - b * sy, x + w - r * sx, y + t * sy]
}

fn visible_dashes(start: f32, length: f32, extent: f32, dpi: f32) -> impl Iterator<Item = f32> {
    let step = 8.0 * dpi;
    let first = (-start / step).floor().max(0.0) as u32;
    let last = ((extent - start).min(length) / step).ceil().max(0.0) as u32;
    (first..last).map(move |i| i as f32 * step)
}

fn border_label(tree: &mut UiTree, view: UiNodeId, edge: &str, value: f32, position: [f32; 2]) {
    let label = kit::text(tree, format!("SpriteSliceCanvas::Border{edge}Label"), &format!("{edge} {value} px"), 10.0, pk::IC_CANVAS, me_ui::FontKind::SansSemibold, None);
    let viewport = &tree.get(view).unwrap().style;
    let [width, height] = [viewport.width, viewport.height].map(|side| side.unwrap_or(0.0));
    let style = &mut tree.get_mut(label).unwrap().style;
    style.absolute_pos = Some([(width - style.width.unwrap_or(0.0)).max(0.0).min(position[0].max(0.0)), (height - 15.0).max(0.0).min(position[1].max(0.0))]);
    style.overlay = true;
    tree.add_child(view, label);
}

fn visible_grid_rects(source: [u32; 2], [cw, ch]: [u32; 2], canvas: UiRect, transform: PreviewTransform) -> impl Iterator<Item = [u32; 4]> {
    let lo = transform.to_source([0.0; 2]);
    let hi = transform.to_source([canvas.width, canvas.height]);
    let [xs, ys] = std::array::from_fn(|axis| {
        let cells = [cw, ch][axis];
        let count = source[axis] / cells;
        let start = ((lo[axis] / cells as f32).floor() as u32).min(count);
        let end = ((hi[axis] / cells as f32).ceil() as u32).min(count);
        start..end
    });
    ys.flat_map(move |y| xs.clone().map(move |x| [x * cw, y * ch, cw, ch]))
}

fn grid_rects([w, h]: [u32; 2], [cw, ch]: [u32; 2]) -> impl Iterator<Item = [u32; 4]> {
    (0..h / ch).flat_map(move |y| (0..w / cw).map(move |x| [x * cw, y * ch, cw, ch]))
}

pub(crate) fn picker_entries(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::item;
    let draft = state.sprite_import.as_ref()?;
    match picker {
        "SpriteSliceListPickBtn" => {
            let page = state.canvas_picker_page;
            let start = page * 14;
            let mut entries: Vec<_> = draft.settings.slices.iter().skip(start).take(14).map(|s| item(format!("SpriteSliceSelect_{}", s.id), None, format!("{} #{}", s.name, s.id), "")).collect();
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if start + 14 < draft.settings.slices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            Some(entries)
        }
        "SpriteSliceMoreBtn" => Some(tool_actions(draft).into_iter().map(|(id, label, enabled)| crate::menu_engine::item_ex(id, None, label, "", enabled, false)).collect()),
        "SpriteSlicePivotPickBtn" => Some(PIVOTS.iter().enumerate().map(|(i, text)| item(format!("SpriteSlicePivot_{i}"), None, *text, "")).collect()),
        _ => None,
    }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if leave::command(name, state, app) { return true; }
    if name == "SpriteEditorApplyBtn" {
        if !apply(state, app) { state.sprite_ui.properties_scroll = 0.0; }
        return true;
    }
    if name == "SpriteEditorCancelBtn" {
        leave::finish(state, Leave::Close);
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        state.focus_panel = crate::state::FocusPanel::Scene;
        state.viewport_tab = crate::state::ViewportTab::Scene;
        return true;
    }
    let Some(draft) = state.sprite_import.as_mut() else { return false };
    if let Some(raw_id) = name.strip_prefix("SpriteSliceSelect_") && let Ok(id) = raw_id.parse() {
        draft.selected_slice = id;
        state.sprite_ui.properties_scroll = 0.0;
        return true;
    }
    if let Some(index) = name.strip_prefix("SpriteSlicePivot_").and_then(|s| s.parse::<usize>().ok()) {
        let inherited = draft.settings.pivot;
        let mut candidate = draft.settings.clone();
        if let Some(slice) = candidate.slices.iter_mut().find(|slice| slice.id == draft.selected_slice) {
            slice.pivot = match index { 0 => None, 1..=9 => Some([((index - 1) % 3) as f32 * 0.5, ((index - 1) / 3) as f32 * 0.5]), _ => Some(slice.pivot.unwrap_or(inherited)) };
            if set_geometry(draft, candidate) {
                for field in PIVOT_FIELDS { draft.field_result(field, "", None); }
            }
        }
        return true;
    }
    if let Some(id) = name.strip_prefix("CanvasEdit_Slice") {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == name.strip_prefix("CanvasEdit_") { return true; }
        if let Some(value) = field_value(draft, &format!("Slice{id}")) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = name.strip_prefix("CanvasEdit_").map(str::to_owned);
            state.numeric_draft = value;
            state.canvas_replace_draft = true;
        }
        return true;
    }
    match name {
        "SpriteSliceListPickBtn" | "SpriteSlicePivotPickBtn" | "SpriteSliceMoreBtn" => {
            state.open_menu = OpenMenu::CanvasPicker;
            state.canvas_picker = Some(name.into());
            state.canvas_picker_page = 0;
        }
        "SpriteSliceCreateBtn" => { draft.create_rect = !draft.create_rect; draft.grid = None; draft.clear_grid_fields(); }
        "SpriteSliceGridBtn" => {
            draft.grid = Some([16, 12]);
            draft.create_rect = false;
            state.sprite_ui.grid_anchor = state.sprite_ui.target.clone();
        }
        "SpriteSliceCancelGridBtn" | "SpriteSliceUseGridBtn" => {
            if name == "SpriteSliceUseGridBtn" { apply_grid(draft); } else { draft.grid = None; draft.clear_grid_fields(); draft.error = None; }
            state.sprite_ui.target = state.sprite_ui.grid_anchor.take();
        }
        "SpriteSliceFitBtn" => draft.preview = PreviewCamera::default(),
        "SpriteSliceOneToOneBtn" => draft.preview = PreviewCamera::one_to_one(),
        "SpriteSliceBorderToggle" => draft.show_border = !draft.show_border,
        "SpriteSliceBorderInheritBtn" => {
            let border = draft.settings.border;
            let mut candidate = draft.settings.clone();
            if let Some(slice) = candidate.slices.iter_mut().find(|slice| slice.id == draft.selected_slice) {
                slice.border = slice.border.is_none().then_some(border);
                if set_geometry(draft, candidate) {
                    for field in BORDER_FIELDS { draft.field_result(field, "", None); }
                }
            }
        }
        "SpriteSliceDeleteBtn" => {
            draft.checkpoint();
            draft.settings.slices.retain(|slice| slice.id != draft.selected_slice);
            draft.clear_removed_fields();
            draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id);
        }
        "SpriteSliceUndoBtn" => history(draft, false),
        "SpriteSliceRedoBtn" => history(draft, true),
        _ => return false,
    }
    true
}

pub(crate) fn apply(state: &mut EditorState, app: &mut App) -> bool {
    let Some(path) = state.sprite_import.as_ref().map(|draft| draft.path().to_owned()) else { return false };
    apply_checked(state, app, &path)
}

pub(crate) fn apply_checked(state: &mut EditorState, app: &mut App, path: &std::path::Path) -> bool {
    let Some(draft) = state.sprite_import.as_mut().filter(|draft| draft.path() == path && draft.can_apply()) else { return false };
    let removed = removed_references(draft, app);
    if !removed.is_empty() && !draft.confirm_removed {
        draft.confirm_removed = true;
        draft.error = Some(format!("Apply again to remove slices used by: {}", removed.join(", ")));
        return false;
    }
    apply_draft(state, path)
}

fn removed_references(draft: &SpriteImportDraft, app: &mut App) -> Vec<String> {
    let Some(meta) = crate::canvas_preview::asset_meta(draft.path()) else { return Vec::new() };
    let ids: Vec<_> = meta.sprite.slices.iter().filter(|old| !draft.settings.slices.iter().any(|slice| slice.id == old.id)).map(|slice| slice.id).collect();
    if ids.is_empty() { return Vec::new(); }
    let mut result = Vec::new();
    for (name, sprite, image) in app.world.query::<(&me_scene::SceneName, Option<&me_render::SpriteRenderer>, Option<&me_scene::UiImage>)>().iter(&app.world) {
        let sprite = sprite.filter(|sprite| sprite.sprite_guid == Some(meta.guid)).map(|sprite| sprite.sprite_slice_id);
        let image = image.filter(|image| image.sprite_guid == Some(meta.guid)).map(|image| image.sprite_slice_id);
        for id in [sprite, image].into_iter().flatten().filter(|id| ids.contains(id)) { result.push(format!("{} (#{id})", name.0)); }
    }
    result
}

fn history(draft: &mut SpriteImportDraft, redo: bool) {
    let (from, to) = if redo { (&mut draft.redo, &mut draft.undo) } else { (&mut draft.undo, &mut draft.redo) };
    if let Some(mut previous) = from.pop() {
        previous.next_slice_id = previous.next_slice_id.max(draft.settings.next_slice_id);
        to.push(std::mem::replace(&mut draft.settings, previous));
        draft.clear_removed_fields();
        if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id); }
        draft.confirm_removed = false;
        draft.error = None;
    }
}

fn apply_grid(draft: &mut SpriteImportDraft) {
    let Some(cell) = draft.grid else { return };
    if ["SliceCellW", "SliceCellH"].into_iter().any(|id| draft.field_raw(id).is_some()) { return; }
    let [w, h] = draft.source_size;
    if (w / cell[0]).checked_mul(h / cell[1]).is_none_or(|n| n == 0 || n > 4096) {
        draft.error = Some("The grid must produce between 1 and 4096 complete slices".into());
        return;
    }
    let mut settings = draft.settings.clone();
    settings.mode = SpriteMode::Multiple;
    let previous = std::mem::take(&mut settings.slices);
    let mut used_names: std::collections::HashSet<_> = previous.iter().map(|slice| slice.name.to_owned()).collect();
    for rect in grid_rects(draft.source_size, cell) {
        if let Some(old) = previous.iter().filter(|slice| slice.rect_px == rect).min_by_key(|slice| slice.id) {
            settings.slices.push(old.clone());
        } else {
            let mut suffix = settings.next_slice_id;
            let name = loop {
                let name = format!("Slice {suffix}");
                if used_names.insert(name.clone()) { break name; }
                let Some(next) = suffix.checked_add(1) else { draft.error = Some("No available slice name".into()); return; };
                suffix = next;
            };
            if let Err(error) = settings.add_slice(name, rect) { draft.error = Some(error.to_string()); return; }
        }
    }
    if let Err(err) = settings.validate(draft.source_size) {
        draft.error = Some(format!("Use Grid: {err}"));
        return;
    }
    draft.checkpoint();
    draft.settings = settings;
    draft.clear_removed_fields();
    if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id); }
    draft.grid = None;
}

fn set_geometry(draft: &mut SpriteImportDraft, candidate: SpriteImportSettings) -> bool {
    if let Err(reason) = validation::geometry(&candidate, draft.selected_slice, draft.source_size) {
        draft.error = Some(reason);
        return false;
    }
    if candidate != draft.settings { draft.checkpoint(); draft.settings = candidate; }
    true
}

fn field_value(draft: &SpriteImportDraft, field: &str) -> Option<String> {
    if let Some(raw) = draft.field_raw(field) { return Some(raw.into()); }
    if let Some(index) = ["SliceCellW", "SliceCellH"].iter().position(|id| *id == field) { return Some(draft.grid?[index].to_string()); }
    let slice = draft.settings.slices.iter().find(|slice| slice.id == draft.selected_slice)?;
    if field == "SliceName" { return Some(slice.name.clone()); }
    if let Some(index) = RECT_FIELDS.iter().position(|id| *id == field) { return Some(slice.rect_px[index].to_string()); }
    if let Some(index) = BORDER_FIELDS.iter().position(|id| *id == field) { return Some(slice.border.unwrap_or(draft.settings.border)[index].to_string()); }
    PIVOT_FIELDS.iter().position(|id| *id == field).map(|index| slice.pivot.unwrap_or(draft.settings.pivot)[index].to_string())
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if !field.starts_with("Slice") { return false; }
    let Some(draft) = state.sprite_import.as_mut() else { return true };
    let raw = &state.numeric_draft;
    if let Some(index) = ["SliceCellW", "SliceCellH"].iter().position(|id| *id == field) {
        if let (Some(cell), Ok(value)) = (draft.grid.as_mut(), raw.trim().parse::<std::num::NonZeroU32>()) {
            cell[index] = value.get();
            draft.error = None;
            draft.field_result(field, raw, None);
        } else {
            let axis = ["Width", "Height"][index];
            draft.field_result(field, raw, Some(format!("Grid Cell {axis} requires a positive integer in px.")));
        }
        return true;
    }
    let mut candidate = draft.settings.clone();
    match validation::edit(&mut candidate, draft.selected_slice, field, raw, draft.source_size) {
        Ok(()) => {
            if candidate != draft.settings { draft.checkpoint(); draft.settings = candidate; }
            draft.field_result(field, raw, None);
        }
        Err(reason) => draft.field_result(field, raw, Some(reason)),
    }
    true
}

#[derive(Clone, Copy, Debug)]
enum DragKind { Create, Move, Resize([i8; 2]), Pivot, Border(usize) }

#[derive(Clone, Debug)]
pub(crate) struct SliceDrag {
    path: PathBuf,
    slice_id: u32,
    kind: DragKind,
    original: [u32; 4],
    from: [f32; 2],
    transform: PreviewTransform,
}

pub(crate) fn begin_drag(state: &mut EditorState, view: UiRect, pos: [f32; 2], dpi: f32) -> Option<SliceDrag> {
    let draft = state.sprite_import.as_mut()?;
    if draft.source_size.contains(&0) { return None; }
    let transform = draft.preview_transform(view);
    let [px, py] = transform.to_source(pos);
    let (slice_id, original, kind) = if draft.create_rect {
        let [w, h] = draft.source_size.map(|side| side as f32);
        if px < 0.0 || px >= w || py < 0.0 || py >= h { return None; }
        (0, [0; 4], DragKind::Create)
    } else {
        let contains = |slice: &SpriteSlice| {
            let [x, y, w, h] = slice.rect_px.map(|side| side as f32);
            px >= x && px < x + w && py >= y && py < y + h
        };
        let mut selected_hit = None;
        if let Some(slice) = draft.settings.slices.iter().find(|slice| slice.id == draft.selected_slice) {
            let [x, y, w, h] = transform.rect(slice.rect_px.map(|side| side as f32));
            let handle = HANDLES.into_iter().map(|([hx, hy], axes)| ((pos[0] - x - w * hx).hypot(pos[1] - y - h * hy), axes))
                .filter(|(distance, _)| *distance <= 4.0 * dpi).min_by(|a, b| a.0.total_cmp(&b.0));
            let kind = if let Some((_, axes)) = handle { Some(DragKind::Resize(axes)) }
                else if contains(slice) {
                    let [sx, sy] = slice.pivot.unwrap_or(draft.settings.pivot);
                    let pivot_distance = (pos[0] - x - w * sx).hypot(pos[1] - y - h * (1.0 - sy));
                    let [l, b, r, t] = border_lines([x, y, w, h], slice.rect_px, slice.border.unwrap_or(draft.settings.border));
                    let border = [pos[0] - l, pos[1] - b, pos[0] - r, pos[1] - t].into_iter().map(f32::abs).enumerate()
                        .filter(|(_, distance)| draft.show_border && *distance <= 3.0 * dpi).min_by(|a, b| a.1.total_cmp(&b.1));
                    if pivot_distance <= 5.0 * dpi && border.is_none_or(|(_, distance)| pivot_distance <= distance) { Some(DragKind::Pivot) }
                    else if let Some((side, _)) = border { Some(DragKind::Border(side)) }
                    else { Some(DragKind::Move) }
                } else { None };
            selected_hit = kind.map(|kind| (slice.id, slice.rect_px, kind));
        }
        selected_hit.or_else(|| draft.settings.slices.iter().rev().find(|slice| contains(slice)).map(|slice| (slice.id, slice.rect_px, DragKind::Move)))?
    };
    if slice_id != 0 { draft.selected_slice = slice_id; }
    Some(SliceDrag { path: draft.path().to_owned(), slice_id, kind, original, from: pos, transform })
}

pub(crate) fn finish_drag(state: &mut EditorState, drag: SliceDrag, pos: [f32; 2]) {
    let Some(draft) = state.sprite_import.as_mut().filter(|draft| draft.path() == drag.path) else { return };
    if drag.from == pos || (drag.slice_id != 0 && draft.selected_slice != drag.slice_id) { return; }
    let source = draft.source_size;
    let source_pos = |pos| {
        let point = drag.transform.to_source(pos);
        std::array::from_fn::<_, 2, _>(|axis| point[axis].clamp(0.0, source[axis] as f32))
    };
    let from = source_pos(drag.from);
    let to = source_pos(pos);
    let mut candidate = draft.settings.clone();
    if matches!(drag.kind, DragKind::Create) {
        if from == to { return; }
        let lo = std::array::from_fn::<_, 2, _>(|i| (from[i].min(to[i]).floor() as u32).min(source[i].saturating_sub(1)));
        let hi = std::array::from_fn::<_, 2, _>(|i| (from[i].max(to[i]).ceil() as u32).max(lo[i] + 1));
        let name = format!("Slice {}", draft.settings.next_slice_id);
        match candidate.add_slice(name, [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]) {
            Ok(id) => {
                candidate.mode = SpriteMode::Multiple;
                if let Err(reason) = validation::geometry(&candidate, id, draft.source_size) { draft.error = Some(reason); return; }
                draft.checkpoint();
                draft.settings = candidate;
                draft.selected_slice = id;
                draft.create_rect = false;
            }
            Err(error) => draft.error = Some(error.to_string()),
        }
        return;
    }
    let border = draft.settings.border;
    let Some(slice) = candidate.slices.iter_mut().find(|slice| slice.id == draft.selected_slice) else { return };
    let [x, y, w, h] = drag.original;
    let delta = std::array::from_fn::<_, 2, _>(|i| (to[i] - from[i]).round() as i64);
    match drag.kind {
        DragKind::Move => {
            for (axis, size) in [w, h].into_iter().enumerate() {
                slice.rect_px[axis] = (i64::from(drag.original[axis]) + delta[axis]).clamp(0, i64::from(source[axis].saturating_sub(size))) as u32;
            }
        }
        DragKind::Resize(axes) => {
            for (axis, direction) in axes.into_iter().enumerate() {
                let start = i64::from(drag.original[axis]);
                let end = start + i64::from(drag.original[axis + 2]);
                if direction < 0 {
                    let low = (start + delta[axis]).clamp(0, (end - 1).max(0));
                    slice.rect_px[axis] = low as u32;
                    slice.rect_px[axis + 2] = (end - low) as u32;
                } else if direction > 0 {
                    let high = (end + delta[axis]).clamp(start + 1, i64::from(source[axis]).max(start + 1));
                    slice.rect_px[axis + 2] = (high - start) as u32;
                }
            }
        }
        DragKind::Pivot => slice.pivot = Some([((to[0] - x as f32) / w.max(1) as f32).clamp(0.0, 1.0), (1.0 - (to[1] - y as f32) / h.max(1) as f32).clamp(0.0, 1.0)]),
        DragKind::Border(side) => {
            let border = slice.border.get_or_insert(border);
            let relative = [to[0] - x as f32, (y as f32 + h as f32) - to[1], (x as f32 + w as f32) - to[0], to[1] - y as f32];
            let span = if side % 2 == 0 { w } else { h };
            border[side] = relative[side].round().clamp(0.0, (span as f32 - border[(side + 2) % 4]).max(0.0));
        }
        DragKind::Create => unreachable!(),
    }
    set_geometry(draft, candidate);
}
