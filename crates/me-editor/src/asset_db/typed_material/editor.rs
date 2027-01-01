//! Editable commercial Inspector state and UI for typed `.mmat.ron` material assets.
use crate::{
    insp_widgets::{checkbox_row, color_swatch_btn, prop_row, property_message, section_body, slider_row_editable},
    inspector_skinned_3d::button,
    kit,
    state::EditorState,
    theme_ext::pk,
};
use me_app::App;
use me_asset::{AlphaMode, MaterialAsset, MaterialBlendMode, MaterialCullMode, MaterialPreset, ShadingModel};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{
    collections::HashMap,
    f32::consts::TAU,
    path::{Path, PathBuf},
};

pub(crate) const PRESET_BAR: [(MaterialPreset, &str); 8] = [
    (MaterialPreset::Opaque, "Opaque"),
    (MaterialPreset::Cutout, "Cutout"),
    (MaterialPreset::Transparent, "Transparent"),
    (MaterialPreset::Glass, "Glass"),
    (MaterialPreset::Foliage, "Foliage"),
    (MaterialPreset::CarPaint, "CarPaint"),
    (MaterialPreset::StylizedToon, "Toon"),
    (MaterialPreset::Unlit, "Unlit"),
];

pub(crate) struct Draft {
    pub(crate) original: String,
    pub(crate) saved: MaterialAsset,
    pub(crate) asset: MaterialAsset,
    pub(crate) error: Option<String>,
}

impl Draft {
    pub(crate) fn dirty(&self) -> bool {
        self.asset != self.saved
    }
}

#[derive(Default)]
pub(crate) struct State {
    entries: HashMap<PathBuf, Result<Draft, String>>,
    fold_adv: bool,
}

impl State {
    pub(crate) fn draft_mut(&mut self, state_path: &Path) -> Option<&mut Draft> {
        self.entries.get_mut(state_path)?.as_mut().ok()
    }

    pub(crate) fn reload(&mut self, path: &Path, text: &str) {
        let entry = super::parse(text).map(|asset| Draft {
            original: text.to_owned(),
            saved: asset.clone(),
            asset,
            error: None,
        });
        self.entries.insert(path.to_owned(), entry);
    }

    pub(crate) fn ensure_loaded(&mut self, state_root: &Path, assets_root: &Path, path: &Path) {
        if self.entries.contains_key(path) {
            return;
        }
        let result = read_plain(state_root, assets_root, path).and_then(|text| {
            let asset = super::parse(&text)?;
            Ok(Draft { original: text, saved: asset.clone(), asset, error: None })
        });
        self.entries.insert(path.to_owned(), result);
    }
}

fn read_plain(_project_root: &Path, assets_root: &Path, path: &Path) -> Result<String, String> {
    if !path.starts_with(assets_root) {
        return Err("Expected a project material file.".into());
    }
    let file = me_project::open_plain_file(path, false, false).map_err(|e| e.to_string())?;
    use std::io::Read;
    let mut text = String::new();
    file.take(super::MAX_BYTES + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if text.len() as u64 > super::MAX_BYTES {
        return Err("Material exceeds 64 KiB.".into());
    }
    Ok(text)
}

pub(crate) fn get_or_load<'a>(state: &'a EditorState, path: &Path) -> Option<MaterialAsset> {
    if let Some(Ok(draft)) = state.typed_material_editor.entries.get(path) {
        return Some(draft.asset.clone());
    }
    let text = super::read_text(state, path).ok()?.0;
    super::parse(&text).ok()
}

pub(crate) fn is_dirty(state: &EditorState, path: &Path) -> bool {
    state.typed_material_editor.entries.get(path).and_then(|e| e.as_ref().ok()).is_some_and(Draft::dirty)
}

pub(crate) fn load_error(state: &EditorState, path: &Path) -> Option<String> {
    match state.typed_material_editor.entries.get(path)? {
        Ok(draft) => draft.error.clone(),
        Err(err) => Some(err.clone()),
    }
}

pub(crate) fn preset_strip(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, width: f32) {
    let available = (width - 28.0).max(80.0);
    let per_row = if available < 220.0 { 4 } else { 8 };
    for (row_i, chunk) in PRESET_BAR.chunks(per_row).enumerate() {
        let row = kit::row(tree, format!("{prefix}Row_{row_i}"), 18.0, 2.0, [0.0; 2]);
        for &(_preset, label) in chunk {
            let id = format!("{prefix}{label}");
            let short = if per_row == 8 && available < 340.0 {
                match label { "Transparent" => "Transp", "CarPaint" => "Car", "Foliage" => "Leaf", _ => label }
            } else { label };
            let b = crate::insp_widgets::compact_btn(tree, state, &id, short, false, pk::TEXT);
            tree.set_style(b, UiStyle { height: Some(17.0), font_size: 10.0, pad: Some([1.0, 0.0, 1.0, 0.0]), ..tree.get(b).unwrap().style });
            tree.add_child(row, b);
        }
        tree.add_child(parent, row);
    }
}

pub(crate) fn apply_preset_to_mesh(preset: MaterialPreset, mesh: &mut me_render::MeshRenderer) -> Option<me_render::AdvancedPbr3D> {
    let mut asset = MaterialAsset::default();
    preset.apply(&mut asset);
    mesh.shading_model = asset.shading_model.id();
    mesh.base_color = asset.base_color;
    mesh.metallic = asset.metallic;
    mesh.roughness = asset.roughness;
    mesh.emissive = asset.emissive.map(|c| c * asset.emissive_strength);
    mesh.normal_scale = asset.normal_scale;
    mesh.double_sided = asset.double_sided;
    mesh.transparent = asset.alpha_mode == AlphaMode::Blend;
    mesh.alpha_cutoff = if asset.alpha_mode == AlphaMode::Mask { asset.alpha_cutoff } else { 0.0 };
    if matches!(preset, MaterialPreset::Transparent | MaterialPreset::Glass | MaterialPreset::Fade | MaterialPreset::Additive | MaterialPreset::Multiply) {
        mesh.double_sided = true;
    }
    let adv = me_render::AdvancedPbr3D {
        clearcoat: asset.clearcoat,
        clearcoat_roughness: asset.clearcoat_roughness,
        clearcoat_normal_tex: 0,
        subsurface_color: asset.subsurface_color,
        subsurface_strength: asset.subsurface_strength,
        subsurface_wrap: asset.subsurface_wrap,
        subsurface_thickness: asset.subsurface_thickness,
        anisotropy: asset.anisotropy,
        anisotropy_rotation: asset.anisotropy_rotation,
    }.sanitized();
    (adv != me_render::AdvancedPbr3D::default()).then_some(adv)
}

pub(crate) fn preset_from_id(id: &str, prefix: &str) -> Option<MaterialPreset> {
    let key = id.strip_prefix(prefix)?;
    PRESET_BAR.iter().find_map(|&(preset, label)| (label == key).then_some(preset))
}

fn cycle_shading(current: ShadingModel) -> ShadingModel {
    match current {
        ShadingModel::Pbr => ShadingModel::Toon,
        ShadingModel::Toon => ShadingModel::Unlit,
        ShadingModel::Unlit => ShadingModel::Standard,
        ShadingModel::Standard => ShadingModel::PbrFoliage,
        ShadingModel::PbrFoliage => ShadingModel::Pbr,
    }
}

fn cycle_alpha(current: AlphaMode) -> AlphaMode {
    match current {
        AlphaMode::Opaque => AlphaMode::Mask,
        AlphaMode::Mask => AlphaMode::Blend,
        AlphaMode::Blend => AlphaMode::Opaque,
    }
}

fn cycle_blend(current: MaterialBlendMode) -> MaterialBlendMode {
    match current {
        MaterialBlendMode::Opaque => MaterialBlendMode::AlphaBlend,
        MaterialBlendMode::AlphaBlend => MaterialBlendMode::Premultiplied,
        MaterialBlendMode::Premultiplied => MaterialBlendMode::Additive,
        MaterialBlendMode::Additive => MaterialBlendMode::Multiply,
        MaterialBlendMode::Multiply => MaterialBlendMode::Opaque,
    }
}

fn cycle_cull(current: MaterialCullMode) -> MaterialCullMode {
    match current {
        MaterialCullMode::Back => MaterialCullMode::Front,
        MaterialCullMode::Front => MaterialCullMode::None,
        MaterialCullMode::None => MaterialCullMode::Back,
    }
}

fn cycle_shader_path(state: &EditorState, current: Option<&str>) -> Option<String> {
    let shaders: Vec<String> = state.asset_index.iter()
        .filter(|a| !a.is_dir && a.ext.eq_ignore_ascii_case("wgsl"))
        .map(|a| state.rel_path(&a.path))
        .collect();
    if shaders.is_empty() {
        return None;
    }
    match current.and_then(|cur| shaders.iter().position(|p| p == cur)) {
        None if current.is_some() => None,
        None => Some(shaders[0].clone()),
        Some(idx) if idx + 1 < shaders.len() => Some(shaders[idx + 1].clone()),
        Some(_) => None,
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("TypedMat_") {
        return false;
    }
    let Some(path) = state.selected_asset.clone().filter(|p| super::is_asset(p) && !super::legacy::supports(p)) else {
        return false;
    };
    state.typed_material_editor.ensure_loaded(&state.project_root, &state.assets_root, &path);
    if name == "TypedMat_FoldAdv" {
        state.typed_material_editor.fold_adv = !state.typed_material_editor.fold_adv;
        return true;
    }
    if name == "TypedMat_Revert" {
        match super::read_text(state, &path) {
            Ok((text, _)) => state.typed_material_editor.reload(&path, &text),
            Err(err) => {
                if let Some(d) = state.typed_material_editor.draft_mut(&path) { d.error = Some(err.clone()); }
                state.log("ERR", format!("Reload material failed: {err}"));
            }
        }
        return true;
    }
    if name == "TypedMat_Save" {
        let rel = state.asset_rel(&path);
        let guid = crate::inspector_panel::script_assets::safe_meta(state, &path).map(|m| m.guid);
        let Some(draft) = state.typed_material_editor.draft_mut(&path) else { return true; };
        let res = (|| -> Result<String, String> {
            let text = draft.asset.to_ron_pretty().map_err(|e| e.to_string())?;
            super::parse(&text)?;
            crate::scene_document::atomic_write(&path, text.as_bytes()).map_err(|e| e.to_string())?;
            Ok(text)
        })();
        match res {
            Ok(text) => {
                let before = draft.original.as_bytes().to_vec();
                draft.original = text.clone();
                draft.saved = draft.asset.clone();
                draft.error = None;
                crate::unified_history::record_material_edit(state, app, &rel, path.clone(), guid, before, text.into_bytes());
                state.log("INFO", format!("Saved '{}'", rel));
            }
            Err(err) => {
                draft.error = Some(err.clone());
                state.log("ERR", format!("Save material failed: {err}"));
            }
        }
        return true;
    }
    let next_shader = if name == "TypedMat_ShaderPick" {
        let cur = state.typed_material_editor.entries.get(&path)
            .and_then(|e| e.as_ref().ok())
            .and_then(|d| d.asset.surface_shader.as_deref());
        Some(cycle_shader_path(state, cur))
    } else {
        None
    };
    let revert_parent = if name.starts_with("TypedMat_RevertField_") {
        state.typed_material_editor.entries.get(&path)
            .and_then(|e| e.as_ref().ok())
            .and_then(|d| {
                let guid = d.asset.parent;
                let hint = d.asset.parent_path.as_deref().unwrap_or("");
                if guid.is_none() && hint.is_empty() { return None; }
                crate::inspector_panel::script_assets::resolve_asset(state, guid, hint)
                    .or_else(|| {
                        let p = Path::new(hint);
                        if !hint.is_empty() && p.is_relative() { Some(state.project_root.join(p)) } else { None }
                    })
            })
            .and_then(|parent_path| get_or_load(state, &parent_path))
    } else {
        None
    };
    let Some(draft) = state.typed_material_editor.draft_mut(&path) else { return true; };
    if let Some(preset) = preset_from_id(name, "TypedMat_Preset_") {
        preset.apply(&mut draft.asset);
        if draft.asset.alpha_mode == AlphaMode::Blend {
            draft.asset.double_sided = true;
        }
        draft.error = None;
        return true;
    }
    if let Some(field) = name.strip_prefix("TypedMat_RevertField_") {
        if let Some(parent) = revert_parent.as_ref() {
            if !draft.asset.revert_field(field, parent) {
                draft.asset.overridden_fields.remove(field);
            }
        } else {
            draft.asset.overridden_fields.remove(field);
        }
        draft.error = None;
        return true;
    }
    match name {
        "TypedMat_Shading" => { draft.asset.shading_model = cycle_shading(draft.asset.shading_model); draft.asset.mark_overridden("shading_model"); }
        "TypedMat_AlphaMode" => {
            draft.asset.alpha_mode = cycle_alpha(draft.asset.alpha_mode);
            if draft.asset.alpha_mode == AlphaMode::Blend { draft.asset.double_sided = true; }
            draft.asset.mark_overridden("alpha_mode");
        }
        "TypedMat_BlendMode" => { draft.asset.blend_mode = cycle_blend(draft.asset.blend_mode); draft.asset.mark_overridden("blend_mode"); }
        "TypedMat_CullMode" => { draft.asset.cull_mode = cycle_cull(draft.asset.cull_mode); draft.asset.mark_overridden("cull_mode"); }
        "TypedMat_DoubleSided" => { draft.asset.double_sided = !draft.asset.double_sided; draft.asset.mark_overridden("double_sided"); }
        "TypedMat_QueueDec" => { draft.asset.render_queue = (draft.asset.render_queue - 50).clamp(0, 5000); draft.asset.mark_overridden("render_queue"); }
        "TypedMat_QueueInc" => { draft.asset.render_queue = (draft.asset.render_queue + 50).clamp(0, 5000); draft.asset.mark_overridden("render_queue"); }
        "TypedMat_ShaderPick" => {
            draft.asset.surface_shader = next_shader.flatten();
            draft.asset.mark_overridden("surface_shader");
        }
        "TypedMat_ShaderClear" => { draft.asset.surface_shader = None; draft.asset.mark_overridden("surface_shader"); }
        "TypedMat_UvReset" => { draft.asset.uv_tiling = [1.0, 1.0]; draft.asset.uv_offset = [0.0, 0.0]; }
        _ => return false,
    }
    draft.error = None;
    true
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState) -> bool {
    if !name.starts_with("Slider_TypedMat_") || !t.is_finite() {
        return false;
    }
    let Some(path) = state.selected_asset.clone().filter(|p| super::is_asset(p) && !super::legacy::supports(p)) else {
        return false;
    };
    state.typed_material_editor.ensure_loaded(&state.project_root, &state.assets_root, &path);
    let Some(draft) = state.typed_material_editor.draft_mut(&path) else { return true; };
    let u = t.clamp(0.0, 1.0);
    match name {
        "Slider_TypedMat_BaseR" => { draft.asset.base_color[0] = u; draft.asset.mark_overridden("base_color"); }
        "Slider_TypedMat_BaseG" => { draft.asset.base_color[1] = u; draft.asset.mark_overridden("base_color"); }
        "Slider_TypedMat_BaseB" => { draft.asset.base_color[2] = u; draft.asset.mark_overridden("base_color"); }
        "Slider_TypedMat_BaseA" => { draft.asset.base_color[3] = u; draft.asset.mark_overridden("base_color"); }
        "Slider_TypedMat_Metallic" => { draft.asset.metallic = u; draft.asset.mark_overridden("metallic"); }
        "Slider_TypedMat_Roughness" => { draft.asset.roughness = 0.04 + u * 0.96; draft.asset.mark_overridden("roughness"); }
        "Slider_TypedMat_NormalScale" => { draft.asset.normal_scale = u * 2.0; draft.asset.mark_overridden("normal_scale"); }
        "Slider_TypedMat_Occlusion" => { draft.asset.occlusion_strength = u; draft.asset.mark_overridden("occlusion_strength"); }
        "Slider_TypedMat_AlphaCutoff" => { draft.asset.alpha_cutoff = u; draft.asset.mark_overridden("alpha_cutoff"); }
        "Slider_TypedMat_EmisR" => { draft.asset.emissive[0] = u; draft.asset.mark_overridden("emissive"); }
        "Slider_TypedMat_EmisG" => { draft.asset.emissive[1] = u; draft.asset.mark_overridden("emissive"); }
        "Slider_TypedMat_EmisB" => { draft.asset.emissive[2] = u; draft.asset.mark_overridden("emissive"); }
        "Slider_TypedMat_EmisStrength" => { draft.asset.emissive_strength = u * 16.0; draft.asset.mark_overridden("emissive_strength"); }
        "Slider_TypedMat_Clearcoat" => { draft.asset.clearcoat = u; draft.asset.mark_overridden("clearcoat"); }
        "Slider_TypedMat_ClearcoatRough" => { draft.asset.clearcoat_roughness = 0.04 + u * 0.96; draft.asset.mark_overridden("clearcoat_roughness"); }
        "Slider_TypedMat_Aniso" => { draft.asset.anisotropy = -1.0 + u * 2.0; draft.asset.mark_overridden("anisotropy"); }
        "Slider_TypedMat_AnisoRot" => { draft.asset.anisotropy_rotation = u * TAU; draft.asset.mark_overridden("anisotropy_rotation"); }
        "Slider_TypedMat_SssStrength" => { draft.asset.subsurface_strength = u; draft.asset.mark_overridden("subsurface_strength"); }
        "Slider_TypedMat_SssWrap" => { draft.asset.subsurface_wrap = u; draft.asset.mark_overridden("subsurface_wrap"); }
        "Slider_TypedMat_SssThick" => { draft.asset.subsurface_thickness = 0.05 + u * 9.95; draft.asset.mark_overridden("subsurface_thickness"); }
        _ => return false,
    }
    true
}

fn guid_slot_row(tree: &mut UiTree, sec: UiNodeId, id: &str, label: &str, guid: Option<me_base::AssetGuid>) {
    let text = guid.map_or_else(|| "None".to_owned(), |g| {
        let s = g.to_string();
        format!("GUID {}…", &s[..s.len().min(8)])
    });
    let row = crate::insp_widgets::prop_row(tree, sec, &format!("{id}_Row"), label);
    let lbl = kit::text_grow(tree, id, &text, 11.0, if guid.is_some() { pk::INFO } else { pk::MUTED }, FontKind::Mono);
    tree.add_child(row, lbl);
}

pub(crate) fn build_mmat_ron(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    path: &Path,
    width: f32,
    height: f32,
) -> UiNodeId {
    let preview_h = if height > 140.0 { (height - 114.0).clamp(64.0, 148.0) } else { 0.0 };
    let header_h = 30.0;
    let action_h = 30.0;
    let body_h = (height - header_h - action_h - preview_h - 8.0).max(40.0);
    let panel = UiStyle { direction: FlexDir::Column, width: Some(width), gap: 0.0, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() };
    let outer = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { height: Some(height), fill_color: pk::SIDE, clip_children: true, ..panel });

    let dirty = is_dirty(state, path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let hdr = kit::row(tree, "TypedMaterialHeader", header_h, 6.0, [10.0, 10.0]);
    let icn = kit::icon(tree, "TypedMaterialHeader::ic", ic::CIRCLE, 14.0, pk::PINK);
    let ttl = kit::text_grow(tree, "TypedMaterialTitle", &format!("{}{}", if dirty { "* " } else { "" }, name), 12.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, ttl);
    tree.add_child(outer, hdr);

    let scroll = tree.spawn("TypedMaterialScroll", WidgetKind::Panel, UiStyle { height: Some(body_h), clip_children: true, ..panel });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..panel });
    let sec = section_body(tree, "TypedMaterialBody");
    tree.add_child(content, sec);
    tree.add_child(scroll, content);
    tree.add_child(outer, scroll);

    if let Some(err) = load_error(state, path) {
        property_message(tree, sec, "TypedMaterialError", &err, pk::ERR);
    }

    if let Some(asset) = get_or_load(state, path) {
        if asset.is_variant() {
            let parent = asset.parent_path.as_deref().unwrap_or("Parent GUID");
            let count = asset.overridden_fields.len();
            property_message(tree, sec, "TypedMaterialVariantBadge", &format!("Variant of {parent} · {count} overridden"), pk::PREFAB_BLUE);
        }
        preset_strip(tree, state, sec, "TypedMat_Preset_", width);
        let row = crate::insp_widgets::prop_row(tree, sec, "TypedMat_ShadingRow", "Shading Model");
        button(tree, state, row, "TypedMat_Shading", crate::mesh_inspector::shader_name(asset.shading_model.id()), (width - 130.0).max(60.0), false, pk::HI);

        let r2 = crate::insp_widgets::prop_row(tree, sec, "TypedMat_SurfaceRow", "Alpha / Blend / Cull");
        let bw = ((width - 140.0) / 3.0).max(40.0);
        button(tree, state, r2, "TypedMat_AlphaMode", &format!("{:?}", asset.alpha_mode), bw, false, pk::TEXT);
        button(tree, state, r2, "TypedMat_BlendMode", &format!("{:?}", asset.blend_mode), bw, false, pk::TEXT);
        button(tree, state, r2, "TypedMat_CullMode", &format!("{:?}", asset.cull_mode), bw, false, pk::TEXT);
        checkbox_row(tree, sec, "TypedMat_DoubleSided", "Double Sided", asset.double_sided);
        crate::insp_widgets::stepper_row(tree, state, sec, "TypedMat_QueueRow", "Render Queue", "TypedMat_QueueVal", &asset.render_queue.to_string(), "TypedMat_QueueDec", "TypedMat_QueueInc");
        slider_row_editable(tree, state, sec, "Slider_TypedMat_AlphaCutoff", "Alpha Cutoff", asset.alpha_cutoff, 0.0, 1.0);

        let bc_row = prop_row(tree, sec, "TypedMat_BaseColorRow", "Base Color");
        let bc_sw = color_swatch_btn(tree, state, "TypedMat_BaseColorSwatch", asset.base_color);
        let bc_hex = asset.base_color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let bc_lbl = kit::text(tree, "TypedMat_BaseColorHex", &format!("#{:02X}{:02X}{:02X}{:02X}", bc_hex[0], bc_hex[1], bc_hex[2], bc_hex[3]), 10.0, pk::HI, FontKind::Mono, Some(60.0));
        tree.add_child(bc_row, bc_sw);
        tree.add_child(bc_row, bc_lbl);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_BaseR", "  R", asset.base_color[0], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_BaseG", "  G", asset.base_color[1], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_BaseB", "  B", asset.base_color[2], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_BaseA", "  A", asset.base_color[3], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_Metallic", "Metallic", asset.metallic, 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_Roughness", "Roughness", asset.roughness, 0.04, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_NormalScale", "Normal Scale", asset.normal_scale, 0.0, 2.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_Occlusion", "Occlusion", asset.occlusion_strength, 0.0, 1.0);

        let em_row = prop_row(tree, sec, "TypedMat_EmissiveRow", "Emissive");
        let em_rgb = crate::color_picker::hdr::normalize_rgb(asset.emissive);
        let em_sw = color_swatch_btn(tree, state, "TypedMat_EmissiveSwatch", [em_rgb[0], em_rgb[1], em_rgb[2], 1.0]);
        let em_badge = kit::text(tree, "TypedMat_EmissiveHdr", &format!("HDR ×{:.1}", asset.emissive_strength), 10.0, pk::INFO, FontKind::Mono, Some(60.0));
        tree.add_child(em_row, em_sw);
        tree.add_child(em_row, em_badge);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_EmisR", "  R", asset.emissive[0], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_EmisG", "  G", asset.emissive[1], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_EmisB", "  B", asset.emissive[2], 0.0, 1.0);
        slider_row_editable(tree, state, sec, "Slider_TypedMat_EmisStrength", "HDR Strength", asset.emissive_strength, 0.0, 16.0);

        let sr = crate::insp_widgets::prop_row(tree, sec, "TypedMat_ShaderRow", "Surface Shader");
        let label = asset.surface_shader.as_deref().filter(|s| !s.is_empty()).unwrap_or("None");
        button(tree, state, sr, "TypedMat_ShaderPick", label, (width - 156.0).max(60.0), asset.surface_shader.is_some(), pk::HI);
        button(tree, state, sr, "TypedMat_ShaderClear", "X", 22.0, false, pk::MUTED);

        guid_slot_row(tree, sec, "TypedMat_BaseMap", "Base Map", asset.base_color_texture);
        guid_slot_row(tree, sec, "TypedMat_NormalMap", "Normal Map", asset.normal_texture);
        guid_slot_row(tree, sec, "TypedMat_OrmMap", "ORM Map", asset.metallic_roughness_texture);
        guid_slot_row(tree, sec, "TypedMat_EmisMap", "Emission Map", asset.emissive_texture);

        let adv_open = !state.typed_material_editor.fold_adv;
        crate::insp_widgets::section_fold(tree, state, sec, "TypedMat_FoldAdv", "Advanced PBR", adv_open);
        if adv_open {
            slider_row_editable(tree, state, sec, "Slider_TypedMat_Clearcoat", "Clearcoat", asset.clearcoat, 0.0, 1.0);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_ClearcoatRough", "Coat Roughness", asset.clearcoat_roughness, 0.04, 1.0);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_Aniso", "Anisotropy", asset.anisotropy, -1.0, 1.0);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_AnisoRot", "Aniso Rotation", asset.anisotropy_rotation, 0.0, TAU);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_SssStrength", "SSS Strength", asset.subsurface_strength, 0.0, 1.0);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_SssWrap", "SSS Wrap", asset.subsurface_wrap, 0.0, 1.0);
            slider_row_editable(tree, state, sec, "Slider_TypedMat_SssThick", "SSS Thickness", asset.subsurface_thickness, 0.05, 10.0);
        }
        if asset.is_variant() && !asset.overridden_fields.is_empty() {
            let fields: Vec<_> = asset.overridden_fields.iter().cloned().collect();
            for field in fields {
                let r = kit::row(tree, format!("TypedMat_OvrRow_{field}"), 20.0, 4.0, [0.0; 2]);
                let ovr_lbl = kit::text_grow(tree, format!("TypedMat_OvrLbl_{field}"), &format!("Override: {field}"), 10.5, pk::PREFAB_BLUE, FontKind::Mono);
                tree.add_child(r, ovr_lbl);
                button(tree, state, r, &format!("TypedMat_RevertField_{field}"), "Revert", 50.0, false, pk::TEXT);
                tree.add_child(sec, r);
            }
        }
    }

    let target = state.inspected_entity().filter(|&e| app.world.get::<me_render::MeshRenderer>(e).is_some());
    let bar = kit::row(tree, "TypedMaterialActions", action_h, 4.0, [8.0, 8.0]);
    let cols = if target.is_some() && super::editable(state) { 3.0 } else { 2.0 };
    let bw = (width - 16.0 - (cols - 1.0) * 4.0) / cols;
    button(tree, state, bar, "TypedMat_Save", "Save", bw, dirty, if dirty { pk::HI } else { pk::MUTED });
    button(tree, state, bar, "TypedMat_Revert", if dirty { "Revert" } else { "Reload" }, bw, false, pk::TEXT);
    if let Some(entity) = target.filter(|_| super::editable(state)) {
        let id = super::apply_id(path, entity);
        button(tree, state, bar, &id, "Copy to Mesh", bw, true, pk::PINK);
    }
    tree.add_child(outer, bar);
    if preview_h > 0.0 {
        crate::inspector_components::static_preview::attach(tree, outer, state, path, width - 24.0, preview_h);
    }
    outer
}
