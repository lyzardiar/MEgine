//! Multi-object Inspector for standard Canvas controls.
use super::*;
use crate::{insp_widgets as widgets, inspector_standard_control_actions::{self as standard, Kind as Control}};
use me_scene::{ScrollbarAxis, UiScrollbar, UiSlider};

impl Form<'_> {
    fn standard_check(&self, tree: &mut UiTree, id: &str, label: &str, value: Option<bool>, width: f32) {
        let row = widgets::checkbox_property(tree, self.sec, &format!("{id}Row"), label, width);
        let check = checkbox_value(tree, id, value, self.enabled);
        tree.add_child(row, check);
    }

    fn standard_number(&self, tree: &mut UiTree, id: &str, label: &str) {
        let value = fields::read(self.state, self.app, id);
        if !self.enabled { return summary(tree, self.sec, &format!("Readonly{id}"), label, value.map(widgets::fmt_num)); }
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, 62.0, 4.0).1;
        let field = format!("Scrub_{id}_Val");
        let invalid = if let Some(v) = value { widgets::number_box(tree, self.state, row, &field, v, None) }
            else { widgets::number_text(tree, self.state, row, &field, "—".into(), false, None) };
        if invalid { widgets::property_message(tree, self.sec, &format!("{field}Error"), "Enter a finite number.", pk::ERR); }
    }

    pub(super) fn standard(&self, tree: &mut UiTree, control: Control) {
        let Self { state, app, sec, .. } = *self;
        let enabled = header::common(state, app, |a, e| control.enabled(&a.world, e)).flatten();
        let label = if control == Control::ToggleGroup { "Enabled" } else { "Interactable" };
        let width = if control == Control::Slider { kit::measure("Whole Numbers", 12.0, FontKind::Sans).ceil() + 2.0 } else { 0.0 };
        self.standard_check(tree, control.header().1, label, enabled, width);
        match control {
            Control::Slider => {
                let read = |e| app.world.get::<UiSlider>(e).unwrap();
                let direction = header::common(state, app, |_, e| read(e).direction);
                let label = direction.and_then(|d| standard::DIRECTIONS.iter().position(|&v| d == v)).map(|i| standard::DIRECTION_LABELS[i]);
                self.picker(tree, "Drop_SliderDirection", "Direction", label, OpenMenu::CanvasPicker);
                self.standard_number(tree, "Multi_SliderMin", "Min Value");
                self.standard_number(tree, "Multi_SliderMax", "Max Value");
                self.standard_check(tree, "Chk_SliderWholeNumbers", "Whole Numbers", header::common(state, app, |_, e| read(e).whole_numbers), width);
                let id = "Slider_MultiSliderValue";
                let value = fields::read(state, app, id);
                let range = |e| read(e).effective_values();
                let locked = state.inspected_entities().iter().filter(|&&e| range(e).effective_max <= range(e).effective_min).count();
                if !self.enabled || locked == state.inspected_entities().len() {
                    summary(tree, sec, "ReadonlySliderValue", "Value", value.map(widgets::fmt_num));
                } else {
                    let track = header::common(state, app, |_, e| range(e).normalized).map(|t| (t, 0.0, 1.0));
                    widgets::selection_slider_at(tree, state, sec, id, "Value", value, track);
                }
                if locked > 0 { widgets::property_message(tree, sec, "MultiSliderRange", "Max ≤ Min locks the value at Min.", pk::MUTED); }
                self.standard_number(tree, "Multi_SliderStep", "Step Size");
            }
            Control::Scrollbar => {
                let axis = header::common(state, app, |a, e| a.world.get::<UiScrollbar>(e).unwrap().axis);
                let label = axis.map(|v| match v { ScrollbarAxis::Horizontal => "Horizontal", ScrollbarAxis::Vertical => "Vertical" });
                self.picker(tree, "Drop_ScrollbarAxis", "Axis", label, OpenMenu::CanvasPicker);
                if standard::selection::independent(state, app) {
                    self.slider(tree, "Slider_MultiScrollbarValue", "Value");
                    self.slider(tree, "Slider_MultiScrollbarSize", "Size");
                } else {
                    widgets::property_message(tree, sec, "MultiScrollbarBound", "Scroll Rect drives Value and Size.", pk::MUTED);
                }
            }
            _ => {}
        }
    }
}
