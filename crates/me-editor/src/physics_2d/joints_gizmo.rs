//! Scene 2D joint geometry and atomic handle drags.

use super::{SENSOR, SOLID, joints::{self, Joint}};
use crate::kit;
use crate::state::{EditorState, FocusPanel};
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_physics::{EffectiveJointGizmo2D, FixedJoint2D, HingeJoint2D, JointKind2D, RigidBody2D, effective_joint_gizmo_2d,
    effective_runtime_joint_gizmo_2d, joint_anchor_world_to_local_2d, wrap_joint_angle_2d};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::f32::consts::TAU;

const RADIUS: f32 = 36.0;
const HIT: f32 = 12.0;
const BONE: [f32; 4] = [SENSOR[0], SENSOR[1], SENSOR[2], 191.0 / 255.0];
const INACTIVE: [f32; 4] = [127.0 / 255.0, 135.0 / 255.0, 150.0 / 255.0, 128.0 / 255.0];
const SECTOR: [f32; 4] = [SOLID[0], SOLID[1], SOLID[2], 41.0 / 255.0];
const ARC: [f32; 4] = [SOLID[0], SOLID[1], SOLID[2], 204.0 / 255.0];
const NEEDLE: [f32; 4] = [1.0, 1.0, 1.0, 230.0 / 255.0];

mod relative;
mod wheel;
pub(super) use wheel::Drag as WheelDrag;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Handle { A, B, Min, Max }

impl Handle {
    fn is_angle(self) -> bool { matches!(self, Self::Min | Self::Max) }

    fn id(self, kind: JointKind2D, owner: Entity) -> String {
        let part = match self { Self::A => "AnchorA", Self::B => "AnchorB", Self::Min => "Min", Self::Max => "Max" };
        format!("P2Handle_{}{part}_{}", joints::prefix(kind), owner.to_bits())
    }
}

pub(crate) struct Drag {
    owner: Entity,
    kind: JointKind2D,
    handle: Handle,
    viewport: UiRect,
    before: Joint,
    origin: Vec2,
    offset: Vec2,
    angle: f32,
    coincident_limits: bool,
}

pub(crate) fn active(state: &EditorState) -> bool { state.physics_ui.joint_drag.is_some() || state.physics_ui.wheel_drag.is_some() }

fn editable(state: &EditorState, app: &App, owner: Entity, kind: JointKind2D) -> bool {
    if state.is_playing || !state.scene_is_2d || state.tile_brush.mode().is_some() || state.selected != Some(owner)
        || state.hidden_entities.contains(&owner.to_bits()) || state.locked_entities.contains(&owner.to_bits())
        || !EditorState::is_entity_active(app, owner) || !app.world.get::<RigidBody2D>(owner).is_some_and(|rb| rb.enabled) { return false; }
    Joint::read(&app.world, owner, kind).is_some_and(|joint| joint.common.enabled
        && joints::scale_valid(&app.world, owner) && joint.target(&app.world).is_none_or(|e| joints::scale_valid(&app.world, e)))
}

fn screen(state: &EditorState, viewport: UiRect, point: Vec2) -> Vec2 {
    crate::rect_tool::screen_at(state, point.extend(0.0), viewport)
}

fn direction(angle: f32) -> Vec2 { Vec2::new(angle.cos(), -angle.sin()) }

fn limit_angle(base: f32, degrees: f32) -> f32 { base + degrees.rem_euclid(360.0).to_radians() }

fn positions(state: &EditorState, viewport: UiRect, g: EffectiveJointGizmo2D) -> [(Handle, Option<Vec2>); 4] {
    let a = screen(state, viewport, g.world_anchor_a);
    let b = g.world_anchor_b.map(|p| screen(state, viewport, p));
    let center = b.unwrap_or(a);
    [
        (Handle::A, Some(a)),
        (Handle::B, b.filter(|_| !g.auto_configure_connected_anchor)),
        (Handle::Min, g.limits.map(|l| center + RADIUS * direction(limit_angle(g.base_angle_rad, l.min_angle_deg)))),
        (Handle::Max, g.limits.map(|l| center + RADIUS * direction(limit_angle(g.base_angle_rad, l.max_angle_deg)))),
    ]
}

pub(crate) fn press(state: &mut EditorState, app: &App, cursor: [f32; 2], viewport: UiRect, hit: Option<&str>) -> bool {
    let Some(owner) = state.selected else { return false; };
    if !viewport.contains(cursor[0], cursor[1]) || active(state) { return false; }
    if hit.is_none_or(|id| id.starts_with("P2Handle_Wheel")) && wheel::press(state, app, owner, cursor, viewport) { return true; }
    let cursor = Vec2::from_array(cursor);
    let mut best = None;
    let mut distance = f32::INFINITY;
    for kind in joints::KINDS {
        if !editable(state, app, owner, kind) { continue; }
        let Some(g) = effective_joint_gizmo_2d(&app.world, owner, kind) else { continue; };
        for (handle, point) in positions(state, viewport, g) {
            let Some(point) = point else { continue; };
            let delta = cursor - point;
            let score = delta.length_squared();
            if delta.abs().max_element() > HIT * 0.5 || score > distance
                || (score == distance && hit.is_none_or(|id| id != handle.id(kind, owner))) { continue; }
            distance = score;
            best = Some((kind, handle, point, g));
        }
    }
    let Some((kind, handle, point, g)) = best else { return false; };
    let Some(before) = Joint::read(&app.world, owner, kind) else { return false; };
    let angle = g.limits.map_or(0.0, |l| if handle == Handle::Min { l.min_angle_deg } else { l.max_angle_deg });
    let coincident_limits = handle.is_angle() && g.limits.is_some_and(|l| l.min_angle_deg == l.max_angle_deg);
    state.physics_ui.joint_drag = Some(Drag { owner, kind, handle, viewport, before, origin: cursor, offset: point - cursor, angle, coincident_limits });
    state.focus_panel = FocusPanel::Scene;
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, cursor: [f32; 2], shift: bool) -> bool {
    if wheel::motion(state, app, cursor) { return true; }
    let Some(mut drag) = state.physics_ui.joint_drag.take() else { return false; };
    if !editable(state, app, drag.owner, drag.kind) {
        drag.before.preview(&mut app.world, drag.owner);
        return true;
    }
    let Some(g) = effective_joint_gizmo_2d(&app.world, drag.owner, drag.kind) else {
        drag.before.preview(&mut app.world, drag.owner);
        return true;
    };
    let cursor = Vec2::from_array(cursor);
    if cursor != drag.origin {
        let mut value = drag.before;
        if drag.handle.is_angle() {
            let center = screen(state, drag.viewport, g.world_anchor_b.unwrap_or(g.world_anchor_a));
            let d = cursor + drag.offset - center;
            if d.length_squared() > f32::EPSILON && let Some(hinge) = value.hinge.as_mut() && let Some(limits) = g.limits {
                let wrapped = wrap_joint_angle_2d((-d.y).atan2(d.x) - g.base_angle_rad).to_degrees();
                let delta = wrap_joint_angle_2d((wrapped - drag.angle.rem_euclid(360.0)).to_radians()).to_degrees();
                drag.angle += delta;
                let angle = if shift { (drag.angle / 15.0).round() * 15.0 } else { drag.angle };
                if drag.coincident_limits && angle != limits.min_angle_deg {
                    drag.handle = if angle < limits.min_angle_deg { Handle::Min } else { Handle::Max };
                    drag.coincident_limits = false;
                }
                if drag.handle == Handle::Min {
                    let upper = if hinge.limits.max_angle_deg.is_finite() { hinge.limits.max_angle_deg } else { limits.max_angle_deg };
                    hinge.limits.min_angle_deg = angle.min(upper);
                } else {
                    hinge.limits.max_angle_deg = angle.max(limits.min_angle_deg);
                }
            }
        } else {
            let world_point = crate::rect_tool::world_at(state, (cursor + drag.offset).to_array(), drag.viewport).truncate();
            if drag.handle == Handle::A {
                if let Some(anchor) = joint_anchor_world_to_local_2d(&app.world, drag.owner, world_point) {
                    value.common.local_anchor_a = anchor;
                    value.align(&app.world, drag.owner, false);
                }
            } else if let Some(target) = value.target(&app.world)
                && let Some(anchor) = joint_anchor_world_to_local_2d(&app.world, target, world_point) {
                value.common.local_anchor_b = anchor;
            }
        }
        value.preview(&mut app.world, drag.owner);
    } else {
        drag.before.preview(&mut app.world, drag.owner);
    }
    state.physics_ui.joint_drag = Some(drag);
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    if wheel::finish(state, app, commit) { return true; }
    let Some(drag) = state.physics_ui.joint_drag.take() else { return false; };
    let after = Joint::read(&app.world, drag.owner, drag.kind);
    let can_commit = commit && editable(state, app, drag.owner, drag.kind);
    drag.before.preview(&mut app.world, drag.owner);
    if can_commit && let Some(after) = after.filter(|after| !after.same(drag.before)) {
        let label = if drag.handle.is_angle() { "Set Hinge Angle Limits 2D" } else { "Move Joint Anchor 2D" };
        super::edit_components(state, app, drag.owner, label, [after.edit()]);
    }
    true
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, [w, h]: [f32; 2]) {
    if !state.scene_is_2d || w <= 0.0 || h <= 0.0 { return; }
    let viewport = UiRect { x: 0.0, y: 0.0, width: w, height: h };
    relative::draw(tree, parent, app, state, viewport);
    let mut pairs = Vec::new();
    if state.show_gizmos {
        pairs.extend(owners::<FixedJoint2D>(&mut app.world).into_iter().map(|e| (e, JointKind2D::Fixed)));
        pairs.extend(owners::<HingeJoint2D>(&mut app.world).into_iter().map(|e| (e, JointKind2D::Hinge)));
    } else if let Some(owner) = state.selected {
        pairs.extend(joints::KINDS.into_iter().map(|kind| (owner, kind)));
    }
    pairs.sort_unstable_by_key(|(owner, kind)| (state.selected == Some(*owner), owner.to_bits(), *kind));
    for (owner, kind) in pairs {
        if state.hidden_entities.contains(&owner.to_bits()) { continue; }
        let geometry = if state.is_playing { effective_runtime_joint_gizmo_2d } else { effective_joint_gizmo_2d };
        let Some(g) = geometry(&app.world, owner, kind) else { continue; };
        if !g.active && state.selected != Some(owner) { continue; }
        let projecting = |point| screen(state, viewport, point);
        let a = projecting(g.world_anchor_a);
        let b = g.world_anchor_b.map(projecting);
        let canvas = Overlay { parent, bounds: Vec2::new(w, h), transparent: false };
        let bone = if g.active { BONE } else { INACTIVE };
        let dash = !g.active;
        canvas.line(tree, "scene_view::joint_bone", projecting(g.center_a), a, 1.5, bone, dash);
        if let Some((b, center_b)) = b.zip(g.center_b) {
            canvas.line(tree, "scene_view::joint_bone", projecting(center_b), b, 1.5, bone, dash);
            if g.world_anchor_a.distance(g.world_anchor_b.unwrap()) > 1e-3 {
                canvas.line(tree, "scene_view::joint_gap", a, b, 1.5, pk::WARN, true);
            }
            if g.auto_configure_connected_anchor && state.selected == Some(owner) {
                let point = |i| b + direction(TAU * i as f32 / 16.0) * 5.0;
                let color = [pk::WARN[0], pk::WARN[1], pk::WARN[2], 0.55];
                for i in 0..16 { canvas.line(tree, "scene_view::joint_auto_anchor", point(i), point(i + 1), 1.0, color, false); }
            }
        }
        if state.selected == Some(owner) && let Some(limits) = g.limits {
            let center = b.unwrap_or(a);
            let lo = limit_angle(g.base_angle_rad, limits.min_angle_deg);
            let sweep = (limits.max_angle_deg.to_radians() - limits.min_angle_deg.to_radians()).clamp(0.0, TAU);
            canvas.sector(tree, center, lo, sweep, g.angle_a_rad);
        }
        if !editable(state, app, owner, kind) { continue; }
        for (handle, point) in positions(state, viewport, g).into_iter().rev() {
            let Some(point) = point else { continue; };
            let id = handle.id(kind, owner);
            let captured = state.physics_ui.joint_drag.as_ref().filter(|d| d.owner == owner && d.kind == kind && d.handle == handle);
            canvas.handle(tree, &id, handle, point, captured.is_some() || state.hovered == id);
            if let Some(drag) = captured && let Some(limits) = g.limits && drag.handle.is_angle() {
                let (name, angle) = if handle == Handle::Min { ("Min", limits.min_angle_deg) } else { ("Max", limits.max_angle_deg) };
                let pos = (point + Vec2::new(9.0, -25.0)).clamp(Vec2::ZERO, (canvas.bounds - Vec2::new(108.0, 20.0)).max(Vec2::ZERO));
                let label = kit::text(tree, "scene_view::joint_angle_value", &format!("{name}: {angle:.1}°"), 11.0, pk::HI, FontKind::Sans, Some(108.0));
                tree.set_style(label, UiStyle { absolute_pos: Some(pos.to_array()), height: Some(20.0), overlay: true,
                    fill_color: pk::POPOVER, padding: 4.0, corner_radius: 4.0, ..tree.get(label).unwrap().style });
                tree.add_child(parent, label);
            }
        }
    }
    wheel::draw(tree, parent, app, state, viewport);
}

fn owners<T: me_ecs::Component>(world: &mut World) -> Vec<Entity> {
    world.query_filtered::<Entity, me_ecs::With<T>>().iter(world).collect()
}

struct Overlay { parent: UiNodeId, bounds: Vec2, transparent: bool }

impl Overlay {
    fn rect(&self, tree: &mut UiTree, id: &str, pos: Vec2, size: Vec2, color: [f32; 4]) {
        let min = pos.max(Vec2::ZERO);
        let size = (pos + size).min(self.bounds) - min;
        if !pos.is_finite() || size.min_element() <= 0.0 { return; }
        let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(min.to_array()), width: Some(size.x), height: Some(size.y),
            overlay: true, hit_test_transparent: self.transparent, fill_color: color, corner_radius: 0.0, ..Default::default() });
        tree.add_child(self.parent, node);
    }

    fn line(&self, tree: &mut UiTree, id: &str, from: Vec2, to: Vec2, width: f32, color: [f32; 4], dash: bool) {
        let delta = to - from;
        let length = delta.length();
        if !length.is_finite() || length <= f32::EPSILON { return; }
        let half = width * 0.5;
        let Some([start, end]) = super::wireframe::clip_segment(from + Vec2::splat(half), delta, self.bounds + Vec2::splat(width)) else { return; };
        let mut distance = start * length;
        let limit = end * length;
        while distance < limit {
            let phase = if dash { distance.rem_euclid(8.0) } else { 0.0 };
            let stop = if dash { (distance + 4.0 - phase).min(limit) } else { limit };
            if stop > distance {
                let a = from + delta * (distance / length);
                let b = from + delta * (stop / length);
                let d = b - a;
                let horizontal = d.x.abs() >= d.y.abs();
                let count = if d.x.abs().min(d.y.abs()) < 0.01 { 1 } else { d.abs().max_element().ceil() as u32 };
                for i in 0..count {
                    let p = a + d * (i as f32 / count as f32);
                    let q = p + d / count as f32;
                    let normal = if horizontal { Vec2::new(0.0, half) } else { Vec2::new(half, 0.0) };
                    self.rect(tree, id, p.min(q) - normal, (q - p).abs() + normal * 2.0, color);
                }
            }
            let next = if dash { distance + 8.0 - phase } else { limit };
            if next <= distance { break; }
            distance = next;
        }
    }

    fn sector(&self, tree: &mut UiTree, center: Vec2, begin: f32, sweep: f32, needle: f32) {
        let inside = |x: i32, y: i32| {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            p.length_squared() <= RADIUS * RADIUS && ((-p.y).atan2(p.x) - begin).rem_euclid(TAU) <= sweep
        };
        let radius = RADIUS as i32;
        if sweep > 0.0 && center.is_finite() && center.cmpge(Vec2::splat(-RADIUS)).all() && center.cmple(self.bounds + Vec2::splat(RADIUS)).all() {
            for y in -radius..radius {
                let mut start = None;
                for x in -radius..=radius {
                    if x < radius && inside(x, y) { start.get_or_insert(x); }
                    else if let Some(first) = start.take() {
                        self.rect(tree, "scene_view::hinge_sector", center + Vec2::new(first as f32, y as f32), Vec2::new((x - first) as f32, 1.0), SECTOR);
                    }
                }
            }
        }
        let slices = (sweep * RADIUS / 3.0).ceil().max(1.0) as u32;
        let at = |angle| center + RADIUS * direction(angle);
        for i in 0..slices {
            self.line(tree, "scene_view::hinge_sector", at(begin + sweep * i as f32 / slices as f32),
                at(begin + sweep * (i + 1) as f32 / slices as f32), 1.5, ARC, false);
        }
        for angle in [begin, begin + sweep] {
            self.line(tree, "scene_view::hinge_sector", center, at(angle), 1.5, SOLID, false);
            if sweep == 0.0 { break; }
        }
        self.line(tree, "scene_view::hinge_needle", center, at(needle), 2.0, NEEDLE, false);
    }

    fn handle(&self, tree: &mut UiTree, id: &str, handle: Handle, point: Vec2, hover: bool) {
        let color = if hover { [1.0; 4] } else { match handle { Handle::A => SENSOR, Handle::B => pk::WARN, _ => SOLID } };
        let visual = format!("{id}::visual");
        match handle {
            Handle::A => {
                for (x, y, w, h) in [(-4., -4., 8., 1.), (-4., 3., 8., 1.), (-4., -3., 1., 6.), (3., -3., 1., 6.), (-2., -0.5, 4., 1.), (-0.5, -2., 1., 4.)] {
                    self.rect(tree, &visual, point + Vec2::new(x, y), Vec2::new(w, h), color);
                }
            }
            Handle::B => {
                for y in 0..8 {
                    let width = (4 - (y - 4_i32).abs()).max(1) * 2;
                    self.rect(tree, &visual, point + Vec2::new(-(width as f32) * 0.5, y as f32 - 4.0), Vec2::new(width as f32, 1.0), color);
                }
            }
            _ => self.rect(tree, &visual, point - Vec2::splat(3.5), Vec2::splat(7.0), color),
        }
        self.rect(tree, id, point - Vec2::splat(HIT / 2.0), Vec2::splat(HIT), [0.0; 4]);
    }
}
