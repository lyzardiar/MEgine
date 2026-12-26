use crate::insp_widgets::{FIELD_H, number_text, property_message, property_rows};
use crate::inspector_actions::light3d::{SHADOW_CONTROLS, SHADOW_DEFAULT_TEXT, shadow_editable};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_render::DirectionalLight;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(super) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, entity: Entity, light: &DirectionalLight) {
    for control in &SHADOW_CONTROLS {
        let value = control.field.get(light);
        let editable = shadow_editable(state, app, entity, control.field);
        let clear = editable && value.is_some();
        let min_controls = if clear { 64.0 + kit::text_btn_width("Clear", false, false) } else { 60.0 };
        let row = property_rows(tree, parent, &format!("{}Row", control.number), control.label, min_controls, 4.0).1;
        let text = value.map_or_else(|| SHADOW_DEFAULT_TEXT.into(), |v| v.to_string());
        if editable {
            if number_text(tree, state, row, control.number, text, false, None) {
                property_message(tree, parent, &format!("{}Error", control.number), "Enter a finite number.", pk::ERR);
            }
        } else {
            let label = kit::text(tree, control.number, &text, 12.0, pk::MUTED, FontKind::Sans, Some(60.0));
            tree.add_child(row, label);
        }
        if clear {
            let button = kit::text_btn(tree, state, control.clear, None, "Clear", false, FIELD_H, true, false, pk::TEXT);
            tree.add_child(row, button);
        }
    }
}
