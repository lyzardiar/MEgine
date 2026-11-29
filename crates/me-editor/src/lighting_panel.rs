//! Unity-aligned Lighting panel (`RightTab::Lighting`):
//! - Environment: Sky / Clear Color swatch (bound to active `Camera3D::clear_color`) + Scene Shading quick grid
//! - Sun Source: live `DirectionalLight` color, intensity, shadow toggle, and real-time Pitch / Yaw orientation sliders
//! - Realtime Point Lights: clickable list of all `PointLight` entities + `+ Add Point Light` button.

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::state::{quat_to_euler_deg, EditorState};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DebugViewMode, DirectionalLight, ExtractedScene, PointLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub fn find_sun_entity(app: &App) -> Option<Entity> {
    let world = &app.world;
    for arch in world.archetypes().iter() {
        for ent in arch.entities() {
            let e = ent.id();
            if world.get::<DirectionalLight>(e).is_some() {
                return Some(e);
            }
        }
    }
    None
}

pub fn find_main_camera(app: &App) -> Option<Entity> {
    let world = &app.world;
    let mut fallback = None;
    for arch in world.archetypes().iter() {
        for ent in arch.entities() {
            let e = ent.id();
            if let Some(c) = world.get::<Camera3D>(e) {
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
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    // 1. Environment section
    component_header(tree, state, body, "LightSec_Env", Some((ic::GLOBE, pk::INFO)), "Environment", true, None);
    let env = section_body(tree, "LightEnvBody");
    let sky = find_main_camera(app)
        .and_then(|e| app.world.get::<Camera3D>(e))
        .map(|c| c.clear_color)
        .unwrap_or([0.07, 0.08, 0.11, 1.0]);
    let r = prop_row(tree, env, "SkyColorRow", "Sky / Clear");
    let sw = color_swatch_btn(tree, state, "OpenColor_Sky", sky);
    tree.add_child(r, sw);

    let mode = app.world.resource::<ExtractedScene>().debug_mode;
    let mhdr = kit::text(tree, "LightEnv::mhdr", "Scene Shading Mode", 11.5, pk::MUTED, FontKind::Sans, None);
    tree.add_child(env, mhdr);
    for (ri, pair) in [
        [("ViewMode_Lit", "Shaded", DebugViewMode::Lit), ("ViewMode_Wireframe", "Wireframe", DebugViewMode::Wireframe), ("ViewMode_Normal", "Normals", DebugViewMode::Normal)],
        [("ViewMode_Albedo", "Albedo", DebugViewMode::Albedo), ("ViewMode_Depth", "Depth", DebugViewMode::Depth), ("ViewMode_Overdraw", "Overdraw", DebugViewMode::Overdraw)],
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
                    font_size: 11.0,
                    ..Default::default()
                },
            );
            tree.add_child(mr, b);
        }
        tree.add_child(env, mr);
    }
    tree.add_child(body, env);

    // 2. Sun Source (DirectionalLight)
    component_header(tree, state, body, "LightSec_Sun", Some((ic::SUN, pk::IC_LIGHT)), "Sun Source (Directional)", true, None);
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
        checkbox_row(tree, sun_sec, "SunShadowsToggle", "Cast Shadows", dl.cast_shadows);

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

    // 3. Realtime Point Lights list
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
    component_header(tree, state, body, "LightSec_Points", Some((ic::LIGHTBULB, pk::IC_LIGHT)), &hdr_lbl, true, Some(("CreateLightBtn", ic::PLUS)));
    let psec = section_body(tree, "LightPointsBody");
    if pts.is_empty() {
        let empty = kit::text(tree, "LightPoints::empty", "No PointLights in scene", 11.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(psec, empty);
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
            let dot = tree.spawn(
                format!("{id}::dot"),
                WidgetKind::Panel,
                UiStyle { width: Some(10.0), height: Some(10.0), corner_radius: 5.0, fill_color: [pl.color[0], pl.color[1], pl.color[2], 1.0], flex_shrink: 0.0, ..Default::default() },
            );
            let nm = kit::text_grow(tree, format!("{id}::n"), name, 12.0, pk::HI, FontKind::Sans);
            let info = kit::text(tree, format!("{id}::v"), &format!("I:{:.1} R:{:.0}", pl.intensity, pl.range), 10.5, pk::MUTED, FontKind::Mono, None);
            tree.add_child(row, dot);
            tree.add_child(row, nm);
            tree.add_child(row, info);
            tree.add_child(psec, row);
        }
    }
    tree.add_child(body, psec);
    body
}
