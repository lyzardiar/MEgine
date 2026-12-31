use super::*;
use me_anim::controller::{GraphEntry3D, GraphScope3D, GraphSource3D, GraphTarget3D};
use me_anim::{AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode, LayerBlendMode3D};
use me_app::App;
use me_ui::UiTree;

fn setup_3d_entity() -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut ctrl = AnimatorController::idle();
    ctrl.parameters.push(AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.0) });
    let entity = app.world.spawn(ctrl).id();
    state.select_entity(Some(entity), &app);
    (app, state, entity)
}

fn ctrl(app: &App, entity: Entity) -> &AnimatorController {
    app.world.get::<AnimatorController>(entity).unwrap()
}

#[test]
fn enable_ssm3d_and_undo_redo_restores_flat_controller() {
    let (mut app, mut state, entity) = setup_3d_entity();
    assert!(ctrl(&app, entity).sub_state_machine_3d.is_none());

    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    let ssm = ctrl(&app, entity).sub_state_machine_3d.as_ref().expect("ssm3d enabled");
    assert_eq!(ssm.leaves.len(), 1);
    assert_eq!(ssm.root_entry, Some(GraphEntry3D::Leaf(ssm.leaves[0].id)));

    // Undo restores flat controller
    assert!(state.undo(&mut app).is_some());
    assert!(ctrl(&app, entity).sub_state_machine_3d.is_none());

    // Redo re-enables SubStateMachine3D
    assert!(state.redo(&mut app).is_some());
    assert!(ctrl(&app, entity).sub_state_machine_3d.is_some());
}

#[test]
fn nested_groups_transitions_edge_edit_locate_and_per_layer_ssm() {
    let (mut app, mut state, entity) = setup_3d_entity();
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    let root_leaf_id = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves[0].id;

    // Create Group A at Root
    assert!(command("AnimSSM3dAddGroup", &mut state, &mut app));
    let group_a = state.ssm3d.selected_group.expect("Group A selected");

    // Drill into Group A and create nested Group B
    assert!(command(&format!("AnimSSM3dOpen_{group_a}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Group(group_a));
    assert!(command("AnimSSM3dAddGroup", &mut state, &mut app));
    let group_b = state.ssm3d.selected_group.expect("Group B selected");
    assert_ne!(group_a, group_b);

    // Drill into Group B and add a leaf state
    assert!(command(&format!("AnimSSM3dOpen_{group_b}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Group(group_b));
    assert!(command("AnimSSM3dAddLeaf", &mut state, &mut app));
    let leaf_b = ctrl(&app, entity)
        .sub_state_machine_3d.as_ref().unwrap()
        .leaves.iter().find(|l| l.scope == GraphScope3D::Group(group_b))
        .expect("leaf in Group B")
        .id;

    // Return to Root, add AnyState -> GroupEntry(Group A) transition
    assert!(command("AnimSSM3dScope_Root", &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
    assert!(command("AnimSSM3dBeginAny", &mut state, &mut app));
    assert!(command(&format!("AnimSSM3dGroup_{group_a}"), &mut state, &mut app));
    let any_edge_id = state.ssm3d.selected_edge.expect("AnyState -> GroupA edge selected");
    {
        let edge = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == any_edge_id).unwrap();
        assert_eq!(edge.source, GraphSource3D::AnyState(GraphScope3D::Root));
        assert_eq!(edge.target, GraphTarget3D::GroupEntry(group_a));
    }

    // Create Root leaf -> GroupEntry(Group A) and check Group A -> ViaExit back to Root leaf
    assert!(command(&format!("AnimSSM3dOpen_{group_a}"), &mut state, &mut app));
    assert!(command("AnimSSM3dAddLeaf", &mut state, &mut app));
    let leaf_a = ctrl(&app, entity)
        .sub_state_machine_3d.as_ref().unwrap()
        .leaves.iter().find(|l| l.scope == GraphScope3D::Group(group_a))
        .expect("leaf in Group A")
        .id;
    assert!(command(&format!("AnimSSM3dBeginLeaf_{leaf_a}"), &mut state, &mut app));
    assert!(command(&format!("AnimSSM3dExitToLeaf_{root_leaf_id}"), &mut state, &mut app));
    let exit_edge_id = state.ssm3d.selected_edge.expect("ViaExit edge selected");
    {
        let edge = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == exit_edge_id).unwrap();
        assert_eq!(edge.source, GraphSource3D::Leaf(leaf_a));
        assert_eq!(edge.target, GraphTarget3D::ViaExit(GraphEntry3D::Leaf(root_leaf_id)));
    }

    // Edit crossfade duration via commit_field & reject invalid negative duration
    state.numeric_draft = "0.45".into();
    assert!(commit_field(&mut state, &mut app, "Input_AnimSSM3dEdgeDur"));
    let dur = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == exit_edge_id).unwrap().duration;
    assert!((dur - 0.45).abs() < 1e-5);
    state.numeric_draft = "-1.0".into();
    assert!(commit_field(&mut state, &mut app, "Input_AnimSSM3dEdgeDur"));
    let dur_after_invalid = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == exit_edge_id).unwrap().duration;
    assert!((dur_after_invalid - 0.45).abs() < 1e-5);

    // Cycle condition on edge
    assert!(command("AnimSSM3dEdgeCondCycle", &mut state, &mut app));
    assert_eq!(
        ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == exit_edge_id).unwrap().condition.as_ref().map(|c| c.param.as_str()),
        Some("Speed"),
    );

    // Clicking Exit node box from inside Group B connects ViaExit to parent target (leaf_a)
    assert!(command(&format!("AnimSSM3dOpen_{group_b}"), &mut state, &mut app));
    assert!(command(&format!("AnimSSM3dBeginLeaf_{leaf_b}"), &mut state, &mut app));
    assert!(command("AnimNode_Exit::box", &mut state, &mut app));
    let exit_b_id = state.ssm3d.selected_edge.expect("ViaExit from Group B");
    assert_eq!(
        ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.iter().find(|e| e.id == exit_b_id).unwrap().target,
        GraphTarget3D::ViaExit(GraphEntry3D::Leaf(leaf_a)),
    );

    // Locate jumps scope to the group containing current_state
    let leaf_b_name = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves.iter().find(|l| l.id == leaf_b).unwrap().state.clone();
    app.world.get_mut::<AnimatorController>(entity).unwrap().current_state = leaf_b_name;
    assert!(command("AnimSSM3dScope_Root", &mut state, &mut app));
    assert!(command("AnimSSM3dLocate", &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Group(group_b));

    // Switch to layers_3d[0] and author an independent per-layer SubStateMachine3D
    let mut with_layer = ctrl(&app, entity).clone();
    with_layer.layers_3d.push(AnimatorLayer3D {
        name: "UpperBody".into(),
        weight: 1.0,
        blend_mode: LayerBlendMode3D::Override,
        mask: None,
        default_state: "Empty".into(),
        states: vec![AnimatorStateNode::empty("Empty".into(), [120.0, 92.0])],
        transitions: Vec::new(),
        sub_state_machine_3d: None,
    });
    assert!(crate::legacy_animation::set_controller(&mut state, &mut app, entity, Some(&with_layer), "Add Layer"));

    assert!(command("AnimSSM3dLayer_0", &mut state, &mut app));
    assert_eq!(state.ssm3d.layer_index, Some(0));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    assert!(command("AnimSSM3dAddGroup", &mut state, &mut app));
    assert!(ctrl(&app, entity).layers_3d[0].sub_state_machine_3d.as_ref().is_some_and(|g| g.groups.len() == 1));
    assert_eq!(ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().groups.len(), 2);

    // Switch back to Base Layer and verify UI tree contains breadcrumb & group card
    assert!(command("AnimSSM3dLayer_Base", &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
    let mut tree = UiTree::new();
    crate::animator_panel::build_animator_body(&mut tree, &app, &state, 820.0, 480.0);
    assert!(tree.iter().any(|(_, n)| n.name == "AnimSSM3dScope_Root"));
    assert!(tree.iter().any(|(_, n)| n.name == format!("AnimSSM3dGroup_{group_a}")));
    assert!(tree.iter().any(|(_, n)| n.name == format!("AnimSSM3dOpen_{group_a}")));
    assert!(tree.iter().any(|(_, n)| n.name == "AnimSSM3dLayer_Base"));
    assert!(tree.iter().any(|(_, n)| n.name == "AnimSSM3dLayer_0"));

    // Drill into Group A and verify nested breadcrumb & Group B card exist in UI tree
    assert!(command(&format!("AnimSSM3dOpen_{group_a}"), &mut state, &mut app));
    let mut nested_tree = UiTree::new();
    crate::animator_panel::build_animator_body(&mut nested_tree, &app, &state, 820.0, 480.0);
    assert!(nested_tree.iter().any(|(_, n)| n.name == format!("AnimSSM3dScope_{group_a}")));
    assert!(nested_tree.iter().any(|(_, n)| n.name == format!("AnimSSM3dGroup_{group_b}")));
}

#[test]
fn ssm3d_resets_on_entity_switch_layer_remove_and_clamps_stale_scope_after_undo() {
    let (mut app, mut state, entity) = setup_3d_entity();
    let other = app.world.spawn(AnimatorController::idle()).id();
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    assert!(command("AnimSSM3dAddGroup", &mut state, &mut app));
    let group_id = state.ssm3d.selected_group.expect("group selected");
    assert!(command(&format!("AnimSSM3dOpen_{group_id}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Group(group_id));

    // Stale scope clamping after Undo removes the group
    assert!(state.undo(&mut app).is_some());
    assert_eq!(state.ssm3d.scope, GraphScope3D::Group(group_id));
    assert!(command("AnimSSM3dAddLeaf", &mut state, &mut app));
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
    let added = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves.iter().find(|l| l.state == "State 1").unwrap();
    assert_eq!(added.scope, GraphScope3D::Root);

    // Layer removal resets ssm3d when removing the selected layer and decrements when removing an earlier layer
    assert!(crate::animator_layers_3d::command("Anim3dLayerAdd", &mut state, &mut app));
    assert!(crate::animator_layers_3d::command("Anim3dLayerAdd", &mut state, &mut app));
    assert!(command("AnimSSM3dLayer_1", &mut state, &mut app));
    assert_eq!(state.ssm3d.layer_index, Some(1));
    assert!(crate::animator_layers_3d::command("Anim3dLayerRemove_0", &mut state, &mut app));
    assert_eq!(state.ssm3d.layer_index, Some(0));
    assert!(crate::animator_layers_3d::command("Anim3dLayerRemove_0", &mut state, &mut app));
    assert_eq!(state.ssm3d.layer_index, None);

    // Switching entity resets ssm3d
    assert!(crate::animator_layers_3d::command("Anim3dLayerAdd", &mut state, &mut app));
    assert!(command("AnimSSM3dLayer_0", &mut state, &mut app));
    assert_eq!(state.ssm3d.layer_index, Some(0));
    state.select_entity(Some(other), &app);
    assert_eq!(state.ssm3d.layer_index, None);
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
    assert_eq!(state.ssm3d.selected_group, None);
    assert_eq!(state.ssm3d.selected_edge, None);
    assert_eq!(state.ssm3d.pending_source, None);
}

#[test]
fn toolbar_buttons_target_active_ssm3d_layer_and_never_corrupt_base_or_flat_transitions() {
    let (mut app, mut state, entity) = setup_3d_entity();
    assert!(crate::animator_layers_3d::command("Anim3dLayerAdd", &mut state, &mut app));
    assert!(command("AnimSSM3dLayer_0", &mut state, &mut app));

    // Flat non-Base layer must ignore toolbar state buttons instead of mutating Base Layer.
    let base_before = ctrl(&app, entity).states.len();
    let base_default_before = ctrl(&app, entity).default_state.clone();
    state.tools.anim_selected = AnimatorSelection::State(0);
    assert!(crate::tool_actions::handle_tool_command("AnimAddStateBtn", &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("AnimSetDefaultBtn", &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("AnimDelStateBtn", &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("AnimBeginTransBtn", &mut state, &mut app));
    assert_eq!(ctrl(&app, entity).states.len(), base_before);
    assert_eq!(ctrl(&app, entity).default_state, base_default_before);
    assert_eq!(state.tools.anim_pending_src, None);

    // Enable SSM3D on layers_3d[0] and verify toolbar buttons mutate only layers_3d[0].
    state.tools.anim_selected = AnimatorSelection::State(0);
    state.tools.anim_pending_src = Some("Empty".into());
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    assert_eq!(state.tools.anim_selected, AnimatorSelection::None);
    assert_eq!(state.tools.anim_pending_src, None);

    assert!(crate::tool_actions::handle_tool_command("AnimAddStateBtn", &mut state, &mut app));
    assert_eq!(ctrl(&app, entity).states.len(), base_before);
    assert_eq!(ctrl(&app, entity).layers_3d[0].states.len(), 2);
    let new_state_name = ctrl(&app, entity).layers_3d[0].states[1].name.clone();

    state.tools.anim_selected = AnimatorSelection::State(1);
    assert!(crate::tool_actions::handle_tool_command("AnimSetDefaultBtn", &mut state, &mut app));
    assert_eq!(ctrl(&app, entity).default_state, base_default_before);
    assert_eq!(ctrl(&app, entity).layers_3d[0].default_state, new_state_name);

    // Set default back to index 0, then delete index 1 via AnimDelStateBtn.
    state.tools.anim_selected = AnimatorSelection::State(0);
    assert!(crate::tool_actions::handle_tool_command("AnimSetDefaultBtn", &mut state, &mut app));
    state.tools.anim_selected = AnimatorSelection::State(1);
    assert!(crate::tool_actions::handle_tool_command("AnimDelStateBtn", &mut state, &mut app));
    assert_eq!(ctrl(&app, entity).layers_3d[0].states.len(), 1);
    assert_eq!(ctrl(&app, entity).states.len(), base_before);
    assert_eq!(state.tools.anim_selected, AnimatorSelection::None);

    // Switching back to Base clears any lingering flat selection / pending link.
    state.tools.anim_selected = AnimatorSelection::State(0);
    state.tools.anim_pending_src = Some("Empty".into());
    assert!(command("AnimSSM3dLayer_Base", &mut state, &mut app));
    assert_eq!(state.tools.anim_selected, AnimatorSelection::None);
    assert_eq!(state.tools.anim_pending_src, None);

    // Base Layer SSM3D: AnimBeginTransBtn routes into ssm3d.pending_source (not anim_pending_src).
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    assert!(command("AnimSSM3dAddLeaf", &mut state, &mut app));
    let (src_id, dst_id) = {
        let leaves = &ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves;
        (leaves[0].id, leaves[1].id)
    };
    assert!(command(&format!("AnimSSM3dLeaf_{src_id}"), &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("AnimBeginTransBtn", &mut state, &mut app));
    assert_eq!(state.ssm3d.pending_source, Some(GraphSource3D::Leaf(src_id)));
    assert_eq!(state.tools.anim_pending_src, None);

    // Completing the link on target leaf creates the edge and clears pending_source.
    assert!(command(&format!("AnimSSM3dLeaf_{dst_id}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.pending_source, None);
    let edge_id = state.ssm3d.selected_edge.expect("edge created");
    assert_eq!(ctrl(&app, entity).transitions.len(), 1);

    // AnimDelStateBtn with AnimatorSelection::Transition(_) must NOT mutate flat ctrl.transitions.
    state.tools.anim_selected = AnimatorSelection::Transition(0);
    assert!(crate::tool_actions::handle_tool_command("AnimDelStateBtn", &mut state, &mut app));
    assert_eq!(ctrl(&app, entity).transitions.len(), 1);
    assert_eq!(ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().edges.len(), 1);

    // Deleting the linked leaf clears pending_source, selected_edge, and anim_selected.
    state.ssm3d.pending_source = Some(GraphSource3D::Leaf(dst_id));
    state.ssm3d.selected_edge = Some(edge_id);
    state.tools.anim_selected = AnimatorSelection::State(1);
    assert!(command(&format!("AnimSSM3dDelLeaf_{dst_id}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.pending_source, None);
    assert_eq!(state.ssm3d.selected_edge, None);
    assert_eq!(state.tools.anim_selected, AnimatorSelection::None);
}

#[test]
fn deleting_group_clears_pending_source_for_nested_nodes_and_edges() {
    let (mut app, mut state, entity) = setup_3d_entity();
    assert!(command("AnimSSM3dEnable", &mut state, &mut app));
    assert!(command("AnimSSM3dAddGroup", &mut state, &mut app));
    let gid = state.ssm3d.selected_group.expect("group id");
    assert!(command(&format!("AnimSSM3dOpen_{gid}"), &mut state, &mut app));
    assert!(command("AnimSSM3dAddLeaf", &mut state, &mut app));
    let child_leaf = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves.iter().find(|l| l.scope == GraphScope3D::Group(gid)).unwrap().id;
    let root_leaf = ctrl(&app, entity).sub_state_machine_3d.as_ref().unwrap().leaves.iter().find(|l| l.scope == GraphScope3D::Root).unwrap().id;
    assert!(command(&format!("AnimSSM3dBeginLeaf_{child_leaf}"), &mut state, &mut app));
    assert!(command(&format!("AnimSSM3dExitToLeaf_{root_leaf}"), &mut state, &mut app));
    let edge_id = state.ssm3d.selected_edge.expect("exit edge");

    state.ssm3d.pending_source = Some(GraphSource3D::Leaf(child_leaf));
    state.ssm3d.selected_edge = Some(edge_id);
    state.ssm3d.selected_group = Some(gid);
    assert!(command(&format!("AnimSSM3dDelGroup_{gid}"), &mut state, &mut app));
    assert_eq!(state.ssm3d.pending_source, None);
    assert_eq!(state.ssm3d.selected_edge, None);
    assert_eq!(state.ssm3d.selected_group, None);
    assert_eq!(state.ssm3d.scope, GraphScope3D::Root);
}
