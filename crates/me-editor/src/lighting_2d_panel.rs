//! The 2D lighting mixer in the Realtime Lights dock tab.

use crate::insp_widgets::{checkbox_box, component_header, section_body};
use crate::inspector_lighting_2d::{button, input, note};
use crate::kit;
use crate::lighting_2d_actions as actions;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_render::{Light2DKind, SORTING_LAYERS_2D};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState) {
    let open = !state.canvas_fields_folded.contains("LightSec_2D");
    component_header(tree, state, parent, "LightSec_2D", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "2D Lights & Shadow Summary", open, None);
    if !open { return; }
    let body = section_body(tree, "Light2dMixer");
    tree.add_child(parent, body);
    let mut lights: Vec<_> = actions::lights(&app.world).collect();
    lights.sort_by_key(|(e, _)| crate::canvas_ops::order_key(&app.world, *e));
    let active = lights.iter().filter(|(e, light)| actions::active(app, *e, light)).count();
    let summary = match state.lighting_stats {
        Some(stats) => {
            let mode = if stats.lightmap_stride == 4 { "4×MRT Directional" } else { "1×Flat" };
            let slices = stats.lightmap_slices * stats.lightmap_stride as usize;
            let suffix = if stats.zero_light_passthrough() { " · Passthrough" } else { "" };
            format!("Active 2D Lights: {} · LightMap: {mode} ({slices} slices){suffix}", stats.active_lights)
        }
        None => format!("Active 2D Lights: {active} · LightMap: —"),
    };
    note(tree, body, "Light2dMixerStats", &summary, pk::IC_CANVAS);
    let casters = app.world.archetypes().iter().flat_map(|a| a.entities()).filter(|e| app.world.get::<me_render::ShadowCaster2D>(e.id())
        .is_some_and(|caster| caster.enabled && EditorState::is_entity_active(app, e.id()) && crate::lighting_2d_geometry::caster_issue(state, &app.world, e.id(), caster).is_none())).count();
    note(tree, body, "Light2dMixerCasterCount", &format!("Active Shadow Casters: {casters}"), pk::MUTED);
    for (entity, light) in lights {
        let bits = entity.to_bits();
        let row = kit::row(tree, format!("Light2dMixerRow_{bits}"), 24.0, 4.0, [4.0; 2]);
        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..tree.get(row).unwrap().style });
        let checkbox = checkbox_box(tree, &format!("Chk_Lighting2dEnabled@{bits}"), light.enabled);
        tree.add_child(row, checkbox);
        let (glyph, color) = actions::light_icon(light.kind);
        let icon = kit::icon(tree, format!("Light2dMixerRow_{bits}::icon"), glyph, 13.0, color);
        tree.add_child(row, icon);
        let caption = app.world.get::<SceneName>(entity).map(|n| n.0.as_str()).unwrap_or("Light 2D");
        let name = kit::text_grow(tree, format!("Light2dMixerRow_{bits}::name"), caption, 11.0, pk::TEXT, FontKind::Sans);
        tree.add_child(row, name);
        let [r, g, b] = light.color.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
        let swatch = tree.spawn(format!("Light2dMixerRow_{bits}::color"), WidgetKind::Panel, UiStyle { width: Some(14.0), height: Some(12.0), fill_color: [r, g, b, 1.0], corner_radius: 2.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(row, swatch);
        let value = kit::fixed(tree, format!("Light2dMixerValue_{bits}"), 46.0, 24.0);
        tree.set_style(value, UiStyle { direction: me_ui::FlexDir::Row, ..tree.get(value).unwrap().style });
        tree.add_child(row, value);
        input(tree, state, value, &format!("Lighting2dIntensity@{bits}"), &crate::insp_widgets::fmt_num(light.intensity));
        let select = kit::text_btn(tree, state, &format!("Btn_Lighting2dSelect@{bits}"), None, "Select", false, 22.0, false, state.selected == Some(entity), pk::HI);
        tree.add_child(row, select);
        tree.add_child(body, row);
        let mask = light.target_sorting_layers.bits();
        let layers = match mask {
            0 => "None".into(),
            31 => "All".into(),
            _ => SORTING_LAYERS_2D.iter().enumerate().filter_map(|(i, (name, _))| (mask & (1 << i) != 0).then_some(*name)).collect::<Vec<_>>().join(", "),
        };
        let detail = if light.kind == Light2DKind::Point { format!("Point · R {:.2}–{:.2} · H {:.2} · Layers: {layers}", light.inner_radius, light.outer_radius, light.height) }
            else { format!("Global · Layers: {layers}") };
        note(tree, body, &format!("Light2dMixerLayers_{bits}"), &detail, pk::MUTED);
    }
    button(tree, state, body, "Create_GlobalLight2D", "+ Global Light 2D", false, pk::IC_CANVAS, true);
    button(tree, state, body, "Create_PointLight2D", "+ Point Light 2D", false, pk::IC_LIGHT, true);
}

pub(crate) type Badges = [Option<(&'static str, [f32; 4], bool)>; 2];

pub(crate) fn hierarchy_badges(app: &App, state: &EditorState, entity: me_ecs::Entity, active: bool) -> Badges {
    let light = app.world.get::<me_render::Light2D>(entity).map(|light| {
        let invalid = light.validate().is_err();
        let label = if invalid { "! Light2D" } else if light.kind == Light2DKind::Global { "2D Global" } else { "2D Point" };
        let mut color = if invalid { pk::ERR } else { actions::light_icon(light.kind).1 };
        if !active || !light.enabled { color[3] *= 0.48; }
        (label, color, invalid)
    });
    let caster = app.world.get::<me_render::ShadowCaster2D>(entity).map(|caster| {
        let invalid = crate::lighting_2d_geometry::caster_issue(state, &app.world, entity, caster).is_some();
        let mut color = if invalid { pk::ERR } else { pk::TEXT };
        if !active || !caster.enabled { color[3] *= 0.48; }
        (if invalid { "! Shadow2D" } else { "Shadow2D" }, color, invalid)
    });
    [light, caster]
}

pub(crate) fn draw_hierarchy_badges(tree: &mut UiTree, parent: UiNodeId, id: &str, badges: &Badges) {
    for (index, &(label, color, invalid)) in badges.iter().flatten().enumerate() {
        let w = kit::measure(label, 10.0, FontKind::Mono) + 9.0;
        let node = kit::text(tree, format!("{id}::lighting_badge_{index}"), label, 10.0, color, FontKind::Mono, Some(w));
        tree.set_style(node, UiStyle { height: Some(18.0), pad: Some([4.0, 0.0, 4.0, 0.0]), corner_radius: 3.0, border_width: 1.0,
            border_color: [color[0], color[1], color[2], color[3] * if invalid { 1.0 } else { 0.50 }],
            fill_color: [color[0] * 0.22, color[1] * 0.22, color[2] * 0.22, color[3]], ..tree.get(node).unwrap().style });
        tree.add_child(parent, node);
    }
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, width: f32, height: f32) -> bool {
    let text = match state.hovered.as_str() {
        "Btn_SceneToggle2dLighting" => format!("2D Light: {} · Scene preview", if state.scene_lighting_2d { "ON" } else { "OFF" }),
        "GamePixelPerfectStatus" => {
            let Some([w, h]) = state.lighting_game_tooltip.get() else { return false };
            format!("LightMap2D locked to {w}×{h} reference grid")
        }
        row => {
            let Some(entity) = row.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()).and_then(me_ecs::Entity::try_from_bits) else { return false };
            let light = app.world.get::<me_render::Light2D>(entity).and_then(|light| light.validate().err()).map(|issue| format!("Light 2D: {issue}"));
            let caster = app.world.get::<me_render::ShadowCaster2D>(entity).and_then(|caster| crate::lighting_2d_geometry::caster_issue(state, &app.world, entity, caster)).map(|reason| format!("Shadow Caster 2D: {reason}"));
            let issues = [light, caster].into_iter().flatten().collect::<Vec<_>>();
            if issues.is_empty() { return false; }
            issues.join(" · ")
        }
    };
    let Some(rect) = crate::workspace::find_rect(tree, &state.hovered) else { return false };
    let w = (kit::measure(&text, 11.0, FontKind::Sans) + 16.0).min(width);
    let tip = tree.spawn("Lighting2dTooltip::text", WidgetKind::Label { text, font_size: 11.0 }, UiStyle {
        absolute_pos: Some([rect.x.clamp(0.0, (width - w - 4.0).max(0.0)), (rect.y + rect.height + 5.0).min(height - 23.0)]),
        popup: true, width: Some(w), height: Some(22.0), padding: 4.0, fill_color: pk::POPOVER,
        text_color: pk::HI, border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 3.0, ..Default::default()
    });
    tree.add_child(root, tip);
    true
}

pub(crate) fn preview(state: &EditorState) -> me_render::Lighting2DPreview {
    me_render::Lighting2DPreview::Scene { enabled: !state.scene_is_2d || state.scene_lighting_2d }
}

pub(crate) fn report_stats(out: &mut Option<me_render::Lighting2DStats>, view: u32, scene: &me_render::ExtractedScene, stats: me_render::Lighting2DStats) {
    if view == 2 && scene.active_camera.is_some() || view == 0 && out.is_none() { *out = Some(stats); }
}
