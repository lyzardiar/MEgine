//! Multi-object Inspector for standard Canvas controls.
use super::*;
use crate::{insp_widgets as widgets, inspector_standard_control_actions::{self as standard, Kind as Control}};
use me_scene::{ScrollbarAxis, UiDropdown, UiScrollbar, UiSlider, UiToggle, UiToggleGroup};

impl Form<'_> {
    pub(super) fn standard_check(&self, tree: &mut UiTree, id: &str, label: &str, value: Option<bool>, width: f32) {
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

    fn standard_input(&self, tree: &mut UiTree, id: &str, label: &str) {
        let Self { state, app, sec, .. } = *self;
        if !self.enabled { return summary(tree, sec, &format!("Readonly{id}"), label, Some(standard::selection::stored(state, app, id))); }
        let row = property_rows(tree, sec, &format!("{id}Row"), label, 68.0, 4.0).1;
        let e = state.active_inspected_entity().unwrap();
        let width = widgets::inspector_available_width(tree, sec);
        crate::inspector_canvas_controls::Form { tree, app, state, e, body: sec, width }.field_box(row, id, "", None, None, 20.0);
        if state.numeric_field.as_deref() == Some(id) && !state.canvas_replace_draft && !standard::valid_draft(id, &state.numeric_draft) {
            let message = if id == "Input_DropdownItemHeight" { "Enter a finite number." } else { "Enter a whole number." };
            widgets::property_message(tree, sec, &format!("{id}Error"), message, pk::ERR);
        }
    }

    pub(super) fn standard(&self, tree: &mut UiTree, control: Control) {
        let Self { state, app, sec, .. } = *self;
        let enabled = header::common(state, app, |a, e| control.enabled(&a.world, e)).flatten();
        let label = if control == Control::ToggleGroup { "Enabled" } else { "Interactable" };
        let widest = match control { Control::Slider => "Whole Numbers", Control::ToggleGroup => "Allow Switch Off", _ => label };
        let width = kit::measure(widest, 12.0, FontKind::Sans).ceil() + 2.0;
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
            Control::Toggle => {
                let on = header::common(state, app, |a, e| a.world.get::<UiToggle>(e).unwrap().is_on);
                let reason = standard::switch_reason(app, state.inspected_entities(), on != Some(true));
                Self { enabled: self.enabled && reason.is_none(), ..*self }.standard_check(tree, "Chk_ToggleIsOn", "Is On", on, width);
                if let Some(message) = reason { widgets::property_message(tree, sec, "MultiToggleGroupLimit", message, pk::MUTED); }
            }
            Control::ToggleGroup => {
                let allow = header::common(state, app, |a, e| a.world.get::<UiToggleGroup>(e).unwrap().allow_switch_off);
                self.standard_check(tree, "Chk_ToggleGroupAllowOff", "Allow Switch Off", allow, width);
            }
            Control::Dropdown => {
                let read = |e| app.world.get::<UiDropdown>(e).unwrap();
                let targets = state.inspected_entities();
                let index = header::common(state, app, |_, e| read(e).effective_value());
                if targets.iter().any(|&e| read(e).options.is_empty()) {
                    summary(tree, sec, "ReadonlyDropdownValue", "Value", index.map(|_| "Empty".into()));
                    widgets::property_message(tree, sec, "MultiDropdownEmpty", "Add options to each Dropdown to set Value.", pk::MUTED);
                } else {
                    let value = index.map(|i| {
                        let label = header::common(state, app, |_, e| read(e).options[i as usize].text.as_str()).unwrap_or("—");
                        format!("{i}  {label}")
                    });
                    self.picker(tree, "Drop_DropdownValue", "Value", value.as_deref(), OpenMenu::CanvasPicker);
                }
                self.standard_input(tree, "Input_DropdownPlaceholder", "Placeholder");
                self.standard_input(tree, "Input_DropdownMaxVisible", "Max Visible Items");
                self.standard_input(tree, "Input_DropdownItemHeight", "Item Height");
                if self.enabled {
                    let e = state.active_inspected_entity().unwrap();
                    let width = widgets::inspector_available_width(tree, sec);
                    let values: Vec<_> = targets.iter().copied().map(read).collect();
                    crate::inspector_canvas_controls::Form { tree, app, state, e, body: sec, width }.standard_options(&values);
                } else {
                    let count = header::common(state, app, |_, e| read(e).options.len());
                    summary(tree, sec, "ReadonlyDropdownOptions", "Options", count.map(|n| n.to_string()));
                }
            }
        }
        if control.callback().is_some() {
            if control != Control::Toggle || self.color_transition(tree, crate::inspector_canvas_sprite_swap::Control::Toggle) {
                for (target, label) in standard::StandardColor::for_kind(control) {
                    self.canvas_color(tree, crate::canvas_color::CanvasColor::Standard(target), label);
                }
            }
            let e = state.active_inspected_entity().unwrap();
            let width = widgets::inspector_available_width(tree, sec);
            crate::inspector_canvas_controls::Form { tree, app, state, e, body: sec, width }.standard_event(control, self.enabled);
        }
    }
}
