//! Publish Inspector keyboard orders from the same pre-popover layout.

use crate::state::{ActiveModal, EditorState, FocusPanel};
use me_app::App;
use me_ui::{UiNode, UiTree, WidgetKind};

pub(super) fn register(tree: &mut UiTree, app: &App, state: &EditorState) {
    let mut physics_3d = crate::inspector_components::physics_3d::FocusRegistration::new(state);
    let mut physics_2d = crate::physics_2d::FocusRegistration::new(app, state);
    let mut skin = crate::inspector_skin2d::FocusRegistration::new(state);
    let mut font = crate::inspector_font_ui::FocusRegistration::new(state);
    let mut tab_order = state.canvas_tab_order.borrow_mut();
    let (viewport, fields) = &mut *tab_order;
    fields.clear();

    let settings = state.active_modal == ActiveModal::ProjectSettings;
    let target = state.canvas_controls.focus.as_deref().filter(|id| state.focus_panel == FocusPanel::Inspector && highlight_control(id));
    let mut highlight = None;
    let (mut inspector, mut content, mut settings_pane, mut font_content) = (None, None, None, None);
    let mut secondary_bounds: std::collections::HashMap<String, (Option<me_ui::UiRect>, Option<me_ui::UiRect>)> =
        std::collections::HashMap::new();
    for (id, node) in tree.iter() {
        let name = node.name.as_str();
        if crate::gpu_profiler_ui::is_timeline(name) { continue; }
        let bounds = match name {
            "InspectorBody" => Some(&mut inspector),
            "InspectorContent" => Some(&mut content),
            "SettingsPane" => Some(&mut settings_pane),
            "FontSettingsContent" => Some(&mut font_content),
            _ => None,
        };
        if let Some(bounds) = bounds {
            bounds.get_or_insert(node.computed_rect);
        } else if let Some(tab_id) = name.strip_prefix("InspectorBody_") {
            if !tab_id.is_empty() {
                secondary_bounds.entry(tab_id.to_owned()).or_default().0.get_or_insert(node.computed_rect);
            }
        } else if let Some(tab_id) = name.strip_prefix("InspectorContent_") {
            if !tab_id.is_empty() {
                secondary_bounds.entry(tab_id.to_owned()).or_default().1.get_or_insert(node.computed_rect);
            }
        }
        physics_3d.visit(id, node);
        physics_2d.visit(id, node);
        skin.visit(node);
        font.visit(node);
        if target == Some(name) { highlight.get_or_insert(id); }
        if let Some(control) = canvas_control(node, state, settings) { fields.push((control.to_owned(), node.computed_rect)); }
    }

    // Apply highlights in registration order; the Canvas outline can preserve an earlier outline color.
    physics_3d.finish(tree, inspector, settings_pane);
    physics_2d.finish(tree, inspector, settings_pane);
    skin.finish(inspector);
    font.finish(inspector, settings_pane, font_content);
    if let Some(body) = if settings { settings_pane } else { inspector } {
        *viewport = body;
        crate::insp_widgets::sort_tab_rows(fields);
        crate::inspector_standard_control_actions::order_scrollbar_header(fields, |(id, _)| id);
        use crate::inspector_image_fill_actions::{AMOUNT, SLIDER};
        if let (Some(amount), Some(slider)) = (fields.iter().position(|(id, _)| id == AMOUNT), fields.iter().position(|(id, _)| id == SLIDER))
            && amount < slider {
            fields[amount..=slider].rotate_right(1);
        }
    } else {
        fields.clear();
    }
    drop(tab_order);
    if let Some(id) = highlight { crate::inspector_canvas_controls::highlight_check_at(tree, id); }
    if let (Some(content), Some(body)) = (content, inspector) {
        let max = (content.height - body.height + 16.0).max(0.0);
        crate::panels::set_scroll_max(state, 3, max);
        crate::panels::inspector_scroll::sync_after_layout(tree, state, "inspector", body, max);
    }
    for (tab_id, (sec_body, sec_content)) in secondary_bounds {
        if let (Some(sec_content), Some(sec_body)) = (sec_content, sec_body) {
            let max = (sec_content.height - sec_body.height + 16.0).max(0.0);
            state.inspector_pro.set_secondary_scroll_max(&tab_id, max);
            crate::panels::inspector_scroll::sync_after_layout(tree, state, &tab_id, sec_body, max);
        }
    }
}

fn highlight_control(id: &str) -> bool {
    crate::insp_widgets::shared_tab_control(id) || crate::inspector_2d::adaptive::control(id) || crate::canvas_binding_ui::tab_control(id) || matches!(id, "Fold_UiScrollbar" | "Menu_UiScrollbar") || crate::inspector_2d::text_overflow::tab_control(id) || crate::inspector_event_trigger::tab_control(id) || crate::inspector_raw_image::tab_control(id)
}

fn canvas_control<'a>(node: &'a UiNode, state: &EditorState, settings: bool) -> Option<&'a str> {
    use crate::inspector_canvas_control_actions as canvas;
    if !settings && !node.style.hit_test_transparent && matches!(node.kind, WidgetKind::Button { .. }) && node.name != "CanvasEdit_OrderInLayer" && crate::insp_widgets::shared_tab_control(&node.name) {
        return Some(&node.name);
    }
    if !settings && !state.is_playing && !node.style.hit_test_transparent && crate::inspector_raw_image::tab_control(&node.name) { return Some(&node.name); }
    if !settings && !state.is_playing && !node.style.hit_test_transparent && crate::inspector_image_fill::gradient::tab_control(&node.name) { return Some(&node.name); }
    if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_event_trigger::tab_control(&node.name) { return Some(&node.name); }
    if !settings && !node.style.hit_test_transparent && crate::inspector_virtual_list::input::is_field(&node.name) { return Some(&node.name); }
    if !settings && (node.name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_tilemap::tab_control(&node.name) && !node.style.hit_test_transparent) && matches!(node.kind, WidgetKind::Button { .. }) { return Some(&node.name); }
    if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_2d::adaptive::control(&node.name) { return Some(&node.name); }
    if !settings && matches!(node.kind, WidgetKind::Button { .. }) && (crate::canvas_binding_ui::tab_control(&node.name) || canvas::is_field(&node.name) || canvas::is_check(&node.name) || crate::inspector_2d::text_overflow::tab_control(&node.name) || crate::inspector_image_fill_actions::is_control(&node.name) || crate::inspector_graphic_effects::tab_control(state, &node.name) || crate::inspector_panel::trail::tab_control(state, &node.name) || crate::inspector_standard_control_actions::is_scrollbar_control(&node.name) || crate::inspector_canvas_sprite_swap::tab_control(&node.name)) {
        return Some(&node.name);
    }
    if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_skin2d::swap::tab_control(&node.name) {
        return Some(&node.name);
    }
    let field = node.name.strip_prefix("CanvasEdit_").or_else(|| crate::lighting_2d_actions::input_id(&node.name)).filter(|name| !name.contains("::"))?;
    use crate::inspector_image_fill_actions::{alpha, slicing};
    if matches!(field, alpha::FIELD | slicing::FIELD) && !matches!(node.kind, WidgetKind::Button { .. }) { return None; }
    if node.style.hit_test_transparent && (state.inspected_entities().len() > 1 || field == "UiText" || field.starts_with("InlineSprite")) { return None; }
    if field.starts_with("Lighting2dIntensity@") { return None; }
    if matches!(node.kind, WidgetKind::Panel) && (field.starts_with("Layout") || field.starts_with("Rect") || field.starts_with("Anchor") || field == crate::canvas_layout_actions::aspect::RATIO) { return None; }
    if settings != field.starts_with("P2_Gravity_") { return None; }
    Some(field)
}

#[cfg(test)]
mod tests;
