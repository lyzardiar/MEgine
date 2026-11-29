//! Unity-aligned Timeline panel (`BottomTab::Timeline`):
//! - Bound directly to `state.inspected_entity()`'s real `me_anim::TimelinePlayer` component
//! - Transport bar: Step Back, Play/Pause, Step Forward, Loop, `+ Keyframe` (captures current transform), `Clear Keys`
//! - Interactive time scrubber ruler (`Slider_TlTime`) + Position & Rotation tracks with keyframe diamond markers.

use crate::insp_widgets::slider_row;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use me_anim::TimelinePlayer;
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 32.0;
const TRACK_HDR_W: f32 = 196.0;

pub fn build_timeline_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn(
        "TimelineBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let Some(e) = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok()) else {
        build_empty_timeline(tree, root, state, w, h, "No GameObject selected", "Select an entity in Hierarchy to inspect or author its Timeline.", false);
        return root;
    };
    let ent_name = app
        .world
        .get::<SceneName>(e)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| format!("Entity#{}", e.index()));

    let Some(tl) = app.world.get::<TimelinePlayer>(e) else {
        build_empty_timeline(
            tree,
            root,
            state,
            w,
            h,
            &format!("'{ent_name}' has no TimelinePlayer"),
            "Add a TimelinePlayer component to author Position & Rotation keyframes.",
            true,
        );
        return root;
    };

    let dur = tl.duration.max(0.5);
    let frac = (tl.time / dur).clamp(0.0, 1.0);

    // Transport bar
    let bar = kit::row(tree, "TimelineBar", BAR_H, 5.0, [10.0, 10.0]);
    let badge = kit::text(tree, "TimelineBar::ent", &ent_name, 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(bar, badge);
    let sep1 = kit::vsep(tree, "TimelineBar::v1", 16.0);
    tree.add_child(bar, sep1);

    let back = kit::icon_btn(tree, state, "TlStepBackBtn", ic::ARROW_LEFT, 24.0, 13.0, false, pk::TEXT);
    let play = kit::icon_btn(
        tree,
        state,
        "TlPlayToggle",
        if tl.playing { ic::PAUSE } else { ic::PLAY },
        24.0,
        13.0,
        tl.playing,
        if tl.playing { pk::PINK } else { pk::TEXT },
    );
    let fwd = kit::icon_btn(tree, state, "TlStepFwdBtn", ic::ARROW_RIGHT, 24.0, 13.0, false, pk::TEXT);
    let lp = kit::icon_btn(
        tree,
        state,
        "TlLoopToggle",
        ic::REFRESH_CW,
        24.0,
        13.0,
        tl.looping,
        if tl.looping { pk::PINK } else { pk::MUTED },
    );
    for b in [back, play, fwd, lp] {
        tree.add_child(bar, b);
    }

    let time_str = format!("{:.2}s / {:.2}s", tl.time, dur);
    let time_lbl = kit::text(tree, "TimelineBar::time", &time_str, 11.5, pk::HI, FontKind::Mono, None);
    tree.add_child(bar, time_lbl);

    let sp = kit::spacer(tree, "TimelineBar::sp");
    tree.add_child(bar, sp);

    let add_k = kit::text_btn(tree, state, "TlAddKeyBtn", Some(ic::PLUS), "Add Keyframe", false, 22.0, true, false, pk::PINK);
    let clr_k = kit::text_btn(tree, state, "TlClearKeysBtn", Some(ic::TRASH_2), "Clear Keys", false, 22.0, true, false, pk::TEXT);
    tree.add_child(bar, add_k);
    tree.add_child(bar, clr_k);
    tree.add_child(root, bar);
    let l1 = kit::hline(tree, "TimelineBar::line");
    tree.add_child(root, l1);

    // Interactive Scrubber Ruler Row
    let lane_w = (w - TRACK_HDR_W - 1.0 - 20.0).max(120.0);
    let ruler_row = kit::row(tree, "TimelineRulerRow", 26.0, 0.0, [0.0, 0.0]);
    tree.set_style(ruler_row, UiStyle { fill_color: pk::TITLE, ..tree.get(ruler_row).unwrap().style });
    let r_left = tree.spawn(
        "TimelineRuler::left",
        WidgetKind::Label { text: "TRACKS".into(), font_size: 10.5 },
        UiStyle {
            width: Some(TRACK_HDR_W),
            height: Some(26.0),
            pad: Some([12.0, 0.0, 8.0, 0.0]),
            text_color: pk::MUTED,
            font: FontKind::SansSemibold,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let r_sep = tree.spawn("TimelineRuler::sep", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(26.0), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let scrubber = tree.spawn(
        "Slider_TlScrub",
        WidgetKind::Panel,
        UiStyle { width: Some(lane_w), height: Some(26.0), flex_shrink: 0.0, ..Default::default() },
    );
    // Tick marks 0%, 25%, 50%, 75%, 100%
    for step in 0..=4 {
        let f = step as f32 * 0.25;
        let tx = (f * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
        let tick = tree.spawn(
            format!("Slider_TlScrub::t{step}"),
            WidgetKind::Panel,
            UiStyle { width: Some(1.0), height: Some(8.0), fill_color: pk::INPUT_BORDER, absolute_pos: Some([tx, 18.0]), ..Default::default() },
        );
        tree.add_child(scrubber, tick);
        let tlbl = tree.spawn(
            format!("Slider_TlScrub::tl{step}"),
            WidgetKind::Label { text: format!("{:.1}s", f * dur), font_size: 9.5 },
            UiStyle {
                width: Some(36.0),
                height: Some(14.0),
                text_color: pk::MUTED,
                font: FontKind::Mono,
                absolute_pos: Some([(tx + 3.0).min((lane_w - 36.0).max(0.0)), 3.0]),
                ..Default::default()
            },
        );
        tree.add_child(scrubber, tlbl);
    }
    let head_x = (frac * lane_w - 5.0).clamp(0.0, (lane_w - 10.0).max(0.0));
    let head = tree.spawn(
        "Slider_TlScrub::head",
        WidgetKind::Panel,
        UiStyle { width: Some(10.0), height: Some(10.0), corner_radius: 2.0, fill_color: pk::PINK, absolute_pos: Some([head_x, 15.0]), ..Default::default() },
    );
    tree.add_child(scrubber, head);
    tree.add_child(ruler_row, r_left);
    tree.add_child(ruler_row, r_sep);
    let r_pad = kit::fixed(tree, "TimelineRuler::pad", 10.0, 1.0);
    tree.add_child(ruler_row, r_pad);
    tree.add_child(ruler_row, scrubber);
    tree.add_child(root, ruler_row);
    let l2 = kit::hline(tree, "TimelineRuler::line");
    tree.add_child(root, l2);

    // Track 1: Position keyframes
    let pos_times: Vec<f32> = tl.translation_keys.iter().map(|(t, _)| *t).collect();
    build_track_row(tree, root, "TlTrack_Pos", ic::MOVE, pk::PINK, "Position (XYZ)", &pos_times, dur, frac, lane_w, false);
    // Track 2: Rotation keyframes
    let rot_times: Vec<f32> = tl.rotation_keys.iter().map(|(t, _)| *t).collect();
    build_track_row(tree, root, "TlTrack_Rot", ic::ROTATE_3D, pk::INFO, "Rotation (Quat)", &rot_times, dur, frac, lane_w, true);

    // Duration footer slider
    let sp_v = kit::spacer(tree, "TimelineBody::sp");
    tree.add_child(root, sp_v);
    let l3 = kit::hline(tree, "TimelineFoot::line");
    tree.add_child(root, l3);
    let foot = tree.spawn(
        "TimelineFoot",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, pad: Some([12.0, 4.0, 14.0, 4.0]), flex_shrink: 0.0, ..Default::default() },
    );
    slider_row(tree, foot, "Slider_TlClipDur", "Clip Duration", tl.duration, 0.5, 30.0);
    tree.add_child(root, foot);
    root
}

#[allow(clippy::too_many_arguments)]
fn build_track_row(
    tree: &mut UiTree,
    parent: UiNodeId,
    id: &str,
    glyph: char,
    color: [f32; 4],
    label: &str,
    times: &[f32],
    dur: f32,
    playhead_frac: f32,
    lane_w: f32,
    zebra: bool,
) {
    let row_h = 34.0f32;
    let row = kit::row(tree, id, row_h, 0.0, [0.0, 0.0]);
    tree.set_style(row, UiStyle { fill_color: if zebra { pk::ZEBRA } else { pk::EDITOR }, ..tree.get(row).unwrap().style });

    let hdr = kit::row(tree, format!("{id}::hdr"), row_h, 6.0, [12.0, 8.0]);
    tree.set_style(hdr, UiStyle { width: Some(TRACK_HDR_W), fill_color: pk::SIDE, flex_shrink: 0.0, ..tree.get(hdr).unwrap().style });
    let ic_n = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, color);
    let lbl = kit::text_grow(tree, format!("{id}::lbl"), label, 12.0, pk::HI, FontKind::Sans);
    let cnt = kit::text(tree, format!("{id}::cnt"), &format!("{} keys", times.len()), 10.5, pk::MUTED, FontKind::Mono, None);
    tree.add_child(hdr, ic_n);
    tree.add_child(hdr, lbl);
    tree.add_child(hdr, cnt);
    tree.add_child(row, hdr);

    let sep = tree.spawn(format!("{id}::sep"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(row, sep);
    let pad = kit::fixed(tree, format!("{id}::pad"), 10.0, 1.0);
    tree.add_child(row, pad);

    let lane = tree.spawn(
        format!("{id}::lane"),
        WidgetKind::Panel,
        UiStyle { width: Some(lane_w), height: Some(row_h), flex_shrink: 0.0, ..Default::default() },
    );
    // Clip span bar connecting first..last keyframe
    if times.len() >= 2 {
        let first = (times.first().copied().unwrap_or(0.0) / dur).clamp(0.0, 1.0);
        let last = (times.last().copied().unwrap_or(0.0) / dur).clamp(0.0, 1.0);
        let sx = first * lane_w;
        let sw = ((last - first) * lane_w).max(4.0);
        let span = tree.spawn(
            format!("{id}::span"),
            WidgetKind::Panel,
            UiStyle { width: Some(sw), height: Some(12.0), corner_radius: 3.0, fill_color: with_alpha(color, 0.22), border_width: 1.0, border_color: with_alpha(color, 0.50), absolute_pos: Some([sx, 11.0]), ..Default::default() },
        );
        tree.add_child(lane, span);
    }
    // Keyframe markers
    for (k, &kt) in times.iter().enumerate() {
        let kx = ((kt / dur).clamp(0.0, 1.0) * lane_w - 4.5).clamp(0.0, (lane_w - 9.0).max(0.0));
        let key = tree.spawn(
            format!("{id}::k{k}"),
            WidgetKind::Panel,
            UiStyle { width: Some(9.0), height: Some(9.0), corner_radius: 2.0, fill_color: color, border_width: 1.0, border_color: pk::WHITE, absolute_pos: Some([kx, 12.5]), ..Default::default() },
        );
        tree.add_child(lane, key);
    }
    // Playhead line
    let px = (playhead_frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let line = tree.spawn(
        format!("{id}::ph"),
        WidgetKind::Panel,
        UiStyle { width: Some(1.5), height: Some(row_h), fill_color: pk::PINK, absolute_pos: Some([px, 0.0]), ..Default::default() },
    );
    tree.add_child(lane, line);
    tree.add_child(row, lane);
    tree.add_child(parent, row);
}

#[allow(clippy::too_many_arguments)]
fn build_empty_timeline(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    w: f32,
    h: f32,
    title: &str,
    subtitle: &str,
    show_add_btn: bool,
) {
    let box_node = tree.spawn(
        "TimelineEmpty",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 8.0,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            ..Default::default()
        },
    );
    let t1 = tree.spawn("TimelineEmpty::t1", WidgetKind::Label { text: title.into(), font_size: 13.0 }, UiStyle { height: Some(20.0), text_color: pk::HI, font: FontKind::SansSemibold, text_align: TextAlign::Center, ..Default::default() });
    let t2 = tree.spawn("TimelineEmpty::t2", WidgetKind::Label { text: subtitle.into(), font_size: 12.0 }, UiStyle { height: Some(18.0), text_color: pk::MUTED, text_align: TextAlign::Center, ..Default::default() });
    tree.add_child(box_node, t1);
    tree.add_child(box_node, t2);
    if show_add_btn {
        let btn = kit::text_btn(tree, state, "AddComp_Timeline", Some(ic::PLUS), "Add TimelinePlayer", false, 26.0, true, true, pk::PINK);
        tree.add_child(box_node, btn);
    }
    tree.add_child(parent, box_node);
}
