//! Per-key interpolation modes, Hermite slope fields, and draggable tangent handles for 2D curves.

use super::{curve, *};
use me_anim::CurveInterpMode;
use me_anim::anim2d::{KeyCurve2D, Track2D, supports_key_curves, supports_tangent_axis, track_axis_count};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(crate) const ROW_NORMAL: f32 = 24.0;
pub(crate) const SELECTED_CURVE_ROW: f32 = 76.0;
pub(crate) const SELECTED_AXIS_PIXELS: f32 = 48.0;
pub(crate) const BONE_SELECTED_ROW: f32 = 60.0;
pub(crate) const BONE_SELECTED_AXIS_PIXELS: f32 = 36.0;
pub(crate) const FOOTER_ROW: f32 = 26.0;
pub(crate) const TANGENT_PREFIX: &str = "Tl2dCurveTangent_";
pub(crate) const IN_SLOPE_FIELD: &str = "Input_Tl2dInSlope";
pub(crate) const OUT_SLOPE_FIELD: &str = "Input_Tl2dOutSlope";

pub(crate) const MODES: [(&str, &str, Option<CurveInterpMode>); 4] = [
    ("Btn_Tl2dKeyMode_0", "Inherit", None),
    ("Btn_Tl2dKeyMode_1", "Smooth", Some(CurveInterpMode::Smooth)),
    ("Btn_Tl2dKeyMode_2", "Linear", Some(CurveInterpMode::Linear)),
    ("Btn_Tl2dKeyMode_3", "Constant", Some(CurveInterpMode::Stepped)),
];

pub(crate) fn row_height(state: &EditorState, track_index: usize, track: &Track2D) -> f32 {
    if !state.anim2d.curves {
        return ROW_NORMAL;
    }
    let prop = track.kind.property();
    if !supports_key_curves(prop) || matches!(prop, TrackProperty2D::BonePose2D(_)) {
        return ROW_NORMAL;
    }
    if curve::display_key(state).is_some_and(|k| k.track == track_index) {
        SELECTED_CURVE_ROW
    } else {
        ROW_NORMAL
    }
}

pub(crate) fn bone_channel_height(state: &EditorState, track_index: usize, track: &Track2D, group: usize) -> f32 {
    if !state.anim2d.curves || !curve::display_key(state).is_some_and(|k| k.track == track_index) {
        return ROW_NORMAL;
    }
    let selected_axis = effective_axis(state, track);
    let in_group = match group {
        0 => matches!(selected_axis, Some(0 | 1) | None),
        1 => selected_axis == Some(2),
        _ => matches!(selected_axis, Some(3 | 4)),
    };
    if in_group { BONE_SELECTED_ROW } else { ROW_NORMAL }
}

pub(crate) fn axis_pixels_for_height(height: f32) -> f32 {
    if height >= SELECTED_CURVE_ROW - 1.0 {
        SELECTED_AXIS_PIXELS
    } else if height >= BONE_SELECTED_ROW - 1.0 {
        BONE_SELECTED_AXIS_PIXELS
    } else {
        curve::AXIS_PIXELS
    }
}

pub(crate) fn pad_top_for_height(height: f32) -> f32 {
    (height - axis_pixels_for_height(height)) * 0.5
}

pub(crate) fn effective_axis(state: &EditorState, track: &Track2D) -> Option<usize> {
    let prop = track.kind.property();
    if !supports_key_curves(prop) {
        return None;
    }
    let count = track_axis_count(prop);
    state
        .anim2d
        .curve_axis
        .filter(|&a| a < count)
        .or_else(|| (0..count).find(|&a| supports_tangent_axis(prop, a)))
        .or_else(|| (count > 0).then_some(0))
}

pub(crate) fn show_footer_row(state: &EditorState, clip: &AnimationClip2D) -> bool {
    if !state.anim2d.curves || state.anim2d.read_only || state.is_playing {
        return false;
    }
    let Some(key) = curve::display_key(state) else { return false };
    let Some(tick) = key.tick else { return false };
    let Some(track) = clip.tracks.get(key.track) else { return false };
    supports_key_curves(track.kind.property()) && tick <= clip.duration_ticks && track.kind.key_ticks().contains(&tick)
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    let Some((_, _, mode)) = MODES.iter().find(|&&(id, _, _)| id == name).copied() else {
        return false;
    };
    let Some((track_index, tick)) = state.anim2d.selected_key() else { return true };
    state.anim2d.edit(|clip| {
        if let Some(track) = clip.tracks.get_mut(track_index)
            && supports_key_curves(track.kind.property())
        {
            let mut kc = track.key_curve(tick);
            kc.mode = mode;
            track.set_key_curve(tick, kc);
        }
    });
    true
}

pub(crate) fn field_value(state: &EditorState, field: &str) -> Option<String> {
    if field != IN_SLOPE_FIELD && field != OUT_SLOPE_FIELD {
        return None;
    }
    let (track_index, tick) = state.anim2d.selected_key()?;
    let track = clip(state)?.tracks.get(track_index)?;
    let axis = effective_axis(state, track)?;
    if !supports_tangent_axis(track.kind.property(), axis) {
        return None;
    }
    let kc = track.key_curve(tick);
    let slope = if field == IN_SLOPE_FIELD { kc.in_tangent[axis] } else { kc.out_tangent[axis] };
    Some(slope.map_or_else(|| "auto".to_owned(), |v| format!("{v:.3}")))
}

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    if field != IN_SLOPE_FIELD && field != OUT_SLOPE_FIELD {
        return false;
    }
    if state.is_playing || state.anim2d.read_only {
        return true;
    }
    let input = state.numeric_draft.trim();
    let slope = if input.is_empty() || input.eq_ignore_ascii_case("auto") {
        None
    } else if let Ok(v) = input.parse::<f32>() && v.is_finite() {
        Some(v)
    } else {
        return true;
    };
    let Some((track_index, tick)) = state.anim2d.selected_key() else { return true };
    let Some(axis) = clip(state)
        .and_then(|c| c.tracks.get(track_index))
        .and_then(|t| effective_axis(state, t))
    else {
        return true;
    };
    state.anim2d.edit(|clip| {
        if let Some(track) = clip.tracks.get_mut(track_index)
            && supports_tangent_axis(track.kind.property(), axis)
        {
            let mut kc = track.key_curve(tick);
            if field == IN_SLOPE_FIELD {
                kc.in_tangent[axis] = slope;
            } else {
                kc.out_tangent[axis] = slope;
            }
            track.set_key_curve(tick, kc);
        }
    });
    true
}

fn neighbor_span(clip: &AnimationClip2D, track: &Track2D, tick: u32, incoming: bool) -> Option<f64> {
    let ticks = track.kind.key_ticks();
    let idx = ticks.binary_search(&tick).ok()?;
    let (left_tick, other_tick) = if incoming {
        let prev = *ticks.get(idx.checked_sub(1)?)?;
        (prev, prev)
    } else {
        let next = *ticks.get(idx + 1)?;
        (tick, next)
    };
    if tick > clip.duration_ticks || other_tick > clip.duration_ticks {
        return None;
    }
    let mode = track.key_curve(left_tick).mode.unwrap_or(track.kind.interpolation());
    if mode != CurveInterpMode::Smooth {
        return None;
    }
    let span = f64::from(other_tick) - f64::from(tick);
    let valid = if incoming { span < 0.0 } else { span > 0.0 };
    valid.then_some(span)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn arm(
    slope: f32,
    span_ticks: f64,
    width: f32,
    duration_ticks: u32,
    tps: u32,
    range: [f64; 2],
    axis_pixels: f32,
    canvas_h: f32,
    origin: [f32; 2],
    incoming: bool,
) -> Option<[f32; 2]> {
    let duration = f64::from(duration_ticks.max(1));
    let w_px = f64::from(width.max(1.0));
    let duration_sec = duration / f64::from(tps.max(1));
    let sec_per_px = duration_sec / w_px;
    let units_per_px = (range[1] - range[0]).max(1e-6) / f64::from(axis_pixels.max(1.0));
    let direction = if incoming { -1.0 } else { 1.0 };
    let rise = -direction * f64::from(slope) * sec_per_px / units_per_px;
    let span_px = span_ticks.abs() / duration * w_px;
    let x_room = (if incoming { f64::from(origin[0]) - 5.0 } else { w_px - f64::from(origin[0]) - 5.0 }).max(0.0);
    let y_up_room = (f64::from(origin[1]) - 5.0).max(0.0);
    let y_down_room = (f64::from(canvas_h) - f64::from(origin[1]) - 5.0).max(0.0);
    let max_run = (span_px / 3.0).min(x_room);
    if !max_run.is_finite() || max_run < 6.0 {
        return None;
    }
    let hyp = rise.hypot(1.0);
    let min_run = 14.0_f64.min(max_run);
    let natural_run = if hyp.is_finite() { 32.0 / hyp } else { min_run };
    let run = natural_run.clamp(min_run, max_run);
    let raw_dy = rise * run;
    let dy = if raw_dy.is_finite() {
        raw_dy.clamp(-y_up_room, y_down_room)
    } else if rise.is_sign_negative() {
        -y_up_room
    } else {
        y_down_room
    };
    Some([(direction * run) as f32, dy as f32])
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_handles(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    clip: &AnimationClip2D,
    index: usize,
    track: &Track2D,
    width: f32,
    axis_pixels: f32,
    canvas_h: f32,
    ranges: &[[f64; 2]; 5],
    channels: &std::ops::Range<usize>,
    y_fn: impl Fn(usize, f32) -> f32,
) {
    use crate::inspector_anim2d::CYAN;
    use crate::theme_ext::pk;
    use crate::timeline_2d_panel::block;

    if !state.anim2d.curves || state.anim2d.read_only || state.is_playing {
        return;
    }
    let Some(sel) = curve::display_key(state).filter(|k| k.track == index) else { return };
    let Some(tick) = sel.tick.filter(|&t| t <= clip.duration_ticks) else { return };
    let prop = track.kind.property();
    let Some(axis) = effective_axis(state, track) else { return };
    if !channels.contains(&axis) || !supports_tangent_axis(prop, axis) {
        return;
    }
    let Some(val) = track.sample_value_at_tick(f64::from(tick), clip.ticks_per_second) else { return };
    let Some((v, _)) = curve::values(&val) else { return };
    let origin = [
        (tick as f32 / clip.duration_ticks.max(1) as f32 * width).min(width - 1.5),
        y_fn(axis, v[axis]),
    ];
    let kc = track.key_curve(tick);
    for (side, incoming, label) in [(0usize, true, "In"), (1usize, false, "Out")] {
        let Some(span) = neighbor_span(clip, track, tick, incoming) else { continue };
        let slope = if incoming { kc.in_tangent[axis] } else { kc.out_tangent[axis] }.unwrap_or(0.0);
        let Some(delta) = arm(slope, span, width, clip.duration_ticks, clip.ticks_per_second, ranges[axis], axis_pixels, canvas_h, origin, incoming) else {
            continue;
        };
        let tip = [
            (origin[0] + delta[0]).clamp(4.5, (width - 4.5).max(4.5)),
            (origin[1] + delta[1]).clamp(4.5, (canvas_h - 4.5).max(4.5)),
        ];
        let steps = ((delta[0].hypot(delta[1]) / 3.0).round() as usize).clamp(3, 16);
        for s in 1..steps {
            let t = s as f32 / steps as f32;
            let dot = block(tree, parent, &format!("Tl2dCurveTanArm_{side}_{s}"), [origin[0] + (tip[0] - origin[0]) * t - 0.75, origin[1] + (tip[1] - origin[1]) * t - 0.75, 1.5, 1.5], pk::WHITE);
            tree.set_style(dot, UiStyle { hit_test_transparent: true, ..tree.get(dot).unwrap().style });
        }
        let id = format!("{TANGENT_PREFIX}{side}");
        let node = block(tree, parent, &id, [tip[0] - 4.5, tip[1] - 4.5, 9.0, 9.0], CYAN);
        tree.set_style(node, UiStyle {
            corner_radius: 4.5,
            border_width: 1.0,
            border_color: pk::WHITE,
            ..tree.get(node).unwrap().style
        });
        tree.get_mut(node).unwrap().accessible_label = Some(format!("{label} Tangent · Tick {tick} · {slope:.3}/s"));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TangentDrag {
    pub(crate) guid: AssetGuid,
    pub(crate) revision: u64,
    pub(crate) key: KeySelection,
    pub(crate) axis: usize,
    incoming: bool,
    start: [f32; 2],
    arm: [f64; 2],
    pub(crate) range: [f64; 2],
    slope_per_pixel: f64,
}

pub(crate) fn begin(name: &str, tree: &UiTree, start: [f32; 2], state: &mut EditorState) -> Option<TangentDrag> {
    if state.is_playing || state.anim2d.read_only || !state.anim2d.curves {
        return None;
    }
    let side: usize = name.strip_prefix(TANGENT_PREFIX)?.parse().ok()?;
    if side > 1 {
        return None;
    }
    let incoming = side == 0;
    let key = state.anim2d.selection?;
    let tick = key.tick?;
    let guid = state.anim2d.active.as_ref()?.guid;
    let doc = state.anim2d.documents.get(&guid)?;
    let clip = &doc.value;
    let track = clip.tracks.get(key.track)?;
    let axis = effective_axis(state, track)?;
    if !supports_tangent_axis(track.kind.property(), axis) {
        return None;
    }
    let span = neighbor_span(clip, track, tick, incoming)?;
    let rect = if matches!(track.kind.property(), TrackProperty2D::BonePose2D(_)) {
        let group = match axis { 0 | 1 => 0, 2 => 1, _ => 2 };
        crate::workspace::find_rect(tree, &format!("Tl2dCurveBone_{}_{group}", key.track))?
    } else {
        let mut r = crate::workspace::find_rect(tree, &format!("Tl2dLane_{}", key.track))?;
        r.width -= crate::timeline_2d_panel::END_GUTTER;
        r
    };
    let width = rect.width.max(1.0);
    let canvas_h = rect.height;
    let axis_pixels = axis_pixels_for_height(canvas_h);
    let plot = curve::Plot::new(clip, track, width)?;
    let range = plot.range(track, axis);
    let val = track.sample_value_at_tick(f64::from(tick), clip.ticks_per_second)?;
    let (v, _) = curve::values(&val)?;
    let pad_top = pad_top_for_height(canvas_h);
    let scale = ((f64::from(v[axis]) - range[0]) / (range[1] - range[0]).max(1e-6)).clamp(0.0, 1.0) as f32;
    let origin = [(tick as f32 / clip.duration_ticks.max(1) as f32 * width).min(width - 1.5), pad_top + (1.0 - scale) * axis_pixels];
    let kc = track.key_curve(tick);
    let initial = if incoming { kc.in_tangent[axis] } else { kc.out_tangent[axis] };
    let delta = arm(initial.unwrap_or(0.0), span, width, clip.duration_ticks, clip.ticks_per_second, range, axis_pixels, canvas_h, origin, incoming)?;
    let duration_sec = f64::from(clip.duration_ticks.max(1)) / f64::from(clip.ticks_per_second.max(1));
    let slope_per_pixel = ((range[1] - range[0]).max(1e-6) / f64::from(axis_pixels.max(1.0))) / (duration_sec / f64::from(width));
    state.anim2d.curve_axis = Some(axis);
    Some(TangentDrag {
        guid,
        revision: doc.revision(),
        key,
        axis,
        incoming,
        start,
        arm: [f64::from(delta[0]), f64::from(delta[1])],
        range,
        slope_per_pixel,
    })
}

impl TangentDrag {
    pub(crate) fn current(self, state: &EditorState) -> bool {
        !state.is_playing
            && !state.anim2d.read_only
            && !state.anim2d.motion_missing
            && state.anim2d.curves
            && state.anim2d.selection == Some(self.key)
            && state.anim2d.active.as_ref().is_some_and(|r| r.guid == self.guid)
            && state.anim2d.documents.get(&self.guid).is_some_and(|doc| doc.revision() == self.revision)
    }

    pub(crate) fn motion(self, point: [f32; 2], state: &mut EditorState) {
        if !self.current(state) || !point.into_iter().all(f32::is_finite) {
            return;
        }
        let Some(tick) = self.key.tick else { return };
        let [dx, dy] = [point[0] - self.start[0], point[1] - self.start[1]].map(f64::from);
        let [arm_x, arm_y] = self.arm;
        let direction = arm_x.signum();
        let run = direction * (arm_x.abs() + dx * direction).max(arm_x.abs().min(0.75));
        let slope = (-(arm_y + dy) / run * self.slope_per_pixel)
            .clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32;
        if dx.hypot(dy) < 2.0 || !slope.is_finite() {
            state.anim2d.curve_draft = None;
            return;
        }
        let mut clip = state.anim2d.documents[&self.guid].value.clone();
        if let Some(track) = clip.tracks.get_mut(self.key.track) {
            let mut kc: KeyCurve2D = track.key_curve(tick);
            if self.incoming {
                kc.in_tangent[self.axis] = Some(slope);
            } else {
                kc.out_tangent[self.axis] = Some(slope);
            }
            if !track.set_key_curve(tick, kc) {
                state.anim2d.curve_draft = None;
                return;
            }
        }
        curve::set_tangent_draft(state, self, tick, clip);
    }

    pub(crate) fn finish(self, state: &mut EditorState) {
        let Some(clip) = curve::take_tangent_draft(state, self) else { return };
        if !self.current(state) {
            return;
        }
        state.anim2d.documents.get_mut(&self.guid).unwrap().edit(|c| *c = clip);
    }
}

pub(crate) fn draw_footer_controls(
    tree: &mut UiTree,
    root: UiNodeId,
    state: &EditorState,
    clip: &AnimationClip2D,
    w: f32,
    y: f32,
) {
    use crate::inspector_anim2d::{button, field};
    use crate::theme_ext::pk;
    use crate::timeline_2d_panel::{bar, text};

    let Some(key) = curve::display_key(state) else { return };
    let Some(tick) = key.tick else { return };
    let Some(track) = clip.tracks.get(key.track) else { return };
    let prop = track.kind.property();
    if !supports_key_curves(prop) {
        return;
    }
    let row = bar(tree, root, "Tl2dTangentFooter", y, w);
    tree.set_style(row, UiStyle {
        height: Some(FOOTER_ROW),
        fill_color: pk::SIDE,
        ..tree.get(row).unwrap().style
    });
    let kc = track.key_curve(tick);
    text(tree, row, "Tl2dTangentFooter::modeLabel", "Mode:", pk::MUTED, None);
    for (id, label, mode) in MODES {
        let active = kc.mode == mode;
        let btn = button(tree, state, row, id, label, if active { pk::INFO } else { pk::TEXT });
        if active {
            tree.set_style(btn, UiStyle {
                border_width: 1.0,
                border_color: pk::INFO,
                ..tree.get(btn).unwrap().style
            });
        }
    }
    let Some(axis) = effective_axis(state, track) else { return };
    if supports_tangent_axis(prop, axis) {
        let in_txt = kc.in_tangent[axis].map_or_else(|| "auto".to_owned(), |v| format!("{v:.3}"));
        let out_txt = kc.out_tangent[axis].map_or_else(|| "auto".to_owned(), |v| format!("{v:.3}"));
        text(tree, row, "Tl2dTangentFooter::inLabel", "In", pk::MUTED, None);
        field(tree, state, row, IN_SLOPE_FIELD, 46.0, &in_txt);
        text(tree, row, "Tl2dTangentFooter::outLabel", "Out", pk::MUTED, None);
        field(tree, state, row, OUT_SLOPE_FIELD, 46.0, &out_txt);
    }
}
