use super::{EditorState, drag_parent};
use crate::{rect_tool_layout::named_stroke_segment, theme_ext::pk};
use me_app::App;
use me_base::{Affine3A, Mat3, Mat4, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform, tilemap::{Grid2D, Tilemap}};
use me_render::{GizmoAxis, GizmoMode};
use me_scene::{RectTransform, TransactionBatch, UiCanvas};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const LABEL: &str = "Move selected objects";
pub(super) const ONLY_MOVE: &str = "Move is the available transform tool for a multi-selection.";

#[derive(Clone, Debug)]
pub(super) struct BatchMove {
    selected: Vec<Entity>,
    targets: Vec<Target>,
    camera: Mat4,
}

#[derive(Clone, Debug)]
struct Target {
    entity: Entity,
    parent: Option<(Entity, WorldTransform)>,
    ancestors: Vec<(Entity, LocalTransform)>,
    to_local: Mat3,
    to_world: Mat3,
    before: LocalTransform,
    preview: LocalTransform,
}

fn camera(state: &EditorState, rect: UiRect) -> Mat4 {
    let camera = state.build_scene_camera(rect.width / rect.height.max(1.0));
    camera.proj * camera.view
}

fn valid_transform(value: LocalTransform) -> bool {
    value.translation_vec().is_finite() && value.rotation_quat().is_normalized() && value.scale_vec().is_finite()
}

fn validate_space(state: &EditorState, app: &App, mut entity: Entity) -> Result<(), &'static str> {
    let world = &app.world;
    if state.anim2d.auto_key && let Some(session) = state.anim2d.preview
        && let Some(player) = world.get::<me_scene::animation_2d::AnimationPlayer2D>(session.owner)
        && (entity == session.owner || player.bindings().values().any(|target| target.target(world) == Some(entity)))
    {
        return Err("Finish 2D Timeline Auto Key before moving multiple GameObjects.");
    }
    if !EditorState::is_entity_active(app, entity) {
        return Err("All selected objects must be active.");
    }
    if world.get::<Tilemap>(entity).is_some() || world.get::<Grid2D>(entity).is_some() {
        return Err("Move tile layers and grids individually with their tile tools.");
    }
    for _ in 0..world.entities().len() {
        if crate::timeline_2d_actions::driven(state, world, entity, &[me_anim::anim2d::TrackProperty2D::LocalTranslation]) {
            return Err("A 2D Timeline preview drives a selected transform or its parent.");
        }
        if world.get::<RectTransform>(entity).is_some() || world.get::<UiCanvas>(entity).is_some() {
            return Err("Move Canvas and RectTransform objects with their layout tools.");
        }
        if world.get::<LocalTransform>(entity).is_none_or(|value| !valid_transform(*value)) {
            return Err("Correct invalid or missing transforms before moving the selection.");
        }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return Ok(()) };
        entity = parent.0;
    }
    Err("The selection contains an invalid hierarchy.")
}

impl BatchMove {
    pub(super) fn start(state: &EditorState, app: &App, rect: UiRect) -> Result<Self, &'static str> {
        let selected = state.selected_entities().to_vec();
        let roots = state.selected_roots(app)?;
        for &entity in &selected { validate_space(state, app, entity)?; }
        let targets = roots.into_iter().map(|entity| {
            let parent = drag_parent(&app.world, entity).ok_or("A parent transform is unavailable.")?;
            let mut ancestors = Vec::new();
            let mut current = parent.map(|(entity, _)| entity);
            while let Some(ancestor) = current {
                let local = *app.world.get::<LocalTransform>(ancestor).ok_or("A parent transform is unavailable.")?;
                ancestors.push((ancestor, local));
                current = app.world.get::<ParentEntity>(ancestor).map(|link| link.0);
            }
            let authored = ancestors.iter().rev().fold(Affine3A::IDENTITY, |world, (_, local)| world * local.to_affine());
            if parent.is_some_and(|(_, cached)| !cached.to_mat4().abs_diff_eq(Mat4::from(authored), 1e-4)) {
                return Err("A parent transform has not finished updating.");
            }
            let to_world = Mat3::from_mat4(Mat4::from(authored));
            if !to_world.is_finite() || to_world.determinant() == 0.0 {
                return Err("A parent transform is singular.");
            }
            let to_local = to_world.inverse();
            if !to_local.is_finite() { return Err("A parent transform is singular."); }
            let before = *app.world.get::<LocalTransform>(entity).ok_or("A selected transform disappeared.")?;
            Ok(Target { entity, parent, ancestors, to_local, to_world, before, preview: before })
        }).collect::<Result<Vec<_>, _>>()?;
        Ok(Self { selected, targets, camera: camera(state, rect) })
    }

    pub(super) fn current(&self, state: &EditorState, app: &App, rect: UiRect) -> bool {
        !state.is_playing && !state.is_paused && state.gizmo_mode == GizmoMode::Translate
            && !state.rect_tool && state.tile_brush.mode().is_none() && !state.tools.frame_dbg.frozen(0)
            && self.camera == camera(state, rect)
            && state.selected_entities() == self.selected.as_slice()
            && state.selected_roots(app).is_ok_and(|roots| roots.len() == self.targets.len()
                && roots.iter().zip(&self.targets).all(|(root, target)| *root == target.entity))
            && self.selected.iter().all(|&entity| validate_space(state, app, entity).is_ok())
            && self.targets.iter().all(|target| {
                app.world.get::<LocalTransform>(target.entity) == Some(&target.preview)
                    && drag_parent(&app.world, target.entity) == Some(target.parent)
                    && target.ancestors.iter().enumerate().all(|(index, (ancestor, local))| {
                        app.world.get::<LocalTransform>(*ancestor) == Some(local)
                            && app.world.get::<ParentEntity>(*ancestor).map(|link| link.0)
                                == target.ancestors.get(index + 1).map(|(parent, _)| *parent)
                    })
            })
    }

    pub(super) fn preview(&mut self, world: &mut me_ecs::World, delta: Vec3) -> bool {
        if !delta.is_finite() { return false; }
        let magnitude = delta.length();
        if !magnitude.is_finite() { return false; }
        let tolerance = (magnitude * 1e-4).max(1e-6);
        let next = self.targets.iter().map(|target| {
            let local = target.before.translation_vec() + target.to_local * delta;
            let realized = target.to_world * (local - target.before.translation_vec());
            (local.is_finite() && realized.is_finite() && realized.distance(delta) <= tolerance).then_some(local)
        }).collect::<Option<Vec<_>>>();
        let Some(next) = next else { return false };
        for (target, local) in self.targets.iter_mut().zip(next) {
            target.preview.translation = local.to_array();
            *world.get_mut::<LocalTransform>(target.entity).expect("validated move target") = target.preview;
        }
        true
    }

    pub(super) fn finish(&self, state: &mut EditorState, app: &mut App, commit: bool) {
        if state.is_playing { return; }
        let mut ops = Vec::new();
        let mut restored = false;
        for target in &self.targets {
            if target.preview == target.before || app.world.get::<LocalTransform>(target.entity) != Some(&target.preview) { continue; }
            *app.world.get_mut::<LocalTransform>(target.entity).expect("validated preview owner") = target.before;
            restored = true;
            if commit {
                state.append_transform_ops(app, target.entity, target.preview, &mut ops);
            }
        }
        if commit && !ops.is_empty() {
            if state.commit_tx(app, TransactionBatch { label: LABEL.into(), ops }).is_none() {
                state.status_message = "Could not move the selection. The original transforms were restored.".into();
                state.sync_after_scene_edit(app);
            }
        } else if restored {
            state.sync_after_scene_edit(app);
        }
    }
}

const AXIS_LENGTH: f32 = 34.0;
const CENTER_HALF: f32 = 5.0;

#[derive(Clone, Copy)]
struct PlaneHandles {
    center: Vec2,
    per_pixel: Vec2,
}

impl PlaneHandles {
    fn new(state: &EditorState, origin: Vec3, rect: UiRect) -> Option<Self> {
        if rect.width <= 0.0 || rect.height <= 0.0 { return None; }
        let matrix = camera(state, rect);
        let clip = matrix * origin.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) { return None; }
        let ndc = clip.truncate() / clip.w;
        let center = Vec2::new(rect.x + (1.0 + ndc.x) * 0.5 * rect.width, rect.y + (1.0 - ndc.y) * 0.5 * rect.height);
        let per_pixel = Vec2::new(2.0 / (matrix.x_axis.x * rect.width), 2.0 / (matrix.y_axis.y * rect.height));
        (per_pixel.is_finite() && rect.contains(center.x, center.y)).then_some(Self { center, per_pixel })
    }

    fn pick(self, point: Vec2) -> Option<GizmoAxis> {
        let delta = point - self.center;
        if delta.abs().max_element() <= CENTER_HALF { return Some(GizmoAxis::All); }
        if delta.y.abs() <= CENTER_HALF && (CENTER_HALF..=AXIS_LENGTH + CENTER_HALF).contains(&delta.x) { return Some(GizmoAxis::X); }
        if delta.x.abs() <= CENTER_HALF && (CENTER_HALF..=AXIS_LENGTH + CENTER_HALF).contains(&-delta.y) { return Some(GizmoAxis::Y); }
        None
    }
}

pub(super) fn pick_2d(state: &EditorState, origin: Vec3, rect: UiRect, cursor: [f32; 2]) -> Option<(GizmoAxis, Vec2)> {
    if !rect.contains(cursor[0], cursor[1]) { return None; }
    let handles = PlaneHandles::new(state, origin, rect)?;
    Some((handles.pick(Vec2::from_array(cursor))?, handles.per_pixel))
}

pub(crate) fn draw_2d(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if !state.scene_is_2d || !state.multi_selected() { return; }
    let Some(primary) = state.selected.filter(|&e| super::handles_visible(state, app, e)) else { return };
    let Some(origin) = super::gizmo_origin_for(state, app, primary) else { return };
    let rect = UiRect { width, height, ..Default::default() };
    let Some(handles) = PlaneHandles::new(state, origin, rect) else { return };
    let center = handles.center;
    for (axis, direction, color, label) in [
        (GizmoAxis::X, Vec2::X, pk::AXIS_X, "MoveGroup2DX"),
        (GizmoAxis::Y, Vec2::NEG_Y, pk::AXIS_Y, "MoveGroup2DY"),
    ] {
        let color = if state.hovered_gizmo_axis == Some(axis) { pk::HI } else { color };
        let end = center + direction * AXIS_LENGTH;
        named_stroke_segment(tree, parent, rect, [center, end], color, 2.0, false, label);
        square(tree, parent, label, end, color, 8.0);
    }
    let color = if state.hovered_gizmo_axis == Some(GizmoAxis::All) { pk::PINK } else { pk::HI };
    square(tree, parent, "MoveGroup2DXY", center, color, CENTER_HALF * 2.0);
}

fn square(tree: &mut UiTree, parent: UiNodeId, label: &str, center: Vec2, color: [f32; 4], size: f32) {
    let node = tree.spawn(label, WidgetKind::Panel, UiStyle {
        width: Some(size), height: Some(size), fill_color: color, overlay: true, corner_radius: 1.0,
        hit_test_transparent: true, absolute_pos: Some((center - Vec2::splat(size * 0.5)).to_array()), ..Default::default()
    });
    tree.add_child(parent, node);
}

#[cfg(test)]
mod tests;
