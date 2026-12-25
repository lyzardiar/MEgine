use crate::state::EditorState;
use me_app::App;
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{MeshRenderer, builtin_mesh_aabb, gizmo::transform_aabb, overlay::SelectionBox};

fn mesh_bounds(state: &EditorState, app: &App, entity: Entity, model: Mat4) -> Option<(Vec3, Vec3)> {
    let mesh = app.world.get::<MeshRenderer>(entity)?;
    let (min, max) = if let Some(meta) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mesh.mesh_id) {
        if let Some((center, size)) = crate::inspector_skinned_3d::posed_bounds(app, state, entity, meta, model) {
            return Some((center - size * 0.5, center + size * 0.5));
        }
        (meta.aabb_min, meta.aabb_max)
    } else { builtin_mesh_aabb(mesh.mesh_id) };
    let bounds = (Vec3::from_array(min), Vec3::from_array(max));
    Some(if model == Mat4::IDENTITY { bounds } else { transform_aabb(model, bounds.0, bounds.1) })
}

pub(crate) fn outline(state: &EditorState, app: &App, entity: Entity, transform: &WorldTransform) -> Option<SelectionBox> {
    let (min, max) = mesh_bounds(state, app, entity, Mat4::IDENTITY)?;
    Some(SelectionBox { model: transform.to_mat4(), min: min.to_array(), max: max.to_array() })
}

pub(crate) fn selection(state: &EditorState, app: &App, entities: &[Entity]) -> Option<(Vec3, Vec3)> {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = -min;
    for &e in entities {
        let model = app.world.get::<WorldTransform>(e).map(|t| t.to_mat4())
            .or_else(|| app.world.get::<LocalTransform>(e).map(|t| Mat4::from(t.to_affine())))?;
        let point = model.w_axis.truncate();
        let (lo, hi) = mesh_bounds(state, app, e, model).unwrap_or((point, point));
        if !lo.is_finite() || !hi.is_finite() { return None; }
        min = min.min(lo);
        max = max.max(hi);
    }
    let center = min * 0.5 + max * 0.5;
    let half = max * 0.5 - min * 0.5;
    (center.is_finite() && half.is_finite()).then_some((center, half))
}

pub(super) fn focus(state: &mut EditorState, app: &mut App) -> bool {
    let selected = state.selected_entities();
    if selected.is_empty() { return false; }
    // A freshly grouped empty parent should frame its contents as well as its pivot.
    let descendants = selected.iter().any(|&e| app.world.get::<MeshRenderer>(e).is_none())
        .then(|| me_scene::selected_subtrees(&mut app.world, selected));
    let rows = match descendants.as_deref() {
        Some(rows) if rows.len() > selected.len() => rows,
        _ if selected.len() > 1 => selected,
        _ => return false,
    };
    let Some((center, half)) = selection(state, app, rows) else { return false; };
    let [w, h] = state.sorting_scene.viewport.get().unwrap_or([16.0, 9.0]);
    let aspect = (w / h.max(1.0)).max(0.25);
    let radius = half.length();
    let distance = if radius <= 1e-5 { 1.6 * 2.35 }
        else if state.scene_is_iso || state.scene_is_2d { radius * 1.08 / (0.45 * aspect.min(1.0)) }
        else {
            let tan = (state.scene_cam_fov.clamp(1.0, 179.0).to_radians() * 0.5).tan() * aspect.min(1.0);
            radius * (1.08 / tan.atan().sin()).max(2.35)
        };
    if !distance.is_finite() { return false; }
    state.cam_target = center;
    state.cam_distance = distance.clamp(1.6, 300.0);
    state.apply_camera_to_world(app);
    state.log("INFO", "Framed selection");
    true
}
