//! Unity Animation `Curves` Editor View (`Dopesheet | Curves`):
//! Plots continuous X (`#EF4444`), Y (`#22C55E`), and Z (`#3B82F6`) interpolation curves
//! (`Smooth` Hermite S-curve / `Linear` / `Constant` Stepped) with auto-ranged value grid & draggable keyframe handles.

use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::{pk, quat_to_euler_deg, with_alpha};
use crate::timeline_panel::header_width;
use crate::tool_state::{SelectedKeyframe, TimelineViewMode};
use me_anim::{CurveInterpMode, TimelineKeyCurve, TimelinePlayer};
use me_app::App;
use me_base::Vec3;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const VALUE_FIELD: &str = "TlCurveValue";
pub(crate) const TANGENT_HANDLE: &str = "TlCurveTangent_";
const IN_FIELD: &str = "TlCurveInTangent";
const OUT_FIELD: &str = "TlCurveOutTangent";
const MODES: [(&str, &str, Option<CurveInterpMode>); 4] = [
    ("TlCurveKeyMode_Inherit", "Inherit", None),
    ("TlCurveKeyMode_Smooth", "Smooth", Some(CurveInterpMode::Smooth)),
    ("TlCurveKeyMode_Linear", "Linear", Some(CurveInterpMode::Linear)),
    ("TlCurveKeyMode_Constant", "Constant", Some(CurveInterpMode::Stepped)),
];

pub(crate) fn is_number_field(field: &str) -> bool { matches!(field, VALUE_FIELD | IN_FIELD | OUT_FIELD) }

pub(crate) fn valid_number(field: &str, text: &str) -> bool {
    let text = text.trim();
    (field != VALUE_FIELD && (text.is_empty() || text.eq_ignore_ascii_case("auto"))) || text.parse::<f32>().is_ok_and(f32::is_finite)
}

pub(crate) fn key_visible(time: f32, duration: f32) -> bool { time.is_finite() && time >= 0.0 && time <= duration }

pub(crate) fn handle_identity(name: &str) -> Option<(u8, usize, &str)> {
    let name = name.strip_prefix("TlKey_")?;
    let (key, suffix) = name.split_once("::").unwrap_or((name, ""));
    let (track, index) = key.split_once('_')?;
    Some((track.parse().ok()?, index.parse().ok()?, suffix))
}

pub(crate) fn visible_key(state: &EditorState, app: &App, track: u8, index: usize) -> Option<SelectedKeyframe> {
    SelectedKeyframe::read(state, app, track, index).filter(|key| {
        app.world.get::<TimelinePlayer>(key.owner).is_some_and(|tl| key_visible(key.time, tl.duration))
    })
}

pub(crate) fn select_handle(name: &str, state: &mut EditorState, app: &App, toggle: bool) -> Option<(Option<SelectedKeyframe>, Option<u8>)> {
    let (track, index, suffix) = handle_identity(name)?;
    if crate::timeline_panel::preview::group_active(state) || crate::timeline_2d_actions::uses_panel(state, app) { return Some((None, None)); }
    let selected = visible_key(state, app, track, index);
    let axis = if selected.is_some() && track != 1 && state.tools.tl_view == TimelineViewMode::Curves && track == state.tools.tl_curve_track {
        match suffix { "" => Some(0), "y" => Some(1), "z" => Some(2), _ => None }
    } else { None };
    state.focus_panel = FocusPanel::Timeline;
    SelectedKeyframe::sync(state, app);
    let mut keys = state.tools.tl_selected_keys.clone();
    if let Some(key) = selected {
        if let Some(index) = keys.iter().position(|old| *old == key) {
            keys.remove(index);
            if !toggle { keys.push(key); }
        } else if toggle { keys.push(key); }
        else { keys = vec![key]; }
    } else if !toggle { keys.clear(); }
    let axis = if keys.len() == 1 { if keys.last().copied() == selected { axis } else { state.tools.tl_curve_axis } } else { None };
    state.tools.select_timeline_keys(keys, axis);
    Some((if toggle { None } else { selected }, axis))
}

pub(crate) fn channel(tl: &TimelinePlayer, key: SelectedKeyframe, axis: u8) -> Option<f32> {
    let vec = match key.track { 0 => tl.translation_keys.get(key.index)?.1, 2 => tl.scale_keys.get(key.index)?.1, _ => return None };
    vec.to_array().get(usize::from(axis)).copied()
}

pub(crate) fn set_channel(tl: &mut TimelinePlayer, key: SelectedKeyframe, axis: u8, number: f32) -> bool {
    if axis > 2 || !number.is_finite() { return false; }
    let value = match key.track { 0 => tl.translation_keys.get_mut(key.index), 2 => tl.scale_keys.get_mut(key.index), _ => None };
    let Some((_, vec)) = value else { return false };
    let v = &mut vec[usize::from(axis)];
    if *v == number { return false; }
    *v = number;
    true
}

pub(crate) fn selected_axis(state: &EditorState, tl: &TimelinePlayer) -> Option<(SelectedKeyframe, u8)> {
    let &[key] = crate::legacy_animation::selected_keys(state) else { return None };
    (state.tools.tl_view == TimelineViewMode::Curves && state.tools.tl_curve_track == key.track && key.matches(state.inspected_entity(), tl)
        && key_visible(key.time, tl.duration)).then_some((key, state.tools.tl_curve_axis?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TangentSide { In, Out }

impl TangentSide {
    fn name(self) -> &'static str { match self { Self::In => "In", Self::Out => "Out" } }

    fn slope(self, curve: &mut TimelineKeyCurve, axis: u8) -> &mut Option<f32> {
        let slopes = match self { Self::In => &mut curve.in_tangent, Self::Out => &mut curve.out_tangent };
        &mut slopes[usize::from(axis)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TangentTarget { key: SelectedKeyframe, axis: u8, side: TangentSide }

impl TangentTarget {
    fn id(self) -> String {
        format!("{TANGENT_HANDLE}{}_{}_{}_{}_{}_{}", self.key.owner.to_bits(), self.key.track, self.key.index, self.key.time.to_bits(), self.axis, self.side.name())
    }

    fn span(self, tl: &TimelinePlayer) -> Option<f64> {
        let keys = match self.key.track { 0 => &tl.translation_keys, 2 => &tl.scale_keys, _ => return None };
        let index = self.key.index;
        let (left, other) = match self.side { TangentSide::In => (index.checked_sub(1)?, index.checked_sub(1)?), TangentSide::Out => (index, index + 1) };
        let time = keys.get(other)?.0;
        if !key_visible(time, tl.duration) || tl.key_curve(self.key.track, left)?.mode.unwrap_or(tl.curve_mode) != CurveInterpMode::Smooth { return None; }
        let span = f64::from(time) - f64::from(self.key.time);
        (match self.side { TangentSide::In => span < 0.0, TangentSide::Out => span > 0.0 }).then_some(span)
    }

    pub(crate) fn editable(self, state: &EditorState, app: &App, tl: &TimelinePlayer) -> bool {
        !state.is_playing && selected_axis(state, tl) == Some((self.key, self.axis)) && self.axis < 3 && self.span(tl).is_some()
            && crate::inspector_actions::components::edit_lock(state, self.key.owner).is_empty() && !crate::timeline_2d_actions::uses_panel(state, app)
    }

    fn slope(self, tl: &TimelinePlayer) -> Option<f32> {
        let mut curve = tl.key_curve(self.key.track, self.key.index)?;
        *self.side.slope(&mut curve, self.axis)
    }

    pub(crate) fn set(self, tl: &mut TimelinePlayer, value: Option<f32>) -> bool {
        let Some(mut curve) = tl.key_curve(self.key.track, self.key.index) else { return false };
        *self.side.slope(&mut curve, self.axis) = value;
        tl.set_key_curve(self.key.track, self.key.index, curve)
    }
}

#[derive(Clone, Copy)]
struct CurvePlot { width: f32, height: f32, duration: f32, range: (f64, f64) }

impl CurvePlot {
    fn seconds_per_pixel(self) -> f64 { f64::from(self.duration) / f64::from(self.width) }
    fn units_per_pixel(self) -> f64 { (self.range.1 - self.range.0) / f64::from(self.height - 10.0) }

    fn y(self, value: f32) -> f32 { 5.0 + ((self.range.1 - f64::from(value)) / self.units_per_pixel()).clamp(0.0, f64::from(self.height - 10.0)) as f32 }

    fn key_centers(self, time: f32, value: Vec3) -> [[f32; 2]; 3] {
        let x = time / self.duration * self.width;
        let ys = value.to_array().map(|value| self.y(value));
        let overlap = (ys[0] - ys[1]).abs().min((ys[0] - ys[2]).abs()).min((ys[1] - ys[2]).abs()) < 8.0;
        std::array::from_fn(|axis| {
            let x = if overlap { (x - 11.5).clamp(0.0, self.width - 23.0) + 8.0 * axis as f32 } else { (x - 3.5).clamp(0.0, self.width - 7.0) };
            [x + 3.5, (ys[axis] - 3.5).clamp(1.0, self.height - 8.0) + 3.5]
        })
    }

    fn arm(self, target: TangentTarget, tl: &TimelinePlayer) -> Option<([f32; 2], [f64; 2])> {
        let span = target.span(tl)?;
        let value = match target.key.track { 0 => tl.translation_keys.get(target.key.index)?.1, 2 => tl.scale_keys.get(target.key.index)?.1, _ => return None };
        if !value.is_finite() { return None; }
        let origin = self.key_centers(target.key.time, value)[usize::from(target.axis)];
        let [x, y] = origin.map(f64::from);
        let direction = span.signum();
        let rise = -direction * f64::from(target.slope(tl).unwrap_or(0.0)) * self.seconds_per_pixel() / self.units_per_pixel();
        let x_room = if span < 0.0 { x - 5.0 } else { f64::from(self.width) - x - 5.0 };
        let y_room = if rise < 0.0 { y - 5.0 } else { f64::from(self.height) - y - 5.0 };
        let width = (span.abs() / self.seconds_per_pixel() / 3.0).min(x_room).min(if rise == 0.0 { f64::INFINITY } else { y_room.max(0.0) / rise.abs() }).min(32.0 / rise.hypot(1.0));
        (width.is_finite() && width > 0.0 && width * rise.hypot(1.0) >= 13.0).then_some((origin, [direction * width, rise * width]))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TangentDrag {
    target: TangentTarget,
    start: [f32; 2],
    arm: [f64; 2],
    slope_per_pixel: f64,
    initial: Option<f32>,
}

impl TangentDrag {
    pub(crate) fn begin(name: &str, tree: &UiTree, start: [f32; 2], state: &mut EditorState, app: &App) -> Option<Self> {
        let tl = app.world.get::<TimelinePlayer>(state.inspected_entity()?)?;
        let (key, axis) = selected_axis(state, tl)?;
        let target = [TangentSide::In, TangentSide::Out].into_iter().map(|side| TangentTarget { key, axis, side }).find(|target| target.id() == name)?;
        if !target.editable(state, app, tl) { return None; }
        let lane = crate::controls_ctx::find_named_rect(tree, &format!("TlLane_{}", key.track))?;
        let range = bounds(tl, key.track);
        let plot = CurvePlot { width: lane.width, height: lane.height, duration: crate::timeline_panel::view_duration(state, app, tl), range };
        let (_, arm) = plot.arm(target, tl)?;
        let initial = target.slope(tl);
        if !crate::legacy_animation::begin_tangent_drag(state, app, target, range) { return None; }
        state.focus_panel = FocusPanel::Timeline;
        Some(Self { target, start, arm, slope_per_pixel: plot.units_per_pixel() / plot.seconds_per_pixel(), initial })
    }

    pub(crate) fn motion(self, point: [f32; 2], state: &mut EditorState, app: &App) {
        if !point.into_iter().all(f32::is_finite) { return; }
        let [dx, dy] = [point[0] - self.start[0], point[1] - self.start[1]].map(f64::from);
        let [arm_x, arm_y] = self.arm;
        let direction = arm_x.signum();
        let run = direction * (arm_x.abs() + dx * direction).max(arm_x.abs().min(0.75));
        let slope = (-(arm_y + dy) / run * self.slope_per_pixel).clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32;
        let changed = dx.hypot(dy) >= 2.0 && slope != self.initial.unwrap_or(0.0);
        crate::legacy_animation::edit_tangent_drag(state, app, self.target, changed.then_some(slope));
    }
}

pub(crate) fn key_controls(tree: &mut UiTree, state: &EditorState, row: UiNodeId, modes: UiNodeId, tl: &TimelinePlayer) {
    let Some((key, axis)) = selected_axis(state, tl) else {
        let label = kit::text(tree, "TlCurveValue::hint", "Select a curve key to edit its value and tangents", 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(row, label);
        return;
    };
    let Some(value) = channel(tl, key, axis) else { return };
    let Some(curve) = tl.key_curve(key.track, key.index) else { return };
    let label = ["X", "Y", "Z"][usize::from(axis)];
    let color = [pk::AXIS_X, pk::AXIS_Y, pk::AXIS_Z][usize::from(axis)];
    for (id, label, number, color) in [("Scrub_TlCurveValue", label, Some(value), color),
        ("Scrub_TlCurveInTangent", "In", curve.in_tangent[usize::from(axis)], pk::MUTED),
        ("Scrub_TlCurveOutTangent", "Out", curve.out_tangent[usize::from(axis)], pk::MUTED)] {
        let label = kit::text(tree, format!("{id}::label"), label, 11.0, color, FontKind::SansSemibold, None);
        tree.add_child(row, label);
        if let Some(number) = number { crate::insp_widgets::number_box(tree, state, row, id, number, None); }
        else { crate::insp_widgets::number_text(tree, state, row, id, "Auto".into(), false, None); }
    }
    for (id, label, mode) in MODES {
        let active = mode == curve.mode;
        let button = kit::text_btn(tree, state, id, None, label, false, 21.0, false, active, if active { pk::INFO } else { pk::TEXT });
        tree.add_child(modes, button);
    }
}

pub(crate) fn focus_number(state: &mut EditorState, app: &App, field: &str) {
    if state.is_playing || state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(field) { return; }
    let Some(tl) = state.inspected_entity().and_then(|e| app.world.get::<TimelinePlayer>(e)) else { return };
    let Some((key, axis)) = selected_axis(state, tl) else { return };
    if !crate::inspector_actions::components::edit_lock(state, key.owner).is_empty() { return; }
    let Some(curve) = tl.key_curve(key.track, key.index) else { return };
    let value = match field {
        VALUE_FIELD => channel(tl, key, axis),
        IN_FIELD => curve.in_tangent[usize::from(axis)],
        OUT_FIELD => curve.out_tangent[usize::from(axis)],
        _ => return,
    };
    state.focus_panel = FocusPanel::Timeline;
    state.tools.legacy_animation.curve_number = Some((key, axis));
    crate::name_edit::begin_number(state, field, value.map_or_else(|| "Auto".into(), |v| v.to_string()), true);
}

pub(crate) fn commit_number(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !is_number_field(field) { return false; }
    let Some((key, axis)) = state.tools.legacy_animation.curve_number.take() else { return true };
    let Some(tl) = app.world.get::<TimelinePlayer>(key.owner) else { return true };
    if state.is_playing || selected_axis(state, tl) != Some((key, axis)) || !valid_number(field, &state.numeric_draft) { return true; }
    let number = state.numeric_draft.trim().parse::<f32>().ok();
    let mut after = tl.clone();
    let (changed, label) = if field == VALUE_FIELD {
        (number.is_some_and(|v| set_channel(&mut after, key, axis, v)), "Edit Timeline curve value")
    } else {
        let side = if field == IN_FIELD { TangentSide::In } else { TangentSide::Out };
        (TangentTarget { key, axis, side }.set(&mut after, number), "Edit Timeline tangent")
    };
    if changed && crate::legacy_animation::set_timeline(state, app, key.owner, Some(&after), label) {
        crate::legacy_animation::scrub(state, app, key.time);
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some((_, _, mode)) = MODES.into_iter().find(|(id, _, _)| *id == name) else { return false };
    let Some(tl) = state.inspected_entity().and_then(|owner| app.world.get::<TimelinePlayer>(owner)) else { return true };
    let Some((key, _)) = selected_axis(state, tl) else { return true };
    let Some(mut curve) = tl.key_curve(key.track, key.index) else { return true };
    if state.is_playing || curve.mode == mode { return true; }
    curve.mode = mode;
    let mut after = tl.clone();
    if after.set_key_curve(key.track, key.index, curve) {
        crate::legacy_animation::set_timeline(state, app, key.owner, Some(&after), "Set Timeline segment mode");
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn build_curves_view(
    tree: &mut UiTree,
    parent: UiNodeId,
    app: &App,
    state: &EditorState,
    tl: &TimelinePlayer,
    dur: f32,
    playhead_frac: f32,
    w: f32,
    h: f32,
    lane_w: f32,
) {
    let row = tree.spawn(
        "TlCurvesSplit",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, gap: 0.0, width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    // Left Track & Channel Legend Sidebar
    let side = tree.spawn(
        "TlCurvesSidebar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(header_width(w)),
            height: Some(h),
            gap: if h < 100.0 { 1.0 } else { 4.0 },
            pad: Some([8.0, 2.0, 8.0, 2.0]),
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let active_track = state.tools.tl_curve_track.min(2);
    for (tid, id, glyph, lbl) in [
        (0u8, "TlCurveTrack_0", ic::MOVE, "Position (m)"),
        (1u8, "TlCurveTrack_1", ic::ROTATE_3D, "Rotation (deg)"),
        (2u8, "TlCurveTrack_2", ic::SCALING, "Scale (xyz)"),
    ] {
        let act = active_track == tid;
        let (icon, label) = if header_width(w) < 155.0 { (None, lbl.split_whitespace().next().unwrap_or(lbl)) } else { (Some(glyph), lbl) };
        let b = kit::text_btn(tree, state, id, icon, label, false, ((h - 6.0) / 3.0).clamp(13.0, 24.0), true, act, if act { pk::PINK } else { pk::TEXT });
        tree.add_child(side, b);
    }

    if h >= 170.0 {
        let cur_vec = sample_track_vec3(tl, active_track, playhead_frac * dur);
        let ch_hdr = kit::text(tree, "TlCurves::chhdr", "LIVE CHANNELS", 9.5, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(side, ch_hdr);
        for (ax, col, val) in [("X Curve", pk::AXIS_X, cur_vec.x), ("Y Curve", pk::AXIS_Y, cur_vec.y), ("Z Curve", pk::AXIS_Z, cur_vec.z)] {
            let cr = kit::row(tree, format!("TlCurveLeg_{ax}"), 18.0, 6.0, [6.0, 4.0]);
            let dot = tree.spawn(
                format!("TlCurveLeg_{ax}::d"),
                WidgetKind::Panel,
                UiStyle { width: Some(8.0), height: Some(3.0), corner_radius: 1.5, fill_color: col, flex_shrink: 0.0, ..Default::default() },
            );
            let l = kit::text_grow(tree, format!("TlCurveLeg_{ax}::l"), ax, 10.5, col, FontKind::SansSemibold);
            let v = kit::text(tree, format!("TlCurveLeg_{ax}::v"), &format!("{val:+.2}"), 10.5, pk::HI, FontKind::Mono, None);
            tree.add_child(cr, dot);
            tree.add_child(cr, l);
            tree.add_child(cr, v);
            tree.add_child(side, cr);
        }
    }
    tree.add_child(row, side);

    let sep = tree.spawn("TlCurves::sep", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let pad = kit::fixed(tree, "TlCurves::pad", 8.0, 1.0);
    tree.add_child(row, sep);
    tree.add_child(row, pad);

    // Right Curve Canvas
    let plot_h = (h - 8.0).max(32.0);
    let canvas_wrap = tree.spawn(
        "TlCurvesWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(lane_w), height: Some(h), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
    );
    let plot = tree.spawn(
        format!("TlLane_{active_track}"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(lane_w),
            height: Some(plot_h),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: pk::LINE,
            fill_color: pk::TITLE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let keys = collect_track_keys(tl, active_track);
    let (v_min, v_max) = crate::legacy_animation::curve_range(state, state.inspected_entity()).unwrap_or_else(|| compute_value_bounds(tl, active_track, &keys));
    let v_span = v_max - v_min;
    let coords = CurvePlot { width: lane_w, height: plot_h, duration: dur, range: (v_min, v_max) };

    // Horizontal value gridlines
    for g in 0..=4 {
        let gf = g as f32 * 0.25;
        let gy = 5.0 + gf * (plot_h - 10.0);
        let gv = v_max - f64::from(gf) * v_span;
        let gl = tree.spawn(
            format!("TlCurveGrid_h{g}"),
            WidgetKind::Panel,
            UiStyle { width: Some(lane_w), height: Some(1.0), fill_color: with_alpha(pk::LINE, 0.75), absolute_pos: Some([0.0, gy]), ..Default::default() },
        );
        tree.add_child(plot, gl);
        if g % 2 == 0 {
            let gt = tree.spawn(
                format!("TlCurveGrid_hl{g}"),
                WidgetKind::Label { text: format!("{gv:+.1}"), font_size: 9.0 },
                UiStyle {
                    width: Some(40.0),
                    height: Some(12.0),
                    text_color: pk::MUTED,
                    font: FontKind::Mono,
                    text_align: TextAlign::Left,
                    absolute_pos: Some([4.0, (gy - 12.0).max(1.0)]),
                    ..Default::default()
                },
            );
            tree.add_child(plot, gt);
        }
    }

    if !keys.is_empty() {
        let samples = (lane_w * 0.5).ceil().clamp(1.0, 1024.0) as usize;
        let step_w = lane_w / samples as f32;
        let mut v0 = sample_track_vec3(tl, active_track, 0.0);
        for s in 0..samples {
            let t1 = ((s + 1) as f32 / samples as f32 * dur).min(tl.duration);
            let v1 = sample_track_vec3(tl, active_track, t1);
            let sx = s as f32 * step_w;

            for (ch, c0, c1, col) in [
                (0u8, v0.x, v1.x, pk::AXIS_X),
                (1u8, v0.y, v1.y, pk::AXIS_Y),
                (2u8, v0.z, v1.z, pk::AXIS_Z),
            ] {
                let y0 = coords.y(c0);
                let y1 = coords.y(c1);
                let top = y0.min(y1) - 1.0;
                let seg_h = (y0 - y1).abs() + 1.75;
                let seg = tree.spawn(
                    format!("TlCv_{ch}_{s}"),
                    WidgetKind::Panel,
                    UiStyle {
                        width: Some(step_w),
                        height: Some(seg_h),
                        corner_radius: 0.0,
                        hit_test_transparent: true,
                        fill_color: col,
                        absolute_pos: Some([sx, top.clamp(1.0, plot_h - 2.0)]),
                        ..Default::default()
                    },
                );
                tree.add_child(plot, seg);
            }
            v0 = v1;
        }

        build_tangent_handles(tree, plot, coords, state, app, tl);

        // Interactive keyframe handles on X/Y/Z curves
        for &(k, kt, kv) in &keys {
            let centers = coords.key_centers(kt, kv);
            let selection = crate::legacy_animation::selected_keys(state);
            let is_sel = selection.iter().any(|key| key.matches(state.inspected_entity(), tl) && key.track == active_track && key.index == k);
            for (axis, (suffix, label, color)) in [("", "X", pk::AXIS_X), ("::y", "Y", pk::AXIS_Y), ("::z", "Z", pk::AXIS_Z)].into_iter().enumerate() {
                let [x, y] = centers[axis].map(|v| v - 3.5);
                let selected = is_sel && (selection.len() > 1 || usize::from(state.tools.tl_curve_axis.unwrap_or(0)) == axis);
                let id = format!("TlKey_{active_track}_{k}{suffix}");
                let handle = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                    width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: if selected { pk::WARN } else { color },
                    border_width: if selected { 2.0 } else { 1.0 }, border_color: pk::WHITE, absolute_pos: Some([x, y]), ..Default::default()
                });
                tree.get_mut(handle).unwrap().accessible_label = Some(format!("{label} · {kt:.3}s · {}", kv[axis]));
                tree.add_child(plot, handle);
            }
        }
    }

    // Playhead cursor
    let px = (playhead_frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let ph = tree.spawn("TlCurves::ph", WidgetKind::Panel, UiStyle { width: Some(1.5), height: Some(plot_h), fill_color: pk::PINK, hit_test_transparent: true, absolute_pos: Some([px, 0.0]), ..Default::default() });
    tree.add_child(plot, ph);

    crate::timeline_panel::selection::draw(tree, plot, state);
    tree.add_child(canvas_wrap, plot);
    tree.add_child(row, canvas_wrap);
    tree.add_child(parent, row);
}

fn build_tangent_handles(tree: &mut UiTree, parent: UiNodeId, coords: CurvePlot, state: &EditorState, app: &App, tl: &TimelinePlayer) {
    let Some((key, axis)) = selected_axis(state, tl).filter(|(key, axis)| key.track != 1 && *axis < 3) else { return };
    let (channel, color) = [("X", pk::AXIS_X), ("Y", pk::AXIS_Y), ("Z", pk::AXIS_Z)][usize::from(axis)];
    for side in [TangentSide::In, TangentSide::Out] {
        let target = TangentTarget { key, axis, side };
        if !target.editable(state, app, tl) { continue; }
        let Some(([x, y], [dx, dy])) = coords.arm(target, tl) else { continue };
        let (dx, dy) = (dx as f32, dy as f32);
        let steps = dx.hypot(dy).ceil() as u32;
        let id = target.id();
        for i in 1..steps {
            let frac = i as f32 / steps as f32;
            let dot = tree.spawn(format!("{id}::arm{i}"), WidgetKind::Panel, UiStyle {
                width: Some(1.5), height: Some(1.5), hit_test_transparent: true, fill_color: with_alpha(color, 0.85),
                absolute_pos: Some([x + frac * dx - 0.75, y + frac * dy - 0.75]), ..Default::default()
            });
            tree.add_child(parent, dot);
        }
        let handle = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            width: Some(9.0), height: Some(9.0), corner_radius: 2.0, fill_color: pk::TITLE, border_width: 1.5,
            border_color: color, absolute_pos: Some([x + dx - 4.5, y + dy - 4.5]), ..Default::default()
        });
        tree.get_mut(handle).unwrap().accessible_label = Some(format!("{channel} {} tangent", if side == TangentSide::In { "incoming" } else { "outgoing" }));
        tree.add_child(parent, handle);
    }
}

fn sample_track_vec3(tl: &TimelinePlayer, track: u8, time: f32) -> Vec3 {
    match track {
        0 => tl.evaluate_translation_at(time).unwrap_or(Vec3::ZERO),
        1 => {
            let q = tl.evaluate_rotation_at(time).unwrap_or(me_base::Quat::IDENTITY);
            Vec3::from_array(quat_to_euler_deg(q.to_array()))
        }
        _ => tl.evaluate_scale_at(time).unwrap_or(Vec3::ONE),
    }
}

fn collect_track_keys(tl: &TimelinePlayer, track: u8) -> Vec<(usize, f32, Vec3)> {
    if track == 1 {
        tl.rotation_keys.iter().enumerate().filter(|(_, (t, _))| key_visible(*t, tl.duration))
            .map(|(i, (t, q))| (i, *t, Vec3::from_array(quat_to_euler_deg(q.to_array())))).collect()
    } else {
        let keys = if track == 0 { &tl.translation_keys } else { &tl.scale_keys };
        keys.iter().enumerate().filter(|(_, (t, _))| key_visible(*t, tl.duration)).map(|(i, &(t, v))| (i, t, v)).collect()
    }
}

pub(crate) fn bounds(tl: &TimelinePlayer, track: u8) -> (f64, f64) { compute_value_bounds(tl, track, &collect_track_keys(tl, track)) }

fn compute_value_bounds(tl: &TimelinePlayer, track: u8, keys: &[(usize, f32, Vec3)]) -> (f64, f64) {
    if keys.is_empty() {
        return (-1.5, 1.5);
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let samples = (0..=64).map(|i| sample_track_vec3(tl, track, (i as f32 / 64.0) * tl.duration));
    for v in keys.iter().map(|(_, _, value)| *value).chain(samples).filter(|v| v.is_finite()) {
        lo = lo.min(f64::from(v.x.min(v.y).min(v.z)));
        hi = hi.max(f64::from(v.x.max(v.y).max(v.z)));
    }
    if !lo.is_finite() || !hi.is_finite() { return (-1.5, 1.5); }
    let pad = ((hi - lo) * 0.18).max(0.35);
    (lo - pad, hi + pad)
}
