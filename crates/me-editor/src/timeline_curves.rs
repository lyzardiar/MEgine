//! Unity Animation `Curves` Editor View (`Dopesheet | Curves`):
//! Plots continuous X (`#EF4444`), Y (`#22C55E`), and Z (`#3B82F6`) interpolation curves
//! (`Smooth` Hermite S-curve / `Linear` / `Constant` Stepped) with auto-ranged value grid & draggable keyframe handles.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, quat_to_euler_deg, with_alpha};
use crate::timeline_panel::header_width;
use me_anim::TimelinePlayer;
use me_base::Vec3;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

#[allow(clippy::too_many_arguments)]
pub fn build_curves_view(
    tree: &mut UiTree,
    parent: UiNodeId,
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
    let (v_min, v_max) = compute_value_bounds(&keys);
    let v_span = (v_max - v_min).max(0.5);
    let map_y = |v: f32| -> f32 {
        let norm = ((v - v_min) / v_span).clamp(0.0, 1.0);
        (plot_h - 10.0) * (1.0 - norm) + 5.0
    };

    // Horizontal value gridlines
    for g in 0..=4 {
        let gf = g as f32 * 0.25;
        let gy = 5.0 + gf * (plot_h - 10.0);
        let gv = v_max - gf * v_span;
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
            let t1 = (s + 1) as f32 / samples as f32 * dur;
            let v1 = sample_track_vec3(tl, active_track, t1);
            let sx = s as f32 * step_w;

            for (ch, c0, c1, col) in [
                (0u8, v0.x, v1.x, pk::AXIS_X),
                (1u8, v0.y, v1.y, pk::AXIS_Y),
                (2u8, v0.z, v1.z, pk::AXIS_Z),
            ] {
                let y0 = map_y(c0);
                let y1 = map_y(c1);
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

        // Interactive keyframe handles on X/Y/Z curves
        for (k, &(kt, kv)) in keys.iter().enumerate() {
            let kx = ((kt / dur).clamp(0.0, 1.0) * lane_w - 4.5).clamp(0.0, (lane_w - 9.0).max(0.0));
            let is_sel = crate::legacy_animation::selected_key(state).is_some_and(|key| key.matches(state.inspected_entity(), tl) && key.track == active_track && key.index == k);
            let ky_main = map_y(kv.x) - 4.5;
            let handle = tree.spawn(
                format!("TlKey_{active_track}_{k}"),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(9.0),
                    height: Some(9.0),
                    corner_radius: 4.5,
                    fill_color: if is_sel { pk::WARN } else { pk::AXIS_X },
                    border_width: if is_sel { 2.0 } else { 1.0 },
                    border_color: pk::WHITE,
                    absolute_pos: Some([kx, ky_main.clamp(1.0, plot_h - 10.0)]),
                    ..Default::default()
                },
            );
            tree.add_child(plot, handle);

            for (sub_nm, val, col) in [("y", kv.y, pk::AXIS_Y), ("z", kv.z, pk::AXIS_Z)] {
                let dy = (map_y(val) - 3.5).clamp(1.0, plot_h - 8.0);
                let dot = tree.spawn(
                    format!("TlKey_{active_track}_{k}::{sub_nm}"),
                    WidgetKind::Panel,
                    UiStyle { width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: col, border_width: 1.0, border_color: pk::WHITE, absolute_pos: Some([kx + 1.0, dy]), ..Default::default() },
                );
                tree.add_child(plot, dot);
            }
        }
    }

    // Playhead cursor
    let px = (playhead_frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let ph = tree.spawn("TlCurves::ph", WidgetKind::Panel, UiStyle { width: Some(1.5), height: Some(plot_h), fill_color: pk::PINK, hit_test_transparent: true, absolute_pos: Some([px, 0.0]), ..Default::default() });
    tree.add_child(plot, ph);

    tree.add_child(canvas_wrap, plot);
    tree.add_child(row, canvas_wrap);
    tree.add_child(parent, row);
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

fn collect_track_keys(tl: &TimelinePlayer, track: u8) -> Vec<(f32, Vec3)> {
    match track {
        0 => tl.translation_keys.clone(),
        1 => tl.rotation_keys.iter().map(|(t, q)| (*t, Vec3::from_array(quat_to_euler_deg(q.to_array())))).collect(),
        _ => tl.scale_keys.clone(),
    }
}

fn compute_value_bounds(keys: &[(f32, Vec3)]) -> (f32, f32) {
    if keys.is_empty() {
        return (-1.5, 1.5);
    }
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for &(_, v) in keys {
        lo = lo.min(v.x.min(v.y).min(v.z));
        hi = hi.max(v.x.max(v.y).max(v.z));
    }
    let pad = ((hi - lo) * 0.18).max(0.35);
    (lo - pad, hi + pad)
}
