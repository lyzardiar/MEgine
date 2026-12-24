//! Shared Rect Mask, Scroll Rect and Input Field properties.
use super::*;
use crate::inspector_canvas_control_actions::{CHECKS, Control, ENUMS, NORM, selection};
use crate::inspector_canvas_controls::Form as CanvasForm;
use me_ecs::Entity;
use me_scene::RectMask2D;

impl Form<'_> {
    pub(super) fn control(&self, tree: &mut UiTree, kind: Control) {
        let Self { state, app, sec, .. } = *self;
        let (check, title) = match kind {
            Control::Mask => (CHECKS[0], "Enabled"),
            Control::Scroll => (CHECKS[1], "Enabled"),
            Control::Input => (CHECKS[4], "Interactable"),
        };
        let label_width = kit::measure(if kind == Control::Scroll { "Horizontal" } else { title }, 12.0, FontKind::Sans).ceil() + 2.0;
        self.standard_check(tree, check, title, selection::checked(state, app, check), label_width);
        let Some(e) = state.active_inspected_entity() else { return; };
        if kind == Control::Input { return self.shared_input(tree, e, label_width); }
        if kind == Control::Scroll {
            for (id, label) in [(CHECKS[2], "Horizontal"), (CHECKS[3], "Vertical")] {
                self.standard_check(tree, id, label, selection::checked(state, app, id), label_width);
            }
            let mode = selection::choice(state, app, ENUMS[0].0);
            self.picker(tree, ENUMS[0].0, "Movement Type", mode.map(|i| ENUMS[0].1[i]), OpenMenu::CanvasPicker);
            for (id, label) in [("Input_ScrollSensitivity", "Scroll Sensitivity"), ("Input_ScrollDragThreshold", "Drag Threshold (px)")] {
                self.control_field(tree, id, label);
            }
            if !self.enabled {
                for (id, label) in NORM.into_iter().zip(["Normalized X", "Normalized Y"]) { self.control_field(tree, id, label); }
                return;
            }
        }
        let width = crate::insp_widgets::inspector_available_width(tree, sec);
        let mut form = CanvasForm { tree, app, state, e, body: sec, width };
        if kind == Control::Mask && self.enabled && let Some(mask) = app.world.get::<RectMask2D>(e) { form.mask(mask); }
        if kind == Control::Scroll {
            let positions = [0, 1].map(|i| header::common(state, app, |a, e| crate::inspector_canvas_control_actions::scroll::position(&a.world, e).map(|p| p[i])).flatten());
            form.scroll_positions(positions, selection::choice(state, app, ENUMS[0].0) == Some(0));
        }
    }

    fn control_field(&self, tree: &mut UiTree, id: &str, label: &str) {
        let Self { state, app, sec, .. } = *self;
        if !self.enabled { return summary(tree, sec, &format!("Readonly{id}"), label, Some(selection::stored(state, app, id))); }
        let Some(e) = state.active_inspected_entity() else { return; };
        let width = crate::insp_widgets::inspector_available_width(tree, sec);
        CanvasForm { tree, app, state, e, body: sec, width }.field(id, label);
    }

    fn shared_input(&self, tree: &mut UiTree, e: Entity, label_width: f32) {
        use crate::canvas_color::CanvasColor;
        use me_scene::{InputContentType, InputLineType, UiInputField};
        let Self { state, app, sec, enabled } = *self;
        self.standard_check(tree, CHECKS[5], "Read Only", selection::checked(state, app, CHECKS[5]), label_width);
        let inputs = || state.inspected_entities().iter().filter_map(|&e| app.world.get::<UiInputField>(e));
        let password = inputs().any(|i| i.content_type == InputContentType::Password);
        let multiline = inputs().all(|i| i.line_type != InputLineType::SingleLine);
        let id = "Input_FieldInitialText";
        let value = selection::stored(state, app, id);
        let mask = password.then(|| if value == "—" { value.clone() } else { "•".repeat(value.chars().count()) });
        let width = crate::insp_widgets::inspector_available_width(tree, sec);
        if enabled {
            let mut form = CanvasForm { tree, app, state, e, body: sec, width };
            let height = if multiline { (value.lines().count().clamp(2, 5) as f32 + 0.5) * 16.0 } else { 24.0 };
            let row = form.row(id, "Text", height, form.narrow());
            form.field_box(row, id, "", mask.as_deref(), None, height);
        } else { summary(tree, sec, "ReadonlyInput_FieldInitialText", "Text", Some(mask.unwrap_or(value))); }
        self.control_field(tree, "Input_FieldCharLimit", "Character Limit");
        for (index, label) in [(1, "Line Type"), (2, "Content Type")] {
            let (id, options) = ENUMS[index];
            let selected = selection::choice(state, app, id).map(|i| options[i]);
            self.picker(tree, id, label, selected, OpenMenu::CanvasPicker);
        }
        if enabled {
            let mut form = CanvasForm { tree, app, state, e, body: sec, width };
            if inputs().any(|i| i.character_limit > 0 && i.text.chars().count() > i.character_limit as usize) {
                form.caption("Lbl_InputOverLimit", "Some values exceed their character limits.", crate::inspector_canvas_controls::AMBER);
                form.buttons(&[("Btn_InputApplyLimit", "Trim to Each Limit")]);
            }
            if inputs().any(|i| i.line_type == InputLineType::SingleLine && i.text.contains(['\n', '\r'])) {
                form.buttons(&[("Btn_InputReplaceNewlines", "Replace Line Breaks")]);
            }
        }
        for (color, label) in [(CanvasColor::InputNormal, "Normal Color"), (CanvasColor::InputFocused, "Focused Color"), (CanvasColor::InputDisabled, "Disabled Color")] {
            self.canvas_color(tree, color, label);
        }
        for (index, label, key) in [(3, "On Value Changed", "Changed"), (4, "On Submit", "Submit"), (5, "On End Edit", "EndEdit")] {
            let (id, options) = ENUMS[index];
            let choice = selection::choice(state, app, id);
            let sec = crate::inspector_style::event(tree, self.sec, id, label);
            let form = Self { sec, ..*self };
            form.picker(tree, id, "Action", choice.map(|i| options[i]), OpenMenu::CanvasPicker);
            match choice {
                Some(1) => {
                    form.control_field(tree, &format!("Input_InputEvent{key}_Target"), "Target Entity");
                    form.control_field(tree, &format!("Input_InputEvent{key}_Prefix"), "Prefix");
                }
                Some(2) => form.control_field(tree, &format!("Input_InputEvent{key}_Function"), "JS Function"),
                _ => {}
            }
        }
    }
}
