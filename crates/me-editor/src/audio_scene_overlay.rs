//! Audio spatial guides drawn only under the editor Scene viewport.

use super::actions;
use crate::{kit, rect_tool_layout::stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::f32::consts::TAU;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if let Some(color) = drop_color(state, "scene_view") {
        let outline = tree.spawn("scene_view::audio_drop", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([1.0, 1.0]), width: Some((width - 2.0).max(0.0)), height: Some((height - 2.0).max(0.0)),
            border_color: color, border_width: 2.0, corner_radius: 0.0, overlay: true, ..Default::default()
        });
        tree.add_child(parent, outline);
    }
    if !state.show_gizmos || state.scene_is_2d { return; }
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let camera = state.build_scene_camera(width / height.max(1.0));
    let view_proj = camera.proj * camera.view;
    let project = |point: Vec3| -> Option<Vec2> {
        let clip = view_proj * point.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 { return None; }
        let ndc = clip.truncate() / clip.w;
        (ndc.z >= 0.0 && ndc.z <= 1.0).then_some(Vec2::new((1.0 + ndc.x) * width * 0.5, (1.0 - ndc.y) * height * 0.5))
    };
    let Some(entity) = state.selected.filter(|entity| !state.hidden_entities.contains(&entity.to_bits())) else { return };
    let (center, right) = actions::position(app, entity);
    if let Some(source) = actions::source(app, entity).filter(|source| source.spatial) {
        for (radius, color) in [(source.min, pk::IC_AUDIO), (source.max, pk::DIM)] {
            if !radius.is_finite() || radius <= 0.0 { continue; }
            for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)] {
                let sample = |i| {
                    let (sin, cos) = (i as f32 * TAU / 32.0).sin_cos();
                    project(center + (u * cos + v * sin) * radius)
                };
                for i in 0..32 {
                    if let (Some(a), Some(b)) = (sample(i), sample(i + 1)) {
                        stroke_segment(tree, parent, viewport, [a, b], color, 1.0, false);
                    }
                }
            }
        }
    }
    if app.world.get::<me_audio::AudioListener>(entity).is_some() && let Some(point) = project(center) && viewport.contains(point.x, point.y) {
        let icon = kit::icon(tree, "scene_view::audio_listener", ic::BELL, 14.0, pk::IC_AUDIO);
        tree.set_style(icon, UiStyle { absolute_pos: Some((point - Vec2::splat(9.0)).to_array()), overlay: true, ..tree.get(icon).unwrap().style });
        tree.add_child(parent, icon);
        if let Some(tip) = project(center + right) { stroke_segment(tree, parent, viewport, [point, tip], pk::IC_AUDIO, 1.0, false); }
    }
}

pub(crate) fn drop_color(state: &EditorState, id: &str) -> Option<[f32; 4]> {
    state.audio.drop_feedback.as_ref().filter(|(target, _)| target == id).map(|(_, valid)| if *valid { pk::OK } else { pk::ERR })
}
