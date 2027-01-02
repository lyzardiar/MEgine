//! Interactive dual-mode Mesh/Material 3D Preview drawer with primitive switching,
//! light rig presets, and 9 PBR channel debug view modes.
use super::*;

pub(crate) const PREVIEW_HDR_H: f32 = 28.0;
pub(crate) const PREVIEW_VP_H: f32 = 148.0;
pub(crate) const DEFAULT_VP_H: f32 = 116.0;
pub(crate) const PREVIEW_FOOT_H: f32 = 22.0;
pub(crate) const PREVIEW_CONTROLS_H: f32 = 46.0;
pub(crate) const RESIZE_GRIP: &str = "PreviewResizeGrip";

const PREVIEW_GRIP_H: f32 = 5.0;
const SHADE_ROW_H: f32 = 24.0;
const SHADE_PILL_GAP: f32 = 1.0;
const PREVIEW_BUTTON_GAP: f32 = 3.0;
const PREVIEW_PAD: f32 = 4.0;
const PREVIEW_ICON: f32 = 24.0;

const GEOMETRY_BUTTONS: [(&str, &str, PreviewMode); 2] = [
    ("PreviewMode_Mesh", "Mesh", PreviewMode::Mesh),
    ("PreviewMode_Mat", "Material", PreviewMode::Material),
];

/// Verified against `me_render::primitives::builtin_meshes()`:
/// `0=Cube, 1=Sphere, 2=Plane, 3=Capsule, 4=Cylinder, 5=Quad`.
pub(crate) const PREVIEW_PRIMITIVES: [(u32, &str); 5] = [
    (1, "Sphere"),
    (0, "Cube"),
    (2, "Plane"),
    (4, "Cylinder"),
    (3, "Capsule"),
];

pub(crate) const PREVIEW_LIGHTS: [(me_render::PreviewLightPreset, &str); 4] = [
    (me_render::PreviewLightPreset::Studio, "Studio"),
    (me_render::PreviewLightPreset::Outdoor, "Outdoor"),
    (me_render::PreviewLightPreset::RimDark, "Rim"),
    (me_render::PreviewLightPreset::Neutral, "Neutral"),
];

const SHADING_BUTTONS: [(&str, &str, &str, DebugViewMode); 9] = [
    ("PrevShade_Lit", "Lit", "Lit", DebugViewMode::Lit),
    ("PrevShade_ShadedWire", "S+W", "Shaded wire", DebugViewMode::ShadedWireframe),
    ("PrevShade_Wire", "Wire", "Wireframe", DebugViewMode::Wireframe),
    ("PrevShade_Norm", "Norm", "Normals", DebugViewMode::Normal),
    ("PrevShade_Albedo", "Alb", "Albedo", DebugViewMode::Albedo),
    ("PrevShade_Rough", "Rgh", "Rough", DebugViewMode::Roughness),
    ("PrevShade_Metal", "Met", "Metal", DebugViewMode::Metallic),
    ("PrevShade_AO", "AO", "AO", DebugViewMode::AmbientOcclusion),
    ("PrevShade_Emis", "Emi", "Emis", DebugViewMode::Emission),
];

pub(crate) fn preview_shading(id: &str) -> Option<DebugViewMode> {
    SHADING_BUTTONS.iter().find_map(|&(command, _, _, mode)| (id == command).then_some(mode))
}

pub(crate) fn next_preview_primitive(current: u32) -> u32 {
    let idx = PREVIEW_PRIMITIVES.iter().position(|&(id, _)| id == current).unwrap_or(0);
    PREVIEW_PRIMITIVES[(idx + 1) % PREVIEW_PRIMITIVES.len()].0
}

pub(crate) fn preview_primitive_label(id: u32) -> &'static str {
    PREVIEW_PRIMITIVES.iter().find_map(|&(pid, label)| (pid == id).then_some(label)).unwrap_or("Sphere")
}

pub(crate) fn next_preview_light(current: me_render::PreviewLightPreset) -> me_render::PreviewLightPreset {
    let idx = PREVIEW_LIGHTS.iter().position(|&(preset, _)| preset == current).unwrap_or(0);
    PREVIEW_LIGHTS[(idx + 1) % PREVIEW_LIGHTS.len()].0
}

pub(crate) fn preview_light_label(preset: me_render::PreviewLightPreset) -> &'static str {
    PREVIEW_LIGHTS.iter().find_map(|&(p, label)| (p == preset).then_some(label)).unwrap_or("Studio")
}

fn preview_text_width(label: &str) -> f32 {
    (kit::measure(label, 12.0, FontKind::Sans) + 10.0).ceil().max(PREVIEW_ICON)
}

fn shade_pill_width(label: &str) -> f32 {
    (kit::measure(label, 11.0, FontKind::Sans) + 8.0).ceil().max(PREVIEW_ICON)
}

#[derive(Clone, Copy)]
pub(crate) struct PreviewDrawerLayout {
    width: f32,
    asset_model: bool,
    show_modes: bool,
    show_mat_tools: bool,
    expanded: bool,
    title_visible: bool,
    shade_rows: [usize; SHADING_BUTTONS.len()],
    shade_row_count: usize,
    pub(super) viewport_height: f32,
    pub(super) controls_height: f32,
    mesh_status: Option<&'static str>,
}

impl PreviewDrawerLayout {
    pub(crate) fn new(state: &EditorState, width: f32, room: f32, asset_model: bool) -> Self {
        let expanded = state.show_material_preview;
        let show_modes = !asset_model || crate::inspector_skinned_3d::show_material_mode_buttons(state);
        let active_mode = crate::inspector_skinned_3d::preview_mode(state);
        let show_mat_tools = expanded && active_mode == PreviewMode::Material;
        let inner = (width - 2.0 * PREVIEW_PAD).max(1.0);
        let tray_inner = (inner - 4.0).max(1.0);
        let title_width = (kit::measure("Preview", 12.0, FontKind::SansSemibold) + 2.0).ceil();
        let geometry_width: f32 = if !show_modes { 0.0 } else {
            GEOMETRY_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label) + PREVIEW_BUTTON_GAP).sum()
        };
        let top_width = if expanded { 2.0 * (PREVIEW_ICON + PREVIEW_BUTTON_GAP) + geometry_width } else {
            PREVIEW_ICON + PREVIEW_BUTTON_GAP
        };
        let title_visible = top_width + title_width + if expanded { PREVIEW_BUTTON_GAP } else { 0.0 } <= inner;

        let mut shade_rows = [0; SHADING_BUTTONS.len()];
        let shade_row_count = if expanded {
            let mut row = 0;
            let mut row_width = 0.0;
            for (index, &(_, label, _, _)) in SHADING_BUTTONS.iter().enumerate() {
                let button = shade_pill_width(label).min(tray_inner);
                if row_width > 0.0 && row_width + SHADE_PILL_GAP + button > tray_inner {
                    row += 1;
                    row_width = 0.0;
                }
                shade_rows[index] = row;
                row_width += if row_width > 0.0 { SHADE_PILL_GAP + button } else { button };
            }
            row + 1
        } else {
            0
        };
        let mat_bar_rows = usize::from(show_mat_tools);
        let grip_h = if expanded { PREVIEW_GRIP_H } else { 0.0 };
        let header_height = 1.0 + grip_h + (1 + mat_bar_rows) as f32 * PREVIEW_HDR_H + shade_row_count as f32 * SHADE_ROW_H;
        let available = room - header_height - PREVIEW_FOOT_H;
        let controls_height = if expanded && asset_model && available >= PREVIEW_CONTROLS_H + 32.0
            && crate::inspector_skinned_3d::has_preview_controls(state)
        { PREVIEW_CONTROLS_H } else { 0.0 };
        let target_vp_h = state.inspector_pro.preview_height.unwrap_or(DEFAULT_VP_H);
        let viewport_height = if expanded { (available - controls_height).clamp(0.0, target_vp_h) } else { 0.0 };
        Self { width, asset_model, show_modes, show_mat_tools, expanded, title_visible, shade_rows, shade_row_count, viewport_height, controls_height, mesh_status: None }
    }

    pub(crate) fn with_renderer(mut self, renderer: &MeshRenderer, skin: Option<&me_render::SkinnedMesh3D>) -> Self {
        self.mesh_status = if !renderer.enabled { Some("Renderer off · Preview only") }
            else if skin.is_some_and(|skin| !skin.enabled) { Some("Skin off · Bind pose") }
            else { None };
        self
    }

    pub(crate) fn height(self) -> f32 {
        let grip_h = if self.expanded { PREVIEW_GRIP_H } else { 0.0 };
        let headers = PREVIEW_HDR_H + usize::from(self.show_mat_tools) as f32 * PREVIEW_HDR_H + self.shade_row_count as f32 * SHADE_ROW_H;
        1.0 + grip_h + headers + self.controls_height + if self.viewport_height >= 1.0 { self.viewport_height + PREVIEW_FOOT_H } else { 0.0 }
    }
}

fn add_hairline(tree: &mut UiTree, parent: UiNodeId, name: String, y: f32, width: f32) {
    let line = tree.spawn(name, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(1.0), corner_radius: 0.0, fill_color: style::EDGE,
        hit_test_transparent: true, absolute_pos: Some([0.0, y]), ..Default::default()
    });
    tree.add_child(parent, line);
}

fn preview_row(tree: &mut UiTree, name: impl Into<String>, width: f32, fill: [f32; 4]) -> UiNodeId {
    let name = name.into();
    let bot = format!("{name}::bot");
    let row = kit::row(tree, name, PREVIEW_HDR_H, PREVIEW_BUTTON_GAP, [PREVIEW_PAD; 2]);
    tree.set_style(row, UiStyle { fill_color: fill, ..tree.get(row).unwrap().style });
    add_hairline(tree, row, bot, PREVIEW_HDR_H - 1.0, width);
    row
}

fn shading_tray_row(tree: &mut UiTree, index: usize, width: f32) -> (UiNodeId, UiNodeId) {
    let name = format!("PreviewShadingBar_{index}");
    let row = kit::row(tree, &name, SHADE_ROW_H, 0.0, [PREVIEW_PAD; 2]);
    tree.set_style(row, UiStyle { fill_color: style::GROUP, align_items: Some(Align::Center), ..tree.get(row).unwrap().style });
    add_hairline(tree, row, format!("{name}::bot"), SHADE_ROW_H - 1.0, width);
    let tray = tree.spawn(format!("{name}::tray"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(22.0),
        gap: SHADE_PILL_GAP, pad: Some([1.0, 0.0, 1.0, 0.0]), corner_radius: 3.0,
        border_width: 1.0, border_color: style::OUTLINE, fill_color: style::INPUT,
        align_items: Some(Align::Center), clip_children: true, ..Default::default()
    });
    tree.add_child(row, tray);
    (row, tray)
}

#[allow(clippy::too_many_arguments)]
fn preview_button(
    tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str,
    accessible: &str, width: f32, active: bool, active_fg: [f32; 4],
) -> UiNodeId {
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let (fill, border_width, border_color) = if active {
        (pk::BTN, 1.0, pk::BTN_BORDER)
    } else if pressed {
        (style::INPUT, 0.0, pk::CLEAR)
    } else if hovered {
        (pk::HOVER, 0.0, pk::CLEAR)
    } else {
        (pk::CLEAR, 0.0, pk::CLEAR)
    };
    let fg = if active { active_fg } else { pk::MUTED };
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(22.0), pad: Some([4.0, 0.0, 4.0, 0.0]),
        corner_radius: 2.0, border_width, border_color, fill_color: fill,
        align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
    });
    tree.get_mut(button).unwrap().accessible_label = Some(accessible.into());
    let text = kit::text_grow(tree, format!("{id}::lbl"), label, 12.0, fg, FontKind::Sans);
    tree.get_mut(text).unwrap().style.text_align = TextAlign::Center;
    tree.add_child(button, text);
    tree.add_child(row, button);
    button
}

#[allow(clippy::too_many_arguments)]
fn shading_pill(
    tree: &mut UiTree, state: &EditorState, tray: UiNodeId, id: &str, label: &str,
    accessible: &str, width: f32, active: bool,
) -> UiNodeId {
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let (fill, border_width, border_color, fg) = if active {
        ([pk::ACCENT[0], pk::ACCENT[1], pk::ACCENT[2], 0.22], 1.0, pk::ACCENT, pk::INFO)
    } else if pressed {
        ([pk::ACCENT[0], pk::ACCENT[1], pk::ACCENT[2], 0.14], 0.0, pk::CLEAR, pk::HI)
    } else if hovered {
        (pk::HOVER, 0.0, pk::CLEAR, pk::HI)
    } else {
        (pk::CLEAR, 0.0, pk::CLEAR, pk::MUTED)
    };
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(20.0), pad: Some([3.0, 0.0, 3.0, 0.0]),
        corner_radius: 2.0, border_width, border_color, fill_color: fill,
        align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
    });
    tree.get_mut(button).unwrap().accessible_label = Some(accessible.into());
    let text = kit::text_grow(tree, format!("{id}::lbl"), label, 11.0, fg, if active { FontKind::SansSemibold } else { FontKind::Sans });
    tree.get_mut(text).unwrap().style.text_align = TextAlign::Center;
    tree.add_child(button, text);
    tree.add_child(tray, button);
    button
}

/// Interactive Mesh and Material preview at the bottom of the Inspector.
pub(crate) fn attach_dual_preview_drawer(
    tree: &mut UiTree, outer: UiNodeId, state: &EditorState, meta: Option<&MeshMetadata>, layout: PreviewDrawerLayout,
) {
    let line = kit::hline(tree, "MatPreview::line");
    tree.get_mut(line).unwrap().style.fill_color = style::EDGE;
    tree.add_child(outer, line);

    if layout.expanded {
        let grip_hot = state.hovered == RESIZE_GRIP;
        let grip_pressed = state.inspector_pro.pressed_node.as_deref() == Some(RESIZE_GRIP);
        let grip = tree.spawn(RESIZE_GRIP, WidgetKind::Button { label: String::new(), hovered: grip_hot, pressed: grip_pressed }, UiStyle {
            width: Some(layout.width), height: Some(PREVIEW_GRIP_H), corner_radius: 0.0,
            fill_color: style::HEADER, align_items: Some(Align::Center), justify: Some(Align::Center),
            flex_shrink: 0.0, ..Default::default()
        });
        tree.set_tooltip(grip, "Drag to resize Preview viewport");
        let pill = tree.spawn(format!("{RESIZE_GRIP}::pill"), WidgetKind::Panel, UiStyle {
            width: Some(36.0), height: Some(2.0), corner_radius: 1.0, hit_test_transparent: true,
            fill_color: if grip_hot || grip_pressed { pk::ACCENT } else { pk::DIM }, ..Default::default()
        });
        tree.add_child(grip, pill);
        tree.add_child(outer, grip);
    }

    let bar = preview_row(tree, "PreviewHeaderBar", layout.width, style::HEADER);
    let fold = kit::icon_btn(tree, state, "ToggleMatPreviewBtn",
        if layout.expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, PREVIEW_ICON, 12.0, false, pk::TEXT);
    tree.get_mut(fold).unwrap().accessible_label = Some(if layout.expanded { "Collapse preview" } else { "Expand preview" }.into());
    tree.add_child(bar, fold);
    if layout.title_visible {
        let title = kit::text(tree, "PreviewHeaderBar::lbl", "Preview", 12.0, pk::TEXT, FontKind::SansSemibold, None);
        tree.add_child(bar, title);
    }
    tree.add_child(outer, bar);
    if !layout.expanded { return; }

    let active_mode = crate::inspector_skinned_3d::preview_mode(state);
    if layout.show_modes {
        let available = (layout.width - 2.0 * PREVIEW_PAD - 2.0 * PREVIEW_ICON - 3.0 * PREVIEW_BUTTON_GAP).max(2.0);
        let compact_material = GEOMETRY_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label)).sum::<f32>() > available;
        for (id, label, mode) in GEOMETRY_BUTTONS {
            let caption = if compact_material && mode == PreviewMode::Material { "Mat" } else { label };
            preview_button(tree, state, bar, id, caption, label, preview_text_width(caption), active_mode == mode, pk::HI);
        }
    }
    let sp = kit::spacer(tree, "PreviewHeaderBar::sp");
    tree.add_child(bar, sp);
    let reset = kit::icon_btn(tree, state, "PrevResetOrbitBtn", ic::ROTATE_CCW, PREVIEW_ICON, 13.0, false, pk::TEXT);
    tree.get_mut(reset).unwrap().accessible_label = Some("Reset preview orbit and zoom".into());
    tree.add_child(bar, reset);

    let tray_inner = (layout.width - 2.0 * PREVIEW_PAD - 4.0).max(1.0);
    let mut current_row: Option<(usize, UiNodeId)> = None;
    for (&(id, label, accessible, mode), index) in SHADING_BUTTONS.iter().zip(layout.shade_rows) {
        let tray = match current_row {
            Some((row_idx, tray)) if row_idx == index => tray,
            _ => {
                let (row, tray) = shading_tray_row(tree, index, layout.width);
                tree.add_child(outer, row);
                current_row = Some((index, tray));
                tray
            }
        };
        let width = shade_pill_width(label).min(tray_inner);
        shading_pill(tree, state, tray, id, label, accessible, width, state.preview_debug == mode);
    }

    if layout.show_mat_tools {
        let mat_row = preview_row(tree, "PreviewMaterialBar", layout.width, style::GROUP);
        let prim_lbl = preview_primitive_label(state.preview_primitive);
        let light_lbl = preview_light_label(state.preview_light_preset);
        let pw = preview_text_width(prim_lbl).min((layout.width - 14.0) * 0.5);
        let lw = preview_text_width(light_lbl).min((layout.width - 14.0) * 0.5);
        preview_button(tree, state, mat_row, "PrevPrimBtn", prim_lbl, "Cycle preview geometry", pw, true, pk::HI);
        preview_button(tree, state, mat_row, "PrevLightBtn", light_lbl, "Cycle preview lighting preset", lw, true, pk::PINK);
        let sp = kit::spacer(tree, "PreviewMaterialBar::sp");
        tree.add_child(mat_row, sp);
        let hint = kit::text(tree, "PreviewMaterialBar::hint", "RMB Light", 10.0, pk::MUTED, FontKind::Sans, None);
        if layout.width >= 210.0 { tree.add_child(mat_row, hint); }
        tree.add_child(outer, mat_row);
    }

    if layout.viewport_height < 1.0 { return; }
    if layout.controls_height > 0.0 {
        crate::inspector_skinned_3d::preview_controls(tree, state, outer, layout.controls_height);
    }
    let pvp = tree.spawn("MaterialPreviewViewport", WidgetKind::ViewportSlot { view_id: 1, title: "Preview3D".into() }, UiStyle {
        width: Some(layout.width), height: Some(layout.viewport_height), corner_radius: 0.0,
        fill_color: hex(0x252525), flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(outer, pvp);

    let foot = kit::row(tree, "PreviewFooter", PREVIEW_FOOT_H, 6.0, [10.0, 10.0]);
    tree.set_style(foot, UiStyle { fill_color: pk::CANVAS, ..tree.get(foot).unwrap().style });
    add_hairline(tree, foot, "PreviewFooter::top_line".into(), 0.0, layout.width);
    let gltf_mat = layout.asset_model
        && crate::inspector_skinned_3d::preview_mode(state) == PreviewMode::Material
        && crate::inspector_skinned_3d::selected_model(state).is_some();
    let sphere = (!layout.asset_model && state.preview_mode == PreviewMode::Material) || gltf_mat;
    let prim_id = if sphere { state.preview_primitive } else { 0 };
    let displayed = if sphere { builtin_mesh_metadata(prim_id) } else {
        meta.filter(|meta| meta.mesh_id != me_scene::skinning_3d::UNRESOLVED_MESH)
    };
    let summary = if gltf_mat {
        "Sphere · glTF factors only".to_owned()
    } else {
        displayed.map_or_else(
            || "Mesh preview unavailable".to_owned(),
            |meta| format!("{} │ {}v · {}t · {:.1} KiB",
                if sphere && prim_id == 1 { "Material sphere" } else { &meta.name },
                meta.vertex_count, meta.triangle_count, meta.vram_bytes as f32 / 1024.0),
        )
    };
    let status = layout.mesh_status.filter(|_| !sphere && displayed.is_some());
    let (summary, color) = match status { Some(s) => (format!("{s} │ {summary}"), pk::WARN), None => (summary, pk::INFO) };
    let fits = |s: &str| kit::measure(s, 10.5, FontKind::Mono) <= layout.width - 20.0;
    let caption = if fits(&summary) { summary.as_str() }
        else if let Some(status) = status { status }
        else if gltf_mat { "glTF factors only" }
        else if let Some((_, stats)) = summary.rsplit_once(" │ ") {
            if fits(stats) { stats } else { stats.rsplit_once(" · ").map_or(stats, |(counts, _)| counts) }
        } else { "No preview" };
    let label = kit::text_grow(tree, "PreviewFooter::lbl", caption, 10.5, color, FontKind::Mono);
    tree.get_mut(label).unwrap().accessible_label = Some(summary);
    tree.add_child(foot, label);
    tree.add_child(outer, foot);
}
