//! Scene-only collision outlines based on the effective Rapier geometry.

use super::{SENSOR, SOLID, area_force, surface_effector};
use crate::state::EditorState;
use me_app::App;
use me_base::{Mat4, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform, bevy_ecs};
use me_physics::{AreaDirectionalForce2D, BuoyancyEffector2D, BuoyancyStatus2D, Collider2D, ColliderShape2D, PhysicsWorld2D, buoyancy_surface_2d, effective_collider_2d, live_physics_transform_2d};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(crate) const SURFACE_ARROW: &str = "scene_view::surface_effector_arrow";
pub(crate) const SURFACE_LABEL: &str = "scene_view::surface_effector_speed";
pub(crate) const ONE_WAY_ARROW: &str = "scene_view::one_way_platform_arrow";
pub(crate) const BUOYANCY_EDGE: &str = "scene_view::buoyancy_surface";
pub(crate) const BUOYANCY_TICK: &str = "scene_view::buoyancy_liquid_tick";
const BUOYANCY_CYAN: [f32; 4] = [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 1.0];

#[derive(me_ecs::Resource)]
pub(crate) struct SuppressSurfaceEffectorPreview;
const SURFACE_CYAN: [f32; 4] = [0.26, 0.93, 1.0, 1.0];

const AREA_ARROW: &str = "scene_view::area_force_arrow";

#[cfg(test)]
#[path = "wireframe_area_tests.rs"]
mod area_tests;
#[cfg(test)]
#[path = "surface_effector_tests.rs"]
mod surface_tests;

/// Returns whether the selected Sensor's physical outline replaces the saved author outline.
pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, [w, h]: [f32; 2], suppressed: &std::collections::HashSet<Entity>) -> bool {
    if !state.scene_is_2d || w <= 0.0 || h <= 0.0 { return false; }
    let viewport = Vec2::new(w, h);
    let [rw, rh] = crate::viewport_dimensions(&app.world, [w, h]);
    if rw == 0 || rh == 0 { return false; }
    let camera = state.build_scene_camera(rw as f32 / rh as f32);
    let matrix = camera.proj * camera.view;
    let mut query = app.world.query::<(Entity, &Collider2D, &LocalTransform, &WorldTransform)>();
    let mut outlines = Vec::new();
    let mut replaces_author_outline = false;
    let mut arrow = None;
    for (entity, collider, local, world) in query.iter(&app.world) {
        if suppressed.contains(&entity) { continue; }
        let selected = state.selected == Some(entity);
        if !collider.enabled || (!selected && !state.show_gizmos) || state.hidden_entities.contains(&entity.to_bits()) { continue; }
        let live_sensor = (selected && collider.is_sensor && !state.is_playing).then(|| live_physics_transform_2d(&app.world, entity));
        if !live_sensor.map_or_else(|| EditorState::is_entity_active(app, entity), |(_, active)| active) { continue; }
        let force = if selected && state.show_gizmos && collider.is_sensor { app.world.get::<AreaDirectionalForce2D>(entity) } else { None };
        let open = matches!(collider.shape, ColliderShape2D::Edge { .. });
        let author_outline = (open || matches!(collider.shape, ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. })) && crate::polygon_vertices::shows_author_outline(state, entity, open);
        if author_outline && !collider.is_sensor { continue; }
        // In Play, frame scripts can edit the ECS transform before the next physics commit.
        let effective = if state.is_playing {
            app.world.get_resource::<PhysicsWorld2D>().and_then(|physics| physics.independent_collider_2d(entity))
        } else if let Some((matrix, _)) = live_sensor {
            effective_collider_2d(collider, local, &WorldTransform { matrix: matrix.to_cols_array() })
        } else { effective_collider_2d(collider, local, world) };
        let Some(effective) = effective else { continue; };
        let z = live_sensor.map_or_else(|| world.to_mat4().w_axis.z, |(matrix, _)| matrix.w_axis.z);
        if let Some(force) = force {
            let direction = force.world_direction(effective.angle);
            arrow = projected_direction(matrix, viewport, effective.center, z, direction).map(|(origin, unit)| (origin, unit, area_force::stopped_reason(*force).is_none()));
        }
        let open = matches!(effective.shape, ColliderShape2D::Edge { .. });
        if let ColliderShape2D::MultiPolygon { paths } = &effective.shape {
            for path in paths {
                let points = path.iter().map(|&p| {
                    let position = effective.center + Vec2::from_angle(effective.angle).rotate(Vec2::from_array(p));
                    project(matrix, viewport, position, z)
                }).collect::<Option<Vec<_>>>();
                if let Some(points) = points {
                    replaces_author_outline |= author_outline;
                    outlines.push((selected, entity, collider.is_sensor, false, points));
                }
            }
            continue;
        }
        let points = boundary(effective.shape).into_iter().map(|point| {
            let position = effective.center + Vec2::from_angle(effective.angle).rotate(point);
            project(matrix, viewport, position, z)
        }).collect::<Option<Vec<_>>>();
        if let Some(points) = points {
            replaces_author_outline |= author_outline;
            outlines.push((selected, entity, collider.is_sensor, open, points));
        }
    }
    outlines.sort_unstable_by_key(|(selected, entity, ..)| (*selected, entity.to_bits()));
    for (selected, _, sensor, open, points) in outlines {
        let line = Outline { parent, viewport, width: if selected { 2.0 } else { 1.0 }, color: if sensor { SENSOR } else { SOLID }, dashed: sensor, name: "scene_view::physics_outline", hit_test_transparent: false };
        let mut travelled = 0.0;
        for (&start, &end) in crate::polygon_vertices::topology_pairs(&points, open) {
            line.draw(tree, start, end, travelled);
            travelled += start.distance(end);
        }
    }
    if let Some((origin, unit, ready)) = arrow {
        let tip = origin + unit * 36.0;
        let mut line = Outline { parent, viewport, width: 2.0, color: if ready { SENSOR } else { crate::theme_ext::pk::MUTED }, dashed: !ready, name: AREA_ARROW, hit_test_transparent: true };
        line.draw(tree, origin, tip, 0.0);
        line.dashed = false;
        for angle in [-PI / 6.0, PI / 6.0] {
            line.draw(tree, tip, tip - Vec2::from_angle(angle).rotate(unit) * 7.0, 0.0);
        }
    }
    let mut labelled = false;
    for segment in super::one_way_segments(app, state, viewport, matrix) {
        if suppressed.contains(&segment.entity) { continue; }
        let line = Outline { parent, viewport, width: segment.width, color: segment.color, dashed: segment.dashed, name: ONE_WAY_ARROW, hit_test_transparent: true };
        line.draw(tree, segment.start, segment.end, segment.offset);
        if !labelled && state.show_gizmos && state.selected == Some(segment.entity) {
            preview_label(tree, &line, "scene_view::one_way_platform_label", "One Way", (segment.start + segment.end) * 0.5, 30.0);
            labelled = true;
        }
    }
    if state.show_gizmos && !app.world.contains_resource::<SuppressSurfaceEffectorPreview>()
        && let Some(entity) = state.selected.filter(|entity| !suppressed.contains(entity) && !state.hidden_entities.contains(&entity.to_bits()))
        && let Some(value) = surface_effector::get(&app.world, entity).filter(|value| value.enabled && value.affect_layers != 0)
        && let Ok(mount) = surface_effector::mount(app, state, entity)
        && let Some(origin) = project(matrix, viewport, mount.center, mount.z) {
        let speed = surface_effector::speed(value.speed);
        let line = Outline { parent, viewport, width: 2.0, color: if speed == 0.0 { crate::theme_ext::pk::MUTED } else { SURFACE_CYAN }, dashed: false, name: SURFACE_ARROW, hit_test_transparent: true };
        if speed == 0.0 {
            line.draw(tree, origin - Vec2::X * 6.0, origin + Vec2::X * 6.0, 0.0);
        } else if let Some((_, unit)) = projected_direction(matrix, viewport, mount.center, mount.z, mount.direction * speed.signum()) {
            draw_arrow(tree, &line, origin, unit, 36.0);
        } else { return replaces_author_outline; }
        preview_label(tree, &line, SURFACE_LABEL, &format!("{} units/s", speed.abs()), origin, -32.0);
    }
    replaces_author_outline
}

fn draw_arrow(tree: &mut UiTree, line: &Outline, origin: Vec2, unit: Vec2, length: f32) {
    let tip = origin + unit * length;
    line.draw(tree, origin, tip, 0.0);
    for angle in [-PI / 6.0, PI / 6.0] {
        line.draw(tree, tip, tip - Vec2::from_angle(angle).rotate(unit) * 7.0, 0.0);
    }
}

pub(crate) struct BuoyancyGuides {
    pub edge: [Vec2; 2],
    pub ticks: Vec<[Vec2; 2]>,
    pub dashed: bool,
}

pub(crate) fn buoyancy_guides(app: &App, state: &EditorState, viewport: Vec2) -> Option<BuoyancyGuides> {
    if !state.scene_is_2d || !state.show_gizmos || !viewport.is_finite() || viewport.min_element() <= 0.0 { return None; }
    let entity = state.selected.filter(|entity| !state.hidden_entities.contains(&entity.to_bits()))?;
    let value = *app.world.get::<BuoyancyEffector2D>(entity)?;
    let surface = buoyancy_surface_2d(&app.world, entity, value);
    let dashed = match surface.status {
        BuoyancyStatus2D::Configured => false,
        BuoyancyStatus2D::Disabled | BuoyancyStatus2D::NoAffectedLayers | BuoyancyStatus2D::NoEffect => true,
        _ => return None,
    };
    let [rw, rh] = crate::viewport_dimensions(&app.world, viewport.to_array());
    if rw == 0 || rh == 0 { return None; }
    let camera = state.build_scene_camera(rw as f32 / rh as f32);
    let matrix = camera.proj * camera.view;
    // The Scene 2D camera is orthographic and axis-aligned. Evaluate the Y
    // projection in double precision so panning far from the origin is stable.
    let height = surface.height? as f64;
    let scale = matrix.y_axis.y as f64;
    let ndc_y = height.mul_add(scale, matrix.w_axis.y as f64);
    let y = ((1.0 - ndc_y) * f64::from(viewport.y) * 0.5) as f32;
    if !(0.0..=viewport.y).contains(&y) { return None; }
    let liquid_side = (Vec2::new(-matrix.y_axis.x, matrix.y_axis.y) * viewport).try_normalize()?;
    let edge = [Vec2::new(0.0, y), Vec2::new(viewport.x, y)];
    let positions: &[f32] = if viewport.x < 36.0 { &[0.5] } else { &[1.0 / 3.0, 2.0 / 3.0] };
    let ticks = positions.iter().filter_map(|&fraction| {
        let start = edge[0].lerp(edge[1], fraction);
        let delta = liquid_side * 6.0;
        let [a, b] = clip_segment(start, delta, viewport)?;
        (b > a).then(|| [start + delta * a, start + delta * b])
    }).collect();
    Some(BuoyancyGuides { edge, ticks, dashed })
}

pub(crate) fn draw_buoyancy(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    let viewport = Vec2::from_array(size);
    let Some(guides) = buoyancy_guides(app, state, viewport) else { return; };
    let color = if guides.dashed { crate::theme_ext::pk::MUTED } else { BUOYANCY_CYAN };
    let line = Outline { parent, viewport, width: 2.0, color, dashed: false, name: BUOYANCY_EDGE, hit_test_transparent: true };
    let [start, end] = guides.edge;
    let origin = start - Vec2::Y;
    if guides.dashed {
        for x in (0..end.x.ceil() as u32).step_by(10) {
            line.rect(tree, origin + Vec2::X * x as f32, Vec2::new(6.0, 2.0));
        }
    } else { line.rect(tree, origin, Vec2::new(end.x, 2.0)); }
    let ticks = Outline { name: BUOYANCY_TICK, ..line };
    for [start, end] in guides.ticks {
        ticks.rect(tree, start.min(end) - Vec2::X, Vec2::new(2.0, (end.y - start.y).abs()));
    }
}

fn preview_label(tree: &mut UiTree, line: &Outline, id: &str, text: &str, origin: Vec2, dy: f32) {
    const HEIGHT: f32 = 16.0;
    let width = crate::kit::measure(text, 11.0, FontKind::SansSemibold) + 8.0;
    let y = origin.y + dy;
    // Keep labels in separate rows and let the clipped arrows survive narrow panes.
    if line.viewport.x < width + 72.0 || y < 0.0 || y + HEIGHT > line.viewport.y
        || origin.x < 0.0 || origin.x > line.viewport.x { return; }
    let x = if origin.x + 12.0 + width <= line.viewport.x { origin.x + 12.0 } else { (origin.x - 12.0 - width).max(0.0) };
    let label = crate::kit::text(tree, id, text, 11.0, line.color, FontKind::SansSemibold, Some(width));
    let style = tree.get(label).unwrap().style;
    tree.set_style(label, UiStyle { absolute_pos: Some([x, y]), height: Some(HEIGHT), overlay: true, hit_test_transparent: true, ..style });
    tree.add_child(line.parent, label);
}

fn projected_direction(matrix: Mat4, viewport: Vec2, center: Vec2, z: f32, direction: Vec2) -> Option<(Vec2, Vec2)> {
    let origin = project(matrix, viewport, center, z)?;
    let ahead = project(matrix, viewport, center + direction, z)?;
    Some((origin, (ahead - origin).try_normalize()?))

}

fn project(matrix: Mat4, viewport: Vec2, position: Vec2, z: f32) -> Option<Vec2> {
    let clip = matrix * Vec3::new(position.x, position.y, z).extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (ndc.is_finite() && (0.0..=1.0).contains(&ndc.z)).then(|| Vec2::new(1.0 + ndc.x, 1.0 - ndc.y) * viewport * 0.5)
}

pub(crate) fn boundary(shape: ColliderShape2D) -> Vec<Vec2> {
    match shape {
        ColliderShape2D::Cuboid { half_extents: [x, y] } => vec![Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)],
        ColliderShape2D::Ball { radius } => (0..64).map(|i| Vec2::from_angle(TAU * i as f32 / 64.0) * radius).collect(),
        ColliderShape2D::Polygon { vertices } | ColliderShape2D::Edge { vertices } => vertices.into_iter().map(Vec2::from_array).collect(),
        ColliderShape2D::MultiPolygon { paths } => paths.into_iter().next().unwrap_or_default().into_iter().map(Vec2::from_array).collect(),
        ColliderShape2D::CapsuleX { half_height, radius } | ColliderShape2D::CapsuleY { half_height, radius } => {
            let axis = if matches!(shape, ColliderShape2D::CapsuleX { .. }) { -FRAC_PI_2 } else { 0.0 };
            let mut points = Vec::with_capacity(66);
            for (start, y) in [(0.0, half_height), (PI, -half_height)] {
                for i in 0..=32 {
                    let p = Vec2::from_angle(start + PI * i as f32 / 32.0) * radius + Vec2::new(0.0, y);
                    points.push(Vec2::from_angle(axis).rotate(p));
                }
            }
            points
        }
    }
}

struct Outline {
    parent: UiNodeId,
    viewport: Vec2,
    width: f32,
    color: [f32; 4],
    dashed: bool,
    name: &'static str,
    hit_test_transparent: bool,
}

impl Outline {
    fn draw(&self, tree: &mut UiTree, start: Vec2, end: Vec2, offset: f32) {
        let delta = end - start;
        let length = delta.length();
        if !length.is_finite() || length <= f32::EPSILON { return; }
        let unit = delta / length;
        let Some([first, last]) = clip_segment(start, delta, self.viewport) else { return; };
        if !self.dashed {
            self.stroke(tree, start + delta * first, start + delta * last);
            return;
        }
        const DASH: f32 = 5.0;
        const PERIOD: f32 = 9.0;
        let mut cursor = first * length;
        let end = last * length;
        let mut phase = (offset + cursor).rem_euclid(PERIOD);
        while cursor < end {
            if phase < DASH {
                let until = (cursor + DASH - phase).min(end);
                self.stroke(tree, start + unit * cursor, start + unit * until);
            }
            let next = cursor + PERIOD - phase;
            if next <= cursor { break; }
            cursor = next;
            phase = 0.0;
        }
    }

    fn stroke(&self, tree: &mut UiTree, start: Vec2, end: Vec2) {
        let span = end - start;
        let radius = self.width * 0.5;
        if span.x.abs() < 0.05 || span.y.abs() < 0.05 {
            self.rect(tree, start.min(end) - Vec2::splat(radius), span.abs() + Vec2::splat(self.width));
        } else {
            let steps = (span.length() / radius).ceil().max(1.0) as u32;
            for i in 0..=steps {
                let point = start + span * (i as f32 / steps as f32);
                self.rect(tree, point - Vec2::splat(radius), Vec2::splat(self.width));
            }
        }
    }

    fn rect(&self, tree: &mut UiTree, origin: Vec2, size: Vec2) {
        let min = origin.max(Vec2::ZERO);
        let max = (origin + size).min(self.viewport);
        if max.x <= min.x || max.y <= min.y { return; }
        let node = tree.spawn(self.name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some(min.to_array()), width: Some(max.x - min.x), height: Some(max.y - min.y),
            overlay: true, hit_test_transparent: self.hit_test_transparent, fill_color: self.color, corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(self.parent, node);
    }
}

pub(crate) fn clip_segment(start: Vec2, delta: Vec2, viewport: Vec2) -> Option<[f32; 2]> {
    let (mut entry, mut exit) = (0.0_f32, 1.0_f32);
    for i in 0..2 {
        if delta[i].abs() < 1e-6 {
            if !(0.0..=viewport[i]).contains(&start[i]) { return None; }
        } else {
            let a = -start[i] / delta[i];
            let b = (viewport[i] - start[i]) / delta[i];
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    (entry <= exit).then_some([entry, exit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_wireframes_follow_effective_dimensions() {
        for (shape, expected) in [
            (ColliderShape2D::CapsuleX { half_height: 1.0, radius: 1.5 }, Vec2::new(2.5, 1.5)),
            (ColliderShape2D::CapsuleY { half_height: 1.5, radius: 1.0 }, Vec2::new(1.0, 2.5)),
        ] {
            let points = boundary(shape);
            let min = points.iter().copied().reduce(Vec2::min).unwrap();
            let max = points.iter().copied().reduce(Vec2::max).unwrap();
            assert!((min + expected).length() < 1e-5);
            assert!((max - expected).length() < 1e-5);
        }
        assert_eq!(clip_segment(Vec2::new(-10.0, 1.0), Vec2::new(40.0, 0.0), Vec2::splat(20.0)), Some([0.25, 0.75]));
    }
}
