use crate::game_input::{GameCameraFrame, GameContentSlot, GameScreenPlan, game_viewport_metrics, viewport_dimensions};
use crate::state::EditorState;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, World, WorldTransform, transform::RuntimeDisplayTransforms};
use me_render::{Camera3D, CameraFollow2D, CameraProjection, CameraTargetTexture, ExtractedCamera, ExtractedScene, FrameCamera, RenderTextureFrameState};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Guides {
    pub frustum: Option<[[Vec3; 4]; 2]>,
    pub outline: Option<[Vec3; 4]>,
}

pub(super) fn build(app: &App, state: &EditorState, selected: Option<Entity>) -> Guides {
    if !super::gizmo_types::cameras(state) { return Guides::default(); }
    let world = &app.world;
    let selected_camera = selected.filter(|&entity| world.get::<Camera3D>(entity).is_some());
    let frame = match selected_camera {
        Some(entity) => camera_for_entity(world, state, entity),
        None if state.scene_is_2d => screen_frame(world, None)
            .or_else(|| world.get_resource::<ExtractedScene>()?.active_camera.and_then(|entity| camera_for_entity(world, state, entity)))
            .filter(|frame| frame.projection == CameraProjection::Orthographic),
        None => None,
    };
    let Some(frame) = frame else { return Guides::default() };
    let Some(corners) = frame.visible_world_corners() else { return Guides::default() };
    if state.scene_is_2d && frame.projection == CameraProjection::Orthographic {
        // A 2D Scene view needs the visible footprint at the camera, even when Rect is active.
        Guides { outline: Some(corners[0].map(|corner| corner - frame.forward * frame.near)), frustum: None }
    } else {
        Guides { outline: None, frustum: Some(corners) }
    }
}

fn screen_frame(world: &World, entity: Option<Entity>) -> Option<FrameCamera> {
    let accepts = |frame: &FrameCamera| frame.entity.is_some() && entity.is_none_or(|entity| frame.entity == Some(entity));
    if let Some(screen) = world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_ref()) {
        return screen.plan.members().iter().filter_map(|member| member.frame).find(accepts);
    }
    world.get_resource::<GameCameraFrame>().and_then(|game| game.frame).filter(accepts)
}

fn camera_for_entity(world: &World, state: &EditorState, entity: Entity) -> Option<FrameCamera> {
    if world.get::<CameraTargetTexture>(entity).is_some() {
        // The producer publishes the rendered projection after device clamping and script resizes.
        return world.get_resource::<RenderTextureFrameState>()?.camera_frame(entity);
    }
    if let Some(frame) = screen_frame(world, Some(entity)) { return Some(frame); }
    if world.get::<me_render::VirtualCamera2D>(entity).is_some_and(|camera| camera.enabled) { return None; }

    // Preview the selected camera through the Game output dimensions when it is not presented.
    let camera = world.get::<Camera3D>(entity)?;
    let transform = world.get::<WorldTransform>(entity)?;
    let scene = world.get_resource::<ExtractedScene>()?;
    let display = scene.uses_runtime_display.then(|| world.get_resource::<RuntimeDisplayTransforms>()).flatten();
    let transform = me_render::display_transform(display, entity, transform);
    let follow = world.get::<CameraFollow2D>(entity).and_then(|follow| follow.active_bounds(camera));
    let window = game_dimensions(world, state);
    let limit = game_viewport_metrics(world).texture_limit;
    let extracted = ExtractedCamera::from_component(camera, transform, window[0] / window[1], follow);
    let physical = window.map(|side| side.round() as u32);
    let has_3d = scene.has_3d_draws();
    let target = if physical.into_iter().all(|side| side <= limit)
        && extracted.pixel_perfect_layout_for_target(physical, limit, has_3d).is_ok_and(|layout| layout.is_some())
    {
        physical
    } else {
        viewport_dimensions(world, window).map(|side| side.min(limit))
    };
    FrameCamera::from_extracted(extracted, Some(entity), target, limit, has_3d)
}

fn game_dimensions(world: &World, state: &EditorState) -> [f32; 2] {
    if let Some(slot) = world.get_resource::<GameContentSlot>().and_then(|slot| slot.0) {
        return [slot.width, slot.height];
    }
    let [width, height] = state.last_valid_game_slot.map_or([1280.0, 720.0], |(size, _, _)| size);
    match state.game_aspect.ratio() {
        Some(ratio) if width > height * ratio => [(height * ratio).floor().max(1.0), height],
        Some(ratio) => [width, (width / ratio).floor().max(1.0)],
        None => [width, height],
    }
}
