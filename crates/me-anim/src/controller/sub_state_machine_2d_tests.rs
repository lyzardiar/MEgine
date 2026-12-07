use super::*;
use crate::ClipRef;
use crate::anim2d::{AnimatorClock2D, ClipTiming2D, FixedClock2D, WrapMode2D};

const FIXTURE: &str = include_str!("../../../../assets/animator-sub-state-machine-2d/Animations/SubStateMachine.controller.ron");

fn fixture() -> AnimatorController { ron::from_str(FIXTURE).unwrap() }

fn clock(controller: &mut AnimatorController) -> AnimatorClock2D { AnimatorClock2D::new(controller, FixedClock2D::DEFAULT_DT) }

fn timing(_: &ClipRef) -> Option<ClipTiming2D> { Some(ClipTiming2D { ticks_per_second: 60, duration_ticks: 4, wrap_mode: WrapMode2D::Once }) }

fn trigger(controller: &AnimatorController, name: &str) -> bool { controller.parameters.iter().any(|param| param.name == name && param.value == AnimatorParamValue::Trigger(true)) }

#[test]
fn ssm_legacy_migration_uses_author_order_and_can_preserve_id_watermark() {
    let mut ctrl: AnimatorController = ron::from_str(include_str!("../../../../assets/sprite-canvas-animation/Animations/Animation.controller.ron")).unwrap();
    assert!(ctrl.sub_state_machine_2d.is_none());
    assert!(!ron::to_string(&ctrl).unwrap().contains("sub_state_machine_2d"));
    let legacy = ctrl.clone();
    let id = ctrl.add_graph_group_2d("New Group".into(), [10.0, 20.0], 1).unwrap();
    let graph = ctrl.sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(id as usize, legacy.states.len() + legacy.transitions.len() + 1);
    let resolved = graph.resolve(&ctrl);
    let projection = graph.runtime_transitions(&resolved, &ctrl.states);
    for (old, new) in legacy.transitions.iter().zip(projection) {
        assert_eq!((&old.from_state, &old.to_state, old.blend_2d, &old.condition), (&new.from_state, &new.to_state, new.blend_2d, &new.condition));
    }
    let newer = graph.next_id;
    let mut ctrl = legacy;
    assert_ne!(ctrl.add_graph_group_2d("Replacement".into(), [10.0, 20.0], newer).unwrap(), id);
}

#[test]
fn ssm_uses_entry_and_any_state_scope_with_ordered_competition() {
    let mut authored = fixture();
    authored.parameters.push(super::super::AnimatorParam { name: "Global".into(), value: AnimatorParamValue::Trigger(false) });
    authored.parameters.push(super::super::AnimatorParam { name: "Local".into(), value: AnimatorParamValue::Trigger(false) });
    let graph = authored.sub_state_machine_2d.as_mut().unwrap();
    for (source, target, name) in [(GraphSource2D::AnyState(GraphScope2D::Root), GraphTarget2D::Leaf(5), "Global"),
        (GraphSource2D::AnyState(GraphScope2D::Group(6)), GraphTarget2D::Leaf(3), "Local")]
    {
        let id = graph.allocate().unwrap();
        graph.edges.push(GraphEdge2D { id, source, target, has_exit_time: false, exit_time: 0.0,
            condition: Some(ParamCondition { param: name.into(), op: ConditionOp::IfTrue, threshold: 1.0 }), blend_2d: Default::default() });
    }
    let mut ctrl = authored.clone();
    let mut playback = clock(&mut ctrl);
    for name in ["EnterA", "Global", "Local"] { ctrl.fire_trigger(name); }
    playback.step(&mut ctrl, 0.0, timing).unwrap();
    assert_eq!(ctrl.current_state, "Idle");
    assert!(trigger(&ctrl, "EnterA"));
    playback.step(&mut ctrl, 1.0, timing).unwrap();
    assert_eq!(ctrl.current_state, "A1");
    assert!(trigger(&ctrl, "Global") && trigger(&ctrl, "Local"));
    playback.step(&mut ctrl, 1.0, timing).unwrap();
    assert_eq!(ctrl.current_state, "Done");
    assert!(!trigger(&ctrl, "Global") && trigger(&ctrl, "Local"));

    let graph = authored.sub_state_machine_2d.as_mut().unwrap();
    graph.root_entry = Some(GraphEntry2D::GroupEntry(6));
    graph.edges.rotate_right(2);
    let mut playback = clock(&mut authored);
    assert_eq!(authored.current_state, "A1");
    assert_eq!(playback.sample(&authored, timing).unwrap().tick, Some(0.0));
    authored.fire_trigger("Local");
    playback.step(&mut authored, 1.0, timing).unwrap();
    assert_eq!(authored.current_state, "A2");
    authored.fire_trigger("Local");
    playback.step(&mut authored, 1.0, timing).unwrap();
    assert_eq!(authored.current_state, "A2");
    assert!(trigger(&authored, "Local"));

    authored.sub_state_machine_2d.as_mut().unwrap().root_entry = Some(GraphEntry2D::Leaf(1));
    let mut playback = clock(&mut authored);
    authored.fire_trigger("EnterA");
    authored.fire_trigger("Global");
    playback.step(&mut authored, 1.0, timing).unwrap();
    assert_eq!(authored.current_state, "Done");
    assert!(trigger(&authored, "EnterA"));
}

#[test]
fn ssm_invalid_edges_keep_trigger_latched_and_invalid_entry_is_empty() {
    let mut ctrl = fixture();
    let graph = ctrl.sub_state_machine_2d.as_mut().unwrap();
    graph.edges[0].target = GraphTarget2D::Leaf(999);
    graph.edges[1].id = graph.edges[2].id;
    graph.edges[3].target = GraphTarget2D::Leaf(3);
    let resolved = ctrl.sub_state_machine_2d.as_ref().unwrap().resolve(&ctrl);
    assert_eq!(resolved.issues.len(), 4);
    assert!(resolved.issues.iter().any(|issue| issue.id == Some(8) && issue.field == "edges[0].target"));
    let mut playback = clock(&mut ctrl);
    ctrl.fire_trigger("EnterA");
    assert!(!playback.step(&mut ctrl, 1.0, timing).unwrap().switched);
    assert!(trigger(&ctrl, "EnterA"));

    ctrl.sub_state_machine_2d.as_mut().unwrap().root_entry = Some(GraphEntry2D::Leaf(999));
    let mut playback = clock(&mut ctrl);
    ctrl.fire_trigger("EnterA");
    assert_eq!(playback.step(&mut ctrl, 1.0, timing).unwrap().tick, None);
    assert!(ctrl.current_state.is_empty() && trigger(&ctrl, "EnterA"));
}

#[test]
fn ssm_delete_defaults_and_group_recompute_routes_and_round_trip() {
    let original = fixture();
    let mut ctrl = original.clone();
    ctrl.remove_graph_node_2d(GraphEntry2D::Leaf(2)).unwrap();
    let graph = ctrl.sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.groups[0].default_leaf, Some(3));
    assert!(!graph.edges.iter().any(|edge| edge.id == 9));
    let mut playback = clock(&mut ctrl);
    ctrl.fire_trigger("EnterA");
    playback.step(&mut ctrl, 1.0, timing).unwrap();
    assert_eq!(ctrl.current_state, "A2");

    let mut ctrl = original.clone();
    ctrl.remove_graph_node_2d(GraphEntry2D::GroupEntry(7)).unwrap();
    let graph = ctrl.sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.edges.iter().map(|edge| edge.id).collect::<Vec<_>>(), [8, 9]);
    ctrl.remove_graph_node_2d(GraphEntry2D::Leaf(1)).unwrap();
    let graph = ctrl.sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.root_entry, Some(GraphEntry2D::Leaf(5)));
    assert_eq!(graph.next_id, 14);

    let restored: AnimatorController = ron::from_str(&ron::to_string(&original).unwrap()).unwrap();
    assert_eq!(restored.sub_state_machine_2d, original.sub_state_machine_2d);
    assert_eq!(restored.states, original.states);
}
