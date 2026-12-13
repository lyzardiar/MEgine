//! Unity-aligned 3-part Mesh Inspector + Interactive Dual-Mode 3D Preview + GLB Model Importer:
//! 1. `Mesh Filter` component: Mesh picker (6 built-ins + project GLBs) + embedded Topology/VRAM/AABB card
//! 2. `Mesh Renderer` component: `[x]` enabled toggle, `Materials` (`Save .mat`), `Lighting` (`Cast/Receive Shadows`),
//!    `Additional Settings` (`Dynamic Occlusion` + live transformed `World Bounds`)
//! 3. `Material (Shader)` foldout: Shader dropdown, `Base Map` + `Base Color`, `Metallic`, `Roughness`,
//!    `Normal Map` + `Scale`, `Emission`, `UV Tiling` & `UV Offset`
//! 4. Bottom `PREVIEW` drawer: `[Mesh | Material]` mode toggle + `[Lit | Shaded wire | Wireframe | Normals | Albedo] + orbit reset` + LMB 360° orbit
//!    + Unity footer status strip (`Vertices · Triangles · Submesh · VRAM · Bounds`).

use crate::insp_widgets::{
    checkbox_row, color_swatch_btn, component_header, component_header_checkable, fmt_num,
    picker_field, prop_row, section_body, slider_row, FIELD_H,
};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu, PreviewMode};
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, WorldTransform};
use me_render::{builtin_mesh_metadata, DebugViewMode, MeshMetadata, MeshRenderer};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

#[cfg(test)]
#[path = "mesh_inspector/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mesh_inspector/interaction_tests.rs"]
mod interaction_tests;

const PREVIEW_HDR_H: f32 = 28.0;
const PREVIEW_VP_H: f32 = 148.0;
const PREVIEW_FOOT_H: f32 = 22.0;
const PREVIEW_CONTROLS_H: f32 = 46.0;

const MATERIALS_GROUP: &str = "MrMatHdr";
const LIGHTING_GROUP: &str = "MrLightHdr";
const ADDITIONAL_GROUP: &str = "MrAdditionalHdr";
pub(crate) const RENDERER_GROUPS: [&str; 3] = [MATERIALS_GROUP, LIGHTING_GROUP, ADDITIONAL_GROUP];

pub(crate) fn reveal_renderer_group(state: &mut EditorState, field: &str) {
    let group = match field {
        "mesh.cast_shadows" | "mesh.receive_shadows" => LIGHTING_GROUP,
        "mesh.dynamic_occlusion" => ADDITIONAL_GROUP,
        _ => return,
    };
    state.canvas_fields_folded.remove(group);
}

pub fn resolve_mesh_meta(state: &EditorState, mesh_id: u32) -> Option<MeshMetadata> {
    state.mesh_registry_snapshot.iter().find(|meta| meta.mesh_id == mesh_id)
        .or_else(|| builtin_mesh_metadata(mesh_id)).cloned()
}

pub fn build_unity_mesh_sections(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    content: UiNodeId,
    e: Entity,
    mr: &MeshRenderer,
) {
    let meta = resolve_mesh_meta(state, mr.mesh_id);
    let source_path = app.world.get::<me_scene::skinning_3d::StaticMesh3D>(e).map(|binding| binding.model_path.as_str())
        .or_else(|| app.world.get::<me_render::SkinnedMesh3D>(e).map(|binding| binding.model_path.as_str()));
    let mesh_badge = if mr.mesh_id == me_scene::skinning_3d::UNRESOLVED_MESH {
        format!("Unresolved: {}", source_path.unwrap_or("select model"))
    } else if let Some(path) = source_path {
        path.to_owned()
    } else if let Some(meta) = &meta {
        if meta.is_builtin { format!("{} (Built-in #{})", meta.name, meta.mesh_id) }
        else { format!("{} (#{})", meta.name, meta.mesh_id) }
    } else {
        format!("Mesh #{} unavailable", mr.mesh_id)
    };

    // 1. MESH FILTER COMPONENT
    let open_mf = !state.fold_mesh_filter;
    component_header(
        tree,
        state,
        content,
        "Fold_MeshFilter",
        Some((ic::HEXAGON, pk::IC_MESH)),
        &format!("{} (Mesh Filter)", meta.as_ref().map_or("Mesh", |meta| meta.name.as_str())),
        open_mf,
        Some(("CompMenu_MeshFilter", ic::MORE_VERTICAL)),
    );
    if open_mf {
        let sec = section_body(tree, "InspMeshFilterBody");
        let r = prop_row(tree, sec, "MeshRow", "Mesh");
        let f = picker_field(
            tree,
            state,
            "InspMeshField",
            Some((ic::HEXAGON, pk::IC_MESH)),
            &mesh_badge,
            state.open_menu == OpenMenu::MeshPick,
        );
        tree.add_child(r, f);

        let card = build_mesh_telemetry_card(tree, "MeshFilterCard", meta.as_ref());
        tree.add_child(sec, card);
        tree.add_child(content, sec);
    }

    // 2. MESH RENDERER COMPONENT
    let open_mr = !state.fold_mesh;
    component_header_checkable(
        tree,
        state,
        content,
        "Fold_Mesh",
        "MrEnabledToggle",
        mr.enabled,
        Some((ic::LAYERS, pk::IC_MODEL)),
        "Mesh Renderer",
        open_mr,
        "CompMenu_MeshRenderer",
    );
    if open_mr {
        let sec = section_body(tree, "InspMeshRendererBody");

        if crate::insp_widgets::section_fold(tree, state, sec, MATERIALS_GROUP, "Materials",
            !state.canvas_fields_folded.contains(MATERIALS_GROUP)) {
            let mr_row = prop_row(tree, sec, "MrMatElem0", "Element 0");
            let drop_id = crate::asset_db::typed_material::drop_name(e);
            let mf = kit::text_grow(tree, drop_id, "Drop material", 11.5, pk::HI, FontKind::Sans);
            tree.get_mut(mf).unwrap().accessible_label = Some("Drop a compatible .mmat.ron or .mmat file to apply material factors".into());
            let save_btn = kit::text_btn(tree, state, "SaveMatAssetBtn", Some(ic::SAVE), "Save .mat", false, 22.0, true, false,
                if state.is_playing { pk::MUTED } else { pk::PINK });
            if state.is_playing { tree.get_mut(save_btn).unwrap().kind = WidgetKind::Panel; }
            tree.add_child(mr_row, mf);
            tree.add_child(mr_row, save_btn);
        }

        if crate::insp_widgets::section_fold(tree, state, sec, LIGHTING_GROUP, "Lighting & Shadows",
            !state.canvas_fields_folded.contains(LIGHTING_GROUP)) {
            let cs_row = prop_row(tree, sec, "CastShadowsRow", "Cast Shadows");
            let cs_pick = picker_field(
                tree,
                state,
                "ShadowModePickBtn",
                None,
                mr.cast_shadows.label(),
                state.open_menu == OpenMenu::ShadowModePick,
            );
            tree.add_child(cs_row, cs_pick);
            checkbox_row(tree, sec, "MrRecvShadowsToggle", "Receive Shadows", mr.receive_shadows);
        }

        if crate::insp_widgets::section_fold(tree, state, sec, ADDITIONAL_GROUP, "Additional Settings",
            !state.canvas_fields_folded.contains(ADDITIONAL_GROUP)) {
            let (_, occlusion) = crate::insp_widgets::property_rows(tree, sec, "MrDynOccRow", "Dynamic Occlusion", 20.0, 8.0);
            let editable = crate::inspector_actions::components::blocked(state, app, e).is_empty();
            let toggle = crate::insp_widgets::checkbox_control(tree, "MrDynOccToggle", mr.dynamic_occlusion, editable);
            tree.get_mut(toggle).unwrap().accessible_label = Some("Allow opaque built-in meshes on dynamic objects to be culled behind solid cubes in Lit view".into());
            tree.add_child(occlusion, toggle);

            if let Some(wt) = app.world.get::<WorldTransform>(e) && let Some(meta) = &meta {
                let (wc, ws) = compute_world_bounds(wt, meta.aabb_min, meta.aabb_max);
                let wb_txt = format!(
                    "World AABB: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})",
                    wc.x, wc.y, wc.z, ws.x, ws.y, ws.z
                );
                let wb = kit::text(tree, "MrWorldBounds", &wb_txt, 10.0, pk::MUTED, FontKind::Mono, None);
                tree.add_child(sec, wb);
            }
        }
        tree.add_child(content, sec);
    }

    let width = crate::insp_widgets::inspector_available_width(tree, content);
    crate::inspector_skinned_3d::entity_section(tree, app, state, content, e, width);

    // 3. MATERIAL (SHADER) FOLDOUT
    let shader_lbl = crate::inspector_actions::material::SHADERS.get(mr.shading_model as usize).copied().unwrap_or("Unknown Shader");
    let open_mat = !state.fold_material;
    component_header(
        tree,
        state,
        content,
        "Fold_Material",
        Some((ic::CIRCLE, pk::PINK)),
        &format!("Material — {shader_lbl}"),
        open_mat,
        Some(("CompMenu_Material", ic::MORE_VERTICAL)),
    );
    if open_mat {
        let sec = section_body(tree, "InspMaterialBody");
        let sr = prop_row(tree, sec, "ShaderRow", "Shader");
        let sf = picker_field(tree, state, "CycleShaderBtn", None, shader_lbl, state.open_menu == OpenMenu::ShaderPick);
        tree.add_child(sr, sf);

        let sources = app.world.get::<me_scene::MeshTextureRefs>(e);
        let alb_name = texture_layer_label(state, sources, mr.albedo_tex, false);
        let ar = prop_row(tree, sec, "AlbedoTexRow", "Base Map");
        let af = picker_field(
            tree,
            state,
            "AlbedoTexPickBtn",
            Some((ic::IMAGE, pk::IC_IMAGE)),
            &alb_name,
            state.open_menu == OpenMenu::AlbedoTexPick,
        );
        tree.add_child(ar, af);

        let cr = prop_row(tree, sec, "AlbedoRow", "Base Color");
        let sw = color_swatch_btn(tree, state, "OpenColor_Base", mr.base_color);
        tree.add_child(cr, sw);
        let (_, surface) = crate::insp_widgets::property_rows(tree, sec, "MaterialSurfaceRow", "Transparent", 20.0, 8.0);
        let toggle = crate::insp_widgets::checkbox_control(tree, "MaterialTransparent", mr.transparent,
            crate::inspector_actions::material::editable(state, app, e));
        tree.get_mut(toggle).unwrap().accessible_label = Some("Blend base color and map alpha. Existing alpha clipping is preserved.".into());
        tree.add_child(surface, toggle);

        slider_row(tree, sec, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0);
        slider_row(tree, sec, "Slider_Roughness", "Roughness", mr.roughness, 0.04, 1.0);

        let nrm_name = texture_layer_label(state, sources, mr.normal_tex, true);
        let nr = prop_row(tree, sec, "NormalTexRow", "Normal Map");
        let nf = picker_field(
            tree,
            state,
            "NormalTexPickBtn",
            Some((ic::IMAGE, pk::IC_IMAGE)),
            &nrm_name,
            state.open_menu == OpenMenu::NormalTexPick,
        );
        tree.add_child(nr, nf);
        if mr.normal_tex > 0 {
            slider_row(tree, sec, "Slider_NormalScale", "Normal Scale", mr.normal_scale, 0.0, 2.0);
        }

        let er = prop_row(tree, sec, "EmissiveRow", "Emission");
        let esw = color_swatch_btn(tree, state, "OpenColor_Emissive", [mr.emissive[0], mr.emissive[1], mr.emissive[2], 1.0]);
        tree.add_child(er, esw);

        uv_pair_row(tree, state, sec, "UvTile", "UV Tiling", mr.uv_tiling);
        uv_pair_row(tree, state, sec, "UvOff", "UV Offset", mr.uv_offset);
        tree.add_child(content, sec);
    }
}

pub fn build_mesh_telemetry_card(tree: &mut UiTree, id: &str, meta: Option<&MeshMetadata>) -> UiNodeId {
    let card = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            gap: 3.0,
            pad: Some([10.0, 7.0, 10.0, 7.0]),
            corner_radius: 5.0,
            border_width: 1.0,
            border_color: pk::LINE,
            fill_color: pk::TITLE,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let Some(meta) = meta else {
        let status = kit::text(tree, format!("{id}::unavailable"), "Mesh statistics unavailable", 10.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(card, status);
        return card;
    };
    let c = meta.local_center();
    let s = meta.local_size();
    let kb = meta.vram_bytes as f32 / 1024.0;
    let lines = [
        (
            format!(
                "Verts: {}  ·  Tris: {}",
                meta.vertex_count, meta.triangle_count
            ),
            pk::INFO,
        ),
        (
            format!("Packed vertex stride: {} B", meta.vertex_stride),
            pk::TEXT,
        ),
        (
            format!(
                "Local AABB: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})",
                c[0], c[1], c[2], s[0], s[1], s[2]
            ),
            pk::TEXT,
        ),
        (
            format!("Mesh payload: {kb:.1} KiB"),
            pk::OK,
        ),
    ];
    for (idx, (txt, col)) in lines.iter().enumerate() {
        let l = tree.spawn(
            format!("{id}::l{idx}"),
            WidgetKind::Label { text: txt.clone(), font_size: 10.0 },
            UiStyle { height: Some(15.0), text_color: *col, font: FontKind::Mono, text_align: TextAlign::Left, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
        );
        tree.add_child(card, l);
    }
    card
}

const PREVIEW_BUTTON_GAP: f32 = 3.0;
const PREVIEW_PAD: f32 = 4.0;
const PREVIEW_ICON: f32 = 24.0;
const GEOMETRY_BUTTONS: [(&str, &str, PreviewMode); 2] = [
    ("PreviewMode_Mesh", "Mesh", PreviewMode::Mesh),
    ("PreviewMode_Mat", "Material", PreviewMode::Material),
];
const SHADING_BUTTONS: [(&str, &str, DebugViewMode); 5] = [
    ("PrevShade_Lit", "Lit", DebugViewMode::Lit),
    ("PrevShade_ShadedWire", "Shaded wire", DebugViewMode::ShadedWireframe),
    ("PrevShade_Wire", "Wireframe", DebugViewMode::Wireframe),
    ("PrevShade_Norm", "Normals", DebugViewMode::Normal),
    ("PrevShade_Albedo", "Albedo", DebugViewMode::Albedo),
];

pub(crate) fn preview_shading(id: &str) -> Option<DebugViewMode> {
    SHADING_BUTTONS.iter().find_map(|&(command, _, mode)| (id == command).then_some(mode))
}

fn preview_text_width(label: &str) -> f32 {
    (kit::measure(label, 12.0, FontKind::Sans) + 10.0).ceil().max(PREVIEW_ICON)
}

#[derive(Clone, Copy)]
pub(crate) struct PreviewDrawerLayout {
    width: f32,
    asset_model: bool,
    expanded: bool,
    stacked: bool,
    title_visible: bool,
    shade_rows: [usize; SHADING_BUTTONS.len()],
    viewport_height: f32,
    controls_height: f32,
    mesh_status: Option<&'static str>,
}

impl PreviewDrawerLayout {
    pub(crate) fn new(state: &EditorState, width: f32, room: f32, asset_model: bool) -> Self {
        let expanded = state.show_material_preview;
        let inner = (width - 2.0 * PREVIEW_PAD).max(1.0);
        let title_width = (kit::measure("Preview", 11.0, FontKind::SansSemibold) + 2.0).ceil();
        let geometry_width: f32 = if asset_model { 0.0 } else {
            GEOMETRY_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label) + PREVIEW_BUTTON_GAP).sum()
        };
        let top_width = if expanded { 2.0 * (PREVIEW_ICON + PREVIEW_BUTTON_GAP) + geometry_width } else {
            PREVIEW_ICON + PREVIEW_BUTTON_GAP
        };
        let shade_width: f32 = SHADING_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label) + PREVIEW_BUTTON_GAP).sum();
        let title_visible = top_width + title_width <= inner;
        let stacked = expanded && top_width + title_width + shade_width + PREVIEW_BUTTON_GAP > inner;
        let mut shade_rows = [0; SHADING_BUTTONS.len()];
        if stacked {
            let mut row = 1;
            let mut row_width = 0.0;
            for (index, &(_, label, _)) in SHADING_BUTTONS.iter().enumerate() {
                let button = preview_text_width(label).min(inner);
                if row_width > 0.0 && row_width + PREVIEW_BUTTON_GAP + button > inner {
                    row += 1;
                    row_width = 0.0;
                }
                shade_rows[index] = row;
                row_width += if row_width > 0.0 { PREVIEW_BUTTON_GAP + button } else { button };
            }
        }

        let header_height = (1 + shade_rows.last().copied().unwrap_or_default()) as f32 * PREVIEW_HDR_H + 1.0;
        // Budget the preview after the header so a short Inspector keeps its controls in reach.
        let available = room - header_height - PREVIEW_FOOT_H;
        let controls_height = if expanded && asset_model && available >= PREVIEW_CONTROLS_H + 32.0
            && crate::inspector_skinned_3d::has_preview_controls(state)
        { PREVIEW_CONTROLS_H } else { 0.0 };
        let viewport_height = if expanded { (available - controls_height).clamp(0.0, PREVIEW_VP_H) } else { 0.0 };
        Self { width, asset_model, expanded, stacked, title_visible, shade_rows, viewport_height, controls_height, mesh_status: None }
    }

    pub(crate) fn with_renderer(mut self, renderer: &MeshRenderer, skin: Option<&me_render::SkinnedMesh3D>) -> Self {
        self.mesh_status = if !renderer.enabled { Some("Renderer off · Preview only") }
            else if skin.is_some_and(|skin| !skin.enabled) { Some("Skin off · Bind pose") }
            else { None };
        self
    }

    pub(crate) fn height(self) -> f32 {
        let headers = (1 + self.shade_rows.last().copied().unwrap_or_default()) as f32 * PREVIEW_HDR_H;
        1.0 + headers + self.controls_height + if self.viewport_height >= 1.0 { self.viewport_height + PREVIEW_FOOT_H } else { 0.0 }
    }
}

fn preview_row(tree: &mut UiTree, name: impl Into<String>) -> UiNodeId {
    let row = kit::row(tree, name, PREVIEW_HDR_H, PREVIEW_BUTTON_GAP, [PREVIEW_PAD; 2]);
    tree.set_style(row, UiStyle { fill_color: pk::TITLE, ..tree.get(row).unwrap().style });
    row
}

fn preview_button(
    tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str,
    width: f32, active: bool, group_color: [f32; 4],
) -> UiNodeId {
    let color = if active { group_color } else { pk::MUTED };
    let button = crate::inspector_skinned_3d::button(tree, state, row, id, label, width, active, color);
    tree.get_mut(button).unwrap().accessible_label = Some(label.into());
    button
}

/// Interactive Mesh and Material preview at the bottom of the Inspector.
pub(crate) fn attach_dual_preview_drawer(
    tree: &mut UiTree,
    outer: UiNodeId,
    state: &EditorState,
    meta: Option<&MeshMetadata>,
    layout: PreviewDrawerLayout,
) {
    let line = kit::hline(tree, "MatPreview::line");
    tree.add_child(outer, line);

    let bar = preview_row(tree, "PreviewHeaderBar");
    let fold = kit::icon_btn(
        tree,
        state,
        "ToggleMatPreviewBtn",
        if layout.expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT },
        PREVIEW_ICON,
        12.0,
        false,
        pk::TEXT,
    );
    tree.get_mut(fold).unwrap().accessible_label = Some(if layout.expanded { "Collapse preview" } else { "Expand preview" }.into());
    tree.add_child(bar, fold);
    if layout.title_visible {
        let title = kit::text(tree, "PreviewHeaderBar::lbl", "Preview", 11.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(bar, title);
    }
    tree.add_child(outer, bar);
    if !layout.expanded { return; }

    if !layout.asset_model {
        let available = (layout.width - 2.0 * PREVIEW_PAD - 2.0 * PREVIEW_ICON - 3.0 * PREVIEW_BUTTON_GAP).max(2.0);
        let compact_material = GEOMETRY_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label)).sum::<f32>() > available;
        for (id, label, mode) in GEOMETRY_BUTTONS {
            let caption = if compact_material && mode == PreviewMode::Material { "Mat" } else { label };
            let width = preview_text_width(caption);
            let button = preview_button(tree, state, bar, id, caption, width, state.preview_mode == mode, pk::PINK);
            tree.get_mut(button).unwrap().accessible_label = Some(label.into());
        }
    }
    if layout.stacked {
        let spacer = kit::spacer(tree, "PreviewHeaderBar::sp");
        tree.add_child(bar, spacer);
    }

    let reset = kit::icon_btn(tree, state, "PrevResetOrbitBtn", ic::ROTATE_CCW, PREVIEW_ICON, 13.0, false, pk::TEXT);
    tree.get_mut(reset).unwrap().accessible_label = Some("Reset preview orbit and zoom".into());
    if layout.stacked { tree.add_child(bar, reset); }

    let mut row = bar;
    let mut row_index = 0;
    for (&(id, label, mode), index) in SHADING_BUTTONS.iter().zip(layout.shade_rows) {
        if index != row_index {
            row_index = index;
            row = preview_row(tree, format!("PreviewShadingBar_{index}"));
            tree.add_child(outer, row);
        }
        let width = preview_text_width(label).min((layout.width - 2.0 * PREVIEW_PAD).max(1.0));
        preview_button(tree, state, row, id, label, width, state.preview_debug == mode, pk::INFO);
    }

    if !layout.stacked { tree.add_child(bar, reset); }

    if layout.viewport_height < 1.0 { return; }
    if layout.controls_height > 0.0 {
        crate::inspector_skinned_3d::preview_controls(tree, state, outer, layout.controls_height);
    }
    let pvp = tree.spawn(
        "MaterialPreviewViewport",
        WidgetKind::ViewportSlot { view_id: 1, title: "Preview3D".into() },
        UiStyle { width: Some(layout.width), height: Some(layout.viewport_height), corner_radius: 0.0, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
    );
    tree.add_child(outer, pvp);

    let foot = kit::row(tree, "PreviewFooter", PREVIEW_FOOT_H, 6.0, [10.0, 10.0]);
    tree.set_style(foot, UiStyle { fill_color: pk::TITLE, ..tree.get(foot).unwrap().style });
    let sphere = !layout.asset_model && state.preview_mode == PreviewMode::Material;
    let displayed = if sphere { builtin_mesh_metadata(1) } else {
        meta.filter(|meta| meta.mesh_id != me_scene::skinning_3d::UNRESOLVED_MESH)
    };
    let summary = displayed.map_or_else(
        || "Mesh preview unavailable".to_owned(),
        |meta| format!("{} │ {}v · {}t · {:.1} KiB",
            if sphere { "Material sphere" } else { &meta.name },
            meta.vertex_count, meta.triangle_count, meta.vram_bytes as f32 / 1024.0),
    );
    let status = layout.mesh_status.filter(|_| !sphere && displayed.is_some());
    let (summary, color) = if let Some(status) = status {
        (format!("{status} │ {summary}"), pk::WARN)
    } else { (summary, pk::INFO) };
    let label = kit::text_grow(tree, "PreviewFooter::lbl", &summary, 10.0, color, FontKind::Mono);
    tree.get_mut(label).unwrap().accessible_label = Some(summary);
    tree.add_child(foot, label);
    tree.add_child(outer, foot);
}

/// Unity `Model Importer` Asset Inspector when a `.glb` / `.gltf` file is selected in `Project`.
pub fn build_glb_model_inspector(
    tree: &mut UiTree,
    state: &EditorState,
    path: &Path,
    w: f32,
    h: f32,
) -> UiNodeId {
    let meta = crate::inspector_skinned_3d::metadata(state, path);
    let preview = PreviewDrawerLayout::new(state, w, h - 80.0, true);
    let scroll_h = (h - preview.height()).max(1.0);

    let outer = tree.spawn(
        "InspectorOuter",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, flex_shrink: 0.0, ..Default::default() },
    );
    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(scroll_h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 6.0, pad: Some([10.0; 4]), width: Some(w), absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..Default::default() },
    );

    let hdr = kit::row(tree, "GlbInspHdr", 32.0, 8.0, [2.0, 2.0]);
    let icn = kit::icon(tree, "GlbInspHdr::ic", ic::BOX, 18.0, pk::IC_MODEL);
    let title = kit::text_grow(tree, "GlbInspHdr::lbl", &format!("{} (Model Importer)", path.file_stem().unwrap_or_default().to_string_lossy()), 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, title);
    tree.add_child(content, hdr);

    crate::inspector_skinned_3d::importer_contents(tree, state, content, hdr, path, meta.as_ref(), w);

    if state.show_material_preview && preview.controls_height == 0.0
        && crate::inspector_skinned_3d::has_preview_controls(state)
    {
        // Use the scrollable area on short panes instead of squeezing the viewport away.
        if preview.viewport_height >= 1.0 {
            crate::inspector_skinned_3d::preview_controls(tree, state, content, PREVIEW_CONTROLS_H);
        } else {
            crate::inspector_skinned_3d::wrapped(tree, content, "GlbPreviewSpace", "Increase Inspector height to preview animation", w - 20.0, pk::WARN);
        }
    }
    tree.add_child(body, content);
    tree.add_child(outer, body);
    attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), preview);
    outer
}

/// Upload any newly selected `.glb` / `.gltf` asset in `Project` to `SceneRenderer` so the 3D Preview renders the real model!
pub fn sync_selected_glb_preview(state: &EditorState, renderer: &mut me_render::SceneRenderer) {
    crate::inspector_skinned_3d::sync_preview(state, renderer);
}

fn compute_world_bounds(wt: &WorldTransform, min: [f32; 3], max: [f32; 3]) -> (Vec3, Vec3) {
    let m = wt.to_mat4();
    let corners = [
        Vec3::new(min[0], min[1], min[2]), Vec3::new(max[0], min[1], min[2]),
        Vec3::new(min[0], max[1], min[2]), Vec3::new(max[0], max[1], min[2]),
        Vec3::new(min[0], min[1], max[2]), Vec3::new(max[0], min[1], max[2]),
        Vec3::new(min[0], max[1], max[2]), Vec3::new(max[0], max[1], max[2]),
    ];
    let mut wmin = Vec3::splat(f32::INFINITY);
    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
    for c in corners {
        let wc = m.transform_point3(c);
        wmin = wmin.min(wc);
        wmax = wmax.max(wc);
    }
    ((wmin + wmax) * 0.5, (wmax - wmin).abs())
}

fn texture_layer_label(state: &EditorState, sources: Option<&me_scene::MeshTextureRefs>, layer: u32, is_normal: bool) -> String {
    if let Some(source) = sources.and_then(|s| s.get(is_normal)) {
        return match state.project_map_path(source) {
            Some(path) if layer != 0 => path,
            Some(path) => format!("Unbound: {path}"),
            None => format!("Missing: {}", source.path),
        };
    }
    if !is_normal && layer == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO { return "Model source base map".into(); }
    if layer == 0 {
        return if is_normal { "None (Flat)".into() } else { "None (White)".into() };
    }
    if let Some((name, _, _)) = state.custom_textures.iter().find(|(_, lid, nrm)| *lid == layer && *nrm == is_normal) {
        return format!("{name} (#{layer})");
    }
    format!("Texture Layer #{layer}")
}

fn uv_pair_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, label: &str, v: [f32; 2]) {
    let r = prop_row(tree, parent, &format!("{prefix}_Row"), label);
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1])] {
        let field_key = format!("{prefix}_{ax}");
        let id = format!("Scrub_{field_key}");
        let editing = state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(field_key.as_str())
            && state.skin_ui.uv_number.is_some_and(|(owner, _)| state.inspected_entity() == Some(owner));
        let f = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                gap: 4.0,
                pad: Some([6.0, 0.0, 4.0, 0.0]),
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
                WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: "1".into(), focused: true, ime_preedit: state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(20.0), text_color: pk::WHITE, text_align: TextAlign::Left, font_size: 12.0, ..Default::default() },
            );
            tree.add_child(f, inp);
        } else {
            let t = kit::text_grow(tree, format!("{id}::v"), &fmt_num(val), 12.0, pk::HI, FontKind::Sans);
            tree.add_child(f, t);
        }
        tree.add_child(r, f);
    }
}
