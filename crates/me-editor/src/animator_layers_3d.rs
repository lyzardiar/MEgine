//! Layers list authoring UI for 3D entity `AnimatorController::layers_3d`.

use crate::{
    inspector_anim2d as doc,
    kit,
    state::{EditorState, FocusedInput},
    theme_ext::pk,
};
use me_anim::{AnimatorController, AnimatorLayer3D, AnimatorMask3D, AnimatorStateNode, LayerBlendMode3D};
use me_app::App;
use me_ecs::Entity;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const ADD: &str = "Anim3dLayerAdd";
const REMOVE: &str = "Anim3dLayerRemove_";
const UP: &str = "Anim3dLayerUp_";
const DOWN: &str = "Anim3dLayerDown_";
const BLEND: &str = "Anim3dLayerBlend_";
const WEIGHT_DEC: &str = "Anim3dLayerWeightDec_";
const WEIGHT_INC: &str = "Anim3dLayerWeightInc_";
const MASK_INVERT: &str = "Anim3dLayerMaskInvert_";
const WEIGHT_FIELD: &str = "Input_Anim3dLayerWeight_";
const MASK_FIELD: &str = "Input_Anim3dLayerMask_";

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, side: UiNodeId, ctrl: &AnimatorController, width: f32) {
    let editable = !state.is_playing
        && state.animator2d.active.is_none()
        && state.inspected_entity().is_some_and(|e| crate::inspector_actions::components::edit_lock(state, e).is_empty());
    let len = ctrl.layers_3d.len();
    for (i, layer) in ctrl.layers_3d.iter().enumerate() {
        let card = tree.spawn(
            format!("Anim3dLayerCard_{i}"),
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Column,
                width: Some(width),
                gap: 3.0,
                pad: Some([8.0, 6.0, 8.0, 6.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: pk::INPUT_BORDER,
                fill_color: pk::ZEBRA,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let mode_label = match layer.blend_mode {
            LayerBlendMode3D::Override => "Override",
            LayerBlendMode3D::Additive => "Additive",
        };
        let title = kit::text(
            tree,
            format!("Anim3dLayerTitle_{i}"),
            &format!("{}. {}  ({:.2})", i + 1, layer.name, layer.weight),
            11.0,
            pk::HI,
            FontKind::SansSemibold,
            Some((width - 16.0).max(0.0)),
        );
        let summary = kit::text(
            tree,
            format!("Anim3dLayerSummary_{i}"),
            &format!("{} states · {} tr · {mode_label}", layer.states.len(), layer.transitions.len()),
            9.5,
            pk::TEXT,
            FontKind::Mono,
            Some((width - 16.0).max(0.0)),
        );
        tree.add_child(card, title);
        tree.add_child(card, summary);

        if editable {
            let acts = kit::row(tree, format!("Anim3dLayerActs_{i}"), 20.0, 3.0, [0.0, 0.0]);
            if i > 0 { doc::button(tree, state, acts, &format!("{UP}{i}"), "↑", pk::TEXT); }
            if i + 1 < len { doc::button(tree, state, acts, &format!("{DOWN}{i}"), "↓", pk::TEXT); }
            doc::button(tree, state, acts, &format!("{BLEND}{i}"), mode_label, pk::INFO);
            let sel_col = if state.ssm3d.layer_index == Some(i) { pk::WARN } else { pk::TEXT };
            doc::button(tree, state, acts, &format!("AnimSSM3dLayer_{i}"), "SSM", sel_col);
            doc::button(tree, state, acts, &format!("{REMOVE}{i}"), "×", pk::ERR);
            tree.add_child(card, acts);

            let wrow = kit::row(tree, format!("Anim3dLayerWRow_{i}"), 22.0, 3.0, [0.0, 0.0]);
            doc::button(tree, state, wrow, &format!("{WEIGHT_DEC}{i}"), "-", pk::TEXT);
            doc::field(tree, state, wrow, &format!("{WEIGHT_FIELD}{i}"), (width - 66.0).max(40.0), &format!("{:.2}", layer.weight));
            doc::button(tree, state, wrow, &format!("{WEIGHT_INC}{i}"), "+", pk::TEXT);
            tree.add_child(card, wrow);

            let mask_text = layer.mask.as_ref().map(|m| m.roots.join(", ")).unwrap_or_default();
            let mask_lbl = kit::text(tree, format!("Anim3dLayerMaskLbl_{i}"), "Mask (joint paths, comma)", 9.5, pk::MUTED, FontKind::Sans, None);
            tree.add_child(card, mask_lbl);
            doc::field(tree, state, card, &format!("{MASK_FIELD}{i}"), (width - 16.0).max(40.0), &mask_text);
            let inv_label = if layer.mask.as_ref().is_some_and(|m| m.inverted) { "Mask: Inverted" } else { "Mask: Included" };
            doc::button(tree, state, card, &format!("{MASK_INVERT}{i}"), inv_label, pk::TEXT);
        }
        tree.add_child(side, card);
    }
    if editable {
        doc::button(tree, state, side, ADD, "+ Add 3D Layer", pk::PINK);
    }
}

fn editable_owner(state: &EditorState, app: &App) -> Option<Entity> {
    if state.is_playing || state.animator2d.active.is_some() { return None; }
    let owner = state.inspected_entity()?;
    if !crate::inspector_actions::components::edit_lock(state, owner).is_empty() { return None; }
    app.world.get::<AnimatorController>(owner)?;
    Some(owner)
}

fn edit(state: &mut EditorState, app: &mut App, label: &str, f: impl FnOnce(&mut AnimatorController) -> bool) -> bool {
    let Some(owner) = editable_owner(state, app) else { return false };
    let Some(mut next) = app.world.get::<AnimatorController>(owner).cloned() else { return false };
    if next.incompatible_3d_extension().is_some() {
        state.log("WARN", "3D layers cannot be added to a 2D subgraph or override controller.");
        return true;
    }
    if !f(&mut next) { return true; }
    crate::legacy_animation::set_controller(state, app, owner, Some(&next), label)
}

fn unique_layer_name(ctrl: &AnimatorController) -> String {
    (1..).map(|n| format!("Layer {n}"))
        .find(|name| ctrl.layers_3d.iter().all(|layer| &layer.name != name))
        .unwrap()
}

fn parse_index(name: &str, prefix: &str) -> Option<usize> {
    name.strip_prefix(prefix)?.parse::<usize>().ok()
}

pub(super) fn start_field_draft(state: &mut EditorState, field: &str, value: String) {
    state.numeric_field = Some(field.to_owned());
    state.numeric_draft = value;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.ime_preedit.clear();
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("Anim3dLayer") && !name.starts_with(WEIGHT_FIELD) && !name.starts_with(MASK_FIELD) {
        return false;
    }
    if state.animator2d.active.is_some() { return false; }
    if name == ADD {
        edit(state, app, "Add 3D Animator Layer", |ctrl| {
            let name = unique_layer_name(ctrl);
            ctrl.layers_3d.push(AnimatorLayer3D {
                name,
                weight: 1.0,
                blend_mode: LayerBlendMode3D::Override,
                mask: None,
                default_state: "Empty".into(),
                states: vec![AnimatorStateNode::empty("Empty".into(), [120.0, 92.0])],
                transitions: Vec::new(),
                sub_state_machine_3d: None,
            });
            true
        });
        return true;
    }
    if let Some(i) = parse_index(name, WEIGHT_FIELD) {
        if let Some(owner) = editable_owner(state, app)
            && let Some(layer) = app.world.get::<AnimatorController>(owner).and_then(|c| c.layers_3d.get(i))
        {
            start_field_draft(state, name, format!("{:.2}", layer.weight));
        }
        return true;
    }
    if let Some(i) = parse_index(name, MASK_FIELD) {
        if let Some(owner) = editable_owner(state, app)
            && let Some(layer) = app.world.get::<AnimatorController>(owner).and_then(|c| c.layers_3d.get(i))
        {
            let value = layer.mask.as_ref().map(|m| m.roots.join(", ")).unwrap_or_default();
            start_field_draft(state, name, value);
        }
        return true;
    }
    if let Some(i) = parse_index(name, REMOVE) {
        let mut removed = false;
        edit(state, app, "Remove 3D Animator Layer", |ctrl| {
            if i >= ctrl.layers_3d.len() { return false; }
            ctrl.layers_3d.remove(i);
            removed = true;
            true
        });
        if removed { state.ssm3d.on_layer_removed(i); }
        return true;
    }
    if let Some(i) = parse_index(name, UP) {
        let mut swapped = false;
        edit(state, app, "Reorder 3D Animator Layer", |ctrl| {
            if i == 0 || i >= ctrl.layers_3d.len() { return false; }
            ctrl.layers_3d.swap(i - 1, i);
            swapped = true;
            true
        });
        if swapped { state.ssm3d.on_layers_swapped(i - 1, i); }
        return true;
    }
    if let Some(i) = parse_index(name, DOWN) {
        let mut swapped = false;
        edit(state, app, "Reorder 3D Animator Layer", |ctrl| {
            if i + 1 >= ctrl.layers_3d.len() { return false; }
            ctrl.layers_3d.swap(i, i + 1);
            swapped = true;
            true
        });
        if swapped { state.ssm3d.on_layers_swapped(i, i + 1); }
        return true;
    }
    if let Some(i) = parse_index(name, BLEND) {
        edit(state, app, "Toggle 3D Layer Blend Mode", |ctrl| {
            let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
            layer.blend_mode = match layer.blend_mode {
                LayerBlendMode3D::Override => LayerBlendMode3D::Additive,
                LayerBlendMode3D::Additive => LayerBlendMode3D::Override,
            };
            true
        });
        return true;
    }
    if let Some(i) = parse_index(name, WEIGHT_DEC) {
        edit(state, app, "Adjust 3D Layer Weight", |ctrl| {
            let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
            layer.weight = ((layer.weight - 0.1).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            true
        });
        return true;
    }
    if let Some(i) = parse_index(name, WEIGHT_INC) {
        edit(state, app, "Adjust 3D Layer Weight", |ctrl| {
            let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
            layer.weight = ((layer.weight + 0.1).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            true
        });
        return true;
    }
    if let Some(i) = parse_index(name, MASK_INVERT) {
        edit(state, app, "Toggle 3D Layer Mask Inversion", |ctrl| {
            let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
            match &mut layer.mask {
                Some(mask) => mask.inverted = !mask.inverted,
                None => layer.mask = Some(AnimatorMask3D { roots: Vec::new(), inverted: true }),
            }
            true
        });
        return true;
    }
    false
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if let Some(i) = parse_index(field, WEIGHT_FIELD) {
        let parsed = state.numeric_draft.trim().parse::<f32>().ok().and_then(|v| AnimatorLayer3D::validate_weight(v).ok());
        match parsed {
            Some(weight) => {
                edit(state, app, "Edit 3D Layer Weight", |ctrl| {
                    let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
                    layer.weight = weight;
                    true
                });
            }
            None => state.log("WARN", "3D layer weight must be a finite number between 0 and 1."),
        }
        return true;
    }
    if let Some(i) = parse_index(field, MASK_FIELD) {
        let roots: Vec<String> = state.numeric_draft.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
        let draft_mask = (!roots.is_empty()).then_some(AnimatorMask3D { roots, inverted: false });
        if let Some(mask) = &draft_mask && let Err(err) = mask.validate() {
            state.log("WARN", format!("Invalid 3D layer mask: {err}"));
            return true;
        }
        edit(state, app, "Edit 3D Layer Mask", |ctrl| {
            let Some(layer) = ctrl.layers_3d.get_mut(i) else { return false };
            let inverted = layer.mask.as_ref().is_some_and(|m| m.inverted);
            layer.mask = draft_mask.map(|mut m| { m.inverted = inverted; m });
            true
        });
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_list_add_reorder_blend_weight_mask_remove_and_undo() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let entity = app.world.spawn(AnimatorController::idle()).id();
        state.select_entity(Some(entity), &app);

        assert!(command(ADD, &mut state, &mut app));
        assert!(command(ADD, &mut state, &mut app));
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.layers_3d.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), vec!["Layer 1", "Layer 2"]);

        // ReorderLayer 1 down -> [Layer 2, Layer 1]
        assert!(command("Anim3dLayerDown_0", &mut state, &mut app));
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].name, "Layer 2");

        // Toggle blend mode & edit weight
        assert!(command("Anim3dLayerBlend_0", &mut state, &mut app));
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].blend_mode, LayerBlendMode3D::Additive);
        assert!(command("Anim3dLayerWeightDec_0", &mut state, &mut app));
        assert!((app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].weight - 0.9).abs() < 1e-5);

        state.numeric_draft = "0.25".into();
        assert!(commit_field(&mut state, &mut app, "Input_Anim3dLayerWeight_0"));
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].weight, 0.25);
        state.numeric_draft = "2.5".into();
        assert!(commit_field(&mut state, &mut app, "Input_Anim3dLayerWeight_0"));
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].weight, 0.25);

        // Mask roots + invert + clear
        state.numeric_draft = "Root/Spine, LeftArm".into();
        assert!(commit_field(&mut state, &mut app, "Input_Anim3dLayerMask_0"));
        assert!(command("Anim3dLayerMaskInvert_0", &mut state, &mut app));
        assert_eq!(
            app.world.get::<AnimatorController>(entity).unwrap().layers_3d[0].mask,
            Some(AnimatorMask3D { roots: vec!["Root/Spine".into(), "LeftArm".into()], inverted: true }),
        );

        // UI tree includes base + layer cards and controls
        let mut tree = UiTree::default();
        let root = tree.spawn("Side", WidgetKind::Panel, UiStyle::default());
        build(&mut tree, &state, root, app.world.get::<AnimatorController>(entity).unwrap(), 220.0);
        assert!(tree.iter().any(|(_, n)| n.name == "Anim3dLayerCard_0"));
        assert!(tree.iter().any(|(_, n)| n.name == "Anim3dLayerCard_1"));
        assert!(tree.iter().any(|(_, n)| n.name == ADD));

        // Remove + Undo restores removed layer
        assert!(command("Anim3dLayerRemove_0", &mut state, &mut app));
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d.len(), 1);
        assert!(state.undo(&mut app).is_some());
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().layers_3d.len(), 2);
    }
}
