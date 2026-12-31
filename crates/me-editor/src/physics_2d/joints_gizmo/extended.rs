//! Scene 2D gizmo drawing for Distance, Spring, and Prismatic joints.

use super::{BONE, INACTIVE, Overlay, SENSOR, SOLID, screen};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_base::Vec2;
use me_physics::{EffectiveJointGizmo2D, JointKind2D};
use me_ui::{UiRect, UiTree};
use std::f32::consts::TAU;

pub(super) fn draw(
    tree: &mut UiTree,
    canvas: &Overlay,
    state: &EditorState,
    viewport: UiRect,
    kind: JointKind2D,
    g: EffectiveJointGizmo2D,
    a: Vec2,
    b: Option<Vec2>,
) {
    match kind {
        JointKind2D::Distance => draw_distance(tree, canvas, state, viewport, g, a, b),
        JointKind2D::Spring => draw_spring(tree, canvas, g, a, b),
        JointKind2D::Prismatic => draw_prismatic(tree, canvas, state, viewport, g, a, b),
        JointKind2D::Fixed | JointKind2D::Hinge => {}
    }
}

fn draw_distance(
    tree: &mut UiTree,
    canvas: &Overlay,
    state: &EditorState,
    viewport: UiRect,
    g: EffectiveJointGizmo2D,
    a: Vec2,
    b: Option<Vec2>,
) {
    let Some((b, b_world)) = b.zip(g.world_anchor_b) else { return; };
    let color = if !g.active { INACTIVE } else if g.max_distance_only { pk::WARN } else { SENSOR };
    let dash = !g.active || g.max_distance_only;
    canvas.line(tree, "scene_view::joint_distance_line", a, b, 1.5, color, dash);
    if let Some(dist) = g.target_distance.filter(|d| d.is_finite() && *d > 1e-4) {
        let ring_color = [color[0], color[1], color[2], if g.max_distance_only { 0.45 } else { 0.32 }];
        let ring_pt = |i: u32| {
            let angle = TAU * i as f32 / 24.0;
            screen(state, viewport, b_world + Vec2::new(angle.cos(), angle.sin()) * dist)
        };
        for i in 0..24 {
            canvas.line(tree, "scene_view::joint_distance_ring", ring_pt(i), ring_pt(i + 1), 1.0, ring_color, g.max_distance_only);
        }
        let dir_world = (g.world_anchor_a - b_world).try_normalize().unwrap_or(Vec2::X);
        let mark = screen(state, viewport, b_world + dir_world * dist);
        let screen_dir = (mark - b).try_normalize().unwrap_or(Vec2::X);
        let perp = Vec2::new(-screen_dir.y, screen_dir.x);
        canvas.line(tree, "scene_view::joint_distance_tick", mark - perp * 5.0, mark + perp * 5.0, 2.0, color, false);
    }
}

fn draw_spring(tree: &mut UiTree, canvas: &Overlay, g: EffectiveJointGizmo2D, a: Vec2, b: Option<Vec2>) {
    let Some(b) = b else { return; };
    let color = if g.active { SOLID } else { INACTIVE };
    let delta = b - a;
    let length = delta.length();
    if !length.is_finite() || length < 8.0 {
        canvas.line(tree, "scene_view::joint_spring_coil", a, b, 1.5, color, !g.active);
        return;
    }
    let dir = delta / length;
    let perp = Vec2::new(-dir.y, dir.x);
    let amp = (length * 0.14).clamp(3.0, 6.0);
    let lead = length * 0.12;
    let coils = 6_u32;
    let coil_len = length - lead * 2.0;
    let mut prev = a + dir * lead;
    canvas.line(tree, "scene_view::joint_spring_coil", a, prev, 1.5, color, false);
    for i in 1..coils {
        let t = i as f32 / coils as f32;
        let sign = if i % 2 == 1 { 1.0 } else { -1.0 };
        let next = a + dir * (lead + coil_len * t) + perp * (amp * sign);
        canvas.line(tree, "scene_view::joint_spring_coil", prev, next, 1.5, color, false);
        prev = next;
    }
    let end = b - dir * lead;
    canvas.line(tree, "scene_view::joint_spring_coil", prev, end, 1.5, color, false);
    canvas.line(tree, "scene_view::joint_spring_coil", end, b, 1.5, color, false);
}

fn draw_prismatic(
    tree: &mut UiTree,
    canvas: &Overlay,
    state: &EditorState,
    viewport: UiRect,
    g: EffectiveJointGizmo2D,
    a: Vec2,
    b: Option<Vec2>,
) {
    let origin = g.world_anchor_b.unwrap_or(g.world_anchor_a);
    let axis = g.world_axis_b.unwrap_or(g.world_axis_a).try_normalize().unwrap_or(Vec2::X);
    let color = if g.active { SOLID } else { INACTIVE };
    let cap_color = if g.active { pk::WARN } else { INACTIVE };
    if let Some(limits) = g.linear_limits {
        let lo = screen(state, viewport, origin + axis * limits.min_distance);
        let hi = screen(state, viewport, origin + axis * limits.max_distance);
        canvas.line(tree, "scene_view::joint_prismatic_rail", lo, hi, 2.0, color, !g.active);
        let screen_axis = (screen(state, viewport, origin + axis) - screen(state, viewport, origin))
            .try_normalize()
            .unwrap_or(Vec2::X);
        let perp = Vec2::new(-screen_axis.y, screen_axis.x);
        for end in [lo, hi] {
            canvas.line(tree, "scene_view::joint_prismatic_limit", end - perp * 6.0, end + perp * 6.0, 2.0, cap_color, false);
        }
    } else {
        let lo = screen(state, viewport, origin - axis * 2.0);
        let hi = screen(state, viewport, origin + axis * 2.0);
        canvas.line(tree, "scene_view::joint_prismatic_rail", lo, hi, 1.5, color, true);
    }
    if let Some(b) = b && a.distance(b) > 2.0 {
        canvas.line(tree, "scene_view::joint_prismatic_link", a, b, 1.0, if g.active { BONE } else { INACTIVE }, true);
    }
}
