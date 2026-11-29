//! Unity-aligned 3-Tab Lighting Window (`Environment | Realtime Lights | Post-Processing`):
//! - `Environment`: Sky/Clear Color, Ambient Multiplier, Exponential Fog (Toggle + Color + Density), & Scene Shading Grid
//! - `Realtime Lights`: Sun Source (`DirectionalLight` Color, Intensity, Shadows, Elevation/Azimuth) + PointLights list
//! - `Post-Processing`: Sky IBL Reflections, Dual-Kawase HDR Bloom, Screen-Space Ambient Occlusion (SSAO), & AgX Exposure EV.

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::state::{quat_to_euler_deg, EditorState};
use crate::theme_ext::pk;
use crate::tool_state::LightingTab;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DebugViewMode, DirectionalLight, ExtractedScene, PointLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub fn find_sun_entity(app: &App) -> Option<Entity> {
    for arch in app.world.archetypes().iter() {
        for ent in arch.entities() {
            let e = ent.id();
            if app.world.get::<DirectionalLight>(e).is_some() {
                return Some(e);
            }
        }
    }
    None
}

pub fn find_main_camera(app: &App) -> Option<Entity> {
    let mut fallback = None;
    for arch in app.world.archetypes().iter() {
        for ent in arch.entities() {
            let e = ent.id();
            if let Some(c) = app.world.get::<Camera3D>(e) {
                if c.active {
                    return Some(e);
                }
                if fallback.is_none() {
                    fallback = Some(e);
                }
            }
        }
    }
    fallback
}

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
    for (id, lbl, lt) in [
        ("LightTab_Env", "Environment", LightingTab::Environment),
        ("LightTab_Real", "Realtime Lights", LightingTab::RealtimeLights),
        ("LightTab_Post", "Post-Processing", LightingTab::PostProcessing),
    ] {
        let act = state.tools.light_tab == lt;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 22.0, true, act, if act { pk::PINK } else { pk::MUTED });
        tree.add_child(tabs, b);
    }
    tree.add_child(body, tabs);
    let tl = kit::hline(tree, "LightingSubTabs::l");
    tree.add_child(body, tl);

    let scroll_h = (h - 31.0).max(60.0);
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
            absolute_pos: Some([0.0, -state.tools.light_scroll.max(0.0)]),
            ..Default::default()
        },
    );
    match state.tools.light_tab {
        LightingTab::Environment => build_env_tab(tree, content, app, state),
        LightingTab::RealtimeLights => build_realtime_lights_tab(tree, content, app, state),
        LightingTab::PostProcessing => build_post_fx_tab(tree, content, state),
    }
    tree.add_child(scroll_box, content);
    tree.add_child(body, scroll_box);
    body
}

fn build_env_tab(tree: &mut UiTree, body: UiNodeId, app: &App, state: &EditorState) {
    let open_env = !state.tools.light_folded.contains("LightSec_Env");
    component_header(tree, state, body, "LightSec_Env", Some((ic::GLOBE, pk::INFO)), "Sky & Ambient Lighting", open_env, None);
    if open_env {
    let env = section_body(tree, "LightEnvBody");
    let sky = find_main_camera(app)
        .and_then(|e| app.world.get::<Camera3D>(e))
        .map(|c| c.clear_color)
        .unwrap_or([0.07, 0.08, 0.11, 1.0]);
    let r = prop_row(tree, env, "SkyColorRow", "Sky / Clear");
    let sw = color_swatch_btn(tree, state, "OpenColor_Sky", sky);
    tree.add_child(r, sw);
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
    component_header(tree, state, body, "LightSec_Fog", Some((ic::SPARKLES, pk::TEXT)), "Atmospheric Exponential Fog", open_fog, None);
    if open_fog {
        let fog = section_body(tree, "LightFogBody");
        checkbox_row(tree, fog, "LightFogToggle", "Fog Enabled", state.tools.fog_enabled);
        let fr = prop_row(tree, fog, "FogColorRow", "Fog Color");
        let fsw = color_swatch_btn(tree, state, "OpenColor_Fog", state.tools.fog_color);
        tree.add_child(fr, fsw);
        slider_row(tree, fog, "Slider_FogDensity", "Fog Density", state.tools.fog_density, 0.0, 0.15);
        tree.add_child(body, fog);
    }
}

fn build_realtime_lights_tab(tree: &mut UiTree, body: UiNodeId, app: &App, state: &EditorState) {
    let open_sun = !state.tools.light_folded.contains("LightSec_Sun");
    component_header(tree, state, body, "LightSec_Sun", Some((ic::SUN, pk::IC_LIGHT)), "Sun Source (Directional)", open_sun, None);
    if open_sun {
    let sun_sec = section_body(tree, "LightSunBody");
    if let Some(sun_e) = find_sun_entity(app)
        && let Some(dl) = app.world.get::<DirectionalLight>(sun_e)
    {
        let sun_name = app.world.get::<SceneName>(sun_e).map(|n| n.0.clone()).unwrap_or_else(|| "SunLight".into());
        let sr = prop_row(tree, sun_sec, "SunEntityRow", "Sun Object");
        let sel_btn = kit::text_btn(tree, state, &format!("EntityRow_{}", sun_e.to_bits()), Some(ic::SUN), &sun_name, false, 22.0, true, state.selected == Some(sun_e), pk::IC_LIGHT);
        tree.add_child(sr, sel_btn);

        let cr = prop_row(tree, sun_sec, "SunColorRow", "Color");
        let csw = color_swatch_btn(tree, state, "OpenColor_Sun", [dl.color[0], dl.color[1], dl.color[2], 1.0]);
        tree.add_child(cr, csw);

        slider_row(tree, sun_sec, "Slider_SunIntensity", "Intensity", dl.intensity, 0.0, 10.0);
        checkbox_row(tree, sun_sec, "SunShadowsToggle", "Cast Shadows (CSM4)", dl.cast_shadows);

        if let Some(tr) = app.world.get::<LocalTransform>(sun_e) {
            let deg = quat_to_euler_deg(tr.rotation);
            slider_row(tree, sun_sec, "Slider_SunPitch", "Elevation", deg[0].clamp(-85.0, 85.0), -85.0, 85.0);
            slider_row(tree, sun_sec, "Slider_SunYaw", "Azimuth", deg[1].clamp(-180.0, 180.0), -180.0, 180.0);
        }
    } else {
        let add = kit::text_btn(tree, state, "CreateDirLightBtn", Some(ic::PLUS), "Create Sun (DirectionalLight)", false, 26.0, true, false, pk::IC_LIGHT);
        tree.add_child(sun_sec, add);
    }
    tree.add_child(body, sun_sec);
    }

    let mut pts: Vec<(Entity, String, PointLight)> = Vec::new();
    for arch in app.world.archetypes().iter() {
        for ent in arch.entities() {
            let e = ent.id();
            if let Some(pl) = app.world.get::<PointLight>(e).copied() {
                let n = app.world.get::<SceneName>(e).map(|s| s.0.clone()).unwrap_or_else(|| format!("PointLight#{}", e.index()));
                pts.push((e, n, pl));
            }
        }
    }
    pts.sort_by(|a, b| a.1.cmp(&b.1));

    let hdr_lbl = format!("Realtime Point Lights ({})", pts.len());
    let open_pts = !state.tools.light_folded.contains("LightSec_Points");
    component_header(tree, state, body, "LightSec_Points", Some((ic::LIGHTBULB, pk::IC_LIGHT)), &hdr_lbl, open_pts, Some(("CreateLightBtn", ic::PLUS)));
    if open_pts {
    let psec = section_body(tree, "LightPointsBody");
    if pts.is_empty() {
        let emp = kit::text(tree, "LightPoints::empty", "No PointLights in scene", 11.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(psec, emp);
    } else {
        for (e, name, pl) in pts.iter().take(8) {
            let id = format!("EntityRow_{}", e.to_bits());
            let selected = state.selected == Some(*e);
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
            let dot = tree.spawn(format!("{id}::dot"), WidgetKind::Panel, UiStyle { width: Some(10.0), height: Some(10.0), corner_radius: 5.0, fill_color: [pl.color[0], pl.color[1], pl.color[2], 1.0], flex_shrink: 0.0, ..Default::default() });
            let nm = kit::text_grow(tree, format!("{id}::n"), name, 12.0, pk::HI, FontKind::Sans);
            let info = kit::text(tree, format!("{id}::v"), &format!("I:{:.1} R:{:.0}", pl.intensity, pl.range), 10.5, pk::MUTED, FontKind::Mono, None);
            tree.add_child(row, dot);
            tree.add_child(row, nm);
            tree.add_child(row, info);
            tree.add_child(psec, row);
        }
    }
    tree.add_child(body, psec);
    }
}

fn build_post_fx_tab(tree: &mut UiTree, body: UiNodeId, state: &EditorState) {
    let open_ibl = !state.tools.light_folded.contains("PostSec_Ibl");
    component_header(tree, state, body, "PostSec_Ibl", Some((ic::GLOBE, pk::INFO)), "Compute Cubemap IBL & AgX Exposure", open_ibl, None);
    if open_ibl {
        let ibl = section_body(tree, "PostIblBody");
        slider_row(tree, ibl, "Slider_IblIntensity", "IBL Reflections", state.tools.ibl_intensity, 0.0, 2.5);
        slider_row(tree, ibl, "Slider_ExposureEv", "Exposure (EV)", state.tools.exposure_ev, -3.0, 3.0);
        tree.add_child(body, ibl);
    }

    let open_blm = !state.tools.light_folded.contains("PostSec_Bloom");
    component_header(tree, state, body, "PostSec_Bloom", Some((ic::SPARKLES, pk::PINK)), "Dual-Kawase HDR Bloom", open_blm, None);
    if open_blm {
        let blm = section_body(tree, "PostBloomBody");
        checkbox_row(tree, blm, "LightBloomToggle", "Bloom Enabled", state.tools.bloom_enabled);
        slider_row(tree, blm, "Slider_BloomIntensity", "Intensity", state.tools.bloom_intensity, 0.0, 2.0);
        slider_row(tree, blm, "Slider_BloomThreshold", "HDR Threshold", state.tools.bloom_threshold, 0.2, 3.0);
        tree.add_child(body, blm);
    }

    let open_ao = !state.tools.light_folded.contains("PostSec_Ssao");
    component_header(tree, state, body, "PostSec_Ssao", Some((ic::LAYERS, pk::OK)), "Half-Res Compute SSAO", open_ao, None);
    if open_ao {
        let ao = section_body(tree, "PostSsaoBody");
        checkbox_row(tree, ao, "LightSsaoToggle", "SSAO Enabled", state.tools.ssao_enabled);
        slider_row(tree, ao, "Slider_SsaoRadius", "AO Radius (m)", state.tools.ssao_radius, 0.05, 1.5);
        let rst = kit::text_btn(tree, state, "ResetPostFxBtn", Some(ic::ROTATE_CCW), "Reset Post-Processing Defaults", false, 24.0, true, false, pk::TEXT);
        tree.add_child(ao, rst);
        tree.add_child(body, ao);
    }
}
