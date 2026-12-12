//! Scene-only collision evidence from the last completed preview step.

use super::scene;
use crate::{rect_tool_layout::stroke_segment, state::EditorState, theme_ext::pk};
use me_base::{Vec2, Vec3};
use me_ui::{UiNodeId, UiRect, UiTree};
use me_vfx::ParticleCollisionTraceKind2D as Kind;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, [width, height]: [f32; 2]) {
    let preview = &state.particle_preview;
    if !state.scene_is_2d || state.is_playing || !preview.input.contacts || state.tools.frame_dbg.frozen(0) { return; }
    let Some(target) = preview.playable_target().filter(|target| target.config.two_d().is_some_and(|config| config.collision.enabled)
        && Some(target.entity) == state.inspected_entity() && !state.hidden_entities.contains(&target.entity.to_bits())) else { return; };
    let Some(frame) = &preview.completed else { return; };
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let camera = state.build_scene_camera(width / height.max(1.0));
    let view_proj = camera.proj * camera.view;
    let project = |point: Vec2, z: f32| -> Option<Vec2> {
        let clip = view_proj * Vec3::new(point.x, point.y, z).extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 { return None; }
        let ndc = clip.truncate() / clip.w;
        (ndc.z >= 0.0 && ndc.z <= 1.0).then_some(Vec2::new((1.0 + ndc.x) * width * 0.5, (1.0 - ndc.y) * height * 0.5))
    };
    let mut line = |a, b, color, thickness| stroke_segment(tree, parent, viewport, [a, b], color, thickness, false);
    let mut cyan = pk::IC_CANVAS;
    cyan[3] = 0.55;
    let Some(simulation) = frame.simulation.two_d() else { return };
    for particle in simulation.motion_samples(scene::EMITTER) {
        if particle.radius <= 1e-5 { continue; }
        let point = |i| {
            let theta = i as f32 * std::f32::consts::TAU / 16.0;
            project(particle.center.truncate() + Vec2::from_angle(theta) * particle.radius, particle.center.z)
        };
        for i in 0..16 {
            if let (Some(a), Some(b)) = (point(i), point(i + 1)) { line(a, b, cyan, 1.0); }
        }
    }
    let z = target.pose.w_axis.z;
    let point = |position| project(position, z);
    for trace in simulation.collision_trace(scene::EMITTER) {
        let Some(center) = point(trace.center) else { continue; };
        match trace.kind {
            Kind::BudgetSkipped => {
                let Some(from) = point(trace.from) else { continue; };
                let delta = center - from;
                let dir = delta.normalize_or_zero();
                let distance = delta.length();
                for step in (0..distance.min(width.hypot(height) * 2.0).ceil() as u32).step_by(8) {
                    let t = step as f32;
                    line(from + dir * t, from + dir * (t + 4.0).min(distance), pk::WARN, 1.5);
                }
            }
            Kind::BudgetClamped => outline(&mut line, center, 4.0, pk::WARN),
            Kind::Contact | Kind::Killed => {
                let Some(hit) = trace.contact else { continue; };
                let world = Vec2::from_array(hit.hit_point);
                let Some(contact) = point(world) else { continue; };
                if trace.kind == Kind::Killed {
                    for offset in [Vec2::splat(3.5), Vec2::new(3.5, -3.5)] { line(contact - offset, contact + offset, pk::ERR, 2.0); }
                } else {
                    let green = crate::physics_2d::SOLID;
                    outline(&mut line, contact, 3.0, green);
                    if let Some(end) = point(world + Vec2::from_array(hit.hit_normal)) {
                        line(contact, contact + (end - contact).normalize_or_zero() * 12.0, green, 2.0);
                    }
                    if let Some(end) = point(trace.center + trace.velocity.normalize_or_zero()) {
                        line(center, center + (end - center).normalize_or_zero() * 10.0, pk::IC_CANVAS, 1.0);
                    }
                }
            }
        }
    }
}

fn outline(line: &mut impl FnMut(Vec2, Vec2, [f32; 4], f32), center: Vec2, half: f32, color: [f32; 4]) {
    let corners = [Vec2::new(-half, -half), Vec2::new(half, -half), Vec2::new(half, half), Vec2::new(-half, half)];
    for i in 0..4 { line(center + corners[i], center + corners[(i + 1) % 4], color, 1.5); }
}
