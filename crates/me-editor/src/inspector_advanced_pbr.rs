//! Inspector UI and TransactionLog actions for `AdvancedPbr3D`
//! (Clearcoat, Subsurface Scattering, and Anisotropy).

use crate::insp_widgets::{component_header, section_body, slider_row_editable as slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::AdvancedPbr3D;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiTree};
use std::f32::consts::TAU;

pub(crate) const FOLD_ID: &str = "Fold_AdvancedPbr3D";
pub(crate) const TOGGLE_BTN: &str = "Btn_AdvancedPbr_Toggle";

pub(crate) fn set_advanced_pbr(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    pbr: Option<AdvancedPbr3D>,
    label: &str,
) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return false;
    }
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: label.into(),
                ops: vec![SceneOp::SetAdvancedPbr3D {
                    entity_bits: entity.to_bits(),
                    pbr: pbr.map(|v| Box::new(v.sanitized())),
                }],
            },
        )
        .is_some()
}

pub(crate) fn build(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    entity: Entity,
) {
    let pbr = app.world.get::<AdvancedPbr3D>(entity).copied();
    let open = !state.canvas_fields_folded.contains(FOLD_ID);
    component_header(
        tree,
        state,
        parent,
        FOLD_ID,
        Some((ic::SPARKLES, pk::PINK)),
        "Advanced PBR (Clearcoat / SSS / Anisotropy)",
        open,
        Some(("CompMenu_AdvancedPbr3D", ic::MORE_VERTICAL)),
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspAdvancedPbrBody");
    tree.add_child(parent, sec);

    let toggle_label = if pbr.is_some() {
        "Remove Advanced PBR"
    } else {
        "Add Advanced PBR"
    };
    let toggle_color = if pbr.is_some() { pk::MUTED } else { pk::TEXT };
    let toggle = kit::text_btn(
        tree,
        state,
        TOGGLE_BTN,
        None,
        toggle_label,
        false,
        22.0,
        true,
        false,
        toggle_color,
    );
    tree.add_child(sec, toggle);

    let Some(pbr) = pbr else {
        return;
    };
    slider_row(tree, state, sec, "Slider_AdvPbr_Clearcoat", "Clearcoat", pbr.clearcoat, 0.0, 1.0);
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_ClearcoatRoughness",
        "Clearcoat Roughness",
        pbr.clearcoat_roughness,
        0.04,
        1.0,
    );
    slider_row(tree, state, sec, "Slider_AdvPbr_Anisotropy", "Anisotropy", pbr.anisotropy, -1.0, 1.0);
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_AnisotropyRotation",
        "Anisotropy Rotation",
        pbr.anisotropy_rotation,
        0.0,
        TAU,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssStrength",
        "Subsurface Strength",
        pbr.subsurface_strength,
        0.0,
        1.0,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssWrap",
        "Subsurface Wrap",
        pbr.subsurface_wrap,
        0.0,
        1.0,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssThickness",
        "Subsurface Thickness",
        pbr.subsurface_thickness,
        0.05,
        10.0,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssColorR",
        "Subsurface R",
        pbr.subsurface_color[0],
        0.0,
        1.0,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssColorG",
        "Subsurface G",
        pbr.subsurface_color[1],
        0.0,
        1.0,
    );
    slider_row(
        tree, state,
        sec,
        "Slider_AdvPbr_SssColorB",
        "Subsurface B",
        pbr.subsurface_color[2],
        0.0,
        1.0,
    );
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD_ID {
        if !state.canvas_fields_folded.remove(FOLD_ID) {
            state.canvas_fields_folded.insert(FOLD_ID);
        }
        return true;
    }
    if name != TOGGLE_BTN {
        return false;
    }
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    if app.world.get::<AdvancedPbr3D>(entity).is_some() {
        set_advanced_pbr(state, app, entity, None, "Remove Advanced PBR");
    } else {
        set_advanced_pbr(
            state,
            app,
            entity,
            Some(AdvancedPbr3D::default()),
            "Add Advanced PBR",
        );
    }
    true
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("Slider_AdvPbr_") {
        return false;
    }
    if !t.is_finite() {
        return true;
    }
    let t = t.clamp(0.0, 1.0);
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    let Some(mut pbr) = app.world.get::<AdvancedPbr3D>(entity).copied() else {
        return false;
    };
    match name {
        "Slider_AdvPbr_Clearcoat" => pbr.clearcoat = t,
        "Slider_AdvPbr_ClearcoatRoughness" => pbr.clearcoat_roughness = 0.04 + t * 0.96,
        "Slider_AdvPbr_Anisotropy" => pbr.anisotropy = -1.0 + t * 2.0,
        "Slider_AdvPbr_AnisotropyRotation" => pbr.anisotropy_rotation = t * TAU,
        "Slider_AdvPbr_SssStrength" => pbr.subsurface_strength = t,
        "Slider_AdvPbr_SssWrap" => pbr.subsurface_wrap = t,
        "Slider_AdvPbr_SssThickness" => pbr.subsurface_thickness = 0.05 + t * 9.95,
        "Slider_AdvPbr_SssColorR" => pbr.subsurface_color[0] = t,
        "Slider_AdvPbr_SssColorG" => pbr.subsurface_color[1] = t,
        "Slider_AdvPbr_SssColorB" => pbr.subsurface_color[2] = t,
        _ => return false,
    }
    set_advanced_pbr(state, app, entity, Some(pbr), "Edit Advanced PBR");
    true
}
