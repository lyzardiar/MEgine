//! Fixed and hinge joint authoring through the normal 3D physics Inspector.

use super::{actions, inspector::{Form, make_readonly}};
use crate::{kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::{EulerRot, Quat, Vec3};
use me_ecs::{Entity, World};
use me_physics::{EffectiveJointGizmo3D, FixedJoint3D, HingeJoint3D, JointKind3D, PhysicsWorld3D, RigidBody3D, RuntimeBodyBinding, effective_joint_gizmo_3d, effective_runtime_joint_gizmo_3d};
use me_scene::{Joint3DEdit, SceneName, SceneOp, scene_record_id};
use me_ui::{FontKind, UiNodeId, UiTree, UiStyle, WidgetKind};

const KINDS: [JointKind3D; 2] = [JointKind3D::Fixed, JointKind3D::Hinge];
const AXES: [&str; 4] = ["X", "Y", "Z", "W"];

#[derive(Default)]
pub(super) struct JointUi {
    pub(super) tool: Option<(Entity, JointKind3D)>,
    pub(super) drag: Option<super::joint_tool::Drag>,
    picker: Option<picker::Picker>,
    draft: Option<(Entity, JointKind3D, String)>,
    error: Option<&'static str>,
    euler: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Joint { Fixed(FixedJoint3D), Hinge(HingeJoint3D) }

macro_rules! joint_field {
    ($joint:expr, $f:ident) => {
        match $joint { Joint::Fixed(j) => j.$f, Joint::Hinge(j) => j.$f }
    };
}
macro_rules! joint_field_mut {
    ($joint:expr, $f:ident) => {
        match $joint { Joint::Fixed(j) => &mut j.$f, Joint::Hinge(j) => &mut j.$f }
    };
}

#[path = "inspector_joints_3d_popup.rs"]
mod picker;

impl Joint {
    pub(super) fn read(world: &World, entity: Entity, kind: JointKind3D) -> Option<Self> {
        match kind { JointKind3D::Fixed => world.get::<FixedJoint3D>(entity).copied().map(Self::Fixed), JointKind3D::Hinge => world.get::<HingeJoint3D>(entity).copied().map(Self::Hinge) }
    }
    pub(super) fn binding(self) -> RuntimeBodyBinding { joint_field!(self, connected_body) }
    pub(super) fn enabled(self) -> bool { joint_field!(self, enabled) }
    pub(super) fn auto(self) -> bool { joint_field!(self, auto_configure_connected_anchor) }
    pub(super) fn anchor(self, b: bool) -> [f32; 3] { if b { joint_field!(self, local_anchor_b) } else { joint_field!(self, local_anchor_a) } }
    pub(super) fn set_anchor(&mut self, b: bool, value: [f32; 3]) {
        if b { *joint_field_mut!(self, local_anchor_b) = value; } else { *joint_field_mut!(self, local_anchor_a) = value; }
    }
    pub(super) fn set(self, world: &mut World, entity: Entity) {
        match self { Self::Fixed(j) => { if let Some(mut old) = world.get_mut::<FixedJoint3D>(entity) { *old = j; } }, Self::Hinge(j) => { if let Some(mut old) = world.get_mut::<HingeJoint3D>(entity) { *old = j; } } }
    }
    fn edit(self) -> Joint3DEdit { match self { Self::Fixed(j) => Joint3DEdit::Fixed(Some(j)), Self::Hinge(j) => Joint3DEdit::Hinge(Some(j)) } }
}

pub(super) fn evaluate(world: &World, entity: Entity, kind: JointKind3D, playing: bool) -> Option<EffectiveJointGizmo3D> {
    if playing { effective_runtime_joint_gizmo_3d(world, entity, kind) } else { effective_joint_gizmo_3d(world, entity, kind) }
}

pub(super) fn commit(app: &mut App, state: &mut EditorState, entity: Entity, edit: Joint3DEdit) {
    actions::commit(state, app, "Edit 3D Joint", SceneOp::EditJoint3D { entity_bits: entity.to_bits(), edit });
}

pub(super) fn commit_joint(app: &mut App, state: &mut EditorState, entity: Entity, old: Joint, next: Joint) {
    if next != old { commit(app, state, entity, next.edit()); }
}

fn prefix(kind: JointKind3D) -> &'static str { if kind == JointKind3D::Fixed { "Fj3d" } else { "Hj3d" } }
fn fold(kind: JointKind3D) -> &'static str { if kind == JointKind3D::Fixed { "Fold_FixedJoint3D" } else { "Fold_HingeJoint3D" } }
fn title(kind: JointKind3D) -> &'static str { if kind == JointKind3D::Fixed { "Fixed Joint 3D" } else { "Hinge Joint 3D" } }
const MENUS: [(&str, JointKind3D, &str); 2] = [
    ("Menu_Fj3d", JointKind3D::Fixed, "Btn_Fj3dRemove"), ("Menu_Hj3d", JointKind3D::Hinge, "Btn_Hj3dRemove"),
];

pub(crate) fn joint_menu_present(anchor: &str, world: &World, owner: Entity) -> bool {
    MENUS.iter().any(|&(menu, kind, _)| anchor == menu && Joint::read(world, owner, kind).is_some())
}

pub(crate) fn joint_menu_anchor_for_action(id: &str) -> Option<&'static str> {
    MENUS.into_iter().find(|&(_, _, remove)| id == remove).map(|(anchor, _, _)| anchor)
}

pub(crate) fn is_joint_menu_anchor(id: &str) -> bool { MENUS.iter().any(|&(anchor, _, _)| id == anchor) }

pub(crate) fn joint_menu_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    let (_, _, remove) = MENUS.into_iter().find(|&(menu, _, _)| menu == anchor)?;
    let reason = crate::inspector_actions::components::menu_blocked(state, app);
    Some(vec![crate::menu_engine::item_ex(remove, None, "Remove Joint", reason, reason.is_empty(), false)])
}

pub(super) fn attachment(name: &str) -> Option<JointKind3D> {
    match name { "AddComp_FixedJoint3D" => Some(JointKind3D::Fixed), "AddComp_HingeJoint3D" => Some(JointKind3D::Hinge), _ => None }
}

fn parse(name: &str) -> Option<(JointKind3D, &str)> {
    let (_, name) = name.split_once('_')?;
    KINDS.into_iter().find_map(|kind| name.strip_prefix(prefix(kind)).map(|tail| (kind, tail)))
}

pub(super) fn focusable(name: &str) -> bool { parse(name).is_some() || KINDS.iter().any(|&kind| fold(kind) == name) }

fn slot_label(world: &World, owner: Entity, binding: RuntimeBodyBinding) -> (String, Option<&'static str>) {
    match binding {
        RuntimeBodyBinding::Unassigned => ("None (Rigidbody 3D)".into(), Some("Assign a Connected Body to activate constraint.")),
        RuntimeBodyBinding::Missing(id) => (format!("✖ Missing (Entity #{id})"), Some("Connected GameObject was deleted · joint removed & host awakened")),
        RuntimeBodyBinding::Entity { entity, stable_id } => {
            let name = world.get::<SceneName>(entity).map_or("GameObject", |name| &name.0);
            if entity == owner { return (format!("✖ Self-Connection ({name})"), Some("Clear Binding or select another body.")); }
            if world.get_entity(entity).is_err() { return slot_label(world, owner, RuntimeBodyBinding::Missing(stable_id)); }
            if world.get::<RigidBody3D>(entity).is_none() { return (format!("⚠ {name} (No Rigidbody 3D)"), Some("Connected body requires Rigidbody 3D")); }
            (format!("{name} · #{stable_id}"), None)
        }
    }
}

pub(super) fn target(binding: RuntimeBodyBinding) -> Option<Entity> { if let RuntimeBodyBinding::Entity { entity, .. } = binding { Some(entity) } else { None } }

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let world = &form.app.world;
    for kind in KINDS {
        let Some(joint) = Joint::read(world, entity, kind) else { continue };
        let id = prefix(kind);
        let folded = form.state.canvas_fields_folded.contains(fold(kind));
        crate::insp_widgets::component_header_checkable(tree, form.state, parent, fold(kind), &format!("Chk_{id}Enabled"), joint.enabled(), None, title(kind), !folded, &format!("Menu_{id}"));
        if folded { continue; }
        let body = form.section(tree, parent, &format!("{id}Fields"));
        form.button(tree, body, &format!("Btn_{id}EditTool"), if form.state.physics_3d_ui.joints.tool == Some((entity, kind)) { "Editing Joint" } else { "Edit Joint" }, joint.enabled());
        let (label, reason) = slot_label(world, entity, joint.binding());
        let pick = form.button(tree, body, &format!("Btn_{id}BodyPick"), "Connected Body ▾", true);
        let style = tree.get(pick).unwrap().style;
        tree.set_style(pick, UiStyle { width: None, ..style });
        form.message(tree, body, &format!("Lbl_{id}Binding"), &label, if reason.is_some() { pk::WARN } else { pk::HI });
        if let Some(reason) = reason { form.message(tree, body, &format!("Lbl_{id}Diagnostic"), reason, pk::WARN); }
        let connected = target(joint.binding());
        form.button(tree, body, &format!("Btn_{id}BodyLocate"), "Locate", connected.is_some_and(|e| world.get_entity(e).is_ok()));
        form.button(tree, body, &format!("Btn_{id}BodyClear"), "Clear Binding", joint.binding() != RuntimeBodyBinding::Unassigned);
        if connected.is_some_and(|e| e != entity && world.get_entity(e).is_ok() && world.get::<RigidBody3D>(e).is_none()) { form.button(tree, body, &format!("Btn_{id}AddTargetRb"), "Add Rigidbody 3D to Target", true); }
        let host_body = world.get::<RigidBody3D>(entity);
        if host_body.is_none() { form.button(tree, body, &format!("Btn_{id}AddHostRb"), "Add Rigidbody 3D", true); }
        form.toggle(tree, body, &format!("Chk_{id}Collide"), "Collide Connected", joint_field!(joint, collide_connected), true);
        form.toggle(tree, body, &format!("Chk_{id}AutoConfig"), "Auto Configure Connected", joint.auto(), true);
        let geometry = evaluate(world, entity, kind, form.state.is_playing);
        vector(tree, form, body, id, "AnchorA", "Local Anchor A (m)", &joint.anchor(false), true);
        vector(tree, form, body, id, "AnchorB", if joint.auto() { "Connected Anchor B (Auto)" } else { "Connected Anchor B (m)" }, &geometry.filter(|_| joint.auto()).map_or(joint.anchor(true), |g| g.local_anchor_b), !joint.auto());
        if let Some(g) = geometry {
            let coords = |p: Vec3| format!("({:.3}, {:.3}, {:.3})", p.x, p.y, p.z);
            form.message(tree, body, &format!("Lbl_{id}WorldAnchorA"), &format!("World Anchor A {} m", coords(g.world_anchor_a)), pk::MUTED);
            let (label, color) = g.world_anchor_b.map_or(("World Anchor B —".into(), pk::MUTED), |b| {
                let gap = g.world_anchor_a.distance(b);
                (format!("World Anchor B {} m · Δ {:.3} m", coords(b), gap), if gap > 0.001 { pk::WARN } else { super::SOLID })
            });
            form.message(tree, body, &format!("Lbl_{id}WorldAnchorB"), &label, color);
        }
        if joint.enabled() && reason.is_none() && let Some(connected) = connected {
            let paused = if host_body.is_none() { Some(("HostMissing", "host requires Rigidbody 3D")) }
                else if !EditorState::is_entity_active(form.app, entity) { Some(("BodyInactive", "host is inactive")) }
                else if !EditorState::is_entity_active(form.app, connected) { Some(("BodyInactive", "connected body is inactive")) }
                else if host_body.is_some_and(|body| !body.enabled) { Some(("BodyInactive", "host Rigidbody 3D disabled")) }
                else if world.get::<RigidBody3D>(connected).is_some_and(|body| !body.enabled) { Some(("BodyInactive", "connected Rigidbody 3D disabled")) }
                else if geometry.is_none_or(|g| g.world_anchor_b.is_none()) { Some(("Degenerate", "invalid pose or effective scale < 0.0001")) }
                else { None };
            if let Some((key, message)) = paused { form.message(tree, body, &format!("Lbl_{id}{key}"), &format!("Joint paused · {message}"), pk::WARN); }
        }
        form.button(tree, body, &format!("Btn_{id}SnapNow"), "Snap B→A", !joint.auto() && geometry.is_some_and(|g| g.world_anchor_b.is_some()));
        match joint {
            Joint::Fixed(j) => {
                let q = geometry.filter(|_| joint.auto()).map_or(j.reference_rotation, |g| g.reference_rotation);
                form.button(tree, body, "Seg_Fj3dRotMode", if form.state.physics_3d_ui.joints.euler { "Euler (°)" } else { "Quaternion XYZW" }, true);
                if form.state.physics_3d_ui.joints.euler { vector(tree, form, body, id, "RefEuler", "Reference Rotation (°)", &euler(q), !joint.auto()); }
                else { vector(tree, form, body, id, "RefQuat", "Reference Rotation", &q, !joint.auto()); }
                form.button(tree, body, "Btn_Fj3dCaptureRot", "Capture Current", !joint.auto() && geometry.is_some_and(|g| g.world_frame_b.is_some()));
            }
            Joint::Hinge(j) => {
                vector(tree, form, body, id, "AxisA", "Local Axis A", &j.local_axis_a, true);
                for axis in &AXES[..3] { form.button(tree, body, &format!("Btn_Hj3dAxisPreset_{axis}"), &format!("+{axis}"), true); }
                vector(tree, form, body, id, "AxisB", "Connected Axis B", &geometry.filter(|_| joint.auto()).map_or(j.local_axis_b, |g| g.local_axis_b), !joint.auto());
                form.button(tree, body, "Btn_Hj3dAlignAxisB", "Align B→A", !joint.auto() && geometry.is_some_and(|g| g.world_axis_b.is_some()));
                if let Some(g) = geometry {
                    let axis = g.world_axis_a;
                    let skew = g.world_axis_b.map_or(String::new(), |b| format!(" · Skew {:.1}°", axis.dot(b).clamp(-1.0, 1.0).acos().to_degrees()));
                    form.message(tree, body, "Lbl_Hj3dWorldAxis", &format!("World Hinge Axis ({:.3}, {:.3}, {:.3}){skew}", axis.x, axis.y, axis.z), pk::MUTED);
                }
                vector(tree, form, body, id, "RefAngle", "Reference Angle (°)", &[j.reference_angle_deg], true);
                form.toggle(tree, body, "Chk_Hj3dUseLimits", "Use Limits", j.use_limits, true);
                if j.use_limits {
                    vector(tree, form, body, id, "LimitMin", "Min Angle (°)", &[j.limits.min_angle_deg], true);
                    vector(tree, form, body, id, "LimitMax", "Max Angle (°)", &[j.limits.max_angle_deg], true);
                    if j.limits.min_angle_deg > j.limits.max_angle_deg {
                        form.message(tree, body, "Lbl_Hj3dBadLimits", "Min > Max: runtime clamps Max to Min", pk::WARN);
                        form.button(tree, body, "Btn_Hj3dSwapLimits", "Swap Min/Max", true);
                    }
                }
                form.toggle(tree, body, "Chk_Hj3dUseMotor", "Use Motor", j.use_motor, true);
                if j.use_motor {
                    vector(tree, form, body, id, "MotorSpeed", "Target Speed (°/s)", &[j.motor.target_speed_deg], true);
                    vector(tree, form, body, id, "MotorTorque", "Max Torque (N·m)", &[j.motor.max_torque], true);
                    if j.motor.max_torque <= 0.0 { form.message(tree, body, "Lbl_Hj3dNoTorque", "0 N·m: motor exerts zero torque", pk::MUTED); }
                }
            }
        }
        if form.state.is_playing {
            let physics = world.get_resource::<PhysicsWorld3D>();
            let active = geometry.is_some_and(|g| g.active);
            let mut line = if active { "Active".to_owned() } else { "Paused".to_owned() };
            if let Some(angle) = physics.and_then(|phys| phys.hinge_angle_deg(entity)).filter(|_| kind == JointKind3D::Hinge) {
                let speed = physics.and_then(|phys| phys.hinge_angular_speed_deg(entity)).unwrap_or(0.0);
                let limit = geometry.and_then(|g| g.limits).map_or("", |limits| if (angle-limits.min_angle_deg).abs() <= 1.0 { " [AT MIN LIMIT]" } else if (angle-limits.max_angle_deg).abs() <= 1.0 { " [AT MAX LIMIT]" } else { "" });
                line.push_str(&format!(" · Angle: {angle:.1}° · ω: {speed:.1}°/s{limit}"));
            }
            form.message(tree, body, if kind == JointKind3D::Hinge { "Lbl_J3dTelemetry" } else { "Lbl_J3dFixedTelemetry" }, &line, pk::MUTED);
        }
    }
}

fn vector(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, prefix: &str, field: &str, title: &str, values: &[f32], enabled: bool) {
    let id = format!("Input_{prefix}{field}");
    let mut row = form.row(tree, parent, &id, title, values.len() > 1 && form.width < 220.0);
    for (i, value) in values.iter().enumerate() {
        let id = if values.len() == 1 { id.clone() } else { format!("{id}_{}", AXES[i]) };
        if i > 0 && form.width < 220.0 {
            row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
            tree.add_child(parent, row);
        }
        let state = form.state;
        let editable = enabled && !state.is_playing;
        let focused = editable && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id.as_str());
        let control = crate::insp_widgets::field_box(tree, &id, editable && state.hovered == id);
        if !editable { make_readonly(tree, control); }
        let style = tree.get(control).unwrap().style;
        if focused || !value.is_finite() { tree.set_style(control, UiStyle { border_color: if focused && state.physics_3d_ui.joints.error.is_none() { pk::PINK } else { pk::ERR }, ..style }); }
        if values.len() > 1 { let axis = kit::text(tree, format!("{id}::axis"), AXES[i], 10.0, pk::MUTED, FontKind::Sans, Some(10.0)); tree.add_child(control, axis); }
        let text = if focused { tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 11.0, ..Default::default() }) }
            else { kit::text_grow(tree, format!("{id}::value"), &value.to_string(), 11.0, pk::HI, FontKind::Sans) };
        tree.add_child(control, text);
        tree.add_child(row, control);
    }
    if form.state.numeric_field.as_deref().is_some_and(|focus| focus.starts_with(&id)) && let Some(error) = form.state.physics_3d_ui.joints.error {
        form.message(tree, parent, &format!("{id}::error"), error, pk::ERR);
    }
}

fn euler(q: [f32; 4]) -> [f32; 3] {
    let q = Quat::from_array(q);
    let (x, y, z) = if q.is_finite() && q.length_squared() > 1e-12 { q.normalize().to_euler(EulerRot::XYZ) } else { (0.0, 0.0, 0.0) };
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

fn axis_field(field: &str) -> (&str, usize) {
    field.rsplit_once('_').and_then(|(f, axis)| AXES.iter().position(|&x| x == axis).map(|i| (f, i))).unwrap_or((field, 0))
}

fn number(joint: &mut Joint, field: &str, change: Option<f32>) -> Option<f32> {
    let (field, axis) = axis_field(field);
    let value = match field {
        "AnchorA" if axis < 3 => &mut joint_field_mut!(joint, local_anchor_a)[axis],
        "AnchorB" if axis < 3 && !joint.auto() => &mut joint_field_mut!(joint, local_anchor_b)[axis],
        _ => match joint {
            Joint::Fixed(j) if !j.auto_configure_connected_anchor && field == "RefQuat" => &mut j.reference_rotation[axis],
            Joint::Fixed(j) if !j.auto_configure_connected_anchor && field == "RefEuler" && axis < 3 => {
                let mut values = euler(j.reference_rotation);
                let prior = values[axis];
                if let Some(value) = change { values[axis] = value; let [x, y, z] = values.map(f32::to_radians); j.reference_rotation = Quat::from_euler(EulerRot::XYZ, x, y, z).to_array(); }
                return Some(prior);
            }
            Joint::Hinge(j) => match field {
                "AxisA" if axis < 3 => &mut j.local_axis_a[axis],
                "AxisB" if axis < 3 && !j.auto_configure_connected_anchor => &mut j.local_axis_b[axis],
                "RefAngle" => &mut j.reference_angle_deg, "LimitMin" if j.use_limits => &mut j.limits.min_angle_deg,
                "LimitMax" if j.use_limits => &mut j.limits.max_angle_deg, "MotorSpeed" if j.use_motor => &mut j.motor.target_speed_deg,
                "MotorTorque" if j.use_motor => &mut j.motor.max_torque, _ => return None,
            },
            _ => return None,
        },
    };
    let old = *value;
    if let Some(change) = change { *value = if field == "RefAngle" { me_physics::wrap_joint_angle_3d(change.to_radians()).to_degrees() } else { change }; }
    Some(old)
}

pub(super) fn begin(name: &str, state: &mut EditorState, app: &App) -> bool {
    if !name.starts_with("Input_") { return false; }
    let Some((kind, field)) = parse(name) else { return false };
    if state.is_playing { return true; }
    let Some(entity) = state.inspected_entity() else { return true };
    let Some(value) = Joint::read(&app.world, entity, kind).and_then(|mut joint| number(&mut joint, field, None)) else { return true };
    if state.numeric_field.as_deref() == Some(name) { return true; }
    state.physics_3d_ui.joints.draft = Some((entity, kind, field.into()));
    state.physics_3d_ui.joints.error = None;
    state.numeric_field = Some(name.into());
    state.numeric_draft = value.to_string();
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_replace_draft = true;
    true
}

pub(super) fn cancel_field(state: &mut EditorState) -> bool {
    if state.physics_3d_ui.joints.draft.take().is_none() { return false; }
    state.physics_3d_ui.joints.error = None;
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(super) fn commit_field(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    let Some((entity, kind, field)) = state.physics_3d_ui.joints.draft.clone() else { return false };
    if state.is_playing || state.inspected_entity() != Some(entity) { return cancel_field(state); }
    let value = state.numeric_draft.trim().parse::<f32>().ok().filter(|value| value.is_finite());
    let error = match (field.as_str(), value) {
        (_, None) => Some("Enter a finite number"),
        ("MotorTorque", Some(value)) if value < 0.0 => Some("Max Torque must be ≥ 0 N·m"),
        ("LimitMin" | "LimitMax", Some(value)) if !(-180.0..=180.0).contains(&value) => Some("Enter an angle from -180° to 180°"),
        _ => None,
    };
    if let Some(error) = error {
        state.status_message = error.into();
        if keep_invalid { state.physics_3d_ui.joints.error = Some(error); } else { cancel_field(state); }
        return true;
    }
    cancel_field(state);
    if let Some(old) = Joint::read(&app.world, entity, kind) {
        let mut next = old;
        let prior = number(&mut next, &field, None);
        if prior != value { number(&mut next, &field, value); commit_joint(app, state, entity, old, next); }
    }
    true
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((anchor, kind, _)) = MENUS.into_iter().find(|&(anchor, _, remove)| name == anchor || name == remove) {
        if name == anchor {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor) { state.close_menus(); }
            else if let Some(owner) = state.inspected_entity().filter(|&owner| joint_menu_present(anchor, &app.world, owner))
                && crate::inspector_actions::components::blocked(state, app, owner).is_empty() {
                state.close_menus();
                crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, anchor);
            }
        } else if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor)
            && crate::inspector_actions::components::menu_blocked(state, app).is_empty() && let Some(owner) = state.inspected_entity() {
            state.close_menus();
            commit(app, state, owner, if kind == JointKind3D::Fixed { Joint3DEdit::Fixed(None) } else { Joint3DEdit::Hinge(None) });
        }
        return true;
    }
    if let Some(kind) = KINDS.into_iter().find(|&kind| fold(kind) == name) {
        if !state.canvas_fields_folded.remove(fold(kind)) { state.canvas_fields_folded.insert(fold(kind).into()); }
        return true;
    }
    if let Some(kind) = attachment(name) {
        let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        if let Some(entity) = target.filter(|&e| !state.is_playing && Joint::read(&app.world, e, kind).is_none()) {
            commit(app, state, entity, if kind == JointKind3D::Fixed { Joint3DEdit::Fixed(Some(FixedJoint3D::default())) } else { Joint3DEdit::Hinge(Some(HingeJoint3D::default())) });
        }
        return true;
    }
    if begin(name, state, app) { return true; }
    let Some((kind, field)) = parse(name) else { return false };
    let Some(entity) = state.inspected_entity().filter(|_| !state.is_playing) else { return true };
    let Some(old) = Joint::read(&app.world, entity, kind) else { return true };
    let mut next = old;
    match field {
        "EditTool" => {
            super::joint_tool::finish(state, app, false);
            state.set_scene_2d(false, app);
            let tool = Some((entity, kind));
            state.physics_3d_ui.joints.tool = if state.physics_3d_ui.joints.tool == tool || !old.enabled() { None } else { tool };
            state.scene_is_iso = false;
            state.set_rect_tool(false);
        }
        "BodyPick" => { state.close_menus(); state.open_menu = OpenMenu::Physics3dLayers; state.focus_panel = FocusPanel::Inspector; state.physics_3d_ui.joints.picker = Some(picker::Picker::new(entity, kind)); }
        "BodyLocate" => if let Some(target) = target(old.binding()) {
            state.hierarchy_search.clear();
            state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            let mut next = target;
            for _ in 0..128 {
                let Some(parent) = app.world.get::<me_ecs::ParentEntity>(next) else { break };
                next = parent.0;
                state.collapsed_nodes.remove(&next.to_bits());
            }
            state.script_ui.reveal_hierarchy.set(Some(target));
            state.script_ui.hierarchy_flash = Some((target, std::time::Instant::now()));
        },
        "BodyClear" => *joint_field_mut!(&mut next, connected_body) = RuntimeBodyBinding::Unassigned,
        "Enabled" => *joint_field_mut!(&mut next, enabled) ^= true,
        "Collide" => *joint_field_mut!(&mut next, collide_connected) ^= true,
        "AutoConfig" => *joint_field_mut!(&mut next, auto_configure_connected_anchor) ^= true,
        "RotMode" => state.physics_3d_ui.joints.euler ^= true,
        "AddTargetRb" | "AddHostRb" => {
            if let Some(target) = if field == "AddHostRb" { Some(entity) } else { target(old.binding()) }
                && app.world.get_entity(target).is_ok() && app.world.get::<RigidBody3D>(target).is_none() {
                actions::commit(state, app, "Add Rigidbody 3D", SceneOp::SetRigidBody3D { entity_bits: target.to_bits(), body: Some(RigidBody3D::default()) });
            }
        }
        "SnapNow" | "AlignAxisB" | "CaptureRot" => if !old.auto() { derive_connected(&mut next, &app.world, entity, kind, field); },
        _ => if let Joint::Hinge(j) = &mut next {
            match field {
                "UseLimits" => j.use_limits ^= true, "UseMotor" => j.use_motor ^= true,
                "SwapLimits" => std::mem::swap(&mut j.limits.min_angle_deg, &mut j.limits.max_angle_deg),
                "AxisPreset_X" => j.local_axis_a = [1.0, 0.0, 0.0], "AxisPreset_Y" => j.local_axis_a = [0.0, 1.0, 0.0], "AxisPreset_Z" => j.local_axis_a = [0.0, 0.0, 1.0],
                _ => return false,
            }
        } else { return false; },
    }
    commit_joint(app, state, entity, old, next);
    true
}

fn derive_connected(next: &mut Joint, world: &World, entity: Entity, kind: JointKind3D, action: &str) {
    let Some(target) = target(next.binding()) else { return };
    let Some(g) = effective_joint_gizmo_3d(world, entity, kind) else { return };
    if action == "SnapNow" && let Some(anchor) = me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a) { next.set_anchor(true, anchor); }
    if action == "CaptureRot" && let Joint::Fixed(j) = next && let Some(b) = g.world_frame_b {
        let authored = Quat::from_array(j.reference_rotation);
        let authored = if authored.is_finite() && authored.length_squared() > 1e-12 { authored.normalize() } else { Quat::IDENTITY };
        j.reference_rotation = (authored * b.conjugate() * g.world_frame_a).normalize().to_array();
    }
    if action == "AlignAxisB" && let Joint::Hinge(j) = next {
        if let (Some(origin), Some(tip)) = (me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a), me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a + g.world_axis_a)) {
            j.local_axis_b = (Vec3::from_array(tip) - Vec3::from_array(origin)).normalize_or_zero().to_array();
        }
    }
}

pub(super) use picker::{attach_picker, drop_body, picker_key, picker_press, picking};
