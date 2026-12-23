//! Shared Rect Mask, Scroll Rect and Input Field properties.
use super::*;
use crate::inspector_canvas_control_actions::{CHECKS, Control, selection};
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
        let label_width = kit::measure(title, 12.0, FontKind::Sans).ceil() + 2.0;
        self.standard_check(tree, check, title, selection::checked(state, app, check), label_width);
        let Some(e) = state.inspected_entity() else { return; };
        let width = crate::insp_widgets::inspector_available_width(tree, sec);
        let mut form = CanvasForm { tree, app, state, e, body: sec, width };
        if kind == Control::Mask && self.enabled && let Some(mask) = app.world.get::<RectMask2D>(e) { form.mask(mask); }
    }
}
