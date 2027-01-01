use crate::{insp_widgets as widgets, kit, state::{EditorState, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::spline_shape_2d::{MIN_OPEN_SPLINE_CONTROL_POINTS, SplineEndCapMode2D, SplineShapeError, SplineTangentMode, prepare_spline_shape_2d};
use me_ecs::Entity;
use me_render::{EdgeUvMode, SpriteShape2D, SpriteShapeColliderSync};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

#[path = "inspector_sprite_shape_2d/actions.rs"]
pub(crate) mod actions;
#[path = "inspector_sprite_shape_2d/sprites.rs"]
pub(crate) mod sprites;
#[path = "inspector_sprite_shape_2d/fields.rs"]
pub(crate) mod fields;
#[cfg(test)]
#[path = "inspector_sprite_shape_2d/tests.rs"]
mod tests;

pub(crate) const FOLD: &str = "Fold_SpriteShape2D";
pub(crate) const MENU: &str = "CompMenu_SpriteShape2D";
pub(crate) const ENABLE: &str = "Chk_SpriteShapeEnabled";
pub(crate) const EDIT: &str = "Btn_SpriteShapeEditSpline";
pub(crate) const POINT: &str = "Pick_ShapePoint";
pub(crate) const LAYER: &str = "ShapeSortingLayerPickBtn";
pub(crate) const LIGHT: &str = "Pick_ShapeLightMode";
pub(crate) const UV_MODE: &str = "Pick_ShapeEdgeUvMode";
pub(crate) const CLOSED: &str = "Chk_ShapeClosed";
pub(crate) const END_CAP: &str = "Pick_ShapeEndCap";
pub(crate) const COLLIDER_SYNC: &str = "Pick_ShapeColliderSync";
pub(crate) const REBUILD_COLLIDER: &str = "Btn_ShapeRebuildCollider";

const NUMBER_WIDTH: f32 = 68.0;
const AXIS_WIDTH: f32 = 9.0;
const ROW_GAP: f32 = 3.0;
const PAIR_WIDTH: f32 = 2.0 * (NUMBER_WIDTH + AXIS_WIDTH) + 4.0 * ROW_GAP;
const REVERT_SPACE: f32 = crate::inspector_panel::prefab::FIELD_REVERT_WIDTH + 4.0;

struct Form<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    body: UiNodeId,
    inner_width: f32,
    label_width: f32,
    narrow: bool,
    editable: bool,
    error: Option<SplineShapeError>,
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(shape) = app.world.get::<SpriteShape2D>(owner) else { return };
    let open = !state.canvas_fields_folded.contains(FOLD);
    let check = widgets::component_header_checkable(tree, state, parent, FOLD, ENABLE, shape.enabled, Some((ic::SHAPES, pk::IC_IMAGE)), "Sprite Shape 2D", open, MENU);
    let style = tree.get(check).unwrap().style;
    tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..style });
    if !open { return; }
    let width = widgets::inspector_available_width(tree, parent);
    let narrow = width < 230.0;
    let body = widgets::section_body(tree, "Fold_SpriteShape2DBody");
    widgets::compact_inspector_section(tree, body, width);
    let style = tree.get(body).unwrap().style;
    tree.set_style(body, UiStyle { gap: 4.0, ..style });
    tree.add_child(parent, body);
    let [left, _, right, _] = style.padding_sides();
    let inner_width = width - left - right;
    let label_width = crate::inspector_style::label_width(width).min(inner_width - PAIR_WIDTH - REVERT_SPACE).max(80.0);
    let error = actions::diagnose(state, app, owner);
    let vertices = error.is_none().then(|| prepare_spline_shape_2d(&shape.control_points, shape.spline_params()).ok().map(|mesh| mesh.ring.len())).flatten();
    let mut form = Form { tree, state, body, inner_width, label_width, narrow, editable: actions::editable(state, owner), error };
    if let Some(error) = error { form.diagnostic(app, owner, error, shape.control_points.len()); }
    form.heading("ShapeSplineSection", "Spline & Control Point");
    form.spline(app, owner, shape, vertices);
    form.channel(state, app, shape, sprites::Slot::Fill);
    form.channel(state, app, shape, sprites::Slot::Edge);
    form.heading("ShapeColliderSection", "Collider Sync");
    let sync_label = match shape.collider_sync {
        SpriteShapeColliderSync::None => "None",
        SpriteShapeColliderSync::Edge => "Edge",
        SpriteShapeColliderSync::Polygon => "Polygon",
    };
    form.pick(COLLIDER_SYNC, "Collider Sync", sync_label);
    form.number("Input_ShapeSimplifyTol", "Simplify Tolerance", shape.collider_simplify_tolerance);
    let rebuild_row = form.row(body, "ShapeRebuildColliderRow");
    form.button(rebuild_row, REBUILD_COLLIDER, "Rebuild Collider", None, shape.collider_sync != SpriteShapeColliderSync::None, false);
    form.heading("ShapeSortingSection", "Sorting & Lighting");
    form.pick(LAYER, "Sorting Layer", &shape.sorting_layer);
    let row = if label_width + NUMBER_WIDTH + 40.0 + 3.0 * ROW_GAP + REVERT_SPACE > inner_width {
        form.caption("Input_ShapeOrderInLayer::label", "Order in Layer", pk::TEXT);
        form.row(body, "Input_ShapeOrderInLayerRow")
    } else { form.field_row("Input_ShapeOrderInLayer", "Order in Layer") };
    form.number_box(row, "Input_ShapeOrderInLayer", &shape.order_in_layer.to_string());
    form.button(row, "Btn_ShapeOrderDown", "−", Some(20.0), true, false);
    form.button(row, "Btn_ShapeOrderUp", "+", Some(20.0), true, false);
    form.pick(LIGHT, "2D Lighting", if shape.light_mode == me_render::LightMode2D::Lit { "Lit" } else { "Unlit" });
}

impl Form<'_> {
    fn spline(&mut self, app: &App, owner: Entity, shape: &SpriteShape2D, vertices: Option<usize>) {
        let editing = actions::is_editing(self.state, owner);
        let caption = match (editing, self.narrow) {
            (true, true) => "Edit Spline (Esc)", (true, false) => "Editing Spline in Scene 2D (Esc to exit)",
            _ => "Edit Spline",
        };
        let edit_row = self.row(self.body, "ShapeEditSplineRow");
        self.button(edit_row, EDIT, caption, None, true, editing);
        self.buttons("ShapePresets", &[("Btn_ShapePresetSquare", "Square"), ("Btn_ShapePresetOctagon", "Octagon"), ("Btn_ShapePresetArch", "Arch")]);
        let closed_row = self.row(self.body, "ShapeClosedRow");
        self.button(closed_row, CLOSED, if shape.is_closed { "✓ Closed" } else { "□ Closed (Open)" }, None, true, shape.is_closed);
        if !shape.is_closed {
            let cap_label = match shape.end_cap_mode {
                SplineEndCapMode2D::None => "None",
                SplineEndCapMode2D::Square => "Square",
                SplineEndCapMode2D::Bevel => "Bevel",
            };
            self.pick(END_CAP, "End Cap", cap_label);
            self.number("Input_ShapeCapLength", "Cap Length", shape.end_cap_length);
        }
        let min_points = if shape.is_closed { 3 } else { MIN_OPEN_SPLINE_CONTROL_POINTS };
        let count = shape.control_points.len();
        let (summary, color) = match (self.error, vertices) {
            (Some(SplineShapeError::SelfIntersecting { .. }), _) => (format!("{count}/64 pts · Self-Intersecting"), pk::ERR),
            (None, Some(vertices)) if !shape.is_closed => (format!("{count}/64 pts · Open · {vertices}/512 verts"), pk::MUTED),
            (None, Some(vertices)) => (format!("{count}/64 pts · CCW · {vertices}/512 verts"), pk::MUTED),
            _ => (format!("{count}/64 pts · Invalid Contour"), pk::ERR),
        };
        self.caption("ShapeContour", &summary, color);
        self.slider("Input_ShapeDetailTol", "Detail Tol", shape.spline_detail_tolerance);
        let n = shape.control_points.len();
        let row = self.row(self.body, "ShapePointActions");
        let selection = actions::selected_point(self.state, app, owner);
        self.button(row, "Btn_ShapePrevPoint", "‹", Some(20.0), n > 0, false);
        self.button(row, POINT, &selection.map_or("Point ▾".into(), |i| format!("Pt #{i}/{n} ▾")), None, n > 0, false);
        self.button(row, "Btn_ShapeNextPoint", "›", Some(20.0), n > 0, false);
        self.button(row, "Btn_ShapeInsertMidpoint", "+", Some(20.0), selection.is_some() && (min_points..64).contains(&n), false);
        self.button(row, "Btn_ShapeDeletePoint", "×", Some(20.0), selection.is_some() && n > min_points, false);
        let Some(point) = selection.and_then(|i| shape.control_points.get(i)) else { return };
        self.pair("Position", ["Input_ShapePtPosX", "Input_ShapePtPosY"], ["X", "Y"], point.position);
        let row = self.row(self.body, "ShapeTangentMode");
        for ((id, mode, wide), narrow) in actions::MODES.into_iter().zip(["Linear", "Cont.", "Broken"]) {
            self.button(row, id, if self.narrow { narrow } else { wide }, Some(if self.narrow { 56.0 } else { 69.0 }), true, point.mode == mode);
        }
        if point.mode != SplineTangentMode::Linear {
            self.pair(if self.narrow { "Left Tan" } else { "Left Tangent" }, ["Input_ShapeLeftTanX", "Input_ShapeLeftTanY"], ["X", "Y"], point.left_tangent);
            self.pair(if self.narrow { "Right Tan" } else { "Right Tangent" }, ["Input_ShapeRightTanX", "Input_ShapeRightTanY"], ["X", "Y"], point.right_tangent);
        }
        self.slider("Input_ShapePtEdgeScale", "Edge Scale", point.edge_scale);
    }

    fn channel(&mut self, state: &EditorState, app: &App, shape: &SpriteShape2D, slot: sprites::Slot) {
        use sprites::Slot;
        let (title, enabled, color) = match slot { Slot::Fill => ("Fill", shape.fill_enabled, shape.fill_color), Slot::Edge => ("Edge", shape.edge_enabled, shape.edge_color) };
        let ids = slot.ids();
        self.heading(ids.section, title);
        let row = self.row(self.body, ids.tools);
        self.button(row, ids.enabled, &format!("{} {title} Enabled", if enabled { "✓" } else { "□" }), None, true, enabled);
        let reference = slot.get(shape);
        let has_reference = reference != me_scene::InlineSpriteRef::default();
        self.button(row, ids.locate, "⌖", Some(24.0), has_reference, false);
        self.button(row, ids.clear, "×", Some(24.0), has_reference, false);
        let status = sprites::feedback(app, state, slot, &reference);
        let drop = state.canvas_controls.sprite_shape.drop.get().filter(|(target, _)| *target == slot);
        let drop_row = self.row(self.body, ids.drop);
        let picker = self.dropdown(drop_row, ids.pick, &status.label, status.badge, false);
        if let Some(border_color) = drop.map(|(_, valid)| if valid { pk::OK } else { pk::ERR }).or(status.error.as_ref().map(|_| pk::ERR)) {
            self.tree.set_style(picker, UiStyle { border_width: 1.0, border_color, ..self.tree.get(picker).unwrap().style });
        }
        if let Some(message) = status.error {
            let card = self.tree.spawn(ids.broken, WidgetKind::Panel, UiStyle { gap: 3.0, border_color: pk::ERR, border_width: 1.0, pad: Some([4.0; 4]), ..Default::default() });
            self.tree.add_child(self.body, card);
            self.card_detail(card, &format!("{}::detail", ids.broken), &message, pk::ERR);
            self.button(card, ids.rebind, "Rebind Sprite…", None, true, false);
        }
        let row = self.field_row(ids.color, &format!("{title} Color"));
        let swatch = widgets::color_swatch_btn(self.tree, self.state, ids.color, color);
        let [r, g, b, a] = color.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8);
        let hex = if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") };
        let value = kit::text(self.tree, format!("{}::value", ids.color), &hex, 10.0, pk::HI, FontKind::Mono, None);
        self.tree.set_style(swatch, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), height: Some(22.0), ..self.tree.get(swatch).unwrap().style });
        let chip = self.tree.get(swatch).unwrap().children[0];
        self.tree.set_style(chip, UiStyle { width: Some(12.0), height: Some(12.0), flex_grow: 0.0, ..self.tree.get(chip).unwrap().style });
        self.tree.add_child(swatch, value);
        self.tree.add_child(row, swatch);
        match slot {
            Slot::Fill => {
                self.number("Input_ShapeFillPpuScale", "Fill PPU Scale", shape.fill_pixels_per_unit_scale);
                self.pair("Fill UV Offset", ["Input_ShapeFillUvOffX", "Input_ShapeFillUvOffY"], ["U", "V"], shape.fill_uv_offset);
            }
            Slot::Edge => {
                self.slider("Input_ShapeEdgeWidth", "Edge Width", shape.edge_width);
                self.slider("Input_ShapeEdgeOffset", "Edge Offset", shape.edge_offset);
                self.buttons("ShapeEdgeOffsetPresets", &[("Btn_ShapeEdgeIn", "−1 In"), ("Btn_ShapeEdgeMid", "0 Mid"), ("Btn_ShapeEdgeOut", "+1 Out")]);
                self.pick(UV_MODE, "Edge UV Mode", match shape.edge_uv_mode { EdgeUvMode::SeamlessStretch => "Seamless Stretch", EdgeUvMode::ContinuousArcLength => "Continuous Arc Length" });
                self.slider("Input_ShapeMiterLimit", "Miter Limit", shape.miter_limit);
            }
        }
    }

    fn diagnostic(&mut self, app: &App, owner: Entity, error: SplineShapeError, count: usize) {
        let card = self.tree.spawn("ShapeContourDiagnostics", WidgetKind::Panel, UiStyle { gap: 3.0, border_color: pk::ERR, border_width: 1.0, pad: Some([4.0; 4]), ..Default::default() });
        self.tree.add_child(self.body, card);
        let title = match error {
            SplineShapeError::SelfIntersecting { .. } => "Self-Intersecting Spline Contour",
            SplineShapeError::DegenerateContour => "Zero Area Spline Contour",
            SplineShapeError::ControlPointCount(_) => "Invalid Control Point Count",
            SplineShapeError::InvalidTransform => "3D Tilt / Zero XY Scale",
            _ => "Invalid Spline Parameter",
        };
        self.card_label(card, "ShapeContourDiagnostics::title", title, 11.0, pk::ERR, FontKind::SansSemibold);
        if let SplineShapeError::SelfIntersecting { first_segment, second_segment } = error {
            for segment in std::iter::once(first_segment).chain((second_segment != first_segment).then_some(second_segment)) {
                let end = (segment + 1) % count;
                self.card_label(card, &format!("ShapeContourDiagnostics::seg_{segment}"), &format!("Seg #{segment} · Points #{segment} → #{end}"), 10.0, pk::TEXT, FontKind::Sans);
            }
            self.button(card, "Btn_ShapeSelectSegment", &format!("Select Seg #{first_segment}"), None, true, false);
            self.button(card, "Btn_ShapeUntangle", "Untangle Crossing", None, actions::can_untangle(self.state, app, owner), false);
        } else {
            self.card_detail(card, "ShapeContourDiagnostics::detail", &error.to_string(), pk::TEXT);
        }
        if error == SplineShapeError::InvalidTransform {
            self.button(card, "Btn_ShapeFlatten", "Flatten to 2D XY", None, true, false);
            self.button(card, "Btn_ShapeFixZeroScale", "Fix Zero Scale", None, true, false);
            return;
        }
        if count > 64 { self.button(card, "Btn_ShapeTrimPoints", "Trim to 64 Points", None, true, false); }
        if matches!(error, SplineShapeError::NonFiniteValue(_) | SplineShapeError::OutOfRangeParameter(_)) {
            self.button(card, "Btn_ShapeSanitizeParams", "Sanitize Parameters", None, true, false);
        }
        self.button(card, "Btn_ShapeRevertValid", "Revert Last Valid", None, actions::can_revert(self.state, owner), false);
        self.button(card, "Btn_ShapeResetSquare", "Reset 2×2 Square", None, true, false);
    }

    fn row(&mut self, parent: UiNodeId, id: &str) -> UiNodeId {
        let row = kit::row(self.tree, id, 22.0, ROW_GAP, [0.0; 2]);
        self.tree.add_child(parent, row);
        row
    }

    fn field_row(&mut self, id: &str, title: &str) -> UiNodeId {
        let row = self.row(self.body, &format!("{id}Row"));
        let label = kit::text(self.tree, format!("{id}::label"), title, 11.0, pk::TEXT, FontKind::Sans, Some(self.label_width));
        self.tree.add_child(row, label);
        row
    }

    fn heading(&mut self, id: &str, caption: &str) {
        let line = kit::hline(self.tree, format!("{id}::line"));
        self.tree.add_child(self.body, line);
        self.caption(id, caption, pk::HI);
    }

    fn caption(&mut self, id: &str, value: &str, color: [f32; 4]) {
        self.card_label(self.body, id, value, 11.0, color, FontKind::Sans);
    }

    fn card_label(&mut self, parent: UiNodeId, id: &str, value: &str, size: f32, color: [f32; 4], font: FontKind) {
        let label = kit::text(self.tree, id, value, size, color, font, None);
        self.tree.set_style(label, UiStyle { width: None, ..self.tree.get(label).unwrap().style });
        self.tree.add_child(parent, label);
    }

    fn card_detail(&mut self, parent: UiNodeId, id: &str, message: &str, color: [f32; 4]) {
        let [left, _, right, _] = self.tree.get(parent).unwrap().style.padding_sides();
        let width = self.inner_width - left - right - 2.0;
        for (index, line) in message.lines().enumerate() {
            let name = if index == 0 { id.to_owned() } else { format!("{id}::{index}") };
            crate::canvas_binding_ui::wrapped_label_size(self.tree, parent, &name, line, color, width, 10.0);
        }
    }

    fn button(&mut self, row: UiNodeId, id: &str, caption: &str, width: Option<f32>, enabled: bool, selected: bool) -> UiNodeId {
        let enabled = enabled && self.editable;
        let stretch = width.is_none() && self.tree.get(row).unwrap().style.direction == FlexDir::Row;
        let node = self.tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: enabled && self.state.hovered == id, pressed: false }, UiStyle {
            direction: FlexDir::Row, width: if stretch { Some(0.0) } else { width }, height: Some(22.0), flex_grow: if stretch { 1.0 } else { 0.0 }, flex_shrink: 0.0, align_items: Some(Align::Center),
            justify: Some(Align::Center), corner_radius: 3.0, fill_color: if selected { pk::SEL } else if enabled && self.state.hovered == id { pk::HOVER } else { pk::INPUT },
            ..Default::default()
        });
        let label = kit::text(self.tree, format!("{id}::lbl"), caption, 11.0, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans, None);
        self.tree.set_style(label, UiStyle { flex_shrink: 2.0, ..self.tree.get(label).unwrap().style });
        self.tree.add_child(node, label);
        self.tree.add_child(row, node);
        node
    }

    fn buttons(&mut self, id: &str, buttons: &[(&str, &str)]) {
        let row = self.row(self.body, id);
        for &(id, text) in buttons { self.button(row, id, text, None, true, false); }
    }

    fn pick(&mut self, id: &str, title: &str, value: &str) {
        self.caption(&format!("{id}::title"), title, pk::TEXT);
        let row = self.row(self.body, &format!("{id}Row"));
        self.dropdown(row, id, value, "", self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id));
    }

    fn dropdown(&mut self, row: UiNodeId, id: &str, value: &str, source: &str, selected: bool) -> UiNodeId {
        let source_width = if source.is_empty() { 0.0 } else { kit::measure(source, 10.0, FontKind::Sans) + 6.0 };
        let caption = crate::inspector_canvas_controls::middle_ellipsis(&format!("{value} ▾"), self.inner_width - source_width - REVERT_SPACE - 2.0);
        let picker = self.button(row, id, &caption, None, true, selected);
        self.tree.get_mut(picker).unwrap().accessible_label = Some(value.into());
        if !source.is_empty() {
            let badge = kit::text(self.tree, format!("{id}::source"), source, 10.0, if source == "Atlas" { pk::IC_CANVAS } else { pk::WARN }, FontKind::Sans, None);
            self.tree.set_style(picker, UiStyle { gap: 4.0, ..self.tree.get(picker).unwrap().style });
            self.tree.add_child(picker, badge);
        }
        picker
    }

    fn number_box(&mut self, row: UiNodeId, id: &str, value: &str) {
        let active = self.state.focused_input == FocusedInput::InspectorCanvas && self.state.numeric_field.as_deref() == Some(id);
        let node = widgets::field_box(self.tree, id, self.editable && self.state.hovered == id);
        let invalid = active && !fields::valid(id, &self.state.numeric_draft) || fields::matches_error(id, self.error);
        let style = self.tree.get(node).unwrap().style;
        self.tree.set_style(node, UiStyle {
            width: Some(NUMBER_WIDTH), flex_grow: 0.0, flex_shrink: 0.0, height: Some(22.0),
            border_color: if invalid { pk::ERR } else if active { pk::PINK } else { style.border_color }, ..style
        });
        let text = if active {
            self.tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: self.state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: self.state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, height: Some(22.0), font_size: 11.0, text_color: pk::HI, ..Default::default() })
        } else { kit::text_grow(self.tree, format!("{id}::value"), value, 11.0, pk::HI, FontKind::Mono) };
        self.tree.add_child(node, text);
        self.tree.add_child(row, node);
    }

    fn number(&mut self, id: &str, title: &str, value: f32) {
        let row = self.field_row(id, title);
        self.number_box(row, id, &format!("{value:.3}"));
    }

    fn pair(&mut self, title: &str, ids: [&str; 2], axes: [&str; 2], values: [f32; 2]) {
        if self.narrow || self.label_width + PAIR_WIDTH + REVERT_SPACE > self.inner_width {
            for i in 0..2 { self.number(ids[i], &format!("{title} {}", axes[i]), values[i]); }
        } else {
            let row = self.field_row(ids[0], title);
            for i in 0..2 {
                let axis = kit::text(self.tree, format!("{}::axis", ids[i]), axes[i], 10.0, pk::IC_CANVAS, FontKind::Sans, Some(AXIS_WIDTH));
                self.tree.add_child(row, axis);
                self.number_box(row, ids[i], &format!("{:.3}", values[i]));
            }
        }
    }

    fn slider(&mut self, field: &'static str, title: &str, value: f32) {
        let (id, min, max) = fields::slider_for_field(field).unwrap();
        let row = self.field_row(field, title);
        let slider_row = if self.narrow { self.row(self.body, &format!("{id}Row")) } else { row };
        let track = self.tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: self.state.hovered == id, pressed: false }, UiStyle {
            flex_grow: 1.0, width: Some(0.0), height: Some(20.0), justify: Some(Align::Center), ..Default::default()
        });
        crate::inspector_style::slider_parts(self.tree, track, id, (value - min) / (max - min), pk::PINK, true);
        self.tree.add_child(slider_row, track);
        self.number_box(row, field, &format!("{value:.3}"));
    }
}
