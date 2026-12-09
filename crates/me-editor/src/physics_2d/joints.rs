//! Authoring state and transactions for 2D joints.

use super::{EditorState, Edit, Field, edit_components};
use crate::kit;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::OpenMenu;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_physics::{BodyKind, FixedJoint2D, HingeJoint2D, JointKind2D, RigidBody2D, RuntimeBodyBinding, effective_joint_gizmo_2d, joint_anchor_world_to_local_2d};
use me_scene::{SceneName, scene_record_id};
use me_ui::icons::lucide as ic;

pub(super) const KINDS: [JointKind2D; 2] = [JointKind2D::Fixed, JointKind2D::Hinge];

pub(super) fn prefix(kind: JointKind2D) -> &'static str {
    match kind { JointKind2D::Fixed => "Fixed", JointKind2D::Hinge => "Hinge" }
}

pub(super) fn title(kind: JointKind2D) -> &'static str {
    match kind { JointKind2D::Fixed => "Fixed Joint 2D", JointKind2D::Hinge => "Hinge Joint 2D" }
}

pub(super) fn control(kind: JointKind2D, suffix: &str) -> String { format!("P2{}{suffix}", prefix(kind)) }

pub(super) fn body_slot(name: &str) -> Option<JointKind2D> {
    match name { "P2FixedBodyPick" => Some(JointKind2D::Fixed), "P2HingeBodyPick" => Some(JointKind2D::Hinge), _ => None }
}

#[derive(Clone, Copy)]
pub(super) struct Joint {
    pub common: FixedJoint2D,
    pub hinge: Option<HingeJoint2D>,
}

impl Joint {
    pub fn read(world: &World, owner: Entity, kind: JointKind2D) -> Option<Self> {
        match kind {
            JointKind2D::Fixed => Some(Self { common: *world.get::<FixedJoint2D>(owner)?, hinge: None }),
            JointKind2D::Hinge => {
                let hinge = *world.get::<HingeJoint2D>(owner)?;
                let common = FixedJoint2D {
                    enabled: hinge.enabled, connected_body: hinge.connected_body, collide_connected: hinge.collide_connected,
                    auto_configure_connected_anchor: hinge.auto_configure_connected_anchor, local_anchor_a: hinge.local_anchor_a,
                    local_anchor_b: hinge.local_anchor_b, reference_angle_deg: hinge.reference_angle_deg,
                };
                Some(Self { common, hinge: Some(hinge) })
            }
        }
    }

    pub fn edit(self) -> Edit {
        let a = self.common;
        match self.hinge {
            Some(hinge) => Edit::HingeJoint2D(Some(HingeJoint2D {
                enabled: a.enabled, connected_body: a.connected_body, collide_connected: a.collide_connected,
                auto_configure_connected_anchor: a.auto_configure_connected_anchor, local_anchor_a: a.local_anchor_a,
                local_anchor_b: a.local_anchor_b, reference_angle_deg: a.reference_angle_deg, ..hinge
            })),
            None => Edit::FixedJoint2D(Some(a)),
        }
    }

    pub fn same(self, other: Self) -> bool {
        let bits = |j: Self| {
            let a = j.common;
            let hinge = j.hinge.map(|h| (h.use_limits, h.use_motor, [
                h.limits.min_angle_deg, h.limits.max_angle_deg, h.motor.target_speed_deg, h.motor.max_torque,
            ].map(f32::to_bits)));
            (a.enabled, a.connected_body, a.collide_connected, a.auto_configure_connected_anchor,
                a.local_anchor_a.map(f32::to_bits), a.local_anchor_b.map(f32::to_bits), a.reference_angle_deg.to_bits(), hinge)
        };
        bits(self) == bits(other)
    }

    pub fn preview(self, world: &mut World, owner: Entity) {
        match self.edit() {
            Edit::FixedJoint2D(Some(value)) => { if let Some(mut joint) = world.get_mut::<FixedJoint2D>(owner) { *joint = value; } }
            Edit::HingeJoint2D(Some(value)) => { if let Some(mut joint) = world.get_mut::<HingeJoint2D>(owner) { *joint = value; } }
            _ => unreachable!(),
        }
    }

    pub fn target(self, world: &World) -> Option<Entity> {
        match self.common.connected_body {
            RuntimeBodyBinding::Entity { entity, .. } if world.get_entity(entity).is_ok() => Some(entity),
            _ => None,
        }
    }

    pub fn align(&mut self, world: &World, owner: Entity, snap: bool) {
        if !snap && !self.common.auto_configure_connected_anchor { return; }
        let Some(target) = self.target(world).filter(|&e| e != owner && world.get::<RigidBody2D>(e).is_some()) else { return; };
        let Some(a) = me_physics::joint_anchor_local_to_world_2d(world, owner, self.common.local_anchor_a) else { return; };
        let Some(b) = joint_anchor_world_to_local_2d(world, target, a) else { return; };
        self.common.local_anchor_b = b;
        if self.hinge.is_none() && self.common.auto_configure_connected_anchor {
            self.common.reference_angle_deg = me_physics::wrap_joint_angle_2d(world_angle(world, owner) - world_angle(world, target)).to_degrees();
        }
    }
}

fn world_angle(world: &World, entity: Entity) -> f32 {
    let (matrix, _) = me_physics::live_physics_transform_2d(world, entity);
    matrix.x_axis.y.atan2(matrix.x_axis.x)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number { AnchorA, AnchorB, RefAngle, LimitMin, LimitMax, MotorSpeed, MotorTorque }

impl Number {
    pub fn name(self) -> &'static str {
        match self { Self::AnchorA => "AnchorA", Self::AnchorB => "AnchorB", Self::RefAngle => "RefAngle",
            Self::LimitMin => "LimitMin", Self::LimitMax => "LimitMax", Self::MotorSpeed => "MotorSpeed", Self::MotorTorque => "MotorTorque" }
    }

    pub fn parse(name: &str) -> Option<Field> {
        for kind in KINDS {
            let Some(name) = name.strip_prefix(prefix(kind)) else { continue };
            let common = [Self::AnchorA, Self::AnchorB, Self::RefAngle];
            let hinge = [Self::LimitMin, Self::LimitMax, Self::MotorSpeed, Self::MotorTorque];
            return common.into_iter().chain(hinge.into_iter().filter(|_| kind == JointKind2D::Hinge))
                .find(|n| n.name() == name).map(|n| Field::Joint(kind, n));
        }
        None
    }

    pub fn read(self, world: &World, owner: Entity, kind: JointKind2D, playing: bool) -> Option<([f32; 2], bool)> {
        let joint = Joint::read(world, owner, kind)?;
        let a = joint.common;
        let auto = a.auto_configure_connected_anchor;
        let geometry = || {
            let get = if playing { me_physics::effective_runtime_joint_gizmo_2d } else { effective_joint_gizmo_2d };
            get(world, owner, kind).filter(|g| g.world_anchor_b.is_some())
        };
        let scalar = |v| [v, 0.0];
        let (values, allowed) = match self {
            Self::AnchorA => (a.local_anchor_a, true),
            Self::AnchorB => (if auto { geometry().map_or(a.local_anchor_b, |g| g.local_anchor_b) } else { a.local_anchor_b }, !auto),
            Self::RefAngle => {
                let derived = auto && kind == JointKind2D::Fixed;
                (scalar(if derived { geometry().map_or(a.reference_angle_deg, |g| g.reference_angle_deg) } else { a.reference_angle_deg }), !derived)
            }
            Self::LimitMin => (scalar(joint.hinge?.limits.min_angle_deg), joint.hinge?.use_limits),
            Self::LimitMax => (scalar(joint.hinge?.limits.max_angle_deg), joint.hinge?.use_limits),
            Self::MotorSpeed => (scalar(joint.hinge?.motor.target_speed_deg), joint.hinge?.use_motor),
            Self::MotorTorque => (scalar(joint.hinge?.motor.max_torque), joint.hinge?.use_motor),
        };
        Some((values, allowed && a.enabled))
    }

    pub fn edit(self, world: &World, owner: Entity, kind: JointKind2D, values: [f32; 2]) -> Option<Edit> {
        let mut joint = Joint::read(world, owner, kind)?;
        match self {
            Self::AnchorA => { joint.common.local_anchor_a = values; joint.align(world, owner, false); }
            Self::AnchorB => joint.common.local_anchor_b = values,
            Self::RefAngle => joint.common.reference_angle_deg = values[0],
            Self::LimitMin => joint.hinge.as_mut()?.limits.min_angle_deg = values[0],
            Self::LimitMax => joint.hinge.as_mut()?.limits.max_angle_deg = values[0],
            Self::MotorSpeed => joint.hinge.as_mut()?.motor.target_speed_deg = values[0],
            Self::MotorTorque => joint.hinge.as_mut()?.motor.max_torque = values[0],
        }
        Some(joint.edit())
    }

    pub fn fallback(self, value: f32) -> f32 {
        match self {
            Self::LimitMin => -45.0, Self::LimitMax => 45.0,
            Self::MotorTorque if !value.is_finite() => 1000.0,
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
    let Some(mut joint) = Joint::read(&app.world, owner, kind).filter(|j| j.common.enabled) else { return; };
    let before = joint;
    joint.common.connected_body = if let Some(entity) = target {
        if let Err(issue) = target_allowed(&app.world, owner, entity) { state.status_message = issue.into(); return; }
        let stable_id = scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits());
        RuntimeBodyBinding::Entity { entity, stable_id }
    } else { RuntimeBodyBinding::Unassigned };
    if joint.common.connected_body == before.common.connected_body { return; }
    joint.align(&app.world, owner, false);
    edit_components(state, app, owner, "Bind Connected Body 2D", [joint.edit()]);
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, hit: &str, entity: Entity, id: u64) -> bool {
    if hit == super::wheel::PICK {
        if let Some(owner) = state.inspected_entity() { super::wheel::bind(state, app, owner, Some((entity, id))); }
        return true;
    }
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

pub(super) fn picker_entries(picker: &str) -> Option<Vec<MenuEntry>> {
    let kind = KINDS.into_iter().find(|&k| control(k, "Menu") == picker)?;
    Some([("Reset", "Reset"), ("SnapMenu", "Snap Connected Anchor Now"), ("Remove", "Remove Component")]
        .map(|(suffix, label)| item(control(kind, suffix), None, label, "")).into())
}

pub(super) fn fold_id(kind: JointKind2D) -> &'static str {
    match kind { JointKind2D::Fixed => "P2FoldFixedJoint", JointKind2D::Hinge => "P2FoldHingeJoint" }
}

pub(crate) fn is_joint_control(name: &str) -> bool {
    name.starts_with("P2Fixed") || name.starts_with("P2Hinge") || name.starts_with("P2JointAdd") || KINDS.into_iter().any(|k| name == fold_id(k))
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
            let add = match kind { JointKind2D::Fixed => Edit::FixedJoint2D(Some(FixedJoint2D::default())), JointKind2D::Hinge => Edit::HingeJoint2D(Some(HingeJoint2D::default())) };
            edit_components(state, app, owner, &format!("Add {}", title(kind)), body.into_iter().chain([add]));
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
        "Menu" => { state.open_menu = OpenMenu::CanvasPicker; state.canvas_picker = Some(name.into()); return true; }
        "Enabled" => joint.common.enabled = !joint.common.enabled,
        "Reset" => { joint.common = FixedJoint2D::default(); joint.hinge = joint.hinge.map(|_| HingeJoint2D::default()); }
        "Remove" => {
            let edit = match kind { JointKind2D::Fixed => Edit::FixedJoint2D(None), JointKind2D::Hinge => Edit::HingeJoint2D(None) };
            edit_components(state, app, owner, "Remove Joint 2D", [edit]);
            return true;
        }
        _ if !joint.common.enabled => return true,
        "BodyPick" => { super::joints_picker::open_connected(state, owner, kind); return true; }
        "BodyClear" | "ClearBinding" => { bind(state, app, owner, kind, None); return true; }
        "BodyLocate" => {
            if let Some(target) = joint.target(&app.world).filter(|&target| target != owner) {
                crate::inspector_panel::script_console::reveal_entity(state, app, target, None);
            }
            return true;
        }
        "Collide" => joint.common.collide_connected = !joint.common.collide_connected,
        "AutoAnchor" => {
            if joint.common.auto_configure_connected_anchor { joint.align(&app.world, owner, false); }
            joint.common.auto_configure_connected_anchor = !joint.common.auto_configure_connected_anchor;
            if joint.common.auto_configure_connected_anchor { joint.align(&app.world, owner, false); }
        }
        "SnapBtn" | "SnapMenu" => joint.align(&app.world, owner, true),
        "UseLimits" => { if let Some(h) = &mut joint.hinge { h.use_limits = !h.use_limits; } }
        "UseMotor" => { if let Some(h) = &mut joint.hinge { h.use_motor = !h.use_motor; } }
        "SwapLimits" => {
            if let Some(h) = &mut joint.hinge && h.limits.min_angle_deg > h.limits.max_angle_deg {
                std::mem::swap(&mut h.limits.min_angle_deg, &mut h.limits.max_angle_deg);
            }
        }
        _ => return false,
    }
    if !before.same(joint) { edit_components(state, app, owner, "Edit Joint 2D", [joint.edit()]); }
    true
}

pub(super) fn repair(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let host = name == "P2JointAddHostBody";
    let target_kind = match name { "P2JointAddBodyToTarget_Fixed" => Some(JointKind2D::Fixed), "P2JointAddBodyToTarget_Hinge" => Some(JointKind2D::Hinge), _ => None };
    if !host && name != "P2JointAddBodyToTarget" && target_kind.is_none() { return false; }
    if state.is_playing { return true; }
    let Some(owner) = state.inspected_entity() else { return true; };
    let target = if host { super::has_joint(&app.world, owner).then_some(owner) } else {
        KINDS.into_iter().filter(|&kind| target_kind.map_or(!state.canvas_fields_folded.contains(fold_id(kind)), |only| only == kind))
            .filter_map(|kind| Joint::read(&app.world, owner, kind)).filter(|j| j.common.enabled).filter_map(|j| j.target(&app.world))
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


pub(crate) fn refresh_auto_anchors(world: &mut World) {
    let mut fixed = world.query_filtered::<Entity, me_ecs::With<FixedJoint2D>>();
    let mut hinge = world.query_filtered::<Entity, me_ecs::With<HingeJoint2D>>();
    let owners = fixed.iter(world).map(|e| (e, JointKind2D::Fixed)).chain(hinge.iter(world).map(|e| (e, JointKind2D::Hinge)));
    let changes: Vec<_> = owners.filter_map(|(owner, kind)| {
        let before = Joint::read(world, owner, kind)?;
        if !before.common.auto_configure_connected_anchor { return None; }
        let mut joint = before;
        let geometry = effective_joint_gizmo_2d(world, owner, kind).filter(|g| g.world_anchor_b.is_some())?;
        if joint.common.local_anchor_b.iter().all(|v| v.is_finite()) { joint.common.local_anchor_b = geometry.local_anchor_b; }
        if kind == JointKind2D::Fixed && joint.common.reference_angle_deg.is_finite() { joint.common.reference_angle_deg = geometry.reference_angle_deg; }
        (!joint.same(before)).then_some((owner, joint))
    }).collect();
    for (owner, joint) in changes { joint.preview(world, owner); }
}
