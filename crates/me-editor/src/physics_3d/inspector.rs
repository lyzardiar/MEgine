use super::{SENSOR, actions::{AXES, DIRECTIONS, Field, LOCKS, capsule, shape_kind}, mask_popover};
use crate::insp_widgets::{component_header_checkable, field_box, picker_field, section_body};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_physics::{BodyKind, Collider3D, PhysicsEvents3D, PhysicsWorld3D, RigidBody3D};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const WARN: [f32; 4] = [0.99, 0.73, 0.31, 1.0];

pub(super) struct Form<'a> {
    pub(super) app: &'a App,
    pub(super) state: &'a EditorState,
    pub(super) entity: Option<Entity>,
    pub(super) width: f32,
}

impl Form<'_> {
    pub(super) fn message(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
        let group = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 1.0, corner_radius: 0.0, ..Default::default() });
        let mut line = String::new();
        let mut i = 0;
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if !line.is_empty() && kit::measure(&next, 11.0, FontKind::Sans) > self.width - 22.0 {
                let label = kit::text(tree, format!("{id}::{i}"), &line, 11.0, color, FontKind::Sans, None);
                tree.add_child(group, label);
                line = word.into(); i += 1;
            } else { line = next; }
        }
        let label = kit::text(tree, format!("{id}::{i}"), &line, 11.0, color, FontKind::Sans, None);
        tree.add_child(group, label);
        tree.add_child(parent, group);
    }

    pub(super) fn mode(&self, tree: &mut UiTree, parent: UiNodeId) {
        self.message(tree, parent, "Phys3dAuthorLock", "Read-only while playing", pk::MUTED);
        if self.state.is_paused { self.message(tree, parent, "Phys3dPaused", "Paused · Step advances 1 fixed tick", pk::MUTED); }
    }

    pub(super) fn section(&self, tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
        let section = section_body(tree, id);
        crate::insp_widgets::compact_inspector_section(tree, section, self.width);
        tree.add_child(parent, section);
        section
    }

    pub(super) fn row(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, force_top: bool) -> UiNodeId {
        let label_width = if self.entity.is_some() { crate::inspector_style::label_width(self.width) } else { self.width * 0.38 };
        let top = force_top || self.width < 260.0 || self.width < 300.0 && self.entity.is_none() || kit::measure(title, 11.5, FontKind::Sans) + 1.0 > label_width;
        let row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
        let label = kit::text(tree, format!("{id}::label"), title, 11.5, pk::TEXT, FontKind::Sans, (!top).then_some(label_width));
        if top { tree.add_child(parent, label); } else { tree.add_child(row, label); }
        tree.add_child(parent, row);
        row
    }

    pub(super) fn number(&self, tree: &mut UiTree, parent: UiNodeId, field: Field, title: &str) {
        let Some((values, enabled)) = field.read(&self.app.world, self.entity) else { return; };
        let ids = field.ids();
        let grouped = ids.len() == 3;
        let stacked = grouped && (self.width < 220.0 || field == Field::Gravity && self.width < 260.0);
        let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
        let tight = self.entity.is_some() && grouped && self.width - left - right - crate::inspector_style::label_width(self.width) < 3.0 * 54.0 + 12.0;
        let mut row = self.row(tree, parent, ids[0], title, stacked || tight);
        let draft = self.state.physics_3d_ui.draft.as_ref().filter(|draft| draft.entity == self.entity && draft.field == field);
        for (axis, &id) in ids.iter().enumerate() {
            if stacked && axis > 0 {
                row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
                tree.add_child(parent, row);
            }
            let editable = self.editable(enabled[axis]);
            let focused = editable && self.state.focused_input == FocusedInput::InspectorCanvas && self.state.numeric_field.as_deref() == Some(id);
            let invalid = field.validate(values[axis]).is_err() || draft.is_some_and(|draft| draft.error.is_some_and(|(i, _)| i == axis));
            let control = field_box(tree, id, editable && self.state.hovered == id);
            let style = tree.get(control).unwrap().style;
            tree.set_style(control, UiStyle { gap: 2.0, pad: Some([3.0, 0.0, 3.0, 0.0]), border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color }, ..style });
            if !editable { make_readonly(tree, control); }
            if grouped {
                let label = kit::text(tree, format!("{id}::axis"), AXES[axis], 10.5, if editable { [pk::AXIS_X, pk::AXIS_Y, pk::AXIS_Z][axis] } else { pk::MUTED }, FontKind::SansSemibold, Some(10.0));
                tree.add_child(control, label);
            }
            let value = if focused {
                tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: self.state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: self.state.ime_preedit.clone() },
                    UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 11.0, ..Default::default() })
            } else {
                let text = draft.map_or_else(|| values[axis].to_string(), |draft| draft.text[axis].clone());
                kit::text_grow(tree, format!("{id}::value"), &text, 11.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans)
            };
            tree.add_child(control, value);
            tree.add_child(row, control);
        }
        if let Some((_, error)) = draft.and_then(|draft| draft.error) { self.message(tree, parent, &format!("{}::error", ids[0]), error, pk::ERR); }
        let mut fallback = false;
        for (axis, &id) in ids.iter().enumerate() {
            if let Some(value) = field.fallback(axis, values[axis]) {
                fallback |= enabled[axis];
                let axis_label = if grouped { format!("{} · ", AXES[axis]) } else { String::new() };
                self.message(tree, parent, &format!("{id}::fallback"), &format!("{axis_label}Runtime uses fallback {value} · enter a finite number to repair"), WARN);
            }
        }
        if fallback && self.editable(true) { self.button(tree, parent, &format!("Btn_Phys3dFallback_{}", ids[0]), "Apply Fallback", true); }
    }

    fn editable(&self, allowed: bool) -> bool { allowed && !self.state.is_playing }

    pub(super) fn button(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, allowed: bool) -> UiNodeId {
        let editable = self.editable(allowed);
        let button = kit::text_btn(tree, self.state, id, None, title, false, 24.0, true, false, if editable { pk::TEXT } else { pk::MUTED });
        if !editable { make_readonly(tree, button); }
        tree.add_child(parent, button);
        button
    }

    fn picker(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, value: &str, allowed: bool, menu: OpenMenu) {
        let row = self.row(tree, parent, id, title, false);
        let editable = self.editable(allowed);
        let pick = picker_field(tree, self.state, id, None, value, editable && self.state.open_menu == menu);
        if !editable { make_readonly(tree, pick); }
        tree.add_child(row, pick);
    }

    fn check(&self, tree: &mut UiTree, row: UiNodeId, id: &str, title: &str, checked: bool, allowed: bool) {
        let group = kit::row(tree, id, 22.0, 3.0, [0.0; 2]);
        let style = tree.get(group).unwrap().style;
        tree.set_style(group, UiStyle { width: Some(if title.is_empty() { 22.0 } else { 34.0 }), flex_grow: 0.0, corner_radius: 0.0, ..style });
        if self.editable(allowed) { tree.get_mut(group).unwrap().kind = WidgetKind::Button { label: String::new(), hovered: false, pressed: false }; }
        let checkbox = crate::insp_widgets::checkbox_control(tree, &format!("{id}::check"), checked, self.editable(allowed));
        tree.add_child(group, checkbox);
        if !title.is_empty() {
            let axis = kit::text(tree, format!("{id}::axis"), title, 11.0, pk::MUTED, FontKind::Sans, Some(13.0));
            tree.add_child(group, axis);
        }
        tree.add_child(row, group);
    }

    pub(super) fn toggle(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, checked: bool, allowed: bool) {
        let measured = kit::measure(title, 11.5, FontKind::Sans).ceil() + 2.0;
        let row = if self.entity.is_some() && measured + 26.0 <= self.width - 30.0 {
            let row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
            let width = crate::inspector_style::label_width(self.width).max(measured);
            let label = kit::text(tree, format!("{id}::label"), title, 11.5, if self.editable(allowed) { pk::TEXT } else { pk::MUTED }, FontKind::Sans, Some(width));
            tree.add_child(row, label);
            tree.add_child(parent, row);
            row
        } else { self.row(tree, parent, id, title, false) };
        self.check(tree, row, id, "", checked, allowed);
    }
}

pub(crate) fn make_readonly(tree: &mut UiTree, id: UiNodeId) {
    let well = {
        let node = tree.get(id).unwrap();
        let well_name = format!("{}::well", node.name);
        node.children.iter().copied().find(|&child| tree.get(child).is_some_and(|n| n.name == well_name))
    };
    let node = tree.get_mut(id).unwrap();
    node.kind = WidgetKind::Panel;
    if let Some(well_id) = well {
        let well_node = tree.get_mut(well_id).unwrap();
        well_node.style.fill_color = pk::INPUT;
        well_node.style.border_color = pk::INPUT_BORDER;
    } else {
        node.style.fill_color = pk::INPUT;
        node.style.border_color = pk::INPUT_BORDER;
    }
}

pub(crate) fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    if !super::has_physics(&app.world, entity) { return; }
    let form = Form { app, state, entity: Some(entity), width };
    if state.is_playing { form.mode(tree, parent); }
    let body = app.world.get::<RigidBody3D>(entity);
    let collider = app.world.get::<Collider3D>(entity);
    if let Some(body) = body { build_body(tree, &form, parent, body); }
    if let Some(collider) = collider { build_collider(tree, &form, parent, entity, collider, body); }
    super::joints::build(tree, &form, parent, entity);
    super::advanced::build_controller(tree, app, state, parent, width);
    if state.is_playing { telemetry(tree, &form, parent, entity); }
}

fn header(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, check: &str, title: &str, menu: &str, enabled: bool, open: bool, sensor: bool) {
    let cb = component_header_checkable(tree, form.state, parent, id, check, enabled, None, title, open, menu);
    let head = tree.get(cb).unwrap().parent.unwrap();
    let menu_node = *tree.get(head).unwrap().children.last().unwrap();
    if !form.editable(true) { crate::insp_widgets::disable_checkbox(tree, cb); make_readonly(tree, menu_node); }
    if sensor {
        let compact = form.width < 260.0;
        let badge = tree.spawn("Badge_Col3dSensor", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), height: Some(17.0),
            width: Some(if compact { 49.0 } else { 94.0 }), flex_shrink: 0.0, padding: 2.0, corner_radius: 8.0, border_width: 1.0, hit_test_transparent: true, border_color: SENSOR, fill_color: [SENSOR[0], SENSOR[1], SENSOR[2], 0.12], ..Default::default() });
        let label = kit::text(tree, "Badge_Col3dSensor::label", if compact { "[Sensor]" } else { "[Sensor · Trigger]" }, 10.0, SENSOR, FontKind::SansSemibold, None);
        tree.add_child(badge, label);
        tree.add_child(head, badge);
        let children = &mut tree.get_mut(head).unwrap().children;
        let last = children.len() - 1;
        children.swap(last - 1, last);
    }
}

fn build_body(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, rb: &RigidBody3D) {
    let open = !form.state.fold_rigidbody;
    header(tree, form, parent, "Fold_RigidBody", "Chk_Rb3dEnabled", "Rigidbody 3D", "CompMenu_RigidBody", rb.enabled, open, false);
    if !open { return; }
    let panel = form.section(tree, parent, "InspRbBody");
    let kind = match rb.kind { BodyKind::Fixed => "Static (Fixed)", BodyKind::Dynamic => "Dynamic", BodyKind::KinematicPosition => "Kinematic" };
    form.picker(tree, panel, "RbKindPickBtn", "Body Type", kind, rb.enabled, OpenMenu::BodyKindPick);
    for (field, title) in [(Field::GravityScale, "Gravity Scale"), (Field::LinDamp, "Linear Damping"), (Field::AngDamp, "Angular Damping")] { form.number(tree, panel, field, title); }
    let target = rb.kind == BodyKind::KinematicPosition;
    form.number(tree, panel, Field::LinVel, if target { "Target Velocity" } else { "Initial Velocity" });
    if target { form.message(tree, panel, "Rb3dTargetHelp", "External Transform edit overrides velocity on that tick", pk::MUTED); }
    form.number(tree, panel, Field::AngVel, if target { "Target Angular Vel" } else { "Initial Angular Velocity" });
    if target && rb.lock_rotation.contains(&true) { form.message(tree, panel, "Rb3dLockedVelocity", "Locked axes hold their target angular velocity", pk::MUTED); }
    let lock = form.row(tree, panel, "Rb3dLockRotation", "Lock Rotation", false);
    for (axis, id) in LOCKS.into_iter().enumerate() { form.check(tree, lock, id, AXES[axis], rb.lock_rotation[axis], rb.enabled && rb.kind != BodyKind::Fixed); }
    form.toggle(tree, panel, "Chk_Rb3dCcd", "Continuous Detection", rb.ccd_enabled, rb.enabled && rb.kind == BodyKind::Dynamic);
    if form.state.hovered == "Chk_Rb3dCcd" { form.message(tree, panel, "Rb3dCcdHelp", "Prevents fast-moving dynamic bodies from tunnelling", pk::MUTED); }
    form.toggle(tree, panel, "Chk_Rb3dAllowSleep", "Allow Sleep", rb.can_sleep, rb.enabled);
}

fn build_collider(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, col: &Collider3D, body: Option<&RigidBody3D>) {
    let open = !form.state.fold_collider;
    header(tree, form, parent, "Fold_Collider", "Chk_Col3dEnabled", "Collider 3D", "CompMenu_Collider", col.enabled, open, col.is_sensor);
    if !open { return; }
    let panel = form.section(tree, parent, "InspColBody");
    if !EditorState::is_entity_active(form.app, entity) { form.message(tree, panel, "Lbl_Col3dAttachMode", "Inactive in Hierarchy", WARN); }
    else if !body.is_some_and(|body| body.enabled) { form.message(tree, panel, "Lbl_Col3dAttachMode", "Standalone static collider", pk::MUTED); }
    let layer = super::raw_layer(&form.app.world, entity);
    if layer > 31 {
        form.message(tree, panel, "Card_Phys3dInvalidLayer", &format!("SceneLayer {layer} exceeds 0..31, runtime clamps to Layer 31 (0x80000000)."), WARN);
        if form.editable(true) { form.button(tree, panel, "Btn_Phys3dClampLayer31", "Clamp Entity to Layer 31", true); }
    }
    let kind = super::advanced::geometry::shape(form.app, entity).unwrap_or_else(|| shape_kind(col.shape));
    let advanced = kind >= 3;
    form.picker(tree, panel, "ColShapePickBtn", "Shape", super::advanced::geometry::SHAPES[kind].1, col.enabled, OpenMenu::ColliderShapePick);
    if advanced {
        super::advanced::geometry::build(tree, form, panel);
        if col.enabled && EditorState::is_entity_active(form.app, entity)
            && let Err(error) = me_physics::effective_collider_geometry_3d_result(&form.app.world, entity) {
            form.message(tree, panel, "Card_Phys3dInvalidGeometry", &error.to_string(), pk::ERR);
        }
    }
    match (!advanced).then(|| geometry_issue(form.app, entity, col)).flatten() {
        Some("InvalidColliderShape3D") => {
            form.message(tree, panel, "Card_Phys3dInvalidShape", "Invalid shape · correct highlighted dimensions (min 0.0001)", pk::ERR);
            if form.editable(col.enabled) { form.button(tree, panel, "Btn_Col3dResetShape", "Reset Shape Dimensions", true); }
        }
        Some(_) => {
            form.message(tree, panel, "Card_Phys3dDegenerate", "Collider paused · effective world scale has near-zero axis", WARN);
            if super::settings::scaled_ancestor(form.app, entity).is_some() { form.button(tree, panel, "Btn_Phys3dSelectScaledAncestor", "Select Scaled Ancestor", true); }
        }
        None => {}
    }
    if !advanced && let Some((axis, _, _)) = capsule(col.shape) {
        let row = form.row(tree, panel, "Seg_Col3dCapsuleAxis", "Direction", false);
        tree.get_mut(row).unwrap().name = "Seg_Col3dCapsuleAxis".into();
        for (i, id) in DIRECTIONS.into_iter().enumerate() {
            let button = kit::text_btn(tree, form.state, id, None, AXES[i], false, 24.0, true, axis == i, pk::TEXT);
            if !form.editable(col.enabled) { make_readonly(tree, button); }
            tree.add_child(row, button);
        }
    }
    if !advanced {
        for (field, title) in [(Field::Half, "Half Extents"), (Field::Radius, "Radius"), (Field::HalfHeight, "Segment Half Length")] { form.number(tree, panel, field, title); }
    }
    form.number(tree, panel, Field::Offset, "Offset");
    form.toggle(tree, panel, "ColTriggerToggle", "Is Trigger", col.is_sensor, col.enabled);
    if col.is_sensor { form.message(tree, panel, "Lbl_Col3dSensor", "Sensor · overlap TriggerEvent3D only (no contact impulse)", SENSOR); }
    form.picker(tree, panel, "Col3dMaskBtn", "Collision Mask", &mask_popover::summary(col.collision_mask), col.enabled, OpenMenu::Physics3dLayers);
    if col.collision_mask == 0 {
        form.message(tree, panel, "Lbl_Col3dMaskZero", &format!("Mask is Nothing: ignores all collisions & triggers (raycasts against Layer {} still hit).", layer.min(31)), pk::MUTED);
        if form.editable(col.enabled) { form.button(tree, panel, "Btn_Col3dMaskResetAll", "Reset to Everything", true); }
    } else if col.enabled && let Some(other) = mask_popover::conflicts(form.app, entity, col.collision_mask).next() {
        form.message(tree, panel, "Lbl_Col3dLayerConflict", &format!("One-way mask conflict on Layer {other}: colliders exclude Layer {}, so pairs will pass through.", layer.min(31)), WARN);
        if layer < 32 && form.editable(true) { form.button(tree, panel, "Btn_Phys3dReciprocateMask", &format!("Allow Layer {layer} on Layer {other} Colliders"), true); }
    }
    let surface = form.state.canvas_fields_folded.contains("Fold_Phys3dSurface");
    crate::insp_widgets::section_fold(tree, form.state, panel, "Fold_Phys3dSurface", "Surface", surface);
    if surface {
        super::material::build(tree, form, panel, entity, col);
        super::material::build_combine(tree, form, panel, entity, col);
        if col.is_sensor { form.message(tree, panel, "Lbl_Col3dSurfaceLock", "Surface contact response disabled on Sensor", pk::MUTED); }
        for (field, title) in [(Field::Friction, "Friction"), (Field::Bounce, "Bounciness"), (Field::Density, "Density")] { form.number(tree, panel, field, title); }
    }
}

pub(super) fn geometry_issue(app: &App, entity: Entity, collider: &Collider3D) -> Option<&'static str> {
    if super::advanced::geometry::has_any(app, &[entity]) {
        return (collider.enabled && EditorState::is_entity_active(app, entity) && me_physics::effective_collider_geometry_3d_result(&app.world, entity).is_err()).then_some("InvalidColliderGeometry3D");
    }
    let invalid = [Field::Half, Field::Radius, Field::HalfHeight].into_iter().any(|field| {
        field.read(&app.world, Some(entity)).is_some_and(|(values, _)| values[..field.ids().len()].iter().any(|&value| field.validate(value).is_err()))
    });
    if invalid { return Some("InvalidColliderShape3D"); }
    if !collider.enabled || !EditorState::is_entity_active(app, entity) { return None; }
    super::projection::effective_outline(app, entity, collider, false).is_none().then_some("DegenerateColliderScale3D")
}

fn telemetry(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let runtime = form.app.world.get_resource::<PhysicsWorld3D>();
    let body = runtime.and_then(|world| world.rigid_body_set.get(world.body_handle(entity)?));
    let (contacts, overlaps) = runtime.map_or((0, 0), |runtime| runtime.interaction_counts(entity));
    let events = form.app.world.get_resource::<PhysicsEvents3D>().map_or(0, |events| events.triggers.iter().filter(|event| event.sensor == entity || event.other == entity).count());
    let kind = match body {
        Some(body) if body.is_dynamic() => "Dynamic",
        Some(body) if body.is_fixed() => "Fixed",
        Some(_) => "Kinematic",
        None if runtime.and_then(|world| world.collider_handle(entity)).is_some() => "Static collider",
        None => "Inactive",
    };
    let panel = form.section(tree, parent, "Phys3dRuntimeTelemetry");
    form.message(tree, panel, "Phys3dRuntimeTelemetry::body", &format!("Body: {kind}"), pk::TEXT);
    if let Some(body) = body.filter(|body| !body.is_fixed()) {
        for (id, label, value, units) in [
            ("Phys3dRuntimeTelemetry::linear", "Linear velocity", body.linvel(), "m/s"),
            ("Phys3dRuntimeTelemetry::angular", "Angular velocity", body.angvel(), "rad/s"),
        ] {
            let [x, y, z] = value.to_array();
            form.message(tree, panel, id, &format!("{label}: [{x:.3}, {y:.3}, {z:.3}] {units}"), pk::TEXT);
        }
        if body.is_dynamic() {
            let activation = if body.is_sleeping() { "Sleeping" } else { "Awake" };
            form.message(tree, panel, "Phys3dRuntimeTelemetry::mass", &format!("Mass: {:.3} kg · {activation}", body.mass()), pk::TEXT);
        }
    }
    form.message(tree, panel, "Phys3dRuntimeTelemetry::contacts", &format!("Active Contacts / Overlaps: {contacts} / {overlaps}"), pk::TEXT);
    form.message(tree, panel, "Phys3dRuntimeTelemetry::events", &format!("Recent Trigger Events: {events}"), pk::MUTED);
}
