//! Scene-only Sprite IK pose feedback and target handles.
use crate::{kit, state::{EditorState, FocusPanel}, theme_ext::{hex, pk}};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::Entity;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

mod input;
mod pose;
#[cfg(test)]
mod tests;
pub(crate) use input::{IkSceneDragSession, cancel_if_hidden, finish, preview_translation};
pub(crate) use pose::{animated_pose, host_for_deleted_target, model as preview_model, preview_target};

pub(crate) const STROKE: &str = "scene_view::ik2d_stroke";
const TARGET: &str = "scene_view::ik_target_";
const ROTATE: &str = "scene_view::ik_rot_";
const GREEN: [f32; 4] = hex(0x2FBF71);
const CYAN: [f32; 4] = hex(0x38BDF8);
const AMBER: [f32; 4] = hex(0xF5A524);
const RED: [f32; 4] = hex(0xF04D58);
const PINK: [f32; 4] = hex(0xF0507A);
const BLUE: [f32; 4] = hex(0x56B8F5);
const WHITE: [f32; 4] = hex(0xFFFFFF);

fn enabled(state: &EditorState) -> bool {
    state.scene_is_2d && state.show_gizmos && state.ik2d_show_gizmos && !state.tools.frame_dbg.frozen(0)
}

pub(crate) fn is_handle(name: &str) -> bool {
    name.strip_prefix(TARGET).or_else(|| name.strip_prefix(ROTATE)).is_some_and(|key| !key.contains("::"))
}

fn faded(mut color: [f32; 4], alpha: f32) -> [f32; 4] {
    color[3] *= alpha;
    color
}

fn offset(angle: f32, radius: f32) -> Vec2 { Vec2::new(angle.cos(), angle.sin()) * radius }

struct Draw<'a> {
    tree: &'a mut UiTree,
    parent: UiNodeId,
    viewport: UiRect,
    alpha: f32,
}

impl Draw<'_> {
    fn child(&mut self, parent: UiNodeId, size: f32) -> Draw<'_> {
        Draw { tree: self.tree, parent, viewport: UiRect { x: 0.0, y: 0.0, width: size, height: size }, alpha: self.alpha }
    }

    fn line(&mut self, a: Vec2, b: Vec2, color: [f32; 4], width: f32, dashed: bool) {
        crate::rect_tool_layout::named_stroke_segment(self.tree, self.parent, self.viewport, [a, b], faded(color, self.alpha), width, dashed, STROKE);
    }

    fn arc(&mut self, steps: usize, range: [f32; 2], point: impl Fn(f32) -> Vec2, color: [f32; 4], width: f32, dashed: bool) {
        let mut last = point(range[0]);
        for i in 1..=steps {
            let next = point(range[0] + (range[1] - range[0]) * i as f32 / steps as f32);
            if !dashed || i % 3 != 0 { self.line(last, next, color, width, false); }
            last = next;
        }
    }

    fn rect(&mut self, name: &str, center: Vec2, side: f32, fill: [f32; 4], border: [f32; 4], interactive: bool) -> UiNodeId {
        let id = self.tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some((center - Vec2::splat(side * 0.5)).to_array()), width: Some(side), height: Some(side),
            overlay: true, fill_color: faded(fill, self.alpha), border_color: faded(border, self.alpha),
            border_width: if border[3] > 0.0 { 1.0 } else { 0.0 }, corner_radius: 0.0, hit_test_transparent: !interactive, ..Default::default()
        });
        self.tree.add_child(self.parent, id);
        id
    }

    fn badge(&mut self, point: Vec2, label: &str, color: [f32; 4]) {
        self.badge_avoiding(point, label, color, None);
    }

    fn badge_avoiding(&mut self, point: Vec2, label: &str, color: [f32; 4], reserved: Option<UiRect>) -> Option<UiRect> {
        let min = Vec2::splat(-24.0);
        let max = Vec2::new(self.viewport.width, self.viewport.height) + Vec2::splat(24.0);
        if point.cmplt(min).any() || point.cmpgt(max).any() { return None; }
        let width = kit::measure(label, 11.0, FontKind::SansSemibold) + 5.0;
        let height = (11.0_f32 * 1.5).ceil();
        let limit = Vec2::new((self.viewport.width - width).max(0.0), (self.viewport.height - height).max(0.0));
        let bounds = |p: Vec2| {
            let p = p.clamp(Vec2::ZERO, limit);
            UiRect { x: p.x, y: p.y, width, height }
        };
        let mut rect = bounds(point);
        if let Some(other) = reserved.filter(|&other| me_ui::rect_layout::intersect_rect(rect, other).is_some()) {
            let gap = 4.0;
            rect = [
                Vec2::new(rect.x, other.y + other.height + gap),
                Vec2::new(rect.x, other.y - height - gap),
                Vec2::new(other.x + other.width + gap, rect.y),
                Vec2::new(other.x - width - gap, rect.y),
            ].into_iter().map(bounds).find(|&candidate| me_ui::rect_layout::intersect_rect(candidate, other).is_none())?;
        }
        let node = kit::text(self.tree, "scene_view::ik2d_badge::text", label, 11.0, faded(color, self.alpha), FontKind::SansSemibold, Some(width));
        let style = self.tree.get(node).unwrap().style;
        self.tree.set_style(node, UiStyle { absolute_pos: Some([rect.x, rect.y]), overlay: true, hit_test_transparent: true, ..style });
        self.tree.add_child(self.parent, node);
        Some(rect)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading { Reach, Over, Inner, Root, Partial, Zero }

impl Reading {
    fn of(chain: &pose::Chain<'_>) -> Self {
        let [outer, inner] = chain.radii;
        if chain.weight == 0.0 { Self::Zero }
        else if chain.distance < 1e-5 { Self::Root }
        else if chain.distance >= outer { Self::Over }
        else if inner >= 1e-4 && chain.distance <= inner { Self::Inner }
        else if chain.weight < 1.0 { Self::Partial }
        else { Self::Reach }
    }

    fn color(self) -> [f32; 4] {
        match self {
            Self::Reach => GREEN, Self::Over => AMBER, Self::Inner => RED, Self::Root => PINK,
            Self::Partial => BLUE, Self::Zero => hex(0x8B8B8B),
        }
    }
}

fn draw_chain(draw: &mut Draw<'_>, host: &pose::Host<'_>, chain: &pose::Chain<'_>, project: impl Fn(Vec3) -> Vec2) {
    use std::f32::consts::{PI, TAU};
    let p = chain.final_points.map(&project);
    let [root, mid, tip] = p;
    if let Some(missing) = chain.missing {
        draw.line(root, mid, CYAN, 1.2, true);
        draw.line(mid, tip, CYAN, 1.2, true);
        draw.badge(tip + Vec2::new(8.0, -16.0), &format!("⊗ Target #{missing} Missing"), RED);
        return;
    }
    let Some((_, target_world)) = chain.target else { return };
    let target = project(target_world.w_axis.truncate());
    let reading = Reading::of(chain);
    let color = reading.color();
    let [outer, inner] = chain.radii;
    for (radius, emphasized) in [(outer, reading == Reading::Over), (inner, reading == Reading::Inner)] {
        if radius < 1e-4 { continue; }
        let center = chain.final_points[0];
        let point = |angle: f32| {
            let axis = offset(angle, radius);
            project(center + (host.plane.x * axis.x + host.plane.y * axis.y).extend(0.0))
        };
        let extent = (point(0.0) - root).length().max((point(PI * 0.5) - root).length());
        let steps = ((extent * 0.8).ceil() as usize).clamp(32, 128);
        draw.arc(steps, [0.0, TAU], point, if emphasized { color } else { faded(CYAN, 0.34) }, if emphasized { 1.5 } else { 1.0 }, !emphasized);
        if radius == inner && emphasized {
            for i in 0..16 {
                let start = point(i as f32 * TAU / 16.0);
                draw.line(start, start + (root - start).normalize_or_zero() * 4.0, color, 1.0, false);
            }
        }
    }
    let partial = chain.weight > 0.0 && chain.weight < 1.0;
    if partial {
        let animated = chain.animated.map(&project);
        for i in 0..2 {
            draw.line(animated[i], animated[i + 1], faded(CYAN, 0.46), 1.2, true);
            let a = animated[i + 1] - animated[i];
            let b = p[i + 1] - p[i];
            let start = a.y.atan2(a.x);
            let delta = me_anim::ik2d::wrap_180((b.y.atan2(b.x) - start).to_degrees()).to_radians();
            let center = p[i];
            draw.arc(12, [start, start + delta], |angle| center + offset(angle, 12.0), CYAN, 1.0, false);
            for angle in [start, start + delta] { draw.line(center, center + offset(angle, 12.0), faded(CYAN, 0.65), 1.0, false); }
        }
    }
    let bone = if partial { BLUE } else { color };
    let width = if partial { 2.2 } else { 2.0 };
    draw.line(root, mid, bone, width, false);
    if reading == Reading::Inner {
        let delta = (tip - mid).perp().normalize_or_zero() * 2.0;
        draw.line(mid + delta, tip + delta, hex(0xFF8E26), width, false);
    } else { draw.line(mid, tip, bone, width, false); }
    let mirrored = host.plane.determinant() < 0.0;
    let world = chain.authored.mirror_mode == me_render::sprite_ik::IkMirrorMode::WorldChirality;
    let mirror_badge = if mirrored {
        let label = if world { "⇄ σ=−1 · World" } else { "⇄ σ=−1 · Anat" };
        draw.badge_avoiding(root + Vec2::new(8.0, -16.0), label, hex(0xD69BF5), None)
    } else { None };
    let label = match reading {
        Reading::Reach | Reading::Partial => {
            let ccw = chain.authored.bend_direction == me_render::sprite_ik::BendDirection2D::CounterClockwise;
            let (direction, label, bend) = if ccw ^ (mirrored && world) { (-1.0, "↺ CCW", GREEN) } else { (1.0, "↻ CW", CYAN) };
            let axis = mid - root;
            let angle = axis.y.atan2(axis.x);
            let end = angle + direction * 1.25;
            draw.arc(12, [angle, end], |a| mid + offset(a, 15.0), bend, 1.2, false);
            let end_pos = mid + offset(end, 15.0);
            draw.line(end_pos, mid + offset(end - direction * 0.29, 11.0), bend, 1.2, false);
            draw.line(end_pos, mid + offset(end - direction * 0.29, 19.0), bend, 1.2, false);
            draw.badge_avoiding(mid + Vec2::new(10.0, 10.0), label, bend, mirror_badge);
            if partial { format!("w={:.2}", chain.weight) } else { String::new() }
        }
        Reading::Over => {
            draw.rect("scene_view::ik2d_badge::stop", tip, 6.0, [0.0; 4], AMBER, false);
            draw.line(tip, target, AMBER, 1.2, true);
            format!("+{:.2} u", chain.distance - outer)
        }
        Reading::Inner => {
            draw.line(tip, target, RED, 1.2, true);
            format!("Dead-Zone (−{:.2} u)", inner - chain.distance)
        }
        Reading::Root => {
            for radius in [8.0, 12.0] { draw.arc(32, [0.0, TAU], |a| root + offset(a, radius), PINK, 1.2, false); }
            "Root Coincident".to_owned()
        }
        Reading::Zero => "0.00 (0 ULP)".to_owned(),
    };
    if !label.is_empty() { draw.badge(target + Vec2::new(12.0, 9.0), &label, color); }
    if partial && reading != Reading::Partial { draw.badge(target + Vec2::new(12.0, 25.0), &format!("w={:.2}", chain.weight), BLUE); }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    if !enabled(state) || !matches!(tree.get(parent).map(|n| &n.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let preview = crate::timeline_2d_actions::pose(state, app);
    let hosts = pose::collect(app, state, preview.as_ref());
    let project = |point| crate::scene_skin2d_overlay::project(state, size, point);
    let mut draw = Draw { tree, parent, viewport: UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] }, alpha: 1.0 };
    let handles = input::handles(&hosts);
    for host in &hosts {
        for chain in &host.chains {
            let prominent = state.ik2d_expanded_chain == Some((host.entity, chain.authored.id))
                || chain.target.is_some_and(|(target, _)| handles.iter().any(|h| h.target == target && h.prominent(state)));
            draw.alpha = if host.chains.len() > 2 && !prominent { 0.18 } else { 1.0 };
            draw_chain(&mut draw, host, chain, project);
        }
    }
    for handle in &handles { handle.draw(&mut draw, state, app, project); }
}
