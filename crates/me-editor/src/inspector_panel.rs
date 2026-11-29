//! Reference-matched Right Dock (`Inspector | Agent` tabs + flat dense Unity/PinK properties
//! + bottom real 3D GPU Material Sphere `Preview` viewport `view_id: 1`).

use crate::agent_panel::build_agent_panel;
use crate::state::{quat_to_euler_deg, EditorState, RightTab};
use crate::viewport_tabs::top_accent_tab;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

pub const COLOR_SWATCHES: [(&str, [f32; 4]); 6] = [
    ("Rose", [0.91, 0.24, 0.54, 1.0]),
    ("Cobalt", [0.24, 0.56, 0.96, 1.0]),
    ("Emerald", [0.18, 0.78, 0.48, 1.0]),
    ("Gold", [0.95, 0.72, 0.24, 1.0]),
    ("Marble", [0.88, 0.87, 0.84, 1.0]),
    ("Obsidian", [0.20, 0.23, 0.29, 1.0]),
];

const TAB_BAR_BG: [f32; 4] = [0.056, 0.062, 0.082, 1.0];
const SEC_HDR_BG: [f32; 4] = [0.095, 0.104, 0.136, 1.0];
const INPUT_BG: [f32; 4] = [0.046, 0.052, 0.070, 1.0];

pub fn build_right_inspector_dock(
    tree: &mut UiTree,
    theme: &Theme,
    app: &App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let dock = tree.spawn(
        "RightInspectorDock",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            fill_color: theme.bg_panel,
            clip_children: true,
            ..Default::default()
        },
    );

    let tab_bar = tree.spawn(
        "RightTabBar",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(28.0), gap: 1.0, fill_color: TAB_BAR_BG, ..Default::default() },
    );
    let t_insp = top_accent_tab(tree, "RightTab_Inspector", "Inspector", 86.0, 28.0, state.right_tab == RightTab::Inspector, theme);
    let t_agent = top_accent_tab(tree, "RightTab_Agent", "Agent", 70.0, 28.0, state.right_tab == RightTab::Agent, theme);
    let sp = tree.spawn("RightTabSpacer", WidgetKind::Panel, UiStyle { width: Some((w - 186.0).max(8.0)), height: Some(28.0), ..Default::default() });
    let focus_btn = tree.spawn(
        "InspFocusBtn",
        WidgetKind::Button { label: "F".into(), hovered: false, pressed: false },
        UiStyle { width: Some(24.0), height: Some(22.0), fill_color: [0.0; 4], text_color: theme.text_muted, ..Default::default() },
    );
    for c in [t_insp, t_agent, sp, focus_btn] {
        tree.add_child(tab_bar, c);
    }
    tree.add_child(dock, tab_bar);

    let avail_h = (h - 28.0).max(120.0);
    if state.right_tab == RightTab::Agent {
        let agent = build_agent_panel(tree, state, w, avail_h);
        tree.add_child(dock, agent);
        return dock;
    }

    let preview_h = if state.fold_preview { 24.0 } else { 184.0f32.min((avail_h * 0.28).max(130.0)) };
    let props_h = (avail_h - preview_h).max(160.0);
    let props = tree.spawn(
        "InspectorPropsScroll",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(props_h), gap: 0.0, clip_children: true, ..Default::default() },
    );

    if let Some(entity) = state.selected {
        build_entity_properties(tree, props, theme, app, state, entity, w);
    } else {
        let empty = tree.spawn(
            "InspEmpty",
            WidgetKind::Label { text: "  Select an entity in Hierarchy or Viewport.".into(), font_size: 12.0 },
            UiStyle { width: Some(w), height: Some(36.0), padding: 8.0, text_color: theme.text_muted, ..Default::default() },
        );
        tree.add_child(props, empty);
    }
    tree.add_child(dock, props);

    let prev_box = tree.spawn(
        "MaterialPreviewDock",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(preview_h),
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.bg_canvas,
            clip_children: true,
            ..Default::default()
        },
    );
    let prev_hdr = tree.spawn(
        "Fold_Preview",
        WidgetKind::Button {
            label: if state.fold_preview { ">  Preview" } else { "v  Preview" }.into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(w),
            height: Some(24.0),
            fill_color: SEC_HDR_BG,
            text_color: theme.text_primary,
            text_align_left: true,
            ..Default::default()
        },
    );
    tree.add_child(prev_box, prev_hdr);
    if !state.fold_preview {
        let vp_slot = tree.spawn(
            "material_preview_view",
            WidgetKind::ViewportSlot { view_id: 1, title: "Preview".into() },
            UiStyle { width: Some(w), height: Some((preview_h - 24.0).max(64.0)), fill_color: INPUT_BG, ..Default::default() },
        );
        tree.add_child(prev_box, vp_slot);
    }
    tree.add_child(dock, prev_box);
    dock
}

fn build_entity_properties(
    tree: &mut UiTree,
    parent: UiNodeId,
    theme: &Theme,
    app: &App,
    state: &EditorState,
    entity: me_ecs::Entity,
    w: f32,
) {
    let ename = app
        .world
        .get::<SceneName>(entity)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| format!("Entity#{}", entity.index()));
    let iw = (w - 14.0).max(180.0);

    // 1. Entity Identity Header (`[v]` + Name + Tag / Layer)
    let id_sec = flat_section_body(tree, "InspIdentitySec", w, 52.0);
    let r1 = row(tree, "InspNameRow", iw, 20.0, 5.0);
    add_checkbox(tree, r1, "InspActiveChk", true, theme);
    let name_box = tree.spawn(
        "InspEntityName",
        WidgetKind::Label { text: format!(" {ename}"), font_size: 12.0 },
        UiStyle {
            width: Some((iw - 24.0).max(90.0)),
            height: Some(20.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: INPUT_BG,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(r1, name_box);
    tree.add_child(id_sec, r1);

    let r2 = row(tree, "InspTagLayerRow", iw, 20.0, 6.0);
    let half_v = ((iw - 76.0) * 0.5).max(52.0);
    add_muted_lbl(tree, r2, "TagLbl", "Tag", 24.0, theme);
    add_field_chip(tree, r2, "TagVal", "Prop v", half_v, theme);
    add_muted_lbl(tree, r2, "LayerLbl", "Layer", 34.0, theme);
    add_field_chip(tree, r2, "LayerVal", "Default v", half_v, theme);
    tree.add_child(id_sec, r2);
    tree.add_child(parent, id_sec);

    // 2. Transform (`Position` / `Rotation` / `Scale`)
    if let Some(tr) = app.world.get::<LocalTransform>(entity) {
        let open = !state.fold_transform;
        add_section_header(tree, parent, "Fold_Transform", "Transform", open, Some(("InspResetTransformBtn", "Reset")), w, theme);
        if open {
            let sec = flat_section_body(tree, "InspTransformBody", w, 74.0);
            let rot_deg = quat_to_euler_deg(tr.rotation);
            add_vec3_line(tree, sec, "Pos", "Position", tr.translation, iw, theme);
            add_vec3_line(tree, sec, "Rot", "Rotation", rot_deg, iw, theme);
            add_vec3_line(tree, sec, "Scale", "Scale", tr.scale, iw, theme);
            tree.add_child(parent, sec);
        }
    }

    // 3. Mesh Filter + Mesh Renderer + Embedded Material Surface Inputs
    if let Some(mr) = app.world.get::<MeshRenderer>(entity) {
        let open_mf = !state.fold_mesh_filter;
        add_section_header(tree, parent, "Fold_MeshFilter", "Mesh Filter", open_mf, None, w, theme);
        if open_mf {
            let sec = flat_section_body(tree, "InspMeshFilterBody", w, 28.0);
            let r = row(tree, "InspMeshRow", iw, 20.0, 4.0);
            add_muted_lbl(tree, r, "MeshLbl", "Mesh", 52.0, theme);
            let bw = ((iw - 64.0) / 3.0).max(40.0);
            for (id, lbl, mid) in [("MatMesh_0", "Cube", 0), ("MatMesh_1", "Sphere", 1), ("MatMesh_2", "Plane", 2)] {
                let active = mr.mesh_id == mid;
                let b = tree.spawn(
                    id,
                    WidgetKind::Button { label: lbl.into(), hovered: false, pressed: false },
                    UiStyle {
                        width: Some(bw),
                        height: Some(20.0),
                        corner_radius: 3.0,
                        border_width: 1.0,
                        fill_color: if active { state.accent.soft_tint() } else { INPUT_BG },
                        border_color: if active { theme.accent } else { theme.border },
                        text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_muted },
                        ..Default::default()
                    },
                );
                tree.add_child(r, b);
            }
            tree.add_child(sec, r);
            tree.add_child(parent, sec);
        }

        let open_mr = !state.fold_mesh;
        add_section_header(tree, parent, "Fold_Mesh", "Mesh Renderer", open_mr, None, w, theme);
        if open_mr {
            let sec = flat_section_body(tree, "InspMeshRendBody", w, 72.0);
            let r1 = row(tree, "CastRow", iw, 20.0, 6.0);
            add_muted_lbl(tree, r1, "CastLbl", "Cast Shadows", 96.0, theme);
            add_field_chip(tree, r1, "ToggleCastShadowsBtn", if state.cast_shadows { "On v" } else { "Off v" }, iw - 102.0, theme);
            tree.add_child(sec, r1);

            let r2 = row(tree, "RecvRow", iw, 20.0, 6.0);
            add_muted_lbl(tree, r2, "RecvLbl", "Receive Shadows", 96.0, theme);
            add_checkbox(tree, r2, "ToggleRecvShadowsBtn", state.receive_shadows, theme);
            tree.add_child(sec, r2);

            let r3 = row(tree, "MatElRow", iw, 20.0, 6.0);
            add_muted_lbl(tree, r3, "MatElLbl", "Element 0", 96.0, theme);
            let mat_name = if mr.albedo_tex > 0 { format!("TexMat_{:02}.mat", mr.albedo_tex) } else { "Standard_PBR.mat".into() };
            add_field_chip(tree, r3, "CycleShaderBtn", &mat_name, iw - 102.0, theme);
            tree.add_child(sec, r3);
            tree.add_child(parent, sec);
        }

        let open_mat = !state.fold_material;
        let shader_name = match mr.shading_model {
            1 => "Toon Cel v",
            2 => "Unlit v",
            _ => "Standard PBR v",
        };
        add_section_header(tree, parent, "Fold_Material", "Surface Inputs (Material)", open_mat, None, w, theme);
        if open_mat {
            let sec = flat_section_body(tree, "InspMatBody", w, 138.0);
            let sr = row(tree, "ShaderRow", iw, 20.0, 6.0);
            add_muted_lbl(tree, sr, "ShaderLbl", "Shader", 72.0, theme);
            add_field_chip(tree, sr, "CycleShaderBtn", shader_name, iw - 78.0, theme);
            tree.add_child(sec, sr);

            let ar = row(tree, "AlbedoRow", iw, 18.0, 6.0);
            add_muted_lbl(tree, ar, "AlbedoLbl", "Albedo", 72.0, theme);
            let bar = tree.spawn(
                "InspAlbedoBar",
                WidgetKind::Panel,
                UiStyle {
                    width: Some((iw - 78.0).max(50.0)),
                    height: Some(17.0),
                    corner_radius: 3.0,
                    border_width: 1.0,
                    fill_color: mr.base_color,
                    border_color: [0.85, 0.88, 0.94, 0.45],
                    ..Default::default()
                },
            );
            tree.add_child(ar, bar);
            tree.add_child(sec, ar);

            let swr = row(tree, "SwatchesRow", iw, 15.0, 4.0);
            add_muted_lbl(tree, swr, "SwatchPad", "", 72.0, theme);
            let sw = ((iw - 78.0 - 20.0) / 6.0).max(16.0);
            for (idx, &(_, rgba)) in COLOR_SWATCHES.iter().enumerate() {
                let s = tree.spawn(
                    format!("MatColor_{idx}"),
                    WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                    UiStyle { width: Some(sw), height: Some(14.0), corner_radius: 2.0, border_width: 1.0, fill_color: rgba, border_color: theme.border, ..Default::default() },
                );
                tree.add_child(swr, s);
            }
            tree.add_child(sec, swr);

            add_inline_slider(tree, sec, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0, iw, theme);
            add_inline_slider(tree, sec, "Slider_Roughness", "Roughness", mr.roughness, 0.05, 1.0, iw, theme);

            let nr = row(tree, "NormalRow", iw, 20.0, 6.0);
            add_muted_lbl(tree, nr, "NormLbl", "Normal Map", 72.0, theme);
            let norm_txt = if mr.normal_tex > 0 { format!("Normal_Tex_{:02}", mr.normal_tex) } else { "Flat_Normal (Default)".into() };
            add_field_chip(tree, nr, "NormalSlot", &norm_txt, iw - 78.0, theme);
            tree.add_child(sec, nr);
            tree.add_child(parent, sec);
        }
    }

    // 4. Light / Camera sections
    if let Some(dl) = app.world.get::<DirectionalLight>(entity) {
        let open = !state.fold_light;
        add_section_header(tree, parent, "Fold_Light", "Directional Light", open, None, w, theme);
        if open {
            let sec = flat_section_body(tree, "InspDirLightBody", w, 30.0);
            add_inline_slider(tree, sec, "Slider_LightIntensity", "Intensity", dl.intensity, 0.0, 10.0, iw, theme);
            tree.add_child(parent, sec);
        }
    } else if let Some(pl) = app.world.get::<PointLight>(entity) {
        let open = !state.fold_light;
        add_section_header(tree, parent, "Fold_Light", "Point Light", open, None, w, theme);
        if open {
            let sec = flat_section_body(tree, "InspPtLightBody", w, 30.0);
            add_inline_slider(tree, sec, "Slider_LightIntensity", "Intensity", pl.intensity, 0.0, 40.0, iw, theme);
            tree.add_child(parent, sec);
        }
    }
    if let Some(cam) = app.world.get::<Camera3D>(entity) {
        add_section_header(tree, parent, "Fold_Light", "Camera 3D", true, None, w, theme);
        let sec = flat_section_body(tree, "InspCamBody", w, 30.0);
        add_inline_slider(tree, sec, "Slider_CamFov", "Field of View", cam.fov_y_degrees, 25.0, 110.0, iw, theme);
        tree.add_child(parent, sec);
    }

    // 5. Flat Understated Unity `Add Component` Button
    let add_wrap = flat_section_body(tree, "InspAddWrap", w, 34.0);
    let add_btn = tree.spawn(
        "OpenAddCompBtn",
        WidgetKind::Button { label: "Add Component".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(iw),
            height: Some(24.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(add_wrap, add_btn);
    tree.add_child(parent, add_wrap);
}

#[allow(clippy::too_many_arguments)]
fn add_section_header(
    tree: &mut UiTree,
    parent: UiNodeId,
    fold_id: &str,
    title: &str,
    open: bool,
    right_action: Option<(&str, &str)>,
    w: f32,
    theme: &Theme,
) {
    let hdr = tree.spawn(
        format!("{fold_id}_Bar"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(24.0),
            padding: 3.0,
            gap: 4.0,
            border_width: 1.0,
            fill_color: SEC_HDR_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let caret = if open { "v" } else { ">" };
    let tw = if right_action.is_some() { (w - 58.0).max(90.0) } else { (w - 10.0).max(90.0) };
    let btn = tree.spawn(
        fold_id,
        WidgetKind::Button { label: format!("{caret}  {title}"), hovered: false, pressed: false },
        UiStyle { width: Some(tw), height: Some(18.0), fill_color: [0.0; 4], text_color: theme.text_primary, text_align_left: true, ..Default::default() },
    );
    tree.add_child(hdr, btn);
    if let Some((aid, albl)) = right_action {
        let rb = tree.spawn(
            aid,
            WidgetKind::Button { label: albl.into(), hovered: false, pressed: false },
            UiStyle { width: Some(44.0), height: Some(18.0), corner_radius: 3.0, fill_color: theme.bg_surface, text_color: theme.text_muted, ..Default::default() },
        );
        tree.add_child(hdr, rb);
    }
    tree.add_child(parent, hdr);
}

fn add_vec3_line(tree: &mut UiTree, parent: UiNodeId, prefix: &str, label: &str, val: [f32; 3], w: f32, theme: &Theme) {
    let r = row(tree, &format!("{prefix}_Row"), w, 20.0, 4.0);
    add_muted_lbl(tree, r, &format!("{prefix}_Lbl"), label, 52.0, theme);
    let pair_w = ((w - 52.0 - 12.0) / 3.0).max(52.0);
    let box_w = (pair_w - 16.0).max(36.0);
    for (ax, col, v) in [
        ("X", [0.86, 0.28, 0.30, 1.0], val[0]),
        ("Y", [0.22, 0.78, 0.42, 1.0], val[1]),
        ("Z", [0.26, 0.56, 0.96, 1.0], val[2]),
    ] {
        let ax_lbl = tree.spawn(
            format!("{prefix}_{ax}_Ax"),
            WidgetKind::Label { text: ax.into(), font_size: 11.0 },
            UiStyle { width: Some(14.0), height: Some(20.0), text_color: col, ..Default::default() },
        );
        let slot = tree.spawn(
            format!("Scrub_{prefix}_{ax}"),
            WidgetKind::Button { label: format!("{v:.2}"), hovered: false, pressed: false },
            UiStyle {
                width: Some(box_w),
                height: Some(20.0),
                corner_radius: 3.0,
                border_width: 1.0,
                fill_color: INPUT_BG,
                border_color: theme.border,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(r, ax_lbl);
        tree.add_child(r, slot);
    }
    tree.add_child(parent, r);
}

#[allow(clippy::too_many_arguments)]
fn add_inline_slider(
    tree: &mut UiTree,
    parent: UiNodeId,
    id: &str,
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    w: f32,
    theme: &Theme,
) {
    let t = ((value - min) / (max - min).max(1e-4)).clamp(0.0, 1.0);
    let r = row(tree, &format!("{id}_Row"), w, 20.0, 6.0);
    add_muted_lbl(tree, r, &format!("{id}_Lbl"), label, 72.0, theme);

    let slider_w = (w - 72.0 - 44.0 - 12.0).max(60.0);
    let hit = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(slider_w), height: Some(20.0), ..Default::default() });
    let track = tree.spawn(
        format!("{id}_Track"),
        WidgetKind::Panel,
        UiStyle { width: Some(slider_w), height: Some(4.0), corner_radius: 2.0, fill_color: INPUT_BG, border_width: 1.0, border_color: theme.border, absolute_pos: Some([0.0, 8.0]), ..Default::default() },
    );
    let fill = tree.spawn(
        format!("{id}_Fill"),
        WidgetKind::Panel,
        UiStyle { width: Some((slider_w * t).max(3.0)), height: Some(4.0), corner_radius: 2.0, fill_color: theme.accent, absolute_pos: Some([0.0, 8.0]), ..Default::default() },
    );
    let thumb_x = (t * (slider_w - 10.0)).clamp(0.0, (slider_w - 10.0).max(0.0));
    let thumb = tree.spawn(
        format!("{id}_Thumb"),
        WidgetKind::Panel,
        UiStyle { width: Some(10.0), height: Some(10.0), corner_radius: 5.0, fill_color: [0.97, 0.98, 1.0, 1.0], absolute_pos: Some([thumb_x, 5.0]), ..Default::default() },
    );
    tree.add_child(hit, track);
    tree.add_child(hit, fill);
    tree.add_child(hit, thumb);
    tree.add_child(r, hit);

    let val_box = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Button { label: format!("{value:.2}"), hovered: false, pressed: false },
        UiStyle { width: Some(44.0), height: Some(20.0), corner_radius: 3.0, border_width: 1.0, fill_color: INPUT_BG, border_color: theme.border, text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(r, val_box);
    tree.add_child(parent, r);
}

fn flat_section_body(tree: &mut UiTree, name: &str, w: f32, h: f32) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), padding: 6.0, gap: 4.0, ..Default::default() })
}

fn add_checkbox(tree: &mut UiTree, parent: UiNodeId, id: &str, checked: bool, theme: &Theme) {
    let n = tree.spawn(
        id,
        WidgetKind::Button { label: if checked { "v" } else { "" }.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(18.0),
            height: Some(18.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: if checked { [0.22, 0.10, 0.16, 1.0] } else { INPUT_BG },
            border_color: if checked { theme.accent } else { theme.border },
            text_color: theme.accent,
            ..Default::default()
        },
    );
    tree.add_child(parent, n);
}

fn add_muted_lbl(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, w: f32, theme: &Theme) {
    let n = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.0 }, UiStyle { width: Some(w), height: Some(20.0), text_color: theme.text_muted, ..Default::default() });
    tree.add_child(parent, n);
}

fn add_field_chip(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, w: f32, theme: &Theme) {
    let n = tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(20.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: INPUT_BG,
            border_color: theme.border,
            text_color: theme.text_primary,
            text_align_left: true,
            ..Default::default()
        },
    );
    tree.add_child(parent, n);
}

fn row(tree: &mut UiTree, name: &str, w: f32, h: f32, gap: f32) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(h), gap, ..Default::default() })
}
