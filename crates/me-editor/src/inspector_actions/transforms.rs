use crate::inspector_panel::prefab::prefab_ops::nested_placement_locked;
use crate::state::{EditorState, euler_deg_to_quat, quat_to_euler_deg};
use me_anim::TimelinePlayer;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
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

pub(crate) fn common(state: &EditorState, app: &App) -> Option<[[Option<f32>; 3]; 3]> {
    let (&first, rest) = state.inspected_entities().split_first()?;
    let mut values = rows(app.world.get::<LocalTransform>(first)?).map(|row| row.map(Some));
    for &e in rest {
        let next = rows(app.world.get::<LocalTransform>(e)?);
        for (i, row) in values.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                if v.is_some_and(|value| value != next[i][j] && (i != 1 || (value - next[i][j]).abs() > 0.0001)) { *v = None; }
            }
        }
    }
    Some(values)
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

    pub(super) fn draft(self, state: &mut EditorState, app: &App) -> Option<String> {
        if !self.editable(state, app) { return None; }
        Some(common(state, app)?[self.row][self.index].map_or_else(|| MIXED.into(), |v| v.to_string()))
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

    fn update(self, mut tr: LocalTransform, value: f32, relative: bool, linked: bool) -> Option<LocalTransform> {
        let i = self.index;
        let old = match self.row { 0 => tr.translation[i], 1 => quat_to_euler_deg(tr.rotation)[i], _ => tr.scale[i] };
        let v = if relative { old + value } else { value };
        if !v.is_finite() { return None; }
        if v == old { return Some(tr); }
        match self.row {
            0 => tr.translation[i] = v,
            1 => {
                let mut angles = quat_to_euler_deg(tr.rotation);
                angles[i] = v;
                tr.rotation = euler_deg_to_quat(angles);
            }
            _ => {
                tr.scale = super::scaled_axes(tr.scale, i, v, linked);
                if tr.scale[i] != v { return None; }
            }
        }
        Some(tr)
    }

    pub(super) fn apply(self, state: &mut EditorState, app: &mut App, value: f32) {
        if !self.editable(state, app) { return; }
        let linked = state.uniform_scale_lock;
        edit(state, app, "edit_transform_num", |tr| self.update(tr, value, false, linked));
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
            if self.tools.tl_auto_key {
                let mut tl = app.world.get::<TimelinePlayer>(e).cloned().unwrap_or_else(super::multi_components::timeline);
                if let Some(p) = crate::timeline_panel::preview::current(self).filter(|p| p.owner == e) { tl.time = p.time; }
                tl.record_transform(&tr);
                ops.push(crate::canvas_ops::edit_op(e, CanvasComponentEdit::Timeline(Some(Box::new(tl)))));
            }
        }
        !ops.is_empty() && self.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Scrub {
    initial: Arc<[Entry]>,
    axis: Axis,
    field: String,
    start: f32,
    linked: bool,
    planar: bool,
}

impl Scrub {
    pub(crate) fn begin(state: &mut EditorState, app: &App, field: &str, start: f32, shift: bool) -> Option<Self> {
        let axis = Axis::parse(field)?;
        if !axis.editable(state, app) { return None; }
        let initial = state.inspected_entities().iter().map(|&e| (e, *app.world.get::<LocalTransform>(e).unwrap())).collect();
        let linked = state.uniform_scale_lock;
        let planar = linked && shift && axis.row == 2 && axis.index != 2;
        Some(Self { initial, axis, field: field.into(), start, linked, planar })
    }

    fn valid(&self, state: &EditorState, app: &App) -> bool {
        self.initial.iter().map(|&(e, _)| e).eq(state.inspected_entities().iter().copied())
            && self.initial.iter().all(|&(e, _)| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<LocalTransform>(e).is_some())
    }

    fn value(&self, mut tr: LocalTransform, x: f32) -> Option<LocalTransform> {
        let delta = x - self.start;
        if delta.abs() < 3.0 { return Some(tr); }
        let z = tr.scale[2];
        if self.planar { tr.scale[2] = 0.0; }
        let mut next = self.axis.update(tr, delta * if self.axis.row == 1 { 0.5 } else { 0.02 }, true, self.linked)?;
        if self.planar { next.scale[2] = z; }
        Some(next)
    }

    pub(crate) fn preview(&self, state: &EditorState, app: &mut App, x: f32) -> bool {
        if !self.valid(state, app) { return false; }
        for &(e, tr) in &*self.initial {
            let Some(next) = self.value(tr, x) else { return false; };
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

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, x: f32) {
        let changed = self.restore(app);
        if self.valid(state, app) {
            if (x - self.start).abs() < 3.0 {
                super::begin_number_edit(state, app, &self.field);
            } else if let Some(next) = self.initial.iter().map(|&(e, tr)| Some((e, self.value(tr, x)?))).collect::<Option<Vec<_>>>()
                && state.commit_transforms(app, next, "scrub_transform") { return; }
        }
        if changed { state.sync_after_scene_edit(app); }
    }
}
