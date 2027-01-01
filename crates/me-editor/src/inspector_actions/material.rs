//! Live material edits share the Inspector's pointer session with Prefab controls.
//! Release restores the original property before entering the transaction log.
use super::{components, mesh_renderer};
use crate::{prefab_input, state::{ColorTarget, EditorState, FocusedInput, OpenMenu}};
use me_app::App;
use me_ecs::Entity;
use me_render::MeshRenderer;
use me_scene::{CanvasComponentEdit, transaction::MeshMaterialField as Field};

#[cfg(test)]
mod tests;

pub(crate) const SHADERS: [&str; 5] = ["Standard (PBR)", "Stylized Toon", "Unlit", "Standard (Blinn-Phong)", "Foliage (PBR)"];

pub(crate) fn editable(state: &EditorState, app: &App, owner: Entity) -> bool {
    state.inspected_entity() == Some(owner) && components::blocked(state, app, owner).is_empty()
        && app.world.get::<MeshRenderer>(owner).is_some()
}

pub(crate) fn resolve_surface_shader(state: &EditorState, path: &str) -> Result<me_scene::MeshSurfaceShaderRef, String> {
    let source = me_asset::surface_shader::Index::scan(&state.project_root)?.resolve(None, path)?;
    Ok(me_scene::MeshSurfaceShaderRef { guid: source.guid, path: source.path })
}

pub(crate) fn surface_shader_entries(state: &EditorState, app: &App) -> Vec<crate::menu_engine::MenuEntry> {
    use crate::menu_engine::item_ex;
    if crate::asset_db::material_inspector::active(state) {
        let current = crate::asset_db::material_inspector::surface_shader(state);
        let mut entries = vec![item_ex("SurfaceShaderAsset_None", None, "None", "", true, current.is_none())];
        for (index, asset) in state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && asset.ext.eq_ignore_ascii_case("wgsl")) {
            let path = state.rel_path(&asset.path);
            let selected = current == Some(path.as_str());
            entries.push(item_ex(format!("SurfaceShaderAsset_{index}"), None, path, "", true, selected));
        }
        return entries;
    }
    let Some(owner) = state.inspected_entity().filter(|&owner| editable(state, app, owner)) else { return Vec::new() };
    let current = app.world.get::<me_scene::MeshSurfaceShaderRef>(owner);
    let prefix = format!("SurfaceShader_{}_{}_", owner.to_bits(), state.asset_index_revision);
    let mut entries = vec![item_ex(format!("{prefix}None"), None, "None", "", true, current.is_none())];
    for (index, asset) in state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && asset.ext.eq_ignore_ascii_case("wgsl")) {
        let path = state.rel_path(&asset.path);
        let selected = current.is_some_and(|shader| shader.path == path);
        entries.push(item_ex(format!("{prefix}{index}"), None, path, "", true, selected));
    }
    entries
}

fn surface_shader_command(state: &mut EditorState, app: &mut App, owner: Entity, name: &str) -> bool {
    if !name.starts_with("SurfaceShader_") { return false; }
    if !mesh_renderer::accept_menu(state, OpenMenu::SurfaceShaderPick) || !editable(state, app, owner) || state.prefab_drag.is_some() { return true; }
    let prefix = format!("SurfaceShader_{}_{}_", owner.to_bits(), state.asset_index_revision);
    let Some(key) = name.strip_prefix(&prefix) else { return true };
    let shader = if key == "None" {
        None
    } else {
        let Some(asset) = key.parse::<usize>().ok().and_then(|index| state.asset_index.get(index))
            .filter(|asset| !asset.is_dir && asset.ext.eq_ignore_ascii_case("wgsl")) else { return true };
        match resolve_surface_shader(state, &state.rel_path(&asset.path)) {
            Ok(shader) => Some(shader),
            Err(error) => { state.log("ERR", error); return true; }
        }
    };
    crate::canvas_ops::edit_components(state, app, owner, "Set Custom Surface Shader", [CanvasComponentEdit::MeshSurfaceShader(shader)]);
    true
}

fn commit(state: &mut EditorState, app: &mut App, owner: Entity, field: Field) {
    let label = match field {
        Field::Shader(_) => "Set Shader",
        Field::BaseMap(_) => "Set Base Map",
        Field::NormalMap(_) => "Set Normal Map",
        Field::BaseColor(_) => "Set Base Color",
        Field::Transparent(_) => "Set Transparent Surface",
        Field::Emission(_) => "Set Emission",
        Field::Metallic(_) => "Set Metallic",
        Field::Roughness(_) => "Set Roughness",
        Field::NormalScale(_) => "Set Normal Scale",
        Field::TilingX(_) | Field::TilingY(_) => "Set UV Tiling",
        Field::OffsetX(_) | Field::OffsetY(_) => "Set UV Offset",
    };
    crate::canvas_ops::edit_components(state, app, owner, label, [CanvasComponentEdit::MeshMaterial(field)]);
}

#[derive(Clone, Copy, PartialEq)]
enum LocalField {
    Scene(Field),
    AlphaCutoff(f32),
}

impl LocalField {
    fn current(self, mesh: &MeshRenderer) -> Self {
        match self {
            Self::Scene(f) => Self::Scene(f.current(mesh)),
            Self::AlphaCutoff(_) => Self::AlphaCutoff(mesh.alpha_cutoff),
        }
    }

    fn exchange(self, mesh: &mut MeshRenderer) -> Self {
        match self {
            Self::Scene(f) => Self::Scene(f.exchange(mesh)),
            Self::AlphaCutoff(v) => Self::AlphaCutoff(std::mem::replace(&mut mesh.alpha_cutoff, v)),
        }
    }

    fn checked_previous(self, mut mesh: MeshRenderer) -> Result<Self, String> {
        match self {
            Self::Scene(f) => f.checked_previous(mesh).map(Self::Scene).map_err(|e| e.to_string()),
            Self::AlphaCutoff(v) => {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    return Err("Alpha cutoff must be finite and within 0..=1.".into());
                }
                let before = self.exchange(&mut mesh);
                me_scene::transaction::validate_mesh_material(&mesh).map_err(|e| e.to_string())?;
                Ok(before)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Drag { owner: Entity, before: LocalField, last: LocalField }

impl Drag {
    fn current(self, state: &EditorState, app: &App) -> bool {
        editable(state, app, self.owner) && app.world.get::<MeshRenderer>(self.owner)
            .is_some_and(|mesh| self.last.current(mesh) == self.last)
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, accept: bool) {
        if self.before == self.last { return; }
        // Ignore an external replacement of the same field. Never roll back
        // other live renderer fields or redirect a stale gesture to a new owner.
        {
            let Some(mut mesh) = app.world.get_mut::<MeshRenderer>(self.owner) else { return };
            if self.last.current(&mesh) != self.last { return; }
            self.before.exchange(&mut mesh);
        }
        if accept && editable(state, app, self.owner) {
            match self.last {
                LocalField::Scene(field) => commit(state, app, self.owner, field),
                LocalField::AlphaCutoff(value) => super::fields::mesh(state, app, self.owner, |m| m.alpha_cutoff = value),
            }
        } else { app.tick_edit_only(); }
    }
}

fn active(state: &EditorState) -> Option<Drag> {
    state.prefab_drag.as_ref()?.material
}

pub(crate) fn dragging(state: &EditorState) -> bool { active(state).is_some() }

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) {
    if active(state).is_some() { prefab_input::finish(app, state, false); }
}

fn edit(state: &mut EditorState, app: &mut App, owner: Entity, field: Field) {
    edit_local(state, app, owner, LocalField::Scene(field));
}

fn edit_local(state: &mut EditorState, app: &mut App, owner: Entity, field: LocalField) {
    if !editable(state, app, owner) { return; }
    let Some(mesh) = app.world.get::<MeshRenderer>(owner).copied() else { return };
    let before = match field.checked_previous(mesh) {
        Ok(value) => value,
        Err(error) => { state.status_message = error; return; }
    };
    if let Some(session) = &mut state.prefab_drag {
        if !session.can_stage_material() { return; }
        let drag = session.material.get_or_insert(Drag { owner, before, last: before });
        if drag.owner != owner || drag.last != before || before == field { return; }
        if let Some(mut mesh) = app.world.get_mut::<MeshRenderer>(owner) {
            field.exchange(&mut mesh);
            drag.last = field;
        }
        app.tick_edit_only();
    } else if before != field {
        match field {
            LocalField::Scene(f) => commit(state, app, owner, f),
            LocalField::AlphaCutoff(value) => super::fields::mesh(state, app, owner, |m| m.alpha_cutoff = value),
        }
    }
}

pub(crate) fn texture(state: &mut EditorState, app: &mut App, owner: Entity, normal: bool, layer: u32) {
    set_project_map(state, app, owner, normal, layer, None);
}

pub(crate) fn set_project_map(state: &mut EditorState, app: &mut App, owner: Entity, normal: bool, layer: u32, source: Option<me_scene::MeshTextureRef>) {
    if !editable(state, app, owner) || state.prefab_drag.is_some() { return; }
    let label = if normal { "Set Normal Map" } else { "Set Base Map" };
    crate::canvas_ops::edit_components(state, app, owner, label, [CanvasComponentEdit::MeshTexture { normal, layer, source }]);
}

pub(super) fn command(state: &mut EditorState, app: &mut App, owner: Entity, name: &str) -> bool {
    if surface_shader_command(state, app, owner, name) { return true; }
    if name == "MaterialTransparent" {
        if let Some(transparent) = app.world.get::<MeshRenderer>(owner).map(|mesh| mesh.transparent) {
            edit(state, app, owner, Field::Transparent(!transparent));
        }
        return true;
    }
    let (menu, field) = match name {
        "PickAlbTex_None" => (OpenMenu::AlbedoTexPick, Field::BaseMap(0)),
        "PickNormTex_None" => (OpenMenu::NormalTexPick, Field::NormalMap(0)),
        _ => {
            let Some(shader) = name.strip_prefix("Shader_") else { return false };
            let Some(id) = shader.parse::<u32>().ok().filter(|id| (*id as usize) < SHADERS.len()) else { return true };
            (OpenMenu::ShaderPick, Field::Shader(id))
        }
    };
    if mesh_renderer::accept_menu(state, menu) {
        match field {
            Field::BaseMap(layer) => texture(state, app, owner, false, layer),
            Field::NormalMap(layer) => texture(state, app, owner, true, layer),
            _ => edit(state, app, owner, field),
        }
    }
    true
}

pub(crate) fn color(state: &mut EditorState, app: &mut App, owner: Entity, color: [f32; 4]) {
    if state.skin_ui.mesh_menu_owner != Some((OpenMenu::ColorPicker, owner)) { return; }
    let field = match state.color_target {
        Some(ColorTarget::BaseColor) => Field::BaseColor(color),
        Some(ColorTarget::Emissive) => Field::Emission([color[0], color[1], color[2]]),
        _ => return,
    };
    edit(state, app, owner, field);
}

pub(crate) fn owns_slider(state: &EditorState, id: &str) -> bool {
    matches!(id, "Slider_Metallic" | "Slider_Roughness" | "Slider_NormalScale" | "Slider_AlphaCutoff") ||
        id.starts_with("Slider_Color") && matches!(state.color_target, Some(ColorTarget::BaseColor | ColorTarget::Emissive))
}

pub(super) fn slider(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, t: f32) -> bool {
    let unit = t.clamp(0.0, 1.0);
    let field = match id {
        "Slider_Metallic" => LocalField::Scene(Field::Metallic(unit)),
        "Slider_Roughness" => LocalField::Scene(Field::Roughness(0.04 + unit * 0.96)),
        "Slider_NormalScale" => LocalField::Scene(Field::NormalScale(unit * 2.0)),
        "Slider_AlphaCutoff" => LocalField::AlphaCutoff(unit),
        _ => return false,
    };
    if t.is_finite() { edit_local(state, app, owner, field); }
    true
}

fn uv(field: &str, value: f32) -> Option<Field> {
    if !value.is_finite() { return None; }
    Some(match field {
        "UvTile_X" => Field::TilingX(value),
        "UvTile_Y" => Field::TilingY(value),
        "UvOff_X" => Field::OffsetX(value),
        "UvOff_Y" => Field::OffsetY(value),
        _ => return None,
    })
}

fn number(value: Field) -> Option<f32> {
    match value {
        Field::TilingX(v) | Field::TilingY(v) | Field::OffsetX(v) | Field::OffsetY(v) => Some(v),
        _ => None,
    }
}

pub(crate) fn begin_uv(state: &mut EditorState, app: &mut App, owner: Entity, kind: &str) -> bool {
    if !editable(state, app, owner) { return false; }
    let Some(field) = uv(kind, 0.0) else { return false };
    prefab_input::begin(state, app);
    let Some(mesh) = app.world.get::<MeshRenderer>(owner) else { return false };
    let before = LocalField::Scene(field.current(mesh));
    let Some(session) = &mut state.prefab_drag else { return false };
    session.material = Some(Drag { owner, before, last: before });
    true
}

pub(crate) fn scrub_uv(state: &mut EditorState, app: &mut App, kind: &str, delta: f32) {
    let Some(drag) = active(state) else { return };
    let LocalField::Scene(before) = drag.before else { return };
    let Some(initial) = number(before) else { return };
    let next = initial + delta * 0.01;
    if !next.is_finite() { return; }
    let value = if delta.abs() < 3.0 { before }
        else if let Some(value) = uv(kind, if kind.starts_with("UvTile_") { next.clamp(0.05, 64.0) } else { next }) { value }
        else { return };
    edit(state, app, drag.owner, value);
}

pub(crate) fn release_uv(state: &mut EditorState, app: &mut App, kind: &str, delta: f32) {
    let Some(drag) = active(state) else { return };
    let LocalField::Scene(before) = drag.before else { return };
    let Some(initial) = number(before) else { return };
    let accept = delta.is_finite() && drag.current(state, app);
    let click = delta.abs() < 3.0;
    if accept && !click { scrub_uv(state, app, kind, delta); }
    prefab_input::finish(app, state, accept && !click);
    if accept && click {
        begin_number(state, drag.owner, kind, before, initial);
    }
}

fn begin_number(state: &mut EditorState, owner: Entity, kind: &str, before: Field, initial: f32) {
    state.skin_ui.uv_number = Some((owner, before));
    state.numeric_field = Some(kind.into());
    state.numeric_draft = crate::insp_widgets::fmt_num(initial);
    state.canvas_replace_draft = true;
    state.focused_input = FocusedInput::InspectorNumber;
}

const UV: [&str; 4] = ["UvTile_X", "UvTile_Y", "UvOff_X", "UvOff_Y"];

pub(crate) fn uv_field(field: &str) -> bool { UV.contains(&field) }

pub(crate) fn tab_uv(state: &mut EditorState, app: &mut App, reverse: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorNumber { return false; }
    let Some(index) = UV.iter().position(|&id| Some(id) == state.numeric_field.as_deref()) else { return false };
    let owner = state.skin_ui.uv_number.map(|(owner, _)| owner);
    crate::keyboard::finish_text_focus(state, app);
    let Some(owner) = owner.filter(|&e| editable(state, app, e)) else { return true };
    let next = UV[(index + if reverse { UV.len() - 1 } else { 1 }) % UV.len()];
    if !state.fold_material && let Some(mesh) = app.world.get::<MeshRenderer>(owner)
        && let Some(value) = uv(next, 0.0) {
        let before = value.current(mesh);
        if let Some(initial) = number(before) { begin_number(state, owner, next, before, initial); }
    }
    true
}

pub(super) fn commit_uv(state: &mut EditorState, app: &mut App, kind: &str, value: Option<super::NumberEdit>) {
    let Some((owner, before)) = state.skin_ui.uv_number.take() else { return };
    if !editable(state, app, owner) { return; }
    if number(before).is_some_and(|v| crate::insp_widgets::fmt_num(v) == state.numeric_draft.trim()) { return; }
    let Some(field) = value.and_then(|v| uv(kind, v.resolve(number(before)?)?)) else {
        state.status_message = "Enter a finite UV value. Original value kept.".into();
        return;
    };
    let Some(mesh) = app.world.get::<MeshRenderer>(owner) else { return };
    if field.current(mesh) == before { edit(state, app, owner, field); }
    else { state.status_message = "UV changed. Edit this value again.".into(); }
}
