//! Source-pixel slice authoring in the central Sprite Editor dock.

use crate::canvas_preview::PreviewCamera;
use crate::inspector_2d::{action, picker};
use crate::sprite_draft_feedback::{edit_field, guarded_action};
use crate::kit;
use crate::sprite_authoring_ui::leave::{self, Leave};
use crate::sprite_importer::{EDITOR_VIEW_ID, SpriteImportDraft, publish_checked};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{SpriteImportSettings, SpriteMode, SpriteSlice};
use me_ui::{FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

mod drag;
pub(crate) mod generation;
pub(crate) mod removal;
mod validation;
pub(crate) use drag::{SliceDrag, begin_drag, finish_drag};
use generation::{Alpha, GRID_ERROR, Grid, MAX_SLICES, Preview};

const RECT_FIELDS: [&str; 4] = ["SliceRectX", "SliceRectY", "SliceRectW", "SliceRectH"];
const BORDER_FIELDS: [&str; 4] = ["SliceLeft", "SliceBottom", "SliceRight", "SliceTop"];
const PIVOT_FIELDS: [&str; 2] = ["SlicePivotX", "SlicePivotY"];
const PIVOTS: &[&str] = &["Inherit", "Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right", "Custom"];

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    use crate::sprite_authoring_ui as layout;
    let panel = tree.spawn("SpriteEditorPane", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let Some(draft) = &state.sprite_import else { return panel };
    let settings = &draft.settings;
    let preview = draft.slice_preview.as_ref();
    let selected = preview.is_none().then(|| settings.slices.iter().find(|slice| slice.id == draft.selected_slice)).flatten();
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
        layout::action_enabled(tree, state, leave, "SpriteLeaveApply", "Apply", draft.can_apply());
        action(tree, state, leave, "SpriteLeaveDiscard", "Discard");
        action(tree, state, leave, "SpriteLeaveStay", "Stay");
        tree.add_child(panel, leave);
        used_h += layout::HEADER;
    }

    let toolbar = kit::row(tree, "SpriteEditorToolbar", layout::HEADER, 3.0, [6.0; 2]);
    if !wide && preview.is_none() {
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
    if let Some(preview) = preview { used_h += preview_options(tree, state, panel, w, draft, preview); }

    let selected_for_animation = animation_selection(state, draft);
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
        let list_content = layout::content(tree, state, sidebar, "SpriteSliceListContent", list, state.sprite_ui.list_scroll, 5.0);
        let heading = kit::text(tree, "SpriteSliceListTitle", "Slices", 12.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(list_content, heading);
        for slice in settings.slices.iter().filter(|_| preview.is_none()) {
            let id = format!("SpriteSliceSelect_{}", slice.id);
            let label = format!("{} #{}", slice.name, slice.id);
            let button = kit::text_btn(tree, state, &id, None, &label, false, layout::LIST_ROW, false, selected_for_animation.contains(&slice.id), pk::HI);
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
    match preview {
        Some(Preview::Grid(grid)) => {
            for rect in grid.rects(draft.source_size, Some((canvas, transform))).take(MAX_SLICES) {
                overlay(tree, view, "Grid", transform.rect(rect.map(|side| side as f32)), pk::IC_CANVAS, true);
            }
        }
        Some(Preview::Alpha(alpha)) => {
            if let Ok(rects) = &alpha.rects {
                for &rect in rects { overlay(tree, view, "Alpha", transform.rect(rect.map(|side| side as f32)), pk::IC_CANVAS, true); }
            }
        }
        None => {
            for slice in settings.slices.iter().take(MAX_SLICES) {
                let bounds = transform.rect(slice.rect_px.map(|side| side as f32));
                let chosen = slice.id == draft.selected_slice;
                overlay(tree, view, "Rect", bounds, if chosen { pk::WARN } else if selected_for_animation.contains(&slice.id) { pk::PINK } else { pk::RECT_OUTLINE }, true);
                if chosen { draw_handles(tree, view, canvas, bounds, slice, settings, draft.show_border, dpi); }
            }
        }
    }
    tree.add_child(body, view);
    let props = tree.spawn(layout::SLICE_PROPERTIES, WidgetKind::Panel, UiStyle { width: Some(side), height: Some(free_h - if wide { 0.0 } else { view_h }), flex_shrink: 0.0, clip_children: true, border_width: 1.0, border_color: pk::LINE, ..Default::default() });
    tree.add_child(body, props);
    let content = layout::content(tree, state, props, "SpriteSlicePropertyContent", side, state.sprite_ui.properties_scroll, 6.0);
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

fn tool_actions(draft: &SpriteImportDraft) -> [(&'static str, &'static str, bool); 6] {
    let editing = draft.slice_preview.is_none();
    [
        ("SpriteSliceCreateBtn", if draft.create_rect { "Drag to Create" } else { "Create Rect" }, true),
        ("SpriteSliceGridBtn", "Grid Slice…", true),
        ("SpriteSliceAutoBtn", "Auto Slice…", true),
        ("SpriteSliceBorderToggle", if draft.show_border { "Hide Border" } else { "Show Border" }, editing),
        ("SpriteSliceUndoBtn", "Undo", editing && !draft.undo.is_empty()),
        ("SpriteSliceRedoBtn", "Redo", editing && !draft.redo.is_empty()),
    ]
}

fn preview_options(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, width: f32, draft: &SpriteImportDraft, preview: &Preview) -> f32 {
    let (desc, valid) = match preview {
        Preview::Grid(grid) => {
            let ([cols, rows], [right, bottom]) = grid.dimensions(draft.source_size);
            let valid = grid.valid(draft.source_size);
            let desc = if valid { format!("{cols} columns × {rows} rows · right margin {right} px · bottom margin {bottom} px") } else { GRID_ERROR.into() };
            (desc, valid)
        }
        Preview::Alpha(alpha) => match &alpha.rects {
            Ok(rects) => (format!("{} sprites", rects.len()), true),
            Err(reason) => ((*reason).into(), false),
        },
    };
    let fields = preview.fields();
    let count = if width < 520.0 { 2 } else { 3 };
    let separate_summary = width < 520.0;
    let height = (fields.len().div_ceil(count) + 1) as f32 * 26.0 + if separate_summary { 22.0 } else { 4.0 };
    let options = tree.spawn(preview.scope(), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), height: Some(height), gap: 2.0, pad: Some([6.0, 2.0, 6.0, 2.0]), fill_color: pk::INPUT, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(panel, options);
    for (i, row) in fields.chunks(count).enumerate() {
        let inputs = columns(tree, options, &format!("{}::fields{i}", preview.scope()), count);
        for (cell, &(id, label)) in inputs.into_iter().zip(row) {
            let invalid = draft.field_raw(id);
            let value = preview.value(id).unwrap().to_string();
            edit_field(tree, state, cell, id, label, invalid.unwrap_or(&value), invalid.is_some());
        }
    }
    let actions = kit::row(tree, "SpriteSlicePreviewActions", 24.0, 3.0, [0.0; 2]);
    let ([accept, cancel], mode) = preview.actions();
    guarded_action(tree, state, actions, accept, &format!("Use {mode}"), valid && !preview.has_invalid_fields(draft));
    action(tree, state, actions, cancel, &format!("Cancel {mode}"));
    let color = if valid { pk::MUTED } else { pk::WARN };
    tree.add_child(options, actions);
    if separate_summary {
        let summary = kit::text(tree, "SpriteSlicePreviewSummary", &desc, 11.0, color, FontKind::Sans, Some((width - 12.0).max(1.0)));
        tree.add_child(options, summary);
    } else {
        let summary = kit::text_grow(tree, "SpriteSlicePreviewSummary", &desc, 11.0, color, FontKind::Sans);
        tree.add_child(actions, summary);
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
        layout::buttons(tree, state, props, "SpriteSliceAnimatedTileCreation", width, &[("SpriteSliceCreateAnimTileBtn", "Create Animated Tile…")]);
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

pub(crate) fn applied(draft: &SpriteImportDraft) -> bool {
    crate::canvas_preview::asset_meta(draft.path()).is_some_and(|meta| meta.importer == me_asset::ImporterKind::Sprite && meta.sprite == draft.settings)
}

pub(crate) fn animation_selection(state: &EditorState, draft: &SpriteImportDraft) -> Vec<u32> {
    if let Some((path, ids)) = &state.tile_asset_draft.sprite_selection && path == draft.path() && ids.contains(&draft.selected_slice) {
        return ids.iter().copied().filter(|id| draft.settings.slices.iter().any(|slice| slice.id == *id)).collect();
    }
    vec![draft.selected_slice]
}

pub(crate) fn picker_entries(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::item;
    let draft = state.sprite_import.as_ref()?;
    match picker {
        "SpriteSliceListPickBtn" if draft.slice_preview.is_none() => {
            let page = state.canvas_picker_page;
            let start = page * 14;
            let mut entries: Vec<_> = draft.settings.slices.iter().skip(start).take(14).map(|s| item(format!("SpriteSliceSelect_{}", s.id), None, format!("{} #{}", s.name, s.id), "")).collect();
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            if start + 14 < draft.settings.slices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            Some(entries)
        }
        "SpriteSliceMoreBtn" => Some(tool_actions(draft).into_iter().map(|(id, label, enabled)| crate::menu_engine::item_ex(id, None, label, "", enabled, false)).collect()),
        "SpriteSlicePivotPickBtn" if draft.slice_preview.is_none() => Some(PIVOTS.iter().enumerate().map(|(i, text)| item(format!("SpriteSlicePivot_{i}"), None, *text, "")).collect()),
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
        dismiss_preview(state);
        leave::finish(state, Leave::Close);
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        state.focus_panel = crate::state::FocusPanel::Scene;
        state.viewport_tab = crate::state::ViewportTab::Scene;
        return true;
    }
    if matches!(name, "SpriteSliceUseGridBtn" | "SpriteSliceUseAutoBtn" | "SpriteSliceCancelGridBtn" | "SpriteSliceCancelAutoBtn") {
        let Some([accept, cancel]) = state.sprite_import.as_ref().and_then(|draft| draft.slice_preview.as_ref()).map(|preview| preview.actions().0) else { return true };
        if name == accept {
            if state.numeric_field.as_deref().is_some_and(|field| field.starts_with("SliceCell")) { crate::keyboard::finish_text_focus(state, app); }
            if let Some(draft) = state.sprite_import.as_mut() && apply_preview(draft) { dismiss_preview(state); }
        } else if name == cancel { dismiss_preview(state); }
        return true;
    }
    let Some(draft) = state.sprite_import.as_mut() else { return false };
    if draft.slice_preview.is_some() && (name.starts_with("SpriteSliceSelect_") || name.starts_with("SpriteSlicePivot_")
        || matches!(name, "SpriteSliceListPickBtn" | "SpriteSlicePivotPickBtn" | "SpriteSliceDeleteBtn" | "SpriteSliceBorderInheritBtn" | "SpriteSliceBorderToggle")
        || name.starts_with("CanvasEdit_Slice") && !name.starts_with("CanvasEdit_SliceCell")) { return true; }
    if let Some(raw_id) = name.strip_prefix("SpriteSliceSelect_") && let Ok(id) = raw_id.parse() {
        if draft.settings.slices.iter().any(|slice| slice.id == id) {
            let path = draft.path().to_owned();
            let previous = draft.selected_slice;
            draft.selected_slice = id;
            if state.canvas_pick_modifiers[0] {
                let (source, ids) = state.tile_asset_draft.sprite_selection.get_or_insert_with(|| (path.clone(), vec![previous]));
                if source != &path || !ids.contains(&previous) { *source = path; *ids = vec![previous]; }
                if let Some(i) = ids.iter().position(|&slice| slice == id) {
                    if ids.len() > 1 { ids.remove(i); draft.selected_slice = *ids.last().unwrap(); }
                } else { ids.push(id); }
            } else { state.tile_asset_draft.sprite_selection = None; }
        }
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
        "SpriteSliceCreateBtn" => {
            draft.create_rect = !draft.create_rect;
            dismiss_preview(state);
        }
        "SpriteSliceGridBtn" | "SpriteSliceAutoBtn" => {
            let grid = name == "SpriteSliceGridBtn";
            if draft.slice_preview.as_ref().is_some_and(|preview| matches!(preview, Preview::Grid(_)) == grid) { return true; }
            let preview = if grid { Preview::Grid(Grid::default()) } else {
                match draft.checked_source().and_then(|bytes| Alpha::load(draft.path(), draft.source_size, &bytes)) {
                    Ok(alpha) => Preview::Alpha(alpha),
                    Err(reason) => { draft.error = Some(reason); state.sprite_ui.properties_scroll = 0.0; return true; }
                }
            };
            let anchor = if draft.slice_preview.is_some() { state.sprite_ui.preview_anchor.clone() } else { state.sprite_ui.target.clone() };
            dismiss_preview(state);
            state.sprite_import.as_mut().unwrap().start_slice_preview(preview);
            state.sprite_ui.preview_anchor = anchor;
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
        "SpriteSliceUndoBtn" => draft.step_history(false),
        "SpriteSliceRedoBtn" => draft.step_history(true),
        _ => return false,
    }
    true
}

pub(crate) fn apply(state: &mut EditorState, app: &mut App) -> bool {
    let Some(path) = state.sprite_import.as_ref().map(|draft| draft.path().to_owned()) else { return false };
    apply_checked(state, app, &path)
}

pub(crate) fn apply_checked(state: &mut EditorState, app: &mut App, path: &std::path::Path) -> bool {
    if !removal::confirmed(state, app, path) { return false; }
    publish_checked(state, app, path)
}

pub(crate) fn dismiss_preview(state: &mut EditorState) -> bool {
    if !state.sprite_import.as_mut().is_some_and(SpriteImportDraft::dismiss_slice_preview) { return false; }
    if state.numeric_field.as_deref().is_some_and(|field| field.starts_with("SliceCell")) {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
    state.sprite_ui.end_slice_preview();
    true
}

pub(crate) fn history(state: &mut EditorState, redo: bool) -> bool {
    use crate::state::FocusPanel;
    if state.is_playing || state.focused_input != FocusedInput::None || state.focus_panel != FocusPanel::SpriteEditor || !state.dock.is_tab_active("sprite_editor") { return false; }
    let Some(draft) = &mut state.sprite_import else { return false };
    draft.step_history(redo);
    true
}

fn apply_preview(draft: &mut SpriteImportDraft) -> bool {
    match preview_settings(draft) {
        Ok(Some(settings)) => {
            if settings != draft.settings {
                draft.checkpoint();
                draft.settings = settings;
                draft.clear_removed_fields();
                if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) {
                    draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id);
                }
            }
            true
        }
        Ok(None) => false,
        Err(reason) => { draft.error = Some(reason); false }
    }
}

fn preview_settings(draft: &SpriteImportDraft) -> Result<Option<SpriteImportSettings>, String> {
    let Some(preview) = draft.slice_preview.as_ref().filter(|preview| !preview.has_invalid_fields(draft)) else { return Ok(None) };
    let rects: Vec<_> = match preview {
        Preview::Grid(grid) if grid.valid(draft.source_size) => grid.rects(draft.source_size, None).collect(),
        Preview::Grid(_) => return Err(GRID_ERROR.into()),
        Preview::Alpha(alpha) => alpha.rects.as_ref().map_err(|reason| reason.to_string())?.clone(),
    };
    draft.checked_source()?;
    let mut settings = draft.settings.clone();
    settings.mode = SpriteMode::Multiple;
    let previous = std::mem::take(&mut settings.slices);
    let mut used_names: std::collections::HashSet<_> = previous.iter().map(|slice| slice.name.clone()).collect();
    let mut by_rect = std::collections::HashMap::<_, &SpriteSlice>::new();
    for slice in &previous {
        let old = by_rect.entry(slice.rect_px).or_insert(slice);
        if slice.id < old.id { *old = slice; }
    }
    for rect in rects {
        if let Some(&old) = by_rect.get(&rect) { settings.slices.push(old.clone()); continue; }
        let mut suffix = settings.next_slice_id;
        let name = loop {
            let name = format!("Slice {suffix}");
            if used_names.insert(name.clone()) { break name; }
            suffix = suffix.checked_add(1).ok_or("No available slice name.")?;
        };
        settings.add_slice(name, rect).map_err(|error| error.to_string())?;
    }
    let (_, mode) = preview.actions();
    settings.validate(draft.source_size).map_err(|error| format!("Use {mode}: {error}"))?;
    Ok(Some(settings))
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
    if field.starts_with("SliceCell") {
        let value = draft.slice_preview.as_ref()?.value(field)?;
        return Some(draft.field_raw(field).map_or_else(|| value.to_string(), str::to_owned));
    }
    if draft.slice_preview.is_some() { return None; }
    if let Some(raw) = draft.field_raw(field) { return Some(raw.into()); }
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
    if field.starts_with("SliceCell") {
        if let Some(preview) = draft.slice_preview.as_mut().filter(|preview| preview.value(field).is_some()) {
            let reason = preview.set(field, raw).err();
            draft.error = None;
            draft.field_result(field, raw, reason);
        }
        return true;
    }
    if draft.slice_preview.is_some() { return true; }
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

#[cfg(test)]
mod behavior_tests;
