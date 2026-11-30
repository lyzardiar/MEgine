//! Responsive Sprite Editor and Importer controls, in logical pixels.

use crate::insp_widgets::{checkbox_row, prop_row};
use crate::inspector_2d::{field, picker};
use crate::kit;
use crate::sprite_importer::{EDITOR_VIEW_ID, SpriteImportDraft};
use crate::sprite_slice_editor::{BORDER_FIELDS, PIVOT_FIELDS, RECT_FIELDS};
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const PROPERTIES: &str = "SpriteSliceProperties";
const LIST: &str = "SpriteSliceRows";
pub(super) const INSPECTOR_FORM: &str = "SpriteImporterBody";

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, width: f32, height: f32) -> UiNodeId {
    let dpi = state.sprite_dpi.get();
    let (w, h) = (width / dpi, height / dpi);
    let panel = tree.spawn("SpriteEditorPane", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let Some(draft) = &state.sprite_import else {
        message(tree, panel, "SpriteEditorEmpty", "Select a Sprite in Project to open its Sprite Editor.", w, pk::MUTED);
        scale_ui(tree, panel, dpi);
        return panel;
    };
    let wide = w >= 760.0;
    let compact = w < 520.0;
    let selected = draft.settings.slices.iter().find(|slice| slice.id == draft.selected_slice);
    let title = kit::row(tree, "SpriteEditorHeader", 28.0, 6.0, [6.0; 2]);
    let filename = draft.path().file_name().unwrap_or_default().to_string_lossy();
    let label = kit::text_grow(tree, "SpriteEditorTitle", &filename, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(title, label);
    button(tree, state, title, "SpriteEditorApplyBtn", "Apply", draft.validation().is_none());
    button(tree, state, title, "SpriteEditorCancelBtn", "Cancel", true);
    tree.add_child(panel, title);

    let toolbar = kit::row(tree, "SpriteEditorToolbar", 28.0, 3.0, [6.0; 2]);
    if !wide { button(tree, state, toolbar, "SpriteSliceListPickBtn", "Slices", true); }
    button(tree, state, toolbar, "SpriteSliceCreateBtn", if draft.create_rect { "Creating..." } else { "Create Rect" }, true);
    if !compact { button(tree, state, toolbar, "SpriteSliceGridBtn", "Grid Slice…", true); }
    if w >= 290.0 {
        button(tree, state, toolbar, "SpriteSliceFitBtn", "Fit", true);
        button(tree, state, toolbar, "SpriteSliceOneToOneBtn", "1:1", true);
    }
    if compact {
        button(tree, state, toolbar, "SpriteSliceMoreBtn", "…", true);
    } else {
        button(tree, state, toolbar, "SpriteSliceBorderToggle", if draft.show_border { "Hide Border" } else { "Show Border" }, true);
        button(tree, state, toolbar, "SpriteSliceUndoBtn", "Undo", !draft.undo.is_empty());
        button(tree, state, toolbar, "SpriteSliceRedoBtn", "Redo", !draft.redo.is_empty());
    }
    tree.add_child(panel, toolbar);
    let grid_h = if let Some(cell) = draft.grid { build_grid(tree, state, panel, w, cell, draft) } else { 0.0 };

    let separator = kit::hline(tree, "SpriteEditorToolbar::separator");
    tree.add_child(panel, separator);
    let body_h = (h - 56.0 - 24.0 - grid_h - 2.0).max(0.0);
    let body = tree.spawn("SpriteEditorBody", WidgetKind::Panel, UiStyle { direction: if wide { FlexDir::Row } else { FlexDir::Column }, height: Some(body_h), gap: 0.0, clip_children: true, ..Default::default() });
    tree.add_child(panel, body);
    if wide { build_list(tree, state, body, body_h, draft); }
    let view_w = if wide { w - 400.0 } else { w };
    let view_h = if wide { body_h } else { (body_h * 0.50).min(260.0) };
    let view = tree.spawn("SpriteSliceCanvas", WidgetKind::ViewportSlot { view_id: EDITOR_VIEW_ID, title: "Sprite source".into() }, UiStyle { width: Some(view_w), height: Some(view_h), clip_children: true, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default() });
    tree.add_child(body, view);
    if state.focus_panel == FocusPanel::SpriteEditor && focused(state, "SpriteSliceCanvas") {
        let ring = tree.spawn("SpriteSliceCanvas::focus", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(view_w), height: Some(view_h), border_width: 1.0, border_color: pk::PINK, corner_radius: 0.0, overlay: true, ..Default::default() });
        tree.add_child(view, ring);
    }
    build_properties(tree, state, body, if wide { 240.0 } else { w }, if wide { body_h } else { body_h - view_h }, !wide && !compact, draft, selected);

    let separator = kit::hline(tree, "SpriteEditorFooter::separator");
    tree.add_child(panel, separator);
    let footer = kit::row(tree, "SpriteEditorFooter", 24.0, 10.0, [6.0; 2]);
    let [sw, sh] = draft.source_size;
    let source = kit::text(tree, "SpriteSourceSize", &format!("Source {sw} × {sh} px"), 11.0, pk::MUTED, FontKind::Sans, None);
    let label = selected.map_or_else(|| "No slice selected".to_owned(), |slice| format!("selected {} × {} px", slice.rect_px[2], slice.rect_px[3]));
    let selection = kit::text_grow(tree, "SpriteSelectedSize", &label, 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(footer, source);
    tree.add_child(footer, selection);
    tree.add_child(panel, footer);

    scale_ui(tree, panel, dpi);
    panel
}

fn build_grid(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, w: f32, [cw, ch]: [u32; 2], draft: &SpriteImportDraft) -> f32 {
    let separate = w < 460.0;
    let grid = tree.spawn("SpriteGridOptions", WidgetKind::Panel, UiStyle { gap: 0.0, corner_radius: 0.0, fill_color: pk::TITLE, ..Default::default() });
    tree.add_child(panel, grid);
    let inputs = kit::row(tree, "SpriteGridInputs", 28.0, 6.0, [6.0; 2]);
    tree.add_child(grid, inputs);
    for (id, label, value) in [("SliceCellW", "Cell W", cw), ("SliceCellH", "Cell H", ch)] {
        let row = field(tree, state, inputs, id, label, &value.to_string(), 24.0);
        tree.set_style(row, UiStyle { flex_grow: 1.0, width: Some(0.0), ..tree.get(row).unwrap().style });
        set_label_width(tree, row, 40.0);
    }
    let actions = if separate {
        let actions = kit::row(tree, "SpriteGridActions", 28.0, 6.0, [6.0; 2]);
        tree.add_child(grid, actions);
        actions
    } else { inputs };
    let [iw, ih] = draft.source_size;
    let (cols, rows) = (iw / cw, ih / ch);
    let valid = cols.checked_mul(rows).is_some_and(|n| (1..=4096).contains(&n)) && draft.field_error("SliceCellW").is_none() && draft.field_error("SliceCellH").is_none();
    button(tree, state, actions, "SpriteSliceUseGridBtn", "Use Grid", valid);
    button(tree, state, actions, "SpriteSliceCancelGridBtn", "Cancel Grid", true);
    let desc = if valid { format!("{cols} × {rows} cells · Right {} px · Bottom {} px", iw % cw, ih % ch) } else { "Enter positive sizes for 1–4096 full cells.".into() };
    let line_h = message(tree, grid, "SpriteGridSummary", &desc, w, if valid { pk::MUTED } else { pk::WARN });
    (if separate { 56.0 } else { 28.0 }) + line_h
}

pub(super) fn matching_slices(draft: &SpriteImportDraft) -> impl Iterator<Item = &me_asset::SpriteSlice> {
    let needle = draft.search.trim().to_lowercase();
    draft.settings.slices.iter().filter(move |slice| needle.is_empty() || slice.name.to_lowercase().contains(&needle) || format!("#{}", slice.id).contains(&needle))
}

fn build_list(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, h: f32, draft: &SpriteImportDraft) {
    let list = tree.spawn("SpriteSliceList", WidgetKind::Panel, UiStyle { width: Some(160.0), height: Some(h), gap: 0.0, flex_shrink: 0.0, clip_children: true, ..Default::default() });
    tree.add_child(parent, list);
    let caption = kit::row(tree, "SpriteSliceListTitleRow", 22.0, 0.0, [6.0; 2]);
    let title = kit::text(tree, "SpriteSliceListTitle", "Slices", 12.0, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(caption, title);
    tree.add_child(list, caption);
    let search_row = kit::row(tree, "SpriteSliceSearchRow", 28.0, 0.0, [6.0; 2]);
    let search = kit::search_box(tree, "SpriteSliceSearchInput", &draft.search, "Search slices", state.focused_input == FocusedInput::SpriteSliceSearch, &state.ime_preedit);
    tree.add_child(search_row, search);
    tree.add_child(list, search_row);
    let items: Vec<_> = matching_slices(draft).collect();
    let scroll_h = (h - 50.0).max(0.0);
    let max = (items.len() as f32 * 22.0 - scroll_h).max(0.0);
    draft.list_scroll_max.set(max);
    let rows = scroll_content(tree, list, LIST, 160.0, scroll_h, draft.list_scroll.clamp(0.0, max));
    for slice in items {
        let id = format!("SpriteSliceSelect_{}", slice.id);
        let row = kit::text_btn(tree, state, &id, None, &format!("{} #{}", slice.name, slice.id), false, 22.0, false, slice.id == draft.selected_slice, pk::HI);
        tree.set_style(row, UiStyle { width: None, ..tree.get(row).unwrap().style });
        focus_ring(tree, state, row, &id);
        tree.add_child(rows, row);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_properties(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, w: f32, h: f32, two_cols: bool, draft: &SpriteImportDraft, selected: Option<&me_asset::SpriteSlice>) {
    let mut content_h = 0.0;
    let contents = scroll_content(tree, parent, PROPERTIES, w, h, draft.property_scroll.clamp(0.0, draft.property_scroll_max.get()));
    let rules = draft.validation();
    if let Some(error) = rules.as_ref().or(draft.error.as_ref()) {
        content_h += message(tree, contents, "SpriteSliceValidation", error, w, pk::WARN);
    }
    if let Some(slice) = selected {
        let inner_w = w - 12.0;
        let title = kit::row(tree, "SpriteSlicePropertyHeader", 28.0, 4.0, [6.0; 2]);
        let caption = kit::text_grow(tree, "SpriteSlicePropertyTitle", &format!("Slice #{}", slice.id), 12.0, pk::HI, FontKind::SansSemibold);
        tree.add_child(title, caption);
        button(tree, state, title, "SpriteSliceDeleteBtn", "Remove", true);
        tree.add_child(contents, title);
        content_h += 28.0;

        let mut rows = vec![("SliceName", slice.name.clone())];
        rows.extend(RECT_FIELDS.into_iter().zip(slice.rect_px.map(|n| n.to_string())));
        let pivot = slice.pivot.unwrap_or(draft.settings.pivot);
        let border = slice.border.unwrap_or(draft.settings.border);
        let mut extra = vec![("SpriteSlicePivotPickBtn", if slice.pivot.is_some() { "Custom / Preset".into() } else { "Inherit".into() })];
        extra.extend(PIVOT_FIELDS.into_iter().zip(pivot.map(|n| n.to_string())));
        extra.push(("SpriteSliceBorderInheritBtn", if slice.border.is_none() { "Inherit".into() } else { "Custom".into() }));
        extra.extend(BORDER_FIELDS.into_iter().zip(border.map(|n| n.to_string())));

        let split = tree.spawn("SpriteSlicePropertyColumns", WidgetKind::Panel, UiStyle { direction: if two_cols { FlexDir::Row } else { FlexDir::Column }, gap: 0.0, pad: Some([6.0, 0.0, 6.0, 0.0]), ..Default::default() });
        tree.add_child(contents, split);
        let column_w = if two_cols { inner_w * 0.5 } else { inner_w };
        let mut heights = [0.0; 2];
        for (i, values) in [rows, extra].into_iter().enumerate() {
            let column = tree.spawn(format!("SpriteSlicePropertyColumn{i}"), WidgetKind::Panel, UiStyle { gap: 0.0, width: Some(column_w), pad: Some([0.0, 0.0, if two_cols && i == 0 { 6.0 } else { 0.0 }, 0.0]), ..Default::default() });
            tree.add_child(split, column);
            for (id, value) in values {
                heights[i] += match id {
                    "SpriteSlicePivotPickBtn" => property_picker(tree, state, column, id, "Pivot", &value, false),
                    "SpriteSliceBorderInheritBtn" => {
                        let row = prop_row(tree, column, "SpriteSliceBorderMode", "Border");
                        set_label_width(tree, row, if column_w >= 300.0 { 96.0 } else { 72.0 });
                        button(tree, state, row, id, &value, true);
                        24.0
                    }
                    _ => property_field(tree, state, column, id, field_label(id), &value, column_w < 158.0),
                };
            }
        }
        content_h += if two_cols { heights[0].max(heights[1]) } else { heights[0] + heights[1] };
    }
    let max = (content_h - h).max(0.0);
    draft.property_scroll_max.set(max);
    tree.set_style(contents, UiStyle { absolute_pos: Some([0.0, -draft.property_scroll.clamp(0.0, max)]), ..tree.get(contents).unwrap().style });
}

pub(super) fn scroll_content(tree: &mut UiTree, parent: UiNodeId, name: &str, w: f32, h: f32, scroll: f32) -> UiNodeId {
    let bounds = tree.spawn(name, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
    let contents = tree.spawn(format!("{name}::content"), WidgetKind::Panel, UiStyle { width: Some(w), absolute_pos: Some([0.0, -scroll]), gap: 0.0, ..Default::default() });
    tree.add_child(parent, bounds);
    tree.add_child(bounds, contents);
    contents
}

pub(super) fn field_label(id: &str) -> &str {
    match id {
        "SliceName" => "Name", "SliceRectX" => "X (px)", "SliceRectY" => "Y (px)", "SliceRectW" => "Width (px)", "SliceRectH" => "Height (px)",
        "ImportPpu" => "Pixels Per Unit", "ImportPivotX" | "SlicePivotX" => "Pivot X", "ImportPivotY" | "SlicePivotY" => "Pivot Y",
        "SliceLeft" => "Left (px)", "SliceBottom" => "Bottom (px)", "SliceRight" => "Right (px)", "SliceTop" => "Top (px)", _ => id,
    }
}

pub(super) fn property_field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str, stacked: bool) -> f32 {
    let row = field(tree, state, parent, id, title, value, 24.0);
    let target = tree.get(row).unwrap().children[1];
    focus_ring(tree, state, target, &format!("CanvasEdit_{id}"));
    if state.sprite_import.as_ref().and_then(|draft| draft.field_error(id)).is_some() {
        tree.set_style(target, UiStyle { border_color: pk::ERR, border_width: 1.0, ..tree.get(target).unwrap().style });
    }
    format_row(tree, parent, row, stacked)
}

pub(super) fn property_picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: &str, stacked: bool) -> f32 {
    let row = picker(tree, state, parent, id, title, value);
    let target = tree.get(row).unwrap().children[1];
    focus_ring(tree, state, target, id);
    format_row(tree, parent, row, stacked)
}

pub(super) fn property_checkbox(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, value: bool) -> f32 {
    checkbox_row(tree, parent, id, title, value);
    let row = *tree.get(parent).unwrap().children.last().unwrap();
    let target = tree.get(row).unwrap().children[1];
    focus_ring(tree, state, target, id);
    format_row(tree, parent, row, false)
}

fn format_row(tree: &mut UiTree, parent: UiNodeId, row: UiNodeId, stacked: bool) -> f32 {
    if !stacked {
        let width = crate::insp_widgets::inspector_available_width(tree, parent);
        set_label_width(tree, row, if width < 300.0 { 72.0 } else { 96.0 });
        return 24.0;
    }
    let [label, target] = tree.get(row).unwrap().children[..2] else { unreachable!() };
    tree.set_style(label, UiStyle { width: None, height: Some(16.0), ..tree.get(label).unwrap().style });
    tree.set_style(target, UiStyle { width: None, height: Some(24.0), flex_grow: 0.0, ..tree.get(target).unwrap().style });
    tree.set_style(row, UiStyle { direction: FlexDir::Column, align_items: Some(Align::Stretch), height: Some(42.0), gap: 0.0, ..tree.get(row).unwrap().style });
    42.0
}

fn set_label_width(tree: &mut UiTree, row: UiNodeId, width: f32) {
    let label = tree.get(row).unwrap().children[0];
    tree.set_style(label, UiStyle { width: Some(width), ..tree.get(label).unwrap().style });
}

pub(super) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, caption: &str, enabled: bool) {
    let color = if enabled { pk::TEXT } else { pk::DIM };
    let button = kit::text_btn(tree, state, id, None, caption, false, 24.0, false, false, color);
    if enabled { focus_ring(tree, state, button, id); }
    else { tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(parent, button);
}

fn focused(state: &EditorState, id: &str) -> bool {
    (state.sprite_pending.is_some() || matches!(state.focus_panel, FocusPanel::SpriteEditor | FocusPanel::SpriteImporter))
        && state.sprite_focus.as_deref() == Some(id)
}

fn focus_ring(tree: &mut UiTree, state: &EditorState, node: UiNodeId, id: &str) {
    if focused(state, id) { tree.set_style(node, UiStyle { border_width: 1.0, border_color: pk::PINK, ..tree.get(node).unwrap().style }); }
}

pub(super) fn message(tree: &mut UiTree, parent: UiNodeId, id: &str, message: &str, width: f32, color: [f32; 4]) -> f32 {
    let warning = color == pk::WARN;
    let inset = if warning { 22.0 } else { 6.0 };
    let group = tree.spawn(id, WidgetKind::Panel, UiStyle { gap: 0.0, pad: Some([inset, 2.0, 6.0, 2.0]), ..Default::default() });
    tree.add_child(parent, group);
    if warning {
        let icon = kit::icon(tree, format!("{id}::warning"), me_ui::icons::lucide::TRIANGLE_ALERT, 12.0, color);
        tree.set_style(icon, UiStyle { absolute_pos: Some([5.0, 4.0]), ..tree.get(icon).unwrap().style });
        tree.add_child(group, icon);
    }
    let wrap_width = (width - inset - 6.0).max(1.0);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in message.split_whitespace() {
        let proposed = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && kit::measure(&proposed, 11.0, FontKind::Sans) > wrap_width { lines.push(std::mem::take(&mut line)); }
        if line.is_empty() { line.push_str(word); } else { line = proposed; }
        if kit::measure(&line, 11.0, FontKind::Sans) > wrap_width {
            let mut part = String::new();
            for ch in std::mem::take(&mut line).chars() {
                part.push(ch);
                if part.len() > ch.len_utf8() && kit::measure(&part, 11.0, FontKind::Sans) > wrap_width {
                    part.pop();
                    lines.push(std::mem::take(&mut part));
                    part.push(ch);
                }
            }
            line = part;
        }
    }
    if !line.is_empty() { lines.push(line); }
    for text in &lines {
        let label = kit::text(tree, format!("{id}::line"), text, 11.0, color, FontKind::Sans, Some(wrap_width));
        tree.add_child(group, label);
    }
    4.0 + 17.0 * lines.len() as f32
}

/// The editor shell paints in physical pixels. Scale this subtree after arranging its logical rows.
pub(super) fn scale_ui(tree: &mut UiTree, id: UiNodeId, dpi: f32) {
    if dpi == 1.0 { return; }
    let node = tree.get_mut(id).unwrap();
    let mut style = node.style;
    style.width = style.width.map(|v| v * dpi);
    style.height = style.height.map(|v| v * dpi);
    style.padding *= dpi;
    style.pad = style.pad.map(|pad| pad.map(|v| v * dpi));
    style.gap *= dpi;
    style.corner_radius *= dpi;
    style.border_width *= dpi;
    style.font_size *= dpi;
    style.absolute_pos = style.absolute_pos.map(|pos| pos.map(|v| v * dpi));
    match &mut node.kind {
        WidgetKind::Label { font_size, .. } => *font_size *= dpi,
        WidgetKind::Icon { size, .. } => *size *= dpi,
        _ => {}
    }
    let children = node.children.clone();
    tree.set_style(id, style);
    for child in children { scale_ui(tree, child, dpi); }
}

#[derive(Clone)]
pub(crate) struct FocusTarget {
    pub(crate) name: String,
    zone: FocusZone,
    bounds: UiRect,
    clip: Option<UiRect>,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum FocusZone { List, Canvas, Properties, Grid, Inspector, InspectorForm, Modal }

pub(crate) fn collect_focus(tree: &UiTree, state: &EditorState) {
    let mut targets = state.sprite_tab_order.borrow_mut();
    targets.clear();
    for (_, node) in tree.iter() {
        let name = node.name.as_str();
        if name.contains("::") { continue; }
        if !matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. } | WidgetKind::ViewportSlot { .. }) { continue; }
        let mut zone = None;
        let mut parent = node.parent;
        while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
            let group = match ancestor.name.as_str() {
                LIST => Some((FocusZone::List, Some(ancestor.computed_rect))),
                PROPERTIES => Some((FocusZone::Properties, Some(ancestor.computed_rect))),
                "SpriteGridOptions" => Some((FocusZone::Grid, None)),
                INSPECTOR_FORM => Some((FocusZone::InspectorForm, Some(ancestor.computed_rect))),
                "SpriteImporter" => Some((FocusZone::Inspector, None)),
                "SpriteDraftActions" => Some((FocusZone::Modal, None)),
                "SpriteEditorPane" if name == "SpriteSliceCanvas" => Some((FocusZone::Canvas, None)),
                "SpriteEditorPane" if matches!(name, "SpriteSliceSearchInput" | "SpriteSliceListPickBtn") => Some((FocusZone::List, None)),
                "SpriteEditorPane" => Some((FocusZone::Grid, None)),
                _ => None,
            };
            if group.is_some() { zone = group; break; }
            parent = ancestor.parent;
        }
        if let Some((zone, clip)) = zone { targets.push(FocusTarget { name: name.to_owned(), zone, bounds: node.computed_rect, clip }); }
    }
    targets.sort_by(|a, b| a.zone.cmp(&b.zone).then(a.bounds.y.total_cmp(&b.bounds.y)).then(a.bounds.x.total_cmp(&b.bounds.x)));
}

pub(crate) fn tab_target(state: &mut EditorState, backwards: bool) -> Option<String> {
    let target = {
        let all = state.sprite_tab_order.borrow();
        let options: Vec<_> = all.iter().filter(|target| {
            if state.sprite_pending.is_some() { return target.zone == FocusZone::Modal; }
            let scope = matches!(target.zone, FocusZone::Inspector | FocusZone::InspectorForm);
            match state.focus_panel {
                FocusPanel::SpriteEditor => !scope && target.zone != FocusZone::Modal,
                FocusPanel::SpriteImporter => scope,
                _ => false,
            }
        }).collect();
        let len = options.len();
        if len == 0 { return None; }
        let current = options.iter().position(|target| focused(state, &target.name));
        let index = match current {
            Some(index) if backwards => (index + len - 1) % len,
            Some(index) => (index + 1) % len,
            None if backwards => len - 1,
            None => 0,
        };
        (*options[index]).clone()
    };
    if let Some(clip) = target.clip {
        let above = target.bounds.y - clip.y;
        let below = target.bounds.y + target.bounds.height - clip.y - clip.height;
        let delta = if above < 0.0 { above } else { below.max(0.0) } / state.sprite_dpi.get();
        if target.zone == FocusZone::InspectorForm {
            state.sprite_import_scroll = (state.sprite_import_scroll + delta).clamp(0.0, state.sprite_import_scroll_max.get());
        } else if let Some(draft) = &mut state.sprite_import {
            match target.zone {
                FocusZone::List => draft.list_scroll = (draft.list_scroll + delta).clamp(0.0, draft.list_scroll_max.get()),
                FocusZone::Properties => draft.property_scroll = (draft.property_scroll + delta).clamp(0.0, draft.property_scroll_max.get()),
                _ => {}
            }
        }
    }
    state.sprite_focus = Some(target.name.clone());
    Some(target.name)
}
