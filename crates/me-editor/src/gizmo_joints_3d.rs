//! Scene 3D joint lines, handle picking and single-transaction editing.

use super::joints::{self, Joint};
use crate::{gizmo_drag::{gizmo_scale_at, scene_ray}, state::{EditorState, FocusedInput}};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, spatial_bvh::Ray3};
use me_physics::{
    ConfigurableJoint3D, DistanceJoint3D, EffectiveJointGizmo3D, FixedJoint3D, HingeJoint3D,
    JointKind3D, JointMotion3D, PhysicsWorld3D, PrismaticJoint3D, RigidBody3D, SpringJoint3D,
    joint_anchor_world_to_local_3d,
};
use me_render::{ColliderOutline3D, ColliderOutlineShape3D, ray_line_closest, ray_plane_intersect};
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, MouseButton};

const CYAN: [f32; 4] = [0.22, 0.74, 0.97, 1.0];
const AMBER: [f32; 4] = [0.96, 0.65, 0.14, 1.0];
const ORANGE: [f32; 4] = [1.0, 0.62, 0.23, 1.0];
const GREEN: [f32; 4] = [0.34, 0.89, 0.54, 1.0];
const BLUE: [f32; 4] = [0.30, 0.60, 1.0, 1.0];
const GREY: [f32; 4] = [0.50, 0.53, 0.59, 1.0];
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

#[derive(Clone, Copy)]
enum Handle { Limit(bool), Axis, Anchor { connected: bool, axis: Option<Vec3> } }

pub(super) struct Drag {
    owner: Entity,
    kind: JointKind3D,
    before: Joint,
    preview: Joint,
    handle: Handle,
    geometry: EffectiveJointGizmo3D,
    viewport: UiRect,
    start: Ray3,
    normal: Vec3,
    scale: f32,
}

pub(crate) fn tool_active(state: &EditorState) -> bool {
    !state.scene_is_2d && !state.scene_is_iso && !state.is_playing && state.physics_3d_ui.joints.tool.is_some_and(|(owner, _)| state.selected == Some(owner))
}

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) {
    finish(state, app, false);
    state.physics_3d_ui.joints.tool = None;
}

fn segment(lines: &mut Vec<ColliderOutline3D>, from: Vec3, to: Vec3, color: [f32; 4], selected: bool) {
    if from.is_finite() && to.is_finite() {
        lines.push(ColliderOutline3D { shape: ColliderOutlineShape3D::Segment { to, color }, center: from, rotation: me_base::Quat::IDENTITY, sensor: false, selected });
    }
}

fn dashed(lines: &mut Vec<ColliderOutline3D>, a: Vec3, b: Vec3, color: [f32; 4], selected: bool) {
    for i in 0..5 { segment(lines, a.lerp(b, i as f32 / 5.0), a.lerp(b, (i as f32 + 0.5) / 5.0), color, selected); }
}

fn ortho_pair(dir: Vec3) -> (Vec3, Vec3) {
    let ref_axis = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = dir.cross(ref_axis).normalize_or_zero();
    (u, dir.cross(u).normalize_or_zero())
}

fn crosshair(lines: &mut Vec<ColliderOutline3D>, point: Vec3, half: f32, color: [f32; 4], selected: bool) {
    for axis in AXES { segment(lines, point - axis * half, point + axis * half, color, selected); }
}

fn radial(g: EffectiveJointGizmo3D, angle: f32) -> Vec3 {
    let frame = g.world_frame_b.unwrap_or(g.world_frame_a);
    frame * Vec3::new(0.0, angle.to_radians().cos(), angle.to_radians().sin())
}

fn draw_axis_arrow(lines: &mut Vec<ColliderOutline3D>, g: EffectiveJointGizmo3D, s: f32, selected: bool) {
    let a = g.world_anchor_a;
    let axis_tip = a + g.world_axis_a * s * 0.85;
    segment(lines, a, axis_tip, if g.active { ORANGE } else { GREY }, selected);
    let wing = (g.world_frame_a * Vec3::Y) * s * 0.08;
    let base = axis_tip - g.world_axis_a * s * 0.18;
    segment(lines, axis_tip, base + wing, ORANGE, selected);
    segment(lines, axis_tip, base - wing, ORANGE, selected);
}

fn handles(g: EffectiveJointGizmo3D, kind: JointKind3D, scale: f32) -> Vec<(Handle, Vec3)> {
    let mut result = Vec::new();
    match kind {
        JointKind3D::Hinge => {
            if let (Some(limits), Some(b)) = (g.limits, g.world_anchor_b) {
                result.push((Handle::Limit(false), b + radial(g, limits.min_angle_deg) * scale * 0.55));
                result.push((Handle::Limit(true), b + radial(g, limits.max_angle_deg) * scale * 0.55));
            }
            result.push((Handle::Axis, g.world_anchor_a + g.world_axis_a * scale * 0.85));
        }
        JointKind3D::Prismatic => {
            let slide = g.world_axis_b.unwrap_or(g.world_axis_a);
            if let (Some(limits), Some(b)) = (g.linear_limits, g.world_anchor_b) {
                result.push((Handle::Limit(false), b + slide * limits.min_distance));
                result.push((Handle::Limit(true), b + slide * limits.max_distance));
            }
            result.push((Handle::Axis, g.world_anchor_a + g.world_axis_a * scale * 0.85));
        }
        JointKind3D::Fixed | JointKind3D::Distance | JointKind3D::Spring | JointKind3D::Configurable => {}
    }
    for (connected, point, basis, length) in [(false, Some(g.world_anchor_a), Some(g.world_frame_a), 0.45), (true, g.world_anchor_b, g.world_frame_b, 0.40)] {
        let (Some(point), Some(basis)) = (point, basis) else { continue };
        if connected && g.auto_configure_connected_anchor { continue; }
        result.push((Handle::Anchor { connected, axis: None }, point));
        for axis in AXES { let axis = basis * axis; result.push((Handle::Anchor { connected, axis: Some(axis) }, point + axis * scale * length)); }
    }
    result
}

pub(super) fn outlines(app: &App, state: &EditorState) -> Vec<ColliderOutline3D> {
    if state.scene_is_2d || state.scene_is_iso { return Vec::new(); }
    let Some(mut query) = app.world.try_query::<(
        Entity,
        Option<&FixedJoint3D>,
        Option<&HingeJoint3D>,
        Option<&DistanceJoint3D>,
        Option<&SpringJoint3D>,
        Option<&PrismaticJoint3D>,
        Option<&ConfigurableJoint3D>,
    )>() else { return Vec::new() };
    let mut owners: Vec<_> = query.iter(&app.world).filter(|(e, f, h, d, s, p, c)| {
        (f.is_some() || h.is_some() || d.is_some() || s.is_some() || p.is_some() || c.is_some())
            && !state.hidden_entities.contains(&e.to_bits())
            && (state.selected == Some(*e) || state.show_gizmos && EditorState::is_entity_active(app, *e))
    }).collect();
    owners.sort_unstable_by_key(|(entity, ..)| (state.selected != Some(*entity), entity.to_bits()));
    let mut lines = Vec::new();
    for (owner, f, h, d, s, p, c) in owners {
        let selected = state.selected == Some(owner);
        let entries = [
            (f.is_some(), JointKind3D::Fixed),
            (h.is_some(), JointKind3D::Hinge),
            (d.is_some(), JointKind3D::Distance),
            (s.is_some(), JointKind3D::Spring),
            (p.is_some(), JointKind3D::Prismatic),
            (c.is_some(), JointKind3D::Configurable),
        ];
        for (present, kind) in entries {
            if !present { continue; }
            let Some(g) = joints::evaluate(&app.world, owner, kind, state.is_playing) else { continue };
            let sc = gizmo_scale_at(state, g.world_anchor_a);
            let a = g.world_anchor_a;
            for (center, point, color) in [(Some(g.center_a), Some(a), CYAN), (g.center_b, g.world_anchor_b, AMBER)] {
                let (Some(center), Some(point)) = (center, point) else { continue };
                if g.active { segment(&mut lines, center, point, color, selected); }
                else { dashed(&mut lines, center, point, GREY, selected); }
            }
            if !matches!(kind, JointKind3D::Distance | JointKind3D::Spring)
                && let Some(b) = g.world_anchor_b.filter(|b| b.distance(a) > 0.001)
            {
                dashed(&mut lines, a, b, AMBER, selected);
            }
            match kind {
                JointKind3D::Fixed => {
                    for (point, frame, color) in [(Some(a), Some(g.world_frame_a), CYAN), (g.world_anchor_b, g.world_frame_b, AMBER)] {
                        if let (Some(point), Some(frame)) = (point, frame) {
                            for axis in AXES { let dir = frame * axis * (0.14 * sc); segment(&mut lines, point - dir, point + dir, if g.active { color } else { GREY }, selected); }
                        }
                    }
                }
                JointKind3D::Hinge => {
                    draw_axis_arrow(&mut lines, g, sc, selected);
                    if let (Some(b), Some(limits)) = (g.world_anchor_b, g.limits) {
                        let step = (limits.max_angle_deg - limits.min_angle_deg) / 24.0;
                        let at = |i: u32| b + radial(g, limits.min_angle_deg + i as f32 * step) * (sc * 0.55);
                        for i in 0..24 { segment(&mut lines, at(i), at(i + 1), GREEN, selected); }
                        segment(&mut lines, b, at(0), GREEN, selected);
                        segment(&mut lines, b, at(24), GREEN, selected);
                        if let Some(angle) = app.world.get_resource::<PhysicsWorld3D>().and_then(|phys| phys.hinge_angle_deg(owner)).filter(|_| state.is_playing) {
                            let near_limit = (angle - limits.min_angle_deg).abs() <= 1.0 || (angle - limits.max_angle_deg).abs() <= 1.0;
                            segment(&mut lines, b, b + radial(g, angle) * sc * 0.55, if near_limit { AMBER } else { [1.0; 4] }, selected);
                        }
                    }
                }
                JointKind3D::Distance => {
                    crosshair(&mut lines, a, 0.10 * sc, if g.active { CYAN } else { GREY }, selected);
                    if let Some(b) = g.world_anchor_b {
                        crosshair(&mut lines, b, 0.10 * sc, if g.active { AMBER } else { GREY }, selected);
                        let diff = b - a;
                        let dist = diff.length();
                        let target_d = g.target_distance.unwrap_or(dist);
                        let color = if !g.active { GREY } else if dist > target_d + 0.005 { AMBER } else { GREEN };
                        if g.max_distance_only { dashed(&mut lines, a, b, color, selected); }
                        else { segment(&mut lines, a, b, color, selected); }
                        if dist > 0.001 && target_d > 0.001 {
                            let dir = diff / dist;
                            let (u, v) = ortho_pair(dir);
                            let mark = a + dir * target_d;
                            segment(&mut lines, mark - u * 0.12 * sc, mark + u * 0.12 * sc, color, selected);
                            segment(&mut lines, mark - v * 0.12 * sc, mark + v * 0.12 * sc, color, selected);
                        }
                    }
                }
                JointKind3D::Spring => {
                    crosshair(&mut lines, a, 0.10 * sc, if g.active { CYAN } else { GREY }, selected);
                    if let Some(b) = g.world_anchor_b {
                        crosshair(&mut lines, b, 0.10 * sc, if g.active { AMBER } else { GREY }, selected);
                        let diff = b - a;
                        let len = diff.length();
                        if len > 0.001 {
                            let dir = diff / len;
                            let (u, v) = ortho_pair(dir);
                            let color = if !g.active { GREY } else if g.target_distance.is_some_and(|t| len > t + 0.005) { AMBER } else { CYAN };
                            let steps = 24usize;
                            let amp = (0.10 * sc).min(len * 0.25);
                            let mut prev = a;
                            for i in 1..=steps {
                                let t = i as f32 / steps as f32;
                                let taper = (t * std::f32::consts::PI).sin();
                                let theta = t * 6.0 * std::f32::consts::TAU;
                                let pt = a + dir * (len * t) + (u * theta.cos() + v * theta.sin()) * (amp * taper);
                                segment(&mut lines, prev, pt, color, selected);
                                prev = pt;
                            }
                        }
                    }
                }
                JointKind3D::Prismatic => {
                    draw_axis_arrow(&mut lines, g, sc, selected);
                    let slide = g.world_axis_b.unwrap_or(g.world_axis_a);
                    let origin = g.world_anchor_b.unwrap_or(a);
                    let (u, v) = ortho_pair(slide);
                    if let Some(limits) = g.linear_limits {
                        let p_min = origin + slide * limits.min_distance;
                        let p_max = origin + slide * limits.max_distance;
                        segment(&mut lines, p_min, p_max, GREEN, selected);
                        for cap in [p_min, p_max] {
                            segment(&mut lines, cap - u * 0.14 * sc, cap + u * 0.14 * sc, GREEN, selected);
                            segment(&mut lines, cap - v * 0.14 * sc, cap + v * 0.14 * sc, GREEN, selected);
                        }
                        if state.is_playing
                            && let Some(pos) = app.world.get_resource::<PhysicsWorld3D>().and_then(|phys| phys.prismatic_position(owner))
                        {
                            let near = (pos - limits.min_distance).abs() <= 0.01 || (pos - limits.max_distance).abs() <= 0.01;
                            let mark = origin + slide * pos;
                            let m_color = if near { AMBER } else { [1.0; 4] };
                            segment(&mut lines, mark - u * 0.16 * sc, mark + u * 0.16 * sc, m_color, selected);
                            segment(&mut lines, mark - v * 0.16 * sc, mark + v * 0.16 * sc, m_color, selected);
                        }
                    } else {
                        dashed(&mut lines, origin - slide * sc, origin + slide * sc, if g.active { CYAN } else { GREY }, selected);
                    }
                }
                JointKind3D::Configurable => {
                    let frame = g.world_frame_a;
                    let basis = [frame * Vec3::X, frame * Vec3::Y, frame * Vec3::Z];
                    let axis_colors = [ORANGE, GREEN, BLUE];
                    for (dir, color) in basis.into_iter().zip(axis_colors) {
                        segment(&mut lines, a, a + dir * (0.65 * sc), if g.active { color } else { GREY }, selected);
                    }
                    if let Some(cfg) = c {
                        let origin = g.world_anchor_b.unwrap_or(a);
                        let lim_frame = g.world_frame_b.unwrap_or(g.world_frame_a);
                        let lim_basis = [lim_frame * Vec3::X, lim_frame * Vec3::Y, lim_frame * Vec3::Z];
                        let specs = [
                            (cfg.x_motion, cfg.linear_limit_x, 0),
                            (cfg.y_motion, cfg.linear_limit_y, 1),
                            (cfg.z_motion, cfg.linear_limit_z, 2),
                        ];
                        for (motion, lim, i) in specs {
                            if motion != JointMotion3D::Limited { continue; }
                            let dir = lim_basis[i];
                            let u = lim_basis[(i + 1) % 3];
                            let v = lim_basis[(i + 2) % 3];
                            let p_min = origin + dir * lim.min;
                            let p_max = origin + dir * lim.max;
                            segment(&mut lines, p_min, p_max, axis_colors[i], selected);
                            for cap in [p_min, p_max] {
                                segment(&mut lines, cap - u * 0.12 * sc, cap + u * 0.12 * sc, axis_colors[i], selected);
                                segment(&mut lines, cap - v * 0.12 * sc, cap + v * 0.12 * sc, axis_colors[i], selected);
                            }
                        }
                    }
                }
            }
            if tool_active(state) && state.physics_3d_ui.joints.tool == Some((owner, kind)) {
                for (handle, tip) in handles(g, kind, sc) {
                    match handle {
                        Handle::Anchor { connected, axis: Some(_) } => segment(&mut lines, if connected { g.world_anchor_b.unwrap_or(a) } else { a }, tip, if connected { AMBER } else { CYAN }, true),
                        _ => crosshair(&mut lines, tip, 0.035 * sc, CYAN, true),
                    }
                }
            }
        }
    }
    lines
}

fn screen(state: &EditorState, viewport: UiRect, point: Vec3) -> Option<Vec2> {
    let camera = state.build_scene_camera((viewport.width / viewport.height.max(1.0)).max(0.25));
    let clip = camera.proj * camera.view * point.extend(1.0);
    if !clip.is_finite() || clip.w <= 0.0 { return None; }
    Some(Vec2::new(viewport.x + (clip.x / clip.w + 1.0) * viewport.width * 0.5,
        viewport.y + (1.0 - clip.y / clip.w) * viewport.height * 0.5))
}

fn hit(state: &EditorState, rect: UiRect, cursor: [f32; 2], g: EffectiveJointGizmo3D, kind: JointKind3D, s: f32) -> Option<Handle> {
    handles(g, kind, s).into_iter().enumerate().filter_map(|(index, (handle, pos))| {
        let distance = screen(state, rect, pos)?.distance_squared(Vec2::from_array(cursor));
        let group = match handle { Handle::Limit(_) => 0, Handle::Axis => 1, Handle::Anchor { connected: false, .. } => 2, Handle::Anchor { connected: true, .. } => 3 };
        (distance <= 100.0).then_some((group, distance, index, handle))
    }).min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))).map(|(_, _, _, handle)| handle)
}

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, cursor: [f32; 2], button: MouseButton, input: ElementState) -> bool {
    if state.physics_3d_ui.joints.drag.is_some() {
        if button == MouseButton::Right && input.is_pressed() { finish(state, app, false); }
        if button == MouseButton::Left && !input.is_pressed() { finish(state, app, true); }
        return true;
    }
    if button != MouseButton::Left || !input.is_pressed() || !tool_active(state) || state.open_menu != crate::state::OpenMenu::None || state.focused_input != FocusedInput::None { return false; }
    if crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]) != "scene_view" { return false; }
    let Some(viewport) = crate::workspace::find_rect(tree, "scene_view") else { return false };
    let Some((owner, kind)) = state.physics_3d_ui.joints.tool else { return false };
    let Some(before) = Joint::read(&app.world, owner, kind).filter(|joint| joint.enabled()) else { return false };
    if !EditorState::is_entity_active(app, owner) || !app.world.get::<RigidBody3D>(owner).is_some_and(|rb| rb.enabled) { return false; }
    let Some(geometry) = joints::evaluate(&app.world, owner, kind, false) else { return false };
    let scale = gizmo_scale_at(state, geometry.world_anchor_a);
    let Some(handle) = hit(state, viewport, cursor, geometry, kind, scale) else { return false };
    let (camera_pos, camera_rotation) = state.scene_camera_pose();
    let normal = (geometry.world_anchor_a - camera_pos).try_normalize().unwrap_or(camera_rotation * Vec3::NEG_Z);
    state.physics_3d_ui.joints.drag = Some(Drag { owner, kind, before, preview: before, handle, geometry, viewport,
        start: scene_ray(state, cursor, viewport), normal, scale });
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, cursor: [f32; 2], snap: bool, angle_snap: bool) -> bool {
    let Some(mut drag) = state.physics_3d_ui.joints.drag.take() else { return false };
    if Joint::read(&app.world, drag.owner, drag.kind) != Some(drag.preview) { return true; }
    if !tool_active(state) || joints::evaluate(&app.world, drag.owner, drag.kind, false).is_none() {
        drag.before.set(&mut app.world, drag.owner);
        return true;
    }
    let ray = scene_ray(state, cursor, drag.viewport);
    let mut next = drag.preview;
    let g = drag.geometry;
    match drag.handle {
        Handle::Anchor { connected, axis } => {
            let point = if connected { g.world_anchor_b.unwrap() } else { g.world_anchor_a };
            let position = if let Some(axis) = axis {
                let start = ray_line_closest(drag.start, point, axis).0;
                let delta = ray_line_closest(ray, point, axis).0 - start;
                Some(point + axis * if snap { (delta * 10.0).round() / 10.0 } else { delta })
            } else { ray_plane_intersect(ray, point, drag.normal).zip(ray_plane_intersect(drag.start, point, drag.normal)).map(|(now, start)| point + now - start) };
            let entity = if connected { joints::target(next.binding()) } else { Some(drag.owner) };
            if let Some((entity, position)) = entity.zip(position) && let Some(local) = joint_anchor_world_to_local_3d(&app.world, entity, position) { next.set_anchor(connected, local); }
        }
        Handle::Axis => {
            let origin = g.world_anchor_a;
            let offset = ray.origin - origin;
            let b = offset.dot(ray.direction);
            let disc = b * b - offset.length_squared() + (drag.scale * 0.85).powi(2);
            let hit = if disc >= 0.0 && -b - disc.sqrt() >= 0.0 { Some(ray.origin + ray.direction * (-b - disc.sqrt())) }
                else { ray_plane_intersect(ray, origin, drag.normal) };
            if let Some(point) = hit && let Some(local) = joint_anchor_world_to_local_3d(&app.world, drag.owner, point)
                && let Some(base) = joint_anchor_world_to_local_3d(&app.world, drag.owner, origin)
            {
                let axis = (Vec3::from_array(local) - Vec3::from_array(base)).normalize_or_zero();
                if axis != Vec3::ZERO {
                    let snapped = AXES.into_iter().flat_map(|d| [d, -d]).find(|&d| angle_snap && d.dot(axis) > 8.0_f32.to_radians().cos());
                    let chosen = snapped.unwrap_or(axis).to_array();
                    match &mut next {
                        Joint::Hinge(hinge) => hinge.local_axis_a = chosen,
                        Joint::Prismatic(prismatic) => prismatic.local_axis_a = chosen,
                        _ => {}
                    }
                }
            }
        }
        Handle::Limit(max) => match &mut next {
            Joint::Hinge(hinge) => {
                let origin = g.world_anchor_b.unwrap_or(g.world_anchor_a);
                let frame = g.world_frame_b.unwrap_or(g.world_frame_a);
                if let Some(point) = ray_plane_intersect(ray, origin, frame * Vec3::X) {
                    let direction = frame.conjugate() * (point - origin);
                    let mut angle = direction.z.atan2(direction.y).to_degrees();
                    if angle_snap { angle = (angle / 15.0).round() * 15.0; }
                    if max { hinge.limits.max_angle_deg = angle.max(hinge.limits.min_angle_deg); }
                    else { hinge.limits.min_angle_deg = angle.min(hinge.limits.max_angle_deg); }
                }
            }
            Joint::Prismatic(prismatic) => {
                let origin = g.world_anchor_b.unwrap_or(g.world_anchor_a);
                let slide = g.world_axis_b.unwrap_or(g.world_axis_a);
                let mut dist = ray_line_closest(ray, origin, slide).0;
                if snap { dist = (dist * 10.0).round() / 10.0; }
                if max { prismatic.limits.max_distance = dist.max(prismatic.limits.min_distance); }
                else { prismatic.limits.min_distance = dist.min(prismatic.limits.max_distance); }
            }
            _ => {}
        },
    }
    next.set(&mut app.world, drag.owner);
    drag.preview = next;
    state.physics_3d_ui.joints.drag = Some(drag);
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, apply: bool) -> bool {
    let Some(drag) = state.physics_3d_ui.joints.drag.take() else { return false };
    if Joint::read(&app.world, drag.owner, drag.kind) != Some(drag.preview) { return true; }
    let valid = tool_active(state) && joints::evaluate(&app.world, drag.owner, drag.kind, false).is_some();
    drag.before.set(&mut app.world, drag.owner);
    if apply && valid { joints::commit_joint(app, state, drag.owner, drag.before, drag.preview); }
    true
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn verify_anchor_drag(state: &mut EditorState, app: &mut App) -> Result<(), String> {
    use me_ui::{UiStyle, WidgetKind};
    let (owner, kind) = state.physics_3d_ui.joints.tool.ok_or("Edit Joint tool was not activated")?;
    let geometry = joints::evaluate(&app.world, owner, kind, false).ok_or("missing drag fixture geometry")?;
    let before = Joint::read(&app.world, owner, kind).ok_or("missing drag fixture joint")?;
    state.cam_target = geometry.world_anchor_a;
    state.cam_distance = 5.0;
    let mut tree = UiTree::new();
    let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(880.0, 640.0);
    let viewport = crate::workspace::find_rect(&tree, "scene_view").ok_or("missing scene viewport")?;
    let at = screen(state, viewport, geometry.world_anchor_a).ok_or("anchor is outside the camera frustum")?.to_array();
    let history = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
    let count = history(app);
    let dirty = state.scene_dirty;
    for commit in [false, true] {
        if !pointer(state, app, &tree, at, MouseButton::Left, ElementState::Pressed) { return Err("anchor missed the joint handle".into()); }
        for step in 1..=10 { motion(state, app, [at[0] + step as f32 * 4.0, at[1] + step as f32], false, false); }
        if Joint::read(&app.world, owner, kind) == Some(before) || history(app) != count || state.scene_dirty != dirty { return Err("drag did not preview without committing".into()); }
        if commit { pointer(state, app, &tree, at, MouseButton::Left, ElementState::Released); }
        else {
            finish(state, app, false);
            if Joint::read(&app.world, owner, kind) != Some(before) || history(app) != count || state.scene_dirty != dirty { return Err("cancel did not restore the drag baseline".into()); }
        }
    }
    let after = Joint::read(&app.world, owner, kind);
    if after == Some(before) || history(app) != count + 1 { return Err("drag release must commit exactly one joint edit".into()); }
    state.undo(app).ok_or("drag Undo failed")?;
    if Joint::read(&app.world, owner, kind) != Some(before) { return Err("drag Undo did not restore the anchor".into()); }
    state.redo(app).ok_or("drag Redo failed")?;
    if Joint::read(&app.world, owner, kind) != after { return Err("drag Redo did not restore the edited anchor".into()); }
    Ok(())
}
