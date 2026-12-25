//! Editor-only Game camera selection. Automatic output keeps the runtime camera and stack rules.
use crate::{
    menu_engine::{MenuEntry, item_ex},
    state::EditorState,
};
use me_app::App;
use me_ecs::{Entity, World, WorldTransform, bevy_ecs};
use me_render::{Camera3D, CameraProjection, ExtractedCamera, ExtractedScene};
use me_ui_bridge::CanvasScreenPresentation;

#[derive(me_ecs::Resource)]
struct PreviewCamera(Entity);

pub(crate) fn selected(world: &World) -> Option<Entity> {
    world.get_resource::<PreviewCamera>().map(|pick| pick.0)
}

pub(crate) fn set(world: &mut World, camera: Option<Entity>) {
    if let Some(entity) = camera {
        world.insert_resource(PreviewCamera(entity));
    } else {
        world.remove_resource::<PreviewCamera>();
    }
}

fn camera(app: &App, entity: Entity, aspect: f32) -> Option<ExtractedCamera> {
    let world = &app.world;
    let camera = world.get::<Camera3D>(entity)?;
    if !camera.active
        || camera.projection != CameraProjection::Perspective
        || camera.pixel_perfect_2d.is_some()
        || world
            .get::<me_render::CameraTargetTexture>(entity)
            .is_some()
        || world
            .get::<me_render::VirtualCamera2D>(entity)
            .is_some_and(|rig| rig.enabled)
        || !EditorState::is_entity_active(app, entity)
    {
        return None;
    }
    let transform = world.get::<WorldTransform>(entity)?;
    let display = world
        .get_resource::<ExtractedScene>()
        .filter(|scene| scene.uses_runtime_display)
        .and_then(|_| world.get_resource::<me_ecs::transform::RuntimeDisplayTransforms>());
    let transform = me_render::display_transform(display, entity, transform);
    let camera = ExtractedCamera::from_component(camera, transform, aspect, None);
    (camera.view.is_finite() && camera.proj.is_finite()).then_some(camera)
}

pub(crate) fn eligible_selection(app: &App) -> Option<Entity> {
    let entity = selected(&app.world)?;
    let aspect = app.world.get_resource::<ExtractedScene>().map_or(1.0, |scene| scene.aspect);
    camera(app, entity, aspect).map(|_| entity)
}

pub(crate) fn reconcile(app: &mut App, aspect: f32) -> Option<(Entity, ExtractedCamera)> {
    let entity = selected(&app.world)?;
    if !CanvasScreenPresentation::is_configured(&mut app.world)
        && let Some(camera) = camera(app, entity, aspect)
    {
        return Some((entity, camera));
    }
    set(&mut app.world, None);
    None
}

const PREFIX: &str = "GameCameraPick_";
const AUTO: &str = "GameCameraAutomatic";

pub(crate) fn entries(app: &mut App, state: &EditorState) -> Vec<MenuEntry> {
    if state.tools.frame_dbg.frozen(2) {
        return vec![item_ex(
            "GameCameraFrozen",
            None,
            "Resume the Game frame to select a camera",
            "",
            false,
            false,
        )];
    }
    if CanvasScreenPresentation::is_configured(&mut app.world) {
        set(&mut app.world, None);
        return vec![item_ex(
            "GameCameraManaged",
            None,
            "Automatic · 2D stack or managed screen output",
            "",
            false,
            true,
        )];
    }
    let current = reconcile(app, 1.0).map(|(entity, _)| entity);
    let candidates = app
        .world
        .query::<(Entity, &Camera3D)>()
        .iter(&app.world)
        .map(|(entity, _)| entity)
        .collect::<Vec<_>>();
    let mut cameras: Vec<_> = candidates
        .into_iter()
        .filter(|&entity| camera(app, entity, 1.0).is_some())
        .map(|entity| {
            (
                app.world
                    .get::<me_scene::SceneName>(entity)
                    .map_or("Camera", |name| name.0.as_str())
                    .to_owned(),
                entity,
            )
        })
        .collect();
    cameras.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.to_bits().cmp(&b.1.to_bits()))
    });
    let mut rows = vec![item_ex(
        AUTO,
        None,
        "Automatic (game output)",
        "",
        true,
        current.is_none(),
    )];
    if cameras.is_empty() {
        rows.push(item_ex(
            "GameCameraEmpty",
            None,
            "No active perspective screen cameras",
            "",
            false,
            false,
        ));
    }
    let candidates_count = cameras.len();
    let mut choices = Vec::with_capacity(candidates_count);
    for (name, entity) in cameras {
        let identity =
            me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits());
        let label: String = name.chars().take(54).collect();
        choices.push(item_ex(
            format!("{PREFIX}{}", entity.to_bits()),
            None,
            format!("{label} · #{identity}"),
            "",
            true,
            current == Some(entity),
        ));
    }
    // Each menu card fits its viewport even in a scene with hundreds of cameras.
    let mut span = 1usize;
    while choices.len() > 8 {
        let mut source = choices.into_iter();
        let mut pages = Vec::new();
        let mut first = 1;
        while source.len() > 0 {
            let children: Vec<_> = source.by_ref().take(8).collect();
            let last = (first + children.len() * span - 1).min(candidates_count);
            pages.push(crate::menu_engine::submenu(
                format!("game-camera-page-{span}-{first}"),
                None,
                format!("Cameras {first}–{last}"),
                children,
            ));
            first = last + 1;
        }
        span *= 8;
        choices = pages;
    }
    rows.extend(choices);
    rows
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let pick = if id == AUTO {
        None
    } else if let Some(bits) = id.strip_prefix(PREFIX) {
        let Some(entity) = bits.parse().ok().and_then(Entity::try_from_bits) else {
            return true;
        };
        Some(entity)
    } else {
        return false;
    };
    if state.tools.frame_dbg.frozen(2) {
        state.status_message = "Resume the frozen Game frame to change camera.".into();
        return true;
    }
    if let Some(entity) = pick
        && (CanvasScreenPresentation::is_configured(&mut app.world)
            || camera(app, entity, 1.0).is_none())
    {
        reconcile(app, 1.0);
        state.status_message =
            "That perspective camera is no longer available for Game preview.".into();
        return true;
    }
    if selected(&app.world) != pick {
        if state.game_capture_owned() {
            state.release_game_input();
            state.flush_game_pointer(app);
        }
        set(&mut app.world, pick);
        if let Some(slot) = app
            .world
            .get_resource::<super::GameContentSlot>()
            .and_then(|slot| slot.0)
        {
            state.sync_game_slot(app, slot);
        }
    }
    true
}

#[cfg(test)]
mod tests;
