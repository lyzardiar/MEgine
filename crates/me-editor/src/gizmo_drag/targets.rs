use crate::{inspector_panel::prefab::prefab_ops::nested_placement_locked, state::EditorState};
use me_app::App;
use me_base::{Mat3, Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use std::{cell::Cell, collections::HashSet};

#[derive(Clone, Debug)]
pub(super) struct Target {
    entity: Entity,
    parent: Option<Entity>,
    planar_ancestors: Vec<(Entity, LocalTransform)>,
    pub initial: LocalTransform,
    preview: Cell<LocalTransform>,
    pub position: Vec3,
    world_to_parent: Mat3,
    planar_basis: Option<Mat3>,
    parent_rotation: Quat,
}

impl Target {
    pub fn rotate_world(&self, delta: Quat) -> [f32; 4] {
        (self.parent_rotation.inverse() * delta * self.parent_rotation * self.initial.rotation_quat()).normalize().to_array()
    }

    fn planar_rotation_axis(&self) -> Option<Vec3> {
        let basis = self.planar_basis?;
        super::rotation_axis_in_parent(basis, self.world_to_parent, Vec3::Z)
    }

    fn planar_scale_axis(&self, axis: me_render::GizmoAxis, rotation: Quat) -> Option<usize> {
        let basis = self.planar_basis?;
        super::scale_component(basis, self.world_to_parent, self.initial.rotation_quat(), rotation * axis.unit())
    }

    pub fn rotate_planar(&self, angle: f32) -> [f32; 4] {
        let axis = self.planar_rotation_axis().expect("validated planar rotation");
        (Quat::from_axis_angle(axis, angle) * self.initial.rotation_quat()).normalize().to_array()
    }

    pub fn scale_planar(&self, axis: me_render::GizmoAxis, basis: Quat, factor: f32) -> [f32; 3] {
        let mut scale = self.initial.scale;
        if axis == me_render::GizmoAxis::All {
            scale[0] *= 1.0 + factor;
            scale[1] *= 1.0 + factor;
        } else {
            scale[self.planar_scale_axis(axis, basis).expect("validated planar scale")] *= 1.0 + factor;
        }
        scale
    }

    pub fn translate_world(&self, delta: Vec3) -> [f32; 3] {
        (Vec3::from_array(self.initial.translation) + self.world_to_parent * delta).to_array()
    }
}

#[derive(Clone, Debug)]
pub(super) struct Targets {
    selection: Vec<Entity>,
    roots: Vec<Target>,
    playing: bool,
}

pub(crate) fn world_rotation(app: &App, entity: Entity) -> Option<Quat> {
    let mut rotation = Quat::IDENTITY;
    let mut current = entity;
    for _ in 0..app.world.entities().len() {
        rotation = app.world.get::<LocalTransform>(current)?.rotation_quat() * rotation;
        let Some(parent) = app.world.get::<ParentEntity>(current) else {
            let len = rotation.length_squared();
            return (len.is_finite() && len > 0.0).then(|| rotation.normalize());
        };
        current = parent.0;
    }
    None
}

fn available(state: &EditorState, app: &App, e: Entity) -> bool {
    state.scene_pickable(e) && EditorState::is_entity_active(app, e) && app.world.get::<LocalTransform>(e).is_some()
        && !crate::timeline_panel::preview::current(state).is_some_and(|p| p.owner == e)
        && !crate::polygon_vertices::is_editing(state, app, e)
}

impl Targets {
    pub fn capture(state: &EditorState, app: &App, moves: bool) -> Option<Self> {
        let selection = state.selected_entities();
        if !selection.iter().all(|&e| available(state, app, e)) { return None; }
        let selected: HashSet<_> = selection.iter().copied().collect();
        let mut roots = Vec::new();
        for &entity in selection {
            let parent = app.world.get::<ParentEntity>(entity).map(|p| p.0);
            let mut ancestor = parent;
            let mut depth = 0;
            let mut planar_ancestors = Vec::new();
            while let Some(p) = ancestor {
                if selected.contains(&p) { break; }
                if state.scene_is_2d { planar_ancestors.push((p, *app.world.get::<LocalTransform>(p)?)); }
                depth += 1;
                if depth >= app.world.entities().len() { return None; }
                ancestor = app.world.get::<ParentEntity>(p).map(|link| link.0);
            }
            if ancestor.is_some() { continue; }
            if moves && nested_placement_locked(app, entity, "transform.translation") { return None; }
            let initial = *app.world.get::<LocalTransform>(entity)?;
            let position = app.world.get::<WorldTransform>(entity)?.translation();
            if !position.is_finite() || !initial.rotation_quat().is_normalized() || !initial.scale_vec().is_finite() { return None; }
            let mut world_to_parent = Mat3::IDENTITY;
            let mut parent_rotation = Quat::IDENTITY;
            let mut basis = Mat3::IDENTITY;
            if let Some(p) = parent {
                parent_rotation = world_rotation(app, p)?;
                if moves || state.scene_is_2d {
                    basis = Mat3::from_mat4(app.world.get::<WorldTransform>(p)?.to_mat4());
                    let det = basis.determinant();
                    if !det.is_finite() || det == 0.0 { return None; }
                    world_to_parent = basis.inverse();
                    if !world_to_parent.is_finite() { return None; }
                }
            }
            roots.push(Target { entity, parent, planar_ancestors, initial, preview: Cell::new(initial), position, world_to_parent, planar_basis: state.scene_is_2d.then_some(basis), parent_rotation });
        }
        (!roots.is_empty()).then(|| Self { selection: selection.to_vec(), roots, playing: state.is_playing })
    }

    pub fn planar_supported(&self, mode: me_render::GizmoMode, axis: me_render::GizmoAxis, rotation: Quat) -> bool {
        use me_render::{GizmoAxis, GizmoMode};
        self.roots.iter().all(|target| match mode {
            GizmoMode::Rotate => target.planar_rotation_axis().is_some(),
            GizmoMode::Scale if axis != GizmoAxis::All => target.planar_scale_axis(axis, rotation).is_some(),
            GizmoMode::Scale => {
                let Some(parent) = target.planar_basis else { return false; };
                let world = parent * Mat3::from_quat(target.initial.rotation_quat());
                world.x_axis.z.abs() <= 1e-4 && world.y_axis.z.abs() <= 1e-4 && world.z_axis.truncate().length() <= 1e-4
            }
            _ => true,
        })
    }

    pub fn valid(&self, state: &EditorState, app: &App) -> bool {
        self.selection == state.selected_entities() && state.is_playing == self.playing && !state.is_paused
            && self.selection.iter().all(|&e| available(state, app, e))
            && self.roots.iter().all(|target| app.world.get::<ParentEntity>(target.entity).map(|p| p.0) == target.parent
                && app.world.get::<LocalTransform>(target.entity) == Some(&target.preview.get())
                && target.planar_ancestors.iter().enumerate().all(|(index, (ancestor, local))| {
                    app.world.get::<LocalTransform>(*ancestor) == Some(local)
                        && app.world.get::<ParentEntity>(*ancestor).map(|link| link.0)
                            == target.planar_ancestors.get(index + 1).map(|(parent, _)| *parent)
                }))
    }

    pub fn restore(&self, app: &mut App) {
        for target in &self.roots {
            if let Some(mut tr) = app.world.get_mut::<LocalTransform>(target.entity) && *tr == target.preview.get() {
                *tr = target.initial;
                target.preview.set(target.initial);
            }
        }
    }

    pub fn preview(&self, app: &mut App, change: impl Fn(&Target) -> LocalTransform) {
        for target in &self.roots {
            let next = change(target);
            if !next.translation.iter().chain(&next.rotation).chain(&next.scale).all(|v| v.is_finite()) { self.restore(app); return; }
            let Some(mut tr) = app.world.get_mut::<LocalTransform>(target.entity) else { self.restore(app); return; };
            *tr = next;
            target.preview.set(next);
        }
    }

    pub fn finish(&self, state: &mut EditorState, app: &mut App) {
        let valid = self.valid(state, app);
        let edits: Vec<_> = self.roots.iter().filter_map(|target| Some((target.entity, *app.world.get::<LocalTransform>(target.entity)?))).collect();
        self.restore(app);
        if !valid || !state.commit_transforms(app, edits, "gizmo_transform") { state.sync_after_scene_edit(app); }
    }
}

pub(crate) fn move_to_view(state: &mut EditorState, app: &mut App, align: bool) {
    let Some(active) = state.selected else { return; };
    let Some(targets) = Targets::capture(state, app, true) else { return; };
    let Some(transform) = app.world.get::<WorldTransform>(active) else { return; };
    let pivot = transform.translation();
    let (position, rotation) = state.scene_camera_pose();
    let Some(current) = world_rotation(app, active) else { return; };
    let delta = (rotation * current.inverse()).normalize();
    let edits = targets.roots.iter().map(|target| {
        let mut tr = target.initial;
        tr.translation = target.translate_world(if align {
            tr.rotation = target.rotate_world(delta);
            position + delta * (target.position - pivot) - target.position
        } else { state.cam_target - pivot });
        (target.entity, tr)
    }).collect::<Vec<_>>();
    state.commit_transforms(app, edits, if align { "align_with_view" } else { "move_to_view" });
}
