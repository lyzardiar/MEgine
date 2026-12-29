use crate::state::EditorState;
use me_app::App;
use me_base::Quat;
use me_ecs::{Entity, RayHit3, spatial_bvh::Ray3};
use me_physics::{Collider3D, ColliderGeometry3D, effective_collider_geometry_3d};
use me_render::{ColliderOutline3D as Outline, ColliderOutlineShape3D as Shape};

pub(super) fn effective_outline(app: &App, entity: Entity, collider: &Collider3D, selected: bool) -> Option<me_render::ColliderOutline3D> {
    use me_physics::{ColliderShape3D, effective_collider_3d};
    let geometry = effective_collider_3d(&app.world, entity, collider)?;
    let shape = match geometry.shape {
        ColliderShape3D::Cuboid { half_extents } => Shape::Box(half_extents),
        ColliderShape3D::Ball { radius } => Shape::Sphere(radius),
        capsule => {
            let (axis, half_height, radius) = super::actions::capsule(capsule)?;
            Shape::Capsule { axis, half_height, radius }
        }
    };
    Some(Outline { shape, center: geometry.center, rotation: geometry.rotation, sensor: collider.is_sensor, selected })
}

fn append_outlines(out: &mut Vec<Outline>, app: &App, state: &EditorState, entity: Entity) {
    if !visible(app, state, entity) { return; }
    let Some(collider) = app.world.get::<Collider3D>(entity).filter(|collider| collider.enabled) else { return; };
    let selected = state.selected == Some(entity);
    if app.world.get::<ColliderGeometry3D>(entity).is_none() {
        out.extend(effective_outline(app, entity, collider, selected));
        return;
    }
    let limit = MAX_OUTLINES.saturating_sub(out.len()).min(if selected { 2048 } else { 512 });
    if limit == 0 { return; }
    let Some(geometry) = effective_collider_geometry_3d(&app.world, entity) else { return; };
    let color = if collider.is_sensor { super::SENSOR } else { super::SOLID };
    let mut segment = |center, to| out.push(Outline { shape: Shape::Segment { to, color }, center, rotation: Quat::IDENTITY, sensor: collider.is_sensor, selected });
    for [a, b] in geometry.wire_segments(if collider.is_sensor { limit / 3 } else { limit }) {
        if collider.is_sensor {
            for step in 0..3 {
                let start = step as f32 / 3.0;
                segment(a.lerp(b, start), a.lerp(b, start + 0.2));
            }
        } else { segment(a, b); }
    }
}

const MAX_OUTLINES: usize = 8192;

fn visible(app: &App, state: &EditorState, entity: Entity) -> bool {
    !state.hidden_entities.contains(&entity.to_bits()) && EditorState::is_entity_active(app, entity)
}

/// Scene-only read model. The runtime resolves shape, signed offset, and world rotation.
pub(crate) fn scene_outlines(app: &App, state: &EditorState) -> std::sync::Arc<[Outline]> {
    if state.scene_is_2d || state.scene_is_iso { return Default::default(); }
    let mut outlines = Vec::new();
    if let Some(entity) = state.selected { append_outlines(&mut outlines, app, state, entity); }
    if state.show_gizmos && let Some(mut query) = app.world.try_query::<(Entity, &Collider3D)>() {
        let mut entities: Vec<_> = query.iter(&app.world).map(|(entity, _)| entity).filter(|entity| Some(*entity) != state.selected).collect();
        entities.sort_unstable_by_key(|entity| entity.to_bits());
        for entity in entities {
            if outlines.len() >= MAX_OUTLINES { break; }
            append_outlines(&mut outlines, app, state, entity);
        }
    }
    outlines.extend(super::joint_tool::outlines(app, state));
    outlines.into()
}

pub(crate) fn pick_geometry(app: &App, state: &EditorState, ray: Ray3, max_distance: f32) -> Option<RayHit3> {
    if state.scene_is_2d || state.scene_is_iso || state.tools.frame_dbg.frozen(0) { return None; }
    let direction = ray.direction.try_normalize()?;
    let mut query = app.world.try_query::<(Entity, &ColliderGeometry3D)>()?;
    let mut nearest: Option<RayHit3> = None;
    for (entity, _) in query.iter(&app.world) {
        if (!state.show_gizmos && state.selected != Some(entity)) || !visible(app, state, entity) || state.locked_entities.contains(&entity.to_bits()) { continue; }
        let Some(geometry) = effective_collider_geometry_3d(&app.world, entity) else { continue; };
        let Some(distance) = geometry.ray_toi(ray.origin, direction, nearest.map_or(max_distance, |hit| hit.distance)) else { continue; };
        if nearest.is_some_and(|hit| distance == hit.distance && hit.entity.to_bits() < entity.to_bits()) { continue; }
        nearest = Some(RayHit3 { entity, distance, point: ray.origin + direction * distance });
    }
    nearest
}
