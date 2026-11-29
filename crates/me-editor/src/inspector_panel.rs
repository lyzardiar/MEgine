//! Right panel: `INSPECTOR | CHAT` tabs (PinK underline) + Cocos-style property inspector.
//! Every field is bound to real component data; no placeholder Tag/Layer/swatch rows.

use crate::kit::{self};
use crate::state::{quat_to_euler_deg, EditorState, OpenMenu, RightTab};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const TABS_H: f32 = 36.0;
const LABEL_W: f32 = 108.0;
const FIELD_H: f32 = 24.0;

pub type ChatBuilder = fn(&mut UiTree, &EditorState, f32, f32) -> UiNodeId;

pub fn build_right_panel(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32, chat: Option<ChatBuilder>) -> UiNodeId {
    let p = tree.spawn(
        "RightPanel",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::SIDE, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let tabs = kit::row(tree, "RightTabs", TABS_H, 16.0, [12.0, 8.0]);
    for (id, label, tab) in [
        ("RightTab_Inspector", "INSPECTOR", RightTab::Inspector),
        ("RightTab_Lighting", "LIGHTING", RightTab::Lighting),
        ("RightTab_Chat", "CHAT", RightTab::Chat),
    ] {
        let active = state.right_tab == tab;
        let tw = kit::measure(label, 11.0, FontKind::Sans) + 2.0;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { direction: FlexDir::Row, width: Some(tw), height: Some(TABS_H), corner_radius: 0.0, align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
        );
        let color = if active || state.hovered == id { pk::HI } else { pk::MUTED };
        let t = kit::text(tree, format!("{id}::lbl"), label, 11.0, color, FontKind::Sans, Some(tw));
        tree.add_child(b, t);
        if active {
            let u = tree.spawn(
                format!("{id}::underline"),
                WidgetKind::Panel,
                UiStyle { width: Some(tw), height: Some(1.0), fill_color: pk::PINK, corner_radius: 0.0, absolute_pos: Some([0.0, TABS_H - 8.0]), ..Default::default() },
            );
            tree.add_child(b, u);
        }
        tree.add_child(tabs, b);
    }
    let sp = kit::spacer(tree, "RightTabs::sp");
    tree.add_child(tabs, sp);
    if state.right_tab == RightTab::Chat {
        let n = kit::icon_btn(tree, state, "AgentNewChatBtn", ic::PLUS, 24.0, 15.0, false, pk::TEXT);
        tree.add_child(tabs, n);
        let hst = kit::icon_btn(tree, state, "AgentHistoryBtn", ic::HISTORY, 24.0, 14.0, state.show_sessions_drawer, pk::TEXT);
        tree.add_child(tabs, hst);
        let v = kit::vsep(tree, "RightTabs::vsep", 16.0);
        tree.add_child(tabs, v);
    }
    let close = kit::icon_btn(tree, state, "ToggleRightBtn", ic::X, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(tabs, close);
    tree.add_child(p, tabs);

    let body_h = (h - TABS_H).max(60.0);
    let body = match chat {
        Some(f) => f(tree, state, w, body_h),
        None => build_inspector(tree, app, state, w, body_h),
    };
    tree.add_child(p, body);
    p
}

fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let Some(e) = state.selected.filter(|e| app.world.get_entity(*e).is_ok()) else {
        let pad = kit::fixed(tree, "InspEmpty::pad", 1.0, (h * 0.32).max(20.0));
        tree.add_child(body, pad);
        for (id, s, c) in [("InspEmpty::t", "No selection", pk::TEXT), ("InspEmpty::s", "Select a node in the Hierarchy or Scene", pk::MUTED)] {
            let t = tree.spawn(
                id,
                WidgetKind::Label { text: s.into(), font_size: 12.5 },
                UiStyle { height: Some(22.0), text_color: c, text_align: TextAlign::Center, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(body, t);
        }
        return body;
    };

    // Content column offset by the inspector scroll.
    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, corner_radius: 0.0, absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), width: Some(w), ..Default::default() },
    );

    // Node name header.
    let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let hdr = kit::row(tree, "InspNameRow", 40.0, 8.0, [12.0, 12.0]);
    let (glyph, color) = node_icon(app, e);
    let i = kit::icon(tree, "InspNameRow::ic", glyph, 15.0, color);
    tree.add_child(hdr, i);
    let field = field_box(tree, "InspEntityName", false);
    let t = kit::text_grow(tree, "InspEntityName::lbl", &name, 12.5, pk::HI, FontKind::Sans);
    tree.add_child(field, t);
    tree.add_child(hdr, field);
    tree.add_child(content, hdr);

    if let Some(tr) = app.world.get::<LocalTransform>(e) {
        let open = !state.fold_transform;
        component_header(tree, state, content, "Fold_Transform", None, "Node", open, Some(("InspResetTransformBtn", ic::REFRESH_CW)));
        if open {
            let sec = section_body(tree, "InspTransformBody");
            vec3_row(tree, sec, "Pos", "Position", tr.translation);
            vec3_row(tree, sec, "Rot", "Rotation", quat_to_euler_deg(tr.rotation));
            vec3_row(tree, sec, "Scale", "Scale", tr.scale);
            tree.add_child(content, sec);
        }
    }

    if let Some(mr) = app.world.get::<MeshRenderer>(e) {
        let open = !state.fold_mesh;
        component_header(tree, state, content, "Fold_Mesh", Some(ic::HEXAGON), "MeshRenderer", open, None);
        if open {
            let sec = section_body(tree, "InspMeshBody");
            let mesh_name = match mr.mesh_id {
                0 => "Cube".to_owned(),
                1 => "Sphere".to_owned(),
                2 => "Plane".to_owned(),
                n => format!("Mesh #{n}"),
            };
            let r = prop_row(tree, sec, "MeshRow", "Mesh");
            let f = picker_field(tree, state, "InspMeshField", Some((ic::HEXAGON, pk::IC_MESH)), &mesh_name, state.open_menu == OpenMenu::MeshPick);
            tree.add_child(r, f);
            let shader = match mr.shading_model {
                1 => "Toon",
                2 => "Unlit",
                _ => "Standard PBR",
            };
            let r = prop_row(tree, sec, "ShaderRow", "Shader");
            let f = picker_field(tree, state, "CycleShaderBtn", None, shader, state.open_menu == OpenMenu::ShaderPick);
            tree.add_child(r, f);
            let r = prop_row(tree, sec, "AlbedoRow", "Base Color");
            let sw = color_swatch(tree, "InspAlbedoSwatch", mr.base_color);
            tree.add_child(r, sw);
            if mr.albedo_tex > 0 {
                let r = prop_row(tree, sec, "AlbedoTexRow", "Albedo Map");
                let f = readonly_field(tree, state, "InspAlbedoTex", Some((ic::IMAGE, pk::IC_IMAGE)), &format!("Texture #{}", mr.albedo_tex));
                tree.add_child(r, f);
            }
            if mr.normal_tex > 0 {
                let r = prop_row(tree, sec, "NormalTexRow", "Normal Map");
                let f = readonly_field(tree, state, "InspNormalTex", Some((ic::IMAGE, pk::IC_IMAGE)), &format!("Texture #{}", mr.normal_tex));
                tree.add_child(r, f);
            }
            slider_row(tree, sec, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0);
            slider_row(tree, sec, "Slider_Roughness", "Roughness", mr.roughness, 0.05, 1.0);
            tree.add_child(content, sec);
        }
    }

    let light = app.world.get::<DirectionalLight>(e).map(|l| ("DirectionalLight", l.intensity, 10.0, l.color)).or_else(|| app.world.get::<PointLight>(e).map(|l| ("PointLight", l.intensity, 40.0, l.color)));
    if let Some((title, intensity, max, color)) = light {
        let open = !state.fold_light;
        component_header(tree, state, content, "Fold_Light", Some(ic::LIGHTBULB), title, open, None);
        if open {
            let sec = section_body(tree, "InspLightBody");
            let r = prop_row(tree, sec, "LightColorRow", "Color");
            let sw = color_swatch(tree, "InspLightSwatch", [color[0], color[1], color[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_LightIntensity", "Intensity", intensity, 0.0, max);
            tree.add_child(content, sec);
        }
    }

    if let Some(cam) = app.world.get::<Camera3D>(e) {
        let open = !state.fold_camera;
        component_header(tree, state, content, "Fold_Camera", Some(ic::VIDEO), "Camera", open, None);
        if open {
            let sec = section_body(tree, "InspCamBody");
            slider_row(tree, sec, "Slider_CamFov", "Field of View", cam.fov_y_degrees, 25.0, 110.0);
            tree.add_child(content, sec);
        }
    }

    let sep = kit::hline(tree, "InspAddSep");
    tree.add_child(content, sep);
    let wrap = kit::row(tree, "InspAddWrap", 52.0, 0.0, [12.0, 12.0]);
    let add = tree.spawn(
        "OpenAddCompBtn",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            height: Some(28.0),
            gap: 6.0,
            corner_radius: 5.0,
            border_width: 1.0,
            border_color: pk::INPUT_BORDER,
            fill_color: if state.hovered == "OpenAddCompBtn" || state.open_menu == OpenMenu::AddComponent { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            ..Default::default()
        },
    );
    let pi = kit::icon(tree, "OpenAddCompBtn::ic", ic::PLUS, 13.0, pk::HI);
    tree.add_child(add, pi);
    let pt = kit::text(tree, "OpenAddCompBtn::lbl", "Add Component", 12.5, pk::HI, FontKind::Sans, None);
    tree.add_child(add, pt);
    tree.add_child(wrap, add);
    tree.add_child(content, wrap);
    tree.add_child(body, content);
    body
}

fn node_icon(app: &App, e: me_ecs::Entity) -> (char, [f32; 4]) {
    if app.world.get::<Camera3D>(e).is_some() {
        (ic::VIDEO, pk::IC_CAMERA)
    } else if app.world.get::<DirectionalLight>(e).is_some() {
        (ic::SUN, pk::IC_LIGHT)
    } else if app.world.get::<PointLight>(e).is_some() {
        (ic::LIGHTBULB, pk::IC_LIGHT)
    } else if let Some(m) = app.world.get::<MeshRenderer>(e) {
        (match m.mesh_id { 0 => ic::BOX, 1 => ic::CIRCLE, 2 => ic::SQUARE, _ => ic::HEXAGON }, pk::IC_MESH)
    } else {
        (ic::BOX, pk::IC_NODE)
    }
}

#[allow(clippy::too_many_arguments)]
fn component_header(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, fold_id: &str, glyph: Option<char>, title: &str, open: bool, action: Option<(&str, char)>) {
    let line = kit::hline(tree, format!("{fold_id}::top"));
    tree.add_child(parent, line);
    let h = tree.spawn(
        fold_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(30.0),
            gap: 6.0,
            pad: Some([6.0, 0.0, 8.0, 0.0]),
            corner_radius: 0.0,
            fill_color: if state.hovered == fold_id { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let chev = kit::icon(tree, format!("{fold_id}::chev"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 13.0, pk::MUTED);
    tree.add_child(h, chev);
    if let Some(g) = glyph {
        let i = kit::icon(tree, format!("{fold_id}::ic"), g, 14.0, pk::IC_MESH);
        tree.add_child(h, i);
    }
    let t = kit::text_grow(tree, format!("{fold_id}::lbl"), title, 12.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(h, t);
    if let Some((id, g)) = action {
        let b = kit::icon_btn(tree, state, id, g, 22.0, 13.0, false, pk::MUTED);
        tree.add_child(h, b);
    }
    tree.add_child(parent, h);
}

fn section_body(tree: &mut UiTree, name: &str) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 6.0, pad: Some([28.0, 2.0, 12.0, 12.0]), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    )
}

fn prop_row(tree: &mut UiTree, parent: UiNodeId, name: &str, label: &str) -> UiNodeId {
    let r = kit::row(tree, name, FIELD_H, 8.0, [0.0, 0.0]);
    let l = kit::text(tree, format!("{name}::lbl"), label, 12.5, pk::TEXT, FontKind::Sans, Some(LABEL_W));
    tree.add_child(r, l);
    tree.add_child(parent, r);
    r
}

fn field_box(tree: &mut UiTree, id: &str, hover: bool) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(FIELD_H),
            gap: 6.0,
            pad: Some([8.0, 0.0, 6.0, 0.0]),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: if hover { pk::MUTED } else { pk::INPUT_BORDER },
            fill_color: pk::INPUT,
            align_items: Some(Align::Center),
            ..Default::default()
        },
    )
}

fn picker_field(tree: &mut UiTree, state: &EditorState, id: &str, lead: Option<(char, [f32; 4])>, value: &str, open: bool) -> UiNodeId {
    field_with(tree, state, id, lead, value, open, true)
}

/// Read-only reference field (no dropdown chevron, no hover affordance).
fn readonly_field(tree: &mut UiTree, state: &EditorState, id: &str, lead: Option<(char, [f32; 4])>, value: &str) -> UiNodeId {
    field_with(tree, state, id, lead, value, false, false)
}

fn field_with(tree: &mut UiTree, state: &EditorState, id: &str, lead: Option<(char, [f32; 4])>, value: &str, open: bool, chevron: bool) -> UiNodeId {
    let f = field_box(tree, id, open || (chevron && state.hovered == id));
    if let Some((g, c)) = lead {
        let i = kit::icon(tree, format!("{id}::ic"), g, 13.0, c);
        tree.add_child(f, i);
    }
    let t = kit::text_grow(tree, format!("{id}::lbl"), value, 12.5, pk::HI, FontKind::Sans);
    tree.add_child(f, t);
    if chevron {
        let chev = kit::icon(tree, format!("{id}::chev"), ic::CHEVRON_DOWN, 12.0, pk::MUTED);
        tree.add_child(f, chev);
    }
    f
}

fn color_swatch(tree: &mut UiTree, id: &str, rgba: [f32; 4]) -> UiNodeId {
    let f = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), padding: 3.0, corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER, fill_color: pk::INPUT, ..Default::default() },
    );
    let s = tree.spawn(
        format!("{id}::fill"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, corner_radius: 2.0, fill_color: [rgba[0], rgba[1], rgba[2], 1.0], ..Default::default() },
    );
    tree.add_child(f, s);
    f
}

fn vec3_row(tree: &mut UiTree, parent: UiNodeId, prefix: &str, label: &str, v: [f32; 3]) {
    let r = prop_row(tree, parent, &format!("{prefix}_Row"), label);
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1]), ("Z", pk::AXIS_Z, v[2])] {
        let id = format!("Scrub_{prefix}_{ax}");
        let f = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                gap: 5.0,
                pad: Some([6.0, 0.0, 4.0, 0.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: pk::INPUT_BORDER,
                fill_color: pk::INPUT,
                align_items: Some(Align::Center),
                ..Default::default()
            },
        );
        let a = kit::text(tree, format!("{id}::ax"), ax, 11.0, color, FontKind::SansSemibold, None);
        tree.add_child(f, a);
        let txt = fmt_num(val);
        let t = kit::text_grow(tree, format!("{id}::v"), &txt, 12.5, pk::HI, FontKind::Sans);
        tree.add_child(f, t);
        tree.add_child(r, f);
    }
}

/// Compact numeric display (`0.4`, `35`, `-3.25`).
pub fn fmt_num(v: f32) -> String {
    let v = if v.abs() < 0.0005 { 0.0 } else { v };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn slider_row(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: f32, min: f32, max: f32) {
    let r = prop_row(tree, parent, &format!("{id}_Row"), label);
    let t = ((value - min) / (max - min).max(1e-4)).clamp(0.0, 1.0);
    let hit = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default() },
    );
    let track = tree.spawn(
        format!("{id}::track"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: pk::INPUT_BORDER, ..Default::default() },
    );
    tree.add_child(hit, track);
    tree.add_child(r, hit);
    let num = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Label { text: format!("{value:.2}"), font_size: 12.5 },
        UiStyle {
            width: Some(52.0),
            height: Some(FIELD_H),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: pk::INPUT_BORDER,
            fill_color: pk::INPUT,
            text_color: pk::HI,
            text_align: TextAlign::Right,
            pad: Some([4.0, 0.0, 6.0, 0.0]),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(r, num);
    // Fill + thumb are positioned after layout via fractional absolute offsets on the hit area.
    SLIDER_FRACTIONS.with(|s| s.borrow_mut().push((id.to_owned(), t)));
}

thread_local! {
    /// Slider fractions registered during build; `finalize_sliders` places fill/thumb after layout.
    pub static SLIDER_FRACTIONS: std::cell::RefCell<Vec<(String, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Second-pass helper: add pink fill + thumb to every registered slider using its laid-out width.
pub fn finalize_sliders(tree: &mut UiTree) {
    let list: Vec<(String, f32)> = SLIDER_FRACTIONS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    if list.is_empty() {
        return;
    }
    let ids: Vec<(me_ui::UiNodeId, f32, f32)> = list
        .iter()
        .filter_map(|(name, t)| tree.iter().find(|(_, n)| &n.name == name).map(|(id, n)| (id, n.computed_rect.width, *t)))
        .collect();
    for (id, w, t) in ids {
        let fill = tree.spawn(
            "SliderFill::fill",
            WidgetKind::Panel,
            UiStyle { width: Some((w * t).max(2.0)), height: Some(3.0), corner_radius: 1.5, fill_color: pk::PINK, absolute_pos: Some([0.0, FIELD_H * 0.5 - 1.5]), ..Default::default() },
        );
        let thumb = tree.spawn(
            "SliderFill::thumb",
            WidgetKind::Panel,
            UiStyle { width: Some(12.0), height: Some(12.0), corner_radius: 6.0, fill_color: pk::HI, absolute_pos: Some([(w * t - 6.0).clamp(0.0, (w - 12.0).max(0.0)), FIELD_H * 0.5 - 6.0]), ..Default::default() },
        );
        tree.add_child(id, fill);
        tree.add_child(id, thumb);
    }
}
