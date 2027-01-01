//! Unity-aligned 3-Tab Lighting Window (`Environment | Realtime Lights | Post-Processing`):
//! - `Environment`: Sky/Clear Color, Ambient Multiplier, Exponential Fog (Toggle + Color + Density), & Scene Shading Grid
//! - `Realtime Lights`: Sun Source (`DirectionalLight` Color, Intensity, Shadows, Elevation/Azimuth) + directional, point, and spot light lists
//! - `Post-Processing`: Sky IBL Reflections, Dual-Kawase HDR Bloom, Screen-Space Ambient Occlusion (SSAO), & AgX Exposure EV.

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::state::{quat_to_euler_deg, EditorState};
use crate::theme_ext::pk;
use crate::tool_state::LightingTab;
use me_app::App;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{Camera3D, DebugViewMode, DirectionalLight, ExtractedScene, PointLight, SpotLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) mod probe;
pub(crate) mod lightmap_gi;
pub(crate) mod wave9;
#[path = "lighting_postfx_grading.rs"]
pub mod postfx_grading;

pub fn find_sun_entity(app: &App) -> Option<Entity> {
    let sun = me_render::AuthoritativeScene::get(&app.world).dir_light?.source?;
    (app.world.get::<DirectionalLight>(sun).is_some() && EditorState::is_entity_active(app, sun)).then_some(sun)
}

pub fn find_main_camera(app: &App) -> Option<Entity> {
    let screen = app.world.get_resource::<crate::game_input::GameScreenPlan>()
        .and_then(|screen| screen.0.as_deref());
    let valid = |entity: Entity| {
        app.world.get::<Camera3D>(entity).is_some_and(|camera| camera.active)
        && app.world.get::<WorldTransform>(entity).is_some()
        && app.world.get::<me_render::VirtualCamera2D>(entity).is_none_or(|rig| !rig.enabled)
        && app.world.get::<me_render::CameraTargetTexture>(entity).is_none()
        && app.world.get_resource::<me_render::ScreenCameraTargets2D>()
            .is_none_or(|targets| targets.target(entity) == me_render::ScreenCameraTarget2D::Screen)
        && EditorState::is_entity_active(app, entity)
    };
    if let Some(screen) = screen {
        let planned = screen.plan.members().first()?.entity()?;
        if valid(planned) { return Some(planned); }
        // A transaction can leave the previous Game plan alive for one frame
        // after its camera is removed, disabled or redirected to a texture.
    } else if let Some(entity) = crate::game_input::camera::eligible_selection(app).filter(|&entity| valid(entity)) {
        return Some(entity);
    }
    app.world.get_resource::<ExtractedScene>()?.active_camera.filter(|entity| valid(*entity))
}

#[cfg(test)]
#[path = "lighting_panel/tests.rs"]
mod tests;

pub fn build_lighting_panel(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn(
        "LightingBody",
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

    // Unity 3-Tab Header (`Environment | Realtime Lights | Post-FX`)
    let tabs = kit::row(tree, "LightingSubTabs", 30.0, 4.0, [8.0, 8.0]);
    tree.set_style(tabs, UiStyle { fill_color: pk::TITLE, ..tree.get(tabs).unwrap().style });
    let compact = w < 330.0;
    for (id, full, short, lt) in [
        ("LightTab_Env", "Environment", "Env", LightingTab::Environment),
        ("LightTab_Real", "Realtime Lights", "Lights", LightingTab::RealtimeLights),
        ("LightTab_Post", "Post-Processing", "Post FX", LightingTab::PostProcessing),
    ] {
        let lbl = if compact { short } else { full };
        let act = state.tools.light_tab == lt;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 22.0, true, act, if act { pk::PINK } else { pk::MUTED });
        let style = tree.get(b).unwrap().style;
        tree.set_style(b, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(tabs, b);
    }
    tree.add_child(body, tabs);
    let tl = kit::hline(tree, "LightingSubTabs::l");
    tree.add_child(body, tl);

    let scroll_h = (h - 31.0).max(0.0);
    let scroll_box = tree.spawn(
        "LightingScroll",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(scroll_h),
            gap: 0.0,
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let content = tree.spawn(
        "LightingContent",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            gap: 0.0,
            corner_radius: 0.0,
            absolute_pos: Some([0.0, -state.tools.light_scroll.get()]),
            ..Default::default()
        },
    );
    tree.add_child(scroll_box, content);
    match state.tools.light_tab {
        LightingTab::Environment => build_env_tab(tree, content, app, state),
        LightingTab::RealtimeLights => build_realtime_lights_tab(tree, content, app, state),
        LightingTab::PostProcessing => {
            crate::preview_lighting::build_controls(tree, content, state);
            crate::urp_settings::build_urp_lighting_postfx_sections(tree, content, app, state);
            postfx_grading::build_color_grading_and_vignette_sections(tree, content, app, state);
        }
    }
    tree.add_child(body, scroll_box);
    body
}

pub(crate) fn clamp_scroll(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(view) = crate::workspace::find_rect(tree, "LightingScroll") else { return false };
    let Some((id, height, style)) = tree.iter().find(|(_, node)| node.name == "LightingContent")
        .map(|(id, node)| (id, node.computed_rect.height, node.style)) else { return false };
    let max = (height - view.height).max(0.0);
    state.tools.light_scroll_max.set(max);
    let previous = state.tools.light_scroll.get();
    let scroll = previous.clamp(0.0, max);
    if scroll == previous { return false; }
    state.tools.light_scroll.set(scroll);
    tree.set_style(id, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    true
}

fn build_env_tab(tree: &mut UiTree, body: UiNodeId, app: &App, state: &EditorState) {
    let open_env = !state.tools.light_folded.contains("LightSec_Env");
    component_header(tree, state, body, "LightSec_Env", Some((ic::GLOBE, pk::INFO)), "Sky & Ambient Lighting", open_env, None);
    if open_env {
    let env = section_body(tree, "LightEnvBody");
    let r = prop_row(tree, env, "SkyColorRow", "Game Clear");
    if let Some(camera) = find_main_camera(app)
        && let Some(component) = app.world.get::<Camera3D>(camera)
    {
        let swatch = color_swatch_btn(tree, state, "OpenColor_Sky", component.clear_color);
        tree.add_child(r, swatch);
    } else {
        let missing = kit::text_grow(tree, "SkyColorUnavailable", "No active screen camera", 11.0, pk::MUTED, FontKind::Sans);
        tree.add_child(r, missing);
    }
    crate::preview_lighting::build_controls(tree, env, state);
    slider_row(tree, env, "Slider_LightAmbient", "Ambient Mult", state.tools.ambient_intensity, 0.0, 3.0);

    let mode = app.world.resource::<ExtractedScene>().debug_mode;
    let mhdr = kit::text(tree, "LightEnv::mhdr", "Scene Shading Mode", 11.0, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(env, mhdr);
    for (ri, pair) in [
        [
            ("ViewMode_Lit", "Shaded", DebugViewMode::Lit),
            ("ViewMode_ShadedWire", "Shaded Wire", DebugViewMode::ShadedWireframe),
            ("ViewMode_Wireframe", "Wireframe", DebugViewMode::Wireframe),
        ],
        [
            ("ViewMode_Normal", "Normals", DebugViewMode::Normal),
            ("ViewMode_Albedo", "Albedo", DebugViewMode::Albedo),
            ("ViewMode_Overdraw", "Overdraw", DebugViewMode::Overdraw),
        ],
    ]
    .iter()
    .enumerate()
    {
        let mr = kit::row(tree, format!("LightShadeRow_{ri}"), 24.0, 4.0, [0.0, 0.0]);
        for &(id, lbl, dm) in pair {
            let active = mode == dm;
            let b = tree.spawn(
                id,
                WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
                UiStyle {
                    flex_grow: 1.0,
                    width: Some(0.0),
                    height: Some(22.0),
                    corner_radius: 4.0,
                    border_width: 1.0,
                    border_color: if active { pk::PINK } else { pk::INPUT_BORDER },
                    fill_color: if active { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::INPUT },
                    text_color: if active { pk::PINK } else { pk::TEXT },
                    font_size: 10.5,
                    ..Default::default()
                },
            );
            tree.add_child(mr, b);
        }
        tree.add_child(env, mr);
    }
    tree.add_child(body, env);
    }

    let open_fog = !state.tools.light_folded.contains("LightSec_Fog");
    component_header(tree, state, body, "LightSec_Fog", Some((ic::SPARKLES, pk::TEXT)), "Fog Preview", open_fog, None);
    if open_fog {
        let fog = section_body(tree, "LightFogBody");
        checkbox_row(tree, fog, "LightFogToggle", "Fog Enabled", state.tools.fog_enabled);
        let fr = prop_row(tree, fog, "FogColorRow", "Fog Color");
        let fsw = color_swatch_btn(tree, state, "OpenColor_Fog", state.tools.fog_color);
        tree.add_child(fr, fsw);
        slider_row(tree, fog, "Slider_FogDensity", "Fog Density", state.tools.fog_density, 0.0, 0.15);
        tree.add_child(body, fog);
    }
    build_wave8_env_sections(tree, body, state);
    wave9::build_sections(tree, body, state);
    probe::build(tree, body, state);
    lightmap_gi::build(tree, body, state);
}

fn build_wave8_env_sections(tree: &mut UiTree, body: UiNodeId, state: &EditorState) {
    let sky = state.tools.procedural_sky;
    let open_sky = !state.tools.light_folded.contains("LightSec_ProceduralSky");
    component_header(tree, state, body, "LightSec_ProceduralSky", Some((ic::SUN, pk::IC_LIGHT)), "Procedural Sky", open_sky, None);
    if open_sky {
        let sec = section_body(tree, "LightProceduralSkyBody");
        checkbox_row(tree, sec, "LightSkyEnabledToggle", "Procedural Sky Enabled", sky.enabled);
        slider_row(tree, sec, "Slider_SkyRayleigh", "Rayleigh", sky.rayleigh_strength, 0.0, 4.0);
        slider_row(tree, sec, "Slider_SkyMie", "Mie", sky.mie_strength, 0.0, 4.0);
        slider_row(tree, sec, "Slider_SkyAnisotropy", "Mie Anisotropy", sky.mie_anisotropy, 0.0, 0.99);
        slider_row(tree, sec, "Slider_SkySunSize", "Sun Disc Size", sky.sun_disc_size_deg, 0.05, 10.0);
        slider_row(tree, sec, "Slider_SkySunIntensity", "Sun Disc Intensity", sky.sun_disc_intensity, 0.0, 50.0);
        slider_row(tree, sec, "Slider_SkyExposure", "Sky Exposure", sky.exposure, 0.0, 4.0);
        for (prefix, label, color) in [
            ("Zenith", "Zenith", sky.zenith_color),
            ("Horizon", "Horizon", sky.horizon_color),
            ("Ground", "Ground", sky.ground_color),
        ] {
            for (ch, val) in ["R", "G", "B"].into_iter().zip(color) {
                slider_row(tree, sec, &format!("Slider_Sky{prefix}{ch}"), &format!("{label} {ch}"), val, 0.0, 2.0);
            }
        }
        tree.add_child(body, sec);
    }

    let wind = state.tools.foliage_wind;
    let open_wind = !state.tools.light_folded.contains("LightSec_FoliageWind");
    component_header(tree, state, body, "LightSec_FoliageWind", Some((ic::SPARKLES, pk::OK)), "Foliage Wind", open_wind, None);
    if open_wind {
        let sec = section_body(tree, "LightFoliageWindBody");
        slider_row(tree, sec, "Slider_WindDirX", "Dir X", wind.direction_xz[0], -1.0, 1.0);
        slider_row(tree, sec, "Slider_WindDirZ", "Dir Z", wind.direction_xz[1], -1.0, 1.0);
        slider_row(tree, sec, "Slider_WindSpeed", "Speed", wind.speed, 0.0, 10.0);
        slider_row(tree, sec, "Slider_WindGust", "Gust", wind.gust_strength, 0.0, 4.0);
        slider_row(tree, sec, "Slider_WindTurbulence", "Turbulence", wind.turbulence, 0.0, 4.0);
        tree.add_child(body, sec);
    }

    let open_tr = !state.tools.light_folded.contains("LightSec_Transparency");
    component_header(tree, state, body, "LightSec_Transparency", Some((ic::LAYERS, pk::INFO)), "Transparency Mode", open_tr, None);
    if open_tr {
        let sec = section_body(tree, "LightTransparencyBody");
        let row = kit::row(tree, "LightTransparencyRow", 26.0, 4.0, [0.0; 2]);
        for (id, label, mode) in [
            ("Btn_TransparencySortedAlpha", "Sorted Alpha", me_render::TransparencyMode::SortedAlpha),
            ("Btn_TransparencyWboit", "Weighted Blended OIT", me_render::TransparencyMode::WeightedBlendedOit),
        ] {
            let active = state.tools.transparency_mode == mode;
            let btn = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
            let style = tree.get(btn).unwrap().style;
            tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
            tree.add_child(row, btn);
        }
        tree.add_child(sec, row);
        tree.add_child(body, sec);
    }
}

pub(crate) fn apply_env_slider(id: &str, t: f32, tools: &mut crate::tool_state::ToolWindowState) -> bool {
    let t = t.clamp(0.0, 1.0);
    match id {
        "Slider_SkyRayleigh" => tools.procedural_sky.rayleigh_strength = t * 4.0,
        "Slider_SkyMie" => tools.procedural_sky.mie_strength = t * 4.0,
        "Slider_SkyAnisotropy" => tools.procedural_sky.mie_anisotropy = t * 0.99,
        "Slider_SkySunSize" => tools.procedural_sky.sun_disc_size_deg = 0.05 + t * 9.95,
        "Slider_SkySunIntensity" => tools.procedural_sky.sun_disc_intensity = t * 50.0,
        "Slider_SkyExposure" => tools.procedural_sky.exposure = t * 4.0,
        "Slider_SkyZenithR" => tools.procedural_sky.zenith_color[0] = t * 2.0,
        "Slider_SkyZenithG" => tools.procedural_sky.zenith_color[1] = t * 2.0,
        "Slider_SkyZenithB" => tools.procedural_sky.zenith_color[2] = t * 2.0,
        "Slider_SkyHorizonR" => tools.procedural_sky.horizon_color[0] = t * 2.0,
        "Slider_SkyHorizonG" => tools.procedural_sky.horizon_color[1] = t * 2.0,
        "Slider_SkyHorizonB" => tools.procedural_sky.horizon_color[2] = t * 2.0,
        "Slider_SkyGroundR" => tools.procedural_sky.ground_color[0] = t * 2.0,
        "Slider_SkyGroundG" => tools.procedural_sky.ground_color[1] = t * 2.0,
        "Slider_SkyGroundB" => tools.procedural_sky.ground_color[2] = t * 2.0,
        "Slider_WindDirX" => tools.foliage_wind.direction_xz[0] = -1.0 + t * 2.0,
        "Slider_WindDirZ" => tools.foliage_wind.direction_xz[1] = -1.0 + t * 2.0,
        "Slider_WindSpeed" => tools.foliage_wind.speed = t * 10.0,
        "Slider_WindGust" => tools.foliage_wind.gust_strength = t * 4.0,
        "Slider_WindTurbulence" => tools.foliage_wind.turbulence = t * 4.0,
        _ => return wave9::apply_slider(id, t, tools),
    }
    true
}

pub(crate) fn handle_env_command(id: &str, tools: &mut crate::tool_state::ToolWindowState) -> bool {
    match id {
        "LightSkyEnabledToggle" => tools.procedural_sky.enabled = !tools.procedural_sky.enabled,
        "Btn_TransparencySortedAlpha" => tools.transparency_mode = me_render::TransparencyMode::SortedAlpha,
        "Btn_TransparencyWboit" => tools.transparency_mode = me_render::TransparencyMode::WeightedBlendedOit,
        _ => return wave9::handle_command(id, tools),
    }
    true
}

#[allow(dead_code)]
pub(crate) fn sync_to_project_environment(settings: &mut me_project::environment_settings::ProjectEnvironmentSettings, tools: &crate::tool_state::ToolWindowState) {
    let sky = tools.procedural_sky;
    settings.procedural_sky = me_project::environment_settings::ProceduralSkyConfig {
        enabled: sky.enabled,
        zenith_color: sky.zenith_color,
        horizon_color: sky.horizon_color,
        ground_color: sky.ground_color,
        rayleigh_strength: sky.rayleigh_strength,
        mie_strength: sky.mie_strength,
        mie_anisotropy: sky.mie_anisotropy,
        sun_disc_size_deg: sky.sun_disc_size_deg,
        sun_disc_intensity: sky.sun_disc_intensity,
        exposure: sky.exposure,
    };
    let wind = tools.foliage_wind;
    settings.foliage_wind = me_project::environment_settings::FoliageWindConfig {
        direction_xz: wind.direction_xz,
        speed: wind.speed,
        gust_strength: wind.gust_strength,
        turbulence: wind.turbulence,
    };
    settings.transparency_mode = match tools.transparency_mode {
        me_render::TransparencyMode::SortedAlpha => me_project::quality_settings::ProjectTransparencyMode::SortedAlpha,
        me_render::TransparencyMode::WeightedBlendedOit => me_project::quality_settings::ProjectTransparencyMode::WeightedBlendedOit,
    };
    wave9::sync_to_project_environment(settings, tools);
}

#[allow(dead_code)]
pub(crate) fn apply_from_project_environment(tools: &mut crate::tool_state::ToolWindowState, settings: &me_project::environment_settings::ProjectEnvironmentSettings) {
    let sky = settings.procedural_sky;
    tools.procedural_sky = me_render::ProceduralSkySettings {
        enabled: sky.enabled,
        zenith_color: sky.zenith_color,
        horizon_color: sky.horizon_color,
        ground_color: sky.ground_color,
        rayleigh_strength: sky.rayleigh_strength,
        mie_strength: sky.mie_strength,
        mie_anisotropy: sky.mie_anisotropy,
        sun_disc_size_deg: sky.sun_disc_size_deg,
        sun_disc_intensity: sky.sun_disc_intensity,
        exposure: sky.exposure,
    };
    let wind = settings.foliage_wind;
    tools.foliage_wind = me_render::FoliageWindSettings {
        direction_xz: wind.direction_xz,
        speed: wind.speed,
        gust_strength: wind.gust_strength,
        turbulence: wind.turbulence,
    };
    tools.transparency_mode = match settings.transparency_mode {
        me_project::quality_settings::ProjectTransparencyMode::SortedAlpha => me_render::TransparencyMode::SortedAlpha,
        me_project::quality_settings::ProjectTransparencyMode::WeightedBlendedOit => me_render::TransparencyMode::WeightedBlendedOit,
    };
    wave9::apply_from_project_environment(tools, settings);
}

fn build_realtime_lights_tab(tree: &mut UiTree, body: UiNodeId, app: &App, state: &EditorState) {
    if state.scene_is_2d {
        crate::lighting_2d_panel::build(tree, body, app, state);
    }
    let open_sun = !state.tools.light_folded.contains("LightSec_Sun");
    component_header(tree, state, body, "LightSec_Sun", Some((ic::SUN, pk::IC_LIGHT)), "Sun Controls", open_sun, None);
    if open_sun {
    let sun_sec = section_body(tree, "LightSunBody");
    if let Some(sun_e) = find_sun_entity(app)
        && let Some(dl) = app.world.get::<DirectionalLight>(sun_e)
    {
        let sun_name = app.world.get::<SceneName>(sun_e).map(|n| n.0.clone()).unwrap_or_else(|| "SunLight".into());
        let sr = prop_row(tree, sun_sec, "SunEntityRow", "Sun Object");
        let sel_btn = kit::text_btn(tree, state, &format!("LightingSunSelect_{}", sun_e.to_bits()), Some(ic::SUN), &sun_name, false, 22.0, true, state.selected == Some(sun_e), pk::IC_LIGHT);
        let style = tree.get(sel_btn).unwrap().style;
        tree.set_style(sel_btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(sr, sel_btn);

        let cr = prop_row(tree, sun_sec, "SunColorRow", "Color");
        let csw = color_swatch_btn(tree, state, "OpenColor_Sun", [dl.color[0], dl.color[1], dl.color[2], 1.0]);
        tree.add_child(cr, csw);

        slider_row(tree, sun_sec, "Slider_SunIntensity", "Intensity", dl.intensity, 0.0, 10.0);
        checkbox_row(tree, sun_sec, "SunShadowsToggle", "Cast Shadows", dl.cast_shadows);

        if let Some(tr) = app.world.get::<LocalTransform>(sun_e) {
            let deg = quat_to_euler_deg(tr.rotation);
            slider_row(tree, sun_sec, "Slider_SunPitch", "Elevation", deg[0].clamp(-85.0, 85.0), -85.0, 85.0);
            slider_row(tree, sun_sec, "Slider_SunYaw", "Azimuth", deg[1].clamp(-180.0, 180.0), -180.0, 180.0);
        }
    } else {
        let empty = kit::text(tree, "LightSun::empty", "No active directional light", 11.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(sun_sec, empty);
    }
    tree.add_child(body, sun_sec);
    }

    let mut directional = Vec::new();
    let mut points = Vec::new();
    let mut spots = Vec::new();
    for entity in app.world.archetypes().iter().flat_map(|arch| arch.entities()).map(|entity| entity.id()) {
        let name = app.world.get::<SceneName>(entity).map(|name| name.0.as_str()).filter(|name| !name.is_empty());
        if let Some(light) = app.world.get::<DirectionalLight>(entity) {
            directional.push(LightRow { entity, name: light_name(name, "Directional Light", entity),
                color: light.color, intensity: light.intensity, range: None, enabled: true });
        }
        if let Some(light) = app.world.get::<PointLight>(entity) {
            points.push(LightRow { entity, name: light_name(name, "Point Light", entity),
                color: light.color, intensity: light.intensity, range: Some(light.range), enabled: true });
        }
        if let Some(light) = app.world.get::<SpotLight>(entity) {
            spots.push(LightRow { entity, name: light_name(name, "Spot Light", entity),
                color: light.color, intensity: light.intensity, range: Some(light.range), enabled: light.enabled });
        }
    }
    for (fold, kind, icon, create, lights) in [
        ("LightSec_Directional", "Directional", ic::SUN, "CreateDirLightBtn", directional),
        ("LightSec_Points", "Point", ic::LIGHTBULB, "CreateLightBtn", points),
        ("LightSec_Spots", "Spot", ic::SPARKLES, "CreateSpotLightBtn", spots),
    ] {
        light_list(tree, body, app, state, (fold, kind, icon, create), lights);
    }
    if !state.scene_is_2d {
        crate::lighting_2d_panel::build(tree, body, app, state);
    }
}

struct LightRow {
    entity: Entity,
    name: String,
    color: [f32; 3],
    intensity: f32,
    range: Option<f32>,
    enabled: bool,
}

fn light_name(name: Option<&str>, kind: &str, entity: Entity) -> String {
    name.map(str::to_owned).unwrap_or_else(|| format!("{kind} #{}", entity.index()))
}

fn light_list(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState,
    (fold, kind, icon, create): (&str, &str, char, &str), mut lights: Vec<LightRow>)
{
    let open = !state.tools.light_folded.contains(fold);
    let label = format!("{kind} Lights ({})", lights.len());
    component_header(tree, state, parent, fold, Some((icon, pk::IC_LIGHT)), &label, open, Some((create, ic::PLUS)));
    if !open || lights.is_empty() { return; }
    let list = section_body(tree, &format!("{fold}::body"));
    tree.add_child(parent, list);
    let width = crate::insp_widgets::inspector_available_width(tree, list);
    crate::insp_widgets::compact_inspector_section(tree, list, width);
    lights.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.entity.to_bits().cmp(&b.entity.to_bits())));

    for light in lights {
        // Include type so a multi-light entity has one hit target per component.
        let id = format!("LightingSelect_{kind}_{}", light.entity.to_bits());
        let selected = state.selected == Some(light.entity);
        let active = light.enabled && EditorState::is_entity_active(app, light.entity);
        let row = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                height: Some(24.0),
                gap: 6.0,
                pad: Some([8.0, 0.0, 8.0, 0.0]),
                corner_radius: 4.0,
                border_width: if selected { 1.0 } else { 0.0 },
                border_color: pk::SEL_BORDER,
                fill_color: if selected { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::ZEBRA },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let [r, g, b] = light.color.map(|value| if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 });
        let dot = tree.spawn(format!("{id}::dot"), WidgetKind::Panel, UiStyle {
            width: Some(10.0), height: Some(10.0), corner_radius: 5.0,
            fill_color: [r, g, b, if active { 1.0 } else { 0.45 }], flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(row, dot);
        let name = kit::text_grow(tree, format!("{id}::name"), &light.name, 12.0, if active { pk::HI } else { pk::MUTED }, FontKind::Sans);
        tree.add_child(row, name);
        if width >= 245.0 {
            let detail = match (active, light.range) {
                (false, _) => "Disabled".to_owned(),
                (true, Some(range)) => format!("I:{:.1} R:{range:.0}", light.intensity),
                (true, None) => format!("I:{:.1}", light.intensity),
            };
            let info = kit::text(tree, format!("{id}::info"), &detail, 10.5, pk::MUTED, FontKind::Mono, Some(100.0));
            tree.add_child(row, info);
        }
        tree.add_child(list, row);
    }
}
