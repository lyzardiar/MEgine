//! Source-pixel slice authoring in the central Sprite Editor dock.

use crate::kit;
use crate::sprite_importer::{SpriteImportDraft, SpritePreview, apply_draft, draft_mut, physical_image_rect, preview_image_rect, preview_path};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{SpriteImportSettings, SpriteMode, SpriteSlice};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(super) const RECT_FIELDS: [&str; 4] = ["SliceRectX", "SliceRectY", "SliceRectW", "SliceRectH"];
pub(super) const BORDER_FIELDS: [&str; 4] = ["SliceLeft", "SliceBottom", "SliceRight", "SliceTop"];
pub(super) const PIVOT_FIELDS: [&str; 2] = ["SlicePivotX", "SlicePivotY"];
const PIVOTS: &[&str] = &["Inherit", "Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right", "Custom"];

pub(crate) use crate::sprite_slice_layout::build;

pub(crate) fn finalize_guides(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(draft) = &state.sprite_import else { return false };
    let Some((view, bounds)) = tree.iter().find(|(_, node)| node.name == "SpriteSliceCanvas").map(|(id, node)| (id, node.computed_rect)) else { return false };
    if bounds.width <= 0.0 || bounds.height <= 0.0 { return false; }
    let dpi = state.sprite_dpi.get();
    let first_guide = tree.get(view).unwrap().children.len();
    let size = [bounds.width / dpi, bounds.height / dpi];
    let image = preview_image_rect(state, draft.path(), draft.source_size, size, true);
    if let Some([cw, ch]) = draft.grid {
        for rect in grid_rects(draft.source_size, [cw, ch]).take(4096) {
            overlay(tree, view, "Grid", dest_rect(image, draft.source_size, rect), pk::IC_CANVAS, true);
        }
    } else {
        for slice in draft.settings.slices.iter().take(4096) {
            if slice.id == draft.selected_slice {
                let region = draft.settings.region(draft.source_size, slice.id).ok().or_else(||
                    draft.undo.iter().rev().find_map(|settings| settings.region(draft.source_size, slice.id).ok()));
                if let Some(region) = region {
                    let bounds = dest_rect(image, draft.source_size, region.rect_px);
                    overlay(tree, view, "Rect", bounds, pk::RECT_OUTLINE, true);
                    draw_handles(tree, view, bounds, &region, size, draft.show_border);
                }
            } else if (0..2).all(|i| slice.rect_px[i + 2] != 0 && slice.rect_px[i].checked_add(slice.rect_px[i + 2]).is_some_and(|end| end <= draft.source_size[i])) {
                overlay(tree, view, "Rect", dest_rect(image, draft.source_size, slice.rect_px), pk::MUTED, true);
            }
        }
    }
    let guides = tree.get(view).unwrap().children[first_guide..].to_vec();
    for guide in &guides { crate::sprite_slice_layout::scale_ui(tree, *guide, dpi); }
    !guides.is_empty()
}

fn overlay(tree: &mut UiTree, parent: UiNodeId, name: &str, [x, y, w, h]: [f32; 4], color: [f32; 4], border: bool) {
    let node = tree.spawn(format!("SpriteSliceCanvas::{name}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w.max(0.0)), height: Some(h.max(0.0)), overlay: true, corner_radius: 0.0, fill_color: if border { [0.0; 4] } else { color }, border_color: color, border_width: if border { 1.0 } else { 0.0 }, ..Default::default() });
    tree.add_child(parent, node);
}

fn draw_handles(tree: &mut UiTree, view: UiNodeId, [x, y, w, h]: [f32; 4], region: &me_asset::SpriteRegion, viewport: [f32; 2], show_border: bool) {
    let [px, py] = region.pivot;
    let (px, py) = (x + w * px, y + h * (1.0 - py));
    overlay(tree, view, "PivotX", [px - 6.0, py, 13.0, 1.0], pk::IC_CANVAS, false);
    overlay(tree, view, "PivotY", [px, py - 6.0, 1.0, 13.0], pk::IC_CANVAS, false);
    for (hx, hy) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)] {
        overlay(tree, view, "Handle", [x + w * hx - 2.0, y + h * hy - 2.0, 5.0, 5.0], pk::RECT_OUTLINE, false);
    }
    if show_border {
        let [l, b, r, t] = region.border;
        let sx = w / region.rect_px[2].max(1) as f32;
        let sy = h / region.rect_px[3].max(1) as f32;
        for (edge, xx, yy, value) in [("L", x + l * sx, y + 2.0, l), ("R", x + w - r * sx, y + h - 18.0, r)] {
            for dy in (0..h.ceil().max(0.0) as usize).step_by(8).take(512) {
                overlay(tree, view, "BorderV", [xx, y + dy as f32, 1.0, (h - dy as f32).clamp(0.0, 4.0)], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx + 3.0, yy], viewport);
        }
        for (edge, xx, yy, value) in [("T", x + w * 0.75, y + t * sy, t), ("B", x + w * 0.25, y + h - b * sy, b)] {
            for dx in (0..w.ceil().max(0.0) as usize).step_by(8).take(512) {
                overlay(tree, view, "BorderH", [x + dx as f32, yy, (w - dx as f32).clamp(0.0, 4.0), 1.0], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx, yy + 3.0], viewport);
        }
    }
}

fn border_label(tree: &mut UiTree, view: UiNodeId, edge: &str, value: f32, position: [f32; 2], [width, height]: [f32; 2]) {
    let label = kit::text(tree, format!("SpriteSliceCanvas::Border{edge}Label"), &format!("{edge} {value} px"), 10.0, pk::IC_CANVAS, me_ui::FontKind::SansSemibold, None);
    let style = &mut tree.get_mut(label).unwrap().style;
    style.absolute_pos = Some([(width - style.width.unwrap_or(0.0)).max(0.0).min(position[0].max(0.0)), (height - 15.0).max(0.0).min(position[1].max(0.0))]);
    style.overlay = true;
    tree.add_child(view, label);
}

fn dest_rect(rect: [f32; 4], [iw, ih]: [u32; 2], [x, y, w, h]: [u32; 4]) -> [f32; 4] {
    let (sx, sy) = (rect[2] / iw.max(1) as f32, rect[3] / ih.max(1) as f32);
    [rect[0] + x as f32 * sx, rect[1] + y as f32 * sy, w as f32 * sx, h as f32 * sy]
}

fn grid_rects([w, h]: [u32; 2], [cw, ch]: [u32; 2]) -> impl Iterator<Item = [u32; 4]> {
    (0..h / ch).flat_map(move |y| (0..w / cw).map(move |x| [x * cw, y * ch, cw, ch]))
}

pub(crate) fn picker_entries(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::item;
    let draft = state.sprite_import.as_ref()?;
    match picker {
        "SpriteSliceListPickBtn" => {
            const PAGE: usize = 12;
            let slices = &draft.settings.slices;
            let page = state.canvas_picker_page.min(slices.len().saturating_sub(1) / PAGE);
            let mut entries = Vec::new();
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            for slice in slices.iter().skip(page * PAGE).take(PAGE) {
                entries.push(item(format!("SpriteSliceSelect_{}", slice.id), None, format!("{} #{}", slice.name, slice.id), ""));
            }
            if (page + 1) * PAGE < slices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            Some(entries)
        }
        "SpriteSliceMoreBtn" => Some([
            ("SpriteSliceGridBtn", "Grid Slice…"), ("SpriteSliceFitBtn", "Fit"), ("SpriteSliceOneToOneBtn", "1:1"),
            ("SpriteSliceBorderToggle", if draft.show_border { "Hide Border" } else { "Show Border" }),
            ("SpriteSliceUndoBtn", "Undo"), ("SpriteSliceRedoBtn", "Redo"),
        ].into_iter().map(|(id, label)| item(id, None, label, "")).collect()),
        "SpriteSlicePivotPickBtn" => Some(PIVOTS.iter().enumerate().map(|(i, text)| item(format!("SpriteSlicePivot_{i}"), None, *text, "")).collect()),
        _ => None,
    }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("SpriteSlice") && !name.starts_with("CanvasEdit_Slice") && !matches!(name, "SpriteEditorApplyBtn" | "SpriteEditorCancelBtn") { return false; }
    if state.sprite_import.is_none() { return false; }
    state.focus_panel = FocusPanel::SpriteEditor;
    if state.game_input.captured { state.release_game_input(); }
    state.sprite_focus = Some(name.into());
    let draft = state.sprite_import.as_mut().unwrap();
    if name == "SpriteEditorApplyBtn" {
        let path = draft.path().to_owned();
        apply_checked(state, app, &path);
        return true;
    }
    if name == "SpriteEditorCancelBtn" {
        let path = draft.path().to_owned();
        crate::sprite_importer::revert_draft(state, &path);
        state.open_dock_panel("scene_view", "Scene", &["game_view", "sprite_editor"]);
        state.focus_panel = FocusPanel::Scene;
        return true;
    }
    if name == "SpriteSliceSearchInput" {
        state.focused_input = FocusedInput::SpriteSliceSearch;
        return true;
    }
    if let Some(raw_id) = name.strip_prefix("SpriteSliceSelect_") && let Ok(id) = raw_id.parse() {
        draft.selected_slice = id;
        draft.property_scroll = 0.0;
        return true;
    }
    if let Some(index) = name.strip_prefix("SpriteSlicePivot_").and_then(|s| s.parse::<usize>().ok()) {
        let inherited = draft.settings.pivot;
        draft.checkpoint();
        if let Some(slice) = selected_mut(draft) {
            slice.pivot = match index { 0 => None, 1..=9 => Some([((index - 1) % 3) as f32 * 0.5, ((index - 1) / 3) as f32 * 0.5]), _ => Some(slice.pivot.unwrap_or(inherited)) };
        }
        return true;
    }
    if let Some(id) = name.strip_prefix("CanvasEdit_Slice") {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == name.strip_prefix("CanvasEdit_") { return true; }
        if let Some(value) = field_value(draft, &format!("Slice{id}")) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = name.strip_prefix("CanvasEdit_").map(str::to_owned);
            state.numeric_draft = draft.field_error(&format!("Slice{id}")).map_or(value, str::to_owned);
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
        "SpriteSliceCreateBtn" => { draft.create_rect = !draft.create_rect; close_grid(draft); }
        "SpriteSliceGridBtn" => { draft.grid = Some([16, 12]); draft.create_rect = false; state.sprite_focus = Some("SpriteSliceGridBtn".into()); }
        "SpriteSliceCancelGridBtn" => close_grid(draft),
        "SpriteSliceUseGridBtn" => apply_grid(draft),
        "SpriteSliceFitBtn" => draft.editor_view = SpritePreview::default(),
        "SpriteSliceOneToOneBtn" => draft.editor_view = SpritePreview { zoom: Some(1.0), ..Default::default() },
        "SpriteSliceBorderToggle" => draft.show_border = !draft.show_border,
        "SpriteSliceBorderInheritBtn" => {
            let border = draft.settings.border;
            draft.checkpoint();
            if let Some(slice) = selected_mut(draft) { slice.border = slice.border.is_none().then_some(border); }
        }
        "SpriteSliceDeleteBtn" => {
            draft.checkpoint();
            draft.settings.slices.retain(|slice| slice.id != draft.selected_slice);
            draft.drop_removed_errors();
            draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id);
        }
        "SpriteSliceUndoBtn" => history(draft, false),
        "SpriteSliceRedoBtn" => history(draft, true),
        _ => return false,
    }
    true
}

pub(crate) fn apply_checked(state: &mut EditorState, app: &mut App, path: &std::path::Path) -> bool {
    let Some(draft) = state.sprite_import.as_mut().filter(|draft| draft.path() == path) else { return false };
    if draft.validation().is_some() {
        draft.property_scroll = 0.0;
        state.sprite_import_scroll = 0.0;
        return false;
    }
    let removed = removed_references(draft, app);
    if !removed.is_empty() && !draft.confirm_removed {
        draft.confirm_removed = true;
        draft.property_scroll = 0.0;
        state.sprite_import_scroll = 0.0;
        draft.error = Some(format!("Apply again to remove references: {}", removed.join(", ")));
        return false;
    }
    apply_draft(state, path)
}

pub(crate) fn cancel_tool(state: &mut EditorState) -> bool {
    if state.focus_panel != FocusPanel::SpriteEditor { return false; }
    let Some(draft) = &mut state.sprite_import else { return false };
    if state.open_menu == OpenMenu::CanvasPicker {
        state.close_menus();
        return true;
    }
    if draft.create_rect {
        draft.create_rect = false;
    } else if draft.grid.is_some() {
        close_grid(draft);
    } else { return false; }
    if state.numeric_field.as_deref().is_some_and(|field| field.starts_with("SliceCell")) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
    state.sprite_focus = Some("SpriteSliceCanvas".into());
    true
}

fn close_grid(draft: &mut SpriteImportDraft) {
    draft.grid = None;
    draft.set_field_error("SliceCellW", None);
    draft.set_field_error("SliceCellH", None);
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
        draft.drop_removed_errors();
        if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id); }
        draft.confirm_removed = false;
        draft.error = None;
    }
}

fn apply_grid(draft: &mut SpriteImportDraft) {
    if draft.field_error("SliceCellW").is_some() || draft.field_error("SliceCellH").is_some() { return; }
    let Some(cell) = draft.grid else { return };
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
    draft.checkpoint();
    draft.settings = settings;
    if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id); }
    draft.grid = None;
}

fn selected_mut(draft: &mut SpriteImportDraft) -> Option<&mut SpriteSlice> {
    draft.settings.slices.iter_mut().find(|slice| slice.id == draft.selected_slice)
}

fn field_value(draft: &SpriteImportDraft, field: &str) -> Option<String> {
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
    let value = state.numeric_draft.trim();
    let was_invalid = draft.field_error(field).is_some();
    if !was_invalid && field_value(draft, field).as_deref() == Some(value) { return true; }
    if let Some(index) = ["SliceCellW", "SliceCellH"].iter().position(|id| *id == field) {
        if let (Some(cell), Ok(number)) = (draft.grid.as_mut(), value.parse::<std::num::NonZeroU32>()) {
            cell[index] = number.get();
            if was_invalid { draft.set_field_error(field, None); }
        } else { draft.set_field_error(field, Some(value)); }
        return true;
    }
    let before = draft.settings.clone();
    let border = draft.settings.border;
    let pivot = draft.settings.pivot;
    let Some(slice) = selected_mut(draft) else { return true };
    let valid = if field == "SliceName" { slice.name = value.into(); true }
    else if let Some(index) = RECT_FIELDS.iter().position(|id| *id == field) {
        value.parse::<u32>().is_ok_and(|v| { slice.rect_px[index] = v; true })
    } else if let Some(index) = BORDER_FIELDS.iter().position(|id| *id == field) {
        value.parse::<f32>().is_ok_and(|v| v.is_finite() && { slice.border.get_or_insert(border)[index] = v; true })
    } else if let Some(index) = PIVOT_FIELDS.iter().position(|id| *id == field) {
        value.parse::<f32>().is_ok_and(|v| v.is_finite() && { slice.pivot.get_or_insert(pivot)[index] = v; true })
    } else { false };
    if valid {
        if was_invalid { draft.set_field_error(field, None); }
        if draft.settings != before { draft.undo.push(before); draft.redo.clear(); }
        draft.confirm_removed = false;
        draft.error = None;
    } else { draft.set_field_error(field, Some(value)); }
    if draft.validation().is_some() { draft.property_scroll = 0.0; }
    true
}

#[derive(Clone, Copy, Debug)]
enum DragKind { Create, Move, Resize([i8; 2]), Pivot, Border(usize), Pan }

#[derive(Clone, Debug)]
pub(crate) struct SliceDrag {
    kind: DragKind,
    original: [u32; 4],
    from: [f32; 2],
    image: [f32; 4],
    initial_pan: [f32; 2],
    selected_before: u32,
    editor_view: bool,
    before: SpriteImportSettings,
}

pub(crate) fn begin_drag(state: &mut EditorState, view: UiRect, pos: [f32; 2], pan: bool, editor_view: bool) -> Option<SliceDrag> {
    let path = preview_path(state, editor_view)?.to_owned();
    let draft = draft_mut(state, &path);
    let source = draft.source_size;
    if source.contains(&0) { return None; }
    let mut image = physical_image_rect(state, &path, source, [view.width, view.height], editor_view);
    image[0] += view.x;
    image[1] += view.y;
    let draft = state.sprite_import.as_ref()?;
    let selected_before = draft.selected_slice;
    let initial_pan = draft.preview(editor_view).pan;
    if pan { return Some(SliceDrag { kind: DragKind::Pan, original: [0; 4], from: pos, image, initial_pan, selected_before, editor_view, before: draft.settings.clone() }); }
    if !editor_view || draft.grid.is_some() { return None; }
    let hit_scale = state.sprite_dpi.get();
    let mut best = None;
    if !draft.create_rect {
        for slice in &draft.settings.slices {
            let [x, y, w, h] = dest_rect(image, draft.source_size, slice.rect_px);
            let inside = pos[0] >= x && pos[0] <= x + w && pos[1] >= y && pos[1] <= y + h;
            let selected = slice.id == draft.selected_slice;
            if selected && pos[0] >= x - 5.0 * hit_scale && pos[0] <= x + w + 5.0 * hit_scale && pos[1] >= y - 5.0 * hit_scale && pos[1] <= y + h + 5.0 * hit_scale {
                let edge = |p: f32, lo: f32, hi: f32| if (p - lo).abs() <= 4.0 * hit_scale { -1 } else if (p - hi).abs() <= 4.0 * hit_scale { 1 } else { 0 };
                let axes = [edge(pos[0], x, x + w), edge(pos[1], y, y + h)];
                let pivot = slice.pivot.unwrap_or(draft.settings.pivot);
                let (sx, sy) = (w / slice.rect_px[2].max(1) as f32, h / slice.rect_px[3].max(1) as f32);
                let [l, b, r, t] = slice.border.unwrap_or(draft.settings.border);
                let kind = if axes != [0; 2] { DragKind::Resize(axes) }
                else if (pos[0] - (x + w * pivot[0])).abs() <= 5.0 * hit_scale && (pos[1] - (y + h * (1.0 - pivot[1]))).abs() <= 5.0 * hit_scale { DragKind::Pivot }
                else if let Some(side) = [pos[0] - x - l * sx, pos[1] - y - h + b * sy, pos[0] - x - w + r * sx, pos[1] - y - t * sy]
                    .iter().position(|d| draft.show_border && d.abs() <= 3.0 * hit_scale) { DragKind::Border(side) }
                else { DragKind::Move };
                best = Some((slice.id, slice.rect_px, kind));
                break;
            }
            if inside { best = Some((slice.id, slice.rect_px, DragKind::Move)); }
        }
    }
    let (id, original, kind) = best.or_else(|| {
        (draft.create_rect && pos[0] >= image[0] && pos[0] <= image[0] + image[2] && pos[1] >= image[1] && pos[1] <= image[1] + image[3])
            .then_some((0, [0; 4], DragKind::Create))
    })?;
    let draft = state.sprite_import.as_mut()?;
    if id != 0 { draft.selected_slice = id; }
    Some(SliceDrag { kind, original, from: pos, image, initial_pan, selected_before, editor_view, before: draft.settings.clone() })
}

pub(crate) fn finish_drag(state: &mut EditorState, drag: SliceDrag, pos: [f32; 2]) {
    if matches!(drag.kind, DragKind::Pan) { update_drag(state, &drag, pos); return; }
    if (pos[0] - drag.from[0]).hypot(pos[1] - drag.from[1]) < 3.0 * state.sprite_dpi.get() { return; }
    let Some(draft) = state.sprite_import.as_mut() else { return };
    let source = draft.source_size;
    let source_pos = |pos: [f32; 2]| -> [f32; 2] { std::array::from_fn(|i| ((pos[i] - drag.image[i]) * source[i] as f32 / drag.image[i + 2]).clamp(0.0, source[i] as f32)) };
    let from = source_pos(drag.from);
    let to = source_pos(pos);
    draft.undo.push(drag.before);
    draft.redo.clear();
    draft.error = None;
    draft.confirm_removed = false;
    if matches!(drag.kind, DragKind::Create) {
        let lo = std::array::from_fn::<_, 2, _>(|i| (from[i].min(to[i]).floor() as u32).min(source[i].saturating_sub(1)));
        let hi = std::array::from_fn::<_, 2, _>(|i| (from[i].max(to[i]).ceil() as u32).max(lo[i] + 1));
        let name = format!("Slice {}", draft.settings.next_slice_id);
        match draft.settings.add_slice(name, [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]]) {
            Ok(id) => { draft.settings.mode = SpriteMode::Multiple; draft.selected_slice = id; draft.create_rect = false; }
            Err(error) => draft.error = Some(error.to_string()),
        }
        return;
    }
    let border = draft.settings.border;
    let Some(slice) = selected_mut(draft) else { return };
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
        _ => {}
    }
}

pub(crate) fn update_drag(state: &mut EditorState, drag: &SliceDrag, pos: [f32; 2]) {
    if matches!(drag.kind, DragKind::Pan) && let Some(draft) = &mut state.sprite_import {
        let dpi = state.sprite_dpi.get();
        draft.preview_mut(drag.editor_view).pan = std::array::from_fn(|i| drag.initial_pan[i] + (pos[i] - drag.from[i]) / dpi);
    }
}

pub(crate) fn cancel_drag(state: &mut EditorState, drag: &SliceDrag) {
    let Some(draft) = &mut state.sprite_import else { return };
    draft.selected_slice = drag.selected_before;
    if matches!(drag.kind, DragKind::Create) { draft.create_rect = false; }
    if matches!(drag.kind, DragKind::Pan) { draft.preview_mut(drag.editor_view).pan = drag.initial_pan; }
}
