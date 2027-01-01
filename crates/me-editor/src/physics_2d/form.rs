//! Physics fields in the existing compact Inspector and Project Settings.

use super::{Field, SENSOR, SOLID, collider_issue};
use crate::insp_widgets::{checkbox_control, component_header_checkable, field_box, picker_field, section_body};
use crate::inspector_2d::label;
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsWorld2D, RigidBody2D};
use me_physics::polygon2d::MAX_POLYGON_VERTICES;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) struct Form<'a> {
    pub(super) app: &'a App,
    pub(super) state: &'a EditorState,
    pub(super) entity: Option<Entity>,
    pub(super) width: f32,
}

impl Form<'_> {
    pub(super) fn message(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
        let padding = tree.get(parent).and_then(|node| node.style.pad).map_or(0.0, |[left, _, right, _]| left + right);
        let width = self.width - (padding + 2.0).max(22.0);
        let line_id = |index| if index == 0 && (id.starts_with("P2Relative") || id.ends_with("::lbl")) { id.to_owned() } else { format!("{id}::{index}") };
        let mut line = String::new();
        let mut index = 0;
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.into() } else { format!("{line} {word}") };
            if !line.is_empty() && kit::measure(&next, 11.0, FontKind::Sans) > width {
                label(tree, parent, &line_id(index), &line, color);
                index += 1;
                line = word.into();
            } else { line = next; }
        }
        label(tree, parent, &line_id(index), &line, color);
    }

    pub(super) fn section(&self, tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
        let section = section_body(tree, id);
        crate::insp_widgets::compact_inspector_section(tree, section, self.width);
        tree.add_child(parent, section);
        section
    }

    pub(super) fn row(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str) -> UiNodeId {
        self.row_tinted(tree, parent, id, title, pk::TEXT)
    }

    pub(super) fn row_tinted(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, color: [f32; 4]) -> UiNodeId {
        let caption_width = if self.width < 300.0 { 100.0 } else { crate::inspector_style::label_width(self.width).min(126.0) };
        let narrow = self.width < 260.0 || self.width < 300.0 && matches!(id, "P2AreaForceMaskRow" | "P2SurfaceEffectorMaskRow" | "P2BuoyancyMaskRow")
            || kit::measure(title, 11.5, FontKind::Sans) + 1.0 > caption_width;
        if narrow {
            let title_id = format!("{id}::title");
            if title.ends_with("(Auto-derived)") { self.message(tree, parent, &title_id, title, color); }
            else { label(tree, parent, &title_id, title, color); }
        }
        let row = kit::row(tree, id, 24.0, 5.0, [0.0; 2]);
        if !narrow {
            let caption = kit::text(tree, format!("{id}::title"), title, 11.5, color, FontKind::Sans, Some(caption_width));
            tree.add_child(row, caption);
        }
        tree.add_child(parent, row);
        row
    }

    fn constant_force_row(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str) -> (UiNodeId, f32) {
        let width = self.width - 16.0;
        let stacked = width < 280.0;
        let row = kit::row(tree, id, 24.0, 8.0, [0.0; 2]);
        if stacked { label(tree, parent, &format!("{id}::title"), title, pk::TEXT); }
        else {
            let caption = kit::text(tree, format!("{id}::title"), title, 11.5, pk::TEXT, FontKind::Sans, Some(112.0));
            tree.add_child(row, caption);
        }
        tree.add_child(parent, row);
        (row, if stacked { width } else { width - 120.0 })
    }

    pub(super) fn number(&self, tree: &mut UiTree, parent: UiNodeId, field: Field, title: &str) {
        self.number_with_row(tree, parent, field, title, None);
    }

    pub(super) fn number_with_row(&self, tree: &mut UiTree, parent: UiNodeId, field: Field, title: &str, existing: Option<UiNodeId>) {
        let data = if let Field::Relative(number) = field && self.state.is_playing {
            self.entity.and_then(|entity| super::relative::authored_joint(self.state, &self.app.world, entity)).map(|joint| (number.values(joint), false))
        } else if let Field::Joint(kind, number) = field && self.state.is_playing {
            self.entity.and_then(|entity| number.read(&self.app.world, entity, kind, true))
        } else { field.read(&self.app.world, self.entity) };
        let Some((values, allowed)) = data else { return };
        let buoyancy = matches!(field, Field::Buoyancy(_));
        let editable = allowed && if field.is_tile_collider() || field.material_surface_field() { self.entity.is_some_and(|entity| super::tile_collider::editable(self.state, entity)) }
            else if buoyancy { self.entity.is_some_and(|entity| super::buoyancy_effector::editable(self.state, entity)) }
            else { !self.state.is_playing || field == Field::SurfaceSpeed };
        let group = if field == Field::OneWayPenetration { "P2OneWayPenRow".into() } else if matches!(field, Field::Joint(..)) { format!("{}::row", field.key(0)) } else { format!("P2{}Row", field.name()) };
        let relative = matches!(field, Field::Relative(_));
        let constant_force = field.is_constant_force();
        let (row, input_width) = if let Some(row) = existing { (row, 0.0) }
            else if field == Field::OneWayPenetration { (super::one_way_form::penetration_row(tree, self, parent, &group, editable), 0.0) }
            else if super::one_way::is_field(field) { (self.row_tinted(tree, parent, &group, title, if editable { pk::TEXT } else { pk::MUTED }), 0.0) }
            else if constant_force { self.constant_force_row(tree, parent, &group, title) }
            else if relative { (super::relative_form::row(tree, self, parent, &group, title), 0.0) }
            else { (self.row(tree, parent, &group, title), 0.0) };
        let draft = self.state.physics_ui.draft.as_ref().filter(|d| d.field == field && d.entity == self.entity);
        for (axis, value) in values.into_iter().enumerate().take(field.count()) {
            let mut row = row;
            if axis == 1 && !constant_force && self.width < if relative { 280.0 } else { 220.0 } {
                row = kit::row(tree, if matches!(field, Field::Joint(..)) { format!("{group}::Y") } else { format!("{group}Y") }, 24.0, 5.0, [0.0; 2]);
                tree.add_child(parent, row);
            }
            if relative && field.count() == 2 && self.width >= 280.0 {
                let pair = kit::row(tree, format!("{group}::pair{axis}"), 24.0, 4.0, [0.0; 2]);
                tree.set_style(pair, UiStyle { width: Some(0.0), flex_grow: 1.0, ..tree.get(pair).unwrap().style });
                tree.add_child(row, pair);
                row = pair;
            }
            if field.count() == 2 && !constant_force {
                let axis = kit::text(tree, format!("{group}::axis{axis}"), ["X", "Y"][axis], 11.0, if editable { [pk::AXIS_X, pk::AXIS_Y][axis] } else { pk::MUTED }, FontKind::SansSemibold, Some(12.0));
                tree.add_child(row, axis);
            }
            let key = field.key(axis);
            let id = if editable { format!("CanvasEdit_{key}") } else if super::one_way::is_field(field) { format!("CanvasEdit_{key}::readonly") } else { format!("P2Readonly::{key}") };
            let button = field_box(tree, &id, editable && self.state.hovered == id);
            if constant_force || buoyancy {
                let accessible = if field.count() == 2 { format!("{title} {}", ["X", "Y"][axis]) } else { title.into() };
                tree.get_mut(button).unwrap().accessible_label = Some(accessible);
            }
            let focused = editable && self.state.focused_input == FocusedInput::InspectorCanvas && self.state.numeric_field.as_deref() == Some(&key);
            let invalid = draft.is_some_and(|d| d.error.is_some_and(|(i, _)| i == axis))
                || (matches!(field, Field::Extents | Field::Radius | Field::HalfLength | Field::Joint(..)) && field.validate(&value.to_string()).is_err());
            let style = tree.get(button).unwrap().style;
            let composite = matches!(field, Field::CompositeFriction | Field::CompositeRestitution);
            let read_only = !editable && (super::one_way::is_field(field) || relative || constant_force || buoyancy || composite || field.material_surface_field() || matches!(field, Field::AreaDirection | Field::AreaForce));
            if focused || invalid || read_only || relative || constant_force || buoyancy {
                tree.set_style(button, UiStyle { border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color }, hit_test_transparent: read_only, clip_children: relative || constant_force || buoyancy || style.clip_children, ..style });
            }
            if constant_force && field.count() == 2 {
                let axis = kit::text(tree, format!("{group}::axis{axis}"), ["X", "Y"][axis], 11.0, pk::MUTED, FontKind::Sans, Some(10.0));
                tree.add_child(button, axis);
            }
            let value = if focused {
                let numeric = self.state.numeric_draft.as_str();
                let shown = if constant_force {
                    let available = if field.count() == 2 { (input_width - 8.0) * 0.5 - 30.0 } else { input_width - 14.0 };
                    visible_numeric_suffix(numeric, available - kit::measure(&self.state.ime_preedit, 12.0, FontKind::Sans))
                } else if buoyancy {
                    let available = self.width - if self.width >= 300.0 { 177.0 } else if self.width >= 260.0 { 139.0 } else { 30.0 };
                    visible_numeric_suffix(numeric, available - kit::measure(&self.state.ime_preedit, 12.0, FontKind::Sans))
                } else { numeric };
                tree.spawn(format!("{id}::draft"), WidgetKind::TextInput {
                    value: shown.into(), placeholder: String::new(), focused: true, ime_preedit: self.state.ime_preedit.clone(),
                }, UiStyle { width: (constant_force || buoyancy).then_some(0.0), flex_grow: 1.0, height: Some(24.0), text_color: pk::HI, font_size: 12.0, ..Default::default() })
            } else {
                let text = draft.map_or_else(|| if super::one_way::is_field(field) { super::one_way_form::format_value(field, value) } else if buoyancy { super::buoyancy_effector::number_text(value) } else { value.to_string() }, |d| d.text[axis].clone());
                kit::text_grow(tree, format!("{id}::value"), &text, 12.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans)
            };
            tree.add_child(button, value);
            tree.add_child(row, button);
        }
        if let Some((axis, error)) = draft.and_then(|d| d.error) {
            let error = if constant_force && field.count() == 2 { format!("{}: {error}", ["X", "Y"][axis]) }
                else if relative && field.count() == 2 { format!("{} · {error}", ["X", "Y"][axis]) } else { error.into() };
            self.message(tree, parent, &format!("{group}Error"), &error, pk::ERR);
        } else if let Field::Relative(number) = field
            && let Some((_, _, text, invalid)) = self.state.physics_ui.relative_number_feedback.as_ref().filter(|(entity, n, _, _)| Some(*entity) == self.entity && *n == number) {
            self.message(tree, parent, &format!("{group}Feedback"), text, if *invalid { pk::ERR } else { pk::MUTED });
        } else if let Field::Buoyancy(number) = field
            && let Some((_, _, text, invalid)) = self.state.physics_ui.buoyancy_number_feedback.filter(|(entity, n, _, _)| Some(*entity) == self.entity && *n == number) {
            self.message(tree, parent, &format!("{group}Feedback"), text, if invalid { pk::ERR } else { pk::MUTED });
        } else if let Some(message) = super::one_way_form::fallback_message(field, values) {
            self.message(tree, parent, &format!("{group}Fallback"), &message, pk::WARN);
        } else if !super::one_way::is_field(field) && let Some(effective) = fallback(field, values) {
            self.message(tree, parent, &format!("{group}Fallback"), &format!("Runtime uses {effective} · enter a valid value to repair"), pk::MUTED);
        }
    }

    pub(super) fn picker(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, value: &str, allowed: bool) -> UiNodeId {
        let row = self.row(tree, parent, &format!("{id}Row"), title);
        let button = if allowed && (!self.state.is_playing || id == super::surface_effector::MASK) {
            let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id)
                || super::popup::layer_popup_anchored(self.state, id);
            picker_field(tree, self.state, id, None, value, open)
        } else {
            let field = field_box(tree, &format!("{id}::readonly"), false);
            let label = kit::text_grow(tree, format!("{id}::value"), value, 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(field, label);
            field
        };
        tree.add_child(row, button);
        button
    }

    pub(super) fn toggle(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, value: bool, allowed: bool) {
        let enabled = allowed && !self.state.is_playing;
        let control = if enabled { id.to_owned() } else { format!("{id}::readonly") };
        let joint = super::joints::is_joint_control(id) || super::relative::is_control(id);
        let row_id = if joint { control.clone() } else { format!("{id}Row") };
        let row = kit::row(tree, row_id, 24.0, 4.0, [0.0; 2]);
        if joint && enabled { tree.get_mut(row).unwrap().kind = WidgetKind::Button { label: String::new(), hovered: false, pressed: false }; }
        let check = checkbox_control(tree, &if joint { format!("{id}::check") } else { control }, value, enabled);
        let width = crate::inspector_style::label_width(self.width).min(126.0).max(kit::measure(title, 11.5, FontKind::Sans).ceil() + 2.0);
        let aligned = self.entity.is_some() && width + 24.0 <= self.width - 30.0;
        let label = kit::text(tree, format!("{id}::label"), title, 11.5, if enabled { pk::TEXT } else { pk::MUTED }, FontKind::Sans, aligned.then_some(width));
        for child in if aligned { [label, check] } else { [check, label] } { tree.add_child(row, child); }
        tree.add_child(parent, row);
    }
}

fn visible_numeric_suffix(text: &str, available: f32) -> &str {
    let available = available - kit::measure("|", 12.0, FontKind::Sans);
    let mut start = text.len();
    for (index, _) in text.char_indices().rev() {
        if kit::measure(&text[index..], 12.0, FontKind::Sans) > available { break; }
        start = index;
    }
    &text[start..]
}

fn fallback(field: Field, values: [f32; 2]) -> Option<String> {
    if values[..field.count()].iter().all(|v| field.validate(&v.to_string()).is_ok()) { return None; }
    let v = values[0];
    let text = match field {
        Field::Gravity => {
            let [x, y] = me_physics::PhysicsSettings2D { gravity: values }.effective_gravity().to_array();
            format!("({x}, {y})")
        }
        Field::GravityScale | Field::Density => "1".into(),
        Field::AngularDamping if !v.is_finite() => "0.05".into(),
        Field::TileFriction | Field::Friction | Field::CompositeFriction if !v.is_finite() => "0.5".into(),
        Field::Friction | Field::TileFriction => me_base::physics_material_2d::sanitize_friction_2d(v, 0.5).to_string(),
        Field::Restitution | Field::CompositeRestitution if !v.is_finite() => "0.1".into(),
        Field::TileRestitution if !v.is_finite() => "0".into(),
        Field::TileRestitution | Field::Restitution | Field::CompositeRestitution => v.clamp(0.0, 1.0).to_string(),
        Field::Extents | Field::Radius | Field::HalfLength => return None,
        Field::Joint(kind, number) => number.fallback(kind, v).to_string(),
        Field::Velocity | Field::TileOffset | Field::Offset => {
            let [x, y] = values.map(|v| if v.is_finite() { v } else { 0.0 });
            format!("({x}, {y})")
        }
        _ => "0".into(),
    };
    Some(text)
}

pub(crate) fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let form = Form { app, state, entity: Some(entity), width };
    let collider = app.world.get::<Collider2D>(entity);
    if collider.is_none() { build_sprite_outline(tree, &form, parent, entity, false); }
    if !super::has_physics(&app.world, entity) { return; }
    if state.is_playing {
        if super::surface_effector::get(&app.world, entity).is_some() {
            form.message(tree, parent, "P2SurfaceEffectorPlay", "Surface Effector edits are temporary in Play", pk::MUTED);
        } else {
            form.message(tree, parent, "P2ReadOnly", "Read-only while playing", pk::MUTED);
        }
        if state.is_paused { form.message(tree, parent, "P2PauseHint", "Paused · Step advances one fixed tick", pk::MUTED); }
    }
    let body = app.world.get::<RigidBody2D>(entity);
    if let Some(rb) = body { build_body(tree, &form, parent, rb); }
    super::constant_force::build(tree, &form, parent, entity);
    if let Some(co) = collider { build_collider(tree, &form, parent, entity, co, body); }
    super::tile_collider::build(tree, &form, parent, entity);
    super::composite_form::build(tree, &form, parent, entity);
    super::joints_form::build(tree, &form, parent, entity);
    super::relative_form::build(tree, &form, parent, entity);
    super::area_force::build(tree, &form, parent, entity);
    super::surface_effector::build(tree, &form, parent, entity);
    super::one_way_form::build(tree, &form, parent, entity);
    super::buoyancy_effector::build(tree, &form, parent, entity);
}

fn build_body(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, rb: &RigidBody2D) {
    let state = form.state;
    let open = !state.canvas_fields_folded.contains("P2FoldBody");
    let (enable, menu) = if state.is_playing { ("P2BodyEnabled::readonly", "P2BodyMenu::readonly") } else { ("P2BodyEnabled", "P2BodyMenu") };
    component_header_checkable(tree, state, parent, "P2FoldBody", enable, rb.enabled, Some((ic::PACKAGE, SOLID)), "Rigidbody 2D", open, menu);
    if !open { return; }
    let section = form.section(tree, parent, "P2BodySection");
    let (kind, velocity, angular) = match rb.kind {
        BodyKind::Fixed => ("Fixed", "Initial Velocity", "Initial Angular Velocity"),
        BodyKind::Dynamic => ("Dynamic", "Initial Velocity", "Initial Angular Velocity"),
        BodyKind::KinematicPosition => ("Kinematic", "Target Velocity", "Target Angular Velocity"),
    };
    form.picker(tree, section, "P2BodyKind", "Body Type", kind, rb.enabled);
    let editable = super::interpolation::editable(state, form.entity.unwrap(), rb);
    let interpolation = form.picker(tree, section, super::interpolation::PICK, "Interpolation", super::interpolation::label(rb.interpolation), editable);
    if !editable {
        let field = tree.get_mut(interpolation).unwrap();
        field.kind = WidgetKind::Panel;
        field.style.hit_test_transparent = true;
    }
    form.message(tree, section, "P2InterpolationHint", if rb.kind == BodyKind::Fixed { "Applies only to moving bodies" } else { "Interpolate smooths Game motion with a one-fixed-step delay" }, pk::MUTED);
    for (field, label) in [
        (Field::GravityScale, "Gravity Scale"), (Field::LinearDamping, "Linear Damping"), (Field::AngularDamping, "Angular Damping"),
        (Field::Velocity, velocity), (Field::AngularVelocity, angular),
    ] { form.number(tree, section, field, label); }
    form.toggle(tree, section, "P2Lock", "Lock Rotation", rb.lock_rotation, rb.enabled && rb.kind != BodyKind::Fixed);
    form.toggle(tree, section, "P2Ccd", "Continuous Detection", rb.ccd_enabled, rb.enabled && rb.kind == BodyKind::Dynamic);
    form.toggle(tree, section, "P2Sleep", "Allow Sleep", rb.can_sleep, rb.enabled);
}

fn build_collider(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, co: &Collider2D, body: Option<&RigidBody2D>) {
    let state = form.state;
    let open = !state.canvas_fields_folded.contains("P2FoldCollider");
    let (enable, menu) = if state.is_playing { ("P2ColliderEnabled::readonly", "P2ColliderMenu::readonly") } else { ("P2ColliderEnabled", "P2ColliderMenu") };
    component_header_checkable(tree, state, parent, "P2FoldCollider", enable, co.enabled, Some((ic::BOX, if co.is_sensor { SENSOR } else { SOLID })), "Collider 2D", open, menu);
    if !open { return; }
    let section = form.section(tree, parent, "P2ColliderSection");
    let edge = matches!(co.shape, ColliderShape2D::Edge { .. });
    if edge && form.width < 220.0 {
        let style = tree.get(section).unwrap().style;
        tree.set_style(section, UiStyle { pad: Some([12.0, 2.0, 12.0, 8.0]), ..style });
    }
    if body.is_none_or(|b| !b.enabled) { form.message(tree, section, "P2Standalone", "Standalone static collider", pk::MUTED); }
    if !EditorState::is_entity_active(form.app, entity) { form.message(tree, section, "P2Inactive", "Inactive in Hierarchy", pk::MUTED); }
    let shape = match &co.shape { ColliderShape2D::Cuboid { .. } => "Box".into(), ColliderShape2D::Ball { .. } => "Circle".into(),
        ColliderShape2D::Polygon { .. } => "Polygon".into(),
        ColliderShape2D::MultiPolygon { paths } => format!("Polygon ({} paths)", paths.len()),
        ColliderShape2D::Edge { .. } => "Edge".into(),
        ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. } => "Capsule".into() };
    form.picker(tree, section, "P2Shape", "Shape", &shape, co.enabled);
    if matches!(co.shape, ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. } | ColliderShape2D::Edge { .. }) {
        build_vertex_tools(tree, form, section, entity, edge);
    } else if let Some((_, message)) = collider_issue(form.app, entity, co) {
        form.message(tree, section, "P2ColliderIssue", message, pk::ERR);
    }
    build_sprite_outline(tree, form, section, entity, true);
    form.number(tree, section, Field::Extents, "Half Extents");
    form.number(tree, section, Field::Radius, "Radius");
    if let ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. } = co.shape {
        form.picker(tree, section, "P2Direction", "Direction", if matches!(co.shape, ColliderShape2D::CapsuleX { .. }) { "X" } else { "Y" }, co.enabled);
        form.number(tree, section, Field::HalfLength, "Segment Half Length");
    }
    form.number(tree, section, Field::Offset, "Offset");
    form.toggle(tree, section, "P2Trigger", "Is Trigger", co.is_sensor, co.enabled);
    if co.is_sensor { form.message(tree, section, "P2TriggerHint", "Sensor · overlap events only", pk::MUTED); }
    let mask = super::popup::mask_label(co.collision_mask);
    form.picker(tree, section, "P2Mask", "Collision Mask", &mask, co.enabled);
    let surface = !state.canvas_fields_folded.contains("P2FoldSurface");
    crate::insp_widgets::group_header(tree, state, section, "P2FoldSurface", None, "Surface", surface, None);
    if surface {
        super::material::build(tree, form, section, entity, false);
        for (field, title) in [(Field::Friction, "Friction"), (Field::Restitution, "Bounciness"), (Field::Density, "Density")] {
            form.number(tree, section, field, title);
        }
    }
}

fn build_sprite_outline(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, replacing: bool) {
    let Some(sprite) = form.app.world.get::<me_render::SpriteRenderer>(entity) else { return; };
    let state = form.state;
    let blocked = super::sprite_outline::blocked(state, &form.app.world, entity, sprite);
    let title = if replacing { "Replace from Sprite" } else { "Add Sprite Outline" };
    let id = if blocked.is_some() { "P2SpriteOutline::readonly" } else { super::sprite_outline::COMMAND };
    let color = if blocked.is_some() { pk::MUTED } else { pk::TEXT };
    let button = kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, color);
    if blocked.is_some() {
        let style = tree.get(button).unwrap().style;
        tree.set_style(button, UiStyle { fill_color: pk::INPUT, hit_test_transparent: true, ..style });
    }
    tree.add_child(parent, button);
    if let Some(message) = blocked {
        form.message(tree, parent, "P2SpriteOutlineHint", message, pk::MUTED);
    } else if let Some((_, message)) = state.physics_ui.sprite_outline_error.as_ref().filter(|(owner, _)| *owner == entity) {
        form.message(tree, parent, "P2SpriteOutlineError", message, pk::ERR);
    }
}

fn build_vertex_tools(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, open: bool) {
    let state = form.state;
    let Some(status) = crate::polygon_vertices::inspector_status(state, form.app, entity) else { return; };
    let title = if status.active { "Editing Vertices" } else { "Edit Vertices" };
    let id = if status.can_toggle { "P2EditVertices" } else { "P2EditVertices::readonly" };
    let row = kit::row(tree, "P2PolygonTools", 24.0, 6.0, [0.0; 2]);
    tree.add_child(parent, row);
    let button = kit::text_btn(tree, state, id, None, title, false, 24.0, true, status.active, if status.can_toggle { pk::TEXT } else { pk::MUTED });
    if !status.can_toggle {
        let style = tree.get(button).unwrap().style;
        tree.set_style(button, UiStyle { fill_color: pk::INPUT, hit_test_transparent: true, ..style });
    }
    tree.add_child(row, button);
    let prefix = if open { "Vertices " } else { "" };
    let count = format!("{prefix}{} / {MAX_POLYGON_VERTICES}", status.vertex_count);
    label(tree, if form.width < 220.0 { parent } else { row }, "P2PolygonCount", &count, pk::MUTED);

    if !open {
        let path_row = kit::row(tree, "P2PolygonPaths", 24.0, 4.0, [0.0; 2]);
        tree.add_child(parent, path_row);
        let nav_ok = status.path_count > 1;
        for (id, text, enabled) in [
            ("P2PrevPath", "Prev Path", nav_ok),
            ("P2NextPath", "Next Path", nav_ok),
        ] {
            let btn_id = if enabled { id.to_owned() } else { format!("{id}::readonly") };
            let btn = kit::text_btn(tree, state, &btn_id, None, text, false, 22.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
            if !enabled {
                let style = tree.get(btn).unwrap().style;
                tree.set_style(btn, UiStyle { fill_color: pk::INPUT, hit_test_transparent: true, ..style });
            }
            tree.add_child(path_row, btn);
        }
        label(tree, path_row, "P2PathCount", &format!("{}/{}", status.active_path + 1, status.path_count), pk::MUTED);

        let mod_row = kit::row(tree, "P2PolygonPathActions", 24.0, 4.0, [0.0; 2]);
        tree.add_child(parent, mod_row);
        for (id, text, enabled) in [
            ("P2AddPath", "+ Add Path", status.can_add_path),
            ("P2RemovePath", "- Remove Path", status.can_remove_path),
        ] {
            let btn_id = if enabled { id.to_owned() } else { format!("{id}::readonly") };
            let btn = kit::text_btn(tree, state, &btn_id, None, text, false, 22.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
            if !enabled {
                let style = tree.get(btn).unwrap().style;
                tree.set_style(btn, UiStyle { fill_color: pk::INPUT, hit_test_transparent: true, ..style });
            }
            tree.add_child(mod_row, btn);
        }
    }

    let del_id = if status.can_delete_vertex { "P2DeleteVertex" } else { "P2DeleteVertex::readonly" };
    let del_btn = kit::text_btn(tree, state, del_id, None, "- Delete Selected Vertex", false, 22.0, true, false, if status.can_delete_vertex { pk::TEXT } else { pk::MUTED });
    if !status.can_delete_vertex {
        let style = tree.get(del_btn).unwrap().style;
        tree.set_style(del_btn, UiStyle { fill_color: pk::INPUT, hit_test_transparent: true, ..style });
    }
    tree.add_child(parent, del_btn);

    for (index, message) in status.messages.iter().enumerate() {
        let color = if message.starts_with('!') { pk::ERR } else { pk::MUTED };
        form.message(tree, parent, &format!("P2PolygonStatus::{index}"), message, color);
    }
}

pub(crate) fn build_settings(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, width: f32) {
    let form = Form { app, state, entity: None, width };
    let heading = kit::text(tree, "SettingsPhysics2DTitle", "Physics 2D (Rapier)", 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(parent, heading);
    form.number(tree, parent, Field::Gravity, "Gravity");
    let row = kit::row(tree, "P2GravityButtons", 26.0, 6.0, [0.0; 2]);
    tree.add_child(parent, row);
    for (i, (id, title)) in [("P2ResetEarth", "Reset Earth"), ("P2ZeroGravity", "Zero-G")].into_iter().enumerate() {
        let mut row = row;
        if i == 1 && width < 220.0 {
            row = kit::row(tree, "P2GravityButtonsSecond", 26.0, 6.0, [0.0; 2]);
            tree.add_child(parent, row);
        }
        let key = if state.is_playing { format!("{id}::readonly") } else { id.into() };
        let button = kit::text_btn(tree, state, &key, None, title, false, 24.0, true, false, if state.is_playing { pk::MUTED } else { pk::TEXT });
        tree.add_child(row, button);
    }
    form.message(tree, parent, "P2SettingsSaved", "Saved with the active scene", pk::MUTED);
    let info = if state.is_playing {
        let world = app.world.resource::<PhysicsWorld2D>();
        format!("Runtime · {} rigid bodies · {} colliders · {} active joints", world.rigid_body_count(), world.collider_count(), world.joint_count())
    } else { "Runtime counts available in Play".into() };
    let counts = tree.spawn("P2RuntimeCounts", WidgetKind::Panel, UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    form.message(tree, counts, "P2RuntimeCounts::line", &info, pk::MUTED);
    tree.add_child(parent, counts);
}
