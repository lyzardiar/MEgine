use crate::inspector_panel::prefab::prefab_ops::nested_placement_locked;
use crate::state::{EditorState, euler_deg_to_quat, quat_to_euler_deg};
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch};
use std::sync::Arc;

pub(crate) const MIXED: &str = "—";
type Entry = (Entity, LocalTransform);

pub(crate) fn visible(state: &EditorState, app: &App, e: Entity) -> bool {
    app.world.get::<LocalTransform>(e).is_some() && (app.world.get::<me_scene::RectTransform>(e).is_none()
        && app.world.get::<me_ecs::tilemap::Tilemap>(e).is_none()
        && (!state.is_playing || app.world.get::<me_ecs::tilemap::Grid2D>(e).is_none())
        || app.world.get::<me_scene::UiCanvas>(e).is_some_and(|canvas| canvas.render_mode == me_scene::CanvasRenderMode::WorldSpace))
}

fn rows(tr: &LocalTransform) -> [[f32; 3]; 3] { [tr.translation, quat_to_euler_deg(tr.rotation), tr.scale] }

fn world_rows(app: &App, e: Entity) -> Option<[[f32; 3]; 3]> {
    if let Some(wt) = app.world.get::<WorldTransform>(e) {
        let mat = wt.to_mat4();
        if mat.is_finite() {
            if mat.determinant().abs() > 1e-12 {
                let (scale, rot, pos) = mat.to_scale_rotation_translation();
                if scale.is_finite() && rot.is_finite() && pos.is_finite() {
                    return Some([pos.to_array(), quat_to_euler_deg([rot.x, rot.y, rot.z, rot.w]), scale.to_array()]);
                }
            }
            let pos = mat.w_axis.truncate().to_array();
            let scale = [
                mat.x_axis.truncate().length(),
                mat.y_axis.truncate().length(),
                mat.z_axis.truncate().length(),
            ];
            let rot = app.world.get::<LocalTransform>(e)
                .map(|tr| quat_to_euler_deg(tr.rotation))
                .unwrap_or([0.0; 3]);
            if pos.iter().chain(&rot).chain(&scale).all(|v| v.is_finite()) {
                return Some([pos, rot, scale]);
            }
        }
    }
    app.world.get::<LocalTransform>(e).map(rows)
}

fn world_to_local(app: &App, e: Entity, desired_world: LocalTransform) -> LocalTransform {
    let Some(parent) = app.world.get::<ParentEntity>(e).map(|p| p.0) else { return desired_world; };
    let Some(pwt) = app.world.get::<WorldTransform>(parent) else { return desired_world; };
    let pmat = pwt.to_mat4();
    if !pmat.is_finite() { return desired_world; }
    let desired_pos = Vec3::from_array(desired_world.translation);
    let desired_rot = Quat::from_xyzw(
        desired_world.rotation[0],
        desired_world.rotation[1],
        desired_world.rotation[2],
        desired_world.rotation[3],
    );
    let desired_scale = Vec3::from_array(desired_world.scale);
    if pmat.determinant().abs() > 1e-8 {
        let pinv = pmat.inverse();
        let wmat = Mat4::from_scale_rotation_translation(desired_scale, desired_rot, desired_pos);
        let lmat = pinv * wmat;
        if lmat.is_finite() && lmat.determinant().abs() > 1e-8 {
            let (scale, rot, pos) = lmat.to_scale_rotation_translation();
            if scale.is_finite() && rot.is_finite() && pos.is_finite() {
                return LocalTransform {
                    translation: pos.to_array(),
                    rotation: [rot.x, rot.y, rot.z, rot.w],
                    scale: scale.to_array(),
                    ..LocalTransform::IDENTITY
                };
            }
        }
        // Singular child scale (e.g. [0, 1, 1]) or non-decomposable lmat: convert each TRS component directly.
        let pos = pinv.transform_point3(desired_pos);
        let (parent_scale, parent_rot, _) = pmat.to_scale_rotation_translation();
        let rot = if parent_rot.is_finite() && desired_rot.is_finite() {
            let raw = parent_rot.inverse() * desired_rot;
            if raw.length_squared() > 1e-12 { raw.normalize() } else { Quat::IDENTITY }
        } else {
            desired_rot
        };
        let scale = [
            if parent_scale.x.abs() > 1e-6 { desired_scale.x / parent_scale.x } else { desired_scale.x },
            if parent_scale.y.abs() > 1e-6 { desired_scale.y / parent_scale.y } else { desired_scale.y },
            if parent_scale.z.abs() > 1e-6 { desired_scale.z / parent_scale.z } else { desired_scale.z },
        ];
        if pos.is_finite() && rot.is_finite() && scale.iter().all(|s| s.is_finite()) {
            return LocalTransform {
                translation: pos.to_array(),
                rotation: [rot.x, rot.y, rot.z, rot.w],
                scale,
                ..LocalTransform::IDENTITY
            };
        }
    }
    // Singular parent matrix: subtract parent world translation and divide non-zero column lengths.
    let parent_pos = pmat.w_axis.truncate();
    let parent_scale = [
        pmat.x_axis.truncate().length(),
        pmat.y_axis.truncate().length(),
        pmat.z_axis.truncate().length(),
    ];
    let pos = desired_pos - parent_pos;
    let scale = [
        if parent_scale[0].abs() > 1e-6 { desired_scale.x / parent_scale[0] } else { desired_scale.x },
        if parent_scale[1].abs() > 1e-6 { desired_scale.y / parent_scale[1] } else { desired_scale.y },
        if parent_scale[2].abs() > 1e-6 { desired_scale.z / parent_scale[2] } else { desired_scale.z },
    ];
    LocalTransform {
        translation: if pos.is_finite() { pos.to_array() } else { desired_world.translation },
        rotation: desired_world.rotation,
        scale: if scale.iter().all(|s| s.is_finite()) { scale } else { desired_world.scale },
        ..LocalTransform::IDENTITY
    }
}

/// Read common transform rows across `targets` in either Local or World space.
pub(crate) fn common_in_space_for(targets: &[Entity], app: &App, world_space: bool) -> Option<[[Option<f32>; 3]; 3]> {
    let (&first, rest) = targets.split_first()?;
    let read = |e: Entity| if world_space { world_rows(app, e) } else { app.world.get::<LocalTransform>(e).map(rows) };
    let mut values = read(first)?.map(|row| row.map(Some));
    for &e in rest {
        let next = read(e)?;
        for (i, row) in values.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                if v.is_some_and(|value| value != next[i][j] && (i != 1 || (value - next[i][j]).abs() > 0.0001)) { *v = None; }
            }
        }
    }
    Some(values)
}

/// Read common transform rows across the inspected selection in either Local or World space.
pub(crate) fn common_in_space(state: &EditorState, app: &App, world_space: bool) -> Option<[[Option<f32>; 3]; 3]> {
    common_in_space_for(state.inspected_entities(), app, world_space)
}

fn format_vec3_component(v: f32) -> String {
    if v == 0.0 { return "0".into(); }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_owned() }
}

pub(crate) fn parse_vec3(text: &str) -> Option<[f32; 3]> {
    let trimmed = text.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
    let parts: Vec<&str> = trimmed.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|s| !s.is_empty()).collect();
    if parts.len() != 3 { return None; }
    let x = super::finite_number(parts[0])?;
    let y = super::finite_number(parts[1])?;
    let z = super::finite_number(parts[2])?;
    Some([x, y, z])
}

/// Copy one Transform vector row (`0 = Position`, `1 = Rotation`, `2 = Scale`) to a formatted string.
pub(crate) fn copy_transform_vector(state: &mut EditorState, app: &App, row: usize) -> Option<String> {
    if row > 2 { return None; }
    let e = state.active_inspected_entity().or_else(|| state.inspected_entities().first().copied())?;
    let tr = app.world.get::<LocalTransform>(e)?;
    let v = rows(tr)[row];
    let formatted = format!("{}, {}, {}", format_vec3_component(v[0]), format_vec3_component(v[1]), format_vec3_component(v[2]));
    let _ = crate::inspector_panel::script_console::copy_clipboard(&formatted);
    state.status_message = format!("Copied ({formatted})");
    Some(formatted)
}

/// Paste a `[x, y, z]` vector into one Transform row across all inspected entities in one Undo batch.
pub(crate) fn paste_transform_vector(state: &mut EditorState, app: &mut App, row: usize, text: &str) -> bool {
    if row > 2 { return false; }
    let Some(v) = parse_vec3(text) else {
        state.status_message = "Clipboard does not contain a valid Vec3".into();
        return false;
    };
    let axis = Axis { row, index: 0 };
    if !axis.editable(state, app) { return false; }
    let label = match row { 0 => "Paste Position", 1 => "Paste Rotation", _ => "Paste Scale" };
    edit(state, app, label, |mut tr| {
        match row {
            0 => tr.translation = v,
            1 => tr.rotation = euler_deg_to_quat(v),
            _ => tr.scale = v,
        }
        Some(tr)
    });
    true
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Axis { row: usize, index: usize }

impl Axis {
    pub(crate) fn parse(field: &str) -> Option<Self> {
        let (kind, axis) = field.split_once('_')?;
        let row = match kind { "Pos" => 0, "Rot" => 1, "Scale" => 2, _ => return None };
        let index = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
        Some(Self { row, index })
    }

    pub(crate) fn indices(self) -> [usize; 2] { [self.row, self.index] }

    pub(super) fn draft(self, state: &mut EditorState, app: &App) -> Option<String> {
        if !self.editable(state, app) { return None; }
        Some(common_in_space(state, app, state.inspector_pro.transform_world_space)?[self.row][self.index].map_or_else(|| MIXED.into(), |v| v.to_string()))
    }

    fn editable(self, state: &mut EditorState, app: &App) -> bool {
        if state.inspected_entities().is_empty() || !state.inspected_entities().iter().all(|&e| visible(state, app, e)) { return false; }
        if state.inspected_entities().iter().any(|e| state.locked_entities.contains(&e.to_bits())) {
            state.status_message = "Selection contains a locked GameObject".into();
            return false;
        }
        if self.row == 0 && state.inspected_entities().iter().any(|&e| nested_placement_locked(app, e, "transform.translation")) {
            state.status_message = "Nested placement is locked in the scene".into();
            return false;
        }
        true
    }

    fn update_for(self, mut tr: LocalTransform, value: &super::NumberEdit, linked: bool, index: usize, count: usize, seed: u64) -> Option<LocalTransform> {
        let i = self.index;
        let old = match self.row { 0 => tr.translation[i], 1 => quat_to_euler_deg(tr.rotation)[i], _ => tr.scale[i] };
        let v = value.resolve_for(old, index, count, seed)?;
        if v == old { return Some(tr); }
        match self.row {
            0 => tr.translation[i] = v,
            1 => {
                let mut angles = quat_to_euler_deg(tr.rotation);
                angles[i] = v;
                tr.rotation = euler_deg_to_quat(angles);
            }
            _ => {
                // A collapsed axis has no ratio to apply to the other, nonzero axes.
                if linked && old == 0.0 && tr.scale != [0.0; 3] { return None; }
                tr.scale = super::scaled_axes(tr.scale, i, v, linked);
                if tr.scale[i] != v { return None; }
            }
        }
        Some(tr)
    }

    pub(super) fn apply(self, state: &mut EditorState, app: &mut App, value: &super::NumberEdit) {
        self.apply_in_space(state, app, value, state.inspector_pro.transform_world_space);
    }

    pub(crate) fn apply_in_space(self, state: &mut EditorState, app: &mut App, value: &super::NumberEdit, world_space: bool) {
        if !self.editable(state, app) { return; }
        let linked = state.uniform_scale_lock;
        let targets = state.inspected_entities().to_vec();
        let count = targets.len();
        let mut edits = Vec::with_capacity(count);
        for (idx, e) in targets.into_iter().enumerate() {
            let Some(local) = app.world.get::<LocalTransform>(e).copied() else { return; };
            let next = if world_space {
                let Some(wr) = world_rows(app, e) else { return; };
                let desired = LocalTransform { translation: wr[0], rotation: euler_deg_to_quat(wr[1]), scale: wr[2], ..LocalTransform::IDENTITY };
                let Some(updated) = self.update_for(desired, value, linked, idx, count, e.to_bits()) else {
                    state.status_message = "Transform is outside the supported range".into();
                    return;
                };
                if updated == desired { local } else { world_to_local(app, e, updated) }
            } else {
                let Some(updated) = self.update_for(local, value, linked, idx, count, e.to_bits()) else {
                    state.status_message = "Transform is outside the supported range".into();
                    return;
                };
                updated
            };
            edits.push((e, next));
        }
        state.commit_transforms(app, edits, "edit_transform_num");
    }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, label: &str, update: impl Fn(LocalTransform) -> Option<LocalTransform>) {
    let mut edits = Vec::with_capacity(state.inspected_entities().len());
    for &e in state.inspected_entities() {
        let Some(tr) = app.world.get::<LocalTransform>(e).copied() else { return; };
        let Some(next) = update(tr) else { state.status_message = "Transform is outside the supported range".into(); return; };
        edits.push((e, next));
    }
    state.commit_transforms(app, edits, label);
}

impl EditorState {
    pub(crate) fn commit_transforms(&mut self, app: &mut App, edits: impl IntoIterator<Item = Entry>, label: &str) -> bool {
        let mut ops = Vec::new();
        for (e, tr) in edits {
            let Some(before) = app.world.get::<LocalTransform>(e) else { return false; };
            if self.locked_entities.contains(&e.to_bits()) {
                self.status_message = "Selection contains a locked GameObject".into();
                return false;
            }
            if tr == *before { continue; }
            if !tr.translation.iter().chain(&tr.rotation).chain(&tr.scale).all(|n| n.is_finite()) { return false; }
            if tr.translation != before.translation && nested_placement_locked(app, e, "transform.translation") {
                self.status_message = "Nested placement is locked in the scene".into();
                return false;
            }
            ops.push(SceneOp::SetTransform { entity_bits: e.to_bits(), translation: tr.translation, rotation: tr.rotation, scale: tr.scale });
            if !self.is_playing && self.tools.tl_auto_key {
                let tl = crate::legacy_animation::auto_key(self, app, e, &tr);
                ops.push(crate::canvas_ops::edit_op(e, CanvasComponentEdit::Timeline(Some(Box::new(tl)))));
            }
        }
        !ops.is_empty() && self.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Scrub {
    initial: Arc<[Entry]>,
    initial_world: Option<Arc<[Entry]>>,
    world_space: bool,
    axis: Axis,
    field: String,
    start: f32,
    linked: bool,
    planar: bool,
    mods: (bool, bool, bool),
}

impl Scrub {
    pub(crate) fn begin(state: &mut EditorState, app: &App, field: &str, start: f32, shift: bool) -> Option<Self> {
        let axis = Axis::parse(field)?;
        if !axis.editable(state, app) { return None; }
        let initial: Arc<[Entry]> = state.inspected_entities().iter().map(|&e| (e, *app.world.get::<LocalTransform>(e).unwrap())).collect();
        let world_space = state.inspector_pro.transform_world_space;
        let initial_world = world_space.then(|| {
            initial.iter().map(|&(e, local)| {
                let wr = world_rows(app, e).unwrap_or_else(|| rows(&local));
                let world_tr = LocalTransform { translation: wr[0], rotation: euler_deg_to_quat(wr[1]), scale: wr[2], ..LocalTransform::IDENTITY };
                (e, world_tr)
            }).collect()
        });
        let linked = state.uniform_scale_lock;
        let planar = linked && shift && axis.row == 2 && axis.index != 2;
        Some(Self { initial, initial_world, world_space, axis, field: field.into(), start, linked, planar, mods: (shift, false, false) })
    }

    fn valid(&self, state: &EditorState, app: &App) -> bool {
        self.initial.iter().map(|&(e, _)| e).eq(state.inspected_entities().iter().copied())
            && self.initial.iter().all(|&(e, _)| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<LocalTransform>(e).is_some())
    }

    fn target_local(&self, app: &App, idx: usize, x: f32, shift: bool, alt: bool, ctrl: bool) -> Option<LocalTransform> {
        let (e, tr) = self.initial[idx];
        if self.world_space && let Some(initial_world) = &self.initial_world {
            let (_, world_tr) = initial_world[idx];
            let desired_world = self.value_with_mods(world_tr, x, shift, alt, ctrl)?;
            if desired_world == world_tr { return Some(tr); }
            return Some(world_to_local(app, e, desired_world));
        }
        self.value_with_mods(tr, x, shift, alt, ctrl)
    }

    fn value_with_mods(&self, mut tr: LocalTransform, x: f32, shift: bool, alt: bool, ctrl: bool) -> Option<LocalTransform> {
        let delta = x - self.start;
        if delta.abs() < 3.0 { return Some(tr); }
        let z = tr.scale[2];
        if self.planar {
            tr.scale[2] = 0.0;
            let mut next = self.axis.update_for(tr, &super::NumberEdit::Add(delta * 0.02), self.linked, 0, 1, 0)?;
            next.scale[2] = z;
            return Some(next);
        }
        let base_rate = if self.axis.row == 1 { 0.5 } else { 0.02 };
        let mult = if alt { 10.0 } else if shift { 0.1 } else { 1.0 };
        let raw_delta = delta * base_rate * mult;
        let edit = if ctrl {
            let step = match self.axis.row { 0 => 1.0, 1 => 15.0, _ => 0.25 };
            let i = self.axis.index;
            let old = match self.axis.row { 0 => tr.translation[i], 1 => quat_to_euler_deg(tr.rotation)[i], _ => tr.scale[i] };
            super::NumberEdit::Set(((old + raw_delta) / step).round() * step)
        } else {
            super::NumberEdit::Add(raw_delta)
        };
        self.axis.update_for(tr, &edit, self.linked, 0, 1, 0)
    }

    pub(crate) fn preview_with_modifiers(&mut self, state: &EditorState, app: &mut App, x: f32, shift: bool, alt: bool, ctrl: bool) -> bool {
        self.mods = (shift, alt, ctrl);
        if !self.valid(state, app) { return false; }
        for (idx, &(e, _)) in self.initial.iter().enumerate() {
            let Some(next) = self.target_local(app, idx, x, shift, alt, ctrl) else { return false; };
            *app.world.get_mut::<LocalTransform>(e).unwrap() = next;
        }
        true
    }

    pub(crate) fn restore(&self, app: &mut App) -> bool {
        let mut changed = false;
        for &(e, tr) in &*self.initial {
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(e) && *live != tr { *live = tr; changed = true; }
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, x: f32) {
        let (shift, alt, ctrl) = self.mods;
        self.finish_with_modifiers(state, app, x, shift, alt, ctrl);
    }

    pub(crate) fn finish_with_modifiers(self, state: &mut EditorState, app: &mut App, x: f32, shift: bool, alt: bool, ctrl: bool) {
        let changed = self.restore(app);
        if self.valid(state, app) {
            if (x - self.start).abs() < 3.0 {
                super::begin_number_edit(state, app, &self.field);
            } else if let Some(next) = self.initial.iter().enumerate().map(|(idx, &(e, _))| Some((e, self.target_local(app, idx, x, shift, alt, ctrl)?))).collect::<Option<Vec<_>>>()
                && state.commit_transforms(app, next, "scrub_transform") { return; }
        }
        if changed { state.sync_after_scene_edit(app); }
    }
}
