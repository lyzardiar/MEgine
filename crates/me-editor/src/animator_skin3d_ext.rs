//! Embedded glTF Motion binding in the existing Animator graph.

use crate::{inspector_skinned_3d as ui, kit, state::{EditorState, FocusPanel, OpenMenu}, theme_ext::pk, tool_state::{AnimatorSelection, AnimatorSidebarTab}};
use me_anim::{AnimatorController, AnimatorStateMachine, AnimatorStateNode};
use me_app::App;
use me_ecs::Entity;
use me_render::SkinnedMesh3D;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::{UiNodeId, UiStyle, UiTree};

pub(crate) mod authoring;

pub(crate) fn entity_controller(app: &App, entity: Entity) -> bool {
    app.world.get::<SkinnedMesh3D>(entity).is_some() && app.world.get::<AnimatorController>(entity).is_some()
}

pub(crate) fn motion<'a>(state: &EditorState, app: &'a App, entity: Entity) -> Option<&'a str> {
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return None };
    app.world.get::<AnimatorController>(entity)?.states.get(index).map(|state| state.motion.as_str())
}

pub(crate) fn set_motion(state: &mut EditorState, app: &mut App, entity: Entity, motion: String) {
    if state.is_playing || state.inspected_entity() != Some(entity) || state.locked_entities.contains(&entity.to_bits()) || !entity_controller(app, entity) || self::motion(state, app, entity).is_none_or(|old| old == motion) { return; }
    let AnimatorSelection::State(index) = state.tools.anim_selected else { return };
    let name = app.world.get::<AnimatorController>(entity).unwrap().states[index].name.clone();
    let ops = vec![SceneOp::SetAnimatorMotion3D { entity_bits: entity.to_bits(), state: name, motion }];
    state.commit_tx(app, TransactionBatch { label: "Set Animator glTF Motion".into(), ops });
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    if name != "Btn_AnimatorSkin3dSidebar" { return false; }
    state.focus_panel = FocusPanel::Animator;
    state.skin_ui.sidebar = !state.skin_ui.sidebar;
    crate::inspector_anim2d::blend::reset(state);
    state.tools.anim_sidebar = AnimatorSidebarTab::Parameters;
    true
}

pub(crate) fn sidebar_tabs(tree: &mut UiTree, state: &EditorState, bar: UiNodeId, compact: bool) {
    if compact {
        ui::button(tree, state, bar, "Btn_AnimatorSkin3dSidebar", "Params / State ▾", 106.0, state.skin_ui.sidebar, pk::TEXT);
        return;
    }
    for (id, label, tab) in [("AnimTab_Params", "Parameters", AnimatorSidebarTab::Parameters), ("AnimTab_Layers", "Layers", AnimatorSidebarTab::Layers)] {
        let active = state.tools.anim_sidebar == tab;
        let button = kit::text_btn(tree, state, id, None, label, false, 21.0, true, active, if active { pk::PINK } else { pk::MUTED });
        tree.add_child(bar, button);
    }
}

pub(crate) fn float_sidebar(tree: &mut UiTree, node: UiNodeId) {
    tree.set_style(node, UiStyle { absolute_pos: Some([0.0, 0.0]), popup: true, border_width: 1.0, border_color: pk::INPUT_BORDER, ..tree.get(node).unwrap().style });
}

pub(crate) fn motion_picker(tree: &mut UiTree, app: &App, state: &EditorState, side: UiNodeId, entity: Entity, node: &AnimatorStateNode, width: f32) {
    let missing = !node.motion.is_empty() && app.world.get::<AnimatorStateMachine>(entity).is_none_or(|sampler| !sampler.clips.contains_key(&node.motion));
    let caption = if node.blend_tree_3d.is_some() { "Fallback Motion (glTF Clip)" } else { "Motion (glTF Clip)" };
    ui::wrapped(tree, side, "AnimSel::motion", caption, width, pk::MUTED);
    let label = if missing { format!("⚠ Missing Clip '{}'", node.motion) } else { ui::label_for_clip(&node.motion).into() };
    let editable = crate::inspector_actions::components::edit_lock(state, entity).is_empty() && state.inspected_entities().len() == 1;
    let open = state.open_menu == OpenMenu::Skin3dPicker && state.skin_ui.picker.as_ref().is_some_and(|(anchor, _, _)| anchor == "Pick_AnimStateMotion3D");
    let picker = crate::insp_widgets::picker_field(tree, state, if editable { "Pick_AnimStateMotion3D" } else { "AnimSel::motionRead" }, None, &label, open);
    tree.set_style(picker, UiStyle { width: Some(width), height: Some(22.0), flex_grow: 0.0, border_color: if missing { pk::WARN } else { pk::INPUT_BORDER }, ..tree.get(picker).unwrap().style });
    tree.add_child(side, picker);
}

pub(crate) fn guard(tree: &mut UiTree, side: UiNodeId, width: f32) {
    let line = kit::hline(tree, "AnimatorSkin3dGuard::line");
    tree.add_child(side, line);
    ui::wrapped(tree, side, "AnimatorSkin3dGuard", "✓ Skinned Mode: Demo transform bob/spin suppressed", width, pk::OK);
}
