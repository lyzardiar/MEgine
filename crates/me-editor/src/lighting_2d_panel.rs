//! The 2D lighting mixer in the Realtime Lights dock tab.

use crate::insp_widgets::{checkbox_box, component_header, section_body};
use crate::inspector_lighting_2d::{button, input, note};
use crate::kit;
use crate::lighting_2d_actions as actions;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_render::{Light2DKind, Lighting2DPreview, Lighting2DStats, SORTING_LAYERS_2D};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState) {
    let open = !state.canvas_fields_folded.contains("LightSec_2D");
    component_header(tree, state, parent, "LightSec_2D", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "2D Lighting", open, None);
    if !open { return; }
    let body = section_body(tree, "Light2dMixer");
    tree.add_child(parent, body);
    let mut lights: Vec<_> = actions::lights(&app.world).collect();
    lights.sort_by_key(|(e, _)| crate::canvas_ops::order_key(&app.world, *e));
    let active = lights.iter().filter(|(e, light)| actions::active(app, *e, light)).count();
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let scene_preview = preview(state);
    let scene_stats = state.lighting_stats.scene.filter(|stats| stats.preview == scene_preview);
    let scene_summary = if scene_preview.enabled() {
        preview_summary("Scene", scene_stats, false)
    } else {
        "Scene · 2D light preview off".into()
    };
    note(tree, body, "Light2dMixerStatsScene", &scene_summary, pk::IC_CANVAS);
    let game_summary = preview_summary("Game", state.lighting_stats.game, state.lighting_stats.multi_camera_game);
    note(tree, body, "Light2dMixerStatsGame", &game_summary, pk::IC_CANVAS);
    if state.scene_is_2d {
        let label = if scene_preview.enabled() { "Disable Scene 2D Lights" } else { "Enable Scene 2D Lights" };
        button(tree, state, body, "Btn_LightingScenePreview", label, scene_preview.enabled(), pk::IC_CANVAS, true);
    }
    let casters = app.world.archetypes().iter().flat_map(|a| a.entities()).filter(|e| app.world.get::<me_render::ShadowCaster2D>(e.id())
        .is_some_and(|caster| caster.enabled && EditorState::is_entity_active(app, e.id()) && crate::lighting_2d_geometry::caster_issue(state, &app.world, e.id(), caster).is_none())).count();
    let spot_count = lights.iter().filter(|(_, l)| l.kind == Light2DKind::Spot).count();
    let freeform_count = lights.iter().filter(|(_, l)| l.kind == Light2DKind::Freeform).count();
    let soft_count = lights.iter().filter(|(_, l)| l.kind != Light2DKind::Global && l.shadows_enabled && l.shadow_softness > 0.0).count();
    note(tree, body, "Light2dMixerCasterCount",
        &format!("Active: {active} / {} · Spot: {spot_count} · Freeform: {freeform_count} · Soft: {soft_count} · Casters: {casters}", lights.len()), pk::MUTED);
    for (entity, light) in lights {
        let bits = entity.to_bits();
        let row = kit::row(tree, format!("Light2dMixerRow_{bits}"), 24.0, 4.0, [4.0; 2]);
        let selected = state.selected == Some(entity);
        tree.set_style(row, UiStyle { fill_color: if selected { pk::SEL } else { pk::ZEBRA }, ..tree.get(row).unwrap().style });
        let checkbox = checkbox_box(tree, &format!("Chk_Lighting2dEnabled@{bits}"), light.enabled);
        tree.add_child(row, checkbox);
        let (glyph, color) = actions::light_icon(light.kind);
        let icon = kit::icon(tree, format!("Light2dMixerRow_{bits}::icon"), glyph, 13.0, color);
        tree.add_child(row, icon);
        let caption = app.world.get::<SceneName>(entity).map(|n| n.0.as_str()).unwrap_or("Light 2D");
        let name = kit::text_grow(tree, format!("Light2dMixerRow_{bits}::name"), caption, 11.0, pk::TEXT, FontKind::Sans);
        tree.add_child(row, name);
        if width >= 220.0 {
            let [r, g, b] = light.color.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
            let swatch = tree.spawn(format!("Light2dMixerRow_{bits}::color"), WidgetKind::Panel, UiStyle { width: Some(14.0), height: Some(12.0), fill_color: [r, g, b, 1.0], corner_radius: 2.0, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(row, swatch);
        }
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
        let mut detail = match light.kind {
            Light2DKind::Point => format!("Point · R {:.2}–{:.2} · H {:.2} · Layers: {layers}", light.inner_radius, light.outer_radius, light.height),
            Light2DKind::Spot => format!("Spot · R {:.2}–{:.2} · {:.0}°/{:.0}° · H {:.2} · Layers: {layers}", light.inner_radius, light.outer_radius, light.inner_angle_deg, light.outer_angle_deg, light.height),
            Light2DKind::Freeform => format!("Freeform · {} verts · Feather {:.2} · H {:.2} · Layers: {layers}", light.shape_vertices.len(), light.falloff_distance, light.height),
            Light2DKind::Global => if light.directional_global_normal().is_some() {
                format!("Global (Dir) · Layers: {layers}")
            } else {
                format!("Global · Layers: {layers}")
            },
        };
        if light.kind != Light2DKind::Global && light.shadows_enabled && light.shadow_softness > 0.0 {
            detail.push_str(&format!(" · Soft {:.2}", light.shadow_softness));
        }
        if !light.enabled { detail.push_str(" · Component disabled"); }
        else if !EditorState::is_entity_active(app, entity) { detail.push_str(" · Inactive in hierarchy"); }
        else if light.validate().is_err() { detail.push_str(" · Invalid settings"); }
        note(tree, body, &format!("Light2dMixerLayers_{bits}"), &detail, pk::MUTED);
    }
    button(tree, state, body, "Create_GlobalLight2D", "+ Global Light 2D", false, pk::IC_CANVAS, true);
    button(tree, state, body, "Create_PointLight2D", "+ Point Light 2D", false, pk::IC_LIGHT, true);
    button(tree, state, body, "Create_SpotLight2D", "+ Spot Light 2D", false, crate::theme_ext::hex(0xFBBF24), true);
    button(tree, state, body, "Create_FreeformLight2D", "+ Freeform Light 2D", false, crate::theme_ext::hex(0xA78BFA), true);
}

pub(crate) type Badges = [Option<(&'static str, [f32; 4], bool)>; 2];

pub(crate) fn hierarchy_badges(app: &App, state: &EditorState, entity: me_ecs::Entity, active: bool) -> Badges {
    let light = app.world.get::<me_render::Light2D>(entity).map(|light| {
        let invalid = light.validate().is_err();
        let label = if invalid {
            "! Light2D"
        } else {
            match light.kind {
                Light2DKind::Global => "2D Global",
                Light2DKind::Point => "2D Point",
                Light2DKind::Spot => "2D Spot",
                Light2DKind::Freeform => "2D Freeform",
            }
        };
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
        "Btn_SceneToggle2dLighting" | "Btn_LightingScenePreview" => {
            format!("Scene 2D lights {} · Game is independent", if preview(state).enabled() { "on" } else { "off" })
        }
        row if row.starts_with("Chk_Lighting2dEnabled@") => "Enable light component in Scene and Game".into(),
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
        popup: true, hit_test_transparent: true, width: Some(w), height: Some(22.0), padding: 4.0, fill_color: pk::POPOVER,
        text_color: pk::HI, border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 3.0, ..Default::default()
    });
    tree.add_child(root, tip);
    true
}

pub(crate) fn preview(state: &EditorState) -> Lighting2DPreview {
    Lighting2DPreview::Scene { enabled: !state.scene_is_2d || state.scene_lighting_2d }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PreviewStats {
    pub(crate) scene: Option<Lighting2DStats>,
    pub(crate) game: Option<Lighting2DStats>,
    pub(crate) multi_camera_game: bool,
}

impl PreviewStats {
    pub(crate) fn record(&mut self, view: u32, has_game_camera: bool, stats: Lighting2DStats) {
        match view {
            0 => self.scene = Some(stats),
            2 if has_game_camera => self.game = Some(stats),
            _ => {}
        }
    }
}

pub(crate) fn preview_summary(view: &str, stats: Option<Lighting2DStats>, multi_camera: bool) -> String {
    let Some(stats) = stats else { return format!("{view} · Preview stats unavailable") };
    let lights = stats.active_lights;
    if stats.zero_light_passthrough() {
        return format!("{view} · Zero-light passthrough");
    }
    let slices = stats.lightmap_slices;
    if multi_camera {
        // A light may be counted once per camera. The aggregate stride is the maximum, so it
        // cannot recover the actual allocation when members use different map formats.
        return format!("{view} · Camera totals · Active lights: {lights} · LightMap classes: {slices}");
    }
    match stats.lightmap_stride {
        1 => format!("{view} · Active lights: {lights} · 1×Flat · {slices} layer(s)"),
        4 => format!("{view} · Active lights: {lights} · 4×MRT Directional · {} layer(s)", slices * 4),
        _ => format!("{view} · Active lights: {lights} · No light map"),
    }
}
