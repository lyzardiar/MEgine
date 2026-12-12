//! Pointer ownership and transient view state for Lighting 2D.

use crate::{lighting_2d_actions as actions, lighting_2d_gizmos as gizmos};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use crate::inspector_sorting_group::actions as sorting_group;
use winit::event::{ElementState, MouseButton};

pub(crate) fn motion(state: &mut EditorState, app: &mut App, cursor: [f32; 2]) -> bool {
    state.lighting_gizmo_cursor = cursor;
    if sorting_group::motion(state, app, cursor[0]) { return true; }
    if gizmos::dragging(state) { gizmos::motion(state, app, cursor); return true; }
    if let Some(mut drag) = state.lighting_number.take() {
        drag.motion(state, app, cursor[0]);
        state.lighting_number = Some(drag);
        return true;
    }
    false
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let sorting = sorting_group::finish(state, app, commit);
    let gizmo = gizmos::finish(state, app, commit);
    let slider = actions::finish_slider(state, app, commit);
    let tile = crate::sprite_importer::tile_normal::finish(state, commit);
    let number = state.lighting_number.take().is_some_and(|drag| drag.finish(state, app, commit));
    if gizmo || slider || number { app.tick_edit_only(); }
    sorting || gizmo || slider || number || tile
}

pub(crate) fn button(state: &mut EditorState, app: &mut App, button: MouseButton, event: ElementState) -> bool {
    if event.is_pressed() && state.hovered == "OpenAddCompBtn" { state.component_search = Default::default(); }
    if event.is_pressed() && sorting_group::dragging(state) { sorting_group::cancel(state, app); }
    let dragging = sorting_group::dragging(state) || gizmos::dragging(state) || state.lighting_number.is_some() || state.lighting_slider.is_some();
    if dragging && button == MouseButton::Left && event == ElementState::Released {
        finish(state, app, true);
    }
    dragging
}

pub(crate) fn begin_color(state: &mut EditorState, app: &App) {
    use crate::{canvas_color::CanvasColor, state::ColorTarget};
    if state.color_target == Some(ColorTarget::Canvas(CanvasColor::Light2D)) && let Some(entity) = state.inspected_entity()
        && let Some(light) = app.world.get::<me_render::Light2D>(entity)
    { state.lighting_slider = Some(actions::SliderBefore2D::Light(entity, light.clone())); }
}

pub(crate) fn keep_menu(state: &EditorState, id: &str) -> bool {
    (id == crate::component_search::INPUT && state.open_menu == OpenMenu::AddComponent) || sorting_group::keep_menu(state, id) ||
        id == "Create_ShadowCaster2D" && state.open_menu == OpenMenu::HierContext ||
        state.open_menu == OpenMenu::CanvasPicker && (id.starts_with("Chk_Light2dLayer_") || id.starts_with("Chk_Shadow2dLayer_"))
}

pub(crate) fn after_command(state: &mut EditorState, app: &App, id: &str, x: f32) {
    if id == "Create_ShadowCaster2D" { state.close_menus(); }
    if id == "SortingGroupOrderScrub" { sorting_group::start(state, app, x); }
    if let Some(field) = actions::input_id(id) { state.lighting_number = actions::begin_number_drag(state, app, field, x); }
}

pub(crate) fn exit_polygon(state: &mut EditorState) -> bool {
    if state.focus_panel != FocusPanel::Scene || state.lighting_gizmo.polygon.take().is_none() { return false; }
    state.lighting_gizmo.vertex = None;
    true
}

pub(crate) fn clear_selection(state: &mut EditorState) {
    state.lighting_gizmo.polygon = None;
    state.lighting_gizmo.vertex = None;
    state.lighting_poly_scroll = 0.0;
}

pub(crate) fn reset_document(state: &mut EditorState) {
    state.lighting_gizmo = Default::default();
    state.lighting_poly_scroll = 0.0;
    state.lighting_number = None;
    state.lighting_slider = None;
    state.lighting_stats = Default::default();
    state.lighting_sprite_textures.clear();
}
