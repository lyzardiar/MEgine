//! Unity-aligned 3-part Mesh Inspector + Interactive Dual-Mode 3D Preview + GLB Model Importer:
//! 1. `Mesh Filter` component: Mesh picker (6 built-ins + project GLBs) + embedded Topology/VRAM/AABB card
//! 2. `Mesh Renderer` component: `[x]` enabled toggle, `Materials` (`Save .mat`), `Lighting` (`Cast/Receive Shadows`),
//!    `Additional Settings` (`Dynamic Occlusion` + live transformed `World Bounds`)
//! 3. `Material (Shader)` foldout: Shader dropdown, `Base Map` + `Base Color`, `Metallic`, `Roughness`,
//!    `Normal Map` + `Scale`, `Emission`, `UV Tiling` & `UV Offset`
//! 4. Bottom `PREVIEW` drawer: `[Mesh | Material]` mode toggle + `[Lit | Wire | Norm | Reset]` + LMB 360° orbit
//!    + Unity footer status strip (`Vertices · Triangles · Submesh · VRAM · Bounds`).

use crate::insp_widgets::{
    checkbox_row, color_swatch_btn, component_header, component_header_checkable, fmt_num,
    picker_field, prop_row, section_body, slider_row, FIELD_H,
};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu, PreviewMode};
use crate::theme_ext::pk;
use me_app::App;
use me_asset::{cook_gltf_mesh, CookCache, CookKey};
use me_base::Vec3;
use me_ecs::{Entity, WorldTransform};
use me_render::{builtin_mesh_aabb, DebugViewMode, MeshMetadata, MeshRenderer};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub const PREVIEW_HDR_H: f32 = 28.0;
pub const PREVIEW_VP_H: f32 = 148.0;
pub const PREVIEW_FOOT_H: f32 = 22.0;

pub fn resolve_mesh_meta(state: &EditorState, mesh_id: u32) -> MeshMetadata {
    if let Some(m) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mesh_id) {
        return m.clone();
    }
    let (name, verts, tris) = match mesh_id {
        0 => ("Cube", 24, 12),
        1 => ("Sphere", 825, 1536),
        2 => ("Plane", 121, 200),
        3 => ("Capsule", 625, 1200),
        4 => ("Cylinder", 102, 96),
        5 => ("Quad", 4, 2),
        _ => ("Mesh", 0, 0),
    };
    let (mn, mx) = builtin_mesh_aabb(mesh_id);
    MeshMetadata {
        mesh_id,
        name: name.into(),
        source_path: None,
        is_builtin: mesh_id <= 5,
        vertex_count: verts,
        triangle_count: tris,
        submesh_count: 1,
        vertex_stride: 48,
        vram_bytes: verts as u64 * 48 + tris as u64 * 12,
        aabb_min: mn,
        aabb_max: mx,
        sphere_center: [0.0; 3],
        sphere_radius: 0.5,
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
    let mesh_badge = if meta.is_builtin {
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

        let card = build_mesh_telemetry_card(tree, "MeshFilterCard", &meta);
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

        let mat_hdr = kit::text(tree, "MrMatHdr", "Materials", 11.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(sec, mat_hdr);
        let ent_name = app.world.get::<SceneName>(e).map(|n| n.0.as_str()).unwrap_or("Default");
        let mr_row = prop_row(tree, sec, "MrMatElem0", "Element 0");
        let mf = kit::text_grow(tree, "MrMatElem0::v", &format!("{ent_name}Mat (Instance)"), 11.5, pk::HI, FontKind::Sans);
        let save_btn = kit::text_btn(tree, state, "SaveMatAssetBtn", Some(ic::SAVE), "Save .mat", false, 22.0, true, false, pk::PINK);
        tree.add_child(mr_row, mf);
        tree.add_child(mr_row, save_btn);

        let lt_hdr = kit::text(tree, "MrLightHdr", "Lighting & Shadows", 11.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(sec, lt_hdr);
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
        checkbox_row(tree, sec, "MrDynOccToggle", "Dyn Occlusion", mr.dynamic_occlusion);

        if let Some(wt) = app.world.get::<WorldTransform>(e) {
            let (wc, ws) = compute_world_bounds(wt, meta.aabb_min, meta.aabb_max);
            let wb_txt = format!(
                "World AABB: C({:.2},{:.2},{:.2}) Sz({:.2},{:.2},{:.2})",
                wc.x, wc.y, wc.z, ws.x, ws.y, ws.z
            );
            let wb = kit::text(tree, "MrWorldBounds", &wb_txt, 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(sec, wb);
        }
        tree.add_child(content, sec);
    }

    // 3. MATERIAL (SHADER) FOLDOUT
    let shader_lbl = match mr.shading_model {
        1 => "Stylized Toon",
        2 => "Unlit",
        _ => "Standard (PBR)",
    };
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

        let alb_name = texture_layer_label(state, mr.albedo_tex, false);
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

        slider_row(tree, sec, "Slider_Metallic", "Metallic", mr.metallic, 0.0, 1.0);
        slider_row(tree, sec, "Slider_Roughness", "Roughness", mr.roughness, 0.04, 1.0);

        let nrm_name = texture_layer_label(state, mr.normal_tex, true);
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

pub fn build_mesh_telemetry_card(tree: &mut UiTree, id: &str, meta: &MeshMetadata) -> UiNodeId {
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
    let c = meta.local_center();
    let s = meta.local_size();
    let kb = meta.vram_bytes as f32 / 1024.0;
    let lines = [
        (
            format!(
                "Verts: {}  ·  Tris: {}  ·  Submeshes: {}",
                meta.vertex_count, meta.triangle_count, meta.submesh_count
            ),
            pk::INFO,
        ),
        (
            format!("Streams: Pos · Norm · UV0 · Tan ({} B/vtx)", meta.vertex_stride),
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
            format!("VRAM: {kb:.1} KB  ·  Slot #{}  ·  R/W: Enabled", meta.mesh_id),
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

    let bar = kit::row(tree, "PreviewHeaderBar", PREVIEW_HDR_H, 4.0, [8.0, 8.0]);
    tree.set_style(bar, UiStyle { fill_color: pk::TITLE, ..tree.get(bar).unwrap().style });
    let fold = kit::icon_btn(
        tree,
        state,
        "ToggleMatPreviewBtn",
        if state.show_material_preview { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT },
        20.0,
        12.0,
        false,
        pk::TEXT,
    );
    let title = kit::text(tree, "PreviewHeaderBar::lbl", "PREVIEW", 11.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(bar, fold);
    tree.add_child(bar, title);

    if state.show_material_preview {
        for (id, lbl, active) in [
            ("PreviewMode_Mesh", "Mesh", state.preview_mode == PreviewMode::Mesh),
            ("PreviewMode_Mat", "Material", state.preview_mode == PreviewMode::Material),
        ] {
            let b = kit::text_btn(tree, state, id, None, lbl, false, 20.0, true, active, if active { pk::PINK } else { pk::MUTED });
            tree.add_child(bar, b);
        }
        let sp = kit::spacer(tree, "PreviewHeaderBar::sp");
        tree.add_child(bar, sp);
        for (id, lbl, active) in [
            ("PrevShade_Lit", "Lit", state.preview_debug == DebugViewMode::Lit),
            ("PrevShade_Wire", "Wire", state.preview_debug == DebugViewMode::ShadedWireframe || state.preview_debug == DebugViewMode::Wireframe),
            ("PrevShade_Norm", "Norm", state.preview_debug == DebugViewMode::Normal),
        ] {
            let b = kit::text_btn(tree, state, id, None, lbl, false, 20.0, false, active, if active { pk::INFO } else { pk::MUTED });
            tree.add_child(bar, b);
        }
        let rst = kit::icon_btn(tree, state, "PrevResetOrbitBtn", ic::ROTATE_CCW, 20.0, 11.5, false, pk::MUTED);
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
        let sz = meta.local_size();
        let summary = format!(
            "{} │ {}v · {}t · {:.1} KB · {:.1}×{:.1}×{:.1}m",
            meta.name,
            meta.vertex_count,
            meta.triangle_count,
            meta.vram_bytes as f32 / 1024.0,
            sz[0],
            sz[1],
            sz[2]
        );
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
    let meta = cached_glb_metadata(state, path);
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
        UiStyle { direction: FlexDir::Column, gap: 6.0, pad: Some([12.0, 10.0, 12.0, 10.0]), width: Some(w), ..Default::default() },
    );

    let hdr = kit::row(tree, "GlbInspHdr", 32.0, 8.0, [2.0, 2.0]);
    let icn = kit::icon(tree, "GlbInspHdr::ic", ic::BOX, 18.0, pk::IC_MODEL);
    let title = kit::text_grow(tree, "GlbInspHdr::lbl", &format!("{} (Model Importer)", meta.name), 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, title);
    tree.add_child(content, hdr);

    // Unity Model Importer 4-tab strip
    let tabs = kit::row(tree, "GlbImporterTabs", 26.0, 4.0, [0.0, 0.0]);
    for (i, t_lbl) in ["Model", "Rig", "Animation", "Materials"].iter().enumerate() {
        let b = kit::text_btn(tree, state, &format!("GlbTab_{i}"), None, t_lbl, false, 22.0, true, i == 0, if i == 0 { pk::PINK } else { pk::MUTED });
        tree.add_child(tabs, b);
    }
    tree.add_child(content, tabs);

    let card = build_mesh_telemetry_card(tree, "GlbMetaCard", &meta);
    tree.add_child(content, card);

    let rel_lbl = kit::text(tree, "GlbRelPath", &format!("Source: {}", state.asset_rel(path)), 11.0, pk::MUTED, FontKind::Mono, None);
    tree.add_child(content, rel_lbl);

    let acts = kit::row(tree, "GlbActions", 32.0, 8.0, [0.0, 0.0]);
    let imp = kit::text_btn(tree, state, "AssetOpenSelectedBtn", Some(ic::IMPORT), "Instantiate in Scene", false, 26.0, true, true, pk::PINK);
    let rev = kit::text_btn(tree, state, "AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", false, 26.0, true, false, pk::TEXT);
    tree.add_child(acts, imp);
    tree.add_child(acts, rev);
    tree.add_child(content, acts);

    tree.add_child(body, content);
    tree.add_child(outer, body);
    attach_dual_preview_drawer(tree, outer, state, &meta, w);
    outer
}

/// Upload any newly selected `.glb` / `.gltf` asset in `Project` to `SceneRenderer` so the 3D Preview renders the real model!
pub fn sync_selected_glb_preview(state: &EditorState, renderer: &mut me_render::SceneRenderer) {
    let Some(ref path) = state.selected_asset else { return };
    let is_glb = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "glb" | "gltf"));
    if !is_glb {
        return;
    }
    let rel = state.asset_rel(path);
    if let Some(existing) = renderer.all_meshes().iter().find(|m| m.source_path.as_deref() == Some(rel.as_str())).cloned() {
        *state.inspected_glb_meta.borrow_mut() = Some((path.clone(), existing));
        return;
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Model".into());
    if let Ok(raw) = std::fs::read(path)
        && let Ok(cache) = CookCache::new(state.project_root.join(".mengine/cache"), 512 * 1024 * 1024)
        && let Ok(cooked) = cook_gltf_mesh(&cache, CookKey::compute(&raw, &[], b"gltf_mesh_v2"), path)
        && let Some(mid) = renderer.upload_named_mesh(stem, Some(rel), &cooked)
        && let Some(meta) = renderer.mesh_metadata(mid).cloned()
    {
        *state.inspected_glb_meta.borrow_mut() = Some((path.clone(), meta));
    }
}

fn cached_glb_metadata(state: &EditorState, path: &Path) -> MeshMetadata {
    if let Some((ref cached_p, ref m)) = *state.inspected_glb_meta.borrow()
        && cached_p == path
    {
        return m.clone();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Model".into());
    if let Some(reg) = state.mesh_registry_snapshot.iter().find(|m| m.name == stem) {
        return reg.clone();
    }
    let meta = if let Ok(raw) = std::fs::read(path)
        && let Ok(cache) = CookCache::new(state.project_root.join(".mengine/cache"), 512 * 1024 * 1024)
        && let Ok(cooked) = cook_gltf_mesh(&cache, CookKey::compute(&raw, &[], b"gltf_mesh_v2"), path)
    {
        MeshMetadata::from_cooked(1, stem, Some(state.asset_rel(path)), false, &cooked)
    } else {
        resolve_mesh_meta(state, 0)
    };
    *state.inspected_glb_meta.borrow_mut() = Some((path.to_path_buf(), meta.clone()));
    meta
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

fn texture_layer_label(state: &EditorState, layer: u32, is_normal: bool) -> String {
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
