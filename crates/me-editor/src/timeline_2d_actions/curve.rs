use super::*;
use me_anim::anim2d::Track2D;
use me_ui::UiTree;

pub(crate) const AXIS_PIXELS: f32 = 18.0;

pub(crate) fn values(value: &TrackValue2D) -> Option<([f32; 5], usize)> {
    Some(match *value {
        TrackValue2D::Rgb([x, y, z]) | TrackValue2D::LocalTranslation([x, y, z]) => ([x, y, z, 0.0, 0.0], 3),
        TrackValue2D::AnchoredPosition([x, y]) => ([x, y, 0.0, 0.0, 0.0], 2),
        TrackValue2D::Opacity(x) | TrackValue2D::ImageFillAmount(x) => ([x, 0.0, 0.0, 0.0, 0.0], 1),
        TrackValue2D::BonePose2D(pose) => (crate::inspector_skin2d::pose_values(pose), 5),
        _ => return None,
    })
}

pub(crate) fn set_value(value: &mut TrackValue2D, axis: usize, number: f32) -> bool {
    if !number.is_finite() { return false; }
    match value {
        TrackValue2D::Rgb(v) if axis < 3 => v[axis] = number.clamp(0.0, 1.0),
        TrackValue2D::Opacity(v) | TrackValue2D::ImageFillAmount(v) if axis == 0 => *v = number.clamp(0.0, 1.0),
        TrackValue2D::LocalTranslation(v) if axis < 3 => v[axis] = number,
        TrackValue2D::AnchoredPosition(v) if axis < 2 => v[axis] = number,
        TrackValue2D::BonePose2D(v) if axis < 5 => crate::timeline_2d_bones::set_value(v, axis, number),
        _ => return false,
    }
    true
}

pub(crate) struct Plot {
    pub points: Vec<[f32; 5]>,
    pub axes: usize,
}

impl Plot {
    pub fn new(clip: &AnimationClip2D, track: &Track2D, width: f32) -> Option<Self> {
        let count = (width / 5.0).ceil().clamp(2.0, 180.0) as usize;
        let (mut previous, mut angle) = (None, 0.0);
        let mut points = Vec::with_capacity(count + 1);
        let mut axes = 0;
        for step in 0..=count {
            let tick = f64::from(clip.duration_ticks) * step as f64 / count as f64;
            let (mut value, len) = values(&track.kind.sample_at_tick(tick)?)?;
            if len == 5 {
                angle = previous.map_or(value[2], |old| angle + me_anim::shortest_angle_delta_deg(old, value[2]));
                previous = Some(value[2]);
                value[2] = angle;
            }
            points.push(value);
            axes = len;
        }
        Some(Self { points, axes })
    }

    pub fn range(&self, track: &Track2D, axis: usize) -> [f64; 2] {
        if self.axes != 5 && !matches!(track.kind.property(), TrackProperty2D::AnchoredPosition | TrackProperty2D::LocalTranslation) { return [0.0, 1.0]; }
        let seed = if self.axes == 5 { [f64::INFINITY, f64::NEG_INFINITY] } else { [0.0, 1.0] };
        let [lo, hi] = self.points.iter().fold(seed, |[lo, hi], point| {
            let number = f64::from(point[axis]);
            [lo.min(number), hi.max(number)]
        });
        if hi - lo >= 1.0e-6 { [lo, hi] } else { [lo - 0.5, hi + 0.5] }
    }

    pub fn key_value(&self, axis: usize, number: f32, tick: u32, duration: u32) -> f32 {
        if self.axes != 5 || axis != 2 { return number; }
        let step = (f64::from(tick) / f64::from(duration) * (self.points.len() - 1) as f64).round() as usize;
        let near = self.points[step][axis];
        near + me_anim::shortest_angle_delta_deg(near, number)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drag {
    guid: AssetGuid,
    revision: u64,
    key: KeySelection,
    axis: usize,
    start: [f32; 2],
    range: [f64; 2],
    width: f32,
}

pub(crate) struct Draft {
    drag: Drag,
    tick: u32,
    clip: AnimationClip2D,
}

pub(crate) fn draft_clip(state: &EditorState, guid: AssetGuid) -> Option<&AnimationClip2D> {
    let draft = state.anim2d.curve_draft.as_ref()?;
    (draft.drag.guid == guid && draft.drag.current(state)).then_some(&draft.clip)
}

pub(crate) fn display_key(state: &EditorState) -> Option<KeySelection> {
    if let Some(draft) = &state.anim2d.curve_draft && draft.drag.current(state) {
        return Some(KeySelection { tick: Some(draft.tick), ..draft.drag.key });
    }
    state.anim2d.selection
}

pub(crate) fn range(state: &EditorState, track: usize, axis: usize) -> Option<[f64; 2]> {
    let drag = state.anim2d.curve_draft.as_ref()?.drag;
    (drag.key.track == track && drag.axis == axis && drag.current(state)).then_some(drag.range)
}

pub(crate) fn begin(name: &str, tree: &UiTree, start: [f32; 2], state: &mut EditorState) -> Option<Drag> {
    let [index, axis, tick] = crate::timeline_2d_bones::parts(name, "Tl2dCurveKey_")?;
    let (index, axis) = (index as usize, axis as usize);
    let guid = state.anim2d.active.as_ref()?.guid;
    let doc = state.anim2d.documents.get(&guid)?;
    let track = doc.value.tracks.get(index)?;
    if tick > doc.value.duration_ticks || !track.kind.key_ticks().contains(&tick) { return None; }
    let width = if matches!(track.kind.property(), TrackProperty2D::BonePose2D(_)) {
        let group = match axis { 0 | 1 => 0, 2 => 1, _ => 2 };
        crate::workspace::find_rect(tree, &format!("Tl2dCurveBone_{index}_{group}"))?.width
    } else {
        crate::workspace::find_rect(tree, &format!("Tl2dLane_{index}"))?.width - crate::timeline_2d_panel::END_GUTTER
    };
    let plot = Plot::new(&doc.value, track, width)?;
    if axis >= plot.axes { return None; }
    let key = KeySelection { track: index, tick: Some(tick) };
    let drag = Drag { guid, revision: doc.revision(), key, axis, start, range: plot.range(track, axis), width };
    state.anim2d.clear_events();
    state.anim2d.dragged_tick = None;
    state.anim2d.selection = Some(key);
    state.anim2d.curve_axis = Some(axis);
    state.anim2d.seek(tick);
    (!state.anim2d.read_only).then_some(drag)
}

impl Drag {
    fn current(self, state: &EditorState) -> bool {
        !state.is_playing && !state.anim2d.read_only && !state.anim2d.motion_missing && state.anim2d.curves
            && state.anim2d.selection == Some(self.key) && state.anim2d.active.as_ref().is_some_and(|r| r.guid == self.guid)
            && state.anim2d.documents.get(&self.guid).is_some_and(|doc| doc.revision() == self.revision)
    }

    pub(crate) fn motion(self, point: [f32; 2], state: &mut EditorState) {
        if !self.current(state) || !point.into_iter().all(f32::is_finite) { return; }
        state.anim2d.curve_draft = None;
        let Some(from) = self.key.tick else { return };
        let [dx, dy] = [point[0] - self.start[0], point[1] - self.start[1]];
        let before = &state.anim2d.documents[&self.guid].value;
        let to = if dx.abs() < 2.0 { from } else {
            let duration = f64::from(before.duration_ticks);
            (f64::from(from) + f64::from(dx) / f64::from(self.width.max(1.0)) * duration).round().clamp(0.0, duration) as u32
        };
        let track = &before.tracks[self.key.track].kind;
        if from != to && track.key_ticks().contains(&to) {
            state.status_message = "A key already exists at that tick".into();
            state.anim2d.seek(from);
            return;
        }
        let Some(mut value) = track.sample_at_tick(f64::from(from)) else { return };
        let Some((channels, _)) = values(&value) else { return };
        let number = f64::from(channels[self.axis]) - f64::from(dy) * (self.range[1] - self.range[0]) / f64::from(AXIS_PIXELS);
        if dy.abs() >= 2.0 && !set_value(&mut value, self.axis, number as f32) { return; }
        if from != to || values(&value).is_some_and(|(after, _)| after != channels) {
            let mut clip = before.clone();
            let track = &mut clip.tracks[self.key.track].kind;
            if from != to && !track.move_key(from, to) || !track.upsert_key(to, value) { return; }
            state.anim2d.curve_draft = Some(Draft { drag: self, tick: to, clip });
        }
        state.anim2d.seek(to);
    }

    pub(crate) fn finish(self, state: &mut EditorState) {
        if !state.anim2d.curve_draft.as_ref().is_some_and(|draft| draft.drag == self) { return; }
        let draft = state.anim2d.curve_draft.take().unwrap();
        if !self.current(state) { return; }
        state.anim2d.documents.get_mut(&self.guid).unwrap().edit(|clip| *clip = draft.clip);
        state.anim2d.selection = Some(KeySelection { tick: Some(draft.tick), ..self.key });
    }
}

pub(crate) fn cancel(state: &mut EditorState) {
    if let Some(draft) = state.anim2d.curve_draft.take() && draft.drag.current(state) && let Some(tick) = draft.drag.key.tick { state.anim2d.seek(tick); }
}
