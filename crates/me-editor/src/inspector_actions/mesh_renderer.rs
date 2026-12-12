//! Inspector renderer controls edit the renderer flags independently of the filter and material.
use super::components;
use crate::{canvas_ops::edit_components, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ecs::Entity;
use me_render::{MeshRenderer, ShadowCastingMode};
use me_scene::CanvasComponentEdit;

#[cfg(test)]
mod tests;

// Mouse dispatch closes the menu before forwarding its command. Guard the opening
// owner even after close, while keeping direct command dispatch available.
pub(crate) fn accept_menu(state: &mut EditorState, menu: OpenMenu) -> bool {
    let Some((kind, owner)) = state.skin_ui.mesh_menu_owner else { return true; };
    if kind != menu { return true; }
    state.skin_ui.mesh_menu_owner = None;
    if state.inspected_entity() == Some(owner) { return true; }
    state.log("WARN", "The inspected object changed. Reopen the mesh menu.");
    false
}

pub(super) fn command(state: &mut EditorState, app: &mut App, owner: Entity, name: &str) -> bool {
    let shadow = name.starts_with("ShadowMode_");
    if !shadow && !matches!(name, "MrEnabledToggle" | "MrDynOccToggle" | "MrRecvShadowsToggle") { return false; }
    if shadow && !accept_menu(state, OpenMenu::ShadowModePick) { return true; }
    let reason = components::blocked(state, app, owner);
    if !reason.is_empty() { state.log("WARN", reason); return true; }
    let Some(mut mesh) = app.world.get::<MeshRenderer>(owner).copied() else { return true; };
    let label = match name {
        "MrEnabledToggle" => { mesh.enabled = !mesh.enabled; "Toggle Mesh Renderer" }
        "MrDynOccToggle" => { mesh.dynamic_occlusion = !mesh.dynamic_occlusion; "Set Dynamic Occlusion" }
        "MrRecvShadowsToggle" => { mesh.receive_shadows = !mesh.receive_shadows; "Set Receive Shadows" }
        _ => {
            let mode = match name {
                "ShadowMode_0" => ShadowCastingMode::Off,
                "ShadowMode_1" => ShadowCastingMode::On,
                "ShadowMode_2" => ShadowCastingMode::TwoSided,
                "ShadowMode_3" => ShadowCastingMode::ShadowsOnly,
                _ => return true,
            };
            if mesh.cast_shadows == mode { return true; }
            mesh.cast_shadows = mode;
            "Set Cast Shadows"
        }
    };
    if !crate::prefab_input::command(state, app, owner, name) {
        edit_components(state, app, owner, label, [CanvasComponentEdit::mesh_renderer_flags(&mesh)]);
    }
    true
}
