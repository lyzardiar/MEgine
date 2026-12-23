//! Inspector forms and Hierarchy badges for standard Canvas controls.

use crate::insp_widgets::{self as widgets, color_swatch_btn, component_header_checkable, field_box, picker_field, section_body};
use crate::inspector_canvas_controls::{AMBER, Form, wrap_caption};
use crate::inspector_standard_control_actions::{self as actions, Kind, StandardColor};
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{BoolValueBinding as Bool, CanvasBindingError, CanvasBindingSlot as Slot, FloatValueBinding as Float, IntValueBinding as Int,
    SceneName, UiDropdown, UiSlider, UiToggle, UiToggleGroup};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

mod dropdown;
pub(crate) mod scrollbar;

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity) {
    let width = widgets::inspector_available_width(tree, parent);
    let mut show_navigation = app.world.get::<me_scene::UiButton>(e).is_none() && app.world.get::<me_scene::UiInputField>(e).is_none();
    for kind in Kind::ALL {
        let Some(enabled) = kind.enabled(&app.world, e) else { continue; };
        let (fold, check, title, menu) = kind.header();
        let open = !state.canvas_fields_folded.contains(fold);
        let editable = kind != Kind::Scrollbar || scrollbar::editable(state, e);
        let checkbox = component_header_checkable(tree, state, parent, fold, check, enabled, Some((kind.icon(), pk::IC_CANVAS)), title, open, if editable { menu } else { "" });
        if editable { crate::inspector_canvas_controls::highlight_check(tree, state, check); } else {
            scrollbar::disable(tree, checkbox);
            // The disabled checkbox still shields its parent fold button from clicks.
            tree.get_mut(checkbox).unwrap().style.hit_test_transparent = false;
        }
        if !open { continue; }
        let body = section_body(tree, &format!("{fold}::Body"));
        tree.add_child(parent, body);
        let width = if kind == Kind::Scrollbar && !width.is_finite() { 200.0 } else { width };
        widgets::compact_inspector_section(tree, body, width);
        let mut form = Form { tree, app, state, e, body, width };
        match kind {
            Kind::Slider => form.standard_slider(app.world.get::<UiSlider>(e).unwrap()),
            Kind::Scrollbar => form.standard_scrollbar(app.world.get::<me_scene::UiScrollbar>(e).unwrap(), editable),
            Kind::Toggle => form.standard_toggle(app.world.get::<UiToggle>(e).unwrap()),
            Kind::ToggleGroup => form.standard_group(app.world.get::<UiToggleGroup>(e).unwrap()),
            Kind::Dropdown => form.standard_dropdown(app.world.get::<UiDropdown>(e).unwrap()),
        }
        if kind != Kind::ToggleGroup && show_navigation {
            crate::canvas_nav_ui::implicit(tree, state, body, &app.world, e);
            show_navigation = false;
        }
    }
}

impl Form<'_> {
    fn standard_pick(&mut self, id: &str, label: &str, text: &str, enabled: bool) {
        if enabled {
            let row = self.row(id, label, 24.0, self.narrow());
            self.standard_pick_in(row, id, text);
            return;
        }
        let width = if self.narrow() { self.inner_width() } else { (self.inner_width() - 4.0) * 0.62 };
        let wrapped = wrap_caption(text, width - 16.0);
        let height = (wrapped.lines().count() as f32 * 15.0 + 4.0).max(24.0);
        let row = self.row(id, label, height, self.narrow());
        let field = field_box(self.tree, id, false);
        let node = self.tree.get_mut(field).unwrap();
        node.kind = WidgetKind::Panel;
        node.style.height = Some(height);
        let label = kit::text_grow(self.tree, format!("{id}::Value"), &wrapped, 11.0, pk::MUTED, FontKind::Sans);
        self.tree.get_mut(label).unwrap().style.ellipsis = false;
        self.tree.add_child(field, label);
        self.tree.add_child(row, field);
    }

    fn standard_pick_in(&mut self, row: UiNodeId, id: &str, text: &str) {
        let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id);
        let button = picker_field(self.tree, self.state, id, None, text, open);
        self.tree.add_child(row, button);
    }

    fn disable(&mut self, element: UiNodeId) {
        let node = self.tree.get_mut(element).unwrap();
        node.kind = WidgetKind::Panel;
        node.style.fill_color = pk::CLEAR;
        node.style.border_color = pk::INPUT_BORDER;
        let children = node.children.clone();
        for child in children { self.tree.get_mut(child).unwrap().style.text_color = pk::MUTED; }
    }

    fn recovery_buttons(&mut self, entries: &[(&str, &str)]) {
        if self.narrow() || entries.len() < 2 { self.buttons(entries); return; }
        let width = (self.inner_width() - 4.0) * 0.5;
        let labels: Vec<_> = entries.iter().map(|(_, label)| wrap_caption(label, width - 16.0)).collect();
        let height = (labels.iter().map(|label| label.lines().count()).max().unwrap_or(1) as f32 * 15.0 + 4.0).max(24.0);
        let row = self.row(entries[0].0, "", height, false);
        for ((id, _), label) in entries.iter().zip(labels) {
            let button = kit::text_btn(self.tree, self.state, id, None, &label, false, height, false, false, pk::TEXT);
            let node = self.tree.get_mut(button).unwrap();
            node.style.width = Some(0.0);
            node.style.flex_grow = 1.0;
            let text = node.children[0];
            self.tree.get_mut(text).unwrap().style.ellipsis = false;
            self.tree.add_child(row, button);
        }
    }

    fn standard_slot(&mut self, index: usize, label: &str) -> Result<Entity, CanvasBindingError> {
        let entry = actions::SLOTS[index];
        let optional = matches!(entry.0, Slot::ToggleGroup | Slot::DropdownCaptionImage);
        self.slot(entry, label, optional, true)
    }

    fn bool_row(&mut self, id: &str, label: &str, checked: bool) {
        let row = self.row(id, label, 24.0, self.narrow());
        self.check(row, id, "", checked);
    }

    fn standard_colors(&mut self, kind: Kind) {
        for (color, label) in StandardColor::for_kind(kind) {
            let id = color.trigger();
            let label = match label {
                "Normal" => "Normal Color", "Hovered" => "Highlighted Color", "Pressed" => "Pressed Color",
                "Focused" => "Selected Color", "Disabled" => "Disabled Color", other => other,
            };
            let row = self.row(id, label, 24.0, false);
            let swatch = color_swatch_btn(self.tree, self.state, id, color.get(&self.app.world, self.e));
            self.tree.add_child(row, swatch);
        }
    }

    fn standard_slider(&mut self, value: &UiSlider) {
        let fill = self.standard_slot(0, "Fill Rect");
        let handle = self.standard_slot(1, "Handle Rect");
        let graphic = self.standard_slot(2, "Target Graphic");
        if fill.is_err() || handle.is_err() || graphic.is_err() && handle.is_ok_and(|e| self.app.world.get::<me_scene::UiImage>(e).is_some()) {
            self.buttons(&[("Btn_SliderRebuildParts", "Rebuild Missing Parts")]);
        }
        let direction = actions::DIRECTIONS.iter().position(|&d| d == value.direction).unwrap();
        self.standard_pick("Drop_SliderDirection", "Direction", actions::DIRECTION_LABELS[direction], true);
        self.field("Input_SliderMin", "Min Value");
        self.field("Input_SliderMax", "Max Value");
        self.bool_row("Chk_SliderWholeNumbers", "Whole Numbers", value.whole_numbers);
        let effective = value.effective_values();
        let degenerate = effective.effective_max <= effective.effective_min;
        if degenerate {
            self.caption("Lbl_SliderDegenerateWarn", "Zero-span range (Max <= Min): value locked at Min, step = 0.", AMBER);
        }
        let row = self.row("Slider_SliderValue", "Value", 24.0, self.narrow());
        self.value_rail(row, effective.normalized, !degenerate);
        if self.narrow() { self.field("Input_SliderValue", ""); }
        else {
            self.field_box(row, "Input_SliderValue", "", None, None, 24.0);
            let node = self.tree.get(row).unwrap().children.last().copied().unwrap();
            let style = self.tree.get(node).unwrap().style;
            self.tree.set_style(node, UiStyle { flex_grow: 0.0, flex_shrink: 0.0, width: Some(64.0), ..style });
        }
        self.field("Input_SliderStep", "Step Size");
        if value.step_size <= 0.0 || !value.step_size.is_finite() {
            self.caption("Lbl_SliderAutoStep", &format!("Auto: {}", effective.effective_step), pk::MUTED);
        }
        self.standard_colors(Kind::Slider);
        self.standard_event(Kind::Slider, true);
    }

    fn value_rail(&mut self, row: UiNodeId, normalized: f32, enabled: bool) {
        let id = "Slider_SliderValue";
        let rail = self.tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            width: Some(0.0), height: Some(22.0), flex_grow: 1.0, gap: 0.0, justify: Some(me_ui::Align::Center), ..Default::default()
        });
        if !enabled { self.disable(rail); }
        let track = kit::row(self.tree, format!("{id}::Track"), 4.0, 0.0, [0.0; 2]);
        let style = self.tree.get(track).unwrap().style;
        self.tree.set_style(track, UiStyle { fill_color: crate::theme_ext::hex(0x1C1C1C), corner_radius: 0.0, ..style });
        let fill = self.tree.spawn(format!("{id}::Fill"), WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(4.0),
            flex_grow: normalized, corner_radius: 0.0, ..Default::default() });
        let empty = self.tree.spawn(format!("{id}::Unfilled"), WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(4.0),
            flex_grow: 1.0 - normalized, corner_radius: 0.0, ..Default::default() });
        self.tree.add_child(track, fill);
        let handle = self.tree.spawn(format!("{id}::Thumb"), WidgetKind::Panel, UiStyle {
            width: Some(9.0), height: Some(12.0), flex_shrink: 0.0, corner_radius: 2.0, hit_test_transparent: true,
            fill_color: if enabled { pk::TEXT } else { pk::MUTED }, ..Default::default()
        });
        self.tree.add_child(track, handle);
        self.tree.add_child(track, empty);
        self.tree.add_child(rail, track);
        self.tree.add_child(row, rail);
    }

    fn standard_toggle(&mut self, value: &UiToggle) {
        self.bool_row("Chk_ToggleIsOn", "Is On", value.is_on);
        let group = self.standard_slot(3, "Group");
        let graphic = self.standard_slot(4, "Graphic");
        let _ = self.standard_slot(5, "Target Graphic");
        if value.transition == me_scene::SelectableTransition::SpriteSwap
            && let Some(issue) = crate::inspector_canvas_sprite_swap::target_issue(&self.app.world, self.e) {
            self.caption("SwapToggleTargetBindingIssue", issue, AMBER);
        }
        if matches!(group, Err(CanvasBindingError::Missing(_) | CanvasBindingError::InvalidTarget)) {
            self.caption("Lbl_ToggleInvalidGroup", "InvalidToggleGroup: assign a Toggle Group on the same Canvas.", AMBER);
            if actions::group_repair_target(&self.app.world, self.e).is_some() {
                self.recovery_buttons(&[("Btn_ToggleAddGroupToTarget", "Add ToggleGroup to Target"), ("Btn_ToggleClearGroup", "Unbind Group")]);
            } else { self.buttons(&[("Btn_ToggleClearGroup", "Unbind Group")]); }
        }
        if graphic.is_err() { self.buttons(&[("Btn_ToggleRebuildGraphic", "Rebuild Graphic")]); }
        if !crate::inspector_canvas_sprite_swap::build(self, crate::inspector_canvas_sprite_swap::Control::Toggle) {
            self.standard_colors(Kind::Toggle);
        }
        self.standard_event(Kind::Toggle, true);
    }

    pub(crate) fn standard_event(&mut self, kind: Kind, editable: bool) {
        use crate::inspector_actions::header::common;
        let Some((id, title)) = kind.callback() else { return; };
        let (app, state, owner) = (self.app, self.state, self.e);
        let choice = if state.inspected_entities().len() > 1 {
            common(state, app, |a, e| actions::callback_choice(&a.world, e, id)).flatten()
        } else { actions::callback_choice(&app.world, owner, id) };
        let label = choice.and_then(|i| actions::enum_labels(id)?.get(i)).copied().unwrap_or("—");
        let mut event = self.event_form(id, title);
        event.standard_pick(id, "", label, editable);
        if choice.is_none() || !editable { return; }
        match kind {
            Kind::Slider => match app.world.get::<UiSlider>(owner).unwrap().on_value_changed {
                Float::SyncText { .. } => {
                    event.field("Input_SliderTarget", "Target");
                    event.field("Input_SliderPrefix", "Prefix");
                    event.field("Input_SliderDecimals", "Decimals");
                    if state.numeric_field.as_deref() == Some("Input_SliderDecimals") && !state.canvas_replace_draft && !actions::valid_draft("Input_SliderDecimals", &state.numeric_draft) {
                        event.caption("Input_SliderDecimalsError", "Enter a whole number.", pk::ERR);
                    }
                }
                Float::SetSpriteAlpha { .. } | Float::SetCanvasGroupAlpha { .. } => event.field("Input_SliderTarget", "Target"),
                Float::ScriptCallback { .. } => event.field("Input_SliderScript", "Function"),
                Float::None => {}
            },
            Kind::Toggle => match app.world.get::<UiToggle>(owner).unwrap().on_value_changed {
                Bool::SyncText { .. } => for (id, label) in [("Input_ToggleTarget", "Target"), ("Input_ToggleOnText", "On Text"), ("Input_ToggleOffText", "Off Text")] { event.field(id, label); },
                Bool::SetEntityActive { .. } | Bool::SetCanvasGroupInteractable { .. } | Bool::SetCanvasGroupBlocksRaycasts { .. } => {
                    event.field("Input_ToggleTarget", "Target");
                    event.event_check("Chk_ToggleInvert", "Invert");
                }
                Bool::ScriptCallback { .. } => event.field("Input_ToggleScript", "Function"),
                Bool::None => {}
            },
            Kind::Dropdown => match app.world.get::<UiDropdown>(owner).unwrap().on_value_changed {
                Int::SyncText { .. } => {
                    event.field("Input_DropdownTarget", "Target");
                    event.field("Input_DropdownPrefix", "Prefix");
                    event.event_check("Chk_DropdownSyncUseText", "Use Option Text");
                }
                Int::ScriptCallback { .. } => event.field("Input_DropdownScript", "Function"),
                Int::None => {}
            },
            _ => {}
        }
    }

    fn event_check(&mut self, id: &str, label: &str) {
        if self.state.inspected_entities().len() == 1 { return self.bool_row(id, label, actions::parameter(&self.app.world, self.e, id).unwrap_or(false)); }
        let checked = crate::inspector_actions::header::common(self.state, self.app, |a, e| actions::parameter(&a.world, e, id)).flatten();
        let row = self.row(id, label, 24.0, self.narrow());
        let check = widgets::checkbox_value(self.tree, id, checked, true);
        self.tree.add_child(row, check);
    }

    fn standard_group(&mut self, value: &UiToggleGroup) {
        self.bool_row("Chk_ToggleGroupAllowOff", "Allow Switch Off", value.allow_switch_off);
        self.caption("List_ToggleGroupMembers::Label", "Group Members", pk::MUTED);
        let list = self.tree.spawn("List_ToggleGroupMembers", WidgetKind::Panel, UiStyle { gap: 3.0, flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(self.body, list);
        let members = actions::members(&self.app.world, self.e);
        if members.is_empty() {
            let label = kit::text_grow(self.tree, "List_ToggleGroupMembers::Empty", "No members", 11.0, pk::MUTED, FontKind::Sans);
            self.tree.add_child(list, label);
        }
        for (i, e) in members.into_iter().enumerate() {
            let name = self.app.world.get::<SceneName>(e).map_or("Toggle", |name| name.0.as_str());
            let checked = self.app.world.get::<UiToggle>(e).unwrap().is_on;
            let glyph = if checked { ic::CHECK } else { ic::CIRCLE };
            let node = kit::text_btn(self.tree, self.state, &format!("Btn_GroupPing_{i}"), Some(glyph),
                name, false, 24.0, false, false, if checked { pk::OK } else { pk::MUTED });
            let style = self.tree.get(node).unwrap().style;
            self.tree.set_style(node, UiStyle { width: None, ..style });
            self.tree.add_child(list, node);
        }
    }
}

pub(crate) fn badges(world: &World, e: Entity) -> Vec<(&'static str, [u32; 3])> {
    const BLUE: [u32; 3] = [0x1A2E44FF, 0x61AFEFFF, 0x79C0FFFF];
    const GREEN: [u32; 3] = [0x193226FF, 0x3FB950FF, 0x7EE787FF];
    const PURPLE: [u32; 3] = [0x2B2144FF, 0xA371F7FF, 0xD2A8FFFF];
    const DISABLED: [u32; 3] = [0x23272EFF, 0x4B5263FF, 0x7F8796FF];
    const WARNING: [u32; 3] = [0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF];
    let broken = |slot: Slot| matches!(slot.resolve(world, e), Err(CanvasBindingError::Missing(_) | CanvasBindingError::InvalidTarget));
    let mut badges = Vec::new();
    if world.get::<UiSlider>(e).is_some() {
        let empty = [Slot::SliderFill, Slot::SliderHandle].into_iter().all(|slot| slot.resolve(world, e) == Err(CanvasBindingError::Unassigned));
        badges.push(if empty || broken(Slot::SliderFill) || broken(Slot::SliderHandle) { ("!Slider", WARNING) } else { ("Slider", BLUE) });
    }
    if world.get::<UiToggle>(e).is_some() {
        badges.push(if broken(Slot::ToggleGraphic) || broken(Slot::ToggleGroup) { ("!Toggle", WARNING) } else { ("Toggle", GREEN) });
    }
    if let Some(group) = world.get::<UiToggleGroup>(e) { badges.push(("TGroup", if group.enabled { PURPLE } else { DISABLED })); }
    if world.get::<UiDropdown>(e).is_some() {
        badges.push(if Slot::DropdownCaptionText.resolve(world, e).is_ok() { ("Drop", BLUE) } else { ("!Drop", WARNING) });
    }
    badges
}
