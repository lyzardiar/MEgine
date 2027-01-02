//! Material files have their own edit history. Only an explicit copy touches the scene.
use super::*;
use std::{collections::HashMap, fs, sync::Weak};
use winit::keyboard::KeyCode;

pub(crate) fn build(tree: &mut me_ui::UiTree, app: &App, state: &EditorState, path: &Path, w: f32, h: f32) -> me_ui::UiNodeId {
    use crate::{insp_widgets::{property_message, section_body}, inspector_skinned_3d::button, kit, mesh_inspector::*, theme_ext::pk};
    use me_ui::{FlexDir, FontKind, UiStyle, WidgetKind, icons::lucide as ic};
    let draft = draft(state);
    let dirty = draft.is_some_and(Draft::dirty);
    let preview = draft.is_some() && h > PREVIEW_HDR_H + PREVIEW_VP_H + PREVIEW_FOOT_H + 140.0;
    let preview_layout = preview.then(|| PreviewDrawerLayout::new(state, w, h - 140.0, false));
    let preview_h = preview_layout.map_or(0.0, PreviewDrawerLayout::height);
    let panel = UiStyle { direction: FlexDir::Column, gap: 0.0, width: Some(w), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() };
    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle { height: Some(h), fill_color: crate::inspector_style::SURFACE, clip_children: true, ..panel });
    let title = kit::row(tree, "MaterialAssetHeader", 32.0, 6.0, [10.0, 10.0]);
    let icon = kit::icon(tree, "MaterialAssetHeader::icon", ic::CIRCLE, 15.0, pk::PINK);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let label = kit::text_grow(tree, "MaterialAssetHeader::name", &format!("{}{}", if dirty { "* " } else { "" }, name), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(title, icon);
    tree.add_child(title, label);
    tree.add_child(outer, title);
    let targets = state.inspected_entities();
    let target = targets.first().copied().filter(|_| state.check_mesh_targets(app, targets).is_ok());
    let use_mesh = draft.is_some() && target.is_some();
    let body_h = (h - preview_h - 64.0 - if use_mesh { 28.0 } else { 0.0 }).max(1.0);
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { height: Some(body_h), clip_children: true, ..panel });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..panel });
    tree.add_child(outer, body);
    tree.add_child(body, content);
    let sec = section_body(tree, "InspMaterialBody");
    tree.add_child(content, sec);
    if let Some(draft) = draft {
        if let Some(error) = &draft.error { property_message(tree, sec, "MaterialAssetError", error, pk::ERR); }
        if legacy(path) { property_message(tree, sec, "MaterialLegacy", "Legacy material. Save As creates a project material.", pk::MUTED); }
        crate::asset_db::typed_material::editor::preset_strip(tree, state, sec, "MatAssetPreset_", w);
        material_properties(tree, state, sec, &draft.preview(), Some(&draft.data.maps));
        let sr = crate::insp_widgets::prop_row(tree, sec, "SurfaceShaderRow", "Custom Surface Shader");
        let shader_path = draft.data.surface_shader.as_deref().filter(|s| !s.is_empty());
        let sv = shader_path.unwrap_or("None");
        let sf = crate::insp_widgets::picker_field(tree, state, "SurfaceShaderPickBtn", Some((ic::FILE_CODE_2, pk::IC_MESH)), sv, state.open_menu == crate::state::OpenMenu::SurfaceShaderPick);
        tree.add_child(sr, sf);
        let has_shader_file = shader_path.is_some_and(|s| !s.trim().is_empty());
        let shader_ping = crate::insp_widgets::ping_icon_btn(tree, state, "SurfaceShaderPingBtn", has_shader_file,
            if has_shader_file { "Locate Surface Shader in Project" } else { "No custom surface shader assigned" });
        tree.add_child(sr, shader_ping);
        let adv_open = !state.canvas_fields_folded.contains("MatAssetAdvPbr");
        if crate::insp_widgets::section_fold(tree, state, sec, "MatAssetAdvPbr", "Advanced PBR", adv_open) {
            let pbr = draft.data.advanced.unwrap_or_default();
            for (id, label, val, min, max) in [
                ("Slider_MatAssetAdv_Clearcoat", "Clearcoat", pbr.clearcoat, 0.0, 1.0),
                ("Slider_MatAssetAdv_ClearcoatRoughness", "Coat Roughness", pbr.clearcoat_roughness, 0.04, 1.0),
                ("Slider_MatAssetAdv_Anisotropy", "Anisotropy", pbr.anisotropy, -1.0, 1.0),
                ("Slider_MatAssetAdv_AnisotropyRotation", "Aniso Rotation", pbr.anisotropy_rotation, 0.0, std::f32::consts::TAU),
                ("Slider_MatAssetAdv_SssStrength", "SSS Strength", pbr.subsurface_strength, 0.0, 1.0),
                ("Slider_MatAssetAdv_SssWrap", "SSS Wrap", pbr.subsurface_wrap, 0.0, 1.0),
                ("Slider_MatAssetAdv_SssThickness", "SSS Thickness", pbr.subsurface_thickness, 0.05, 10.0),
            ] {
                crate::insp_widgets::slider_row_editable(tree, state, sec, id, label, val, min, max);
            }
        }
    } else if let Some(Err(error)) = state.material_assets.entries.get(path) {
        property_message(tree, sec, "MaterialAssetError", &format!("Cannot read material. {error}"), pk::ERR);
    }
    if let Some(e) = target.filter(|_| use_mesh) {
        let row = kit::row(tree, "MaterialAssetTarget", 28.0, 0.0, [8.0, 8.0]);
        let name = if targets.len() > 1 { format!("{} Meshes", targets.len()) }
            else { app.world.get::<SceneName>(e).map_or_else(|| "Selected Mesh".into(), |name| name.0.clone()) };
        button(tree, state, row, "MaterialAssetUse", &format!("Copy to {name}"), w - 16.0, false, pk::HI);
        tree.add_child(outer, row);
    }
    let bar = kit::row(tree, "MaterialAssetActions", 32.0, 4.0, [8.0, 8.0]);
    let apply = draft.is_some() && !legacy(path);
    let columns = if apply { 3.0 } else if draft.is_some() { 2.0 } else { 1.0 };
    let width = (w - 12.0) / columns - 4.0;
    if draft.is_some() { button(tree, state, bar, "MaterialAssetSaveAs", "Save As", width, false, pk::HI); }
    button(tree, state, bar, "MaterialAssetRevert", if dirty { "Revert" } else { "Reload" }, width, false, pk::TEXT);
    if apply {
        let id = button(tree, state, bar, "MaterialAssetApply", "Apply", width, dirty, if dirty { pk::HI } else { pk::MUTED });
        if !dirty { tree.get_mut(id).unwrap().kind = WidgetKind::Panel; }
    }
    tree.add_child(outer, bar);
    if let Some(layout) = preview_layout {
        let mesh = target.and_then(|e| app.world.get::<MeshRenderer>(e)).map_or(1, |m| m.mesh_id);
        let meta = resolve_mesh_meta(state, mesh);
        attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), layout);
    }
    outer
}

#[derive(Clone, PartialEq)]
struct Data {
    mesh: MeshRenderer,
    maps: MaterialMaps,
    preserve: [bool; 4],
    advanced: Option<me_render::AdvancedPbr3D>,
    surface_shader: Option<String>,
}

impl Data {
    fn from_asset(mat: &MaterialRonAsset) -> Self {
        let mut maps = MaterialMaps::default();
        for (map, slot) in MaterialMap::ALL.into_iter().zip(mat.maps()) {
            if let TextureSlot::Project { path, guid } = slot {
                maps.set_map(map, Some(TextureReference { path: path.clone(), guid: *guid }));
            }
        }
        Self {
            mesh: mat.parameters(MeshRenderer::default()),
            maps,
            preserve: mat.maps().map(|slot| matches!(slot, TextureSlot::Preserve)),
            advanced: mat.authored_advanced(),
            surface_shader: mat.surface_shader.clone(),
        }
    }

    fn asset(&self, state: &EditorState) -> MaterialRonAsset {
        let mut mat = MaterialRonAsset::capture(state, &self.mesh, Some(&self.maps), self.advanced.as_ref());
        mat.surface_shader = self.surface_shader.clone();
        for (keep, slot) in self.preserve.into_iter().zip([&mut mat.base_map, &mut mat.normal_map, &mut mat.orm_map, &mut mat.emission_map]) {
            if keep { *slot = TextureSlot::Preserve; }
        }
        mat
    }
}

struct Draft {
    original: String,
    sidecar: Option<Vec<u8>>,
    saved: Data,
    data: Data,
    undo: Vec<Data>,
    redo: Vec<Data>,
    layers: [u32; 4],
    renderer: Weak<()>,
    error: Option<String>,
}

fn metadata(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(AssetMeta::sidecar_path(path)) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

impl Draft {
    fn read(state: &EditorState, path: &Path) -> Result<Self, String> {
        let original = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let mat = MaterialRonAsset::read(state, path, &original)?;
        let data = Data::from_asset(&mat);
        Ok(Self { original, sidecar: metadata(path)?, saved: data.clone(), data, undo: Vec::new(), redo: Vec::new(),
            layers: [0; 4], renderer: Weak::new(), error: None })
    }

    fn dirty(&self) -> bool { self.data != self.saved }

    fn unchanged(&self, file: &Path) -> Result<bool, String> {
        Ok(fs::read(file).map_err(|err| err.to_string())? == self.original.as_bytes() && metadata(file)? == self.sidecar)
    }

    fn set(&mut self, value: Data) {
        if value.maps != self.data.maps { self.renderer = Weak::new(); self.layers = [0; 4]; }
        self.data = value;
    }

    fn record(&mut self, before: Data) {
        if before == self.data { return; }
        if self.undo.len() >= 64 { self.undo.remove(0); }
        self.undo.push(before);
        self.redo.clear();
    }

    fn history(&mut self, redo: bool) {
        let next = if redo { self.redo.pop() } else { self.undo.pop() };
        if let Some(value) = next {
            if redo { self.undo.push(self.data.clone()); } else { self.redo.push(self.data.clone()); }
            self.set(value);
        }
    }

    fn preview(&self) -> MeshRenderer {
        let mut mesh = self.data.mesh;
        for map in MaterialMap::ALL { map.set(&mut mesh, self.layers[map as usize]); }
        mesh
    }
}

#[derive(Default)]
pub(crate) struct Inspector {
    open: Option<PathBuf>,
    entries: HashMap<PathBuf, Result<Draft, String>>,
    drag: Option<(PathBuf, Data)>,
}

impl Inspector {
    pub(crate) fn deleted(&mut self, target: &Path) {
        self.entries.retain(|path, _| !path.starts_with(target));
        if self.open.as_ref().is_some_and(|path| path.starts_with(target)) { self.open = None; }
    }

    pub(crate) fn renamed(&mut self, old: &Path, new: &Path) {
        let moved: Vec<_> = self.entries.keys().filter(|p| p.starts_with(old)).cloned().collect();
        for path in moved {
            let suffix = path.strip_prefix(old).unwrap();
            let next = if suffix.as_os_str().is_empty() { new.to_owned() } else { new.join(suffix) };
            if self.open.as_ref() == Some(&path) { self.open = Some(next.clone()); }
            if let Some(entry) = self.entries.remove(&path) { self.entries.insert(next, entry); }
        }
    }
}

pub(crate) fn recognizes(path: &Path) -> bool {
    path.extension().is_some_and(|s| s.eq_ignore_ascii_case("mmat")) || path.file_name().and_then(|s| s.to_str()).is_some_and(|name| name.to_ascii_lowercase().ends_with(".mat.ron"))
}

pub(crate) fn suffix(path: &Path) -> Option<&'static str> {
    recognizes(path).then(|| if legacy(path) { ".mmat" } else { ".mat.ron" })
}

fn legacy(path: &Path) -> bool { path.extension().is_some_and(|s| s.eq_ignore_ascii_case("mmat")) }

fn clear_focus(state: &mut EditorState) {
    if state.inspector_locked { return; }
    state.insp_scroll = 0.0;
    state.canvas_controls.focus = None;
    if state.focused_input == FocusedInput::InspectorNumber {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
    }
}

pub(crate) fn leave(state: &mut EditorState) {
    if state.material_assets.open.take().is_some() { clear_focus(state); }
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    if !recognizes(path) || path.is_dir() { leave(state); return; }
    if state.material_assets.open.as_deref() != Some(path) || state.selected_asset.as_deref() != Some(path) { clear_focus(state); }
    state.material_assets.open = Some(path.into());
    reload(state, false);
}

pub(crate) fn refresh(state: &mut EditorState) { reload(state, true); }

pub(crate) fn force_reload_path(state: &mut EditorState, path: &Path) {
    if state.material_assets.drag.as_ref().is_some_and(|(owner, _)| owner == path) {
        state.material_assets.drag = None;
    }
    if state.selected_asset.as_deref() == Some(path) {
        let entry = Draft::read(state, path);
        state.material_assets.entries.insert(path.to_owned(), entry);
    }
}

fn reload(state: &mut EditorState, refresh: bool) {
    let assets = &mut state.material_assets;
    assets.entries.retain(|file, entry| {
        let Ok(draft) = entry else { return false; };
        if refresh { draft.renderer = Weak::new(); draft.layers = [0; 4]; }
        draft.dirty() || assets.open.as_ref() == Some(file) && draft.unchanged(file).unwrap_or(false)
    });
    if let Some(file) = assets.open.clone().filter(|p| !assets.entries.contains_key(p)) {
        let entry = Draft::read(state, &file);
        state.material_assets.entries.insert(file, entry);
    }
}

pub(crate) fn path(state: &EditorState) -> Option<&Path> {
    let path = state.material_assets.open.as_deref()?;
    (!state.inspector_locked && state.code.debugger.paused.is_none() && state.selected_asset.as_deref() == Some(path)
        && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::Inspector)).then_some(path)
}

fn draft(state: &EditorState) -> Option<&Draft> { state.material_assets.entries.get(path(state)?)?.as_ref().ok() }

pub(crate) fn active(state: &EditorState) -> bool { draft(state).is_some() }
pub(crate) fn preview(state: &EditorState) -> Option<MeshRenderer> { draft(state).map(Draft::preview) }
pub(crate) fn advanced(state: &EditorState) -> Option<me_render::AdvancedPbr3D> { Some(draft(state)?.data.advanced.unwrap_or_default()) }
pub(crate) fn maps(state: &EditorState) -> Option<&MaterialMaps> { Some(&draft(state)?.data.maps) }
pub(crate) fn preserve(state: &EditorState, map: MaterialMap) -> bool { draft(state).is_some_and(|d| d.data.preserve[map as usize]) }

pub(crate) fn sync_preview(state: &mut EditorState, renderer: &mut SceneRenderer) {
    let Some(draft) = draft(state) else { return; };
    let lifetime = renderer.material_layer_lifetime();
    if draft.renderer.ptr_eq(&lifetime) { return; }
    let maps = draft.data.maps.clone();
    let mut layers = [0; 4];
    for map in MaterialMap::ALL {
        if let Some(reference) = maps.get_map(map) {
            layers[map as usize] = state.project_textures.load(&state.project_root, reference.clone(), map, Some(renderer)).map_or(0, |(layer, _)| layer);
        }
    }
    let assets = &mut state.material_assets;
    if let Some(Ok(draft)) = assets.open.as_ref().and_then(|p| assets.entries.get_mut(p)) {
        draft.renderer = lifetime;
        draft.layers = layers;
    }
}

fn edit(state: &mut EditorState, change: impl FnOnce(&mut Data)) {
    let Some(path) = path(state).map(Path::to_owned) else { return; };
    let assets = &mut state.material_assets;
    let Some(Ok(draft)) = assets.entries.get_mut(&path) else { return; };
    let before = draft.data.clone();
    let mut next = before.clone();
    change(&mut next);
    if state.prefab_drag.is_some() {
        if assets.drag.as_ref().is_some_and(|(owner, _)| owner != &path) { return; }
        assets.drag.get_or_insert((path, before));
        draft.set(next);
    } else if next != before {
        draft.set(next);
        draft.record(before);
    }
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.material_assets.drag.is_some() }

pub(crate) fn changed_target(state: &EditorState) -> bool {
    state.material_assets.drag.as_ref().is_some_and(|(owner, _)| path(state) != Some(owner))
        || active(state) && state.prefab_drag.as_ref().is_some_and(|drag| drag.component.is_some())
}

pub(crate) fn finish(state: &mut EditorState, commit: bool) -> bool {
    let Some((file, before)) = state.material_assets.drag.take() else { return false; };
    let commit = commit && path(state) == Some(&file);
    if let Some(Ok(draft)) = state.material_assets.entries.get_mut(&file) {
        if commit { draft.record(before); } else { draft.set(before); }
    }
    true
}

pub(crate) fn edit_mesh(state: &mut EditorState, change: impl FnOnce(&mut MeshRenderer)) {
    edit(state, |data| change(&mut data.mesh));
}

pub(crate) fn surface_shader(state: &EditorState) -> Option<&str> {
    draft(state)?.data.surface_shader.as_deref()
}

pub(crate) fn set_surface_shader(state: &mut EditorState, shader: Option<String>) {
    edit(state, |data| data.surface_shader = shader);
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState) -> bool {
    if !id.starts_with("Slider_MatAssetAdv_") || !t.is_finite() { return false; }
    let u = t.clamp(0.0, 1.0);
    edit(state, |data| {
        let mut pbr = data.advanced.unwrap_or_default();
        match id {
            "Slider_MatAssetAdv_Clearcoat" => pbr.clearcoat = u,
            "Slider_MatAssetAdv_ClearcoatRoughness" => pbr.clearcoat_roughness = 0.04 + u * 0.96,
            "Slider_MatAssetAdv_Anisotropy" => pbr.anisotropy = -1.0 + u * 2.0,
            "Slider_MatAssetAdv_AnisotropyRotation" => pbr.anisotropy_rotation = u * std::f32::consts::TAU,
            "Slider_MatAssetAdv_SssStrength" => pbr.subsurface_strength = u,
            "Slider_MatAssetAdv_SssWrap" => pbr.subsurface_wrap = u,
            "Slider_MatAssetAdv_SssThickness" => pbr.subsurface_thickness = 0.05 + u * 9.95,
            _ => {}
        }
        let s = pbr.sanitized();
        data.advanced = (s != me_render::AdvancedPbr3D::default()).then_some(s);
    });
    true
}

pub(crate) fn set_map(state: &mut EditorState, map: MaterialMap, reference: Option<TextureReference>) {
    edit(state, |data| {
        data.maps.set_map(map, reference);
        data.preserve[map as usize] = false;
    });
}

pub(crate) fn history(state: &EditorState) -> Option<(bool, bool)> {
    let draft = draft(state)?;
    Some((!draft.undo.is_empty(), !draft.redo.is_empty()))
}

pub(crate) fn undo(state: &mut EditorState, redo: bool) -> bool {
    if !active(state) { return false; }
    let assets = &mut state.material_assets;
    if let Some(Ok(draft)) = assets.open.as_ref().and_then(|file| assets.entries.get_mut(file)) { draft.history(redo); }
    true
}

pub(crate) fn shortcut(state: &mut EditorState, app: &mut App, key: KeyCode) -> bool {
    if !active(state) || !matches!(key, KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY) { return false; }
    let redo = key == KeyCode::KeyY;
    if key != KeyCode::KeyS
        && (crate::asset_db::relocation::has_project_history(state, app, redo)
            || history(state).is_some_and(|(u, r)| if redo { !r } else { !u })
            && crate::unified_history::has_unified_entry(app, redo))
    {
        return false;
    }
    if state.focused_input == FocusedInput::InspectorNumber {
        if key == KeyCode::KeyS { crate::inspector_actions::commit_inspector_number(state, app); }
        else { state.numeric_field = None; state.focused_input = FocusedInput::None; return true; }
        if state.numeric_field.is_some() { return true; }
    } else if state.focused_input != FocusedInput::None { return false; }
    if key != KeyCode::KeyS {
        if history(state).is_some_and(|(u, r)| if redo { !r } else { !u }) {
            return false;
        }
        return undo(state, redo);
    }
    let action = if path(state).is_some_and(legacy) { "MaterialAssetSaveAs" } else { "MaterialAssetApply" };
    command(state, app, action, None)
}

fn save(state: &mut EditorState, app: &mut App, file: &Path, copy: bool) -> Result<(), String> {
    let draft = draft(state).ok_or("Select a material")?;
    let mat = draft.data.asset(state);
    mat.validate()?;
    if copy {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let name = &name[..name.len() - suffix(file).unwrap().len()];
        let out = state.save_material(name, &mat)?;
        state.refresh_assets();
        state.open_folder(out.parent().unwrap().to_owned());
        state.focus_panel = FocusPanel::Project;
        crate::control_actions::inspect_asset(state, out.clone());
        state.log("INFO", format!("Saved '{}'", state.asset_rel(&out)));
        return Ok(());
    }
    if legacy(file) { return Err("Use Save As to convert a legacy material".into()); }
    if !draft.dirty() { return Ok(()); }
    let root = state.assets_root.canonicalize().map_err(|err| err.to_string())?;
    let absolute = file.canonicalize().map_err(|err| err.to_string())?;
    if !absolute.starts_with(&root) || file.is_symlink() { return Err("Material is outside the project or linked".into()); }
    let text = ron::ser::to_string_pretty(&mat, ron::ser::PrettyConfig::default()).map_err(|err| err.to_string())?;
    if !draft.unchanged(file)? {
        return Err("Material changed on disk. Revert or Save As.".into());
    }
    let (Ok(ron::Value::Map(source)), Ok(ron::Value::Map(target))) = (ron::from_str(&draft.original), ron::from_str(&text)) else {
        return Err("Cannot verify material properties. Use Save As.".into());
    };
    if source.keys().any(|key| !target.keys().any(|known| known == key)) {
        return Err("Unknown material properties. Use Save As.".into());
    }
    let before_bytes = draft.original.as_bytes().to_vec();
    let after_bytes = text.as_bytes().to_vec();
    let guid = crate::inspector_panel::script_assets::safe_meta(state, file).map(|meta| meta.guid);
    crate::scene_document::atomic_write(file, text.as_bytes()).map_err(|err| err.to_string())?;
    let rel = state.asset_rel(file);
    crate::unified_history::record_material_edit(state, app, &rel, file.to_owned(), guid, before_bytes, after_bytes);
    if let Some(Ok(draft)) = state.material_assets.entries.get_mut(file) {
        draft.original = text;
        draft.data = Data::from_asset(&mat);
        draft.saved = draft.data.clone();
        draft.undo.clear();
        draft.redo.clear();
        draft.error = None;
    }
    state.log("INFO", format!("Saved '{}'", rel));
    Ok(())
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, name: &str, renderer: Option<&mut SceneRenderer>) -> bool {
    if crate::modal_windows::handle_wave8_command(name, state, app) {
        return true;
    }
    if matches!(name, "UndoButton" | "RedoButton") {
        let redo = name == "RedoButton";
        let has_draft = history(state).is_some_and(|(u, r)| if redo { r } else { u });
        return !state.is_playing
            && has_draft
            && !crate::asset_db::relocation::has_project_history(state, app, redo)
            && undo(state, redo);
    }
    let Some(file) = path(state).map(Path::to_owned) else { return false; };
    if name == "MaterialAssetRevert" {
        let entry = Draft::read(state, &file);
        if let Err(error) = &entry && let Some(Ok(draft)) = state.material_assets.entries.get_mut(&file) {
            draft.error = Some(error.clone());
            state.log("ERR", format!("Reload material failed: {error}"));
        } else { state.material_assets.entries.insert(file, entry); }
        return true;
    }
    let Some(draft) = draft(state) else { return false; };
    let result = match name {
        "MaterialAssetApply" | "MaterialAssetSaveAs" => save(state, app, &file, name.ends_with("SaveAs")),
        "MaterialAssetUse" => {
            let targets = state.inspected_entities().to_vec();
            let mat = if legacy(&file) && !draft.dirty() { MaterialRonAsset::read(state, &file, &draft.original) } else { Ok(draft.data.asset(state)) };
            mat.and_then(|mat| {
                mat.validate()?;
                state.apply_parameters(&targets, &mat, app, renderer)
            }).map(|_| {
                state.focus_panel = FocusPanel::Hierarchy;
                state.select_entities(state.capture_selection(), app);
                state.insp_scroll = 0.0;
            })
        }
        "MatTransparentToggle" => { edit_mesh(state, |mesh| mesh.transparent = !mesh.transparent); return true; }
        "MatDoubleSidedToggle" => { edit_mesh(state, |mesh| mesh.double_sided = !mesh.double_sided); return true; }
        "MatAssetAdvPbr" => {
            if !state.canvas_fields_folded.remove("MatAssetAdvPbr") { state.canvas_fields_folded.insert("MatAssetAdvPbr"); }
            return true;
        }
        _ => {
            if let Some(preset) = crate::asset_db::typed_material::editor::preset_from_id(name, "MatAssetPreset_") {
                edit(state, |data| data.advanced = crate::asset_db::typed_material::editor::apply_preset_to_mesh(preset, &mut data.mesh));
                return true;
            }
            if let Some(key) = name.strip_prefix("SurfaceShaderAsset_") {
                let shader = if key == "None" {
                    None
                } else {
                    let Some(asset) = key.parse::<usize>().ok().and_then(|i| state.asset_index.get(i))
                        .filter(|a| !a.is_dir && a.ext.eq_ignore_ascii_case("wgsl")) else { return true };
                    Some(state.rel_path(&asset.path))
                };
                set_surface_shader(state, shader);
                return true;
            }
            if let Some(id) = name.strip_prefix("Shader_").and_then(|n| n.parse().ok()).filter(|&id| me_asset::ShadingModel::is_valid_id(id)) {
                edit_mesh(state, |mesh| mesh.shading_model = id);
                return true;
            }
            if let Some((prefix, suffix)) = name.split_once('_') && let Some(map) = MaterialMap::ALL.into_iter().find(|m| prefix == m.prefix()) {
                if suffix == "None" { set_map(state, map, None); }
                if let Some(index) = suffix.strip_prefix("Asset_").and_then(|i| i.parse().ok()) { state.assign_project_texture(index, map, app, renderer); }
                return true;
            }
            return false;
        }
    };
    if let Err(error) = result {
        if let Some(Ok(draft)) = state.material_assets.entries.get_mut(&file) { draft.error = Some(error.clone()); }
        state.log("ERR", format!("Material: {error}"));
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Mesh(std::sync::Arc<[Entity]>),
    Asset(PathBuf),
}

impl Target {
    pub(crate) fn valid(&self, state: &EditorState) -> bool {
        match self {
            Self::Mesh(entities) => path(state).is_none() && entities.as_ref() == state.inspected_entities()
                && entities.iter().all(|e| !state.locked_entities.contains(&e.to_bits())),
            Self::Asset(file) => path(state) == Some(file) && active(state),
        }
    }
}

/// Note: kept returning `Some(Target::Mesh(..))` for any non-empty entity selection because
/// `controls/mouse_button/left_press.rs` currently routes multi-select Transform scrubs and `*_Val`
/// edits through this helper. Use `has_mesh_target` or `target_mesh` for mesh-only checks.
pub(crate) fn target(state: &EditorState) -> Option<Target> {
    if let Some(path) = path(state) { return active(state).then(|| Target::Asset(path.into())); }
    (!state.inspected_entities().is_empty()).then(|| Target::Mesh(state.inspected_entities().into()))
}

/// Returns `true` only when inspecting a live Material asset or entities that all have `MeshRenderer`.
#[cfg(test)]
pub(crate) fn has_mesh_target(state: &EditorState, app: &App) -> bool {
    target_mesh(state, app).is_some()
}

/// Strict variant of `target` that refuses to claim non-mesh entities as `Target::Mesh`.
pub(crate) fn target_mesh(state: &EditorState, app: &App) -> Option<Target> {
    if let Some(path) = path(state) { return active(state).then(|| Target::Asset(path.into())); }
    let entities = state.inspected_entities();
    (!entities.is_empty() && entities.iter().all(|&e| app.world.get::<MeshRenderer>(e).is_some()))
        .then(|| Target::Mesh(entities.into()))
}
