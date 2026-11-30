//! Source-pixel slice authoring in the central Sprite Editor dock.

use crate::inspector_2d::{action, field, picker};
use crate::kit;
use crate::sprite_importer::{EDITOR_VIEW_ID, SpriteImportDraft, apply_draft, preview_image_rect};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{SpriteImportSettings, SpriteMode, SpriteSlice};
use me_ui::{FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const RECT_FIELDS: [&str; 4] = ["SliceRectX", "SliceRectY", "SliceRectW", "SliceRectH"];
const BORDER_FIELDS: [&str; 4] = ["SliceLeft", "SliceBottom", "SliceRight", "SliceTop"];
const PIVOT_FIELDS: [&str; 2] = ["SlicePivotX", "SlicePivotY"];
const PIVOTS: &[&str] = &["Inherit", "Bottom Left", "Bottom Center", "Bottom Right", "Middle Left", "Center", "Middle Right", "Top Left", "Top Center", "Top Right", "Custom"];

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let panel = tree.spawn("SpriteEditorPane", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let Some(draft) = &state.sprite_import else { return panel };
    let title = kit::row(tree, "SpriteEditorHeader", 30.0, 6.0, [6.0; 2]);
    let label = kit::text_grow(tree, "SpriteEditorTitle", &draft.path().file_name().unwrap_or_default().to_string_lossy(), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(title, label);
    action(tree, state, title, "SpriteEditorApplyBtn", "Apply");
    action(tree, state, title, "SpriteEditorCancelBtn", "Cancel");
    tree.add_child(panel, title);
    let toolbar = kit::row(tree, "SpriteEditorToolbar", 29.0, 3.0, [6.0; 2]);
    for (id, caption) in [("SpriteSliceCreateBtn", if draft.create_rect { "Drag to Create" } else { "Create Rect" }), ("SpriteSliceGridBtn", "Grid Slice…"), ("SpriteSliceFitBtn", "Fit"), ("SpriteSliceOneToOneBtn", "1:1")] {
        action(tree, state, toolbar, id, caption);
    }
    if w >= 475.0 { action(tree, state, toolbar, "SpriteSliceBorderToggle", if draft.show_border { "Hide Border" } else { "Show Border" }); }
    if w >= 635.0 {
        action(tree, state, toolbar, "SpriteSliceUndoBtn", "Undo");
        action(tree, state, toolbar, "SpriteSliceRedoBtn", "Redo");
    }
    tree.add_child(panel, toolbar);

    if let Some([cw, ch]) = draft.grid {
        let grid = kit::row(tree, "SpriteGridOptions", 29.0, 4.0, [6.0; 2]);
        for (id, label, value) in [("SliceCellW", "Cell W", cw), ("SliceCellH", "Cell H", ch)] {
            field(tree, state, grid, id, label, &value.to_string(), 24.0);
        }
        action(tree, state, grid, "SpriteSliceUseGridBtn", "Use Grid");
        action(tree, state, grid, "SpriteSliceCancelGridBtn", "Cancel Grid");
        tree.add_child(panel, grid);
        let [iw, ih] = draft.source_size;
        let desc = format!("{} columns × {} rows · right margin {} px · bottom margin {} px", iw / cw, ih / ch, iw % cw, ih % ch);
        let text = kit::text(tree, "SpriteGridSummary", &desc, 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(panel, text);
    }

    let settings = &draft.settings;
    let selected_for_animation = animation_selection(state, draft);
    let error = draft.error.clone().or_else(|| settings.validate(draft.source_size).err().map(|error| error.to_string()));
    if let Some(error) = error {
        let label = kit::text(tree, "SpriteSliceValidation", &error, 11.0, pk::WARN, FontKind::Sans, Some(w));
        tree.add_child(panel, label);
    }
    let wide = w >= 630.0;
    let side = if wide { 228.0 } else { w };
    let list = if w >= 760.0 { 152.0 } else { 0.0 };
    let view_w = (w - if wide { side + list } else { 0.0 }).max(40.0);
    let free_h = (h - if draft.grid.is_some() { 128.0 } else { 88.0 }).max(100.0);
    let view_h = if wide { free_h } else { (free_h * 0.46).clamp(95.0, 220.0) };
    let body = tree.spawn("SpriteEditorBody", WidgetKind::Panel, UiStyle { direction: if wide { FlexDir::Row } else { FlexDir::Column }, width: Some(w), height: Some(free_h), clip_children: true, ..Default::default() });
    let selected = settings.slices.iter().find(|slice| slice.id == draft.selected_slice);
    if list > 0.0 {
        let sidebar = tree.spawn("SpriteSliceList", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(list), height: Some(free_h), clip_children: true, ..Default::default() });
        let title = kit::text(tree, "SpriteSliceListTitle", "Slices", 12.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(sidebar, title);
        let take = ((free_h - 56.0) / 24.0).max(1.0) as usize;
        let offset = settings.slices.iter().position(|slice| slice.id == draft.selected_slice).unwrap_or(0).saturating_sub(take / 2);
        for slice in settings.slices.iter().skip(offset).take(take) {
            let button = kit::text_btn(tree, state, &format!("SpriteSliceSelect_{}", slice.id), None, &format!("{} #{}", slice.name, slice.id), false, 23.0, false, selected_for_animation.contains(&slice.id), pk::HI);
            tree.add_child(sidebar, button);
        }
        tree.add_child(body, sidebar);
    }
    let view = tree.spawn("SpriteSliceCanvas", WidgetKind::ViewportSlot { view_id: EDITOR_VIEW_ID, title: "Sprite source".into() }, UiStyle { width: Some(view_w), height: Some(view_h), clip_children: true, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default() });
    let image = preview_image_rect(state, draft.path(), draft.source_size, [view_w, view_h], true);
    if let Some([cw, ch]) = draft.grid {
        for rect in grid_rects(draft.source_size, [cw, ch]).take(4096) {
            overlay(tree, view, "Grid", dest_rect(image, draft.source_size, rect), pk::IC_CANVAS, true);
        }
    } else {
        for slice in settings.slices.iter().take(4096) {
            let bounds = dest_rect(image, draft.source_size, slice.rect_px);
            let chosen = slice.id == draft.selected_slice;
            let anim_selected = selected_for_animation.contains(&slice.id);
            overlay(tree, view, "Rect", bounds, if chosen { pk::WARN } else if anim_selected { pk::PINK } else { pk::RECT_OUTLINE }, true);
            if chosen { draw_handles(tree, view, bounds, slice, settings, draft.show_border); }
        }
    }
    tree.add_child(body, view);
    let props = tree.spawn("SpriteSliceProperties", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(side), pad: Some([5.0, 2.0, 5.0, 2.0]), height: Some(if wide { free_h } else { (free_h - view_h).max(80.0) }), clip_children: true, ..Default::default() });
    picker(tree, state, props, "SpriteSliceListPickBtn", "Slices", &selected.map_or_else(|| "None".into(), |s| format!("{} #{}", s.name, s.id)));
    if let Some(slice) = selected {
        let mut rows = vec![("SliceName", "Name", slice.name.clone())];
        rows.extend(RECT_FIELDS.into_iter().zip(["X (px)", "Y (px)", "Width (px)", "Height (px)"]).zip(slice.rect_px).map(|((id, label), v)| (id, label, v.to_string())));
        let pivot = slice.pivot.unwrap_or(settings.pivot);
        let border = slice.border.unwrap_or(settings.border);
        rows.extend(PIVOT_FIELDS.into_iter().zip(["Pivot X", "Pivot Y"]).zip(pivot).map(|((id, label), v)| (id, label, v.to_string())));
        rows.extend(BORDER_FIELDS.into_iter().zip(["Left (px)", "Bottom (px)", "Right (px)", "Top (px)"]).zip(border).map(|((id, label), v)| (id, label, v.to_string())));
        let top = kit::row(tree, "SlicePropertyActions", 26.0, 3.0, [0.0; 2]);
        action(tree, state, top, "SpriteSliceDeleteBtn", "Remove");
        let saved = crate::canvas_preview::asset_meta(draft.path()).is_some_and(|meta| meta.sprite.slices.iter().any(|saved| saved.id == slice.id));
        let creation = kit::row(tree, "SpriteSliceCreation", 26.0, 3.0, [0.0; 2]);
        for (id, label) in [("SpriteSliceCreateTileBtn", "Create Tile…"), ("SpriteSliceCreateAnimTileBtn", "Create Animated Tile…")] {
            if !state.is_playing && saved { action(tree, state, creation, id, label); }
            else {
                let disabled = kit::text(tree, format!("{id}::disabled"), label, 11.0, pk::DIM, me_ui::FontKind::Sans, None);
                tree.add_child(creation, disabled);
            }
        }
        tree.add_child(props, creation);
        let rule = kit::row(tree, "SpriteSliceRuleCreation", 26.0, 3.0, [0.0; 2]);
        if !state.is_playing && saved { action(tree, state, rule, "SpriteSliceCreateRuleTileBtn", "Create Rule Tile…"); }
        else {
            let disabled = kit::text(tree, "SpriteSliceCreateRuleTileBtn::disabled", "Create Rule Tile…", 11.0, pk::DIM, FontKind::Sans, None);
            tree.add_child(rule, disabled);
        }
        tree.add_child(props, rule);
        action(tree, state, top, "SpriteSliceBorderInheritBtn", if slice.border.is_none() { "Custom Border" } else { "Inherit Border" });
        tree.add_child(props, top);
        picker(tree, state, props, "SpriteSlicePivotPickBtn", "Pivot", if slice.pivot.is_some() { "Custom / Preset" } else { "Inherit" });
        let viewport_h = (if wide { free_h } else { free_h - view_h } - 128.0).max(26.0);
        crate::panels::set_scroll_max(state, 1, (rows.len() as f32 * 24.0 - viewport_h + 6.0).max(0.0));
        let start = (state.insp_scroll / 24.0) as usize;
        for (id, label, value) in rows.into_iter().skip(start) { field(tree, state, props, id, label, &value, 24.0); }
    }
    tree.add_child(body, props);
    tree.add_child(panel, body);
    panel
}

fn overlay(tree: &mut UiTree, parent: UiNodeId, name: &str, [x, y, w, h]: [f32; 4], color: [f32; 4], border: bool) {
    let node = tree.spawn(format!("SpriteSliceCanvas::{name}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w.max(0.0)), height: Some(h.max(0.0)), overlay: true, corner_radius: 0.0, fill_color: if border { [0.0; 4] } else { color }, border_color: color, border_width: if border { 1.0 } else { 0.0 }, ..Default::default() });
    tree.add_child(parent, node);
}

fn draw_handles(tree: &mut UiTree, view: UiNodeId, [x, y, w, h]: [f32; 4], slice: &SpriteSlice, settings: &SpriteImportSettings, show_border: bool) {
    let [px, py] = slice.pivot.unwrap_or(settings.pivot);
    let (px, py) = (x + w * px, y + h * (1.0 - py));
    overlay(tree, view, "PivotX", [px - 6.0, py, 13.0, 1.0], pk::IC_CANVAS, false);
    overlay(tree, view, "PivotY", [px, py - 6.0, 1.0, 13.0], pk::IC_CANVAS, false);
    for (hx, hy) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)] {
        overlay(tree, view, "Handle", [x + w * hx - 2.0, y + h * hy - 2.0, 5.0, 5.0], pk::WARN, false);
    }
    if show_border {
        let [l, b, r, t] = slice.border.unwrap_or(settings.border);
        let sx = w / slice.rect_px[2].max(1) as f32;
        let sy = h / slice.rect_px[3].max(1) as f32;
        for (edge, xx, yy, value) in [("L", x + l * sx, y + 2.0, l), ("R", x + w - r * sx, y + h - 18.0, r)] {
            for dy in (0..h.ceil().max(0.0) as usize).step_by(8).take(512) {
                overlay(tree, view, "BorderV", [xx, y + dy as f32, 1.0, (h - dy as f32).clamp(0.0, 4.0)], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx + 3.0, yy]);
        }
        for (edge, xx, yy, value) in [("T", x + w * 0.75, y + t * sy, t), ("B", x + w * 0.25, y + h - b * sy, b)] {
            for dx in (0..w.ceil().max(0.0) as usize).step_by(8).take(512) {
                overlay(tree, view, "BorderH", [x + dx as f32, yy, (w - dx as f32).clamp(0.0, 4.0), 1.0], pk::IC_CANVAS, false);
            }
            border_label(tree, view, edge, value, [xx, yy + 3.0]);
        }
    }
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

fn dest_rect(rect: [f32; 4], [iw, ih]: [u32; 2], [x, y, w, h]: [u32; 4]) -> [f32; 4] {
    let (sx, sy) = (rect[2] / iw.max(1) as f32, rect[3] / ih.max(1) as f32);
    [rect[0] + x as f32 * sx, rect[1] + y as f32 * sy, w as f32 * sx, h as f32 * sy]
}

fn grid_rects([w, h]: [u32; 2], [cw, ch]: [u32; 2]) -> impl Iterator<Item = [u32; 4]> {
    (0..h / ch).flat_map(move |y| (0..w / cw).map(move |x| [x * cw, y * ch, cw, ch]))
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
        "SpriteSliceListPickBtn" => Some(draft.settings.slices.iter().map(|s| item(format!("SpriteSliceSelect_{}", s.id), None, &s.name, "")).collect()),
        "SpriteSlicePivotPickBtn" => Some(PIVOTS.iter().enumerate().map(|(i, text)| item(format!("SpriteSlicePivot_{i}"), None, *text, "")).collect()),
        _ => None,
    }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = state.sprite_import.as_mut() else { return false };
    if name == "SpriteEditorApplyBtn" {
        let path = draft.path().to_owned();
        let removed = removed_references(draft, app);
        if !removed.is_empty() && !draft.confirm_removed {
            draft.confirm_removed = true;
            draft.error = Some(format!("Apply again to remove references: {}", removed.join(", ")));
        } else { apply_draft(state, &path); }
        return true;
    }
    if name == "SpriteEditorCancelBtn" {
        state.sprite_import = None;
        state.open_dock_panel("scene_view", "Scene", &["game_view", "sprite_editor"]);
        return true;
    }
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
        state.insp_scroll = 0.0;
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
            state.numeric_draft = value;
            state.canvas_replace_draft = true;
        }
        return true;
    }
    match name {
        "SpriteSliceListPickBtn" | "SpriteSlicePivotPickBtn" => {
            state.open_menu = OpenMenu::CanvasPicker;
            state.canvas_picker = Some(name.into());
        }
        "SpriteSliceCreateBtn" => { draft.create_rect = !draft.create_rect; draft.grid = None; }
        "SpriteSliceGridBtn" => { draft.grid = Some([16, 12]); draft.create_rect = false; }
        "SpriteSliceCancelGridBtn" => draft.grid = None,
        "SpriteSliceUseGridBtn" => apply_grid(draft),
        "SpriteSliceFitBtn" => { draft.zoom = None; draft.pan = [0.0; 2]; }
        "SpriteSliceOneToOneBtn" => { draft.zoom = Some(1.0); draft.pan = [0.0; 2]; }
        "SpriteSliceBorderToggle" => draft.show_border = !draft.show_border,
        "SpriteSliceBorderInheritBtn" => {
            let border = draft.settings.border;
            draft.checkpoint();
            if let Some(slice) = selected_mut(draft) { slice.border = slice.border.is_none().then_some(border); }
        }
        "SpriteSliceDeleteBtn" => {
            draft.checkpoint();
            draft.settings.slices.retain(|slice| slice.id != draft.selected_slice);
            draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id);
        }
        "SpriteSliceUndoBtn" => history(draft, false),
        "SpriteSliceRedoBtn" => history(draft, true),
        _ => return false,
    }
    true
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
        if !draft.settings.slices.iter().any(|slice| slice.id == draft.selected_slice) { draft.selected_slice = draft.settings.slices.first().map_or(0, |slice| slice.id); }
        draft.confirm_removed = false;
        draft.error = None;
    }
}

fn apply_grid(draft: &mut SpriteImportDraft) {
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
    if field_value(draft, field).as_deref() == Some(value) { return true; }
    if let Some(index) = ["SliceCellW", "SliceCellH"].iter().position(|id| *id == field) {
        if let (Some(cell), Ok(value)) = (draft.grid.as_mut(), value.parse::<std::num::NonZeroU32>()) { cell[index] = value.get(); }
        else { draft.error = Some("Grid cell dimensions require positive integers".into()); }
        return true;
    }
    let border = draft.settings.border;
    let pivot = draft.settings.pivot;
    draft.checkpoint();
    let Some(slice) = selected_mut(draft) else { return true };
    let valid = if field == "SliceName" { slice.name = value.into(); true }
    else if let Some(index) = RECT_FIELDS.iter().position(|id| *id == field) {
        value.parse::<u32>().is_ok_and(|value| { slice.rect_px[index] = value; true })
    } else if let Some(index) = BORDER_FIELDS.iter().position(|id| *id == field) {
        value.parse::<f32>().is_ok_and(|value| { slice.border.get_or_insert(border)[index] = value; true })
    } else if let Some(index) = PIVOT_FIELDS.iter().position(|id| *id == field) {
        value.parse::<f32>().is_ok_and(|value| { slice.pivot.get_or_insert(pivot)[index] = value; true })
    } else { false };
    if !valid { draft.error = Some("Enter a valid numeric value".into()); }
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
    before: SpriteImportSettings,
}

pub(crate) fn begin_drag(state: &mut EditorState, view: UiRect, pos: [f32; 2], pan: bool) -> Option<SliceDrag> {
    let draft = state.sprite_import.as_ref()?;
    let mut image = preview_image_rect(state, draft.path(), draft.source_size, [view.width, view.height], true);
    image[0] += view.x;
    image[1] += view.y;
    if pan { return Some(SliceDrag { kind: DragKind::Pan, original: [0; 4], from: pos, image, initial_pan: draft.pan, before: draft.settings.clone() }); }
    let mut best = None;
    if !draft.create_rect {
        for slice in &draft.settings.slices {
            let [x, y, w, h] = dest_rect(image, draft.source_size, slice.rect_px);
            let inside = pos[0] >= x && pos[0] <= x + w && pos[1] >= y && pos[1] <= y + h;
            let selected = slice.id == draft.selected_slice;
            if selected && pos[0] >= x - 5.0 && pos[0] <= x + w + 5.0 && pos[1] >= y - 5.0 && pos[1] <= y + h + 5.0 {
                let edge = |p: f32, lo: f32, hi: f32| if (p - lo).abs() <= 4.0 { -1 } else if (p - hi).abs() <= 4.0 { 1 } else { 0 };
                let axes = [edge(pos[0], x, x + w), edge(pos[1], y, y + h)];
                let pivot = slice.pivot.unwrap_or(draft.settings.pivot);
                let (sx, sy) = (w / slice.rect_px[2].max(1) as f32, h / slice.rect_px[3].max(1) as f32);
                let [l, b, r, t] = slice.border.unwrap_or(draft.settings.border);
                let kind = if axes != [0; 2] { DragKind::Resize(axes) }
                else if (pos[0] - (x + w * pivot[0])).abs() <= 5.0 && (pos[1] - (y + h * (1.0 - pivot[1]))).abs() <= 5.0 { DragKind::Pivot }
                else if let Some(side) = [pos[0] - x - l * sx, pos[1] - y - h + b * sy, pos[0] - x - w + r * sx, pos[1] - y - t * sy]
                    .iter().position(|d| draft.show_border && d.abs() <= 3.0) { DragKind::Border(side) }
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
    Some(SliceDrag { kind, original, from: pos, image, initial_pan: draft.pan, before: draft.settings.clone() })
}

pub(crate) fn finish_drag(state: &mut EditorState, drag: SliceDrag, pos: [f32; 2]) {
    let Some(draft) = state.sprite_import.as_mut() else { return };
    if (pos[0] - drag.from[0]).hypot(pos[1] - drag.from[1]) < 3.0 { return; }
    if matches!(drag.kind, DragKind::Pan) {
        draft.pan = std::array::from_fn(|i| drag.initial_pan[i] + pos[i] - drag.from[i]);
        return;
    }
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

pub(crate) fn zoom(state: &mut EditorState, view: UiRect, pos: [f32; 2], delta: f32) {
    let Some(draft) = state.sprite_import.as_ref() else { return };
    let image = preview_image_rect(state, draft.path(), draft.source_size, [view.width, view.height], true);
    let old = image[2] / draft.source_size[0].max(1) as f32;
    let next = (old * (delta * 0.13).exp()).clamp(0.02, 96.0);
    let draft = state.sprite_import.as_mut().unwrap();
    let center = [view.x + view.width * 0.5, view.y + view.height * 0.5];
    for i in 0..2 { draft.pan[i] = (draft.pan[i] + center[i] - pos[i]) * (next / old) + pos[i] - center[i]; }
    draft.zoom = Some(next);
}
