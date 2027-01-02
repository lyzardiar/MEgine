//! Interactive Unity-style Color Picker popover (popup layer):
//! - Live dual preview swatch + Hex readout
//! - Draggable R / G / B / A sliders updating the 3D scene & Material Preview sphere in real time
//! - 12 curated studio quick-pick swatches.

use crate::canvas_color::CanvasColor;
use crate::kit;
use crate::lighting_panel::{find_main_camera, find_sun_entity};
use crate::state::{ColorTarget, EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) mod gpu;
pub(crate) mod hdr;
pub(crate) mod wheel;

const RGB: [bool; 4] = [true, true, true, false];
const RGBA: [bool; 4] = [true; 4];

pub(super) fn supports_alpha(target: Option<&ColorTarget>) -> bool {
    !matches!(
        target,
        Some(
            ColorTarget::Emissive
                | ColorTarget::DirectionalColor
                | ColorTarget::LightColor(..)
                | ColorTarget::SpotColor
                | ColorTarget::SunColor(_)
                | ColorTarget::Canvas(CanvasColor::Light2D)
                | ColorTarget::Timeline2dRgb
        )
    )
}

pub(crate) fn only_channel<const N: usize>(channel: usize) -> [bool; N] { std::array::from_fn(|i| i == channel) }

pub(crate) fn material_selection_owner(app: &App, state: &EditorState) -> Option<Entity> {
    if state.inspected_entities().len() < 2 {
        return state.inspected_entity().filter(|&entity| crate::inspector_actions::material::editable(state, app, entity));
    }
    state.active_inspected_entity().filter(|_| state.inspected_entities().iter().all(|&entity|
        crate::inspector_actions::components::blocked(state, app, entity).is_empty() && app.world.get::<MeshRenderer>(entity).is_some()))
}

pub const SWATCHES: [[f32; 4]; 12] = [
    [0.95, 0.95, 0.96, 1.0],
    [0.55, 0.58, 0.64, 1.0],
    [0.14, 0.15, 0.18, 1.0],
    [0.92, 0.32, 0.42, 1.0],
    [0.96, 0.52, 0.22, 1.0],
    [0.96, 0.80, 0.24, 1.0],
    [0.24, 0.78, 0.48, 1.0],
    [0.20, 0.76, 0.82, 1.0],
    [0.24, 0.58, 0.94, 1.0],
    [0.58, 0.42, 0.94, 1.0],
    [0.86, 0.40, 0.78, 1.0],
    [0.82, 0.68, 0.46, 1.0],
];

fn canvas_entity(app: &App, state: &EditorState, target: CanvasColor) -> Option<Entity> {
    if !target.inspector_owned() {
        return state.inspected_entity();
    }
    let entity = canvas_selection_owner(app, state, target)?;
    (state.open_menu == OpenMenu::ColorPicker && state.canvas_color_owner == Some((target, entity))).then_some(entity)
}

fn canvas_selection_owner(app: &App, state: &EditorState, target: CanvasColor) -> Option<Entity> {
    if target == CanvasColor::Tilemap && state.inspected_entity().is_none() { return None; }
    state.active_inspected_entity().filter(|_| state.inspected_entities().iter().all(|&entity|
        target.has_inspector_host(&app.world, entity) && !crate::inspector_2d_actions::object_locked(state, &app.world, entity)))
}

pub(crate) fn cancel_stale_canvas_picker(app: &mut App, state: &mut EditorState) -> bool {
    if let Some((target, entity)) = state.canvas_color_owner
        && (state.color_target != Some(ColorTarget::Canvas(target))
            || canvas_entity(app, state, target) != Some(entity))
    {
        cancel_canvas_picker(app, state);
        return true;
    }
    if let Some((target, ref entries)) = state.canvas_controls.multi_color_drag {
        let same_selection = entries.len() == state.inspected_entities().len()
            && entries.iter().zip(state.inspected_entities()).all(|((e, _), sel)| e == sel);
        if !same_selection || state.color_target != Some(ColorTarget::Canvas(target)) {
            rollback_multi_color_preview(app, state);
            return true;
        }
    }
    false
}

pub(crate) fn cancel_canvas_picker(app: &mut App, state: &mut EditorState) {
    let Some((target, owner)) = state.canvas_color_owner.take() else { return; };
    if state.color_target == Some(ColorTarget::Canvas(target)) {
        state.anim2d.finish_key_edit_drag(false);
        crate::prefab_input::finish(app, state, false);
        state.color_target = None;
        if state.open_menu == OpenMenu::ColorPicker {
            state.open_menu = OpenMenu::None;
        }
        state.color_wheel.reset_interaction();
    }
    if target == CanvasColor::Focus && state.canvas_nav.focus_color.is_some_and(|(entity, _)| entity == owner) {
        state.canvas_nav.focus_color = None;
    }
    if state.canvas_controls.color_drag.is_some_and(|(entity, field, _)| (entity, field) == (owner, target)) {
        rollback_color_preview(app, state);
    }
    if state.canvas_controls.multi_color_drag.as_ref().is_some_and(|(field, _)| *field == target) {
        rollback_multi_color_preview(app, state);
    }
}

pub(crate) fn open_canvas_picker(app: &mut App, state: &mut EditorState, target: CanvasColor) {
    let owner = canvas_selection_owner(app, state, target);
    let toggle_off = owner.is_some_and(|entity| canvas_entity(app, state, target) == Some(entity))
        && state.color_target == Some(ColorTarget::Canvas(target));
    cancel_canvas_picker(app, state);
    if let Some(owner) = owner && !toggle_off {
        state.close_menus();
        state.color_wheel.generation = state.color_wheel.generation.wrapping_add(1);
        state.canvas_color_owner = Some((target, owner));
        state.color_target = Some(ColorTarget::Canvas(target));
        state.open_menu = OpenMenu::ColorPicker;
    }
}

pub(crate) fn canvas_color_editable(state: &EditorState, app: &App, target: crate::canvas_color::CanvasColor) -> bool {
    use crate::canvas_color::CanvasColor as C;
    use me_anim::anim2d::TrackProperty2D::*;
    let properties: &[_] = match target {
        C::Sprite => &[SpriteRgb, SpriteOpacity],
        C::Image => &[ImageRgb, ImageOpacity],
        C::Text => &[TextRgb, TextOpacity],
        C::Standard(color) => return color.editable(state, app),
        target if target.is_input() => {
            use crate::inspector_canvas_control_actions::{Control, selection};
            return selection::editable(state, &app.world, Control::Input) && !state.canvas_fields_folded.contains(Control::Input.fold_id());
        }
        _ => return true,
    };
    !crate::inspector_2d::selection::animated(state, app, properties)
}

pub(crate) fn component_color(app: &App, e: me_ecs::Entity, target: &ColorTarget) -> Option<[f32; 4]> {
    let opaque = |[r, g, b]: [f32; 3]| [r, g, b, 1.0];
    Some(match target {
        ColorTarget::BaseColor => app.world.get::<MeshRenderer>(e)?.base_color,
        ColorTarget::Emissive => opaque(app.world.get::<MeshRenderer>(e)?.emissive),
        ColorTarget::DirectionalColor => opaque(app.world.get::<DirectionalLight>(e)?.color),
        ColorTarget::SpotColor => opaque(app.world.get::<me_render::SpotLight>(e)?.color),
        ColorTarget::LightColor(_, kind) => crate::inspector_actions::light3d::color(app, e, *kind)?,
        ColorTarget::CameraClear(_) => app.world.get::<Camera3D>(e)?.clear_color,
        ColorTarget::Canvas(CanvasColor::RawImage) => app.world.get::<me_scene::UiRawImage>(e)?.preview_tint(),
        ColorTarget::Canvas(target) => target.get(&app.world, e),
        _ => return None,
    })
}

fn mixed_channels(app: &App, state: &EditorState, rgba: [f32; 4]) -> [bool; 4] {
    if matches!(state.color_target, Some(ColorTarget::GraphicEffect(_))) { return crate::inspector_graphic_effects::mixed_channels(state); }
    let mut mixed = [false; 4];
    if state.inspected_entities().len() < 2 || crate::asset_db::material_inspector::active(state) { return mixed; }
    if let Some(target) = &state.color_target {
        for &e in state.inspected_entities() {
            let Some(color) = component_color(app, e, target) else { break; };
            for i in 0..4 { mixed[i] |= color[i] != rgba[i]; }
        }
    }
    if let Some(draft) = &state.raw_image.tint_draft {
        for (value, changed) in mixed.iter_mut().zip(draft.changed) { *value &= !changed; }
    }
    mixed
}

pub(crate) fn apply_selection(app: &mut App, state: &mut EditorState, rgba: [f32; 4], channels: [bool; 4]) -> bool {
    if matches!(state.color_target, Some(ColorTarget::GraphicEffect(_))) { crate::inspector_graphic_effects::stage_color(state, app, rgba, channels); return true; }
    if crate::inspector_raw_image::stage_tint(state, rgba, channels) { return true; }
    if state.inspected_entities().len() > 1
        && let Some(ColorTarget::Canvas(target)) = state.color_target
        && state.canvas_controls.multi_color_drag.as_ref().is_some_and(|(field, entries)| {
            *field == target && entries.len() == state.inspected_entities().len()
                && entries.iter().zip(state.inspected_entities()).all(|((e, _), sel)| e == sel)
        })
    {
        let owner_ok = if target.inspector_owned() { canvas_entity(app, state, target).is_some() } else { canvas_selection_owner(app, state, target).is_some() };
        if !valid_canvas_drag(state) || !canvas_color_editable(state, app, target) || !owner_ok {
            return true;
        }
        let owners = state.inspected_entities().to_vec();
        for e in owners {
            if !color_editable(state, target, e) { continue; }
            let mut next = target.get(&app.world, e);
            for (i, slot) in next.iter_mut().enumerate() { if channels[i] { *slot = rgba[i]; } }
            target.set(&mut app.world, e, next);
        }
        app.tick_edit_only();
        return true;
    }
    apply_component_selection(app, state, |color| {
        for (i, slot) in color.iter_mut().enumerate() { if channels[i] { *slot = rgba[i]; } }
    })
}

fn apply_component_selection(app: &mut App, state: &mut EditorState, edit: impl Fn(&mut [f32])) -> bool {
    if state.inspected_entities().len() < 2 || crate::asset_db::material_inspector::active(state) { return false; }
    if !valid_canvas_drag(state) || matches!(state.color_target, Some(ColorTarget::Canvas(target)) if target.inspector_owned() && canvas_entity(app, state, target).is_none()) { return true; }
    if matches!(state.color_target, Some(ColorTarget::BaseColor | ColorTarget::Emissive))
        && (state.open_menu != OpenMenu::ColorPicker || state.skin_ui.mesh_menu_owner != material_selection_owner(app, state).map(|owner| (OpenMenu::ColorPicker, owner))
            || state.skin_ui.mesh_menu_owner.is_none()) { return true; }
    edit_component_color(app, state, edit)
}

fn edit_component_color(app: &mut App, state: &mut EditorState, edit: impl Fn(&mut [f32])) -> bool {
    use crate::{inspector_actions::{fields, multi_components::Value}, state::CompKind as Kind};
    use crate::canvas_color::CanvasColor as C;
    use crate::inspector_actions::light3d::LightKind;
    let canvas = if let Some(ColorTarget::Canvas(target)) = state.color_target { Some(target) } else { None };
    if canvas.is_some_and(|target| !canvas_color_editable(state, app, target)) { return true; }
    let kind = match state.color_target {
        Some(ColorTarget::Canvas(C::Image)) => Kind::UiImage,
        Some(ColorTarget::Canvas(C::Sprite)) => Kind::Sprite,
        Some(ColorTarget::Canvas(C::Text)) => Kind::UiText,
        Some(ColorTarget::Canvas(C::Standard(color))) => Kind::Standard(color.kind()),
        Some(ColorTarget::Canvas(target)) if target.is_input() => Kind::CanvasControl(crate::inspector_canvas_control_actions::Control::Input),
        Some(ColorTarget::Canvas(C::Normal | C::Hover | C::Focus | C::Press | C::Disabled)) => Kind::UiButton,
        Some(ColorTarget::BaseColor | ColorTarget::Emissive) => Kind::Material,
        Some(ColorTarget::DirectionalColor | ColorTarget::LightColor(_, LightKind::Directional)) => Kind::DirectionalLight,
        Some(ColorTarget::LightColor(_, LightKind::Point)) => Kind::PointLight,
        Some(ColorTarget::SpotColor) => Kind::SpotLight,
        Some(ColorTarget::CameraClear(_)) => Kind::Camera,
        _ => return false,
    };
    let emissive = state.color_target == Some(ColorTarget::Emissive);
    fields::edit_selection(state, app, kind, |v| {
        let color: &mut [f32] = match v {
            Value::Mesh(m, _) if emissive => &mut m.emissive,
            Value::Mesh(m, _) => &mut m.base_color,
            Value::Directional(l) => &mut l.color,
            Value::Point(l) => &mut l.color,
            Value::Spot(l) => &mut l.color,
            Value::Camera(c) => &mut c.clear_color,
            Value::Image(i) => &mut i.color,
            Value::Sprite(s) => &mut s.color,
            Value::Text(t, _) => &mut t.color,
            Value::Input(input) => match canvas {
                Some(C::InputNormal) => &mut input.normal_color,
                Some(C::InputFocused) => &mut input.focused_color,
                Some(C::InputDisabled) => &mut input.disabled_color,
                Some(target @ (C::InputCaret | C::InputSelection)) => {
                    let style = input.effective_edit_style();
                    let before = if target == C::InputCaret { style.caret_color } else { style.selection_color };
                    let mut color = before;
                    edit(&mut color);
                    if color != before { target.write_input(input, color); }
                    return;
                }
                _ => return,
            },
            Value::Slider(_) | Value::Toggle(_) | Value::Dropdown(_) => {
                let Some(C::Standard(target)) = canvas else { return; };
                let Some(color) = target.component(v) else { return; };
                color
            }
            Value::Button(b) => match canvas {
                Some(C::Normal) => &mut b.normal_color,
                Some(C::Hover) => &mut b.hovered_color,
                Some(C::Focus) => &mut b.focused_color,
                Some(C::Press) => &mut b.pressed_color,
                Some(C::Disabled) => &mut b.disabled_color,
                _ => return,
            },
            _ => return,
        };
        edit(color);
    });
    true
}

pub fn current_color(app: &App, state: &EditorState) -> [f32; 4] {
    if let Some(mesh) = crate::asset_db::material_inspector::preview(state) {
        match state.color_target {
            Some(ColorTarget::BaseColor) => return mesh.base_color,
            Some(ColorTarget::Emissive) => return [mesh.emissive[0], mesh.emissive[1], mesh.emissive[2], 1.0],
            _ => {}
        }
    }
    if let Some((_, color)) = state.canvas_nav.focus_color { return color; }
    if let Some(draft) = &state.raw_image.tint_draft { return draft.color; }
    if crate::inspector_particle_2d::color_target(state) { return crate::inspector_particle_2d::picker_color(state); }
    match &state.color_target {
        Some(ColorTarget::ImageGradient(endpoint)) => crate::inspector_image_fill::gradient::picker_color(state, *endpoint),
        Some(ColorTarget::GraphicEffect(kind)) => crate::inspector_graphic_effects::color(state, app, *kind),
        Some(ColorTarget::Trail(field)) => crate::inspector_panel::trail::color(state, app, *field),
        Some(ColorTarget::LineRenderer2D) => crate::inspector_panel::line_renderer_2d::color(state),
        Some(ColorTarget::RuleTileTint) => crate::rule_tile_actions::draft(state).map_or([1.0; 4], |draft| draft.author.tint),
        Some(ColorTarget::TileTint) => crate::inspector_panel::tile_inspector_actions::draft(state).map_or([1.0; 4], |draft| draft.asset.tint),
        Some(ColorTarget::ScriptField { .. }) => crate::inspector_panel::script_actions::color(state, app),
        Some(ColorTarget::SunColor(entity)) => app.world.get::<DirectionalLight>(*entity)
            .map(|l| [l.color[0], l.color[1], l.color[2], 1.0])
            .unwrap_or([1.0; 4]),
        Some(ColorTarget::SkyColor(entity)) => app.world.get::<Camera3D>(*entity)
            .map(|c| c.clear_color)
            .unwrap_or([0.07, 0.08, 0.11, 1.0]),
        Some(ColorTarget::LightColor(entity, kind)) => crate::inspector_actions::light3d::color(app, *entity, *kind).unwrap_or([1.0; 4]),
        Some(ColorTarget::FogColor) => state.tools.fog_color,
        Some(ColorTarget::Timeline2dRgb) => crate::timeline_2d_actions::key_color(state).unwrap_or([1.0; 4]),
        _ => {
            let Some(e) = state.active_inspected_entity() else {
                return [1.0; 4];
            };
            if let Some(ColorTarget::Canvas(target)) = state.color_target && state.inspected_entities().len() == 1 {
                return crate::timeline_2d_actions::recorded_color(state, &app.world, e, target);
            }
            if let Some(color) = state.color_target.as_ref().and_then(|target| component_color(app, e, target)) { return color; }
            match &state.color_target {
                Some(ColorTarget::BaseColor) => app.world.get::<MeshRenderer>(e).map(|m| m.base_color).unwrap_or([1.0; 4]),
                Some(ColorTarget::Emissive) => app
                    .world
                    .get::<MeshRenderer>(e)
                    .map(|m| [m.emissive[0], m.emissive[1], m.emissive[2], 1.0])
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]),
                Some(ColorTarget::CameraClear(owner)) => app.world.get::<Camera3D>(*owner).map(|c| c.clear_color).unwrap_or([0.06, 0.08, 0.12, 1.0]),
                Some(ColorTarget::Canvas(target)) => canvas_entity(app, state, *target).map_or([1.0; 4], |owner| {
                    crate::timeline_2d_actions::recorded_color(state, &app.world, owner, *target)
                }),
                _ => [1.0; 4],
            }
        }
    }
}

pub fn apply_color(app: &mut App, state: &mut EditorState, rgba: [f32; 4]) {
    if cancel_stale_canvas_picker(app, state) { return; }
    if apply_selection(app, state, rgba, RGBA) { return; }
    if crate::asset_db::material_inspector::active(state) {
        match state.color_target {
            Some(ColorTarget::BaseColor) => return crate::asset_db::material_inspector::edit_mesh(state, |mesh| mesh.base_color = rgba),
            Some(ColorTarget::Emissive) => return crate::asset_db::material_inspector::edit_mesh(state, |mesh| mesh.emissive = [rgba[0], rgba[1], rgba[2]]),
            _ => {}
        }
    }
    if state.color_target == Some(ColorTarget::LineRenderer2D) { crate::inspector_panel::line_renderer_2d::stage_color(state, rgba); return; }
    if matches!(state.color_target, Some(ColorTarget::Trail(_))) { crate::inspector_panel::trail::stage_color(state, rgba); return; }
    if matches!(state.color_target, Some(ColorTarget::ImageGradient(_))) { crate::inspector_image_fill::gradient::stage(state, rgba); return; }
    if crate::inspector_particle_2d::color_target(state) { crate::inspector_particle_2d::stage_color(state, rgba); return; }
    if state.color_target == Some(ColorTarget::TileTint) { crate::inspector_panel::tile_inspector_actions::input::tint(state, rgba); return; }
    if state.color_target == Some(ColorTarget::RuleTileTint) { crate::rule_tile_actions::stage_tint(state, rgba); return; }
    if state.color_target == Some(ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D)) {
        crate::lighting_2d_actions::apply_color(app, state, rgba);
        return;
    }
    use crate::{inspector_actions::{fields, multi_components::Value}, state::CompKind as Kind};
    let rgb = [rgba[0], rgba[1], rgba[2]];
    match state.color_target.clone() {
        Some(ColorTarget::ScriptField { .. }) => { crate::inspector_panel::script_actions::apply_color(state, app, rgba); return; }
        Some(ColorTarget::Timeline2dRgb) => { crate::timeline_2d_actions::set_key_color(state, rgba); return; }
        Some(ColorTarget::SunColor(sun)) => {
            if find_sun_entity(app) == Some(sun) {
                crate::inspector_actions::light3d::set_color(state, app, sun, crate::inspector_actions::light3d::LightKind::Directional, rgba);
            }
            return;
        }
        Some(ColorTarget::LightColor(entity, kind)) => {
            if state.inspected_entity() == Some(entity) {
                crate::inspector_actions::light3d::set_color(state, app, entity, kind, rgba);
            }
            return;
        }
        Some(ColorTarget::DirectionalColor) => {
            if let Some(e) = state.inspected_entity() {
                fields::edit(state, app, e, Kind::DirectionalLight, |v| if let Value::Directional(l) = v { l.color = rgb; });
            }
            return;
        }
        Some(ColorTarget::SkyColor(camera)) => {
            if find_main_camera(app) != Some(camera) { return; }
            crate::inspector_actions::camera::clear_color(state, app, camera, rgba, true);
            return;
        }
        Some(ColorTarget::FogColor) => {
            crate::preview_lighting::change(state, app, |state, _| state.tools.fog_color = rgba);
            return;
        }
        other => {
            let Some(e) = state.inspected_entity() else { return };
            match other {
                Some(ColorTarget::BaseColor | ColorTarget::Emissive) => {
                    crate::inspector_actions::material::color(state, app, e, rgba);
                    return;
                }
                Some(ColorTarget::SpotColor) => {
                    fields::edit(state, app, e, Kind::SpotLight, |v| if let Value::Spot(l) = v { l.color = rgb; });
                    return;
                }
                Some(ColorTarget::CameraClear(owner)) => {
                    if owner == e { crate::inspector_actions::camera::clear_color(state, app, e, rgba, false); }
                    return;
                }
                Some(ColorTarget::Canvas(target)) => {
                    let Some(e) = canvas_entity(app, state, target) else { return; };
                    if !color_editable(state, target, e) || !valid_canvas_drag(state) { return; }
                    if target == crate::canvas_color::CanvasColor::Focus {
                        if let Some((_, draft)) = &mut state.canvas_nav.focus_color { *draft = rgba; }
                        else { set_button_focus_color(app, state, e, rgba); }
                        return;
                    }
                    if target.transactional() {
                        set_input_color(app, state, e, target, rgba);
                        return;
                    }
                    if crate::timeline_2d_actions::record_color(state, &app.world, e, target, rgba) || !canvas_color_editable(state, app, target) { return; }
                    use crate::canvas_color::CanvasColor;
                    let key = match target {
                        CanvasColor::Sprite => "sprite.color", CanvasColor::Image => "ui_image.color", CanvasColor::Text => "ui_text.color",
                        CanvasColor::Normal => "ui_button.normal_color", CanvasColor::Hover => "ui_button.hovered_color",
                        CanvasColor::Press => "ui_button.pressed_color", CanvasColor::Disabled => "ui_button.disabled_color",
                        CanvasColor::Tilemap => "tilemap.color", _ => unreachable!("handled Canvas color target"),
                    };
                    if crate::prefab_input::edit(state, app, e, key, &rgba) { return; }
                    if wheel::active(state) && !state.is_playing && target != CanvasColor::Tilemap {
                        if state.canvas_controls.color_drag.is_some() {
                            target.set(&mut app.world, e, rgba);
                            app.tick_edit_only();
                        } else { commit_graphic(app, state, e, target, rgba); }
                        return;
                    }
                    if target == CanvasColor::Tilemap { set_input_color(app, state, e, target, rgba); }
                    else { edit_component_color(app, state, |color| color.copy_from_slice(&rgba[..color.len()])); }
                    return;
                }
                _ => return,
            }
        }
    }
}

pub(crate) fn valid_canvas_drag(state: &EditorState) -> bool {
    let Some((color, owners)) = state.prefab_drag.as_ref().and_then(|d| d.canvas_color.as_ref()) else { return true; };
    state.color_target == Some(ColorTarget::Canvas(*color)) && owners.as_slice() == state.inspected_entities()
        && !state.is_playing && !state.is_paused && owners.iter().all(|e| !state.locked_entities.contains(&e.to_bits()))
}

pub(crate) fn begin_input_color_drag(app: &App, state: &mut EditorState) {
    use crate::canvas_color::CanvasColor as C;
    if matches!(state.color_target, Some(ColorTarget::FogColor)) {
        crate::preview_lighting::begin(state, app, crate::preview_lighting::Gesture::FogColor);
        return;
    }
    if let Some(ColorTarget::Canvas(target)) = state.color_target && !matches!(target, C::Light2D | C::RawImage | C::ShapeEdge | C::ShapeFill) {
        let owners = state.inspected_entities().to_vec();
        if let Some(drag) = &mut state.prefab_drag { drag.canvas_color = Some((target, owners)); }
    }
    if state.inspected_entities().len() > 1 {
        if let Some(ColorTarget::Canvas(target)) = state.color_target
            && !matches!(target, C::Light2D | C::RawImage | C::ShapeEdge | C::ShapeFill)
            && (if target.inspector_owned() { canvas_entity(app, state, target).is_some() } else { canvas_selection_owner(app, state, target).is_some() })
            && canvas_color_editable(state, app, target)
            && state.inspected_entities().iter().all(|&e| color_editable(state, target, e))
        {
            let before = state.inspected_entities().iter().map(|&e| (e, target.get(&app.world, e))).collect();
            state.canvas_controls.multi_color_drag = Some((target, before));
        }
        return;
    }
    if let Some(ColorTarget::Canvas(target)) = state.color_target && let Some(e) = canvas_entity(app, state, target) {
        if !color_editable(state, target, e) { return; }
        if target.is_shape() { crate::inspector_2d::inspector_sprite_shape_2d::actions::begin(state, app, e); }
        else if target == crate::canvas_color::CanvasColor::Focus { state.canvas_nav.focus_color = Some((e, target.get(&app.world, e))); }
        else if target != C::RawImage && (target.transactional() || wheel::active(state) && !state.is_playing || target == C::Tilemap && app.world.get::<me_scene::PrefabInstanceNode>(e).is_none()) {
            state.canvas_controls.color_drag = Some((e, target, target.get(&app.world, e)));
        }
    }
}

pub(crate) fn cancel_linked_color_drag(app: &mut App, state: &mut EditorState) -> bool {
    if matches!(state.color_target, Some(ColorTarget::Canvas(target)) if target.is_shape()) && crate::inspector_2d::inspector_sprite_shape_2d::actions::finish(state, app, false) { return true; }
    if state.canvas_controls.multi_color_drag.is_some() {
        rollback_multi_color_preview(app, state);
        return true;
    }
    let owner = state.canvas_nav.focus_color.as_ref().map(|(entity, _)| *entity)
        .or_else(|| state.canvas_controls.color_drag.as_ref().map(|(entity, _, _)| *entity));
    if owner.is_some_and(|entity| app.world.get::<me_scene::PrefabInstanceNode>(entity).is_some())
        || state.canvas_controls.color_drag.is_some_and(|(_, target, _)| matches!(target, CanvasColor::DropZone(_) | CanvasColor::RawImage | CanvasColor::Tilemap)) {
        return finish_input_color_drag(app, state, false);
    }
    false
}

pub(crate) fn finish_input_color_drag(app: &mut App, state: &mut EditorState, commit: bool) -> bool {
    if cancel_stale_canvas_picker(app, state) { return true; }
    if crate::preview_lighting::finish(state, app, crate::preview_lighting::Gesture::FogColor, commit) {
        crate::prefab_input::finish(app, state, false);
        return true;
    }
    let tracked = state.prefab_drag.as_ref().is_some_and(|d| d.canvas_color.is_some());
    let commit = commit && valid_canvas_drag(state);
    let shape = matches!(state.color_target, Some(ColorTarget::Canvas(target)) if target.is_shape()) && crate::inspector_2d::inspector_sprite_shape_2d::actions::finish(state, app, commit);
    if crate::prefab_input::finish(app, state, commit) { state.canvas_controls.color_drag = None; state.canvas_controls.multi_color_drag = None; return true; }
    if shape { return true; }
    if let Some((e, color)) = state.canvas_nav.focus_color.take() {
        if commit && state.inspected_entities() == [e] { set_button_focus_color(app, state, e, color); }
        return true;
    }
    if let Some((target, entries)) = state.canvas_controls.multi_color_drag.take() {
        let mut changed = Vec::new();
        let mut any_preview = false;
        for (e, before) in &entries {
            if !target.has_inspector_host(&app.world, *e) { continue; }
            let after = target.get(&app.world, *e);
            if after != *before {
                any_preview = true;
                target.set(&mut app.world, *e, *before);
                changed.push((*e, after));
            }
        }
        let valid_selection = entries.len() == state.inspected_entities().len()
            && entries.iter().zip(state.inspected_entities()).all(|((e, _), sel)| e == sel);
        if commit && valid_selection && canvas_color_editable(state, app, target)
            && entries.iter().all(|(e, _)| color_editable(state, target, *e))
            && !changed.is_empty()
        {
            commit_multi_canvas_color(app, state, target, &changed);
        } else if any_preview {
            app.tick_edit_only();
        }
        return true;
    }
    let Some((e, target, before)) = state.canvas_controls.color_drag.take() else { return tracked; };
    let color = target.get(&app.world, e);
    if color != before {
        target.set(&mut app.world, e, before);
        if !commit || state.inspected_entities() != [e] || !color_editable(state, target, e) { app.tick_edit_only(); }
        else if target.transactional() || target == CanvasColor::Tilemap { set_input_color(app, state, e, target, color); }
        else { commit_graphic(app, state, e, target, color); }
    }
    true
}

fn rollback_color_preview(app: &mut App, state: &mut EditorState) {
    let Some((owner, target, before)) = state.canvas_controls.color_drag.take() else { return; };
    if target.has_inspector_host(&app.world, owner) && target.get(&app.world, owner) != before {
        target.set(&mut app.world, owner, before);
        app.tick_edit_only();
    }
}

fn rollback_multi_color_preview(app: &mut App, state: &mut EditorState) {
    let Some((target, entries)) = state.canvas_controls.multi_color_drag.take() else { return; };
    let mut restored = false;
    for (owner, before) in entries {
        if target.has_inspector_host(&app.world, owner) && target.get(&app.world, owner) != before {
            target.set(&mut app.world, owner, before);
            restored = true;
        }
    }
    if restored { app.tick_edit_only(); }
}

fn commit_multi_canvas_color(app: &mut App, state: &mut EditorState, target: CanvasColor, changed: &[(Entity, [f32; 4])]) {
    use crate::canvas_color::CanvasColor as C;
    use me_scene::transaction::{CanvasComponentEdit as Edit, TilemapStyle};
    let mut ops = Vec::with_capacity(changed.len());
    for &(e, color) in changed {
        let op = match target {
            C::Image => app.world.get::<me_scene::UiImage>(e).cloned().map(|mut v| { v.color = color; crate::canvas_ops::edit_op(e, Edit::Image(Some(v))) }),
            C::Text => app.world.get::<me_scene::UiText>(e).cloned().map(|mut v| { v.color = color; crate::canvas_ops::edit_op(e, Edit::Text(Some(v))) }),
            C::Sprite => app.world.get::<me_render::SpriteRenderer>(e).cloned().map(|mut v| { v.color = color; crate::canvas_ops::edit_op(e, Edit::Sprite(Some(v))) }),
            C::Normal | C::Hover | C::Focus | C::Press | C::Disabled => app.world.get::<me_scene::UiButton>(e).cloned().map(|mut b| {
                match target {
                    C::Normal => b.normal_color = color,
                    C::Hover => b.hovered_color = color,
                    C::Focus => b.focused_color = color,
                    C::Press => b.pressed_color = color,
                    _ => b.disabled_color = color,
                }
                crate::canvas_ops::edit_op(e, Edit::Button(Some(b)))
            }),
            C::InputNormal | C::InputFocused | C::InputDisabled | C::InputCaret | C::InputSelection => {
                app.world.get::<me_scene::UiInputField>(e).cloned().map(|mut f| { target.write_input(&mut f, color); crate::canvas_ops::edit_op(e, Edit::InputField(Some(f))) })
            }
            C::Tilemap => app.world.get::<me_ecs::tilemap::Tilemap>(e).map(|layer| {
                let style = TilemapStyle { color, ..TilemapStyle::from(layer) };
                me_scene::SceneOp::SetTilemapStyle { entity_bits: e.to_bits(), style }
            }),
            C::Standard(sc) => sc.edit_op(&app.world, e, color),
            C::DropZone(dz) => app.world.get::<me_scene::UiDropZone>(e).cloned().and_then(|mut zone| {
                let old = zone.clone();
                dz.set(&mut zone, color);
                zone.normalize_values();
                (zone != old).then(|| crate::canvas_ops::edit_op(e, Edit::DropZone(Some(zone))))
            }),
            _ => None,
        };
        if let Some(op) = op { ops.push(op); }
    }
    if !ops.is_empty() {
        let label = match target {
            C::Standard(_) => "Change Control State Color",
            C::DropZone(_) => "Edit Drop Zone",
            C::Tilemap => "Edit Tilemap Color",
            _ => "Edit Graphic Color",
        };
        state.commit_tx(app, me_scene::TransactionBatch { label: label.into(), ops });
        if matches!(target, C::Tilemap) { crate::tile_palette::sync(state, app); }
    }
}

fn commit_graphic(app: &mut App, state: &mut EditorState, e: me_ecs::Entity, target: crate::canvas_color::CanvasColor, color: [f32; 4]) {
    use crate::canvas_color::CanvasColor::*;
    use me_scene::transaction::CanvasComponentEdit as Edit;
    if target.get(&app.world, e) == color { return; }
    let edit = match target {
        Image => {
            let Some(mut image) = app.world.get::<me_scene::UiImage>(e).cloned() else { return };
            image.color = color;
            Edit::Image(Some(image))
        }
        Text => {
            let Some(mut text) = app.world.get::<me_scene::UiText>(e).cloned() else { return };
            text.color = color;
            Edit::Text(Some(text))
        }
        Sprite => {
            let Some(mut sprite) = app.world.get::<me_render::SpriteRenderer>(e).cloned() else { return };
            sprite.color = color;
            Edit::Sprite(Some(sprite))
        }
        Normal | Hover | Press | Disabled => {
            let Some(mut button) = app.world.get::<me_scene::UiButton>(e).cloned() else { return };
            match target {
                Normal => button.normal_color = color,
                Hover => button.hovered_color = color,
                Press => button.pressed_color = color,
                _ => button.disabled_color = color,
            }
            Edit::Button(Some(button))
        }
        _ => return,
    };
    crate::canvas_ops::edit_components(state, app, e, "Edit Graphic Color", [edit]);
}

fn set_button_focus_color(app: &mut App, state: &mut EditorState, e: me_ecs::Entity, color: [f32; 4]) {
    if let Some(mut button) = app.world.get::<me_scene::UiButton>(e).cloned() && button.focused_color != color {
        button.focused_color = color;
        crate::canvas_ops::edit_components(state, app, e, "Edit Button Focused Color", [me_scene::transaction::CanvasComponentEdit::Button(Some(button))]);
    }
}

fn color_editable(state: &EditorState, target: crate::canvas_color::CanvasColor, e: me_ecs::Entity) -> bool {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&e.to_bits()) { return false; }
    match target {
        target if target.is_shape() => crate::inspector_2d::inspector_sprite_shape_2d::actions::editable(state, e),
        crate::canvas_color::CanvasColor::RawImage => crate::inspector_raw_image::editable(state, e),
        crate::canvas_color::CanvasColor::DropZone(_) => crate::inspector_drag_drop_actions::editable(state, e),
        _ => true,
    }
}

fn set_input_color(app: &mut App, state: &mut EditorState, e: me_ecs::Entity, target: crate::canvas_color::CanvasColor, color: [f32; 4]) {
    use crate::canvas_color::CanvasColor;
    if !color_editable(state, target, e) { return; }
    if target.is_shape() {
        if !crate::inspector_2d::inspector_sprite_shape_2d::actions::preview(state, app, e, |shape| target.write_shape(shape, color)) {
            crate::inspector_2d::inspector_sprite_shape_2d::actions::edit(state, app, e, |shape| target.write_shape(shape, color));
        }
    } else if let Some((owner, original, _)) = state.canvas_controls.color_drag {
        if owner == e && original == target { target.set(&mut app.world, e, color); }
    } else if target == CanvasColor::Tilemap {
        crate::inspector_tilemap::set_color(state, app, e, color);
    } else if target == CanvasColor::RawImage {
        crate::inspector_raw_image::set_tint(state, app, color, [true; 4]);
    } else if let CanvasColor::Standard(target) = target {
        target.commit(state, app, e, color);
    } else if let CanvasColor::DropZone(target) = target {
        target.commit(state, app, e, color);
    } else if target.get(&app.world, e) != color && let Some(mut field) = app.world.get::<me_scene::UiInputField>(e).cloned() {
        target.write_input(&mut field, color);
        crate::canvas_ops::edit_components(state, app, e, "Change Input Field Color", [me_scene::transaction::CanvasComponentEdit::InputField(Some(field))]);
    }
}

pub(crate) fn active_inspector_rect(tree: &UiTree, state: &EditorState) -> Option<UiRect> {
    let tab = state.inspector_pro.active_tab.as_str();
    if !tab.is_empty() && tab != "inspector" {
        if let Some(rect) = crate::controls_ctx::find_named_rect(tree, &format!("InspectorBody_{tab}")) {
            return Some(rect);
        }
    }
    crate::controls_ctx::find_named_rect(tree, "InspectorBody")
}

pub(crate) fn place_popover_x(body: Option<UiRect>, anchor: UiRect, w: f32, win_w: f32) -> f32 {
    let gap = 8.0;
    let margin = 6.0;
    let max_x = (win_w - w - margin).max(margin);
    let left_edge = body.map_or(anchor.x, |r| r.x);
    let right_edge = body.map_or(anchor.x + anchor.width, |r| r.x + r.width);
    if left_edge - w - gap >= margin {
        (left_edge - w - gap).clamp(margin, max_x)
    } else if right_edge + gap + w <= win_w - margin {
        (right_edge + gap).clamp(margin, max_x)
    } else {
        (left_edge - w - gap).clamp(margin, max_x)
    }
}

pub fn attach_color_picker(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &App,
    state: &EditorState,
    anchor: UiRect,
    win: [f32; 2],
) {
    if wheel::active(state) { return wheel::attach(tree, root, app, state, anchor, win); }
    let rgba = current_color(app, state);
    let mixed = mixed_channels(app, state, rgba);
    let particle = crate::inspector_particle_2d::color_target(state);
    let raw_image = state.raw_image.tint_draft.is_some();
    let graphic_effect = matches!(state.color_target, Some(ColorTarget::GraphicEffect(_)));
    let trail = matches!(state.color_target, Some(ColorTarget::Trail(_)));
    let gradient = matches!(state.color_target, Some(ColorTarget::ImageGradient(_)));
    let numeric_channels = graphic_effect || trail || gradient;
    let w = if particle || trail { (win[0] - 16.0).clamp(176.0, 248.0) } else { 248.0 };
    let rgb_only = !supports_alpha(state.color_target.as_ref());
    let hdr_ev = hdr::is_hdr_target_in(state, app);
    let line = state.color_target == Some(ColorTarget::LineRenderer2D);
    let h = if gradient { 328.0 } else if numeric_channels { 296.0 } else if particle || line || raw_image { 264.0 } else if hdr_ev { 258.0 } else if rgb_only { 206.0 } else { 232.0 };
    let x = place_popover_x(active_inspector_rect(tree, state), anchor, w, win[0]);
    let y = anchor.y.clamp(44.0, (win[1] - h - 28.0).max(44.0));

    let pop = tree.spawn(
        "ColorPickerPopover",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 8.0,
            pad: Some([12.0, 10.0, 12.0, 10.0]),
            corner_radius: 7.0,
            border_width: 1.0,
            shadow_blur: 18.0,
            fill_color: pk::POPOVER,
            border_color: pk::INPUT_BORDER,
            popup: true,
            absolute_pos: Some([x, y]),
            ..Default::default()
        },
    );

    let title = match &state.color_target {
        Some(ColorTarget::BaseColor) => "Color · Base Color",
        Some(ColorTarget::Emissive) => "Color · Emissive",
        Some(ColorTarget::LightColor(..) | ColorTarget::DirectionalColor | ColorTarget::SpotColor) => "Color · Light",
        Some(ColorTarget::CameraClear(_)) => "Color · Camera Clear",
        Some(ColorTarget::SunColor(_)) => "Color · Sun Light",
        Some(ColorTarget::SkyColor(_)) => "Color · Game Clear",
        Some(ColorTarget::FogColor) => "Color · Atmospheric Fog",
        Some(ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D)) => "Color · Light 2D (sRGB)",
        Some(ColorTarget::Timeline2dRgb) => "Color · Timeline RGB",
        Some(ColorTarget::GraphicEffect(kind)) => kind.title(),
        Some(ColorTarget::ImageGradient(endpoint)) => endpoint.title(),
        Some(ColorTarget::RuleTileTint) => "Rule Tile Tint · Linear RGBA",
        Some(ColorTarget::TileTint) => "Tile Tint · Linear RGBA",
        Some(ColorTarget::ScriptField { .. }) => "Color · Script Field",
        Some(ColorTarget::Trail(_) | ColorTarget::ParticleStart | ColorTarget::ParticleGradient) => "Linear RGBA",
        Some(ColorTarget::LineRenderer2D) => "Color · sRGB",
        Some(ColorTarget::Canvas(_)) | None => "Color",
    };
    let display_rgb = if hdr_ev { hdr::normalize_rgb([rgba[0], rgba[1], rgba[2]]) } else { [rgba[0], rgba[1], rgba[2]] };
    let hex_str = format!(
        "#{:02X}{:02X}{:02X}",
        (display_rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (display_rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (display_rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    );
    let hdr = kit::row(tree, "ColorPicker::hdr", 20.0, 6.0, [0.0, 0.0]);
    let tl = kit::text_grow(tree, "ColorPicker::title", title, 12.0, pk::HI, FontKind::SansSemibold);
    let hex_str = if mixed.contains(&true) { "Mixed".into() } else if numeric_channels { crate::inspector_graphic_effects::hex(rgba) } else { hex_str };
    let hx = kit::text(tree, "ColorPicker::hex", &hex_str, 11.5, pk::MUTED, FontKind::Mono, None);
    tree.add_child(hdr, tl);
    tree.add_child(hdr, hx);
    tree.add_child(pop, hdr);

    // Live preview bar
    let prev = tree.spawn(
        "ColorPicker::preview",
        WidgetKind::Panel,
        UiStyle {
            height: Some(24.0),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: pk::INPUT_BORDER,
            fill_color: [display_rgb[0], display_rgb[1], display_rgb[2], 1.0],
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(pop, prev);

    // R / G / B / A sliders
    for (channel, (id, ch_lbl, col, val)) in [
        ("Slider_ColorR", "R", pk::AXIS_X, if hdr_ev { display_rgb[0] } else { rgba[0] }),
        ("Slider_ColorG", "G", pk::AXIS_Y, if hdr_ev { display_rgb[1] } else { rgba[1] }),
        ("Slider_ColorB", "B", pk::AXIS_Z, if hdr_ev { display_rgb[2] } else { rgba[2] }),
        ("Slider_ColorA", "A", pk::MUTED, rgba[3]),
    ].into_iter().enumerate() {
        if rgb_only && id == "Slider_ColorA" { continue; }
        let row = kit::row(tree, format!("{id}_Row"), if numeric_channels { 24.0 } else { 20.0 }, 6.0, [0.0, 0.0]);
        let l = kit::text(tree, format!("{id}::l"), ch_lbl, 11.0, col, FontKind::SansSemibold, Some(14.0));
        tree.add_child(row, l);
        let track_w = if numeric_channels { w - 134.0 } else { 160.0_f32.min(w - 80.0) };
        let hit = tree.spawn(
            id,
            WidgetKind::Panel,
            UiStyle { width: Some(track_w), height: Some(if graphic_effect || gradient { 24.0 } else { 18.0 }), flex_shrink: 0.0, ..Default::default() },
        );
        let bg = tree.spawn(
            format!("{id}::bg"),
            WidgetKind::Panel,
            UiStyle { width: Some(track_w), height: Some(4.0), corner_radius: if graphic_effect { 0.0 } else { 2.0 }, fill_color: pk::INPUT_BORDER, absolute_pos: Some([0.0, 7.0]), ..Default::default() },
        );
        tree.add_child(hit, bg);
        if !mixed[channel] {
            let fill = tree.spawn(format!("{id}::fill"), WidgetKind::Panel, UiStyle {
                width: Some((track_w * val.clamp(0.0, 1.0)).max(2.0)), height: Some(4.0), corner_radius: if graphic_effect { 0.0 } else { 2.0 },
                fill_color: col, absolute_pos: Some([0.0, 7.0]), ..Default::default()
            });
            let thumb = tree.spawn(format!("{id}::th"), WidgetKind::Panel, UiStyle {
                width: Some(11.0), height: Some(11.0), corner_radius: 5.5, fill_color: pk::HI,
                absolute_pos: Some([(track_w * val.clamp(0.0, 1.0) - 5.5).clamp(0.0, track_w - 11.0), 3.5]), ..Default::default()
            });
            tree.add_child(hit, fill);
            tree.add_child(hit, thumb);
        }
        tree.add_child(row, hit);
        if trail {
            crate::inspector_panel::trail::color_channel(tree, row, state, channel, val);
            tree.add_child(pop, row);
            continue;
        }
        if graphic_effect {
            crate::inspector_graphic_effects::picker_channel(tree, row, state, channel, val, mixed[channel]);
            tree.add_child(pop, row);
            continue;
        }
        if gradient {
            crate::inspector_image_fill::gradient::picker_channel(tree, row, state, channel, val);
            tree.add_child(pop, row);
            continue;
        }
        let vtxt = if mixed[channel] { "—".into() } else { format!("{}", (val.clamp(0.0, 1.0) * 255.0).round() as u8) };
        let vn = tree.spawn(
            format!("{id}::v"),
            WidgetKind::Label { text: vtxt, font_size: 11.0 },
            UiStyle { width: Some(30.0), height: Some(18.0), text_color: pk::TEXT, text_align: TextAlign::Right, font: FontKind::Mono, flex_shrink: 0.0, ..Default::default() },
        );
        tree.add_child(row, vn);
        tree.add_child(pop, row);
    }

    if hdr_ev {
        hdr::attach_ev_bar(tree, state, pop, [rgba[0], rgba[1], rgba[2]], w - 24.0);
    }

    // Swatch palette (2 rows of 6)
    for row_i in 0..2 {
        let sr = kit::row(tree, format!("ColorSwRow_{row_i}"), 20.0, 6.0, [0.0, 0.0]);
        for col_i in 0..6 {
            let idx = row_i * 6 + col_i;
            let sw = SWATCHES[idx];
            let b = tree.spawn(
                format!("ColorSwatch_{idx}"),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    flex_grow: 1.0,
                    height: Some(if graphic_effect || gradient { 20.0 } else { 18.0 }),
                    corner_radius: 3.0,
                    border_width: 1.0,
                    border_color: if state.hovered == format!("ColorSwatch_{idx}") { pk::WHITE } else { pk::INPUT_BORDER },
                    fill_color: sw,
                    align_items: Some(Align::Center),
                    ..Default::default()
                },
            );
            tree.add_child(sr, b);
        }
        tree.add_child(pop, sr);
    }

    if gradient { crate::inspector_image_fill::gradient::picker_footer(tree, pop, state, w); }
    if graphic_effect { crate::inspector_graphic_effects::picker_footer(tree, pop, state, w); }
    if trail { crate::inspector_panel::trail::color_footer(tree, pop, state); }
    if line { crate::inspector_panel::line_renderer_2d::color_footer(tree, pop, state); }
    if particle { crate::inspector_particle_2d::color_actions(tree, state, pop); }
    if raw_image { crate::inspector_raw_image::tint_footer(tree, pop, state); }
    tree.add_child(root, pop);
}

#[cfg(test)]
mod multi_color_drag_tests {
    use super::*;
    use crate::selection::Selection;
    use me_ecs::LocalTransform;
    use me_scene::{TransactionLog, UiSlider};

    fn setup_two_sliders() -> (App, EditorState, [Entity; 2], CanvasColor, [[f32; 4]; 2]) {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let c0 = [0.2, 0.3, 0.4, 1.0];
        let c1 = [0.5, 0.6, 0.7, 1.0];
        let e0 = app.world.spawn((LocalTransform::IDENTITY, me_scene::RectTransform::default(), UiSlider { normal_color: c0, ..Default::default() })).id();
        let e1 = app.world.spawn((LocalTransform::IDENTITY, me_scene::RectTransform::default(), UiSlider { normal_color: c1, ..Default::default() })).id();
        let target = CanvasColor::from_trigger("Color_SliderNormal").unwrap();
        state.select_entities(Selection::group(vec![e0, e1]), &app);
        state.color_target = Some(ColorTarget::Canvas(target));
        state.open_menu = OpenMenu::ColorPicker;
        (app, state, [e0, e1], target, [c0, c1])
    }

    #[test]
    fn multi_slider_drag_commits_single_undo_entry() {
        let (mut app, mut state, [e0, e1], target, [c0, c1]) = setup_two_sliders();
        let tx0 = app.world.resource::<TransactionLog>().undo_len();
        begin_input_color_drag(&app, &mut state);
        assert!(state.canvas_controls.multi_color_drag.is_some());
        let next = [0.9, 0.1, 0.2, 1.0];
        apply_color(&mut app, &mut state, next);
        assert_eq!(target.get(&app.world, e0), next);
        assert_eq!(target.get(&app.world, e1), next);
        assert!(finish_input_color_drag(&mut app, &mut state, true));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), tx0 + 1);
        assert_eq!(target.get(&app.world, e0), next);
        assert_eq!(target.get(&app.world, e1), next);
        state.undo(&mut app).unwrap();
        assert_eq!(target.get(&app.world, e0), c0);
        assert_eq!(target.get(&app.world, e1), c1);
    }

    #[test]
    fn multi_slider_drag_rolls_back_on_selection_change_and_cancel() {
        let (mut app, mut state, [e0, e1], target, [c0, c1]) = setup_two_sliders();
        let tx0 = app.world.resource::<TransactionLog>().undo_len();
        begin_input_color_drag(&app, &mut state);
        apply_color(&mut app, &mut state, [0.8, 0.8, 0.8, 1.0]);
        assert!(cancel_linked_color_drag(&mut app, &mut state));
        assert!(state.canvas_controls.multi_color_drag.is_none());
        assert_eq!(target.get(&app.world, e0), c0);
        assert_eq!(target.get(&app.world, e1), c1);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), tx0);

        begin_input_color_drag(&app, &mut state);
        apply_color(&mut app, &mut state, [0.7, 0.2, 0.1, 1.0]);
        state.select_entity(Some(e0), &app);
        assert!(cancel_stale_canvas_picker(&mut app, &mut state));
        assert!(state.canvas_controls.multi_color_drag.is_none());
        assert_eq!(target.get(&app.world, e0), c0);
        assert_eq!(target.get(&app.world, e1), c1);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), tx0);
    }
}
