//! Inspector section for `DecalProjector` components (registered with 1 line in `inspector_panel.rs`).

use crate::insp_widgets::{checkbox_row, component_header, parse_entity_suffix as parse_entity, ping_icon_btn, prop_row, section_body, slider_row_editable as slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::DecalProjector;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

#[path = "inspector_decal_channels.rs"]
pub(crate) mod channels;

#[cfg(test)]
#[path = "inspector_decal_tests.rs"]
mod tests;

pub(crate) const FOLD: &str = "Fold_DecalProjector";

pub(crate) fn size_text([width, height, depth]: [f32; 3]) -> String { format!("{width:.2} x {height:.2} x {depth:.2} m") }

pub(crate) fn albedo_text(path: &str, layer: u32) -> String {
    if path.is_empty() { format!("Layer #{layer}") } else { path.to_owned() }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, owner: Entity, decal: Option<DecalProjector>, label: &str) {
    let current = app.world.get::<DecalProjector>(owner).cloned();
    if current == decal { return; }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetDecalProjector {
            entity_bits: owner.to_bits(),
            decal: decal.map(Box::new),
        }],
    });
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(decal) = app.world.get::<DecalProjector>(owner) else { return; };
    let open = !state.canvas_fields_folded.contains(FOLD);
    component_header(tree, state, parent, FOLD, Some((ic::LAYERS, pk::IC_IMAGE)), "Decal Projector", open, Some(("CompMenu_Decal", ic::MORE_VERTICAL)));
    if !open { return; }
    let body = section_body(tree, "DecalProjectorBody");
    let bits = owner.to_bits();
    checkbox_row(tree, body, &format!("DecalEnabledToggle@{bits}"), "Enabled", decal.enabled);
    let size_text = size_text(decal.size);
    let size_row = prop_row(tree, body, "DecalSizeRow", "Box Size");
    let size_lbl = kit::text_grow(tree, "DecalSizeValue", &size_text, 11.5, pk::MUTED, FontKind::Sans);
    tree.add_child(size_row, size_lbl);
    let tex_text = albedo_text(&decal.albedo_path, decal.albedo_tex);
    let tex_row = prop_row(tree, body, "DecalTexRow", "Albedo");
    let tex_lbl = kit::text_grow(tree, "DecalTexValue", &tex_text, 11.5, pk::MUTED, FontKind::Sans);
    tree.add_child(tex_row, tex_lbl);
    let has_albedo = !decal.albedo_path.trim().is_empty();
    let ping = ping_icon_btn(tree, state, "DecalTexPingBtn", has_albedo,
        if has_albedo { "Locate Albedo Texture in Project" } else { "No project texture assigned" });
    tree.add_child(tex_row, ping);
    if has_albedo {
        let clear = kit::icon_btn(tree, state, &format!("DecalClearAlbedo@{bits}"), ic::X, 20.0, 11.0, false, pk::MUTED);
        tree.add_child(tex_row, clear);
    }
    channels::build(tree, state, body, owner, decal);
    slider_row(tree, state, body, &format!("Slider_DecalOpacity@{bits}"), "Opacity", decal.opacity, 0.0, 1.0);
    slider_row(tree, state, body, &format!("Slider_DecalFadeAngle@{bits}"), "Angle Fade", decal.fade_angle, 0.0, 1.0);
    let sort_row = prop_row(tree, body, "DecalSortRow", "Sort Order");
    let sort_lbl = kit::text_grow(tree, "DecalSortValue", &decal.sort_order.to_string(), 11.5, pk::TEXT, FontKind::Sans);
    tree.add_child(sort_row, sort_lbl);
    let rm = kit::text_btn(tree, state, &format!("RemoveDecalBtn@{bits}"), Some(ic::TRASH_2), "Remove Decal", false, 22.0, true, false, pk::ERR);
    tree.add_child(body, rm);
    tree.add_child(parent, body);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(owner) = parse_entity(name, "DecalEnabledToggle@") {
        if let Some(mut decal) = app.world.get::<DecalProjector>(owner).cloned() {
            decal.enabled = !decal.enabled;
            edit(state, app, owner, Some(decal), "Toggle Decal Projector");
        }
        return true;
    }
    if let Some(owner) = parse_entity(name, "RemoveDecalBtn@") {
        edit(state, app, owner, None, "Remove Decal Projector");
        return true;
    }
    channels::command(name, state, app)
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !t.is_finite() { return false; }
    let t = t.clamp(0.0, 1.0);
    if let Some(owner) = parse_entity(id, "Slider_DecalOpacity@") {
        if let Some(mut decal) = app.world.get::<DecalProjector>(owner).cloned() {
            decal.opacity = t;
            edit(state, app, owner, Some(decal), "Edit Decal Opacity");
        }
        return true;
    }
    if let Some(owner) = parse_entity(id, "Slider_DecalFadeAngle@") {
        if let Some(mut decal) = app.world.get::<DecalProjector>(owner).cloned() {
            decal.fade_angle = t;
            edit(state, app, owner, Some(decal), "Edit Decal Angle Fade");
        }
        return true;
    }
    channels::slider(state, app, id, t)
}
