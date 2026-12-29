//! Edit one local edge without replacing the other graphic or the RectTransform.
use super::{canvas_form, pair};
use crate::canvas_ops::edit_components;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, UiImage, UiText};
use me_ui::{UiNodeId, UiTree};

#[derive(Clone, Copy)]
pub(crate) struct Graphic {
    fold: &'static str,
    fields: [&'static str; 4],
    image: bool,
}

pub(crate) const IMAGE: Graphic = Graphic {
    fold: "Fold_ImageRaycastPadding", image: true,
    fields: ["ImageRayLeft", "ImageRayBottom", "ImageRayRight", "ImageRayTop"],
};
pub(crate) const TEXT: Graphic = Graphic {
    fold: "Fold_TextRaycastPadding", image: false,
    fields: ["TextRayLeft", "TextRayBottom", "TextRayRight", "TextRayTop"],
};

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, graphic: Graphic, padding: [f32; 4]) {
    let open = !state.canvas_fields_folded.contains(graphic.fold);
    if !canvas_form::fold(tree, state, body, graphic.fold, "Raycast Padding", open) { return; }
    let [l, b, r, t] = graphic.fields;
    pair(tree, state, body, [l, r], "Left / Right", [padding[0], padding[2]]);
    pair(tree, state, body, [b, t], "Bottom / Top", [padding[1], padding[3]]);
    let width = crate::sprite_authoring_ui::inner_width(tree, body);
    crate::canvas_binding_ui::wrapped_label(tree, body, &format!("{}Hint", graphic.fold),
        "Positive values shrink the hit area. Negative values expand it.", crate::theme_ext::pk::MUTED, width);
}

fn identify(field: &str) -> Option<(Graphic, usize)> {
    [IMAGE, TEXT].into_iter().find_map(|g| g.fields.iter().position(|&id| id == field).map(|i| (g, i)))
}

fn editable(state: &EditorState, world: &me_ecs::World, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none() && !crate::inspector_2d_actions::object_locked(state, world, entity)
}

fn parse(draft: &str) -> Option<f32> { draft.trim().parse::<f32>().ok().filter(|value| value.is_finite()) }

pub(crate) fn invalid(field: &str, draft: &str) -> bool { identify(field).is_some() && parse(draft).is_none() }

pub(crate) fn command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if let Some(g) = [IMAGE, TEXT].into_iter().find(|graphic| graphic.fold == name) {
        if !state.canvas_fields_folded.remove(g.fold) { state.canvas_fields_folded.insert(g.fold); }
        return true;
    }
    let Some(field) = name.strip_prefix("CanvasEdit_") else { return false; };
    let Some((g, edge)) = identify(field) else { return false; };
    let Some(entity) = state.inspected_entity().filter(|&entity| editable(state, &app.world, entity)) else { return true; };
    if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field)
        && state.raycast_padding_owner.is_some_and(|(owner, _)| owner == entity) { return true; }
    let old = if g.image { app.world.get::<UiImage>(entity).map(|v| v.raycast_padding[edge]) }
        else { app.world.get::<UiText>(entity).map(|v| v.raycast_padding[edge]) };
    if let Some(value) = old {
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.raycast_padding_owner = Some((entity, value.to_bits()));
        state.numeric_field = Some(field.into());
        state.numeric_draft = value.to_string();
        state.canvas_replace_draft = true;
    }
    true
}

pub(crate) fn commit(field: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some((g, edge)) = identify(field) else { return false; };
    let Some((entity, before)) = state.raycast_padding_owner.take() else { return true; };
    if state.inspected_entity() != Some(entity) || !editable(state, &app.world, entity) { return true; }
    let Some(value) = parse(&state.numeric_draft) else {
        state.log("WARN", "Raycast Padding requires a finite number.");
        state.raycast_padding_owner = Some((entity, before));
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        return true;
    };
    let mut edit = if g.image { Edit::Image(app.world.get::<UiImage>(entity).cloned()) }
        else { Edit::Text(app.world.get::<UiText>(entity).cloned()) };
    let current = match &mut edit {
        Edit::Image(Some(graphic)) => &mut graphic.raycast_padding[edge],
        Edit::Text(Some(graphic)) => &mut graphic.raycast_padding[edge],
        _ => return true,
    };
    if current.to_bits() != before || *current == value { return true; }
    *current = value;
    edit_components(state, app, entity, "Edit Raycast Padding", [edit]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{control_actions::handle_unity_command, inspector_2d_actions::commit_field};
    use me_ecs::LocalTransform;
    use me_scene::{RectTransform, TransactionLog};

    #[test]
    fn raycast_padding_numeric_edits_validate_owner_and_roundtrip_undo() {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let a = app.world.spawn((LocalTransform::IDENTITY, UiImage::default(), UiText::default())).id();
        let b = app.world.spawn((LocalTransform::IDENTITY, UiImage::default())).id();
        let rect = *app.world.get::<RectTransform>(a).unwrap();
        state.select_entity(Some(b), &app);
        state.inspector_locked = true;
        state.locked_entity = Some(a);
        let edit = |state: &mut EditorState, app: &mut App, field: &str, draft: &str| {
            assert!(handle_unity_command(&format!("CanvasEdit_{field}"), state, app, None));
            assert_eq!(state.numeric_field.as_deref(), Some(field));
            state.numeric_draft = draft.into();
            commit_field(state, app);
        };
        let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
        let before = history(&app);
        edit(&mut state, &mut app, "ImageRayLeft", "NaN");
        assert_eq!(history(&app), before);
        edit(&mut state, &mut app, "ImageRayLeft", "-1.25");
        edit(&mut state, &mut app, "TextRayTop", "12.5");
        assert_eq!(history(&app), before + 2);
        assert_eq!(app.world.get::<UiImage>(a).unwrap().raycast_padding, [-1.25, 0.0, 0.0, 0.0]);
        assert_eq!(app.world.get::<UiText>(a).unwrap().raycast_padding, [0.0, 0.0, 0.0, 12.5]);
        assert_eq!(app.world.get::<RectTransform>(a), Some(&rect));
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<UiText>(a).unwrap().raycast_padding, [0.0; 4]);
        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<UiText>(a).unwrap().raycast_padding[3], 12.5);
        assert!(handle_unity_command("CanvasEdit_ImageRayRight", &mut state, &mut app, None));
        state.numeric_draft = "8".into();
        state.locked_entity = Some(b);
        commit_field(&mut state, &mut app);
        assert_eq!(history(&app), before + 2);
        assert_eq!(app.world.get::<UiImage>(b).unwrap().raycast_padding, [0.0; 4]);
    }
}
