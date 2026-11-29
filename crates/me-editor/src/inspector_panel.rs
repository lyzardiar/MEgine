//! Unity-aligned Right Panel (`INSPECTOR | LIGHTING | CHAT` + Inspector Lock padlock):
//! - Unity Entity Header: `[x] Active`, editable Name input, `[ ] Static`, `Tag v`, `Layer v`
//! - `Transform` (Position / Rotation / Scale with click-to-type & drag-scrub, uniform scale lock, Reset)
//! - `MeshRenderer`, `Camera`, `DirectionalLight`, `PointLight`, plus Physics/Audio/Timeline via `inspector_components`
//! - Asset Inspector when an asset is focused in Project/Assets
//! - Collapsible Live GPU 3D Material Preview (`view_id: 1`) at the bottom of the Inspector.

use crate::insp_widgets::{
    checkbox_box, checkbox_row, color_swatch_btn, component_header, field_box, fmt_num,
    picker_field, prop_row, readonly_field, section_body, slider_row, FIELD_H,
};
use crate::inspector_components::{build_asset_inspector, build_extended_components};
use crate::kit;
use crate::lighting_panel::build_lighting_panel;
use crate::state::{
    layer_name, quat_to_euler_deg, EditorState, FocusPanel, FocusedInput, OpenMenu, RightTab,
};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::{SceneActive, SceneLayer, SceneName, SceneStatic, SceneTag};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const TABS_H: f32 = 34.0;
const PREVIEW_HDR_H: f32 = 26.0;
const PREVIEW_VP_H: f32 = 148.0;

pub type ChatBuilder = fn(&mut UiTree, &EditorState, f32, f32) -> UiNodeId;

pub fn build_right_panel(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    w: f32,
    h: f32,
    chat: Option<ChatBuilder>,
) -> UiNodeId {
    let p = tree.spawn(
        "RightPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            corner_radius: 0.0,
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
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
                UiStyle { width: Some(tw), height: Some(1.0), fill_color: pk::PINK, corner_radius: 0.0, absolute_pos: Some([0.0, TABS_H - 7.0]), ..Default::default() },
            );
            tree.add_child(b, u);
        }
        tree.add_child(tabs, b);
    }
    let sp = kit::spacer(tree, "RightTabs::sp");
    tree.add_child(tabs, sp);
    if state.right_tab == RightTab::Inspector {
        let lock = kit::icon_btn(
            tree,
            state,
            "InspLockBtn",
            if state.inspector_locked { ic::LOCK } else { ic::LOCK_OPEN },
            24.0,
            13.0,
            state.inspector_locked,
            if state.inspector_locked { pk::PINK } else { pk::MUTED },
        );
        tree.add_child(tabs, lock);
    } else if state.right_tab == RightTab::Chat {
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
        None if state.right_tab == RightTab::Lighting => build_lighting_panel(tree, app, state, w, body_h),
        None => build_inspector(tree, app, state, w, body_h),
    };
    tree.add_child(p, body);
    p
}

fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    // Asset Inspector mode when user focuses Project/Assets and has an asset selected (unless locked).
    if !state.inspector_locked
        && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets)
        && let Some(ref asset_path) = state.selected_asset
    {
        return build_asset_inspector(tree, state, asset_path, w, h);
    }

    let sel = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok());
    let has_mesh = sel.is_some_and(|e| app.world.get::<MeshRenderer>(e).is_some());
    let preview_h = if has_mesh {
        if state.show_material_preview { PREVIEW_HDR_H + PREVIEW_VP_H + 1.0 } else { PREVIEW_HDR_H + 1.0 }
    } else {
        0.0
    };
    let scroll_h = (h - preview_h).max(80.0);

    let outer = tree.spawn(
        "InspectorOuter",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    );

    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(scroll_h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let Some(e) = sel else {
        let pad = kit::fixed(tree, "InspEmpty::pad", 1.0, (h * 0.32).max(20.0));
        tree.add_child(body, pad);
        for (id, s, c) in [("InspEmpty::t", "No selection", pk::TEXT), ("InspEmpty::s", "Select a GameObject or Asset", pk::MUTED)] {
            let t = tree.spawn(
                id,
                WidgetKind::Label { text: s.into(), font_size: 12.5 },
                UiStyle { height: Some(22.0), text_color: c, text_align: TextAlign::Center, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(body, t);
        }
        tree.add_child(outer, body);
        return outer;
    };

    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, corner_radius: 0.0, absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), width: Some(w), ..Default::default() },
    );

    // Unity Header Row 1: [x] Active | Icon | Editable Name | [ ] Static
    let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let active = app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
    let is_static = app.world.get::<SceneStatic>(e).map(|s| s.0).unwrap_or(false);
    let hdr = kit::row(tree, "InspNameRow", 36.0, 6.0, [10.0, 10.0]);
    let act_cb = checkbox_box(tree, "InspActiveToggle", active);
    tree.add_child(hdr, act_cb);
    let (glyph, color) = node_icon(app, e);
    let i = kit::icon(tree, "InspNameRow::ic", glyph, 14.0, color);
    tree.add_child(hdr, i);
    let editing_name = state.focused_input == FocusedInput::InspectorName;
    if editing_name {
        let inp = tree.spawn(
            "InspEntityName",
            WidgetKind::TextInput {
                value: state.insp_name_draft.clone(),
                placeholder: "Name".into(),
                focused: true,
                ime_preedit: state.ime_preedit.clone(),
            },
            UiStyle {
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: pk::PINK,
                fill_color: pk::INPUT,
                text_color: pk::WHITE,
                text_align: TextAlign::Left,
                font_size: 12.5,
                pad: Some([8.0, 0.0, 6.0, 0.0]),
                ..Default::default()
            },
        );
        tree.add_child(hdr, inp);
    } else {
        let field = field_box(tree, "InspEntityName", state.hovered == "InspEntityName");
        let t = kit::text_grow(tree, "InspEntityName::lbl", &name, 12.5, pk::HI, FontKind::Sans);
        tree.add_child(field, t);
        tree.add_child(hdr, field);
    }
    let st_cb = checkbox_box(tree, "InspStaticToggle", is_static);
    tree.add_child(hdr, st_cb);
    let st_lbl = kit::text(tree, "InspStaticToggle::lbl", "Static", 11.0, if is_static { pk::HI } else { pk::MUTED }, FontKind::Sans, None);
    tree.add_child(hdr, st_lbl);
    tree.add_child(content, hdr);

    // Unity Header Row 2: Tag dropdown | Layer dropdown
    let tag_str = app.world.get::<SceneTag>(e).map(|t| if t.0.is_empty() { "Untagged" } else { t.0.as_str() }).unwrap_or("Untagged");
    let layer_str = layer_name(app.world.get::<SceneLayer>(e).map(|l| l.0).unwrap_or(0));
    let meta = kit::row(tree, "InspTagLayerRow", 30.0, 6.0, [10.0, 10.0]);
    let tl = kit::text(tree, "InspTag::l", "Tag", 11.5, pk::MUTED, FontKind::Sans, None);
    tree.add_child(meta, tl);
    let tf = picker_field(tree, state, "InspTagPick", None, tag_str, state.open_menu == OpenMenu::TagPick);
    tree.add_child(meta, tf);
    let ll = kit::text(tree, "InspLayer::l", "Layer", 11.5, pk::MUTED, FontKind::Sans, None);
    tree.add_child(meta, ll);
    let lf = picker_field(tree, state, "InspLayerPick", None, layer_str, state.open_menu == OpenMenu::LayerPick);
    tree.add_child(meta, lf);
    tree.add_child(content, meta);

    // Transform component
    if let Some(tr) = app.world.get::<LocalTransform>(e) {
        let open = !state.fold_transform;
        component_header(
            tree,
            state,
            content,
            "Fold_Transform",
            Some((ic::MOVE, pk::IC_NODE)),
            "Transform",
            open,
            Some(("InspResetTransformBtn", ic::REFRESH_CW)),
        );
        if open {
            let sec = section_body(tree, "InspTransformBody");
            vec3_row(tree, state, sec, "Pos", "Position", tr.translation, false);
            vec3_row(tree, state, sec, "Rot", "Rotation", quat_to_euler_deg(tr.rotation), false);
            vec3_row(tree, state, sec, "Scale", "Scale", tr.scale, true);
            tree.add_child(content, sec);
        }
    }

    // MeshRenderer component
    if let Some(mr) = app.world.get::<MeshRenderer>(e) {
        let open = !state.fold_mesh;
        component_header(
            tree,
            state,
            content,
            "Fold_Mesh",
            Some((ic::HEXAGON, pk::IC_MESH)),
            "Mesh Renderer",
            open,
            Some(("RemComp_Mesh", ic::TRASH_2)),
        );
        if open {
            let sec = section_body(tree, "InspMeshBody");
            let mesh_name = match mr.mesh_id { 0 => "Cube".to_owned(), 1 => "Sphere".to_owned(), 2 => "Plane".to_owned(), n => format!("Mesh #{n}") };
            let r = prop_row(tree, sec, "MeshRow", "Mesh");
            let f = picker_field(tree, state, "InspMeshField", Some((ic::HEXAGON, pk::IC_MESH)), &mesh_name, state.open_menu == OpenMenu::MeshPick);
            tree.add_child(r, f);
            let shader = match mr.shading_model { 1 => "Toon", 2 => "Unlit", _ => "Standard PBR" };
            let r = prop_row(tree, sec, "ShaderRow", "Shader");
            let f = picker_field(tree, state, "CycleShaderBtn", None, shader, state.open_menu == OpenMenu::ShaderPick);
            tree.add_child(r, f);
            let r = prop_row(tree, sec, "AlbedoRow", "Base Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_Base", mr.base_color);
            tree.add_child(r, sw);
            let r = prop_row(tree, sec, "EmissiveRow", "Emission");
            let sw = color_swatch_btn(tree, state, "OpenColor_Emissive", [mr.emissive[0], mr.emissive[1], mr.emissive[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0);
            slider_row(tree, sec, "Slider_Roughness", "Roughness", mr.roughness, 0.05, 1.0);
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
            tree.add_child(content, sec);
        }
    }

    // DirectionalLight / PointLight components
    if let Some(dl) = app.world.get::<DirectionalLight>(e) {
        let open = !state.fold_light;
        component_header(tree, state, content, "Fold_Light", Some((ic::SUN, pk::IC_LIGHT)), "Directional Light", open, Some(("RemComp_DirLight", ic::TRASH_2)));
        if open {
            let sec = section_body(tree, "InspDirLightBody");
            let r = prop_row(tree, sec, "LightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_Light", [dl.color[0], dl.color[1], dl.color[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_LightIntensity", "Intensity", dl.intensity, 0.0, 10.0);
            checkbox_row(tree, sec, "DirLightShadowsToggle", "Cast Shadows", dl.cast_shadows);
            tree.add_child(content, sec);
        }
    } else if let Some(pl) = app.world.get::<PointLight>(e) {
        let open = !state.fold_light;
        component_header(tree, state, content, "Fold_Light", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "Point Light", open, Some(("RemComp_PointLight", ic::TRASH_2)));
        if open {
            let sec = section_body(tree, "InspPtLightBody");
            let r = prop_row(tree, sec, "LightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_Light", [pl.color[0], pl.color[1], pl.color[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_LightIntensity", "Intensity", pl.intensity, 0.0, 40.0);
            slider_row(tree, sec, "Slider_LightRange", "Range", pl.range, 0.5, 60.0);
            tree.add_child(content, sec);
        }
    }

    // Camera component
    if let Some(cam) = app.world.get::<Camera3D>(e) {
        let open = !state.fold_camera;
        component_header(tree, state, content, "Fold_Camera", Some((ic::VIDEO, pk::IC_CAMERA)), "Camera", open, Some(("RemComp_Camera", ic::TRASH_2)));
        if open {
            let sec = section_body(tree, "InspCamBody");
            checkbox_row(tree, sec, "CamActiveToggle", "Main Active", cam.active);
            let r = prop_row(tree, sec, "CamClearRow", "Background");
            let sw = color_swatch_btn(tree, state, "OpenColor_Camera", cam.clear_color);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_CamFov", "Field of View", cam.fov_y_degrees, 20.0, 120.0);
            slider_row(tree, sec, "Slider_CamNear", "Near Clip", cam.near, 0.02, 5.0);
            slider_row(tree, sec, "Slider_CamFar", "Far Clip", cam.far, 20.0, 2000.0);
            tree.add_child(content, sec);
        }
    }

    // Physics / Audio / Timeline components
    build_extended_components(tree, app, state, content, e);

    // + Add Component button
    let sep = kit::hline(tree, "InspAddSep");
    tree.add_child(content, sep);
    let wrap = kit::row(tree, "InspAddWrap", 50.0, 0.0, [14.0, 14.0]);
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
    tree.add_child(outer, body);

    // Collapsible Live 3D Material Preview drawer at the bottom of Inspector!
    if has_mesh {
        let pl = kit::hline(tree, "MatPreview::line");
        tree.add_child(outer, pl);
        let phdr = kit::section_header(tree, state, "ToggleMatPreviewBtn", "MATERIAL PREVIEW", state.show_material_preview, &[]);
        tree.add_child(outer, phdr);
        if state.show_material_preview {
            let pvp = tree.spawn(
                "MaterialPreviewViewport",
                WidgetKind::ViewportSlot { view_id: 1, title: "MaterialPreview".into() },
                UiStyle { width: Some(w), height: Some(PREVIEW_VP_H), corner_radius: 0.0, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(outer, pvp);
        }
    }
    outer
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

fn vec3_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, label: &str, v: [f32; 3], scale_lock: bool) {
    let r = prop_row(tree, parent, &format!("{prefix}_Row"), label);
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1]), ("Z", pk::AXIS_Z, v[2])] {
        let field_key = format!("{prefix}_{ax}");
        let id = format!("Scrub_{field_key}");
        let editing = state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(field_key.as_str());
        let f = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                gap: 4.0,
                pad: Some([5.0, 0.0, 4.0, 0.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: if editing { pk::PINK } else { pk::INPUT_BORDER },
                fill_color: pk::INPUT,
                align_items: Some(Align::Center),
                ..Default::default()
            },
        );
        let a = kit::text(tree, format!("{id}::ax"), ax, 10.5, color, FontKind::SansSemibold, None);
        tree.add_child(f, a);
        if editing {
            let inp = tree.spawn(
                format!("{id}::inp"),
                WidgetKind::TextInput {
                    value: state.numeric_draft.clone(),
                    placeholder: "0".into(),
                    focused: true,
                    ime_preedit: state.ime_preedit.clone(),
                },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(20.0), text_color: pk::WHITE, text_align: TextAlign::Left, font_size: 12.0, ..Default::default() },
            );
            tree.add_child(f, inp);
        } else {
            let txt = fmt_num(val);
            let t = kit::text_grow(tree, format!("{id}::v"), &txt, 12.0, pk::HI, FontKind::Sans);
            tree.add_child(f, t);
        }
        tree.add_child(r, f);
    }
    if scale_lock {
        let lb = kit::icon_btn(
            tree,
            state,
            "InspUniformScaleBtn",
            if state.uniform_scale_lock { ic::LOCK } else { ic::LOCK_OPEN },
            20.0,
            11.0,
            state.uniform_scale_lock,
            if state.uniform_scale_lock { pk::PINK } else { pk::MUTED },
        );
        tree.add_child(r, lb);
    }
}
