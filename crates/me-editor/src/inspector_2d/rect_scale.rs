//! Rect Transform authors the planar axes of the entity's existing local scale.
use crate::{
    controls_ctx::edit_scale_axis,
    insp_widgets::{inspector_available_width, prop_row, property_message},
    inspector_2d::field_in_row_with_prefix,
    inspector_2d_actions::object_locked,
    inspector_actions::finite_number,
    kit,
    state::{EditorState, FocusPanel, FocusedInput},
    theme_ext::pk,
};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_scene::{RectTransform, UiCanvas};
use me_ui::{icons::lucide as ic, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const LINK: &str = "RectLinkScaleBtn";
const FIELDS: [&str; 2] = ["RectScaleX", "RectScaleY"];
const INVALID: &str = "Enter a finite scale.";
const RATIO_ERROR: &str = "Linked scale needs a nonzero axis and a finite, nonzero multiplier. Unlink to edit each axis.";
const ZERO: &str = "Zero scale collapses this rect. Its transform cannot be inverted.";

pub(crate) fn axis(field: &str) -> Option<usize> {
    FIELDS.iter().position(|&name| name == field)
}

fn local_xy(world: &World, entity: Entity) -> Option<[f32; 2]> {
    world.get::<RectTransform>(entity)?;
    if world.get::<UiCanvas>(entity).is_some() { return None; }
    let [x, y, _] = world.get::<LocalTransform>(entity)?.scale;
    Some([x, y])
}

fn editable(state: &EditorState, world: &World, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !object_locked(state, world, entity)
}

fn proposed(xy: [f32; 2], axis: usize, draft: &str, linked: bool) -> Result<[f32; 2], &'static str> {
    let value = finite_number(draft).ok_or(INVALID)?;
    if value == xy[axis] { return Ok(xy); }
    edit_scale_axis(xy, axis, value, linked)
        .filter(|result| result.iter().all(|v| v.is_finite()))
        .ok_or(if linked { RATIO_ERROR } else { INVALID })
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity) {
    let Some(xy) = local_xy(&app.world, entity) else { return; };
    let enabled = editable(state, &app.world, entity);
    let narrow = inspector_available_width(tree, body) < 260.0;
    let row = prop_row(tree, body, "RectScaleRow", "Scale");
    if narrow {
        let caption = tree.get(row).unwrap().children[0];
        tree.get_mut(caption).unwrap().style.width = Some(32.0);
    }
    let mut error = None;
    for (i, field) in FIELDS.into_iter().enumerate() {
        let button = field_in_row_with_prefix(tree, state, row, field, &xy[i].to_string(), 24.0, Some(["X", "Y"][i]));
        let node = tree.get_mut(button).unwrap();
        node.style = UiStyle { width: Some(0.0), flex_grow: 1.0, flex_shrink: 1.0,
            pad: Some([4.0, 0.0, 4.0, 0.0]), clip_children: true, ..node.style };
        if !enabled { node.kind = WidgetKind::Panel; }
        if enabled && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) {
            error = proposed(xy, i, &state.numeric_draft, state.uniform_scale_lock).err();
            if error.is_some() { node.style.border_color = pk::ERR; }
        }
    }
    let linked = state.uniform_scale_lock;
    let button = kit::icon_btn(tree, state, LINK, if linked { ic::LOCK } else { ic::LOCK_OPEN },
        22.0, 13.0, linked, if linked { pk::PINK } else { pk::MUTED });
    if !enabled { tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(row, button);
    if let Some(message) = error {
        property_message(tree, body, "RectScaleError", message, pk::ERR);
    } else if xy.contains(&0.0) {
        property_message(tree, body, "RectScaleZero", ZERO, pk::WARN);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &App, entity: Entity) -> bool {
    let field = name.strip_prefix("CanvasEdit_");
    let index = field.and_then(axis);
    if name != LINK && index.is_none() { return false; }
    let Some(xy) = local_xy(&app.world, entity) else { return true; };
    if !editable(state, &app.world, entity) { return true; }
    state.focus_panel = FocusPanel::Inspector;
    if let Some(i) = index {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == field
            && state.rect_scale_draft.is_some_and(|(owner, _)| owner == entity) { return true; }
        state.canvas_controls.focus = None;
        state.rect_scale_draft = Some((entity, xy.map(f32::to_bits)));
        state.numeric_field = Some(FIELDS[i].into());
        state.numeric_draft = xy[i].to_string();
        state.canvas_replace_draft = true;
        state.focused_input = FocusedInput::InspectorCanvas;
    } else {
        state.uniform_scale_lock = !state.uniform_scale_lock;
        state.canvas_controls.focus = Some(LINK.into());
    }
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas { return false; }
    let Some(i) = state.numeric_field.as_deref().and_then(axis) else { return false; };
    let current = state.rect_scale_draft.and_then(|(entity, original)| {
        let xy = local_xy(&app.world, entity)?;
        (state.inspected_entity() == Some(entity) && editable(state, &app.world, entity)
            && xy.map(f32::to_bits) == original).then_some((entity, xy))
    });
    if let Some((entity, xy)) = current {
        let Ok(next) = proposed(xy, i, &state.numeric_draft, state.uniform_scale_lock) else { return true; };
        if xy != next {
            state.edit_transform(app, entity, |tr| tr.scale[..2].copy_from_slice(&next), "Edit Rect Transform Scale");
        }
    }
    state.rect_scale_draft = None;
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}
