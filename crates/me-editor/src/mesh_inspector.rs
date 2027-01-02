//! Unity-aligned 3-part Mesh Inspector + Interactive Dual-Mode 3D Preview + GLB Model Importer:
//! 1. `Mesh Filter` component: Mesh picker (6 built-ins + project GLBs) + embedded Topology/VRAM/AABB card
//! 2. `Mesh Renderer` component: `[x]` enabled toggle, `Materials` (copy from asset, save instance), `Lighting` (`Cast/Receive Shadows`),
//!    `Additional Settings` (`Dynamic Occlusion` + live transformed `World Bounds`)
//! 3. `Material (Shader)` foldout: Shader dropdown, `Base Map` + `Base Color`, `Metallic`, `Roughness`,
//!    `Normal Map` + `Scale`, `Emission`, `UV Tiling` & `UV Offset`
//! 4. Bottom `PREVIEW` drawer: `[Mesh | Material]` mode toggle + `[Lit | Shaded wire | Wireframe | Normals | Albedo] + orbit reset` + LMB 360° orbit
//!    + Unity footer status strip (`Vertices · Triangles · Submesh · VRAM · Bounds`).

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header, component_header_checkable, inspector_slider, picker_field, ping_icon_btn, prop_row, section_body};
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

#[path = "mesh_inspector/preview_drawer.rs"]
mod preview_drawer;
pub(crate) mod shader_props;
pub(crate) use preview_drawer::{
    DEFAULT_VP_H, PREVIEW_CONTROLS_H, PREVIEW_FOOT_H, PREVIEW_HDR_H, PREVIEW_VP_H,
    PreviewDrawerLayout, RESIZE_GRIP, attach_dual_preview_drawer, next_preview_light,
    next_preview_primitive, preview_shading,
};

#[cfg(test)]
#[path = "mesh_inspector/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mesh_inspector/interaction_tests.rs"]
mod interaction_tests;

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
        let avail_w = crate::insp_widgets::inspector_available_width(tree, content);
        let compact = avail_w < 300.0;
        let short = meta.as_ref().filter(|m| compact && source_path.is_none() && m.is_builtin && m.vertex_count > 0);
        let f = picker_field(tree, state, "InspMeshField", Some((ic::HEXAGON, pk::IC_MESH)),
            short.map_or(&mesh_badge, |m| m.name.as_str()),
            state.open_menu == OpenMenu::MeshPick && state.component_search.model_anchor.is_none());
        if short.is_some() { tree.get_mut(f).unwrap().accessible_label = Some(mesh_badge); }
        tree.add_child(r, f);
        let has_project_mesh = source.is_some_and(|(guid, p)| guid.is_some_and(|g| !g.is_zero()) || !p.trim().is_empty());
        if has_project_mesh || avail_w >= 326.0 {
            let mesh_ping = ping_icon_btn(tree, state, "MeshPingAssetBtn", has_project_mesh,
                if has_project_mesh { "Locate Mesh in Project" } else { "Built-in Mesh (no project file)" });
            tree.add_child(r, mesh_ping);
        }

        if !unassigned { mesh_statistics(tree, state, sec, meta.as_ref()); }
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
            let mat_label = bound_material_label(app, e, mr);
            let picker = picker_field(tree, state, "MaterialPickBtn", Some((ic::CIRCLE, pk::IC_MESH)), &mat_label, state.open_menu == OpenMenu::MaterialPick);
            let has_project_mat = app.world.get::<me_scene::MeshSurfaceShaderRef>(e).is_some_and(|r| {
                let p = r.path.to_ascii_lowercase();
                p.ends_with(".mmat.ron") || p.ends_with(".mmat") || p.ends_with(".mat.ron")
            });
            let avail_w = crate::insp_widgets::inspector_available_width(tree, sec);
            let mat_ping_tip = if has_project_mat { "Locate Material in Project" } else { "Inline material — click Save As to create a project asset" };
            let save_btn = kit::text_btn(tree, state, "SaveMatAssetBtn", None, "Save As", false, 22.0, true, false,
                if state.is_playing { pk::MUTED } else { pk::TEXT });
            if state.is_playing { tree.get_mut(save_btn).unwrap().kind = WidgetKind::Panel; }
            tree.add_child(mr_row, picker);
            if avail_w >= 240.0 {
                let mat_ping = ping_icon_btn(tree, state, "MatPingAssetBtn", has_project_mat, mat_ping_tip);
                tree.add_child(mr_row, mat_ping);
            }
            tree.add_child(mr_row, save_btn);
            let drop_id = crate::asset_db::typed_material::drop_name(e);
            let mat_drag = crate::controls::material_drop::is_material_drag(state);
            let drop_chip = tree.spawn(drop_id, WidgetKind::Label {
                text: "Drop .mmat or .mmat.ron here".into(),
                font_size: 10.5,
            }, UiStyle {
                height: Some(20.0), pad: Some([6.0, 0.0, 6.0, 0.0]),
                corner_radius: 2.0, border_width: 1.0, flex_shrink: 0.0,
                border_color: if mat_drag { pk::ACCENT } else { style::OUTLINE },
                fill_color: style::INPUT,
                text_color: if mat_drag { pk::HI } else { pk::DIM },
                font: FontKind::Sans, text_align: TextAlign::Center,
                ..Default::default()
            });
            tree.get_mut(drop_chip).unwrap().accessible_label = Some("Drop a compatible .mmat.ron or .mmat file to apply material factors".into());
            if avail_w < 240.0 && has_project_mat {
                let drop_row = kit::row(tree, "MrMatDropRow", crate::insp_widgets::FIELD_H, 4.0, [0.0; 2]);
                tree.set_style(drop_chip, UiStyle { flex_grow: 1.0, width: Some(0.0), ..tree.get(drop_chip).unwrap().style });
                let mat_ping = ping_icon_btn(tree, state, "MatPingAssetBtn", true, mat_ping_tip);
                tree.add_child(drop_row, drop_chip);
                tree.add_child(drop_row, mat_ping);
                tree.add_child(sec, drop_row);
            } else {
                tree.add_child(sec, drop_chip);
            }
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
        let has_shader_file = binding.is_some_and(|shader| {
            let p = shader.path.trim();
            let lower = p.to_ascii_lowercase();
            let is_mat = lower.ends_with(".mmat.ron") || lower.ends_with(".mmat") || lower.ends_with(".mat.ron");
            !is_mat && (shader.guid.is_some_and(|g| !g.is_zero()) || !p.is_empty())
        });
        let shader_ping = ping_icon_btn(tree, state, "SurfaceShaderPingBtn", has_shader_file,
            if has_shader_file { "Locate Surface Shader in Project" } else { "No custom surface shader assigned" });
        tree.add_child(row, shader_ping);
        shader_props::build_section(tree, app, state, sec, e);
    }
    crate::inspector_advanced_pbr::build(tree, app, state, content, e);
    crate::inspector_morph_targets::build(tree, app, state, content, e);
}

pub(crate) fn shader_name(model: u32) -> &'static str {
    use crate::inspector_actions::material::SHADERS;
    SHADERS.get(model as usize).copied().unwrap_or(SHADERS[0])
}

pub(crate) fn bound_material_label(app: &App, entity: Entity, mr: &MeshRenderer) -> String {
    if let Some(binding) = app.world.get::<me_scene::MeshSurfaceShaderRef>(entity)
        && !binding.path.is_empty()
    {
        let lower = binding.path.to_ascii_lowercase();
        if lower.ends_with(".mmat.ron") || lower.ends_with(".mmat") || lower.ends_with(".mat.ron") {
            let path = Path::new(&binding.path);
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(&binding.path);
            let stem = Path::new(stem).file_stem().and_then(|s| s.to_str()).unwrap_or(stem);
            return stem.to_owned();
        }
    }
    if mr.shading_model == 0 {
        "Default Lit (Inline)".into()
    } else {
        format!("{} (Inline)", shader_name(mr.shading_model))
    }
}

fn mat_sub_fold(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, open: bool, action: Option<(&str, char)>) -> bool {
    let bar = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(17.0), flex_shrink: 0.0, gap: 4.0, pad: Some([2.0, 0.0, 2.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 2.0,
        fill_color: if state.hovered == id { style::HEADER_HOVER } else { pk::CLEAR }, ..Default::default()
    });
    let arrow = kit::icon(tree, format!("{id}::chevron"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 11.0, pk::TEXT);
    let text = kit::text_grow(tree, format!("{id}::label"), title, 11.0, pk::TEXT, FontKind::SansSemibold);
    tree.get_mut(bar).unwrap().accessible_label = Some(title.into());
    tree.add_child(bar, arrow);
    tree.add_child(bar, text);
    if let Some((btn_id, glyph)) = action {
        let btn = kit::icon_btn(tree, state, btn_id, glyph, 17.0, 10.5, false, pk::MUTED);
        tree.get_mut(btn).unwrap().accessible_label = Some("Reset UV tiling and offset".into());
        tree.add_child(bar, btn);
    }
    tree.add_child(parent, bar);
    open
}

pub(crate) fn material_properties(tree: &mut UiTree, state: &EditorState, sec: UiNodeId, mr: &MeshRenderer, maps: Option<&me_scene::MaterialMaps>) {
    tree.set_style(sec, UiStyle { gap: 3.0, ..tree.get(sec).unwrap().style });
    let width = crate::insp_widgets::inspector_available_width(tree, sec);
    let opts_open = !state.canvas_fields_folded.contains("MatSec_SurfaceOptions");
    if mat_sub_fold(tree, state, sec, "MatSec_SurfaceOptions", "Surface Options", opts_open, None) {
        let shader_lbl = shader_name(mr.shading_model);
        let sr = prop_row(tree, sec, "ShaderRow", "Shader");
        let sf = picker_field(tree, state, "CycleShaderBtn", None, shader_lbl, state.open_menu == OpenMenu::ShaderPick);
        tree.add_child(sr, sf);
        if !crate::asset_db::material_inspector::active(state) {
            crate::asset_db::typed_material::editor::preset_strip(tree, state, sec, "MatPreset_", width);
        }
        checkbox_row(tree, sec, "MatTransparentToggle", "Transparent", mr.transparent);
        checkbox_row(tree, sec, "MatDoubleSidedToggle", "Double Sided", mr.double_sided);
        inspector_slider(tree, state, sec, "Slider_AlphaCutoff", "Alpha Cutoff", mr.alpha_cutoff);
    }

    let inputs_open = !state.canvas_fields_folded.contains("MatSec_SurfaceInputs");
    if mat_sub_fold(tree, state, sec, "MatSec_SurfaceInputs", "Surface Inputs", inputs_open, None) {
        let base_value = texture_value(state, MaterialMap::Base, MaterialMap::Base.layer(mr), maps.and_then(|m| m.get_map(MaterialMap::Base)));
        let base_row = crate::insp_widgets::property_rows(tree, sec, "AlbedoTexRow", "Base Map", 166.0, 4.0).1;
        let badge = tree.spawn("AlbedoTexRow::swatch", WidgetKind::Panel, UiStyle {
            width: Some(18.0), height: Some(18.0), corner_radius: 2.0, border_width: 1.0,
            border_color: style::OUTLINE, fill_color: [mr.base_color[0], mr.base_color[1], mr.base_color[2], 1.0],
            flex_shrink: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(base_row, badge);
        let field = picker_field(tree, state, MaterialMap::Base.button(), Some((ic::IMAGE, pk::IC_IMAGE)), &base_value, state.open_menu == OpenMenu::TexturePick(MaterialMap::Base));
        tree.add_child(base_row, field);
        let has_base = maps.is_some_and(|m| m.get_map(MaterialMap::Base).is_some());
        let base_ping = ping_icon_btn(tree, state, "AlbedoTexPingBtn", has_base,
            if has_base { "Locate Texture in Project" } else { "No project texture assigned" });
        tree.add_child(base_row, base_ping);
        let sw = color_swatch_btn(tree, state, "OpenColor_Base", mr.base_color);
        tree.set_style(sw, UiStyle { width: Some(46.0), flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(sw).unwrap().style });
        tree.add_child(base_row, sw);

        inspector_slider(tree, state, sec, "Slider_Metallic", "Metallic", mr.metallic);
        inspector_slider(tree, state, sec, "Slider_Roughness", "Roughness", mr.roughness);

        texture_row(tree, state, sec, mr, maps, MaterialMap::Orm, "OrmTexRow", "ORM Map");
        texture_row(tree, state, sec, mr, maps, MaterialMap::Normal, "NormalTexRow", "Normal Map");
        if mr.normal_tex > 0 || maps.is_some_and(|m| m.normal.is_some()) || crate::asset_db::material_inspector::active(state) {
            inspector_slider(tree, state, sec, "Slider_NormalScale", "Normal Scale", mr.normal_scale);
        }

        let tiling_open = !state.canvas_fields_folded.contains("MatSec_Tiling");
        let reset = (!crate::asset_db::material_inspector::active(state)).then_some(("MatUvResetBtn", ic::ROTATE_CCW));
        if mat_sub_fold(tree, state, sec, "MatSec_Tiling", "Tiling & Offset", tiling_open, reset) {
            uv_pair_row(tree, state, sec, "UvTile", "UV Tiling", mr.uv_tiling.map(Some));
            uv_pair_row(tree, state, sec, "UvOff", "UV Offset", mr.uv_offset.map(Some));
        }
    }

    let emis_open = !state.canvas_fields_folded.contains("MatSec_Emission");
    if mat_sub_fold(tree, state, sec, "MatSec_Emission", "Emission", emis_open, None) {
        texture_row(tree, state, sec, mr, maps, MaterialMap::Emission, "EmissionTexRow", "Emission Map");
        let er = prop_row(tree, sec, "EmissiveRow", "Emission");
        let display = crate::color_picker::hdr::normalize_rgb(mr.emissive);
        let esw = color_swatch_btn(tree, state, "OpenColor_Emissive", [display[0], display[1], display[2], 1.0]);
        tree.add_child(er, esw);
        let badge = crate::color_picker::hdr::format_badge(mr.emissive);
        let ev_lbl = kit::text(tree, "EmissiveRow::hdr", &badge, 10.5, pk::INFO, FontKind::Mono, None);
        tree.add_child(er, ev_lbl);
    }
}

pub(crate) fn mesh_counts(meta: &MeshMetadata, separator: &str) -> String {
    let triangles = if meta.triangle_count == 1 { "triangle" } else { "triangles" };
    let sections = if meta.submesh_count == 1 { "mesh section" } else { "mesh sections" };
    format!("{} vertices{separator}{} {triangles}{separator}{} {sections}", meta.vertex_count, meta.triangle_count, meta.submesh_count)
}

fn mesh_statistics(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, meta: Option<&MeshMetadata>) {
    let Some(meta) = meta.filter(|m| m.vertex_count > 0) else {
        crate::insp_widgets::property_message(tree, parent, "MeshFilterCard::missing", "Mesh unavailable. Check the model reference.", pk::ERR);
        return;
    };
    let expanded = state.inspector_pro.mesh_filter_details_open;
    let size = format!("{:.1} KiB", meta.vram_bytes as f32 / 1024.0);
    let summary = if meta.submesh_count > 1 {
        format!("{} verts · {} tris · {} mesh sections · {size}", meta.vertex_count, meta.triangle_count, meta.submesh_count)
    } else {
        format!("{} verts · {} tris · {size}", meta.vertex_count, meta.triangle_count)
    };
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let width = crate::insp_widgets::inspector_available_width(tree, parent) - left - right - 2.0;
    let group = tree.spawn("MeshFilterCard", WidgetKind::Panel, UiStyle { gap: 1.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, group);

    let hovered = state.hovered == "MeshFilterDetailsToggle";
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some("MeshFilterDetailsToggle");
    let toggle = tree.spawn("MeshFilterDetailsToggle", WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, height: Some(18.0), gap: 3.0, pad: Some([2.0, 0.0, 4.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 2.0, flex_shrink: 0.0,
        fill_color: if pressed { style::INPUT } else if hovered { style::HEADER_HOVER } else { pk::CLEAR },
        ..Default::default()
    });
    tree.get_mut(toggle).unwrap().accessible_label = Some(if expanded { "Hide mesh details" } else { "Show mesh details" }.into());
    let chev = kit::icon(tree, "MeshFilterDetailsToggle::chev", if expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 10.5, pk::MUTED);
    tree.get_mut(chev).unwrap().style.hit_test_transparent = true;
    let l0 = kit::text_grow(tree, "MeshFilterCard::l0", &summary, 10.5, pk::MUTED, FontKind::Sans);
    tree.get_mut(l0).unwrap().style.hit_test_transparent = true;
    tree.add_child(toggle, chev);
    tree.add_child(toggle, l0);
    tree.add_child(group, toggle);

    if expanded {
        let c = meta.local_center();
        let s = meta.local_size();
        let streams = if meta.skin_vertex_stride > 0 { format!(" + Skin ({} B/vtx)", meta.skin_vertex_stride) } else { String::new() };
        let space = if meta.skin_vertex_stride > 0 { "Bind Pose · " } else { "" };
        let details = [
            mesh_counts(meta, ", "),
            format!("Pos · Norm · UV0 · Tan ({} B/vtx){streams}", meta.vertex_stride),
            format!("{space}Center ({:.2}, {:.2}, {:.2})   Size ({:.2}, {:.2}, {:.2})", c[0], c[1], c[2], s[0], s[1], s[2]),
            format!("Mesh data {size} · GPU Slot #{}", meta.mesh_id),
        ];
        for (index, line) in details.iter().enumerate() {
            crate::canvas_binding_ui::wrapped_label(tree, group, &format!("MeshFilterCard::l{}", index + 1), line, pk::MUTED, width);
        }
    }
}

#[cfg(test)]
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
    crate::mesh_import_inspector::build(tree, state, content, path, w - 20.0);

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
    if meshes != state.mesh_registry_snapshot.as_slice() { meshes.clone_into(&mut state.mesh_registry_snapshot); }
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
    let reference = maps.and_then(|maps| maps.get_map(map));
    let value = texture_value(state, map, map.layer(mr), reference);
    let row = crate::insp_widgets::property_rows(tree, parent, row, label, 151.0, 4.0).1;
    let field = picker_field(tree, state, map.button(), Some((ic::IMAGE, pk::IC_IMAGE)), &value, state.open_menu == OpenMenu::TexturePick(map));
    tree.add_child(row, field);
    let ping_id = match map {
        MaterialMap::Base => "AlbedoTexPingBtn",
        MaterialMap::Orm => "OrmTexPingBtn",
        MaterialMap::Normal => "NormalTexPingBtn",
        MaterialMap::Emission => "EmissionTexPingBtn",
    };
    let has_tex = reference.is_some();
    let ping = ping_icon_btn(tree, state, ping_id, has_tex,
        if has_tex { "Locate Texture in Project" } else { "No project texture assigned" });
    tree.add_child(row, ping);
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
