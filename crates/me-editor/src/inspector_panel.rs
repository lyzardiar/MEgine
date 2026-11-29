//! Fully interactive Editable Inspector panel:
//! - Entity header + quick actions (`Focus`, `Dup`, `Snap`, `Del`)
//! - Transform XYZ rows with red/green/blue axis badges, `-`/`+` buttons, and horizontal drag Scrub
//! - MeshRenderer mesh/shading pickers, 6-color swatch palette, and clickable Metallic/Roughness sliders
//! - Light intensity / Camera FOV sliders + `+ Add Component`.

use crate::state::EditorState;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

pub const COLOR_SWATCHES: [(&str, [f32; 4]); 6] = [
    ("Crimson", [0.92, 0.28, 0.24, 1.0]),
    ("Cobalt", [0.24, 0.56, 0.96, 1.0]),
    ("Emerald", [0.22, 0.80, 0.46, 1.0]),
    ("Gold", [0.95, 0.72, 0.24, 1.0]),
    ("Marble", [0.88, 0.86, 0.82, 1.0]),
    ("Obsidian", [0.22, 0.25, 0.30, 1.0]),
];

pub fn build_inspector_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "InspectorPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 8.0,
            gap: 6.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 16.0).max(160.0);

    let hdr = tree.spawn(
        "InspectorHeader",
        WidgetKind::Label {
            text: "INSPECTOR".into(),
            font_size: 11.5,
        },
        UiStyle {
            width: Some(iw),
            height: Some(18.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(panel, hdr);

    let Some(entity) = state.selected else {
        let empty = tree.spawn(
            "InspEmpty",
            WidgetKind::Label {
                text: "Select an entity in Hierarchy or 3D Viewport to edit properties.".into(),
                font_size: 12.0,
            },
            UiStyle {
                width: Some(iw),
                height: Some(44.0),
                padding: 6.0,
                corner_radius: 6.0,
                fill_color: theme.bg_surface,
                text_color: theme.text_muted,
                ..Default::default()
            },
        );
        tree.add_child(panel, empty);
        return panel;
    };

    let ename = app
        .world
        .get::<SceneName>(entity)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| format!("Entity#{}", entity.index()));

    // Entity Title + Action Bar (`Focus`, `Dup`, `Del`)
    let title = tree.spawn(
        "InspEntityName",
        WidgetKind::Label {
            text: format!("● {ename}"),
            font_size: 13.5,
        },
        UiStyle {
            width: Some(iw),
            height: Some(24.0),
            corner_radius: 5.0,
            fill_color: [0.14, 0.20, 0.30, 1.0],
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(panel, title);

    let actions = row(tree, "InspActions", iw, 24.0, 4.0);
    let bw = ((iw - 8.0) / 3.0).max(40.0);
    for (id, lbl, col) in [
        ("InspFocusBtn", "Focus (F)", theme.bg_surface),
        ("InspDupBtn", "Duplicate", theme.bg_surface),
        ("InspDelBtn", "Delete", [0.36, 0.14, 0.16, 1.0]),
    ] {
        let b = small_btn(tree, id, lbl, bw, 22.0, col, theme);
        tree.add_child(actions, b);
    }
    tree.add_child(panel, actions);

    // 1. TRANSFORM Card
    if let Some(tr) = app.world.get::<LocalTransform>(entity) {
        let card = section_card(tree, "InspTransformCard", "TRANSFORM  (drag values or +/-)", iw, 168.0, theme);
        let cw = iw - 12.0;
        add_vec3_editor(tree, card, "Pos", "Pos", tr.translation, cw, theme);
        add_vec3_editor(tree, card, "Scale", "Scale", tr.scale, cw, theme);
        let reset = small_btn(tree, "InspResetTransformBtn", "Reset Transform", cw, 22.0, theme.bg_panel, theme);
        tree.add_child(card, reset);
        tree.add_child(panel, card);
    }

    // 2. MESH RENDERER Card
    if let Some(mr) = app.world.get::<MeshRenderer>(entity) {
        let card = section_card(tree, "InspMeshCard", "MESH & PBR MATERIAL", iw, 214.0, theme);
        let cw = iw - 12.0;

        // Mesh picker
        let mrow = row(tree, "InspMeshRow", cw, 22.0, 4.0);
        let mbw = (cw - 8.0) / 3.0;
        for (id, lbl, mid) in [
            ("MatMesh_0", "Cube", 0),
            ("MatMesh_1", "Sphere", 1),
            ("MatMesh_2", "Plane", 2),
        ] {
            let col = if mr.mesh_id == mid { theme.accent } else { theme.bg_panel };
            let b = small_btn(tree, id, lbl, mbw, 22.0, col, theme);
            tree.add_child(mrow, b);
        }
        tree.add_child(card, mrow);

        // Shading model picker
        let srow = row(tree, "InspShadeRow", cw, 22.0, 4.0);
        for (id, lbl, sid) in [
            ("MatShade_0", "PBR", 0),
            ("MatShade_1", "Toon", 1),
            ("MatShade_2", "Unlit", 2),
        ] {
            let col = if mr.shading_model == sid { theme.accent } else { theme.bg_panel };
            let b = small_btn(tree, id, lbl, mbw, 22.0, col, theme);
            tree.add_child(srow, b);
        }
        tree.add_child(card, srow);

        // 6-color Albedo Swatches
        let crow = row(tree, "InspColorSwatches", cw, 24.0, 4.0);
        let sw = ((cw - 20.0) / 6.0).max(20.0);
        for (idx, &(_, rgba)) in COLOR_SWATCHES.iter().enumerate() {
            let swatch = tree.spawn(
                format!("MatColor_{idx}"),
                WidgetKind::Button {
                    label: String::new(),
                    hovered: false,
                    pressed: false,
                },
                UiStyle {
                    width: Some(sw),
                    height: Some(22.0),
                    corner_radius: 4.0,
                    border_width: 1.0,
                    fill_color: rgba,
                    border_color: [0.85, 0.88, 0.94, 0.6],
                    ..Default::default()
                },
            );
            tree.add_child(crow, swatch);
        }
        tree.add_child(card, crow);

        add_slider_bar(tree, card, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0, cw, theme);
        add_slider_bar(tree, card, "Slider_Roughness", "Roughness", mr.roughness, 0.05, 1.0, cw, theme);
        tree.add_child(panel, card);
    }

    // 3. LIGHT Card
    if let Some(dl) = app.world.get::<DirectionalLight>(entity) {
        let card = section_card(tree, "InspDirLightCard", "DIRECTIONAL LIGHT", iw, 74.0, theme);
        add_slider_bar(tree, card, "Slider_LightIntensity", "Intensity", dl.intensity, 0.0, 10.0, iw - 12.0, theme);
        tree.add_child(panel, card);
    } else if let Some(pl) = app.world.get::<PointLight>(entity) {
        let card = section_card(tree, "InspPtLightCard", "POINT LIGHT", iw, 74.0, theme);
        add_slider_bar(tree, card, "Slider_LightIntensity", "Intensity", pl.intensity, 0.0, 40.0, iw - 12.0, theme);
        tree.add_child(panel, card);
    }

    // 4. CAMERA Card
    if let Some(cam) = app.world.get::<Camera3D>(entity) {
        let card = section_card(tree, "InspCamCard", "CAMERA 3D", iw, 74.0, theme);
        add_slider_bar(tree, card, "Slider_CamFov", "FOV (deg)", cam.fov_y_degrees, 25.0, 110.0, iw - 12.0, theme);
        tree.add_child(panel, card);
    }

    // 5. + Add Component
    let add_row = row(tree, "InspAddCompRow", iw, 24.0, 6.0);
    let half = (iw - 6.0) * 0.5;
    if app.world.get::<MeshRenderer>(entity).is_none() {
        let b = small_btn(tree, "AddComp_Mesh", "+ MeshRenderer", half, 24.0, [0.16, 0.24, 0.36, 1.0], theme);
        tree.add_child(add_row, b);
    }
    if app.world.get::<PointLight>(entity).is_none() {
        let b = small_btn(tree, "AddComp_Light", "+ PointLight", half, 24.0, [0.28, 0.24, 0.14, 1.0], theme);
        tree.add_child(add_row, b);
    }
    tree.add_child(panel, add_row);

    panel
}

fn section_card(
    tree: &mut UiTree,
    name: &str,
    title: &str,
    w: f32,
    h: f32,
    theme: &Theme,
) -> UiNodeId {
    let card = tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 6.0,
            gap: 5.0,
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            ..Default::default()
        },
    );
    let lbl = tree.spawn(
        format!("{name}_Title"),
        WidgetKind::Label {
            text: title.into(),
            font_size: 11.0,
        },
        UiStyle {
            width: Some(w - 12.0),
            height: Some(16.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(card, lbl);
    card
}

fn add_vec3_editor(
    tree: &mut UiTree,
    parent: UiNodeId,
    prefix: &str,
    label: &str,
    val: [f32; 3],
    w: f32,
    theme: &Theme,
) {
    let l = tree.spawn(
        format!("{prefix}_Lbl"),
        WidgetKind::Label {
            text: label.into(),
            font_size: 11.0,
        },
        UiStyle {
            width: Some(w),
            height: Some(14.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    tree.add_child(parent, l);

    let r = row(tree, &format!("{prefix}_Row"), w, 24.0, 4.0);
    let cell_w = ((w - 8.0) / 3.0).max(50.0);
    let axes = [
        ("X", [0.85, 0.24, 0.24, 1.0], val[0]),
        ("Y", [0.22, 0.78, 0.38, 1.0], val[1]),
        ("Z", [0.24, 0.52, 0.95, 1.0], val[2]),
    ];
    for (ax, col, v) in axes {
        let pill = tree.spawn(
            format!("Scrub_{prefix}_{ax}"),
            WidgetKind::Button {
                label: format!("{ax} {v:.2}"),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(cell_w),
                height: Some(22.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: theme.bg_panel,
                border_color: col,
                text_color: theme.text_primary,
                ..Default::default()
            },
        );
        tree.add_child(r, pill);
    }
    tree.add_child(parent, r);
}

#[allow(clippy::too_many_arguments)]
fn add_slider_bar(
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
    let track = tree.spawn(
        id,
        WidgetKind::Button {
            label: format!("{label}: {value:.2}"),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(24.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            text_color: theme.text_primary,
            clip_children: true,
            ..Default::default()
        },
    );
    let fill_w = (w * t).max(2.0);
    let fill = tree.spawn(
        format!("{id}_Fill"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(fill_w),
            height: Some(22.0),
            corner_radius: 3.0,
            fill_color: [0.22, 0.48, 0.86, 0.45],
            ..Default::default()
        },
    );
    tree.add_child(track, fill);
    tree.add_child(parent, track);
}

fn row(tree: &mut UiTree, name: &str, w: f32, h: f32, gap: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(h),
            gap,
            ..Default::default()
        },
    )
}

fn small_btn(
    tree: &mut UiTree,
    name: &str,
    label: &str,
    w: f32,
    h: f32,
    fill: [f32; 4],
    theme: &Theme,
) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Button {
            label: label.into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(w),
            height: Some(h),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: fill,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    )
}
