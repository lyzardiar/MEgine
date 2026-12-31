//! Authoring state and transactions for 2D joints.

#[path = "joints_extended.rs"]
mod extended;
pub(super) use extended::{Joint, collect_owners, has_any};
pub(crate) use extended::refresh_auto_anchors;

use super::{EditorState, Edit, Field, edit_components};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::OpenMenu;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_physics::{BodyKind, JointKind2D, JointSpringModel, RigidBody2D, RuntimeBodyBinding, effective_joint_gizmo_2d, joint_anchor_world_to_local_2d};
use me_scene::{SceneName, scene_record_id};
use me_ui::icons::lucide as ic;

pub(super) const KINDS: [JointKind2D; 5] = [
    JointKind2D::Fixed, JointKind2D::Hinge, JointKind2D::Distance, JointKind2D::Spring, JointKind2D::Prismatic,
];

pub(super) fn prefix(kind: JointKind2D) -> &'static str {
    match kind {
        JointKind2D::Fixed => "Fixed", JointKind2D::Hinge => "Hinge",
        JointKind2D::Distance => "Distance", JointKind2D::Spring => "Spring", JointKind2D::Prismatic => "Prismatic",
    }
}

pub(super) fn title(kind: JointKind2D) -> &'static str {
    match kind {
        JointKind2D::Fixed => "Fixed Joint 2D", JointKind2D::Hinge => "Hinge Joint 2D",
        JointKind2D::Distance => "Distance Joint 2D", JointKind2D::Spring => "Spring Joint 2D", JointKind2D::Prismatic => "Prismatic Joint 2D",
    }
}

pub(super) fn control(kind: JointKind2D, suffix: &str) -> String { format!("P2{}{suffix}", prefix(kind)) }

pub(super) fn body_slot(name: &str) -> Option<JointKind2D> {
    KINDS.into_iter().find(|&kind| name == control(kind, "BodyPick"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number {
    AnchorA, AnchorB, RefAngle, LimitMin, LimitMax, MotorSpeed, MotorTorque,
    Dist, RestLen, Stiffness, Damping, Axis, MotorForce,
}

impl Number {
    pub fn name(self) -> &'static str {
        match self {
            Self::AnchorA => "AnchorA", Self::AnchorB => "AnchorB", Self::RefAngle => "RefAngle",
            Self::LimitMin => "LimitMin", Self::LimitMax => "LimitMax", Self::MotorSpeed => "MotorSpeed", Self::MotorTorque => "MotorTorque",
            Self::Dist => "Dist", Self::RestLen => "RestLen", Self::Stiffness => "Stiffness", Self::Damping => "Damping",
            Self::Axis => "Axis", Self::MotorForce => "MotorForce",
        }
    }

    pub fn parse(name: &str) -> Option<Field> {
        for kind in KINDS {
            let Some(name) = name.strip_prefix(prefix(kind)) else { continue };
            let fields: &[Self] = match kind {
                JointKind2D::Fixed => &[Self::AnchorA, Self::AnchorB, Self::RefAngle],
                JointKind2D::Hinge => &[Self::AnchorA, Self::AnchorB, Self::RefAngle, Self::LimitMin, Self::LimitMax, Self::MotorSpeed, Self::MotorTorque],
                JointKind2D::Distance => &[Self::AnchorA, Self::AnchorB, Self::Dist],
                JointKind2D::Spring => &[Self::AnchorA, Self::AnchorB, Self::RestLen, Self::Stiffness, Self::Damping],
                JointKind2D::Prismatic => &[Self::AnchorA, Self::AnchorB, Self::Axis, Self::RefAngle, Self::LimitMin, Self::LimitMax, Self::MotorSpeed, Self::MotorForce],
            };
            return fields.iter().copied().find(|n| n.name() == name).map(|n| Field::Joint(kind, n));
        }
        None
    }

    pub fn read(self, world: &World, owner: Entity, kind: JointKind2D, playing: bool) -> Option<([f32; 2], bool)> {
        let joint = Joint::read(world, owner, kind)?;
        let auto = joint.auto_configure_connected_anchor();
        let geometry = || {
            let get = if playing { me_physics::effective_runtime_joint_gizmo_2d } else { effective_joint_gizmo_2d };
            get(world, owner, kind).filter(|g| g.world_anchor_b.is_some())
        };
        let scalar = |v| [v, 0.0];
        let (values, allowed) = match (self, joint) {
            (Self::AnchorA, j) => (j.local_anchor_a(), true),
            (Self::AnchorB, j) => (if auto { geometry().map_or(j.local_anchor_b(), |g| g.local_anchor_b) } else { j.local_anchor_b() }, !auto),
            (Self::RefAngle, j) => {
                let raw = j.reference_angle_deg()?;
                let derived = auto && matches!(kind, JointKind2D::Fixed | JointKind2D::Prismatic);
                (scalar(if derived { geometry().map_or(raw, |g| g.reference_angle_deg) } else { raw }), !derived)
            }
            (Self::LimitMin, Joint::Hinge(h)) => (scalar(h.limits.min_angle_deg), h.use_limits),
            (Self::LimitMax, Joint::Hinge(h)) => (scalar(h.limits.max_angle_deg), h.use_limits),
            (Self::MotorSpeed, Joint::Hinge(h)) => (scalar(h.motor.target_speed_deg), h.use_motor),
            (Self::MotorTorque, Joint::Hinge(h)) => (scalar(h.motor.max_torque), h.use_motor),
            (Self::Dist, Joint::Distance(d)) => {
                let val = if d.auto_configure_distance { geometry().and_then(|g| g.target_distance).unwrap_or(d.distance) } else { d.distance };
                (scalar(val), !d.auto_configure_distance)
            }
            (Self::RestLen, Joint::Spring(s)) => {
                let val = if s.auto_configure_distance { geometry().and_then(|g| g.target_distance).unwrap_or(s.rest_length) } else { s.rest_length };
                (scalar(val), !s.auto_configure_distance)
            }
            (Self::Stiffness, Joint::Spring(s)) => (scalar(s.stiffness), true),
            (Self::Damping, Joint::Spring(s)) => (scalar(s.damping), true),
            (Self::Axis, Joint::Prismatic(p)) => (p.local_axis, true),
            (Self::LimitMin, Joint::Prismatic(p)) => (scalar(p.limits.min_distance), p.use_limits),
            (Self::LimitMax, Joint::Prismatic(p)) => (scalar(p.limits.max_distance), p.use_limits),
            (Self::MotorSpeed, Joint::Prismatic(p)) => (scalar(p.motor.target_speed), p.use_motor),
            (Self::MotorForce, Joint::Prismatic(p)) => (scalar(p.motor.max_force), p.use_motor),
            _ => return None,
        };
        Some((values, allowed && joint.enabled()))
    }

    pub fn edit(self, world: &World, owner: Entity, kind: JointKind2D, values: [f32; 2]) -> Option<Edit> {
        let mut joint = Joint::read(world, owner, kind)?;
        match (self, &mut joint) {
            (Self::AnchorA, j) => { j.set_local_anchor_a(values); j.align(world, owner, false); }
            (Self::AnchorB, j) => { j.set_local_anchor_b(values); if j.auto_configure_distance() { j.align(world, owner, false); } }
            (Self::RefAngle, j) => { j.reference_angle_deg()?; j.set_reference_angle_deg(values[0]); }
            (Self::LimitMin, Joint::Hinge(h)) => h.limits.min_angle_deg = values[0],
            (Self::LimitMax, Joint::Hinge(h)) => h.limits.max_angle_deg = values[0],
            (Self::MotorSpeed, Joint::Hinge(h)) => h.motor.target_speed_deg = values[0],
            (Self::MotorTorque, Joint::Hinge(h)) => h.motor.max_torque = values[0],
            (Self::Dist, Joint::Distance(d)) => d.distance = values[0],
            (Self::RestLen, Joint::Spring(s)) => s.rest_length = values[0],
            (Self::Stiffness, Joint::Spring(s)) => s.stiffness = values[0],
            (Self::Damping, Joint::Spring(s)) => s.damping = values[0],
            (Self::Axis, Joint::Prismatic(p)) => p.local_axis = values,
            (Self::LimitMin, Joint::Prismatic(p)) => p.limits.min_distance = values[0],
            (Self::LimitMax, Joint::Prismatic(p)) => p.limits.max_distance = values[0],
            (Self::MotorSpeed, Joint::Prismatic(p)) => p.motor.target_speed = values[0],
            (Self::MotorForce, Joint::Prismatic(p)) => p.motor.max_force = values[0],
            _ => return None,
        }
        Some(joint.edit())
    }

    pub fn fallback(self, kind: JointKind2D, value: f32) -> f32 {
        match (kind, self) {
            (JointKind2D::Hinge, Self::LimitMin) => -45.0,
            (JointKind2D::Hinge, Self::LimitMax) => 45.0,
            (JointKind2D::Prismatic, Self::LimitMin) => -1.0,
            (JointKind2D::Prismatic, Self::LimitMax) => 1.0,
            (_, Self::MotorTorque | Self::MotorForce) if !value.is_finite() => 1000.0,
            (_, Self::Dist | Self::RestLen | Self::Axis) => 1.0,
            (_, Self::Stiffness) => 100.0,
            (_, Self::Damping) => 10.0,
            _ => 0.0,
        }
    }
}

pub(super) fn body_name(world: &World, target: Entity) -> &str {
    world.get::<SceneName>(target).map_or("GameObject", |n| n.0.as_str())
}

pub(super) fn body_label(world: &World, target: Entity) -> String {
    let id = scene_record_id(world, target).unwrap_or_else(|| target.to_bits());
    if let Some(body) = world.get::<RigidBody2D>(target) {
        let kind = match body.kind { BodyKind::Dynamic => "Dynamic", BodyKind::Fixed => "Fixed", BodyKind::KinematicPosition => "Kinematic" };
        format!("{} (#{id} · {kind})", body_name(world, target))
    } else { format!("{} (#{id} · No RigidBody 2D)", body_name(world, target)) }
}

pub(super) fn fit_label(text: &str, width: f32) -> String {
    if kit::measure(text, 12.0, me_ui::FontKind::Sans) <= width { return text.into(); }
    let measure = |s: &str| kit::measure(s, 12.0, me_ui::FontKind::Sans);
    if let Some((head, tail)) = text.rsplit_once(" · ") && matches!(tail, "Dynamic)" | "Fixed)" | "Kinematic)") {
        let compact = format!("{head})");
        if measure(&compact) <= width { return compact; }
        return fit_label(&compact, width);
    }
    let chars: Vec<_> = text.char_indices().map(|(index, _)| index).chain([text.len()]).collect();
    let len = chars.len() - 1;
    let keep_tail = text.rfind('#').map_or(0, |i| text[i..].chars().count());
    let ellipsis = |count: usize| {
        let first = (count / 3).min(count.saturating_sub(keep_tail));
        format!("{}…{}", &text[..chars[first]], &text[chars[len - count + first]..])
    };
    let (mut low, mut high) = (0, len);
    while low < high {
        let middle = (low + high).div_ceil(2);
        if measure(&ellipsis(middle)) <= width { low = middle; } else { high = middle - 1; }
    }
    ellipsis(low)
}

pub(super) fn target_allowed(world: &World, owner: Entity, target: Entity) -> Result<(), &'static str> {
    if target == owner { return Err("A joint cannot connect a body to itself"); }
    if world.get::<RigidBody2D>(target).is_none() { return Err("Target has no RigidBody 2D"); }
    if world.get::<me_ecs::LocalTransform>(target).is_none() { return Err("Target is outside the scene"); }
    Ok(())
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, owner: Entity, kind: JointKind2D, target: Option<Entity>) {
    if state.is_playing { return; }
    let Some(mut joint) = Joint::read(&app.world, owner, kind).filter(|j| j.enabled()) else { return; };
    let before = joint;
    let next = if let Some(entity) = target {
        if let Err(issue) = target_allowed(&app.world, owner, entity) { state.status_message = issue.into(); return; }
        let stable_id = scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits());
        RuntimeBodyBinding::Entity { entity, stable_id }
    } else { RuntimeBodyBinding::Unassigned };
    if next == before.connected_body() { return; }
    joint.set_connected_body(next);
    joint.align(&app.world, owner, false);
    edit_components(state, app, owner, "Bind Connected Body 2D", [joint.edit()]);
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, hit: &str, entity: Entity, id: u64) -> bool {
    if hit == super::relative::PICK {
        if let Some(owner) = state.inspected_entity() { super::relative::bind(state, app, owner, Some((entity, id))); }
        return true;
    }
    let Some(kind) = body_slot(hit) else { return false; };
    if let Some(owner) = state.inspected_entity() { bind(state, app, owner, kind, Some(entity)); }
    true
}

fn add_id(kind: JointKind2D) -> String { format!("P2Add_{}Joint2D", prefix(kind)) }

pub(super) fn menu_entries(state: &EditorState, app: &App, owner: Option<Entity>) -> impl Iterator<Item = MenuEntry> {
    KINDS.into_iter().map(move |kind| {
        let hint = if state.is_playing { "Read-only while playing" } else if owner.is_none() { "Select an object" }
            else if owner.is_some_and(|e| app.world.get::<me_physics::CompositeCollider2D>(e).is_some()) { super::composite::GROUP_CONFLICT }
            else if owner.and_then(|e| Joint::read(&app.world, e, kind)).is_some() { "Already added" } else { "" };
        item_ex(add_id(kind), Some(ic::PACKAGE), title(kind), hint, hint.is_empty(), false)
    })
}

pub(super) fn fold_id(kind: JointKind2D) -> &'static str {
    match kind {
        JointKind2D::Fixed => "P2FoldFixedJoint", JointKind2D::Hinge => "P2FoldHingeJoint",
        JointKind2D::Distance => "P2FoldDistanceJoint", JointKind2D::Spring => "P2FoldSpringJoint", JointKind2D::Prismatic => "P2FoldPrismaticJoint",
    }
}

pub(crate) fn is_joint_control(name: &str) -> bool {
    name.starts_with("P2JointAdd") || KINDS.into_iter().any(|k| name.starts_with(&control(k, "")) || name == fold_id(k))
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = KINDS.into_iter().map(fold_id).find(|&fold| fold == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if let Some(kind) = KINDS.into_iter().find(|&k| name == add_id(k)) {
        let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        state.close_menus();
        if !state.is_playing && let Some(owner) = owner && Joint::read(&app.world, owner, kind).is_none() {
            if app.world.get::<me_physics::CompositeCollider2D>(owner).is_some() {
                super::composite::reject(state, owner, super::composite::GROUP_CONFLICT);
                return true;
            }
            let body = app.world.get::<RigidBody2D>(owner).is_none().then(|| Edit::RigidBody2D(Some(RigidBody2D::default())));
            edit_components(state, app, owner, &format!("Add {}", title(kind)), body.into_iter().chain([Joint::default_for(kind).edit()]));
            state.scene_is_2d = true;
        }
        return true;
    }
    let Some((kind, action)) = KINDS.into_iter().find_map(|k| name.strip_prefix(&control(k, "")).map(|action| (k, action))) else { return false; };
    if state.is_playing { return true; }
    let Some(owner) = state.inspected_entity() else { return true; };
    let Some(mut joint) = Joint::read(&app.world, owner, kind) else { return true; };
    let before = joint;
    match action {
        "Menu" => { super::component_picker::open(state, name); return true; }
        "Enabled" => joint.set_enabled(!joint.enabled()),
        "Reset" => joint = Joint::default_for(kind),
        "Remove" => { edit_components(state, app, owner, "Remove Joint 2D", [Joint::remove_edit(kind)]); return true; }
        _ if !joint.enabled() => return true,
        "BodyPick" => { super::joints_picker::open_connected(state, owner, kind); return true; }
        "BodyClear" | "ClearBinding" => { bind(state, app, owner, kind, None); return true; }
        "BodyLocate" => {
            if let Some(target) = joint.target(&app.world).filter(|&t| t != owner) {
                crate::inspector_panel::script_console::reveal_entity(state, app, target, None);
            }
            return true;
        }
        "Collide" => joint.set_collide_connected(!joint.collide_connected()),
        "AutoAnchor" => {
            if joint.auto_configure_connected_anchor() { joint.align(&app.world, owner, false); }
            joint.set_auto_configure_connected_anchor(!joint.auto_configure_connected_anchor());
            if joint.auto_configure_connected_anchor() { joint.align(&app.world, owner, false); }
        }
        "SnapBtn" | "SnapMenu" => joint.align(&app.world, owner, true),
        "AutoDist" => {
            let live = effective_joint_gizmo_2d(&app.world, owner, kind).and_then(|g| g.target_distance);
            match &mut joint {
                Joint::Distance(d) => {
                    if d.auto_configure_distance { if let Some(v) = live { d.distance = v; } }
                    d.auto_configure_distance = !d.auto_configure_distance;
                }
                Joint::Spring(s) => {
                    if s.auto_configure_distance { if let Some(v) = live { s.rest_length = v; } }
                    s.auto_configure_distance = !s.auto_configure_distance;
                }
                _ => return false,
            }
            if joint.auto_configure_distance() { joint.align(&app.world, owner, false); }
        }
        "MaxOnly" => { if let Joint::Distance(d) = &mut joint { d.max_distance_only = !d.max_distance_only; } else { return false; } }
        "Model" => {
            let Joint::Spring(s) = &mut joint else { return false; };
            s.spring_model = match s.spring_model {
                JointSpringModel::ForceBased => JointSpringModel::AccelerationBased,
                JointSpringModel::AccelerationBased => JointSpringModel::ForceBased,
            };
        }
        "UseLimits" => match &mut joint { Joint::Hinge(h) => h.use_limits = !h.use_limits, Joint::Prismatic(p) => p.use_limits = !p.use_limits, _ => return false },
        "UseMotor" => match &mut joint { Joint::Hinge(h) => h.use_motor = !h.use_motor, Joint::Prismatic(p) => p.use_motor = !p.use_motor, _ => return false },
        "SwapLimits" => match &mut joint {
            Joint::Hinge(h) if h.limits.min_angle_deg > h.limits.max_angle_deg => std::mem::swap(&mut h.limits.min_angle_deg, &mut h.limits.max_angle_deg),
            Joint::Prismatic(p) if p.limits.min_distance > p.limits.max_distance => std::mem::swap(&mut p.limits.min_distance, &mut p.limits.max_distance),
            _ => {}
        },
        _ => return false,
    }
    if !before.same(joint) { edit_components(state, app, owner, "Edit Joint 2D", [joint.edit()]); }
    true
}

pub(super) fn repair(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let host = name == "P2JointAddHostBody";
    let target_kind = KINDS.into_iter().find(|&k| name == format!("P2JointAddBodyToTarget_{}", prefix(k)));
    if !host && name != "P2JointAddBodyToTarget" && target_kind.is_none() { return false; }
    if state.is_playing { return true; }
    let Some(owner) = state.inspected_entity() else { return true; };
    let target = if host { super::has_joint(&app.world, owner).then_some(owner) } else {
        KINDS.into_iter().filter(|&kind| target_kind.map_or(!state.canvas_fields_folded.contains(fold_id(kind)), |only| only == kind))
            .filter_map(|kind| Joint::read(&app.world, owner, kind)).filter(|j| j.enabled()).filter_map(|j| j.target(&app.world))
            .find(|&target| target != owner && app.world.get::<RigidBody2D>(target).is_none())
    };
    if let Some(entity) = target.filter(|&e| app.world.get::<RigidBody2D>(e).is_none()) {
        edit_components(state, app, entity, "Restore RigidBody 2D", [Edit::RigidBody2D(Some(RigidBody2D::default()))]);
    }
    true
}

pub(super) fn scale_valid(world: &World, entity: Entity) -> bool {
    joint_anchor_world_to_local_2d(world, entity, Vec2::ZERO).is_some()
}
