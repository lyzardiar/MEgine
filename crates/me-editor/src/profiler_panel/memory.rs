//! Live memory counters from the renderer and audio engine.

use crate::{gpu_profiler_ui::View, kit, theme_ext::pk};
use me_app::App;
use me_render::{SceneRenderer, sprite_assets::SpriteMemoryStats};
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const HEADER_H: f32 = 24.0;
const ROW_H: f32 = 22.0;
const NO_SAMPLE: &str = "No sample";

#[derive(Clone, Copy, Default)]
pub(crate) struct Sample {
    pub(crate) mesh_bytes: u64,
    pub(crate) sprite: SpriteMemoryStats,
    pub(crate) render_textures: (u64, usize, usize),
    pub(crate) audio: Option<me_audio::AudioStats>,
    pub(crate) assets: Option<me_asset::AssetServerStats>,
}

pub(crate) fn sample_visible(state: &mut crate::state::EditorState, app: &App, renderer: &SceneRenderer) {
    if state.tools.gpu_profiler.memory_tab && crate::dock_host::panel_visible(state, "profiler") {
        state.tools.gpu_profiler.memory_sample = Some(Sample {
            mesh_bytes: renderer.all_meshes().iter().map(|mesh| mesh.vram_bytes).sum(),
            sprite: renderer.sprite_memory_stats(),
            render_textures: renderer.render_texture_pool_memory(),
            audio: app.world.get_non_send::<me_audio::AudioEngine>().map(me_audio::AudioEngine::stats),
            assets: crate::state::audio::production::residency_stats(app),
        });
    }
}

pub(super) fn bytes(value: u64) -> String {
    for (size, unit) in [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")] {
        if value >= size { return format!("{:.2} {unit}", value as f64 / size as f64); }
    }
    format!("{value} B")
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, view: &View, width: f32, height: f32) {
    let body = tree.spawn("ProfMemoryBody", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(parent, body);
    let sample = view.memory_sample;
    let audio = sample.and_then(|sample| sample.audio);
    let assets = sample.and_then(|sample| sample.assets);
    let measured = |value: Option<u64>| value.map_or_else(|| NO_SAMPLE.into(), bytes);
    let count = |value: Option<usize>| value.map_or_else(|| NO_SAMPLE.into(), |value| value.to_string());
    let rows = [
        ("Mesh", "Tracked mesh VRAM", measured(sample.map(|sample| sample.mesh_bytes))),
        ("SpriteBytes", "Sprite known payload", measured(sample.map(|sample| sample.sprite.known_payload_bytes))),
        ("SpriteSlots", "Sprite resident slots", count(sample.map(|sample| sample.sprite.resident_slots))),
        ("SpriteUnknown", "Sprite slots of unknown size", count(sample.map(|sample| sample.sprite.unknown_payload_slots))),
        ("RtBytes", "RenderTexture backing (est.)", measured(sample.map(|sample| sample.render_textures.0))),
        ("RtActive", "RenderTexture active targets", count(sample.map(|sample| sample.render_textures.1))),
        ("RtReserved", "RenderTexture reserved slots", count(sample.map(|sample| sample.render_textures.2))),
        ("AudioPcm", "Audio PCM cache", measured(audio.map(|stats| stats.cached_bytes as u64))),
        ("AudioCompressed", "Audio compressed cache", measured(audio.map(|stats| stats.compressed_cached_bytes as u64))),
        ("AudioRing", "Audio stream rings", measured(audio.map(|stats| stats.stream_ring_allocated_bytes as u64))),
        ("AudioReserved", "Audio stream pool reserve", measured(audio.map(|stats| stats.stream_pool_reserved_bytes as u64))),
        ("AssetSlots", "Audio asset slots", count(assets.map(|stats| stats.resident_slots))),
        ("AssetLeases", "Audio asset leases", count(assets.map(|stats| stats.live_leases))),
        ("AssetServer", "Audio metadata payload", measured(assets.map(|stats| stats.resident_payload_bytes as u64))),
    ];
    let visible = ((height - HEADER_H) / ROW_H).floor().max(0.0) as usize;
    let limit = rows.len().saturating_sub(visible);
    view.memory_limit.set(limit);
    let first = view.memory_scroll.min(limit);
    let header = kit::row(tree, "ProfMemoryHeader", HEADER_H, 8.0, [8.0, 8.0]);
    tree.set_style(header, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(header).unwrap().style });
    tree.add_child(body, header);
    let title = kit::text_grow(tree, "ProfMemoryTitle", "Live memory", 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(header, title);
    if visible > 0 && limit > 0 {
        let range = format!("{}–{} / {}", first + 1, (first + visible).min(rows.len()), rows.len());
        let index = kit::text(tree, "ProfMemoryRange", &range, 10.0, pk::MUTED, FontKind::Mono, Some(86.0));
        tree.set_style(index, UiStyle { text_align: TextAlign::Right, ..tree.get(index).unwrap().style });
        tree.add_child(header, index);
    }
    let value_w = (width * 0.32).clamp(48.0, 126.0);
    for (index, (id, label, value)) in rows.into_iter().enumerate().skip(first).take(visible) {
        let row = kit::row(tree, format!("ProfMemory::{id}"), ROW_H, 8.0, [8.0, 8.0]);
        tree.set_style(row, UiStyle { fill_color: if index % 2 == 0 { pk::EDITOR } else { pk::SUB_BAR }, ..tree.get(row).unwrap().style });
        tree.add_child(body, row);
        let name = kit::text_grow(tree, format!("ProfMemory::{id}::label"), label, 11.0, pk::TEXT, FontKind::Sans);
        tree.add_child(row, name);
        let metric = kit::text(tree, format!("ProfMemory::{id}::value"), &value, 11.0, if value == NO_SAMPLE { pk::MUTED } else { pk::TEXT }, FontKind::Mono, Some(value_w));
        tree.set_style(metric, UiStyle { text_align: TextAlign::Right, ellipsis: true, ..tree.get(metric).unwrap().style });
        tree.add_child(row, metric);
    }
}
