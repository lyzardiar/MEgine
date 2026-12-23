//! Shared Rect Mask, Scroll Rect and Input Field properties.
use super::*;
use crate::inspector_canvas_control_actions::{CHECKS, Control, ENUMS, NORM, selection};
use crate::inspector_canvas_controls::Form as CanvasForm;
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
        let Some(e) = state.inspected_entity() else { return; };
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
        let Some(e) = state.inspected_entity() else { return; };
        let width = crate::insp_widgets::inspector_available_width(tree, sec);
        CanvasForm { tree, app, state, e, body: sec, width }.field(id, label);
    }
}
