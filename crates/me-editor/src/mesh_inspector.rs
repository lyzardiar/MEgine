//! Unity-aligned 3-part Mesh Inspector + Interactive Dual-Mode 3D Preview + GLB Model Importer:
//! 1. `Mesh Filter` component: Mesh picker (6 built-ins + project GLBs) + embedded Topology/VRAM/AABB card
//! 2. `Mesh Renderer` component: `[x]` enabled toggle, `Materials` (copy from asset, save instance), `Lighting` (`Cast/Receive Shadows`),
//!    `Additional Settings` (`Dynamic Occlusion` + live transformed `World Bounds`)
//! 3. `Material (Shader)` foldout: Shader dropdown, `Base Map` + `Base Color`, `Metallic`, `Roughness`,
//!    `Normal Map` + `Scale`, `Emission`, `UV Tiling` & `UV Offset`
//! 4. Bottom `PREVIEW` drawer: `[Mesh | Material]` mode toggle + `[Lit | Wire | Norm | Reset]` + LMB 360° orbit
//!    + Unity footer status strip (`Vertices · Triangles · Submesh · VRAM · Bounds`).

use crate::insp_widgets::{
    checkbox_row, color_swatch_btn, component_header, component_header_checkable,
    picker_field, prop_row, section_body, inspector_slider,
};
use crate::kit;
use crate::state::{EditorState, OpenMenu, PreviewMode};
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, WorldTransform};
use me_render::{DebugViewMode, MeshMetadata, MeshRenderer};
use crate::asset_db::{MaterialMap, MaterialMapUi};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub const PREVIEW_HDR_H: f32 = 28.0;
pub const PREVIEW_VP_H: f32 = 148.0;
pub const PREVIEW_FOOT_H: f32 = 22.0;

pub fn resolve_mesh_meta(state: &EditorState, mesh_id: u32) -> MeshMetadata {
    if let Some(m) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mesh_id) {
        return m.clone();
    }
    if let Some(m) = me_render::primitives::builtin_mesh_metadata(mesh_id) { return m.clone(); }
    MeshMetadata {
        mesh_id, name: "Mesh".into(), source_path: None, is_builtin: false,
        vertex_count: 0, triangle_count: 0, submesh_count: 0, vertex_stride: 0, skin_vertex_stride: 0, skin_bounds: None, vram_bytes: 0,
        aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.5,
    }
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
    let skin = app.world.get::<me_render::SkinnedMesh3D>(e);
    let mesh_badge = if let Some(skin) = skin {
        Path::new(&skin.model_path).file_name().and_then(|name| name.to_str()).unwrap_or("Missing (Mesh)").to_owned()
    } else if meta.vertex_count == 0 {
        "Missing (Mesh)".into()
    } else if meta.is_builtin {
        format!("{} (Built-in #{})", meta.name, meta.mesh_id)
    } else {
        format!("{} (#{})", meta.name, meta.mesh_id)
    };

    // 1. MESH FILTER COMPONENT
    let open_mf = !state.fold_mesh_filter;
    component_header(
        tree,
        state,
        content,
        "Fold_MeshFilter",
        Some((ic::HEXAGON, pk::IC_MESH)),
        &format!("{} (Mesh Filter)", meta.name),
        open_mf,
        Some(("CompMenu_MeshFilter", ic::MORE_VERTICAL)),
    );
    if open_mf {
        let sec = section_body(tree, "InspMeshFilterBody");
        tree.add_child(content, sec);
        let r = prop_row(tree, sec, "MeshRow", "Mesh");
        let f = picker_field(
            tree,
            state,
            "InspMeshField",
            Some((ic::HEXAGON, pk::IC_MESH)),
            &mesh_badge,
            state.open_menu == OpenMenu::MeshPick && state.component_search.model_anchor.is_none(),
        );
        tree.add_child(r, f);

        mesh_statistics(tree, sec, &meta);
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
        tree.add_child(content, sec);

        let mat_hdr = kit::text(tree, "MrMatHdr", "Materials", 11.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(sec, mat_hdr);
        let mr_row = crate::insp_widgets::property_rows(tree, sec, "MrMatElem0", "Element 0", 168.0, 4.0).1;
        let picker = picker_field(tree, state, "MaterialPickBtn", Some((ic::CIRCLE, pk::PINK)), "Copy from...", state.open_menu == OpenMenu::MaterialPick);
        let save = kit::text_btn(tree, state, "SaveMatAssetBtn", None, "Save As", false, 20.0, true, false, pk::HI);
        crate::controls::material_drop::highlight(state, tree, picker);
        tree.add_child(mr_row, picker);
        tree.add_child(mr_row, save);

        let lt_hdr = kit::text(tree, "MrLightHdr", "Lighting & Shadows", 11.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(sec, lt_hdr);
        let cs_row = crate::insp_widgets::property_rows(tree, sec, "CastShadowsRow", "Cast Shadows", 88.0, 4.0).1;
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
        checkbox_row(tree, sec, "MrDynOccToggle", "Dyn Occlusion", mr.dynamic_occlusion);

        if meta.vertex_count > 0 && let Some(wt) = app.world.get::<WorldTransform>(e) {
            let posed = crate::inspector_skinned_3d::posed_bounds(app, state, e, &meta, wt.to_mat4());
            let (wc, ws) = posed.unwrap_or_else(|| compute_world_bounds(wt, meta.aabb_min, meta.aabb_max));
            let label = if posed.is_some() { "Skinned World AABB" } else { "World AABB" };
            let wb_txt = format!(
                "{label}: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})",
                wc.x, wc.y, wc.z, ws.x, ws.y, ws.z
            );
            crate::insp_widgets::property_message(tree, sec, "MrWorldBounds", &wb_txt, pk::MUTED);
        }
    }

    let width = crate::insp_widgets::inspector_available_width(tree, content);
    crate::inspector_skinned_3d::entity_section(tree, app, state, content, e, width);

    // 3. MATERIAL (SHADER) FOLDOUT
    let shader_lbl = shader_name(mr.shading_model);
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
        let maps = app.world.get::<me_scene::MaterialMaps>(e);
        let sec = section_body(tree, "InspMaterialBody");
        tree.add_child(content, sec);
        material_properties(tree, state, sec, mr, maps);
    }
}

pub(crate) fn shader_name(model: u32) -> &'static str {
    match model { 1 => "Stylized Toon", 2 => "Unlit", 3 => "Standard", _ => "Standard (PBR)" }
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

fn mesh_statistics(tree: &mut UiTree, parent: UiNodeId, meta: &MeshMetadata) {
    if meta.vertex_count == 0 {
        crate::insp_widgets::property_message(tree, parent, "MeshFilterCard::missing", "Mesh unavailable. Check the model reference.", pk::ERR);
        return;
    }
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
    for (index, line) in stats.iter().enumerate() {
        crate::insp_widgets::property_message(tree, parent, &format!("MeshFilterCard::l{index}"), line, if index == 0 { pk::TEXT } else { pk::MUTED });
    }
}

/// Interactive Dual-Mode 3D `PREVIEW` drawer (`Mesh | Material`) at the bottom of the Inspector.
pub fn attach_dual_preview_drawer(
    tree: &mut UiTree,
    outer: UiNodeId,
    state: &EditorState,
    meta: &MeshMetadata,
    w: f32,
) {
    let pl = kit::hline(tree, "MatPreview::line");
    tree.add_child(outer, pl);

    let mode = crate::inspector_skinned_3d::preview_mode(state);
    let compact = w < 310.0;
    let bar = kit::row(tree, "PreviewHeaderBar", PREVIEW_HDR_H, if compact { 2.0 } else { 4.0 }, [4.0, 4.0]);
    tree.set_style(bar, UiStyle { fill_color: pk::TITLE, ..tree.get(bar).unwrap().style });
    let fold = kit::icon_btn(tree, state, "ToggleMatPreviewBtn", if state.show_material_preview { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 20.0, 12.0, false, pk::TEXT);
    tree.add_child(bar, fold);
    if !state.show_material_preview || w >= 376.0 {
        let title = kit::text(tree, "PreviewHeaderBar::lbl", "PREVIEW", 11.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(bar, title);
    }
    let mut hint = None;
    if state.show_material_preview {
        for (id, label, icon, active) in [
            ("PreviewMode_Mesh", "Mesh", ic::BOX, mode == PreviewMode::Mesh),
            ("PreviewMode_Mat", "Material", ic::CIRCLE, mode == PreviewMode::Material),
            ("PrevShade_Lit", "Lit", ic::SUN, state.preview_debug == DebugViewMode::Lit),
            ("PrevShade_Wire", "Wire", ic::GRID_3X3, matches!(state.preview_debug, DebugViewMode::Wireframe | DebugViewMode::ShadedWireframe)),
            ("PrevShade_Norm", "Norm", ic::COMPASS, state.preview_debug == DebugViewMode::Normal),
        ] {
            if id == "PrevShade_Lit" {
                let spacer = kit::spacer(tree, "PreviewHeaderBar::sp");
                tree.add_child(bar, spacer);
            }
            let mode = id.starts_with("PreviewMode_");
            let color = if !active { pk::MUTED } else if mode { pk::PINK } else { pk::INFO };
            let b = if compact { kit::icon_btn(tree, state, id, icon, 22.0, 13.0, active, color) }
                else { kit::text_btn(tree, state, id, None, label, false, 20.0, mode, active, color) };
            let title = match id { "PrevShade_Norm" => "Normals", "PrevShade_Wire" => "Wireframe", _ => label };
            tree.get_mut(b).unwrap().accessible_label = Some(title.into());
            if state.hovered == id { hint = Some(title); }
            tree.add_child(bar, b);
        }
        let rst = kit::icon_btn(tree, state, "PrevResetOrbitBtn", ic::ROTATE_CCW, 20.0, 11.5, false, pk::MUTED);
        tree.get_mut(rst).unwrap().accessible_label = Some("Reset view".into());
        if state.hovered == "PrevResetOrbitBtn" { hint = Some("Reset view"); }
        tree.add_child(bar, rst);
    }
    tree.add_child(outer, bar);

    if state.show_material_preview {
        let pvp = tree.spawn(
            "MaterialPreviewViewport",
            WidgetKind::ViewportSlot { view_id: 1, title: "Preview3D".into() },
            UiStyle { width: Some(w), height: Some(PREVIEW_VP_H), corner_radius: 0.0, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
        );
        tree.add_child(outer, pvp);

        let foot = kit::row(tree, "PreviewFooter", PREVIEW_FOOT_H, 6.0, [10.0, 10.0]);
        tree.set_style(foot, UiStyle { fill_color: pk::TITLE, ..tree.get(foot).unwrap().style });
        let sphere = (mode == PreviewMode::Material).then(|| resolve_mesh_meta(state, 1));
        let meta = sphere.as_ref().unwrap_or(meta);
        let sz = meta.local_size();
        let summary = if let Some(hint) = hint { hint.to_owned() }
            else if mode == PreviewMode::Material && crate::inspector_skinned_3d::selected_model(state).is_some() { "Sphere · glTF factors only".into() }
            else if meta.vertex_count == 0 { "Mesh unavailable".into() }
            else if compact { format!("{}v · {}t", meta.vertex_count, meta.triangle_count) }
            else if w < 400.0 { format!("{} │ {}v · {}t · {:.1} KiB", meta.name, meta.vertex_count, meta.triangle_count, meta.vram_bytes as f32 / 1024.0) }
            else { format!("{} │ {}v · {}t · {:.1} KiB · {:.1}×{:.1}×{:.1}m", meta.name, meta.vertex_count, meta.triangle_count, meta.vram_bytes as f32 / 1024.0, sz[0], sz[1], sz[2]) };
        let ft = kit::text_grow(tree, "PreviewFooter::lbl", &summary, 10.0, pk::INFO, FontKind::Mono);
        tree.add_child(foot, ft);
        tree.add_child(outer, foot);
    }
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
    let preview_h = if state.show_material_preview {
        PREVIEW_HDR_H + PREVIEW_VP_H + PREVIEW_FOOT_H + 1.0
    } else {
        PREVIEW_HDR_H + 1.0
    };
    let scroll_h = (h - preview_h).max(80.0);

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
    let title = kit::text_grow(tree, "GlbInspHdr::lbl", &format!("{} (Model Importer)", meta.name), 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, title);
    tree.add_child(content, hdr);

    crate::inspector_skinned_3d::importer_contents(tree, state, content, hdr, path, &meta, w);

    tree.add_child(body, content);
    tree.add_child(outer, body);
    attach_dual_preview_drawer(tree, outer, state, &meta, w);
    outer
}

pub(crate) fn sync_mesh_inspector(state: &mut EditorState, renderer: &mut me_render::SceneRenderer) {
    crate::inspector_skinned_3d::sync_preview(state, renderer);
    renderer.all_meshes().clone_into(&mut state.mesh_registry_snapshot);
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

pub(crate) fn texture_value(state: &EditorState, map: MaterialMap, layer: u32, reference: Option<&me_scene::TextureReference>) -> String {
    if let Some(reference) = reference {
        let path = &state.project_textures.resolved(reference).path;
        let name = path.rsplit('/').next().unwrap_or(path);
        if layer == 0 { format!("Missing ({name})") } else { name.to_owned() }
    } else if crate::asset_db::material_inspector::preserve(state, map) { "Keep mesh texture".into() }
    else if layer == 0 { map.empty_label().to_owned() } else { format!("Texture Layer #{layer}") }
}

fn texture_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, mr: &MeshRenderer, maps: Option<&me_scene::MaterialMaps>, map: MaterialMap, row: &str, label: &str) {
    let value = texture_value(state, map, map.layer(mr), maps.and_then(|maps| maps.get(map)));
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
