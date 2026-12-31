//! Transform tracks, isolated preview transport and keyframe editing.
pub(crate) mod preview;
pub(crate) mod selection;
mod multi;
#[cfg(test)]
mod tests;
use crate::insp_widgets::inspector_slider;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, quat_to_euler_deg, with_alpha};
use crate::timeline_curves::build_curves_view;
use crate::tool_state::TimelineViewMode;
use me_anim::{CurveInterpMode, TimelinePlayer};
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
pub(crate) fn header_width(w: f32) -> f32 { (w * 0.34).clamp(108.0, 212.0) }

fn duration(app: &App, tl: &TimelinePlayer, group: Option<&preview::Preview>) -> f32 {
    group.map_or_else(|| tl.duration.max(0.5), |p| p.duration(app))
}

pub(crate) fn view_duration(state: &EditorState, app: &App, tl: &TimelinePlayer) -> f32 {
    let preview = preview::active(state, app);
    duration(app, tl, preview.as_ref().filter(|p| p.group.is_some()))
}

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

    let preview = preview::active(state, app);
    let multi = preview.as_ref().filter(|p| p.group.is_some());
    let dur = duration(app, tl, multi);
    let (time, playing) = crate::legacy_animation::preview_clock(state, e, tl);
    let frac = (time / dur).clamp(0.0, 1.0);
    let rec = multi.is_none() && state.tools.tl_auto_key;
    let compact = w < 600.0;
    let narrow = w < 420.0;
    let split = w < 1060.0;
    let bar = kit::row(tree, "TimelineBar", BAR_H, 2.0, [5.0, 5.0]);
    if rec || preview.is_some() {
        let fill_color = if rec { [0.24, 0.06, 0.08, 1.0] } else { pk::SIDE };
        tree.set_style(bar, UiStyle { fill_color, ..tree.get(bar).unwrap().style });
    }
    if multi.is_none() && app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(e).is_some() {
        crate::inspector_anim2d::button(tree, state, bar, "Btn_Tl2dMode", if compact { "2D" } else { "2D Clip" }, pk::INFO);
    }
    if multi.is_none() {
        let record = if compact {
            kit::icon_btn(tree, state, "TlRecordToggle", ic::CIRCLE, 22.0, 13.0, rec, pk::ERR)
        } else {
            kit::text_btn(tree, state, "TlRecordToggle", Some(ic::CIRCLE), "Record", false, 22.0, true, rec, if rec { pk::ERR } else { pk::TEXT })
        };
        tree.add_child(bar, record);
    }
    let looping = preview.as_ref().and_then(|p| p.group.as_ref()).map_or(tl.looping, |group| group.looping);
    for (id, glyph, active) in [
        ("TlStepBackBtn", ic::ARROW_LEFT, false),
        ("TlTransportPlay", if playing { ic::PAUSE } else { ic::PLAY }, playing),
        ("TlTransportStop", ic::SQUARE, false),
        ("TlStepFwdBtn", ic::ARROW_RIGHT, false),
        ("TlTransportLoop", ic::REFRESH_CW, looping),
    ] {
        let color = if active { pk::PINK } else if id == "TlTransportStop" && preview.is_none() && !state.is_playing { pk::MUTED } else { pk::TEXT };
        let button = kit::icon_btn(tree, state, id, glyph, 22.0, 12.5, active, color);
        tree.add_child(bar, button);
    }
    let frame = (time * 60.0).round() as u32;
    let label = if narrow { format!("F{frame}") } else if compact { format!("{time:.2}s  F{frame}") } else { format!("{time:.2}s / {dur:.2}s  F{frame}") };
    let color = if preview.is_some() { pk::INFO } else { pk::HI };
    let clock = kit::text(tree, "TimelineBar::time", &label, 11.0, color, FontKind::Mono, None);
    tree.add_child(bar, clock);
    if split && !compact && preview.is_some() {
        let label = if playing { "Preview" } else { "Paused" };
        let status = kit::text(tree, "TimelineBar::preview", label, 11.0, pk::INFO, FontKind::SansSemibold, None);
        tree.add_child(bar, status);
    }
    tree.add_child(root, bar);
    if let Some(p) = multi {
        build_ruler_row(tree, root, state, "Objects", dur, frac, w, true);
        multi::build(tree, root, state, app, p, dur, frac, w, h);
        return root;
    }
    let modes = if split {
        let row = kit::row(tree, "TimelineModes", BAR_H, 2.0, [5.0, 5.0]);
        tree.add_child(root, row);
        row
    } else {
        let line = kit::vsep(tree, "TimelineBar::v1", 16.0);
        tree.add_child(bar, line);
        bar
    };
    for (id, label, glyph, mode) in [
        ("TlView_Dopesheet", "Dopesheet", ic::LIST, TimelineViewMode::Dopesheet),
        ("TlView_Curves", "Curves", ic::ACTIVITY, TimelineViewMode::Curves),
    ] {
        let active = state.tools.tl_view == mode;
        let color = if active { pk::PINK } else { pk::TEXT };
        let b = if narrow { kit::icon_btn(tree, state, id, glyph, 22.0, 13.0, active, color) }
            else { kit::text_btn(tree, state, id, None, label, false, 21.0, true, active, color) };
        tree.add_child(modes, b);
    }
    let line = kit::vsep(tree, "TimelineBar::v2", 16.0);
    tree.add_child(modes, line);
    for (id, label, mode) in [
        ("TlInterp_Smooth", "Smooth", CurveInterpMode::Smooth),
        ("TlInterp_Linear", "Linear", CurveInterpMode::Linear),
        ("TlInterp_Stepped", "Constant", CurveInterpMode::Stepped),
    ] {
        let active = tl.curve_mode == mode;
        let b = kit::text_btn(tree, state, id, None, label, false, 21.0, false, active, if active { pk::INFO } else { pk::TEXT });
        tree.add_child(modes, b);
    }
    let spacer = kit::spacer(tree, "TimelineBar::sp");
    tree.add_child(bar, spacer);
    for (id, glyph, label, color) in [("TlAddKeyBtn", ic::PLUS, "Key", pk::PINK), ("TlSaveAssetBtn", ic::SAVE, "Save As", pk::TEXT), ("TlClearKeysBtn", ic::TRASH_2, "", pk::MUTED)] {
        let b = if compact || label.is_empty() { kit::icon_btn(tree, state, id, glyph, 22.0, 12.0, false, color) }
            else { kit::text_btn(tree, state, id, Some(glyph), label, false, 21.0, true, false, color) };
        tree.add_child(bar, b);
    }
    let rl1 = kit::hline(tree, "TimelineBar::line");
    tree.add_child(root, rl1);

    // 2. Time Scrubber Ruler Row
    let lane_w = (w - header_width(w) - 17.0).max(24.0);
    build_ruler_row(tree, root, state, &ent_name, dur, frac, w, preview.is_some());
    let rl2 = kit::hline(tree, "TimelineRuler::line");
    tree.add_child(root, rl2);

    // 3. Body: Dopesheet OR Multi-Channel Curve Editor
    let curves = state.tools.tl_view == TimelineViewMode::Curves;
    let key_controls = curves && state.tools.tl_curve_track != 1 && !state.is_playing && !state.locked_entities.contains(&e.to_bits());
    let separate_modes = key_controls && w < 490.0;
    let controls_h = if separate_modes { 48.0 } else if key_controls { 24.0 } else { 0.0 };
    let body_h = (h - if split { 2.0 * BAR_H } else { BAR_H } - 26.0 - 28.0 - controls_h - 3.0).max(if separate_modes { 40.0 } else { 45.0 });
    if curves {
        build_curves_view(tree, root, app, state, tl, dur, frac, w, body_h, lane_w);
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
        UiStyle { width: Some((w - 24.0).clamp(150.0, 280.0)), height: Some(24.0), flex_shrink: 0.0, ..Default::default() },
    );
    inspector_slider(tree, state, dur_box, "Slider_TlClipDur", "Duration (s)", tl.duration);
    tree.add_child(foot, dur_box);
    if !state.is_playing {
        let export = kit::text_btn(tree, state, "TlExportCopyBtn", None, "Export Copy", false, 21.0, true, false, pk::TEXT);
        tree.add_child(foot, export);
    }
    if w >= 430.0 {
        let keys = crate::legacy_animation::selected_keys(state);
        let selected = keys.last().filter(|key| key.matches(Some(e), tl) && crate::timeline_curves::key_visible(key.time, tl.duration));
        let info = if keys.len() > 1 { format!("{} keys selected", keys.len()) } else if let Some(key) = selected {
            let track = match key.track { 0 => "Position", 1 => "Rotation", _ => "Scale" };
            let mut text = format!("{track}  {:.3}s", key.time);
            if w >= 620.0 {
                let v = match key.track {
                    0 => tl.translation_keys[key.index].1.to_array(),
                    1 => quat_to_euler_deg(tl.rotation_keys[key.index].1.to_array()),
                    _ => tl.scale_keys[key.index].1.to_array(),
                };
                text.push_str(&format!("   ({:.2}, {:.2}, {:.2})", v[0], v[1], v[2]));
                if w >= 900.0 { text.push_str("    Drag to move · Del to remove"); }
            }
            text
        } else if w >= 660.0 {
            "Drag the ruler to scrub · Drag a key to change its time".into()
        } else {
            tl.curve_mode.label().into()
        };
        let st = kit::text_grow(tree, "TimelineFoot::sel", &info, 10.5, pk::MUTED, FontKind::Mono);
        tree.add_child(foot, st);
    }
    tree.add_child(root, foot);
    if key_controls {
        let row = kit::row(tree, "TimelineCurveValueRow", 24.0, 4.0, [8.0, 8.0]);
        let modes = if separate_modes { kit::row(tree, "TimelineCurveModeRow", 24.0, 4.0, [8.0, 8.0]) } else { row };
        crate::timeline_curves::key_controls(tree, state, row, modes, tl);
        tree.add_child(root, row);
        if separate_modes { tree.add_child(root, modes); }
    }
    root
}

#[allow(clippy::too_many_arguments)]
fn build_ruler_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, ent_name: &str, dur: f32, frac: f32, w: f32, preview: bool) {
    let lane_w = (w - header_width(w) - 17.0).max(24.0);
    let ruler_row = kit::row(tree, "TimelineRulerRow", 26.0, 0.0, [0.0, 0.0]);
    tree.set_style(ruler_row, UiStyle { fill_color: pk::TITLE, ..tree.get(ruler_row).unwrap().style });
    let r_left = kit::row(tree, "TimelineRuler::left", 26.0, 6.0, [10.0, 8.0]);
    tree.set_style(r_left, UiStyle { width: Some(header_width(w)), flex_shrink: 0.0, ..tree.get(r_left).unwrap().style });
    let ic_e = if state.is_playing {
        kit::icon(tree, "TimelineRuler::ic", ic::ACTIVITY, 12.0, pk::PINK)
    } else {
        let multi = preview::current(state).is_some_and(|p| p.group.is_some());
        kit::text_btn(tree, state, "TlMulti", None, "Multi", false, 20.0, true, multi, if multi { pk::HI } else { pk::TEXT })
    };
    let l_txt = kit::text_grow(tree, "TimelineRuler::lbl", ent_name, 11.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(r_left, ic_e);
    tree.add_child(r_left, l_txt);

    let r_sep = tree.spawn("TimelineRuler::sep", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(26.0), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let scrubber = tree.spawn(
        if preview { "Slider_TlPreview" } else { "Slider_TlScrub" },
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(lane_w), height: Some(26.0), fill_color: pk::CLEAR, flex_shrink: 0.0, ..Default::default() },
    );

    let ticks = if lane_w < 145.0 { 2 } else if lane_w < 285.0 { 4 } else { 8 };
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
    let height = if state.tools.tl_expand_pos { 153.0 } else { 90.0 };
    let wrap = track_viewport(tree, parent, state, w, h, height);
    let hdr_w = header_width(w);
    let pos_times = visible_times(&tl.translation_keys, tl.duration);
    build_track_row(tree, wrap, state, 0, "TlTrack_Pos", ic::MOVE, pk::PINK, "Position (XYZ)", &pos_times, dur, frac, lane_w, hdr_w, false, Some(state.tools.tl_expand_pos));

    if state.tools.tl_expand_pos {
        let cur_p = tl.evaluate_translation_at(frac * dur).unwrap_or_default();
        for (ax_lbl, col, val) in [("  Position.x", pk::AXIS_X, cur_p.x), ("  Position.y", pk::AXIS_Y, cur_p.y), ("  Position.z", pk::AXIS_Z, cur_p.z)] {
            build_subchannel_row(tree, wrap, state, ax_lbl, col, val, &pos_times, dur, frac, lane_w, hdr_w);
        }
    }

    let rot_times = visible_times(&tl.rotation_keys, tl.duration);
    build_track_row(tree, wrap, state, 1, "TlTrack_Rot", ic::ROTATE_3D, pk::INFO, "Rotation (Quat)", &rot_times, dur, frac, lane_w, hdr_w, true, None);

    let scl_times = visible_times(&tl.scale_keys, tl.duration);
    build_track_row(tree, wrap, state, 2, "TlTrack_Scl", ic::SCALING, pk::OK, "Scale (XYZ)", &scl_times, dur, frac, lane_w, hdr_w, false, None);
}

fn visible_times<T>(keys: &[(f32, T)], duration: f32) -> Vec<(usize, f32)> {
    keys.iter().enumerate().filter_map(|(i, (t, _))| crate::timeline_curves::key_visible(*t, duration).then_some((i, *t))).collect()
}

fn track_viewport(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32, height: f32) -> UiNodeId {
    let viewport = tree.spawn("TlDopesheetBody", WidgetKind::Panel,
        UiStyle { width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let scroll = state.tools.tl_scroll.min((height - h).max(0.0));
    let wrap = tree.spawn("TlDopesheetTracks", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 0.0, width: Some(w), height: Some(height), absolute_pos: Some([0.0, -scroll]), ..Default::default()
    });
    tree.add_child(viewport, wrap);
    if height > h {
        let thumb = tree.spawn("TlDopesheetScroll", WidgetKind::Panel, UiStyle {
            width: Some(4.0), height: Some(h * h / height), corner_radius: 2.0, fill_color: pk::MUTED,
            absolute_pos: Some([w - 5.0, scroll * h / height]), hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(viewport, thumb);
    }
    selection::draw(tree, viewport, state);
    tree.add_child(parent, viewport);
    wrap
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
    times: &[(usize, f32)],
    dur: f32,
    playhead_frac: f32,
    lane_w: f32,
    hdr_w: f32,
    zebra: bool,
    expanded: Option<bool>,
) {
    let row_h = 30.0f32;
    let row = kit::row(tree, id, row_h, 0.0, [0.0, 0.0]);
    tree.set_style(row, UiStyle { fill_color: if zebra { pk::ZEBRA } else { pk::EDITOR }, ..tree.get(row).unwrap().style });

    let hdr = kit::row(tree, format!("{id}::hdr"), row_h, 5.0, [8.0, 8.0]);
    tree.set_style(hdr, UiStyle { width: Some(hdr_w), fill_color: pk::SIDE, flex_shrink: 0.0, ..tree.get(hdr).unwrap().style });
    if let Some(exp) = expanded {
        let eb = kit::icon_btn(tree, state, "TlExpandPosBtn", if exp { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 18.0, 11.0, false, pk::MUTED);
        tree.add_child(hdr, eb);
    }
    if hdr_w >= 160.0 {
        let ic_n = kit::icon(tree, format!("{id}::ic"), glyph, 12.5, color);
        tree.add_child(hdr, ic_n);
    }
    let label = if hdr_w < 160.0 { label.split_whitespace().next().unwrap_or(label) } else { label };
    let lbl = kit::text_grow(tree, format!("{id}::lbl"), label, 11.5, pk::HI, FontKind::Sans);
    let cnt = kit::text(tree, format!("{id}::cnt"), &format!("{}k", times.len()), 10.0, pk::MUTED, FontKind::Mono, None);
    tree.add_child(hdr, lbl);
    if hdr_w >= 135.0 { tree.add_child(hdr, cnt); }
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
        let first = (times[0].1 / dur).clamp(0.0, 1.0);
        let last = (times[times.len() - 1].1 / dur).clamp(0.0, 1.0);
        let sx = first * lane_w;
        let sw = ((last - first) * lane_w).max(4.0);
        let span = tree.spawn(
            format!("{id}::span"),
            WidgetKind::Panel,
            UiStyle { width: Some(sw), height: Some(10.0), corner_radius: 3.0, fill_color: with_alpha(color, 0.20), border_width: 1.0, border_color: with_alpha(color, 0.45), absolute_pos: Some([sx, 10.0]), ..Default::default() },
        );
        tree.add_child(lane, span);
    }
    for &(k, kt) in times {
        let key_id = format!("TlKey_{track_idx}_{k}");
        let is_sel = crate::legacy_animation::selected_keys(state).iter().any(|key| Some(key.owner) == state.inspected_entity() && key.track == track_idx && key.index == k && key.time == kt);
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
    let line = tree.spawn(format!("{id}::ph"), WidgetKind::Panel, UiStyle { width: Some(1.5), height: Some(row_h), fill_color: pk::PINK, hit_test_transparent: true, absolute_pos: Some([px, 0.0]), ..Default::default() });
    tree.add_child(lane, line);
    tree.add_child(row, lane);
    tree.add_child(parent, row);
}

#[allow(clippy::too_many_arguments)]
fn build_subchannel_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, label: &str, color: [f32; 4], val: f32, times: &[(usize, f32)], dur: f32, frac: f32, lane_w: f32, hdr_w: f32) {
    let row_h = 21.0f32;
    let id = format!("TlSub_{label}");
    let row = kit::row(tree, &id, row_h, 0.0, [0.0, 0.0]);
    let hdr = kit::row(tree, format!("{id}::h"), row_h, 4.0, [18.0, 8.0]);
    tree.set_style(hdr, UiStyle { width: Some(hdr_w), fill_color: pk::TITLE, flex_shrink: 0.0, ..tree.get(hdr).unwrap().style });
    let channel = if hdr_w < 145.0 { label.split('.').next_back().unwrap_or(label) } else { label };
    let l = kit::text_grow(tree, format!("{id}::l"), channel, 10.5, color, FontKind::Mono);
    let v = kit::text(tree, format!("{id}::v"), &format!("{val:+.2}"), 10.5, pk::HI, FontKind::Mono, None);
    tree.add_child(hdr, l);
    tree.add_child(hdr, v);
    tree.add_child(row, hdr);
    let ssep = tree.spawn(format!("{id}::s"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
    let spad = kit::fixed(tree, format!("{id}::p"), 8.0, 1.0);
    tree.add_child(row, ssep);
    tree.add_child(row, spad);
    let lane = tree.spawn(format!("{id}::ln"), WidgetKind::Panel, UiStyle { width: Some(lane_w), height: Some(row_h), flex_shrink: 0.0, ..Default::default() });
    for &(k, kt) in times {
        let kx = ((kt / dur).clamp(0.0, 1.0) * lane_w - 3.0).clamp(0.0, (lane_w - 6.0).max(0.0));
        let selected = crate::legacy_animation::selected_keys(state).iter().any(|key| Some(key.owner) == state.inspected_entity() && key.track == 0 && key.index == k && key.time == kt);
        let d = tree.spawn(format!("TlKey_0_{k}::{}", label.trim()), WidgetKind::Panel, UiStyle { width: Some(6.0), height: Some(6.0), corner_radius: 3.0, fill_color: if selected { pk::WARN } else { color }, absolute_pos: Some([kx, 7.5]), ..Default::default() });
        tree.add_child(lane, d);
    }
    let px = (frac * lane_w).clamp(0.0, (lane_w - 2.0).max(0.0));
    let sph = tree.spawn(format!("{id}::ph"), WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(row_h), fill_color: with_alpha(pk::PINK, 0.7), hit_test_transparent: true, absolute_pos: Some([px, 0.0]), ..Default::default() });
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
