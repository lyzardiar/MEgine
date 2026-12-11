//! Read-only scene measurements for the Inspector and camera guides.

use crate::{game_input::{GameContentSlot, game_viewport_metrics}, state::EditorState};
use me_app::App;
use me_base::{Affine3A, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_render::{Camera3D, CameraFollow2D, CameraProjection, ExtractedCamera, ExtractedScene, PixelPerfectCamera2D, RuntimeEntityBinding};

#[derive(Clone, Copy)]
pub(crate) enum Target { None, Live(Entity, u64, Vec2, bool), Missing(u64), Invalid(u64) }

pub(crate) fn target(app: &App, owner: Entity, binding: RuntimeEntityBinding) -> Target {
    match binding {
        RuntimeEntityBinding::Unassigned => Target::None,
        RuntimeEntityBinding::Missing(id) => Target::Missing(id),
        RuntimeEntityBinding::Entity { entity, stable_id } => {
            if app.world.get_entity(entity).is_err() { return Target::Missing(stable_id); }
            if !me_scene::is_camera_follow_target_allowed(&app.world, owner, entity) { return Target::Invalid(stable_id); }
            match pose(&app.world, entity, 128) {
                Some(pose) => Target::Live(entity, stable_id, Vec3::from(pose.translation).truncate(), EditorState::is_entity_active(app, entity)),
                None => Target::Invalid(stable_id),
            }
        }
    }
}

pub(crate) fn pose(world: &World, entity: Entity, depth: u32) -> Option<Affine3A> {
    let local = world.get::<LocalTransform>(entity)?.to_affine();
    let world_pose = match world.get::<ParentEntity>(entity) {
        Some(parent) if depth > 0 => pose(world, parent.0, depth - 1)? * local,
        Some(_) => return None,
        None => local,
    };
    world_pose.is_finite().then_some(world_pose)
}

pub(crate) fn parent_pose(world: &World, camera: Entity) -> Option<Affine3A> {
    let parent = world.get::<ParentEntity>(camera).map_or(Some(Affine3A::IDENTITY), |p| pose(world, p.0, 128))?;
    (determinant(parent).abs() >= 1e-8).then_some(parent)
}

fn determinant(parent: Affine3A) -> f64 {
    let (u, v) = (parent.matrix3.x_axis.as_dvec3(), parent.matrix3.y_axis.as_dvec3());
    u.x * v.y - u.y * v.x
}

pub(crate) fn finite(value: [f32; 2], fallback: f32) -> Vec2 {
    Vec2::from_array(value.map(|v| if v.is_finite() { v } else { fallback }))
}

pub(crate) fn bounds(follow: &CameraFollow2D) -> [Vec2; 2] {
    let a = finite(follow.bounds_min, -10.0);
    let b = finite(follow.bounds_max, 10.0);
    [a.min(b), a.max(b)]
}

#[derive(Clone, Copy)]
pub(crate) struct View {
    pub center: Vec2,
    pub half: Vec2,
    pub pixel: Option<PixelPerfectCamera2D>,
    pub standby: Option<&'static str>,
}

pub(crate) fn framing(app: &App, entity: Entity) -> Option<View> {
    let camera = app.world.get::<Camera3D>(entity)?;
    if camera.projection != CameraProjection::Orthographic { return None; }
    let world = pose(&app.world, entity, 128)?;
    let position = Vec3::from(world.translation);
    let extracted_scene = app.world.get_resource::<ExtractedScene>();
    let measured = app.world.get_resource::<GameContentSlot>().and_then(|slot| slot.0);
    let output = measured.map_or([1280, 720], |slot| [slot.width.round() as u32, slot.height.round() as u32]);
    let aspect = if output.contains(&0) { extracted_scene.map_or(16.0 / 9.0, |scene| scene.aspect.max(0.05)) } else { output[0] as f32 / output[1] as f32 };
    let h = if camera.orthographic_size.is_finite() && camera.orthographic_size > 0.0 { camera.orthographic_size } else { 5.0 };
    let mut view = View { center: position.truncate(), half: Vec2::new(h * aspect, h), pixel: None, standby: None };
    if let Some(pixel) = camera.pixel_perfect_2d {
        let forward = -Vec3::from(world.matrix3.z_axis).normalize_or_zero();
        let up = Vec3::from(world.matrix3.y_axis).normalize_or_zero();
        if extracted_scene.is_some_and(|scene| !scene.draws.is_empty()) { view.standby = Some("Scene has 3D draws"); }
        else if !camera.active || !EditorState::is_entity_active(app, entity) { view.standby = Some("Camera inactive"); }
        else if output.contains(&0) { view.standby = Some("Game viewport is empty"); }
        else {
            let mut extracted = ExtractedCamera::from_pose_ortho(position, forward, up, h, aspect);
            extracted.clear_flags = camera.clear_flags;
            extracted.pixel_perfect_2d = Some(pixel);
            let preview = ExtractedScene { active_camera: Some(entity), camera: extracted, ..Default::default() };
            match preview.pixel_perfect_layout(output, game_viewport_metrics(&app.world).texture_limit) {
                Ok(Some(_)) => {
                    view.pixel = Some(pixel);
                    view.half = Vec2::new(pixel.reference_resolution[0] as f32, pixel.reference_resolution[1] as f32) / (2.0 * pixel.assets_pixels_per_unit as f32);
                }
                Ok(None) => view.standby = Some("Game viewport is empty"),
                Err(reason) => view.standby = Some(reason),
            }
        }
    }
    Some(view)
}

pub(crate) fn align(app: &App, camera: Entity, follow: &CameraFollow2D) -> Option<LocalTransform> {
    let Target::Live(_, _, target, _) = target(app, camera, follow.target) else { return None; };
    let View { half, .. } = framing(app, camera)?;
    let parent = parent_pose(&app.world, camera)?;
    let mut local = *app.world.get::<LocalTransform>(camera)?;
    let offset = finite(follow.offset, 0.0);
    let candidate = [0, 1].map(|i| f64::from(target[i]) + f64::from(offset[i]));
    let center = match (follow.bounds_enabled, follow.bounds_shape) {
        (false, _) => candidate,
        (true, me_render::CameraFollowBoundsShape::Rectangle) => {
            me_base::camera_follow_2d::FollowBounds2D::from_authored(follow.bounds_min, follow.bounds_max).0.clamp_center(candidate, half.to_array().map(f64::from))
        }
        (true, me_render::CameraFollowBoundsShape::ConvexPolygon) => {
            let present = super::polygon::presentation(app, camera);
            let host = app.world.get::<Camera3D>(camera)?;
            let viewport = *app.world.get_resource::<me_render::CameraFollowViewport2D>()?;
            let stacked = app.world.get_resource::<crate::game_input::GameScreenPlan>().and_then(|plan| plan.0.as_ref())
                .is_some_and(|screen| screen.plan.mode() == me_render::CameraStackMode2D::Stacked && screen.plan.members().first().and_then(|m| m.entity()) == Some(camera));
            if present.virtual_active || matches!(present.status, Some(me_render::CameraPolygonStatus2D::UnsupportedPolygonView)) { return None; }
            let view = viewport.polygon_view(host, pose(&app.world, camera, 128)?, stacked)?;
            me_base::camera_polygon_2d::ConvexPolygon2D::new(&follow.bounds_vertices).ok()?.solve(view, candidate).center
        }
    };
    let (u, v, w, t) = (parent.matrix3.x_axis.as_dvec3(), parent.matrix3.y_axis.as_dvec3(), parent.matrix3.z_axis.as_dvec3(), parent.translation.as_dvec3());
    let z = f64::from(local.translation[2]);
    let [rx, ry] = [center[0] - t.x - z * w.x, center[1] - t.y - z * w.y];
    let det = determinant(parent);
    local.translation[0] = ((v.y * rx - v.x * ry) / det) as f32;
    local.translation[1] = ((u.x * ry - u.y * rx) / det) as f32;
    local.translation.into_iter().all(f32::is_finite).then_some(local)
}

pub(crate) fn pixel_frame(view: View, follow: &CameraFollow2D) -> Option<[Vec2; 2]> {
    let pixel = view.pixel?;
    let ppu = f64::from(pixel.assets_pixels_per_unit);
    let [w, h] = pixel.reference_resolution.map(f64::from);
    let [min, max] = bounds(follow);
    let edge = |axis: usize, span: f64, offset: f64| {
        let raw = (f64::from(view.center[axis]) * ppu + offset).round();
        if !follow.bounds_enabled { return raw; }
        let (a, b) = (f64::from(min[axis]), f64::from(max[axis]));
        let lo = (a * ppu).ceil() + if axis == 1 { span } else { 0.0 };
        let hi = (b * ppu).floor() - if axis == 0 { span } else { 0.0 };
        if lo <= hi { raw.clamp(lo, hi) } else { ((a + b) * 0.5 * ppu + offset).round() }
    };
    let (left, top) = (edge(0, w, -w * 0.5), edge(1, h, h * 0.5));
    Some([Vec2::new((left / ppu) as f32, ((top - h) / ppu) as f32), Vec2::new(((left + w) / ppu) as f32, (top / ppu) as f32)])
}
