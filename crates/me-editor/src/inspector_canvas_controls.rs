//! Authored Canvas controls in the Inspector and Hierarchy.

use crate::canvas_ops::rgba;
use crate::insp_widgets::{self as widgets, checkbox_box, color_swatch_btn, component_header_checkable, field_box, inspector_available_width, picker_field, section_body};
use crate::inspector_canvas_control_actions::{self as actions, CHECKS, Control, ENUMS, Geometry, NORM, PADDING, SLOTS, SOFTNESS};
use crate::kit;
use crate::state::{CompKind, EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingError as Error, CanvasBindingSlot as Slot, InputContentType, InputLineType, InputTextBinding, RectMask2D, ScrollMovementType, ScrollRect, UiInputField, UiText};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

fn numeric_field(id: &str) -> bool {
    PADDING.contains(&id) || SOFTNESS.contains(&id) || NORM.contains(&id)
        || crate::inspector_standard_control_actions::copy_on_input(id)
        || matches!(id, "Input_ScrollSensitivity" | "Input_ScrollDragThreshold" | "Input_ScrollElasticity" | "Input_ScrollDecelerationRate" | "Input_FieldCharLimit" | "Input_FieldBlinkInterval" | "Input_FieldCaretWidth"
            | "CanvasEdit_DragPayloadQty" | "CanvasEdit_DragThresholdPx" | "CanvasEdit_DragPreviewAlpha" | "CanvasEdit_DragOffsetX" | "CanvasEdit_DragOffsetY"
            | "CanvasEdit_DraggingAlpha" | "CanvasEdit_DragIdleAlpha")
}

const GREEN: [f32; 4] = [63.0 / 255.0, 185.0 / 255.0, 80.0 / 255.0, 1.0];
const RED: [f32; 4] = [224.0 / 255.0, 108.0 / 255.0, 117.0 / 255.0, 1.0];
pub(crate) const AMBER: [f32; 4] = [210.0 / 255.0, 153.0 / 255.0, 34.0 / 255.0, 1.0];

pub(crate) struct Form<'a> { pub tree: &'a mut UiTree, pub app: &'a App, pub state: &'a EditorState, pub e: Entity, pub body: UiNodeId, pub width: f32 }

mod appearance;
#[cfg(test)]
mod hover_tests;
pub(crate) use appearance::{ControlUi, attach_tooltip, badge, badges, highlight_check, highlight_check_at, wrap_caption};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity) {
    for kind in state.canvas_controls.order(e) {
        let (enabled, check) = match kind {
            Control::Mask => (app.world.get::<RectMask2D>(e).map(|v| v.enabled), CHECKS[0]),
            Control::Scroll => (app.world.get::<ScrollRect>(e).map(|v| v.enabled), CHECKS[1]),
            Control::Input => (app.world.get::<UiInputField>(e).map(|v| v.interactable), "Chk_InputHeaderInteractable"),
        };
        let Some(enabled) = enabled else { continue; };
        crate::inspector_actions::components::mark_header(tree, parent, CompKind::CanvasControl(kind), &[e]);
        let fold = kind.fold_id();
        let open = !state.canvas_fields_folded.contains(fold);
        let title = if kind == Control::Input && app.world.get::<UiInputField>(e).is_some_and(|input| input.read_only) { "Input Field · RO" } else { kind.title() };
        component_header_checkable(tree, state, parent, fold, check, enabled, Some((kind.icon(), pk::IC_CANVAS)), title, open, kind.menu_id());
        appearance::highlight_check(tree, state, check);
        if !open {
            if kind == Control::Scroll { crate::inspector_virtual_list::build(tree, app, state, parent, e); }
            continue;
        }
        let body = section_body(tree, &format!("{fold}Body"));
        tree.add_child(parent, body);
        let width = inspector_available_width(tree, parent);
        widgets::compact_inspector_section(tree, body, width);
        if kind == Control::Input { tree.set_style(body, UiStyle { gap: 2.0, ..tree.get(body).unwrap().style }); }
        let mut form = Form { tree, app, state, e, body, width };
        match kind {
            Control::Mask => form.mask(app.world.get::<RectMask2D>(e).unwrap()),
            Control::Scroll => form.scroll(app.world.get::<ScrollRect>(e).unwrap()),
            Control::Input => {
                form.input(app.world.get::<UiInputField>(e).unwrap());
                crate::canvas_nav_ui::implicit(tree, state, body, &app.world, e);
            }
        }
        if kind == Control::Scroll { crate::inspector_virtual_list::build(tree, app, state, parent, e); }
    }
}

impl Form<'_> {
    pub(crate) fn narrow(&self) -> bool { self.width < 260.0 }

    pub(crate) fn inner_width(&self) -> f32 {
        let [left, _, right, _] = self.tree.get(self.body).unwrap().style.padding_sides();
        self.width - left - right
    }

    pub(crate) fn event_form(&mut self, id: &str, title: &str) -> Form<'_> {
        let width = self.inner_width();
        let body = crate::inspector_style::event(self.tree, self.body, id, title);
        Form { tree: self.tree, app: self.app, state: self.state, e: self.e, body, width }
    }

    pub(crate) fn row(&mut self, id: &str, title: &str, height: f32, stacked: bool) -> UiNodeId {
        let check = id.starts_with("Chk_");
        let simple = id.starts_with("OpenColor_") || id.starts_with("Input_") && !id.starts_with("Input_DropdownOpt");
        let measured = kit::measure(title, 11.0, FontKind::Sans).ceil() + 2.0;
        let column = crate::inspector_style::label_width(self.width);
        let label_width = if check { column.max(measured).min(self.inner_width() - 24.0) } else { column };
        let stacked = measured > label_width || !check && stacked && (!simple || self.inner_width() - label_width < 78.0);
        let group = if stacked && !title.is_empty() {
            let group = self.tree.spawn(format!("{id}::group"), WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
            let label = kit::text(self.tree, format!("{id}::caption"), title, 11.0, pk::MUTED, FontKind::Sans, None);
            self.tree.add_child(group, label);
            self.tree.add_child(self.body, group);
            group
        } else { self.body };
        let row = kit::row(self.tree, format!("{id}::row"), height, 4.0, [0.0; 2]);
        self.tree.add_child(group, row);
        if !stacked && !title.is_empty() {
            let label = kit::text(self.tree, format!("{id}::caption"), title, 11.0, pk::TEXT, FontKind::Sans, Some(label_width));
            self.tree.add_child(row, label);
        }
        row
    }

    pub(crate) fn caption(&mut self, id: &str, text: &str, color: [f32; 4]) {
        let width = (self.width - if self.narrow() { 18.0 } else { 32.0 }).max(24.0);
        let wrapped = appearance::wrap_caption(text, width);
        let label = kit::text(self.tree, id, &wrapped, 11.0, color, FontKind::Sans, Some(width));
        let height = wrapped.lines().count().max(1) as f32 * 16.0;
        let style = self.tree.get(label).unwrap().style;
        let diagnostic = matches!(color, AMBER | RED);
        self.tree.set_style(label, UiStyle { height: Some(height), ellipsis: false, border_width: f32::from(u8::from(diagnostic)),
            border_color: color, fill_color: if diagnostic { [color[0] * 0.18, color[1] * 0.18, color[2] * 0.18, 1.0] } else { pk::CLEAR },
            corner_radius: if diagnostic { 4.0 } else { 0.0 }, ..style });
        self.tree.add_child(self.body, label);
    }

    pub(crate) fn field(&mut self, id: &str, title: &str) {
        let row = self.row(id, title, 24.0, self.narrow());
        self.field_box(row, id, "", None, None, 24.0);
    }

    pub(crate) fn field_box(&mut self, row: UiNodeId, id: &str, axis: &str, display: Option<&str>, disabled: Option<&str>, height: f32) {
        let stored = if self.state.inspected_entities().len() > 1 && crate::inspector_standard_control_actions::is_field(id) {
            crate::inspector_standard_control_actions::selection::stored(self.state, self.app, id)
        } else if self.state.inspected_entities().len() > 1 && actions::selection::field_kind(id).is_some() {
            actions::selection::stored(self.state, self.app, id)
        } else { actions::value(&self.app.world, self.e, id).unwrap_or_default() };
        let soft_read_only = self.state.is_playing && SOFTNESS.contains(&id)
            || id == "Input_FieldCaretWidth" && !actions::caret_width_editable(self.state, &self.app.world, self.e)
            || id.starts_with("Input_InputEvent") && !actions::event_editable(self.state, self.e);
        let disabled = disabled.or(soft_read_only.then_some(stored.as_str()));
        let active = self.state.focused_input == FocusedInput::InspectorCanvas && self.state.numeric_field.as_deref() == Some(id) && disabled.is_none();
        let button = field_box(self.tree, id, self.state.hovered == id && !soft_read_only);
        let style = self.tree.get(button).unwrap().style;
        let flash = !soft_read_only && self.state.canvas_controls.flash.as_ref().is_some_and(|(e, field, t)| *e == self.e && field == id && t.elapsed().as_millis() < 200);
        let mixed = self.state.canvas_replace_draft && self.state.numeric_draft == "—" && self.state.inspected_entities().len() > 1;
        let border = if flash || active && !mixed && !actions::valid_draft(id, &self.state.numeric_draft) { RED } else if active { pk::PINK } else { style.border_color };
        self.tree.set_style(button, UiStyle { height: Some(height), pad: Some([4.0, 0.0, 4.0, 0.0]), gap: 3.0, border_color: border, clip_children: true, hit_test_transparent: soft_read_only, ..style });
        if disabled.is_some() { self.tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
        if !axis.is_empty() {
            let lbl = kit::text(self.tree, format!("{id}::Axis"), axis, 10.0, pk::MUTED, FontKind::Mono, Some(9.0));
            self.tree.add_child(button, lbl);
        }
        let number = display.is_none() && numeric_field(id);
        let child = if active && number {
            crate::insp_widgets::number_display::canvas_line(self.tree, self.state, id, "Draft", height, 11.0)
        } else if active {
            let value = if display.is_some() && !mixed {
                "•".repeat(self.state.numeric_draft.chars().count())
            } else { self.state.numeric_draft.clone() };
            self.tree.spawn(format!("{id}::Draft"), WidgetKind::TextInput { value, placeholder: String::new(), focused: true, ime_preedit: if display.is_some() { String::new() } else { self.state.ime_preedit.clone() } },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(height), font_size: 11.0, text_color: pk::HI, ellipsis: height <= 24.0, ..Default::default() })
        } else {
            kit::text_grow(self.tree, format!("{id}::Value"), disabled.or(display).unwrap_or(&stored), 11.0, if disabled.is_some() { pk::MUTED } else { pk::HI }, FontKind::Sans)
        };
        self.tree.add_child(button, child);
        self.tree.add_child(row, button);
    }

    fn button(&mut self, row: UiNodeId, id: &str, label: &str, grow: bool) {
        let b = kit::text_btn_in(self.tree, self.state, row, id, None, label, false, 24.0, false, false, pk::TEXT);
        if grow { self.tree.set_style(b, UiStyle { width: Some(0.0), flex_grow: 1.0, ..self.tree.get(b).unwrap().style }); }
    }

    pub(crate) fn buttons(&mut self, entries: &[(&str, &str)]) {
        for group in entries.chunks(if self.narrow() || self.width < 310.0 { 1 } else { 2 }) {
            let row = self.row(group[0].0, "", 24.0, false);
            for &(id, label) in group { self.button(row, id, label, true); }
        }
    }

    fn picker(&mut self, row: UiNodeId, id: &str, i: usize) {
        let value = ENUMS.iter().find(|(key, _)| *key == id).unwrap().1[i];
        let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id);
        if self.state.locked_entities.contains(&self.e.to_bits()) || id.starts_with("List_InputOn") && !actions::event_editable(self.state, self.e) {
            let label = kit::text_grow(self.tree, id, value, 11.0, pk::MUTED, FontKind::Sans);
            self.tree.add_child(row, label);
        } else {
            let picker = picker_field(self.tree, self.state, id, None, value, open);
            self.tree.add_child(row, picker);
        }
    }

    pub(crate) fn check(&mut self, row: UiNodeId, id: &str, name: &str, checked: bool) {
        let group = self.tree.spawn(format!("{id}::Group"), WidgetKind::Panel, UiStyle {
            direction: me_ui::FlexDir::Row, gap: 4.0, align_items: Some(Align::Center), flex_grow: 1.0, width: Some(0.0), ..Default::default()
        });
        let toggle = checkbox_box(self.tree, id, checked);
        self.tree.add_child(group, toggle);
        appearance::highlight_check(self.tree, self.state, id);
        if !name.is_empty() {
            let label = kit::text_grow(self.tree, format!("{id}::Label"), name, 11.0, pk::TEXT, FontKind::Sans);
            self.tree.add_child(group, label);
        }
        self.tree.add_child(row, group);
    }

    pub(crate) fn slot(&mut self, (slot, id, pick, clear): (Slot, &str, &str, &str), label: &str, optional: bool, locate: bool) -> Result<Entity, Error> {
        let world = &self.app.world;
        let result = slot.resolve(world, self.e);
        let binding = slot.binding(world, self.e).unwrap_or_default();
        let target = binding.resolve(world);
        let missing = match binding.status(world) { me_scene::CanvasEntityBinding::Missing(id) => Some(id), _ => None };
        let mut text = match (missing, target) {
            (Some(id), _) if locate => format!("Missing(#{id})"),
            (Some(id), _) => actions::issue(Error::Missing(id)),
            (_, Some(target)) if matches!(slot, Slot::InputText | Slot::InputPlaceholder) => {
                world.get::<me_scene::SceneName>(target).map_or_else(|| actions::path(world, target), |name| format!("{} (Text)", name.0))
            }
            (_, Some(target)) => actions::path(world, target),
            _ if optional => "None (Optional)".into(),
            _ => match slot { Slot::ScrollViewport => "None (Fallback: Self)", _ => "None (Required)" }.into()
        };
        let row = self.row(id, label, 24.0, self.narrow());
        let field = field_box(self.tree, id, self.state.hovered == id);
        let locked = SLOTS.iter().any(|entry| entry.0 == slot) && self.state.locked_entities.contains(&self.e.to_bits());
        if locked {
            let node = self.tree.get_mut(field).unwrap();
            node.kind = WidgetKind::Panel;
            node.style.hit_test_transparent = true;
        }
        if let Some(target) = target { self.tree.get_mut(field).unwrap().accessible_label = Some(actions::path(world, target)); }
        let style = self.tree.get(field).unwrap().style;
        let width = if locate {
            if self.narrow() { self.inner_width() - 48.0 } else { (self.inner_width() - 4.0) * 0.62 - 48.0 }
        } else if self.narrow() { self.width - 78.0 } else { (self.width - 30.0) * 0.62 - 56.0 };
        text = middle_ellipsis(&text, width.max(28.0) - 10.0);
        let mut color = match result {
            Err(Error::Unassigned) if !optional => AMBER,
            Err(Error::InvalidTarget | Error::Missing(_)) => RED,
            _ => style.border_color,
        };
        if !locked && self.state.hovered == id && let Some(drag) = self.state.hier_drag_entity { color = if actions::validate(world, self.e, slot, drag).is_ok() { GREEN } else { RED }; }
        self.tree.set_style(field, UiStyle { border_color: color, ..style });
        let value = kit::text_grow(self.tree, format!("{id}::PathText"), &text, 11.0, if missing.is_some() { RED } else if target.is_some() { pk::HI } else { pk::MUTED }, FontKind::Sans);
        self.tree.add_child(field, value);
        self.tree.add_child(row, field);
        for (key, icon) in [(pick, ic::LOCATE_FIXED), (clear, ic::X)] {
            let disabled = locked || locate && ((key == pick && target.is_none()) || (key == clear && binding == me_scene::RuntimeCanvasEntityBinding::Unassigned));
            let disabled_name;
            let name = if disabled { disabled_name = format!("{key}::Disabled"); &disabled_name } else { key };
            let button = kit::icon_btn(self.tree, self.state, name, icon, 20.0, 12.0, false, pk::TEXT);
            let node = self.tree.get_mut(button).unwrap();
            node.style.height = Some(if locate { 22.0 } else { 24.0 });
            if disabled { node.kind = WidgetKind::Panel; node.style.hit_test_transparent = true; }
            self.tree.add_child(row, button);
        }
        result
    }

    pub(crate) fn mask(&mut self, mask: &RectMask2D) {
        self.caption("Lbl_MaskPadding", "Padding (L / B / R / T)", pk::MUTED);
        let narrow = self.narrow();
        for (i, group) in PADDING.chunks(if narrow { 2 } else { 4 }).enumerate() {
            let row = self.row(group[0], "", 24.0, false);
            for (j, &id) in group.iter().enumerate() { self.field_box(row, id, ["L", "B", "R", "T"][i * 2 + j], None, None, 24.0); }
            if !narrow { self.button(row, "Btn_MaskPadReset", "Reset", false); }
        }
        if narrow { self.buttons(&[("Btn_MaskPadReset", "Reset Padding (0)")]); }
        self.caption("Lbl_MaskSoftness", "Softness", pk::TEXT);
        let fields = self.tree.spawn("MaskSoftnessFields", WidgetKind::Panel, UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row }, gap: 4.0, flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(self.body, fields);
        for (axis, id) in ["X", "Y"].into_iter().zip(SOFTNESS) {
            let row = if narrow {
                let row = kit::row(self.tree, format!("{id}::row"), 24.0, 0.0, [0.0; 2]);
                self.tree.add_child(fields, row);
                row
            } else { fields };
            self.field_box(row, id, axis, None, None, 24.0);
        }
        self.caption("Lbl_MaskSoftnessUnit", "Logical px · 0 = hard edge per axis · 0–1024", pk::MUTED);
        if self.state.inspected_entities().len() > 1 { return; }
        if self.state.is_playing { self.caption("Lbl_MaskSoftnessReadOnly", "Read-only in Play Mode.", pk::MUTED); }
        if let Some(frame) = self.state.canvas_controls.frame.borrow().as_ref() {
            let info = crate::canvas_clip_gizmos::effective_clip(frame, &self.app.world, self.e);
            if mask.enabled {
                if let Some(rect) = info {
                    let [x0, y0] = rect.min;
                    let [x1, y1] = rect.max;
                    self.caption("Lbl_MaskEffectiveClip", &format!("Clip: [{x0:.1}, {y0:.1}] .. [{x1:.1}, {y1:.1}]\n({:.1} × {:.1})", rect.size().x, rect.size().y), pk::TEXT);
                } else { self.caption("Lbl_MaskEffectiveClip", "Zero Clip Area: All descendants are clipped and unclickable.", AMBER); }
            } else { self.caption("Lbl_MaskEffectiveClip", "Mask disabled", pk::MUTED); }
        }
        if self.app.world.get::<me_scene::UiImage>(self.e).is_some_and(|image| image.clip_children) {
            self.caption("Lbl_MaskImageClip", "Intersects with UiImage.clip_children rect.", pk::IC_CANVAS);
        }
        if crate::canvas_clip_gizmos::rotated_ancestor(&self.app.world, self.e) {
            self.caption("Lbl_MaskRotated", "Rotated ancestor detected: clipping uses canvas-space AABB.", pk::IC_CANVAS);
        }
    }

    pub(crate) fn scroll_positions(&mut self, norm: [Option<f32>; 2], clamped: bool) {
        let blocked = if self.state.is_paused { [Some("Paused"); 2] } else { actions::scroll::blocked(self.state, &self.app.world) };
        let stacked = self.narrow() || blocked.iter().any(Option::is_some);
        let row = self.row("ScrollNorm", "Normalized Position", 24.0, stacked);
        for (i, id) in NORM.into_iter().enumerate() {
            let target = if stacked && i == 1 { self.row("ScrollNormY", "", 24.0, false) } else { row };
            let current = norm[i].map(|n| format!("{n:.2}"));
            let display = if self.state.numeric_field.as_deref() == Some(id) { None } else { current.as_deref() };
            self.field_box(target, id, ["X", "Y"][i], display, blocked[i], 24.0);
        }
        if clamped && !self.narrow() && blocked.iter().any(Option::is_none) {
            let sliders = self.row("ScrollNormSliders", "", 20.0, false);
            for i in 0..2 {
                if blocked[i].is_some() { continue; }
                let id = format!("Slider_CanvasScrollNorm{i}");
                if let Some(value) = norm[i] { widgets::slider_bar(self.tree, sliders, &id, value, 0.0, 1.0); }
                else { widgets::slider_rail(self.tree, sliders, &id); }
            }
        }
        if blocked[1].is_none() {
            let row = self.row("ScrollJump", "", 24.0, false);
            for (id, label) in [("Btn_ScrollJumpTop", "Top"), ("Btn_ScrollJumpCenter", if self.narrow() { "Ctr" } else { "Center" }), ("Btn_ScrollJumpBottom", if self.narrow() { "Btm" } else { "Bottom" })] { self.button(row, id, label, true); }
        }
    }

    fn scroll(&mut self, scroll: &ScrollRect) {
        let viewport = self.slot(SLOTS[0], "Viewport", false, false);
        let content = self.slot(SLOTS[1], "Content", false, false);
        if crate::canvas_layout_actions::content_fit::setup_target(&self.app.world, self.e).is_some() {
            let id = crate::canvas_layout_actions::content_fit::SETUP;
            let caption = if self.width < 260.0 { "+ Setup Vertical Auto-Fit" } else { "+ Setup Vertical Auto-Fit on Content" };
            crate::canvas_layout_ui::content_fit::shortcut(self.tree, self.state, self.body, id, caption);
        }
        if let Err(error) = viewport {
            let reason = Slot::ScrollViewport.binding(&self.app.world, self.e).and_then(|b| b.resolve(&self.app.world))
                .and_then(|target| actions::validate(&self.app.world, self.e, Slot::ScrollViewport, target).err());
            self.caption("Lbl_InvalidScrollViewport", &format!("Invalid Viewport: {}", reason.map_or_else(|| actions::issue(error), str::to_owned)), RED);
            self.buttons(&[("Btn_ScrollUseSelfViewport", "Use Self as Viewport")]);
        }
        if let Err(error) = content {
            if let Error::Unassigned = error {
                self.caption("Lbl_ScrollContentUnassigned", "Content is unassigned. Assign or create a child RectTransform to enable scrolling.", AMBER);
            } else if matches!(error, Error::InvalidTarget) {
                self.caption("Lbl_InvalidScrollContent", "Content must be a strict descendant of effective Viewport.", RED);
            }
            let mut buttons = vec![];
            if matches!(error, Error::Unassigned | Error::Missing(_)) || matches!(viewport, Err(Error::Missing(_))) { buttons.push(("Btn_ScrollCreateContent", "Create Content Child")); }
            if actions::first_content(&self.app.world, self.e).is_some() { buttons.push(("Btn_ScrollBindFirstChild", "Bind First Child")); }
            if matches!(error, Error::InvalidTarget) && actions::reparent_target(&self.app.world, self.e).is_some() { buttons.push(("Btn_ScrollReparentContent", "Reparent Under Viewport")); }
            if matches!(error, Error::Missing(_) | Error::InvalidTarget) { buttons.push(("Btn_ScrollClearMissing", "Clear")); }
            self.buttons(&buttons);
        }
        let row = self.row("Chk_ScrollAxes", "", 24.0, false);
        self.check(row, CHECKS[2], "Horizontal", scroll.horizontal);
        self.check(row, CHECKS[3], "Vertical", scroll.vertical);
        if !scroll.horizontal && !scroll.vertical { self.caption("Lbl_ScrollAxesDisabled", "Both axes disabled: pointer drag & wheel ignored.", pk::MUTED); }
        let row = self.row("Drop_ScrollMovementType", "Movement Type", 24.0, self.narrow());
        let mode_idx = match scroll.movement_type {
            ScrollMovementType::Clamped => 0,
            ScrollMovementType::Unrestricted => 1,
            ScrollMovementType::Elastic => 2,
        };
        self.picker(row, "Drop_ScrollMovementType", mode_idx);
        if scroll.movement_type == ScrollMovementType::Elastic {
            self.field("Input_ScrollElasticity", "Elasticity");
        }
        let inertia_row = self.row("Chk_ScrollInertia", "", 24.0, false);
        self.check(inertia_row, "Chk_ScrollInertia", "Inertia", scroll.inertia);
        if scroll.inertia {
            self.field("Input_ScrollDecelerationRate", "Deceleration Rate");
        }
        self.field("Input_ScrollSensitivity", "Scroll Sensitivity");
        self.field("Input_ScrollDragThreshold", "Drag Threshold (px)");
        let geometry = self.state.canvas_controls.frame.borrow().as_ref().and_then(|frame| Geometry::measure(frame, &self.app.world, self.e));
        let status = self.app.world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|runtime| runtime.scroll_status(&self.app.world, self.e));
        let overflow = status.map(|status| status.overflow).or_else(|| geometry.as_ref().map(|g| g.math([true; 2], scroll.movement_type).overflow().to_array())).unwrap_or_default();
        let norm = status.map_or(scroll.normalized_position, |status| status.normalized_position);
        self.scroll_positions(norm.map(Some), scroll.movement_type == ScrollMovementType::Clamped);
        if let Some(status) = status {
            let [vw, vh] = status.viewport_size;
            let [cw, ch] = status.content_size;
            let [dx, dy] = status.overflow;
            let [left, top] = status.offset;
            let [nx, ny] = status.normalized_position;
            let fit = if status.fitted { " [Fit]" } else { "" };
            self.caption("Lbl_ScrollMetrics", &format!("VP: {vw:.0}×{vh:.0} | Content: {cw:.0}×{ch:.0}{fit} | Δ: ({dx:.0}, {dy:.0}) | Offset: ({left:.0}, {top:.0}) · Norm: ({nx:.2}, {ny:.2})"), pk::MUTED);
        } else if let Some(g) = geometry {
            let [v, c] = [g.view.size(), g.bounds.size()];
            let sep = if self.narrow() { "\n" } else { " · " };
            self.caption("Lbl_ScrollMetrics", &format!("Viewport: {:.0}×{:.0}{sep}Content: {:.0}×{:.0}{sep}Overflow: X {:.0}, Y {:.0}", v.x, v.y, c.x, c.y, overflow[0], overflow[1]), pk::MUTED);
        }
    }

    fn input(&mut self, input: &UiInputField) {
        let row = self.row("InputState", "", 24.0, false);
        self.check(row, CHECKS[4], "Interactable", input.interactable);
        self.check(row, CHECKS[5], "Read Only", input.read_only);
        let count = crate::inspector_2d::text_edit::initial_value(self.state, self.e, input).chars().count();
        let limit = input.character_limit;
        let quota = if limit == 0 { "∞".into() } else { limit.to_string() };
        let row = self.row("InputTextCaption", "", 22.0, false);
        self.tree.set_style(row, UiStyle { pad: Some([7.0, 0.0, 4.0, 0.0]), fill_color: pk::PRESSED, ..self.tree.get(row).unwrap().style });
        let label = kit::text_grow(self.tree, "InputField::TextLabel", "Text", 12.0, pk::HI, FontKind::SansSemibold);
        let counter = kit::text(self.tree, "Lbl_InputCharCounter", &format!("chars: {count} / {quota}"), 11.0, pk::MUTED, FontKind::Mono, Some(90.0));
        self.tree.add_child(row, label);
        self.tree.add_child(row, counter);
        let password = input.content_type == InputContentType::Password;
        let shown = self.state.canvas_controls.show_password == Some(self.e);
        if password { self.button(row, "Btn_InputShowPassword", if shown { "Hide" } else { "Show" }, false); }
        let height = if input.line_type == InputLineType::SingleLine { 24.0 } else { (input.text.lines().count().max(2).min(5) as f32 + 0.5) * 16.0 };
        let row = self.row("Input_FieldInitialText", "", height, false);
        crate::inspector_2d::text_edit::field(self.tree, self.state, self.body, row, self.e, &input.text, Some(actions::text_options(input)), height);
        if self.narrow() {
            let row = self.row("InputConstraints", "", 42.0, false);
            let limit = appearance::constraint_column(self.tree, row, "Char Limit", 2.0);
            self.field_box(limit, "Input_FieldCharLimit", "", None, None, 24.0);
            let line = appearance::constraint_column(self.tree, row, "Line Type", 3.0);
            self.picker(line, "Drop_FieldLineType", input.line_type as usize);
        } else {
            self.field("Input_FieldCharLimit", "Character Limit");
            let row = self.row("Drop_FieldLineType", "Line Type", 24.0, false);
            self.picker(row, "Drop_FieldLineType", input.line_type as usize);
        }
        if limit > 0 && count > limit as usize {
            self.caption("Lbl_InputOverLimit", &format!("Current text ({count} chars) exceeds limit ({limit})."), AMBER);
            self.buttons(&[("Btn_InputApplyLimit", &format!("Truncate to {limit} Chars"))]);
        }
        if input.line_type == InputLineType::SingleLine && input.text.contains(['\n', '\r']) {
            self.caption("Lbl_InputLineBreaks", "Current text contains line breaks.", AMBER);
            self.buttons(&[("Btn_InputReplaceNewlines", "Replace Line Breaks")]);
        }
        let row = self.row("Drop_FieldContentType", "Content Type", 24.0, self.narrow());
        self.picker(row, "Drop_FieldContentType", input.content_type as usize);
        let text = self.slot(SLOTS[2], "Text Component", false, false);
        let placeholder = self.slot(SLOTS[3], "Placeholder", true, false);
        crate::localization_ui::placeholder(self.tree, self.app, self.state, self.body, self.e);
        if let Err(error) = text {
            self.caption("Lbl_InputTextMissing", "Text target is missing; input text cannot be displayed.", if matches!(error, Error::Unassigned) { AMBER } else { RED });
            if actions::candidates(&self.app.world, self.e, Slot::InputText).is_empty() {
                self.buttons(&[("Btn_InputCreateTextSubtree", "Create Text Area & Text")]);
            } else { self.buttons(&[("Btn_InputAutoBindText", "Auto-Bind Child UiText")]); }
        }
        if placeholder.is_err() { self.buttons(&[("Btn_InputCreatePlaceholder", "Create Placeholder")]); }
        if [text, placeholder].into_iter().filter_map(Result::ok).any(|e| e != self.e && self.app.world.get::<UiText>(e).is_some_and(|text| text.raycast_target)) {
            self.caption("Lbl_InputChildRaycast", "Child UiText has raycast_target enabled.", pk::IC_CANVAS);
            self.buttons(&[("Btn_InputFixChildRaycast", "Disable Child Raycast")]);
        }
        crate::inspector_2d::canvas_form::heading(self.tree, self.body, "InputColorTitle", "State Colors");
        let hint = if self.app.world.get::<me_scene::UiImage>(self.e).is_some() {
            "State colors multiply the Image tint. Hover and press shade Normal."
        } else {
            "Add an Image to this object to display the background colors."
        };
        self.caption("Lbl_InputStateTint", hint, pk::MUTED);
        for (id, title, color) in [("Color_InputNormal", "Normal Color", input.normal_color), ("Color_InputFocused", "Focused Color", input.focused_color), ("Color_InputDisabled", "Disabled Color", input.disabled_color)] {
            let row = self.row(id, title, 24.0, self.narrow());
            let btn = color_swatch_btn(self.tree, self.state, id, color);
            self.tree.add_child(row, btn);
        }
        crate::inspector_2d::canvas_form::heading(self.tree, self.body, "InputEditStyleTitle", "Text Editing");
        let edit_style = input.effective_edit_style();
        for (id, title, color) in [
            ("Color_InputCaret", "Caret Color", edit_style.caret_color),
            ("Color_InputSelection", "Selection Color", edit_style.selection_color),
        ] {
            let row = self.row(id, title, 24.0, self.narrow());
            let swatch = color_swatch_btn(self.tree, self.state, id, color);
            self.tree.add_child(row, swatch);
        }
        self.field("Input_FieldCaretWidth", "Caret Width (px)");
        self.field("Input_FieldBlinkInterval", "Blink Interval (ms)");
        self.caption("Lbl_InputBlinkInterval", "Use 1-5 px. Set the interval to 0 for a steady caret.", pk::MUTED);
        crate::inspector_2d::canvas_form::heading(self.tree, self.body, "InputEventTitle", "Events");
        let history = self.app.world.get_resource::<me_ui_bridge::CanvasRuntime>().filter(|_| self.state.is_playing).map(|runtime| runtime.input_history(&self.app.world, self.e));
        for (id, title, key, event, recent) in [
            ("List_InputOnValueChanged", "On Value Changed", "Changed", &input.on_value_changed, history.as_ref().map(|h| (h.value_changed, &h.last_changed))),
            ("List_InputOnSubmit", "On Submit", "Submit", &input.on_submit, history.as_ref().map(|h| (h.submitted, &h.last_submitted))),
            ("List_InputOnEndEdit", "On End Edit", "EndEdit", &input.on_end_edit, history.as_ref().map(|h| (h.end_edit, &h.last_end_edit))),
        ] {
            let mut form = self.event_form(id, title);
            let row = form.row(id, "", 24.0, false);
            form.picker(row, id, match event { InputTextBinding::None => 0, InputTextBinding::SyncText { .. } => 1, InputTextBinding::ScriptCallback { .. } => 2 });
            match event {
                InputTextBinding::None => {},
                InputTextBinding::SyncText { target_name, .. } => {
                    form.field(&format!("Input_InputEvent{key}_Target"), "Target Text Name");
                    if let Err(issue) = InputTextBinding::sync_target(&form.app.world, target_name) {
                        form.caption(&format!("{id}::TargetIssue"), issue, AMBER);
                    }
                    form.field(&format!("Input_InputEvent{key}_Prefix"), "Prefix");
                }
                InputTextBinding::ScriptCallback { fn_name } => {
                    form.field(&format!("Input_InputEvent{key}_Function"), "JS Function");
                    if fn_name.trim().is_empty() { form.caption(&format!("{id}::FunctionIssue"), "Enter a global JS function name.", AMBER); }
                }
            }
            if key == "EndEdit" && !matches!(event, InputTextBinding::None) {
                form.caption("Lbl_InputEndEdit", "Runs on blur, after submit, or after Escape restores the original value.", pk::MUTED);
            }
            if let Some((count, last)) = recent {
                let last = if password && !shown && last.is_some() { "••••" } else { last.as_deref().unwrap_or("—") };
                form.caption(&format!("{id}::History"), &format!("Triggered: {count} · Last: {last}"), pk::MUTED);
            }
        }
    }
}

pub(crate) fn middle_ellipsis(text: &str, width: f32) -> String {
    let measure = |value: &str| kit::measure(value, 11.0, FontKind::Sans);
    if measure(text) <= width { return text.into(); }
    let chars: Vec<_> = text.chars().collect();
    for right in (1..chars.len()).rev() {
        let tail: String = chars[chars.len() - right..].iter().collect();
        if measure(&format!("…{tail}")) > width { continue; }
        for left in (0..(chars.len() - right).min(right / 2 + 1)).rev() {
            let head: String = chars[..left].iter().collect();
            let short = format!("{head}…{tail}");
            if measure(&short) <= width { return short; }
        }
    }
    "…".into()
}

#[cfg(test)]
mod scroll_elastic_tests {
    use super::*;

    #[test]
    fn scroll_inspector_shows_elasticity_inertia_and_deceleration_rate() {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let e = app.world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            me_scene::RectTransform::default(),
            ScrollRect {
                movement_type: ScrollMovementType::Elastic,
                elasticity: 0.25,
                inertia: true,
                deceleration_rate: 0.2,
                ..Default::default()
            },
        )).id();
        state.select_entity(Some(e), &app);
        let mut tree = UiTree::new();
        let parent = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
        build(&mut tree, &app, &state, parent, e);
        assert!(tree.iter().any(|(_, n)| n.name == "Input_ScrollElasticity"));
        assert!(tree.iter().any(|(_, n)| n.name == "Chk_ScrollInertia"));
        assert!(tree.iter().any(|(_, n)| n.name == "Input_ScrollDecelerationRate"));

        // Turning off Inertia hides Deceleration Rate; Clamped hides Elasticity.
        let mut sr = *app.world.get::<ScrollRect>(e).unwrap();
        sr.movement_type = ScrollMovementType::Clamped;
        sr.inertia = false;
        *app.world.get_mut::<ScrollRect>(e).unwrap() = sr;
        let mut tree2 = UiTree::new();
        let parent2 = tree2.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
        build(&mut tree2, &app, &state, parent2, e);
        assert!(!tree2.iter().any(|(_, n)| n.name == "Input_ScrollElasticity"));
        assert!(tree2.iter().any(|(_, n)| n.name == "Chk_ScrollInertia"));
        assert!(!tree2.iter().any(|(_, n)| n.name == "Input_ScrollDecelerationRate"));
    }
}
