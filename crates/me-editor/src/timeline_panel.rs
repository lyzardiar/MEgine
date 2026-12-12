//! Unity-aligned Timeline & Animation Window (Phase 2 Deep Alignment):
//! - `🔴` Auto-Keying Record Mode (`TlRecordToggle`) — automatically records Gizmo/Inspector Transform edits!
//! - `Dopesheet | Curves` dual view switch + `Smooth | Linear | Constant` curve tangent modes
//! - Interactive draggable keyframe diamonds (`TlKey_{track}_{idx}`), `Position.x/y/z` sub-channels, `Scale` track, and `.timeline.ron` export.

use crate::insp_widgets::slider_row;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, quat_to_euler_deg, with_alpha};
use crate::timeline_curves::build_curves_view;
use crate::tool_state::{SelectedKeyframe, TimelineViewMode};
use me_anim::{CurveInterpMode, TimelinePlayer};
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
pub(crate) const TRACK_HDR_W: f32 = 212.0;

pub fn build_timeline_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    if crate::timeline_2d_actions::uses_panel(state, app) { return crate::timeline_2d_panel::build(tree, app, state, w, h); }
    let root = tree.spawn(
        "TimelineBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let Some(e) = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok()) else {
        build_empty_timeline(tree, root, state, w, h, "No GameObject selected", "Select an entity in Hierarchy to author its Animation / Timeline.", false);
        return root;
    };
    let ent_name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let Some(tl) = crate::legacy_animation::timeline(state, app, e) else {
        build_empty_timeline(
            tree,
            root,
            state,
            w,
            h,
            &format!("'{ent_name}' has no TimelinePlayer"),
            "Create a TimelinePlayer to record Position, Rotation & Scale keyframes and edit animation curves.",
            true,
        );
        return root;
    };

    let dur = tl.duration.max(0.5);
    let (playhead, playing) = crate::legacy_animation::preview_clock(state, e, tl);
    let frac = (playhead / dur).clamp(0.0, 1.0);
    let rec_on = state.tools.tl_auto_key;

    // 1. Unity Animation / Timeline Transport & View Toolbar
    let bar = kit::row(tree, "TimelineBar", BAR_H, 4.0, [8.0, 8.0]);
    if rec_on {
        tree.set_style(bar, UiStyle { fill_color: [0.24, 0.06, 0.08, 1.0], ..tree.get(bar).unwrap().style });
    }
    if app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(e).is_some() {
        crate::inspector_anim2d::button(tree, state, bar, "Btn_Tl2dMode", "2D Clip", pk::INFO);
    }
    let rec_btn = kit::text_btn(
        tree,
        state,
        "TlRecordToggle",
        Some(ic::CIRCLE),
        if rec_on { "Auto-Key ON" } else { "Record" },
        false,
        22.0,
        true,
        rec_on,
        if rec_on { pk::ERR } else { pk::TEXT },
    );
    let back = kit::icon_btn(tree, state, "TlStepBackBtn", ic::ARROW_LEFT, 22.0, 12.5, false, pk::TEXT);
    let play = kit::icon_btn(
        tree,
        state,
        "TlPlayToggle",
        if playing { ic::PAUSE } else { ic::PLAY },
        22.0,
        12.5,
        playing,
        if playing { pk::PINK } else { pk::TEXT },
    );
    let fwd = kit::icon_btn(tree, state, "TlStepFwdBtn", ic::ARROW_RIGHT, 22.0, 12.5, false, pk::TEXT);
    let lp = kit::icon_btn(
        tree,
        state,
        "TlLoopToggle",
        ic::REFRESH_CW,
        22.0,
        12.5,
        tl.looping,
        if tl.looping { pk::PINK } else { pk::MUTED },
    );
    for b in [rec_btn, back, play, fwd, lp] {
        tree.add_child(bar, b);
    }

    let frame_no = (playhead * 60.0).round() as u32;
    let time_lbl = kit::text(
        tree,
        "TimelineBar::time",
        &format!("{playhead:.2}s / {dur:.2}s (F{frame_no})"),
        11.0,
        pk::HI,
        FontKind::Mono,
        None,
    );
    tree.add_child(bar, time_lbl);
    let bv1 = kit::vsep(tree, "TimelineBar::v1", 16.0);
    tree.add_child(bar, bv1);

    // Dopesheet | Curves switch
    for (id, lbl, vm) in [
        ("TlView_Dopesheet", "Dopesheet", TimelineViewMode::Dopesheet),
        ("TlView_Curves", "Curves", TimelineViewMode::Curves),
    ] {
        let act = state.tools.tl_view == vm;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 21.0, true, act, if act { pk::PINK } else { pk::MUTED });
        tree.add_child(bar, b);
    }

    let bv2 = kit::vsep(tree, "TimelineBar::v2", 16.0);
    tree.add_child(bar, bv2);
    for (id, lbl, cm) in [
        ("TlInterp_Smooth", "Smooth", CurveInterpMode::Smooth),
        ("TlInterp_Linear", "Linear", CurveInterpMode::Linear),
        ("TlInterp_Stepped", "Constant", CurveInterpMode::Stepped),
    ] {
        let act = tl.curve_mode == cm;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 20.0, false, act, if act { pk::INFO } else { pk::MUTED });
        tree.add_child(bar, b);
    }

    let bsp = kit::spacer(tree, "TimelineBar::sp");
    tree.add_child(bar, bsp);
    let add_k = kit::text_btn(tree, state, "TlAddKeyBtn", Some(ic::PLUS), "Key", false, 21.0, true, false, pk::PINK);
    let save_b = kit::text_btn(tree, state, "TlSaveAssetBtn", Some(ic::SAVE), "Save Scene", false, 21.0, true, false, pk::TEXT);
    let clr_k = kit::icon_btn(tree, state, "TlClearKeysBtn", ic::TRASH_2, 22.0, 12.0, false, pk::MUTED);
    if !state.is_playing {
        for b in [add_k, save_b, clr_k] { tree.add_child(bar, b); }
    }
    tree.add_child(root, bar);
    let rl1 = kit::hline(tree, "TimelineBar::line");
    tree.add_child(root, rl1);

    // 2. Time Scrubber Ruler Row
    let lane_w = (w - TRACK_HDR_W - 1.0 - 16.0).max(120.0);
    build_ruler_row(tree, root, &ent_name, dur, frac, lane_w);
    let rl2 = kit::hline(tree, "TimelineRuler::line");
    tree.add_child(root, rl2);

    // 3. Body: Dopesheet OR Multi-Channel Curve Editor
    let body_h = (h - BAR_H - 26.0 - 30.0 - 3.0).max(60.0);
    if state.tools.tl_view == TimelineViewMode::Curves {
        build_curves_view(tree, root, state, tl, dur, frac, w, body_h, lane_w);
    } else {
        build_dopesheet_tracks(tree, root, state, tl, dur, frac, w, body_h, lane_w);
    }

    // 4. Footer: Clip Duration & Selected Keyframe Inspector
    let rl3 = kit::hline(tree, "TimelineFoot::line");
    tree.add_child(root, rl3);
    let foot = kit::row(tree, "TimelineFoot", 28.0, 10.0, [12.0, 12.0]);
    tree.set_style(foot, UiStyle { fill_color: pk::SIDE, ..tree.get(foot).unwrap().style });
    let dur_box = tree.spawn(
        "TimelineFoot::dur",
        WidgetKind::Panel,
        UiStyle { width: Some(280.0), height: Some(24.0), flex_shrink: 0.0, ..Default::default() },
    );
    slider_row(tree, dur_box, "Slider_TlClipDur", "Duration (s)", tl.duration, 0.5, 30.0);
    tree.add_child(foot, dur_box);
    let fsp = kit::spacer(tree, "TimelineFoot::sp");
    tree.add_child(foot, fsp);
    if !state.is_playing {
        let export = kit::text_btn(tree, state, "TlExportCopyBtn", None, "Export Copy", false, 21.0, true, false, pk::TEXT);
        tree.add_child(foot, export);
    }

    let sel_info = if let Some(sk) = crate::legacy_animation::selected_key(state) {
        let t_opt = match sk.track {
            0 => tl.translation_keys.get(sk.index).map(|(t, v)| format!("Selected Pos Key #{} @ {:.2}s ({:.2}, {:.2}, {:.2})  [Drag to move · Del to remove]", sk.index, t, v.x, v.y, v.z)),
            1 => tl.rotation_keys.get(sk.index).map(|(t, q)| {
                let d = quat_to_euler_deg(q.to_array());
                format!("Selected Rot Key #{} @ {:.2}s ({:.1}°, {:.1}°, {:.1}°)", sk.index, t, d[0], d[1], d[2])
            }),
            _ => tl.scale_keys.get(sk.index).map(|(t, v)| format!("Selected Scale Key #{} @ {:.2}s ({:.2}, {:.2}, {:.2})", sk.index, t, v.x, v.y, v.z)),
        };
        t_opt.unwrap_or_else(|| "Click any diamond keyframe to inspect or drag".into())
    } else {
        format!("Tangent: {}  ·  Drag ruler to scrub  ·  Drag diamond keys to re-time", tl.curve_mode.label())
    };
    let st = kit::text(tree, "TimelineFoot::sel", &sel_info, 10.5, pk::MUTED, FontKind::Mono, None);
    tree.add_child(foot, st);
    tree.add_child(root, foot);
    root
}

fn build_ruler_row(tree: &mut UiTree, parent: UiNodeId, ent_name: &str, dur: f32, frac: f32, lane_w: f32) {
    let ruler_row = kit::row(tree, "TimelineRulerRow", 26.0, 0.0, [0.0, 0.0]);
    tree.set_style(ruler_row, UiStyle { fill_color: pk::TITLE, ..tree.get(ruler_row).unwrap().style });
    let r_left = kit::row(tree, "TimelineRuler::left", 26.0, 6.0, [10.0, 8.0]);
    tree.set_style(r_left, UiStyle { width: Some(TRACK_HDR_W), flex_shrink: 0.0, ..tree.get(r_left).unwrap().style });
    let ic_e = kit::icon(tree, "TimelineRuler::ic", ic::ACTIVITY, 12.0, pk::PINK);
    let l_txt = kit::text_grow(tree, "TimelineRuler::lbl", ent_name, 11.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(r_left, ic_e);
    tree.add_child(r_left, l_txt);

    let r_sep = tree.spawn("TimelineRuler::sep", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(26.0), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let scrubber = tree.spawn(
        "Slider_TlScrub",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(lane_w), height: Some(26.0), fill_color: pk::CLEAR, flex_shrink: 0.0, ..Default::default() },
    );

    let ticks = 8usize;
    for step in 0..=ticks {
        let f = step as f32 / ticks as f32;
        let tx = (f * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
        let major = step % 2 == 0;
        let tick = tree.spawn(
            format!("Slider_TlScrub::t{step}"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(1.0),
                height: Some(if major { 9.0 } else { 5.0 }),
                fill_color: pk::INPUT_BORDER,
                absolute_pos: Some([tx, if major { 17.0 } else { 21.0 }]),
                ..Default::default()
            },
        );
        tree.add_child(scrubber, tick);
        if major {
            let tlbl = tree.spawn(
                format!("Slider_TlScrub::tl{step}"),
                WidgetKind::Label { text: format!("{:.1}s", f * dur), font_size: 9.5 },
                UiStyle {
                    width: Some(36.0),
                    height: Some(13.0),
                    text_color: pk::MUTED,
                    font: FontKind::Mono,
                    absolute_pos: Some([(tx + 3.0).min((lane_w - 36.0).max(0.0)), 2.0]),
                    ..Default::default()
                },
            );
            tree.add_child(scrubber, tlbl);
        }
    }
    let head_x = (frac * lane_w - 5.0).clamp(0.0, (lane_w - 10.0).max(0.0));
    let head = tree.spawn(
        "Slider_TlScrub::head",
        WidgetKind::Panel,
        UiStyle { width: Some(10.0), height: Some(11.0), corner_radius: 2.5, fill_color: pk::PINK, border_width: 1.0, border_color: pk::WHITE, absolute_pos: Some([head_x, 14.0]), ..Default::default() },
    );
    tree.add_child(scrubber, head);
    let rpad = kit::fixed(tree, "TimelineRuler::pad", 8.0, 1.0);
    tree.add_child(ruler_row, r_left);
    tree.add_child(ruler_row, r_sep);
    tree.add_child(ruler_row, rpad);
    tree.add_child(ruler_row, scrubber);
    tree.add_child(parent, ruler_row);
}

#[allow(clippy::too_many_arguments)]
fn build_dopesheet_tracks(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    tl: &TimelinePlayer,
    dur: f32,
    frac: f32,
    w: f32,
    h: f32,
    lane_w: f32,
) {
    let wrap = tree.spawn(
        "TlDopesheetBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let pos_times: Vec<f32> = tl.translation_keys.iter().map(|(t, _)| *t).collect();
    build_track_row(tree, wrap, state, 0, "TlTrack_Pos", ic::MOVE, pk::PINK, "Position (XYZ)", &pos_times, dur, frac, lane_w, false, Some(state.tools.tl_expand_pos));

    if state.tools.tl_expand_pos {
        let cur_p = tl.evaluate_translation().unwrap_or_default();
        for (ax_lbl, col, val) in [("  Position.x", pk::AXIS_X, cur_p.x), ("  Position.y", pk::AXIS_Y, cur_p.y), ("  Position.z", pk::AXIS_Z, cur_p.z)] {
            build_subchannel_row(tree, wrap, ax_lbl, col, val, &pos_times, dur, frac, lane_w);
        }
    }

    let rot_times: Vec<f32> = tl.rotation_keys.iter().map(|(t, _)| *t).collect();
    build_track_row(tree, wrap, state, 1, "TlTrack_Rot", ic::ROTATE_3D, pk::INFO, "Rotation (Quat)", &rot_times, dur, frac, lane_w, true, None);

    let scl_times: Vec<f32> = tl.scale_keys.iter().map(|(t, _)| *t).collect();
    build_track_row(tree, wrap, state, 2, "TlTrack_Scl", ic::SCALING, pk::OK, "Scale (XYZ)", &scl_times, dur, frac, lane_w, false, None);

    tree.add_child(parent, wrap);
}

#[allow(clippy::too_many_arguments)]
fn build_track_row(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    track_idx: u8,
    id: &str,
    glyph: char,
    color: [f32; 4],
    label: &str,
    times: &[f32],
    dur: f32,
    playhead_frac: f32,
    lane_w: f32,
    zebra: bool,
    expanded: Option<bool>,
) {
    let row_h = 30.0f32;
    let row = kit::row(tree, id, row_h, 0.0, [0.0, 0.0]);
    tree.set_style(row, UiStyle { fill_color: if zebra { pk::ZEBRA } else { pk::EDITOR }, ..tree.get(row).unwrap().style });

    let hdr = kit::row(tree, format!("{id}::hdr"), row_h, 5.0, [8.0, 8.0]);
    tree.set_style(hdr, UiStyle { width: Some(TRACK_HDR_W), fill_color: pk::SIDE, flex_shrink: 0.0, ..tree.get(hdr).unwrap().style });
    if let Some(exp) = expanded {
        let eb = kit::icon_btn(tree, state, "TlExpandPosBtn", if exp { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 18.0, 11.0, false, pk::MUTED);
        tree.add_child(hdr, eb);
    }
    let ic_n = kit::icon(tree, format!("{id}::ic"), glyph, 12.5, color);
    let lbl = kit::text_grow(tree, format!("{id}::lbl"), label, 11.5, pk::HI, FontKind::Sans);
    let cnt = kit::text(tree, format!("{id}::cnt"), &format!("{}k", times.len()), 10.0, pk::MUTED, FontKind::Mono, None);
    tree.add_child(hdr, ic_n);
    tree.add_child(hdr, lbl);
    tree.add_child(hdr, cnt);
    tree.add_child(row, hdr);

    let sep = tree.spawn(format!("{id}::sep"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let tpad = kit::fixed(tree, format!("{id}::pad"), 8.0, 1.0);
    tree.add_child(row, sep);
    tree.add_child(row, tpad);

    let lane = tree.spawn(
        format!("TlLane_{track_idx}"),
        WidgetKind::Panel,
        UiStyle { width: Some(lane_w), height: Some(row_h), flex_shrink: 0.0, ..Default::default() },
    );
    if times.len() >= 2 {
        let first = (times.first().copied().unwrap_or(0.0) / dur).clamp(0.0, 1.0);
        let last = (times.last().copied().unwrap_or(0.0) / dur).clamp(0.0, 1.0);
        let sx = first * lane_w;
        let sw = ((last - first) * lane_w).max(4.0);
        let span = tree.spawn(
            format!("{id}::span"),
            WidgetKind::Panel,
            UiStyle { width: Some(sw), height: Some(10.0), corner_radius: 3.0, fill_color: with_alpha(color, 0.20), border_width: 1.0, border_color: with_alpha(color, 0.45), absolute_pos: Some([sx, 10.0]), ..Default::default() },
        );
        tree.add_child(lane, span);
    }
    for (k, &kt) in times.iter().enumerate() {
        let key_id = format!("TlKey_{track_idx}_{k}");
        let is_sel = crate::legacy_animation::selected_key(state) == Some(SelectedKeyframe { track: track_idx, index: k });
        let kx = ((kt / dur).clamp(0.0, 1.0) * lane_w - 5.0).clamp(0.0, (lane_w - 10.0).max(0.0));
        let key = tree.spawn(
            key_id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                width: Some(10.0),
                height: Some(10.0),
                corner_radius: 2.5,
                fill_color: if is_sel { pk::WARN } else { color },
                border_width: if is_sel { 2.0 } else { 1.0 },
                border_color: pk::WHITE,
                absolute_pos: Some([kx, 10.0]),
                ..Default::default()
            },
        );
        tree.add_child(lane, key);
    }
    let px = (playhead_frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let line = tree.spawn(format!("{id}::ph"), WidgetKind::Panel, UiStyle { width: Some(1.5), height: Some(row_h), fill_color: pk::PINK, absolute_pos: Some([px, 0.0]), ..Default::default() });
    tree.add_child(lane, line);
    tree.add_child(row, lane);
    tree.add_child(parent, row);
}

#[allow(clippy::too_many_arguments)]
fn build_subchannel_row(tree: &mut UiTree, parent: UiNodeId, label: &str, color: [f32; 4], val: f32, times: &[f32], dur: f32, frac: f32, lane_w: f32) {
    let row_h = 21.0f32;
    let id = format!("TlSub_{label}");
    let row = kit::row(tree, &id, row_h, 0.0, [0.0, 0.0]);
    let hdr = kit::row(tree, format!("{id}::h"), row_h, 4.0, [18.0, 8.0]);
    tree.set_style(hdr, UiStyle { width: Some(TRACK_HDR_W), fill_color: pk::TITLE, flex_shrink: 0.0, ..tree.get(hdr).unwrap().style });
    let l = kit::text_grow(tree, format!("{id}::l"), label, 10.5, color, FontKind::Mono);
    let v = kit::text(tree, format!("{id}::v"), &format!("{val:+.2}"), 10.5, pk::HI, FontKind::Mono, None);
    tree.add_child(hdr, l);
    tree.add_child(hdr, v);
    tree.add_child(row, hdr);
    let ssep = tree.spawn(format!("{id}::s"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let spad = kit::fixed(tree, format!("{id}::p"), 8.0, 1.0);
    tree.add_child(row, ssep);
    tree.add_child(row, spad);
    let lane = tree.spawn(format!("{id}::ln"), WidgetKind::Panel, UiStyle { width: Some(lane_w), height: Some(row_h), flex_shrink: 0.0, ..Default::default() });
    for (k, &kt) in times.iter().enumerate() {
        let kx = ((kt / dur).clamp(0.0, 1.0) * lane_w - 3.0).clamp(0.0, (lane_w - 6.0).max(0.0));
        let d = tree.spawn(format!("{id}::d{k}"), WidgetKind::Panel, UiStyle { width: Some(6.0), height: Some(6.0), corner_radius: 3.0, fill_color: color, absolute_pos: Some([kx, 7.5]), ..Default::default() });
        tree.add_child(lane, d);
    }
    let px = (frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let sph = tree.spawn(format!("{id}::ph"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: with_alpha(pk::PINK, 0.7), absolute_pos: Some([px, 0.0]), ..Default::default() });
    tree.add_child(lane, sph);
    tree.add_child(row, lane);
    tree.add_child(parent, row);
}

#[allow(clippy::too_many_arguments)]
fn build_empty_timeline(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32, title: &str, subtitle: &str, show_add_btn: bool) {
    let box_node = tree.spawn(
        "TimelineEmpty",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 8.0, align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() },
    );
    let t1 = tree.spawn("TimelineEmpty::t1", WidgetKind::Label { text: title.into(), font_size: 13.0 }, UiStyle { height: Some(20.0), text_color: pk::HI, font: FontKind::SansSemibold, text_align: TextAlign::Center, ..Default::default() });
    let t2 = tree.spawn("TimelineEmpty::t2", WidgetKind::Label { text: subtitle.into(), font_size: 12.0 }, UiStyle { height: Some(18.0), text_color: pk::MUTED, text_align: TextAlign::Center, ..Default::default() });
    tree.add_child(box_node, t1);
    tree.add_child(box_node, t2);
    if show_add_btn {
        let btn = kit::text_btn(tree, state, "AddComp_Timeline", Some(ic::PLUS), "Create Timeline Clip", false, 26.0, true, true, pk::PINK);
        tree.add_child(box_node, btn);
    }
    tree.add_child(parent, box_node);
}
