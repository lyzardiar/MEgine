//! 3D joint authoring (Fixed, Hinge, Distance, Spring, Prismatic, Configurable) through the normal physics Inspector.

use super::{actions, inspector::{Form, make_readonly}};
use crate::{kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::{EulerRot, Quat, Vec3};
use me_ecs::{Entity, World};
use me_physics::{
    ConfigurableJoint3D, DistanceJoint3D, EffectiveJointGizmo3D, FixedJoint3D, HingeJoint3D,
    JointKind3D, PhysicsWorld3D, PrismaticJoint3D, RigidBody3D, RuntimeBodyBinding, SpringJoint3D,
    effective_joint_gizmo_3d, effective_runtime_joint_gizmo_3d,
};
use me_scene::{Joint3DEdit, SceneName, SceneOp, scene_record_id};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const KINDS: [JointKind3D; 6] = [
    JointKind3D::Fixed,
    JointKind3D::Hinge,
    JointKind3D::Distance,
    JointKind3D::Spring,
    JointKind3D::Prismatic,
    JointKind3D::Configurable,
];
const AXES: [&str; 4] = ["X", "Y", "Z", "W"];

#[derive(Default)]
pub(super) struct JointUi {
    pub(super) tool: Option<(Entity, JointKind3D)>,
    pub(super) drag: Option<super::joint_tool::Drag>,
    picker: Option<picker::Picker>,
    draft: Option<(Entity, JointKind3D, String)>,
    pub(super) error: Option<&'static str>,
    euler: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Joint {
    Fixed(FixedJoint3D),
    Hinge(HingeJoint3D),
    Distance(DistanceJoint3D),
    Spring(SpringJoint3D),
    Prismatic(PrismaticJoint3D),
    Configurable(ConfigurableJoint3D),
}

macro_rules! joint_field {
    ($joint:expr, $f:ident) => {
        match $joint {
            Joint::Fixed(j) => j.$f,
            Joint::Hinge(j) => j.$f,
            Joint::Distance(j) => j.$f,
            Joint::Spring(j) => j.$f,
            Joint::Prismatic(j) => j.$f,
            Joint::Configurable(j) => j.$f,
        }
    };
}
macro_rules! joint_field_mut {
    ($joint:expr, $f:ident) => {
        match $joint {
            Joint::Fixed(j) => &mut j.$f,
            Joint::Hinge(j) => &mut j.$f,
            Joint::Distance(j) => &mut j.$f,
            Joint::Spring(j) => &mut j.$f,
            Joint::Prismatic(j) => &mut j.$f,
            Joint::Configurable(j) => &mut j.$f,
        }
    };
}

#[path = "inspector_joints_3d_configurable.rs"]
mod configurable;
#[path = "inspector_joints_3d_fields.rs"]
mod fields;
#[path = "inspector_joints_3d_popup.rs"]
mod picker;
#[cfg(test)]
#[path = "inspector_joints_3d_tests.rs"]
mod tests;

impl Joint {
    pub(super) fn read(world: &World, entity: Entity, kind: JointKind3D) -> Option<Self> {
        match kind {
            JointKind3D::Fixed => world.get::<FixedJoint3D>(entity).copied().map(Self::Fixed),
            JointKind3D::Hinge => world.get::<HingeJoint3D>(entity).copied().map(Self::Hinge),
            JointKind3D::Distance => world.get::<DistanceJoint3D>(entity).copied().map(Self::Distance),
            JointKind3D::Spring => world.get::<SpringJoint3D>(entity).copied().map(Self::Spring),
            JointKind3D::Prismatic => world.get::<PrismaticJoint3D>(entity).copied().map(Self::Prismatic),
            JointKind3D::Configurable => world.get::<ConfigurableJoint3D>(entity).copied().map(Self::Configurable),
        }
    }
    pub(super) fn binding(self) -> RuntimeBodyBinding { joint_field!(self, connected_body) }
    pub(super) fn enabled(self) -> bool { joint_field!(self, enabled) }
    pub(super) fn auto(self) -> bool { joint_field!(self, auto_configure_connected_anchor) }
    pub(super) fn anchor(self, b: bool) -> [f32; 3] {
        if b { joint_field!(self, local_anchor_b) } else { joint_field!(self, local_anchor_a) }
    }
    pub(super) fn set_anchor(&mut self, b: bool, value: [f32; 3]) {
        if b { *joint_field_mut!(self, local_anchor_b) = value; } else { *joint_field_mut!(self, local_anchor_a) = value; }
    }
    pub(super) fn set(self, world: &mut World, entity: Entity) {
        match self {
            Self::Fixed(j) => { if let Some(mut old) = world.get_mut::<FixedJoint3D>(entity) { *old = j; } }
            Self::Hinge(j) => { if let Some(mut old) = world.get_mut::<HingeJoint3D>(entity) { *old = j; } }
            Self::Distance(j) => { if let Some(mut old) = world.get_mut::<DistanceJoint3D>(entity) { *old = j; } }
            Self::Spring(j) => { if let Some(mut old) = world.get_mut::<SpringJoint3D>(entity) { *old = j; } }
            Self::Prismatic(j) => { if let Some(mut old) = world.get_mut::<PrismaticJoint3D>(entity) { *old = j; } }
            Self::Configurable(j) => { if let Some(mut old) = world.get_mut::<ConfigurableJoint3D>(entity) { *old = j; } }
        }
    }
    fn edit(self) -> Joint3DEdit {
        match self {
            Self::Fixed(j) => Joint3DEdit::Fixed(Some(j)),
            Self::Hinge(j) => Joint3DEdit::Hinge(Some(j)),
            Self::Distance(j) => Joint3DEdit::Distance(Some(j)),
            Self::Spring(j) => Joint3DEdit::Spring(Some(j)),
            Self::Prismatic(j) => Joint3DEdit::Prismatic(Some(j)),
            Self::Configurable(j) => Joint3DEdit::Configurable(Some(j)),
        }
    }
    fn default_edit(kind: JointKind3D) -> Joint3DEdit {
        match kind {
            JointKind3D::Fixed => Joint3DEdit::Fixed(Some(FixedJoint3D::default())),
            JointKind3D::Hinge => Joint3DEdit::Hinge(Some(HingeJoint3D::default())),
            JointKind3D::Distance => Joint3DEdit::Distance(Some(DistanceJoint3D::default())),
            JointKind3D::Spring => Joint3DEdit::Spring(Some(SpringJoint3D::default())),
            JointKind3D::Prismatic => Joint3DEdit::Prismatic(Some(PrismaticJoint3D::default())),
            JointKind3D::Configurable => Joint3DEdit::Configurable(Some(ConfigurableJoint3D::default())),
        }
    }
    fn remove_edit(kind: JointKind3D) -> Joint3DEdit {
        match kind {
            JointKind3D::Fixed => Joint3DEdit::Fixed(None),
            JointKind3D::Hinge => Joint3DEdit::Hinge(None),
            JointKind3D::Distance => Joint3DEdit::Distance(None),
            JointKind3D::Spring => Joint3DEdit::Spring(None),
            JointKind3D::Prismatic => Joint3DEdit::Prismatic(None),
            JointKind3D::Configurable => Joint3DEdit::Configurable(None),
        }
    }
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

fn prefix(kind: JointKind3D) -> &'static str {
    match kind {
        JointKind3D::Fixed => "Fj3d",
        JointKind3D::Hinge => "Hj3d",
        JointKind3D::Distance => "Dj3d",
        JointKind3D::Spring => "Sj3d",
        JointKind3D::Prismatic => "Pj3d",
        JointKind3D::Configurable => "Cfg3D",
    }
}

fn fold(kind: JointKind3D) -> &'static str {
    match kind {
        JointKind3D::Fixed => "Fold_FixedJoint3D",
        JointKind3D::Hinge => "Fold_HingeJoint3D",
        JointKind3D::Distance => "Fold_DistanceJoint3D",
        JointKind3D::Spring => "Fold_SpringJoint3D",
        JointKind3D::Prismatic => "Fold_PrismaticJoint3D",
        JointKind3D::Configurable => "Fold_ConfigurableJoint3D",
    }
}

fn title(kind: JointKind3D) -> &'static str {
    match kind {
        JointKind3D::Fixed => "Fixed Joint 3D",
        JointKind3D::Hinge => "Hinge Joint 3D",
        JointKind3D::Distance => "Distance Joint 3D",
        JointKind3D::Spring => "Spring Joint 3D",
        JointKind3D::Prismatic => "Prismatic Joint 3D",
        JointKind3D::Configurable => "Configurable Joint 3D",
    }
}

const MENUS: [(&str, JointKind3D, &str); 6] = [
    ("Menu_Fj3d", JointKind3D::Fixed, "Btn_Fj3dRemove"),
    ("Menu_Hj3d", JointKind3D::Hinge, "Btn_Hj3dRemove"),
    ("Menu_Dj3d", JointKind3D::Distance, "Btn_Dj3dRemove"),
    ("Menu_Sj3d", JointKind3D::Spring, "Btn_Sj3dRemove"),
    ("Menu_Pj3d", JointKind3D::Prismatic, "Btn_Pj3dRemove"),
    ("Menu_Cfg3D", JointKind3D::Configurable, "Btn_Cfg3DRemove"),
];

pub(crate) fn joint_menu_present(anchor: &str, world: &World, owner: Entity) -> bool {
    MENUS.iter().any(|&(menu, kind, _)| anchor == menu && Joint::read(world, owner, kind).is_some())
}

pub(crate) fn joint_menu_anchor_for_action(id: &str) -> Option<&'static str> {
    MENUS.into_iter().find(|&(_, _, remove)| id == remove).map(|(anchor, _, _)| anchor)
}

pub(crate) fn is_joint_menu_anchor(id: &str) -> bool {
    MENUS.iter().any(|&(anchor, _, _)| id == anchor)
}

pub(crate) fn joint_menu_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    let (_, _, remove) = MENUS.into_iter().find(|&(menu, _, _)| menu == anchor)?;
    let reason = crate::inspector_actions::components::menu_blocked(state, app);
    Some(vec![crate::menu_engine::item_ex(remove, None, "Remove Joint", reason, reason.is_empty(), false)])
}

pub(super) fn attachment(name: &str) -> Option<JointKind3D> {
    match name {
        "AddComp_FixedJoint3D" => Some(JointKind3D::Fixed),
        "AddComp_HingeJoint3D" => Some(JointKind3D::Hinge),
        "AddComp_DistanceJoint3D" => Some(JointKind3D::Distance),
        "AddComp_SpringJoint3D" => Some(JointKind3D::Spring),
        "AddComp_PrismaticJoint3D" => Some(JointKind3D::Prismatic),
        "AddComp_ConfigurableJoint3D" => Some(JointKind3D::Configurable),
        _ => None,
    }
}

fn parse(name: &str) -> Option<(JointKind3D, &str)> {
    let (_, name) = name.split_once('_')?;
    KINDS.into_iter().find_map(|kind| name.strip_prefix(prefix(kind)).map(|tail| (kind, tail)))
}

pub(super) fn focusable(name: &str) -> bool {
    parse(name).is_some() || KINDS.iter().any(|&kind| fold(kind) == name)
}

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

pub(super) fn target(binding: RuntimeBodyBinding) -> Option<Entity> {
    if let RuntimeBodyBinding::Entity { entity, .. } = binding { Some(entity) } else { None }
}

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
        if connected.is_some_and(|e| e != entity && world.get_entity(e).is_ok() && world.get::<RigidBody3D>(e).is_none()) {
            form.button(tree, body, &format!("Btn_{id}AddTargetRb"), "Add Rigidbody 3D to Target", true);
        }
        let host_body = world.get::<RigidBody3D>(entity);
        if host_body.is_none() { form.button(tree, body, &format!("Btn_{id}AddHostRb"), "Add Rigidbody 3D", true); }
        form.toggle(tree, body, &format!("Chk_{id}Collide"), "Collide Connected", joint_field!(joint, collide_connected), true);
        form.toggle(tree, body, &format!("Chk_{id}AutoConfig"), "Auto Configure Connected", joint.auto(), true);
        let geometry = evaluate(world, entity, kind, form.state.is_playing);
        fields::vector(tree, form, body, id, "AnchorA", "Local Anchor A (m)", &joint.anchor(false), true);
        fields::vector(tree, form, body, id, "AnchorB", if joint.auto() { "Connected Anchor B (Auto)" } else { "Connected Anchor B (m)" }, &geometry.filter(|_| joint.auto()).map_or(joint.anchor(true), |g| g.local_anchor_b), !joint.auto());
        if let Some(g) = geometry {
            let coords = |p: Vec3| format!("({:.3}, {:.3}, {:.3})", p.x, p.y, p.z);
            form.message(tree, body, &format!("Lbl_{id}WorldAnchorA"), &format!("World Anchor A {} m", coords(g.world_anchor_a)), pk::MUTED);
            let radial = matches!(kind, JointKind3D::Distance | JointKind3D::Spring);
            let (label, color) = g.world_anchor_b.map_or(("World Anchor B —".into(), pk::MUTED), |b| {
                let gap = g.world_anchor_a.distance(b);
                let warn = if radial { !g.active } else { gap > 0.001 };
                (format!("World Anchor B {} m · Δ {:.3} m", coords(b), gap), if warn { pk::WARN } else { super::SOLID })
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
        fields::build_kind_fields(tree, form, body, id, joint, geometry);
        if form.state.is_playing {
            let (label_id, line) = fields::telemetry_line(world, entity, kind, geometry);
            form.message(tree, body, label_id, &line, pk::MUTED);
            if kind == JointKind3D::Configurable { configurable::build_runtime_status(tree, form, body, entity); }
        }
    }
}

pub(super) fn begin(name: &str, state: &mut EditorState, app: &App) -> bool {
    if !name.starts_with("Input_") { return false; }
    let Some((kind, field)) = parse(name) else { return false };
    if state.is_playing { return true; }
    let Some(entity) = state.inspected_entity() else { return true };
    let Some(value) = Joint::read(&app.world, entity, kind).and_then(|mut joint| fields::number(&mut joint, field, None)) else { return true };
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
    if let Some(error) = fields::validate_field(kind, &field, value) {
        state.status_message = error.into();
        if keep_invalid { state.physics_3d_ui.joints.error = Some(error); } else { cancel_field(state); }
        return true;
    }
    if kind == JointKind3D::Configurable
        && let Some(Joint::Configurable(mut candidate)) = Joint::read(&app.world, entity, kind)
        && let Some(v) = value
    {
        configurable::number(&mut candidate, &field, Some(v));
        if let Some(error) = configurable::validate_edit(&candidate, &field) {
            state.status_message = error.into();
            if keep_invalid { state.physics_3d_ui.joints.error = Some(error); } else { cancel_field(state); }
            return true;
        }
    }
    cancel_field(state);
    if let Some(old) = Joint::read(&app.world, entity, kind) {
        let mut next = old;
        let prior = fields::number(&mut next, &field, None);
        if prior != value { fields::number(&mut next, &field, value); commit_joint(app, state, entity, old, next); }
    }
    true
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((anchor, kind, _)) = MENUS.into_iter().find(|&(anchor, _, remove)| name == anchor || name == remove) {
        if name == anchor {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor) { state.close_menus(); }
            else if let Some(owner) = state.inspected_entity().filter(|&owner| joint_menu_present(anchor, &app.world, owner))
                && crate::inspector_actions::components::blocked(state, app, owner).is_empty()
            {
                state.close_menus();
                crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, anchor);
            }
        } else if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor)
            && crate::inspector_actions::components::menu_blocked(state, app).is_empty()
            && let Some(owner) = state.inspected_entity()
        {
            state.close_menus();
            commit(app, state, owner, Joint::remove_edit(kind));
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
            commit(app, state, entity, Joint::default_edit(kind));
        }
        return true;
    }
    if begin(name, state, app) { return true; }
    let Some((kind, field)) = parse(name) else { return false };
    if kind == JointKind3D::Configurable && field == "ResetBroken" {
        if let Some(entity) = state.inspected_entity()
            && let Some(mut phys) = app.world.get_resource_mut::<PhysicsWorld3D>()
        {
            phys.reset_broken_joint_3d(entity, kind);
        }
        return true;
    }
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
        "BodyPick" => {
            state.close_menus();
            state.open_menu = OpenMenu::Physics3dLayers;
            state.focus_panel = FocusPanel::Inspector;
            state.physics_3d_ui.joints.picker = Some(picker::Picker::new(entity, kind));
        }
        "BodyLocate" => if let Some(target) = target(old.binding()) {
            state.hierarchy_search.clear();
            state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            let mut cursor = target;
            for _ in 0..128 {
                let Some(parent) = app.world.get::<me_ecs::ParentEntity>(cursor) else { break };
                cursor = parent.0;
                state.collapsed_nodes.remove(&cursor.to_bits());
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
                && app.world.get_entity(target).is_ok()
                && app.world.get::<RigidBody3D>(target).is_none()
            {
                actions::commit(state, app, "Add Rigidbody 3D", SceneOp::SetRigidBody3D { entity_bits: target.to_bits(), body: Some(RigidBody3D::default()) });
            }
        }
        "SnapNow" | "AlignAxisB" | "CaptureRot" => if !old.auto() { derive_connected(&mut next, &app.world, entity, kind, field); },
        _ => if !fields::kind_command(&mut next, &app.world, entity, kind, field) { return false; },
    }
    commit_joint(app, state, entity, old, next);
    true
}

fn derive_connected(next: &mut Joint, world: &World, entity: Entity, kind: JointKind3D, action: &str) {
    let Some(target) = target(next.binding()) else { return };
    let Some(g) = effective_joint_gizmo_3d(world, entity, kind) else { return };
    if action == "SnapNow"
        && let Some(anchor) = me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a)
    {
        next.set_anchor(true, anchor);
    }
    if action == "CaptureRot" && let Joint::Fixed(j) = next && let Some(b) = g.world_frame_b {
        let authored = Quat::from_array(j.reference_rotation);
        let authored = if authored.is_finite() && authored.length_squared() > 1e-12 { authored.normalize() } else { Quat::IDENTITY };
        j.reference_rotation = (authored * b.conjugate() * g.world_frame_a).normalize().to_array();
    }
    if action == "AlignAxisB"
        && let (Some(origin), Some(tip)) = (
            me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a),
            me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a + g.world_axis_a),
        )
    {
        let aligned = (Vec3::from_array(tip) - Vec3::from_array(origin)).normalize_or_zero().to_array();
        match next {
            Joint::Hinge(j) => j.local_axis_b = aligned,
            Joint::Prismatic(j) => j.local_axis_b = aligned,
            Joint::Configurable(j) => {
                j.local_axis_b = aligned;
                if let Some(sec_tip) = me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a + g.world_frame_a * Vec3::Y) {
                    let sec = (Vec3::from_array(sec_tip) - Vec3::from_array(origin)).normalize_or_zero().to_array();
                    if me_physics::validate_configurable_axes(aligned, sec) { j.local_secondary_axis_b = sec; }
                }
            }
            _ => {}
        }
    }
}

pub(super) use picker::{attach_picker, drop_body, picker_key, picker_press, picking};
