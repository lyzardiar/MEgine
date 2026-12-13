use std::{cell::RefCell, collections::HashMap};

use crate::controls_ctx::{hover_name, region_at};
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_ui::{FlexDir, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

use super::{ASSET_SCROLL, SCROLLS, SLICE_LIST, SLICE_PROPERTIES};

#[derive(Default)]
pub(crate) struct State {
    order: RefCell<Vec<Stop>>,
    pub(super) scroll_pairs: std::cell::Cell<[Option<(UiNodeId, UiNodeId)>; SCROLLS.len()]>,
    pub(super) hints: RefCell<HashMap<String, String>>,
    pub(crate) target: Option<String>,
    pub(crate) grid_anchor: Option<String>,
    entered: Option<(String, String)>,
    pub(crate) list_scroll: f32,
    pub(crate) properties_scroll: f32,
    pub(crate) leave: Option<super::leave::Leave>,
}

#[derive(Clone)]
struct Stop {
    name: String,
    reveal: Option<(&'static str, f32, f32)>,
}

impl State {
    pub(crate) fn has_camera_stops(&self) -> bool { self.order.borrow().iter().any(|stop| camera_control(&stop.name)) }
}

pub(crate) fn begin_frame(state: &EditorState) {
    state.sprite_ui.hints.borrow_mut().clear();
    state.sprite_ui.scroll_pairs.set([None; SCROLLS.len()]);
}

fn find(tree: &UiTree, name: &str) -> Option<(UiNodeId, UiRect)> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, node)| (id, node.computed_rect))
}

fn offset(tree: &UiTree, viewport: &str, content: &str) -> Option<(UiRect, f32, f32)> {
    let (_, viewport) = find(tree, viewport)?;
    let (_, content) = find(tree, content)?;
    Some((viewport, (viewport.y - content.y).max(0.0), (content.height - viewport.height).max(0.0)))
}

pub(crate) fn clamp_scroll(tree: &mut UiTree, state: &EditorState) -> bool {
    let mut changed = false;
    for ((viewport, content), pair) in SCROLLS.into_iter().zip(state.sprite_ui.scroll_pairs.get()) {
        let Some((view, id)) = pair else { continue };
        let Some(view) = tree.get(view).filter(|node| node.name == viewport) else { continue };
        let Some(body) = tree.get(id).filter(|node| node.name == content) else { continue };
        let y = (view.computed_rect.y - body.computed_rect.y).max(0.0);
        let max = (body.computed_rect.height - view.computed_rect.height).max(0.0);
        if ASSET_SCROLL.contains(&viewport) { crate::panels::set_scroll_max(state, 3, max); }
        if y <= max + 0.01 { continue; }
        let style = body.style;
        tree.set_style(id, UiStyle { absolute_pos: Some([0.0, -max]), ..style });
        changed = true;
    }
    changed
}

fn set_scroll(state: &mut EditorState, viewport: &str, value: f32) {
    match viewport {
        SLICE_LIST => state.sprite_ui.list_scroll = value,
        SLICE_PROPERTIES => state.sprite_ui.properties_scroll = value,
        _ => state.insp_scroll = value,
    }
}

pub(crate) fn scroll(state: &mut EditorState, tree: &UiTree, [x, y]: [f32; 2], lines: f32) -> bool {
    for (viewport, content) in SCROLLS {
        if region_at(tree, x, y, &[viewport]).is_none() { continue; }
        if let Some((_, scroll, max)) = offset(tree, viewport, content) {
            set_scroll(state, viewport, (scroll - lines * super::ROW).clamp(0.0, max));
        }
        return true;
    }
    false
}

fn is_numeric(field: &str) -> bool {
    field.starts_with("Slice") || field.starts_with("Import") || field.starts_with("CamPixel")
        || matches!(field, "AtlasPadding" | "CamOrthoSize")
}

pub(crate) fn editing(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(is_numeric)
}

pub(crate) fn capture_input(state: &mut EditorState, name: &str) {
    if let Some(field) = name.strip_prefix("CanvasEdit_").filter(|name| is_numeric(name))
        && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field)
        && state.sprite_ui.entered.as_ref().is_none_or(|(current, _)| current != field)
    {
        state.sprite_ui.entered = Some((field.to_owned(), state.numeric_draft.clone()));
    }
}

pub(crate) fn unchanged_input(state: &mut EditorState, field: &str) -> bool {
    state.sprite_ui.entered.take().is_some_and(|(entered, value)| entered == field && value == state.numeric_draft)
}

pub(crate) fn camera_control(name: &str) -> bool {
    matches!(name, "CamProjPickBtn" | "CamClearFlagsPickBtn" | "Fold_PixelPerfect2D" | "CamPixelPerfectToggle" | "CanvasEdit_CamOrthoSize")
        || name.starts_with("CanvasEdit_CamPixel")
}

fn picker_owned(name: &str) -> bool {
    name.starts_with("SpriteAtlas") || name.starts_with("SpriteSlice") || name == crate::sprite_importer::normal_map::PICK || name.starts_with("SpriteMode")
        || name.starts_with("SpriteTexType") || name.starts_with("SpriteFilter") || name.starts_with("SpritePivot")
        || camera_control(name)
}

pub(crate) fn popup_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(picker_owned)
}

fn scope(tree: &UiTree, state: &EditorState) -> Option<(&'static str, bool)> {
    if state.active_modal != ActiveModal::None { return None; }
    if popup_open(state) { return Some(("ActivePopoverMenu", true)); }
    if state.open_menu != OpenMenu::None { return None; }
    match state.focus_panel {
        FocusPanel::SpriteEditor if state.sprite_ui.leave.is_some() => Some(("SpriteEditorLeave", true)),
        FocusPanel::SpriteEditor if state.sprite_import.as_ref().is_some_and(|draft| draft.grid.is_some()) => Some(("SpriteGridOptions", true)),
        FocusPanel::SpriteEditor => Some(("SpriteEditorPane", false)),
        FocusPanel::SpriteAssetInspector | FocusPanel::Project | FocusPanel::Assets => ASSET_SCROLL.into_iter().find(|id| find(tree, id).is_some()).map(|id| (id, false)),
        FocusPanel::Inspector => Some(("InspectorBody", false)),
        _ => None,
    }
}

pub(crate) fn register(tree: &mut UiTree, state: &EditorState) {
    let mut order = state.sprite_ui.order.borrow_mut();
    order.clear();
    let Some((scope, _)) = scope(tree, state) else { return };
    let Some((_, bounds)) = find(tree, scope) else { return };
    let mut stops = Vec::new();
    let mut highlight = None;
    for (id, node) in tree.iter() {
        let name = node.name.as_str();
        if name.contains("::") || name.starts_with("ActivePopoverMenu_Disabled_") { continue; }
        if scope == "InspectorBody" && !camera_control(name) && name != crate::inspector_camera_stack_2d::ADD { continue; }
        if !matches!(node.kind, WidgetKind::Button { .. }) && name != "SpriteSliceCanvas" { continue; }
        let mut parent = node.parent;
        let mut scroll_area = (scope == "InspectorBody").then_some("InspectorBody");
        let mut in_scope = false;
        let mut horizontal = true;
        let rect = node.computed_rect;
        while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
            if ancestor.style.clip_children && !inside_x(rect, ancestor.computed_rect) { horizontal = false; }
            if let Some((view, _)) = SCROLLS.iter().find(|(view, _)| *view == ancestor.name) { scroll_area = Some(view); }
            if ancestor.name == scope { in_scope = true; break; }
            parent = ancestor.parent;
        }
        if !in_scope || !horizontal || rect.height <= 0.0 || !inside_x(rect, bounds) { continue; }
        let scroll_bounds = scroll_area.and_then(|area| find(tree, area));
        let reveal = scroll_area.zip(scroll_bounds).and_then(|(area, (_, viewport))| {
            if viewport.height + 0.5 < rect.height { return None; }
            let (scroll, max) = SCROLLS.iter().find(|(view, _)| *view == area)
                .and_then(|(view, body)| offset(tree, view, body).map(|(_, scroll, max)| (scroll, max)))
                .unwrap_or((state.insp_scroll, state.scroll_max.get()[3]));
            let delta = if rect.y < viewport.y { rect.y - viewport.y } else { (bottom(rect) - bottom(viewport)).max(0.0) };
            Some((area, (scroll + delta).clamp(0.0, max), scroll + delta))
        });
        if reveal.is_none() && (rect.y < bounds.y - 0.5 || bottom(rect) > bottom(bounds) + 0.5) { continue; }
        if reveal.is_some_and(|(_, clamped, requested)| (clamped - requested).abs() > 0.5) { continue; }
        if state.sprite_ui.target.as_deref() == Some(name)
            && scroll_bounds.is_none_or(|(_, view)| rect.y >= view.y - 0.5 && bottom(rect) <= bottom(view) + 0.5) {
            highlight = Some((id, node.style));
        }
        let section = if scope != "SpriteEditorPane" { 0 } else {
            match scroll_area {
                Some(SLICE_LIST) => 1,
                Some(SLICE_PROPERTIES) => 3,
                _ if name == "SpriteSliceCanvas" => 2,
                _ => 0,
            }
        };
        stops.push((Stop { name: name.into(), reveal }, section, rect));
    }
    stops.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.y.total_cmp(&b.2.y)).then(a.2.x.total_cmp(&b.2.x)));
    order.extend(stops.into_iter().map(|(stop, _, _)| stop));
    if let Some((id, style)) = highlight {
        let border_color = if style.border_color == pk::ERR { pk::ERR } else { pk::PINK };
        tree.set_style(id, UiStyle { border_width: 1.0, border_color, ..style });
    }
}

fn inside_x(rect: UiRect, view: UiRect) -> bool { rect.width > 0.0 && rect.x >= view.x - 0.5 && rect.x + rect.width <= view.x + view.width + 0.5 }
fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }

pub(crate) fn pointer(tree: &UiTree, state: &mut EditorState, [x, y]: [f32; 2], name: &str) {
    if state.active_modal != ActiveModal::None { return; }
    if popup_open(state) && region_at(tree, x, y, &["ActivePopoverMenu"]).is_some() { return; }
    match region_at(tree, x, y, &["SpriteEditorPane", ASSET_SCROLL[0], ASSET_SCROLL[1]]).as_deref() {
        Some("SpriteEditorPane") => state.focus_panel = FocusPanel::SpriteEditor,
        Some(_) => state.focus_panel = FocusPanel::SpriteAssetInspector,
        None if camera_control(name) => state.focus_panel = FocusPanel::Inspector,
        None => { state.sprite_ui.target = None; return; }
    }
    state.sprite_ui.target = Some(name.into());
}

pub(crate) fn key(code: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.active_modal != ActiveModal::None || !matches!(state.focused_input, FocusedInput::None | FocusedInput::InspectorCanvas) { return false; }
    if state.open_menu != OpenMenu::None && !popup_open(state) { return false; }
    let popup = popup_open(state);
    if code == KeyCode::Tab || popup && matches!(code, KeyCode::ArrowDown | KeyCode::ArrowUp) {
        let stop = {
            let order = state.sprite_ui.order.borrow();
            if order.is_empty() { return false; }
            let reverse = if popup && code != KeyCode::Tab { code == KeyCode::ArrowUp } else { shift };
            let current = state.sprite_ui.target.as_ref().and_then(|name| order.iter().position(|stop| stop.name == *name));
            let count = order.len();
            let index = match current {
                Some(i) if reverse => (i + count - 1) % count,
                Some(i) => (i + 1) % count,
                None if reverse => count - 1,
                None => 0,
            };
            order[index].clone()
        };
        if !popup {
            if state.focused_input == FocusedInput::InspectorCanvas
                && state.numeric_field.as_deref().is_some_and(|field| crate::inspector_2d_actions::PIXEL_CAMERA_FIELDS.contains(&field))
            {
                crate::inspector_2d_actions::commit_field(state, app);
                if state.focused_input == FocusedInput::InspectorCanvas { return true; }
            } else {
                crate::keyboard::finish_text_focus(state, app);
            }
        }
        if let Some((area, offset, _)) = stop.reveal { set_scroll(state, area, offset); }
        state.sprite_ui.target = Some(stop.name.clone());
        if stop.name.starts_with("CanvasEdit_") {
            crate::control_actions::handle_unity_command(&stop.name, state, app, None);
            capture_input(state, &stop.name);
        }
        return true;
    }
    if matches!(code, KeyCode::Enter | KeyCode::Space) && state.focused_input == FocusedInput::None
        && let Some(target) = state.sprite_ui.target.clone()
        && state.sprite_ui.order.borrow().iter().any(|stop| stop.name == target) {
        if popup {
            state.sprite_ui.target = state.canvas_picker.clone();
            state.close_menus();
        }
        if target != "SpriteSliceCanvas" { crate::control_actions::handle_unity_command(&target, state, app, None); }
        return true;
    }
    false
}

pub(crate) fn attach_hint(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    if state.open_menu != OpenMenu::None || state.active_modal != ActiveModal::None { return false; }
    let hints = state.sprite_ui.hints.borrow();
    let hover = &state.hovered;
    let target = if hints.contains_key(hover) { hover } else if let Some(target) = &state.sprite_ui.target { target } else { return false };
    let Some(text) = hints.get(target) else { return false };
    let Some((_, anchor)) = find(tree, target) else { return false };
    if hover_name(tree, anchor.x + anchor.width * 0.5, anchor.y + anchor.height * 0.5) != *target { return false; }
    let width = (w - 12.0).clamp(80.0, 380.0);
    let x = anchor.x.clamp(4.0, (w - width - 4.0).max(4.0));
    let y = if h - bottom(anchor) >= 100.0 { bottom(anchor) + 2.0 } else { (anchor.y - 100.0).max(4.0) };
    let hint = tree.spawn("SpriteAuthoringHint", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), padding: 6.0, fill_color: pk::POPOVER, overlay: true, hit_test_transparent: true, absolute_pos: Some([x, y]), ..Default::default() });
    tree.add_child(root, hint);
    for line in text.lines() { super::message(tree, hint, "SpriteAuthoringHint::text", line, pk::HI); }
    true
}

pub(crate) fn title(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, path: &std::path::Path) {
    let font = me_ui::FontKind::SansSemibold;
    let title = if tree.get(parent).unwrap().style.direction == FlexDir::Row { kit::text_grow(tree, id, label, 12.0, pk::HI, font) }
        else { kit::text(tree, id, label, 12.0, pk::HI, font, Some(super::inner_width(tree, parent))) };
    tree.add_child(parent, title);
    super::hint(state, id, label, path);
}

pub(crate) fn escape(input: &mut crate::controls::EditorInputController, state: &mut EditorState) -> bool {
    use crate::sprite_authoring_ui::leave::{self, Leave};
    if input.cancel_sprite_preview_drag(state) { return true; }
    if popup_open(state) {
        state.sprite_ui.target = state.canvas_picker.clone();
        state.close_menus();
        return true;
    }
    if state.open_menu != OpenMenu::None || state.active_modal != ActiveModal::None { return false; }
    let sprite_editor = state.focus_panel == FocusPanel::SpriteEditor && state.dock.is_tab_active("sprite_editor");
    if sprite_editor && let Some(draft) = &mut state.sprite_import && draft.grid.take().is_some() {
        draft.clear_grid_fields();
        if state.numeric_field.as_deref().is_some_and(|field| field.starts_with("SliceCell")) {
            state.focused_input = FocusedInput::None;
            state.numeric_field = None;
            state.canvas_replace_draft = false;
            state.ime_preedit.clear();
        }
        state.sprite_ui.entered = None;
        state.sprite_ui.target = state.sprite_ui.grid_anchor.take();
        return true;
    }
    if editing(state) {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        state.sprite_ui.entered = None;
        return true;
    }
    if !sprite_editor || state.focused_input != FocusedInput::None { return false; }
    if state.sprite_ui.leave.take().is_some() {
        state.sprite_ui.target = None;
    } else if state.sprite_import.as_ref().is_some_and(|draft| draft.create_rect) {
        state.sprite_import.as_mut().unwrap().create_rect = false;
    } else {
        leave::request(state, Leave::Close);
    }
    true
}
