//! Inspector camera previews share the existing pointer lifetime with Prefab sliders.
//! Only the dragged field is restored before committing the final camera transaction.
use crate::{canvas_ops::edit_op, prefab_input, state::EditorState};
use me_app::App;
use me_ecs::{Entity, bevy_ecs};
use me_render::{Camera3D, CameraProjection, PixelPerfectCamera2D, VirtualCamera2D};
use me_scene::{CanvasComponentEdit as Edit, TransactionBatch};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod pixel_tests;

pub(crate) fn editable(state: &EditorState, app: &App, owner: Entity) -> bool {
    !state.locked_entities.contains(&owner.to_bits()) && state.code.debugger.paused.is_none()
        && app.world.get::<Camera3D>(owner).is_some() && app.world.get::<VirtualCamera2D>(owner).is_none_or(|camera| !camera.enabled)
}

fn commit(state: &mut EditorState, app: &mut App, owner: Entity, camera: Camera3D, label: &str) -> bool {
    if app.world.get::<Camera3D>(owner).is_none_or(|current| *current == camera) { return false; }
    let ops = vec![edit_op(owner, Edit::Camera(Some(camera)))];
    state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some()
}

#[derive(Clone, Copy, PartialEq)]
enum Field { Fov, Near, Far, Background, Sky }

impl Field {
    fn copy(self, from: &Camera3D, to: &mut Camera3D) {
        match self {
            Self::Fov => to.fov_y_degrees = from.fov_y_degrees,
            Self::Near => to.near = from.near,
            Self::Far => to.far = from.far,
            Self::Background | Self::Sky => to.clear_color = from.clear_color,
        }
    }

    fn matches(self, a: &Camera3D, b: &Camera3D) -> bool {
        match self {
            Self::Fov => a.fov_y_degrees.to_bits() == b.fov_y_degrees.to_bits(),
            Self::Near => a.near.to_bits() == b.near.to_bits(),
            Self::Far => a.far.to_bits() == b.far.to_bits(),
            Self::Background | Self::Sky => a.clear_color.map(f32::to_bits) == b.clear_color.map(f32::to_bits),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Fov => "Edit Camera Field of View",
            Self::Near => "Edit Camera Near Clip",
            Self::Far => "Edit Camera Far Clip",
            Self::Background | Self::Sky => "Edit Camera Background",
        }
    }
}

pub(crate) struct Drag {
    owner: Entity,
    field: Field,
    before: Camera3D,
    preview: Camera3D,
}

impl Drag {
    pub(crate) fn finish(self, app: &mut App, state: &mut EditorState, apply: bool) {
        let Self { owner, field, before, preview } = self;
        let Some(current) = app.world.get::<Camera3D>(owner).copied() else { return; };
        // A replacement camera or an external edit to the same field wins over a stale gesture.
        if !field.matches(&current, &preview) { return; }
        let still_target = if field == Field::Sky { crate::lighting_panel::find_main_camera(app) == Some(owner) }
            else { state.inspected_entity() == Some(owner) };
        if let Some(mut camera) = app.world.get_mut::<Camera3D>(owner) { field.copy(&before, &mut camera); }
        if apply && still_target && editable(state, app, owner) && !field.matches(&before, &current)
            && (field != Field::Fov || current.projection == CameraProjection::Perspective)
            && commit(state, app, owner, current, field.label()) { return; }
        prefab_input::refresh_preview(state, app);
    }
}

fn stage(state: &mut EditorState, app: &mut App, owner: Entity, field: Field, before: Camera3D, next: Camera3D) {
    if field.matches(&before, &next) { return; }
    let Some(session) = &mut state.prefab_drag else {
        commit(state, app, owner, next, field.label());
        return;
    };
    if session.has_field() { return; }
    let drag = session.camera.get_or_insert(Drag { owner, field, before, preview: before });
    if drag.owner != owner || drag.field != field || !field.matches(&drag.preview, &before) { return; }
    if let Some(mut camera) = app.world.get_mut::<Camera3D>(owner) { field.copy(&next, &mut camera); }
    drag.preview = next;
    prefab_input::refresh_preview(state, app);
}

// Keep the opposite plane fixed, even when 0.01 is smaller than one float step.
pub(super) fn clip_value(camera: &Camera3D, id: &str, requested: f32) -> f32 {
    match id {
        "Slider_CamNear" => requested.min((camera.far - 0.01).min(camera.far.next_down())).max(0.01),
        "Slider_CamFar" => requested.max((camera.near + 0.01).max(camera.near.next_up())).max(0.01),
        _ => requested,
    }
}

pub(super) fn slider(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, t: f32) -> bool {
    if !matches!(id, "Slider_CamFov" | "Slider_CamNear" | "Slider_CamFar") { return false; }
    if !t.is_finite() || !editable(state, app, owner) { return true; }
    let Some(before) = app.world.get::<Camera3D>(owner).copied() else { return true; };
    let mut next = before;
    let t = t.clamp(0.0, 1.0);
    let (field, key, value) = match id {
        "Slider_CamFov" if before.projection == CameraProjection::Perspective => (Field::Fov, "camera.fov_y_degrees", &mut next.fov_y_degrees),
        "Slider_CamNear" => (Field::Near, "camera.near", &mut next.near),
        "Slider_CamFar" => (Field::Far, "camera.far", &mut next.far),
        _ => return true,
    };
    let (min, max) = super::fields::range(id).unwrap();
    *value = clip_value(&before, id, min + t * (max - min));
    if !value.is_finite() { return true; }
    if !prefab_input::edit(state, app, owner, key, value) {
        stage(state, app, owner, field, before, next);
    }
    true
}

pub(crate) fn clear_color(state: &mut EditorState, app: &mut App, owner: Entity, rgba: [f32; 4], sky: bool) {
    if !rgba.into_iter().all(f32::is_finite) || !editable(state, app, owner) { return; }
    if prefab_input::edit(state, app, owner, "camera.clear_color", &rgba) { return; }
    let Some(before) = app.world.get::<Camera3D>(owner).copied() else { return; };
    let field = if sky { Field::Sky } else { Field::Background };
    stage(state, app, owner, field, before, Camera3D { clear_color: rgba, ..before });
}

// Disabled cameras serialize None. Remember settings only for this live editor entity.
#[derive(me_ecs::Component)]
struct DisabledPixel(PixelPerfectCamera2D);

pub(crate) fn toggle_pixel(state: &mut EditorState, app: &mut App, owner: Entity) {
    if !editable(state, app, owner) { return; }
    let Some(mut camera) = app.world.get::<Camera3D>(owner).copied() else { return; };
    let old = camera.pixel_perfect_2d.take();
    if old.is_none() {
        if camera.projection != CameraProjection::Orthographic { return; }
        camera.pixel_perfect_2d = Some(app.world.get::<DisabledPixel>(owner).map(|cache| cache.0).unwrap_or_default());
    }
    if commit(state, app, owner, camera, "Toggle Pixel Perfect 2D") && let Some(settings) = old {
        app.world.entity_mut(owner).insert(DisabledPixel(settings));
    }
}

pub(super) fn clear_pixel_cache(app: &mut App, owner: Entity) {
    if let Ok(mut entity) = app.world.get_entity_mut(owner) { entity.remove::<DisabledPixel>(); }
}
