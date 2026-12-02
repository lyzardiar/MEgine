//! Independent animation preview, transport and phase probe.

use super::{GAP, ROW, Ui};
use crate::{theme_ext::pk};
use crate::inspector_panel::tile_inspector_actions::{Draft, preview::VIEW_ID};
use me_asset::{TileAnimationLoopMode, TileAnimationSampler};
use me_ui::{UiNodeId, UiStyle, WidgetKind};

const TRANSPORT_WIDTH: f32 = 5.0 * 28.0 + 4.0 * GAP;
const SEGMENTS: [[f32; 4]; 4] = [pk::PINK, pk::INFO, pk::OK, pk::WARN];

pub(super) fn build(ui: &mut Ui<'_>, parent: UiNodeId, d: &Draft, sampler: &TileAnimationSampler, missing: &[bool], base_ok: bool, width: f32) {
    let a = d.asset.animation.as_ref().unwrap();
    let p = &d.preview;
    let period = sampler.preview_period_ticks();
    let tick = p.tick(a, sampler);
    let sample = sampler.sample(u64::from(tick), p.probe[0], p.probe[1]);
    let frame = d.asset.sprite_reference(Some(sample.frame_index)).unwrap();
    let fallback = !a.enabled || missing[sample.frame_index];
    let key = if fallback { d.asset.sprite_key() } else { frame.sprite };
    let parent = ui.column(parent, "TileAnimPreviewBox", width, GAP);
    let label = format!("Preview · Frame #{}/{} (Slice #{}) · t={tick}/{period} (u={})", sample.frame_index, a.frames.len(), key.slice_id, sample.local_tick);
    if !ui.fold(parent, "Fold_TilePreview", "Preview", width) { return; }
    ui.wrap(parent, "TilePreviewReadout", &label, width, if a.enabled && fallback { pk::WARN } else { pk::TEXT });
    let stacked = ui.narrow;
    let content = if stacked { parent } else { ui.row(parent, "TileAnimPreviewBox::content", 166.0, 8.0) };
    let size = if stacked { 96.0 } else { 112.0 };
    let image = if stacked { centered(ui, content, "TileAnimPreviewBox::image", width, size, size) } else { content };
    p.draw_frame.set((!fallback).then_some(sample.frame_index));
    ui.add(image, "TileAnimPreviewBox::sprite", if base_ok { WidgetKind::ViewportSlot { view_id: VIEW_ID, title: String::new() } } else { WidgetKind::Panel }, UiStyle {
        width: Some(size), height: Some(size), flex_shrink: 0.0, corner_radius: 0.0, fill_color: if base_ok { pk::INPUT } else { pk::ERR }, ..Default::default()
    });
    let controls_width = if stacked { width } else { width - size - 8.0 };
    let controls = ui.column(content, "TileAnimPreviewBox::controls", controls_width, 4.0);
    let transport_width = if stacked { TRANSPORT_WIDTH } else { TRANSPORT_WIDTH.min(controls_width) };
    let button_width = (transport_width - 4.0 * GAP) / 5.0;
    let transport = centered(ui, controls, "TilePreviewTransport", controls_width, transport_width, ROW);
    let play = if p.playing(a, sampler) { "⏸" } else if p.finished(a, sampler) { "↻" } else { "▶" };
    for (id, label, disabled) in [
        ("TilePreviewFirstBtn", "⏮", false), ("TilePreviewPrevFrameBtn", "◀|", false), ("TilePreviewPlayBtn", play, !a.plays_at_runtime()),
        ("TilePreviewNextFrameBtn", "|▶", false), ("TilePreviewLastBtn", "⏭", false)
    ] {
        ui.button(transport, id, label, [button_width, 24.0], disabled, pk::LINE, true);
    }
    ui.slider(controls, "Slider_TilePreviewTick", tick.min(period - 1) as f32 / (period - 1).max(1) as f32, controls_width);
    timeline(ui, controls, sampler, missing, a.loop_mode == TileAnimationLoopMode::PingPong && period > 1, controls_width);
    let row = ui.row(controls, "TilePreviewProbe::pair", 42.0, GAP);
    let field_w = (controls_width - GAP) * 0.5;
    for (id, title) in [("TilePreviewProbeX", "Probe X"), ("TilePreviewProbeY", "Probe Y")] {
        let col = ui.column(row, &format!("{id}::column"), field_w, 2.0);
        ui.text(col, &format!("{id}::label"), title, field_w, pk::MUTED);
        ui.field(col, id, field_w);
    }
    ui.wrap(controls, "TilePreviewPhaseReadout", &format!("→ φ = {} · u = {} · Frame #{}", sample.phase_ticks, sample.local_tick, sample.frame_index), controls_width, pk::MUTED);
}

fn centered(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, width: f32, inner: f32, height: f32) -> UiNodeId {
    let inset = ((width - inner) * 0.5).max(0.0);
    let row = ui.row(parent, id, height, if inset == 0.0 { GAP } else { 0.0 });
    if inset == 0.0 { return row; }
    ui.add(row, &format!("{id}::inset"), WidgetKind::Panel, UiStyle { width: Some(inset), flex_shrink: 0.0, ..Default::default() });
    ui.row(row, &format!("{id}::controls"), height, GAP)
}

fn timeline(ui: &mut Ui<'_>, parent: UiNodeId, sampler: &TileAnimationSampler, missing: &[bool], ping: bool, width: f32) {
    let bar = ui.add(parent, "TilePreviewTimelineBar", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(4.0), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default()
    });
    let total = sampler.total_ticks();
    let scale = width / (if ping { total * 2 } else { total }) as f32;
    for (i, span) in sampler.prefix_ticks().windows(2).enumerate() {
        let color = if missing[i] { pk::WARN } else { SEGMENTS[i % SEGMENTS.len()] };
        for mirrored in 0..=usize::from(ping) {
            let start = if mirrored == 1 { 2 * total - span[1] } else { span[0] };
            ui.add(bar, &format!("TilePreviewTimelineBar::frame{i}_{mirrored}"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([start as f32 * scale, 0.0]), width: Some((span[1] - span[0]) as f32 * scale),
                height: Some(4.0), fill_color: color, corner_radius: 0.0, ..Default::default()
            });
        }
    }
    if ping {
        ui.add(bar, "TilePreviewTimelineBar::turn", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([width * 0.5, 0.0]), width: Some(1.0), height: Some(4.0), fill_color: pk::TEXT, corner_radius: 0.0, ..Default::default()
        });
    }
}
