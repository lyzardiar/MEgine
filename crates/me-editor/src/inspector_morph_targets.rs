//! Inspector UI and TransactionLog actions for `MorphTargets3D` (Blend Shapes).

use crate::insp_widgets::{component_header, section_body, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_anim::MorphTargets3D;
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiTree};

pub(crate) const FOLD_ID: &str = "Fold_MorphTargets3D";
pub(crate) const RESET_BTN: &str = "Btn_MorphTargets_Reset";
pub(crate) const SLIDER_PREFIX: &str = "Slider_MorphWeight_";

/// Commits an updated `MorphTargets3D` component through the scene transaction log.
pub(crate) fn set_morph_targets(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    morph: Option<MorphTargets3D>,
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
                ops: vec![SceneOp::SetMorphTargets3D {
                    entity_bits: entity.to_bits(),
                    morph: morph.map(|m| Box::new(m.sanitized())),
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
    let Some(morph) = app.world.get::<MorphTargets3D>(entity) else {
        return;
    };
    let open = !state.canvas_fields_folded.contains(FOLD_ID);
    component_header(
        tree,
        state,
        parent,
        FOLD_ID,
        Some((ic::SPARKLES, pk::IC_ANIM)),
        "Blend Shapes",
        open,
        None,
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspMorphTargetsBody");
    tree.add_child(parent, sec);

    let count = morph.names.len().max(morph.weights.len());
    for i in 0..count {
        let name = morph
            .names
            .get(i)
            .filter(|n| !n.trim().is_empty())
            .map(String::as_str)
            .unwrap_or("Target");
        let weight = morph.weights.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let id = format!("{SLIDER_PREFIX}{i}");
        slider_row(tree, sec, &id, name, weight, 0.0, 1.0);
    }

    let reset = kit::text_btn(
        tree,
        state,
        RESET_BTN,
        None,
        "Reset Defaults",
        false,
        22.0,
        true,
        false,
        pk::TEXT,
    );
    tree.add_child(sec, reset);
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(idx_str) = id.strip_prefix(SLIDER_PREFIX) else {
        return false;
    };
    let Ok(idx) = idx_str.parse::<usize>() else {
        return false;
    };
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    let Some(mut morph) = app.world.get::<MorphTargets3D>(entity).cloned() else {
        return true;
    };
    let value = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    if morph.weights.len() <= idx {
        morph.weights.resize(idx + 1, 0.0);
    }
    if (morph.weights[idx] - value).abs() <= f32::EPSILON {
        return true;
    }
    morph.weights[idx] = value;
    set_morph_targets(state, app, entity, Some(morph), "Set Blend Shape Weight");
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD_ID {
        if !state.canvas_fields_folded.remove(FOLD_ID) {
            state.canvas_fields_folded.insert(FOLD_ID);
        }
        return true;
    }
    if name != RESET_BTN {
        return false;
    }
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    let Some(mut morph) = app.world.get::<MorphTargets3D>(entity).cloned() else {
        return true;
    };
    let count = morph.names.len().max(morph.weights.len());
    let mut reset_weights = Vec::with_capacity(count);
    for i in 0..count {
        reset_weights.push(morph.default_weights.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0));
    }
    morph.weights = reset_weights;
    set_morph_targets(state, app, entity, Some(morph), "Reset Blend Shapes");
    true
}
