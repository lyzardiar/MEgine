//! Inspector section for `DecalProjector` components (registered with 1 line in `inspector_panel.rs`).

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::DecalProjector;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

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
    let fold = "Fold_DecalProjector";
    let open = !state.canvas_fields_folded.contains(fold);
    component_header(tree, state, parent, fold, Some((ic::LAYERS, pk::IC_IMAGE)), "Decal Projector", open, None);
    if !open { return; }
    let body = section_body(tree, "DecalProjectorBody");
    let bits = owner.to_bits();
    checkbox_row(tree, body, &format!("DecalEnabledToggle@{bits}"), "Enabled", decal.enabled);
    let size_text = format!("{:.2} x {:.2} x {:.2} m", decal.size[0], decal.size[1], decal.size[2]);
    let size_row = prop_row(tree, body, "DecalSizeRow", "Box Size");
    let size_lbl = kit::text_grow(tree, "DecalSizeValue", &size_text, 11.5, pk::MUTED, FontKind::Sans);
    tree.add_child(size_row, size_lbl);
    let tex_text = if decal.albedo_path.is_empty() {
        format!("Layer #{}", decal.albedo_tex)
    } else {
        decal.albedo_path.clone()
    };
    let tex_row = prop_row(tree, body, "DecalTexRow", "Albedo");
    let tex_lbl = kit::text_grow(tree, "DecalTexValue", &tex_text, 11.5, pk::MUTED, FontKind::Sans);
    tree.add_child(tex_row, tex_lbl);
    slider_row(tree, body, &format!("Slider_DecalOpacity@{bits}"), "Opacity", decal.opacity, 0.0, 1.0);
    slider_row(tree, body, &format!("Slider_DecalFadeAngle@{bits}"), "Angle Fade", decal.fade_angle, 0.0, 1.0);
    let sort_row = prop_row(tree, body, "DecalSortRow", "Sort Order");
    let sort_lbl = kit::text_grow(tree, "DecalSortValue", &decal.sort_order.to_string(), 11.5, pk::TEXT, FontKind::Sans);
    tree.add_child(sort_row, sort_lbl);
    let rm = kit::text_btn(tree, state, &format!("RemoveDecalBtn@{bits}"), Some(ic::TRASH_2), "Remove Decal", false, 22.0, true, false, pk::ERR);
    tree.add_child(body, rm);
    tree.add_child(parent, body);
}

fn parse_entity(id: &str, prefix: &str) -> Option<Entity> {
    let bits = id.strip_prefix(prefix)?.parse::<u64>().ok()?;
    Entity::try_from_bits(bits)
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
    false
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
    false
}
