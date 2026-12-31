//! Scene 2D move snapping against authored sprite and spline vertices.

use super::{EditorState, GizmoAxis, GizmoDragState};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_render::{AuthoritativeScene, SpriteShape2D};
use me_ui::UiRect;
use std::collections::{HashMap, HashSet};

const RADIUS: f32 = 8.0;

#[derive(Clone, Debug)]
pub(super) struct Vertices {
    source: Vec<Vec3>,
    target: HashMap<(i32, i32), Vec<Vec3>>,
}

fn cell(screen: Vec2) -> (i32, i32) {
    let [x, y] = (screen / RADIUS).floor().as_ivec2().to_array();
    (x, y)
}

fn moves(app: &App, selected: &HashSet<Entity>, mut entity: Entity) -> bool {
    for _ in 0..app.world.entities().len() {
        if selected.contains(&entity) { return true; }
        let Some(parent) = app.world.get::<ParentEntity>(entity) else { return false; };
        entity = parent.0;
    }
    true
}

impl Vertices {
    pub fn capture(state: &EditorState, app: &App, rect: UiRect, origin: Vec3) -> Option<Self> {
        let mut result = Self { source: Vec::new(), target: HashMap::new() };
        let selected = state.selected_entities().iter().copied().collect();
        let mut record = |entity, points: &[Vec2]| {
            if !state.scene_pickable(entity) || !EditorState::is_entity_active(app, entity) { return; }
            let Some(world) = app.world.get::<WorldTransform>(entity) else { return; };
            let source = moves(app, &selected, entity);
            for point in points.iter().map(|point| world.to_mat4().transform_point3(point.extend(0.0))).filter(|point| point.is_finite()) {
                if source { result.source.push(point); }
                else {
                    let screen = crate::rect_tool::screen_at(state, point, rect);
                    if rect.contains(screen.x, screen.y) { result.target.entry(cell(screen)).or_default().push(point); }
                }
            }
        };
        let scene = AuthoritativeScene::get(&app.world);
        for sprite in &scene.sprites {
            if let Some((corners, _)) = crate::rect_tool::sprite_local_corners(app, state, sprite.entity) { record(sprite.entity, &corners); }
        }
        let mut points = Vec::new();
        for extracted in &scene.sprite_shapes_2d {
            let entity = extracted.entity();
            if let Some(shape) = app.world.get::<SpriteShape2D>(entity) {
                points.clear();
                points.extend(shape.control_points.iter().map(|point| Vec2::from_array(point.position)));
                record(entity, &points);
            }
        }
        if result.source.is_empty() { result.source.push(origin); }
        (!result.target.is_empty()).then_some(result)
    }

    pub fn snap(&self, state: &EditorState, drag: &GizmoDragState, delta: Vec3) -> Option<Vec3> {
        let axis = (!matches!(drag.axis, GizmoAxis::All | GizmoAxis::XY)).then(|| (drag.basis_rot * drag.axis.unit()).truncate().normalize_or_zero());
        self.snap_projected(delta, axis, |point| crate::rect_tool::screen_at(state, point, drag.vp_rect))
    }

    fn snap_projected(&self, delta: Vec3, axis: Option<Vec2>, project: impl Fn(Vec3) -> Vec2) -> Option<Vec3> {
        let mut best = RADIUS * RADIUS;
        let mut snapped = None;
        for source in self.source.iter().map(|&source| source + delta) {
            let screen = project(source);
            if !screen.is_finite() { continue; }
            let (x, y) = cell(screen);
            for dx in -1i32..=1 {
                for dy in -1i32..=1 {
                    let Some(points) = self.target.get(&(x.saturating_add(dx), y.saturating_add(dy))) else { continue; };
                    for &target in points {
                        let distance = screen.distance_squared(project(target));
                        if distance >= best { continue; }
                        let correction = (target - source).truncate();
                        let correction = axis.map_or(correction, |axis| axis * correction.dot(axis));
                        // An axis-constrained drag can only snap to a vertex on its actual path.
                        if project(source + correction.extend(0.0)).distance_squared(project(target)) > 0.25 { continue; }
                        best = distance;
                        snapped = Some(delta + correction.extend(0.0));
                    }
                }
            }
        }
        snapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_2d_gizmo_vertex_snap_honors_pixel_radius_and_axis() {
        let point = Vec3::new(10.0, 4.0, 9.0);
        let project = |point: Vec3| point.truncate();
        let vertices = Vertices { source: vec![Vec3::ZERO], target: HashMap::from([(cell(project(point)), vec![point])]) };
        assert_eq!(vertices.snap_projected(Vec3::ZERO, None, project), None);
        assert_eq!(vertices.snap_projected(Vec3::X * 5.0, None, project), Some(Vec3::new(10.0, 4.0, 0.0)));
        assert_eq!(vertices.snap_projected(Vec3::X * 5.0, Some(Vec2::X), project), None);
        assert_eq!(vertices.snap_projected(Vec3::new(5.0, 4.0, 0.0), Some(Vec2::X), project), Some(Vec3::new(10.0, 4.0, 0.0)));
    }
}
