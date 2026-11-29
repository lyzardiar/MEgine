//! Cocos PinK × Unity Editable Inspector panel:
//! - Tab header + Unity-style Active `[v]` / Name / Tag / Layer identity strip
//! - Collapsible component cards (`Transform`, `MeshRenderer`, `Light`, `Camera3D`)
//! - Embedded RGB left-stripe Vec3 drag-scrub slots (`X` red / `Y` green / `Z` blue)
//! - Fine-track sliders with glowing accent fill + circular thumb dot
//! - Full-width Albedo color bar + 6 material swatches + wide `+ Add Component` popover trigger.

use crate::state::EditorState;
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

const HEADER_STRIP: [f32; 4] = [0.058, 0.064, 0.084, 1.0];
const SLOT_BG: [f32; 4] = [0.048, 0.054, 0.072, 1.0];
const CARD_HDR_BG: [f32; 4] = [0.125, 0.138, 0.178, 1.0];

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
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );

    // Top Tab Strip
    let tab_bar = tree.spawn(
        "InspectorTabBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(30.0),
            padding: 4.0,
            gap: 4.0,
            fill_color: HEADER_STRIP,
            ..Default::default()
        },
    );
    let tab_pill = tree.spawn(
        "InspectorTabLabel",
        WidgetKind::Button {
            label: "Inspector".into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(84.0),
            height: Some(22.0),
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.accent,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(tab_bar, tab_pill);
    tree.add_child(panel, tab_bar);

    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some((h - 30.0).max(100.0)),
            padding: 8.0,
            gap: 7.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 16.0).max(160.0);

    let Some(entity) = state.selected else {
        let empty = tree.spawn(
            "InspEmpty",
            WidgetKind::Label {
                text: "Select an entity in Hierarchy or 3D Viewport to inspect components.".into(),
                font_size: 12.0,
            },
            UiStyle {
                width: Some(iw),
                height: Some(46.0),
                padding: 8.0,
                corner_radius: 6.0,
                fill_color: theme.bg_surface,
                text_color: theme.text_muted,
                ..Default::default()
            },
        );
        tree.add_child(body, empty);
        tree.add_child(panel, body);
        return panel;
    };

    let ename = app
        .world
        .get::<SceneName>(entity)
        .map(|n| n.0.clone())
        .unwrap_or_else(|| format!("Entity#{}", entity.index()));

    // Entity Identity Header Card (Active [v] + Name + Tag/Layer + Quick Actions)
    let id_card = tree.spawn(
        "InspIdentityCard",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(iw),
            height: Some(62.0),
            padding: 6.0,
            gap: 5.0,
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            ..Default::default()
        },
    );
    let cw = iw - 12.0;
    let name_row = row(tree, "InspNameRow", cw, 24.0, 5.0);
    let active_chk = small_btn(tree, "InspActiveChk", "v", 22.0, 22.0, theme.accent, theme);
    let name_box = tree.spawn(
        "InspEntityName",
        WidgetKind::Label {
            text: ename,
            font_size: 13.0,
        },
        UiStyle {
            width: Some((cw - 27.0 - 48.0).max(70.0)),
            height: Some(22.0),
            padding: 3.0,
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: SLOT_BG,
            border_color: theme.border,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    let focus_btn = small_btn(tree, "InspFocusBtn", "Focus", 44.0, 22.0, theme.bg_panel, theme);
    tree.add_child(name_row, active_chk);
    tree.add_child(name_row, name_box);
    tree.add_child(name_row, focus_btn);
    tree.add_child(id_card, name_row);

    let meta_row = row(tree, "InspMetaRow", cw, 20.0, 4.0);
    let tag_lbl = tree.spawn(
        "InspTagMeta",
        WidgetKind::Label {
            text: "Tag: Prop  ·  Layer: Default".into(),
            font_size: 11.0,
        },
        UiStyle {
            width: Some((cw - 88.0).max(80.0)),
            height: Some(20.0),
            text_color: theme.text_muted,
            ..Default::default()
        },
    );
    let dup_btn = small_btn(tree, "InspDupBtn", "Dup", 40.0, 20.0, theme.bg_panel, theme);
    let del_btn = small_btn(tree, "InspDelBtn", "Del", 40.0, 20.0, [0.34, 0.12, 0.16, 1.0], theme);
    tree.add_child(meta_row, tag_lbl);
    tree.add_child(meta_row, dup_btn);
    tree.add_child(meta_row, del_btn);
    tree.add_child(id_card, meta_row);
    tree.add_child(body, id_card);

    // 1. TRANSFORM Collapsible Component Card
    if let Some(tr) = app.world.get::<LocalTransform>(entity) {
        let open = !state.fold_transform;
        let card = comp_card(
            tree, "InspTransformCard", "Fold_Transform", "Transform", [0.24, 0.56, 0.96, 1.0],
            open, Some(("InspResetTransformBtn", "Reset")), iw, if open { 112.0 } else { 28.0 }, theme,
        );
        if open {
            add_vec3_row(tree, card, "Pos", "Position", tr.translation, cw, theme);
            add_vec3_row(tree, card, "Scale", "Scale", tr.scale, cw, theme);
        }
        tree.add_child(body, card);
    }

    // 2. MESH RENDERER Collapsible Component Card
    if let Some(mr) = app.world.get::<MeshRenderer>(entity) {
        let open = !state.fold_mesh;
        let card = comp_card(
            tree, "InspMeshCard", "Fold_Mesh", "MeshRenderer (PBR)", theme.accent,
            open, None, iw, if open { 236.0 } else { 28.0 }, theme,
        );
        if open {
            let mrow = row(tree, "InspMeshRow", cw, 22.0, 4.0);
            let mbw = (cw - 8.0) / 3.0;
            for (id, lbl, mid) in [("MatMesh_0", "Cube", 0), ("MatMesh_1", "Sphere", 1), ("MatMesh_2", "Plane", 2)] {
                let b = small_btn(tree, id, lbl, mbw, 22.0, if mr.mesh_id == mid { theme.accent } else { SLOT_BG }, theme);
                tree.add_child(mrow, b);
            }
            tree.add_child(card, mrow);

            let srow = row(tree, "InspShadeRow", cw, 22.0, 4.0);
            for (id, lbl, sid) in [("MatShade_0", "PBR", 0), ("MatShade_1", "Toon", 1), ("MatShade_2", "Unlit", 2)] {
                let b = small_btn(tree, id, lbl, mbw, 22.0, if mr.shading_model == sid { theme.accent } else { SLOT_BG }, theme);
                tree.add_child(srow, b);
            }
            tree.add_child(card, srow);

            let hex = format!(
                "Albedo  #{:02X}{:02X}{:02X}",
                (mr.base_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                (mr.base_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                (mr.base_color[2].clamp(0.0, 1.0) * 255.0) as u8
            );
            let preview_row = row(tree, "InspAlbedoPreviewRow", cw, 20.0, 6.0);
            let albl = tree.spawn("InspAlbedoLbl", WidgetKind::Label { text: hex, font_size: 11.0 }, UiStyle { width: Some(112.0), height: Some(20.0), text_color: theme.text_muted, ..Default::default() });
            let bar = tree.spawn("InspAlbedoBar", WidgetKind::Panel, UiStyle { width: Some((cw - 118.0).max(48.0)), height: Some(18.0), corner_radius: 4.0, border_width: 1.0, fill_color: mr.base_color, border_color: [0.85, 0.88, 0.94, 0.55], ..Default::default() });
            tree.add_child(preview_row, albl);
            tree.add_child(preview_row, bar);
            tree.add_child(card, preview_row);

            let crow = row(tree, "InspColorSwatches", cw, 20.0, 4.0);
            let sw = ((cw - 20.0) / 6.0).max(20.0);
            for (idx, &(_, rgba)) in COLOR_SWATCHES.iter().enumerate() {
                let swatch = tree.spawn(format!("MatColor_{idx}"), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle { width: Some(sw), height: Some(18.0), corner_radius: 4.0, border_width: 1.0, fill_color: rgba, border_color: [0.9, 0.92, 0.96, 0.5], ..Default::default() });
                tree.add_child(crow, swatch);
            }
            tree.add_child(card, crow);

            add_fine_slider(tree, card, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0, cw, theme);
            add_fine_slider(tree, card, "Slider_Roughness", "Roughness", mr.roughness, 0.05, 1.0, cw, theme);
        }
        tree.add_child(body, card);
    }

    // 3. LIGHT Card
    if let Some(dl) = app.world.get::<DirectionalLight>(entity) {
        let open = !state.fold_light;
        let card = comp_card(
            tree, "InspDirLightCard", "Fold_Light", "DirectionalLight", [0.95, 0.72, 0.24, 1.0],
            open, None, iw, if open { 80.0 } else { 28.0 }, theme,
        );
        if open {
            add_fine_slider(tree, card, "Slider_LightIntensity", "Intensity", dl.intensity, 0.0, 10.0, cw, theme);
        }
        tree.add_child(body, card);
    } else if let Some(pl) = app.world.get::<PointLight>(entity) {
        let open = !state.fold_light;
        let card = comp_card(
            tree, "InspPtLightCard", "Fold_Light", "PointLight", [0.95, 0.72, 0.24, 1.0],
            open, None, iw, if open { 80.0 } else { 28.0 }, theme,
        );
        if open {
            add_fine_slider(tree, card, "Slider_LightIntensity", "Intensity", pl.intensity, 0.0, 40.0, cw, theme);
        }
        tree.add_child(body, card);
    }

    // 4. CAMERA Card
    if let Some(cam) = app.world.get::<Camera3D>(entity) {
        let card = comp_card(
            tree, "InspCamCard", "Fold_Light", "Camera3D", [0.16, 0.78, 0.68, 1.0],
            true, None, iw, 80.0, theme,
        );
        add_fine_slider(tree, card, "Slider_CamFov", "Field of View", cam.fov_y_degrees, 25.0, 110.0, cw, theme);
        tree.add_child(body, card);
    }

    // 5. Wide Unity / PinK `+ Add Component` Popover Button
    let add_btn = tree.spawn(
        "OpenAddCompBtn",
        WidgetKind::Button {
            label: "+  Add Component".into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(iw),
            height: Some(28.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: state.accent.soft_tint(),
            border_color: theme.accent,
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(body, add_btn);
    tree.add_child(panel, body);
    panel
}

#[allow(clippy::too_many_arguments)]
fn comp_card(
    tree: &mut UiTree,
    name: &str,
    fold_id: &str,
    title: &str,
    dot_color: [f32; 4],
    open: bool,
    right_action: Option<(&str, &str)>,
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
            gap: 6.0,
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: theme.bg_surface,
            border_color: theme.border,
            clip_children: true,
            ..Default::default()
        },
    );
    let cw = w - 12.0;
    let hdr = tree.spawn(
        format!("{name}_Hdr"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(cw),
            height: Some(22.0),
            gap: 5.0,
            corner_radius: 4.0,
            fill_color: CARD_HDR_BG,
            ..Default::default()
        },
    );
    let dot = tree.spawn(
        format!("{name}_Dot"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(4.0),
            height: Some(22.0),
            corner_radius: 2.0,
            fill_color: dot_color,
            ..Default::default()
        },
    );
    let caret = if open { "v" } else { ">" };
    let title_w = if right_action.is_some() { (cw - 56.0).max(80.0) } else { (cw - 10.0).max(80.0) };
    let fold_btn = tree.spawn(
        fold_id,
        WidgetKind::Button {
            label: format!("{caret}  {title}"),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(title_w),
            height: Some(22.0),
            fill_color: [0.0; 4],
            text_color: theme.text_primary,
            text_align_left: true,
            ..Default::default()
        },
    );
    tree.add_child(hdr, dot);
    tree.add_child(hdr, fold_btn);
    if let Some((aid, albl)) = right_action {
        let ab = small_btn(tree, aid, albl, 42.0, 20.0, theme.bg_panel, theme);
        tree.add_child(hdr, ab);
    }
    tree.add_child(card, hdr);
    card
}

fn add_vec3_row(
    tree: &mut UiTree,
    parent: UiNodeId,
    prefix: &str,
    label: &str,
    val: [f32; 3],
    w: f32,
    theme: &Theme,
) {
    let r = row(tree, &format!("{prefix}_Row"), w, 24.0, 4.0);
    let lbl = tree.spawn(
        format!("{prefix}_Lbl"),
        WidgetKind::Label { text: label.into(), font_size: 11.0 },
        UiStyle { width: Some(48.0), height: Some(22.0), text_color: theme.text_muted, ..Default::default() },
    );
    tree.add_child(r, lbl);

    let cell_w = ((w - 48.0 - 12.0) / 3.0).max(46.0);
    let axes = [
        ("X", [0.88, 0.24, 0.26, 1.0], val[0]),
        ("Y", [0.18, 0.78, 0.38, 1.0], val[1]),
        ("Z", [0.22, 0.52, 0.96, 1.0], val[2]),
    ];
    for (ax, col, v) in axes {
        let slot = tree.spawn(
            format!("Scrub_{prefix}_{ax}"),
            WidgetKind::Button {
                label: format!("  {v:.2}"),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(cell_w),
                height: Some(22.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: SLOT_BG,
                border_color: theme.border,
                text_color: theme.text_primary,
                clip_children: true,
                ..Default::default()
            },
        );
        // Embedded 4px left RGB axis stripe inside slot (Cocos PinK / Unreal style!)
        let stripe = tree.spawn(
            format!("Scrub_{prefix}_{ax}_Stripe"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(4.0),
                height: Some(22.0),
                fill_color: col,
                absolute_pos: Some([0.0, 0.0]),
                ..Default::default()
            },
        );
        tree.add_child(slot, stripe);
        tree.add_child(r, slot);
    }
    tree.add_child(parent, r);
}

#[allow(clippy::too_many_arguments)]
fn add_fine_slider(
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
    let header = row(tree, &format!("{id}_Hdr"), w, 15.0, 4.0);
    let l = tree.spawn(
        format!("{id}_Lbl"),
        WidgetKind::Label { text: label.into(), font_size: 11.0 },
        UiStyle { width: Some(w - 46.0), height: Some(15.0), text_color: theme.text_muted, ..Default::default() },
    );
    let val_lbl = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Label { text: format!("{value:.2}"), font_size: 11.0 },
        UiStyle { width: Some(42.0), height: Some(15.0), text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(header, l);
    tree.add_child(header, val_lbl);
    tree.add_child(parent, header);

    // Interactive fine-track slider container
    let hit = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(16.0),
            ..Default::default()
        },
    );
    let track = tree.spawn(
        format!("{id}_Track"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(5.0),
            corner_radius: 2.5,
            fill_color: SLOT_BG,
            border_width: 1.0,
            border_color: theme.border,
            absolute_pos: Some([0.0, 5.5]),
            ..Default::default()
        },
    );
    let fill = tree.spawn(
        format!("{id}_Fill"),
        WidgetKind::Panel,
        UiStyle {
            width: Some((w * t).max(3.0)),
            height: Some(5.0),
            corner_radius: 2.5,
            fill_color: theme.accent,
            absolute_pos: Some([0.0, 5.5]),
            ..Default::default()
        },
    );
    let thumb_x = (t * (w - 12.0)).clamp(0.0, (w - 12.0).max(0.0));
    let thumb = tree.spawn(
        format!("{id}_Thumb"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(12.0),
            height: Some(12.0),
            corner_radius: 6.0,
            border_width: 1.5,
            fill_color: [0.97, 0.97, 0.99, 1.0],
            border_color: theme.accent,
            absolute_pos: Some([thumb_x, 2.0]),
            ..Default::default()
        },
    );
    tree.add_child(hit, track);
    tree.add_child(hit, fill);
    tree.add_child(hit, thumb);
    tree.add_child(parent, hit);
}

fn row(tree: &mut UiTree, name: &str, w: f32, h: f32, gap: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(h), gap, ..Default::default() },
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
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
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
