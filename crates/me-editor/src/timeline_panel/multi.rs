//! Read-only transform lanes. The ruler and transport operate on seconds across all enabled players.
use super::*;

const ROW: f32 = 38.0;

#[allow(clippy::too_many_arguments)]
pub(super) fn build(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, p: &preview::Preview, dur: f32, frac: f32, w: f32, h: f32) {
    let tracks: Vec<_> = p.tracks(app).collect();
    let enabled_count = tracks.iter().filter(|(_, enabled, _)| *enabled).count();
    let height = (h - BAR_H - 26.0 - 24.0).max(ROW);
    let content = ROW * tracks.len() as f32;
    let wrap = track_viewport(tree, root, state, w, height, content);
    let scroll = state.tools.tl_scroll.min((content - height).max(0.0));
    let header = header_width(w);
    let width = (w - header - 17.0).max(24.0);
    for (i, (e, enabled, tl)) in tracks.iter().copied().enumerate() {
        let top = i as f32 * ROW;
        if top + ROW <= scroll || top >= scroll + height { continue; }
        let id = format!("TlMultiTrack_{}", e.to_bits());
        let row = kit::row(tree, format!("{id}::row"), ROW, 0.0, [0.0, 0.0]);
        tree.set_style(row, UiStyle { width: Some(w), absolute_pos: Some([0.0, top]), fill_color: if i % 2 == 0 { pk::EDITOR } else { pk::ZEBRA }, ..tree.get(row).unwrap().style });
        let head = kit::row(tree, format!("{id}::head"), ROW, 4.0, [6.0, 6.0]);
        tree.set_style(head, UiStyle { width: Some(header), flex_shrink: 0.0, fill_color: pk::SIDE, ..tree.get(head).unwrap().style });
        let toggle = if e == p.owner {
            kit::icon(tree, format!("{id}::primary"), ic::ACTIVITY, 16.0, pk::PINK)
        } else {
            kit::icon_btn(tree, state, &id, if enabled { ic::CHECK } else { ic::SQUARE }, 20.0, 13.0, enabled, if enabled { pk::INFO } else { pk::MUTED })
        };
        tree.add_child(head, toggle);
        let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
        let label = kit::text_grow(tree, format!("{id}::name"), &name, 11.5, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans);
        tree.add_child(head, label);
        if header >= 160.0 {
            let time = kit::text(tree, format!("{id}::time"), &format!("{:.2}s", tl.duration), 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(head, time);
        }
        tree.add_child(row, head);
        let gap = kit::fixed(tree, format!("{id}::pad"), 9.0, 1.0);
        tree.add_child(row, gap);
        let lane = tree.spawn(format!("{id}::lane"), WidgetKind::Panel, UiStyle { width: Some(width), height: Some(ROW), flex_shrink: 0.0, ..Default::default() });
        let end = width * (tl.duration / dur).min(1.0);
        let span = tree.spawn(format!("{id}::span"), WidgetKind::Panel, UiStyle {
            width: Some(end), height: Some(30.0), absolute_pos: Some([0.0, 4.0]), corner_radius: 3.0,
            fill_color: with_alpha(pk::INFO, if enabled { 0.12 } else { 0.03 }), ..Default::default()
        });
        tree.add_child(lane, span);
        let position = tl.translation_keys.iter().map(|k| (k.0, 7.0, pk::PINK));
        let rotation = tl.rotation_keys.iter().map(|k| (k.0, 16.0, pk::INFO));
        let scale = tl.scale_keys.iter().map(|k| (k.0, 25.0, pk::OK));
        for (k, (t, y, color)) in position.chain(rotation).chain(scale).enumerate() {
            if !crate::timeline_curves::key_visible(t, tl.duration.min(dur)) { continue; }
            let x = (t / dur * width - 2.5).clamp(0.0, width - 5.0);
            let key = tree.spawn(format!("{id}::key{k}"), WidgetKind::Panel, UiStyle {
                width: Some(5.0), height: Some(6.0), corner_radius: 1.5, absolute_pos: Some([x, y]),
                fill_color: if enabled { color } else { pk::MUTED }, ..Default::default()
            });
            tree.add_child(lane, key);
        }
        let line = tree.spawn(format!("{id}::ph"), WidgetKind::Panel, UiStyle {
            width: Some(1.5), height: Some(ROW), fill_color: pk::PINK, absolute_pos: Some([(frac * width).min(width - 2.0), 0.0]), ..Default::default()
        });
        tree.add_child(lane, line);
        tree.add_child(row, lane);
        tree.add_child(wrap, row);
    }
    let foot = kit::row(tree, "TimelineFoot", 24.0, 10.0, [8.0, 8.0]);
    let count = kit::text(tree, "TlMultiCount", &format!("{enabled_count}/{} objects", tracks.len()), 11.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(foot, count);
    if w >= 510.0 {
        for (label, color) in [("Position", pk::PINK), ("Rotation", pk::INFO), ("Scale", pk::OK)] {
            let key = kit::text(tree, format!("TlMultiLegend::{label}"), label, 10.5, color, FontKind::Sans, None);
            tree.add_child(foot, key);
        }
    }
    let hint = if tracks.len() == 1 { "Add a Timeline Player to another object" } else { "Stop to return to editing" };
    let note = kit::text_grow(tree, "TlMultiHint", hint, 10.5, pk::MUTED, FontKind::Sans);
    tree.add_child(foot, note);
    tree.add_child(root, foot);
}
