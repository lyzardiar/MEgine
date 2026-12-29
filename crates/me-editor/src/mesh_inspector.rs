//! Unity-aligned 3-part Mesh Inspector + Interactive Dual-Mode 3D Preview + GLB Model Importer:
//! 1. `Mesh Filter` component: Mesh picker (6 built-ins + project GLBs) + embedded Topology/VRAM/AABB card
//! 2. `Mesh Renderer` component: `[x]` enabled toggle, `Materials` (copy from asset, save instance), `Lighting` (`Cast/Receive Shadows`),
//!    `Additional Settings` (`Dynamic Occlusion` + live transformed `World Bounds`)
//! 3. `Material (Shader)` foldout: Shader dropdown, `Base Map` + `Base Color`, `Metallic`, `Roughness`,
//!    `Normal Map` + `Scale`, `Emission`, `UV Tiling` & `UV Offset`
//! 4. Bottom `PREVIEW` drawer: `[Mesh | Material]` mode toggle + `[Lit | Shaded wire | Wireframe | Normals | Albedo] + orbit reset` + LMB 360° orbit
//!    + Unity footer status strip (`Vertices · Triangles · Submesh · VRAM · Bounds`).

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, component_header_checkable, inspector_slider, picker_field, prop_row, section_body};
use crate::{asset_db::{MaterialMap, MaterialMapUi}, inspector_style as style, kit};
use crate::state::{EditorState, OpenMenu, PreviewMode};
use crate::theme_ext::{hex, pk};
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

pub(crate) const PREVIEW_HDR_H: f32 = 28.0;
pub(crate) const PREVIEW_VP_H: f32 = 148.0;
pub(crate) const PREVIEW_FOOT_H: f32 = 22.0;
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
    let source = app.world.get::<me_scene::skinning_3d::StaticMesh3D>(e).map(|binding| (binding.model_guid, binding.model_path.as_str()))
        .or_else(|| app.world.get::<me_render::SkinnedMesh3D>(e).map(|binding| (binding.model_guid, binding.model_path.as_str())));
    let source_path = source.map(|(_, path)| path);
    let unassigned = mr.mesh_id == me_scene::skinning_3d::UNRESOLVED_MESH && source.is_some_and(|(guid, path)| guid.is_none() && path.is_empty());
    let mesh_badge = if mr.mesh_id == me_scene::skinning_3d::UNRESOLVED_MESH {
        if unassigned { "Unassigned".into() }
        else if let Some(path) = source_path.filter(|path| !path.is_empty()) {
            Path::new(path).file_name().and_then(|name| name.to_str()).map_or_else(|| format!("Unresolved: {path}"), ToOwned::to_owned)
        } else { "Missing (Mesh)".into() }
    } else if let Some(path) = source_path {
        Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path).to_owned()
    } else if let Some(meta) = &meta {
        if meta.vertex_count == 0 { "Missing (Mesh)".into() }
        else if meta.is_builtin { format!("{} (Built-in #{})", meta.name, meta.mesh_id) }
        else { format!("{} (#{})", meta.name, meta.mesh_id) }
    } else {
        format!("Mesh #{} unavailable", mr.mesh_id)
    };

    // 1. MESH FILTER COMPONENT
    let open_mf = !state.fold_mesh_filter;
    component_header(tree, state, content, "Fold_MeshFilter", Some((ic::HEXAGON, pk::IC_MESH)),
        &format!("{} (Mesh Filter)", meta.as_ref().map_or("Mesh", |meta| meta.name.as_str())), open_mf,
        Some(("CompMenu_MeshFilter", ic::MORE_VERTICAL)));
    if open_mf {
        let sec = section_body(tree, "InspMeshFilterBody");
        tree.add_child(content, sec);
        let r = prop_row(tree, sec, "MeshRow", "Mesh");
        let compact = crate::insp_widgets::inspector_available_width(tree, content) < 300.0;
        let short = meta.as_ref().filter(|m| compact && source_path.is_none() && m.is_builtin && m.vertex_count > 0);
        let f = picker_field(tree, state, "InspMeshField", Some((ic::HEXAGON, pk::IC_MESH)),
            short.map_or(&mesh_badge, |m| m.name.as_str()),
            state.open_menu == OpenMenu::MeshPick && state.component_search.model_anchor.is_none());
        if short.is_some() { tree.get_mut(f).unwrap().accessible_label = Some(mesh_badge); }
        tree.add_child(r, f);

        if !unassigned { mesh_statistics(tree, sec, meta.as_ref()); }
    }

    // 2. MESH RENDERER COMPONENT
    let open_mr = !state.fold_mesh;
    component_header_checkable(tree, state, content, "Fold_Mesh", "MrEnabledToggle", mr.enabled,
        Some((ic::LAYERS, pk::IC_MODEL)), "Mesh Renderer", open_mr, "CompMenu_MeshRenderer");
    if open_mr {
        let sec = section_body(tree, "InspMeshRendererBody");
        tree.add_child(content, sec);

        if crate::insp_widgets::section_fold(tree, state, sec, MATERIALS_GROUP, "Materials",
            !state.canvas_fields_folded.contains(MATERIALS_GROUP)) {
            let mr_row = crate::insp_widgets::property_rows(tree, sec, "MrMatElem0", "Element 0", 168.0, 4.0).1;
            let picker = picker_field(tree, state, "MaterialPickBtn", Some((ic::CIRCLE, pk::IC_MESH)), "Copy from...", state.open_menu == OpenMenu::MaterialPick);
            let save_btn = kit::text_btn(tree, state, "SaveMatAssetBtn", None, "Save As", false, 22.0, true, false,
                if state.is_playing { pk::MUTED } else { pk::TEXT });
            if state.is_playing { tree.get_mut(save_btn).unwrap().kind = WidgetKind::Panel; }
            crate::controls::material_drop::highlight(state, tree, picker);
            tree.add_child(mr_row, picker);
            tree.add_child(mr_row, save_btn);
            let drop_id = crate::asset_db::typed_material::drop_name(e);
            let mf = kit::text(tree, drop_id, "Drop .mmat or .mmat.ron here", 11.0, pk::MUTED, FontKind::Sans, None);
            tree.get_mut(mf).unwrap().accessible_label = Some("Drop a compatible .mmat.ron or .mmat file to apply material factors".into());
            tree.add_child(sec, mf);
        }

        if crate::insp_widgets::section_fold(tree, state, sec, LIGHTING_GROUP, "Lighting & Shadows",
            !state.canvas_fields_folded.contains(LIGHTING_GROUP)) {
            let cs_row = crate::insp_widgets::property_rows(tree, sec, "CastShadowsRow", "Cast Shadows", 88.0, 4.0).1;
            let cs_pick = picker_field(tree, state, "ShadowModePickBtn", None, mr.cast_shadows.label(),
                state.open_menu == OpenMenu::ShadowModePick);
            tree.add_child(cs_row, cs_pick);
            checkbox_row(tree, sec, "MrRecvShadowsToggle", "Receive Shadows", mr.receive_shadows);
        }

        if crate::insp_widgets::section_fold(tree, state, sec, ADDITIONAL_GROUP, "Additional Settings",
            !state.canvas_fields_folded.contains(ADDITIONAL_GROUP)) {
            let occlusion = crate::insp_widgets::checkbox_property(tree, sec, "MrDynOccRow", "Dynamic Occlusion", 0.0);
            let editable = crate::inspector_actions::components::blocked(state, app, e).is_empty();
            let toggle = crate::insp_widgets::checkbox_control(tree, "MrDynOccToggle", mr.dynamic_occlusion, editable);
            tree.get_mut(toggle).unwrap().accessible_label = Some("Allow opaque built-in meshes on dynamic objects to be culled behind solid cubes in Lit view".into());
            tree.add_child(occlusion, toggle);

            if let Some(meta) = meta.as_ref().filter(|m| m.vertex_count > 0) && let Some(wt) = app.world.get::<WorldTransform>(e) {
                let posed = crate::inspector_skinned_3d::posed_bounds(app, state, e, meta, wt.to_mat4());
                let (wc, ws) = posed.unwrap_or_else(|| compute_world_bounds(wt, meta.aabb_min, meta.aabb_max));
                let label = if posed.is_some() { "Skinned World AABB" } else { "World AABB" };
                let wb_txt = format!("{label}: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})", wc.x, wc.y, wc.z, ws.x, ws.y, ws.z);
                crate::insp_widgets::property_message(tree, sec, "MrWorldBounds", &wb_txt, pk::MUTED);
            }
        }
    }

    let width = crate::insp_widgets::inspector_available_width(tree, content);
    crate::inspector_skinned_3d::entity_section(tree, app, state, content, e, width);

    // 3. MATERIAL (SHADER) FOLDOUT
    let shader_lbl = shader_name(mr.shading_model);
    let open_mat = !state.fold_material;
    component_header(tree, state, content, "Fold_Material", Some((ic::CIRCLE, pk::IC_MESH)),
        &format!("Material — {shader_lbl}"), open_mat, Some(("CompMenu_Material", ic::MORE_VERTICAL)));
    if open_mat {
        let maps = app.world.get::<me_scene::MaterialMaps>(e);
        let sec = section_body(tree, "InspMaterialBody");
        tree.add_child(content, sec);
        material_properties(tree, state, sec, mr, maps);
        let binding = app.world.get::<me_scene::MeshSurfaceShaderRef>(e);
        let value = binding.map_or("None", |shader| if shader.path.is_empty() { "Assigned Shader" } else { &shader.path });
        let row = prop_row(tree, sec, "SurfaceShaderRow", "Custom Surface Shader");
        let field = picker_field(tree, state, "SurfaceShaderPickBtn", Some((ic::FILE_CODE_2, pk::IC_MESH)), value, state.open_menu == OpenMenu::SurfaceShaderPick);
        if !crate::inspector_actions::material::editable(state, app, e) { tree.get_mut(field).unwrap().kind = WidgetKind::Panel; }
        tree.add_child(row, field);
    }
}

pub(crate) fn shader_name(model: u32) -> &'static str {
    use crate::inspector_actions::material::SHADERS;
    SHADERS.get(model as usize).copied().unwrap_or(SHADERS[0])
}

pub(crate) fn material_properties(tree: &mut UiTree, state: &EditorState, sec: UiNodeId, mr: &MeshRenderer, maps: Option<&me_scene::MaterialMaps>) {
    let shader_lbl = shader_name(mr.shading_model);
    let sr = prop_row(tree, sec, "ShaderRow", "Shader");
    let sf = picker_field(tree, state, "CycleShaderBtn", None, shader_lbl, state.open_menu == OpenMenu::ShaderPick);
    tree.add_child(sr, sf);

    checkbox_row(tree, sec, "MatTransparentToggle", "Transparent", mr.transparent);
    checkbox_row(tree, sec, "MatDoubleSidedToggle", "Double Sided", mr.double_sided);
    inspector_slider(tree, state, sec, "Slider_AlphaCutoff", "Alpha Cutoff", mr.alpha_cutoff);

    texture_row(tree, state, sec, mr, maps, MaterialMap::Base, "AlbedoTexRow", "Base Map");

    let cr = prop_row(tree, sec, "AlbedoRow", "Base Color");
    let sw = color_swatch_btn(tree, state, "OpenColor_Base", mr.base_color);
    tree.add_child(cr, sw);

    inspector_slider(tree, state, sec, "Slider_Metallic", "Metallic", mr.metallic);
    inspector_slider(tree, state, sec, "Slider_Roughness", "Roughness", mr.roughness);

    texture_row(tree, state, sec, mr, maps, MaterialMap::Orm, "OrmTexRow", "ORM Map");
    texture_row(tree, state, sec, mr, maps, MaterialMap::Normal, "NormalTexRow", "Normal Map");
    if mr.normal_tex > 0 || maps.is_some_and(|m| m.normal.is_some()) || crate::asset_db::material_inspector::active(state) {
        inspector_slider(tree, state, sec, "Slider_NormalScale", "Normal Scale", mr.normal_scale);
    }

    texture_row(tree, state, sec, mr, maps, MaterialMap::Emission, "EmissionTexRow", "Emission Map");
    let er = prop_row(tree, sec, "EmissiveRow", "Emission");
    let esw = color_swatch_btn(tree, state, "OpenColor_Emissive", [mr.emissive[0], mr.emissive[1], mr.emissive[2], 1.0]);
    tree.add_child(er, esw);

    uv_pair_row(tree, state, sec, "UvTile", "UV Tiling", mr.uv_tiling.map(Some));
    uv_pair_row(tree, state, sec, "UvOff", "UV Offset", mr.uv_offset.map(Some));
}

pub(crate) fn mesh_counts(meta: &MeshMetadata, separator: &str) -> String {
    let triangles = if meta.triangle_count == 1 { "triangle" } else { "triangles" };
    let submeshes = if meta.submesh_count == 1 { "submesh" } else { "submeshes" };
    format!("{} vertices{separator}{} {triangles}{separator}{} {submeshes}", meta.vertex_count, meta.triangle_count, meta.submesh_count)
}

fn mesh_statistics(tree: &mut UiTree, parent: UiNodeId, meta: Option<&MeshMetadata>) {
    let Some(meta) = meta.filter(|m| m.vertex_count > 0) else {
        crate::insp_widgets::property_message(tree, parent, "MeshFilterCard::missing", "Mesh unavailable. Check the model reference.", pk::ERR);
        return;
    };
    let c = meta.local_center();
    let s = meta.local_size();
    let streams = if meta.skin_vertex_stride > 0 { format!(" + Skin ({} B/vtx)", meta.skin_vertex_stride) } else { String::new() };
    let space = if meta.skin_vertex_stride > 0 { "Bind Pose · " } else { "" };
    let stats = [
        mesh_counts(meta, ", "),
        format!("Pos · Norm · UV0 · Tan ({} B/vtx){streams}", meta.vertex_stride),
        format!("{space}Center ({:.2}, {:.2}, {:.2})   Size ({:.2}, {:.2}, {:.2})", c[0], c[1], c[2], s[0], s[1], s[2]),
        format!("Mesh data {:.1} KiB · Slot #{}", meta.vram_bytes as f32 / 1024.0, meta.mesh_id),
    ];
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let width = crate::insp_widgets::inspector_available_width(tree, parent) - left - right - 2.0;
    let group = tree.spawn("MeshFilterCard", WidgetKind::Panel, UiStyle { gap: 1.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, group);
    for (index, line) in stats.iter().enumerate() {
        crate::canvas_binding_ui::wrapped_label(tree, group, &format!("MeshFilterCard::l{index}"), line, if index == 0 { pk::TEXT } else { pk::MUTED }, width);
    }
}

pub fn build_mesh_telemetry_card(tree: &mut UiTree, id: &str, meta: Option<&MeshMetadata>) -> UiNodeId {
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 3.0, pad: Some([10.0, 7.0, 10.0, 7.0]), corner_radius: 5.0,
        border_width: 1.0, border_color: pk::LINE, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default()
    });
    let Some(meta) = meta else {
        let status = kit::text(tree, format!("{id}::unavailable"), "Mesh statistics unavailable", 10.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(card, status);
        return card;
    };
    let (c, s, kb) = (meta.local_center(), meta.local_size(), meta.vram_bytes as f32 / 1024.0);
    let lines = [
        (format!("Verts: {}  ·  Tris: {}", meta.vertex_count, meta.triangle_count), pk::INFO),
        (format!("Packed vertex stride: {} B", meta.vertex_stride), pk::TEXT),
        (format!("Local AABB: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})", c[0], c[1], c[2], s[0], s[1], s[2]), pk::TEXT),
        (format!("Mesh payload: {kb:.1} KiB"), pk::OK),
    ];
    for (idx, (txt, col)) in lines.iter().enumerate() {
        let l = tree.spawn(format!("{id}::l{idx}"), WidgetKind::Label { text: txt.clone(), font_size: 10.0 }, UiStyle {
            height: Some(15.0), text_color: *col, font: FontKind::Mono, text_align: TextAlign::Left,
            ellipsis: true, flex_shrink: 0.0, ..Default::default()
        });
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
    show_modes: bool,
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
        let show_modes = !asset_model || crate::inspector_skinned_3d::show_material_mode_buttons(state);
        let inner = (width - 2.0 * PREVIEW_PAD).max(1.0);
        let title_width = (kit::measure("Preview", 12.0, FontKind::SansSemibold) + 2.0).ceil();
        let geometry_width: f32 = if !show_modes { 0.0 } else {
            GEOMETRY_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label) + PREVIEW_BUTTON_GAP).sum()
        };
        let top_width = if expanded { 2.0 * (PREVIEW_ICON + PREVIEW_BUTTON_GAP) + geometry_width } else {
            PREVIEW_ICON + PREVIEW_BUTTON_GAP
        };
        let shade_width: f32 = SHADING_BUTTONS.iter().map(|&(_, label, _)| preview_text_width(label) + PREVIEW_BUTTON_GAP).sum();
        let title_visible = top_width + title_width + if expanded { PREVIEW_BUTTON_GAP } else { 0.0 } <= inner;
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
        Self { width, asset_model, show_modes, expanded, stacked, title_visible, shade_rows, viewport_height, controls_height, mesh_status: None }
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

#[allow(clippy::too_many_arguments)]
fn preview_button(
    tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str,
    accessible: &str, width: f32, active: bool, active_fg: [f32; 4],
) -> UiNodeId {
    let (fill, border_width, border_color) = if active {
        (pk::BTN, 1.0, pk::BTN_BORDER)
    } else if state.hovered == id {
        (pk::HOVER, 0.0, pk::CLEAR)
    } else {
        (pk::CLEAR, 0.0, pk::CLEAR)
    };
    let fg = if active { active_fg } else { pk::MUTED };
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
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

/// Interactive Mesh and Material preview at the bottom of the Inspector.
pub(crate) fn attach_dual_preview_drawer(
    tree: &mut UiTree, outer: UiNodeId, state: &EditorState, meta: Option<&MeshMetadata>, layout: PreviewDrawerLayout,
) {
    let line = kit::hline(tree, "MatPreview::line");
    tree.get_mut(line).unwrap().style.fill_color = style::EDGE;
    tree.add_child(outer, line);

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
    if layout.stacked {
        let sp = kit::spacer(tree, "PreviewHeaderBar::sp");
        tree.add_child(bar, sp);
    }

    let reset = kit::icon_btn(tree, state, "PrevResetOrbitBtn", ic::ROTATE_CCW, PREVIEW_ICON, 13.0, false, pk::TEXT);
    tree.get_mut(reset).unwrap().accessible_label = Some("Reset preview orbit and zoom".into());
    if layout.stacked { tree.add_child(bar, reset); }

    let (mut row, mut row_index) = (bar, 0);
    for (&(id, label, mode), index) in SHADING_BUTTONS.iter().zip(layout.shade_rows) {
        if index != row_index {
            row_index = index;
            row = preview_row(tree, format!("PreviewShadingBar_{index}"), layout.width, style::GROUP);
            tree.add_child(outer, row);
        }
        let width = preview_text_width(label).min((layout.width - 2.0 * PREVIEW_PAD).max(1.0));
        preview_button(tree, state, row, id, label, label, width, state.preview_debug == mode, pk::INFO);
    }

    if !layout.stacked { tree.add_child(bar, reset); }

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
    let displayed = if sphere { builtin_mesh_metadata(1) } else {
        meta.filter(|meta| meta.mesh_id != me_scene::skinning_3d::UNRESOLVED_MESH)
    };
    let summary = if gltf_mat {
        "Sphere · glTF factors only".to_owned()
    } else {
        displayed.map_or_else(
            || "Mesh preview unavailable".to_owned(),
            |meta| format!("{} │ {}v · {}t · {:.1} KiB",
                if sphere { "Material sphere" } else { &meta.name },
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

/// Unity `Model Importer` Asset Inspector when a `.glb` / `.gltf` file is selected in `Project`.
pub fn build_glb_model_inspector(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let meta = crate::inspector_skinned_3d::metadata(state, path);
    let preview = PreviewDrawerLayout::new(state, w, h - 80.0, true);
    let scroll_h = (h - preview.height()).max(1.0);

    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(scroll_h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 6.0, pad: Some([10.0; 4]), width: Some(w), absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..Default::default() });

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

pub(crate) fn sync_mesh_inspector(state: &mut EditorState, renderer: &mut me_render::SceneRenderer) {
    crate::inspector_skinned_3d::sync_preview(state, renderer);
    let meshes = renderer.all_meshes();
    let unchanged = meshes.len() == state.mesh_registry_snapshot.len()
        && meshes.iter().zip(&state.mesh_registry_snapshot).all(|(a, b)| {
            (a.mesh_id, a.vertex_count, a.triangle_count, a.submesh_count, a.vram_bytes, &a.name, &a.source_path)
                == (b.mesh_id, b.vertex_count, b.triangle_count, b.submesh_count, b.vram_bytes, &b.name, &b.source_path)
        });
    if !unchanged { meshes.clone_into(&mut state.mesh_registry_snapshot); }
}

fn compute_world_bounds(wt: &WorldTransform, min: [f32; 3], max: [f32; 3]) -> (Vec3, Vec3) {
    let m = wt.to_mat4();
    let (mut wmin, mut wmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for i in 0..8 {
        let p = Vec3::new(if i & 1 == 0 { min[0] } else { max[0] }, if i & 2 == 0 { min[1] } else { max[1] }, if i & 4 == 0 { min[2] } else { max[2] });
        let wc = m.transform_point3(p);
        wmin = wmin.min(wc);
        wmax = wmax.max(wc);
    }
    ((wmin + wmax) * 0.5, (wmax - wmin).abs())
}

pub(crate) fn texture_value(state: &EditorState, map: MaterialMap, layer: u32, reference: Option<&me_scene::TextureReference>) -> String {
    if let Some(reference) = reference {
        let path = &state.project_textures.resolved(reference).path;
        let name = path.rsplit('/').next().unwrap_or(path);
        if layer == 0 { format!("Missing ({name})") } else { name.to_owned() }
    } else if crate::asset_db::material_inspector::preserve(state, map) { "Keep mesh texture".into() }
    else if layer == 0 { map.empty_label().to_owned() } else { format!("Texture Layer #{layer}") }
}

fn texture_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, mr: &MeshRenderer, maps: Option<&me_scene::MaterialMaps>, map: MaterialMap, row: &str, label: &str) {
    let value = texture_value(state, map, map.layer(mr), maps.and_then(|maps| maps.get_map(map)));
    let row = crate::insp_widgets::property_rows(tree, parent, row, label, 125.0, 4.0).1;
    let field = picker_field(tree, state, map.button(), Some((ic::IMAGE, pk::IC_IMAGE)), &value, state.open_menu == OpenMenu::TexturePick(map));
    crate::controls::material_drop::highlight(state, tree, field);
    tree.add_child(row, field);
}

pub(crate) fn uv_pair_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, label: &str, v: [Option<f32>; 2]) {
    let r = crate::insp_widgets::property_rows(tree, parent, &format!("{prefix}_Row"), label, 114.0, 4.0).1;
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1])] {
        let id = format!("Scrub_{prefix}_{ax}");
        let axis = Some((ax, color));
        let invalid = match val {
            Some(val) => crate::insp_widgets::number_box(tree, state, r, &id, val, axis),
            None => crate::insp_widgets::number_text(tree, state, r, &id, crate::inspector_actions::transforms::MIXED.into(), false, axis),
        };
        if invalid {
            crate::insp_widgets::property_message(tree, parent, &format!("{id}_Error"), "Enter a finite number.", pk::ERR);
        }
    }
}
