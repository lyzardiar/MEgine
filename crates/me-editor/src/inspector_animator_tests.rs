use super::*;
use me_anim::{AnimatorController, AnimatorParamValue as Param};
use crate::tool_state::AnimatorSelection;

fn actor(width: f32) -> Probe {
    let mut p = Probe::empty(width);
    p.app.world.entity_mut(p.entity).insert(AnimatorController::default());
    p.state.select_entity(Some(p.entity), &p.app);
    p
}

impl Probe {
    fn ctrl(&self) -> &AnimatorController { self.app.world.get(self.entity).unwrap() }

    fn graph_click(&mut self, name: &str) {
        let tree = self.tree();
        self.click_point(&tree, center(rect(&tree, name)), name);
    }
}

#[test]
fn animator_multi_reset_uses_neutral_idle_and_restores_each_graph() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Actor"));
    let first = AnimatorController::default_locomotion();
    let mut second = first.clone();
    second.controller_name = "Second Graph".into();
    p.app.world.entity_mut(a).insert(first.clone());
    p.app.world.entity_mut(b).insert(second.clone());
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
    let before = p.history().0;
    p.menu("CompMenu_Animator", "CompCtx_Reset");
    for entity in [a, b] { assert_eq!(p.app.world.get::<AnimatorController>(entity), Some(&AnimatorController::idle())); }
    assert_eq!(p.history(), (before + 1, 0));
    p.undo();
    assert_eq!(p.app.world.get::<AnimatorController>(a), Some(&first));
    assert_eq!(p.app.world.get::<AnimatorController>(b), Some(&second));
}

#[test]
fn animator_controller_creation_and_reset_use_neutral_idle() {
    let mut p = Probe::empty(320.0);
    let create = |p: &mut Probe, id: &str| {
        let mut tree = UiTree::new();
        let root = crate::animator_panel::build_animator_body(&mut tree, &p.app, &p.state, 520.0, 300.0);
        tree.set_root(root);
        tree.compute_layout(520.0, 300.0);
        p.click_point(&tree, center(rect(&tree, id)), id);
    };
    let history = p.history();
    for (playing, locked) in [(true, false), (false, true)] {
        p.state.is_playing = playing;
        if locked { p.state.locked_entities.insert(p.entity.to_bits()); }
        for id in ["AddComp_Animator", "AddComp_AnimatorExample"] { p.command(id); }
        assert_eq!(p.history(), history);
        assert!(p.app.world.get::<AnimatorController>(p.entity).is_none());
        p.state.locked_entities.remove(&p.entity.to_bits());
    }

    create(&mut p, "AddComp_AnimatorExample");
    let sample = AnimatorController::default_locomotion();
    assert_eq!(p.ctrl(), &sample);
    p.menu("CompMenu_Animator", "CompCtx_Reset");
    assert_eq!(p.ctrl(), &AnimatorController::idle());
    p.undo();
    assert_eq!(p.ctrl(), &sample);
    p.undo();
    assert!(p.app.world.get::<AnimatorController>(p.entity).is_none());

    create(&mut p, "AddComp_Animator");
    assert_eq!(p.ctrl(), &AnimatorController::idle());
    assert_eq!(p.ctrl().states.len(), 1);
    assert_eq!(p.ctrl().default_state, "Idle");
    assert!(p.ctrl().parameters.is_empty() && p.ctrl().transitions.is_empty());
    p.click("CtrlOpenGraph");
    p.graph_click("AnimAddStateBtn");
    let added = p.ctrl().states.last().unwrap();
    assert!(added.motion.is_empty() && added.motion_2d.is_none());
    assert_eq!((added.bob_amp, added.spin_deg), (0.0, 0.0));
    let mut controller = p.ctrl().clone();
    controller.current_state.clone_from(&added.name);
    let pose = *p.app.world.get::<LocalTransform>(p.entity).unwrap();
    let mut advanced = pose;
    controller.advance(0.25, Some(&mut advanced));
    assert_eq!(advanced, pose);
    p.undo();
    assert_eq!(p.ctrl(), &AnimatorController::idle());
    p.undo();
    assert!(p.app.world.get::<AnimatorController>(p.entity).is_none());
}

#[test]
fn parameter_types_precision_and_keyboard_at_all_widths() {
    for w in [200.0, 320.0, 440.0] {
        let mut p = actor(w);
        let before = p.ctrl().clone();
        let h = p.history().0;
        let tree = p.tree();
        for id in ["AnimatorPickBtn::lbl", "AnimDefaultRow::v", "AnimStateRow::v", "CtrlIntRow_3::lbl", "CtrlBool_1_Row::lbl"] { label_fits(&tree, id); }
        p.click("Slider_CtrlFloat_0_Val");
        p.replace_number("1.25e-1");
        p.tap(KeyCode::Tab);
        assert_eq!(p.ctrl().parameters[0].value, Param::Float(0.125));
        assert_eq!(p.ctrl().current_state, "Walk");
        assert_eq!(p.state.numeric_field.as_deref(), Some("CtrlInt_3_Val"));
        for invalid in ["1.5", "1e3", "2147483648", "-2147483649"] {
            p.replace_number(invalid);
            p.tap(KeyCode::Enter);
            p.tap(KeyCode::Tab);
            assert_eq!(node(&p.tree(), "Scrub_CtrlInt_3_Val").style.border_color, pk::ERR);
            assert_eq!(p.ctrl().parameters[3].value, Param::Int(0));
            assert_eq!(p.history().0, h + 1);
        }
        for value in [i32::MAX, -16777217, i32::MIN] {
            p.replace_number(&value.to_string());
            p.tap(KeyCode::Enter);
            assert_eq!(p.ctrl().parameters[3].value, Param::Int(value));
            label_fits(&p.tree(), "Scrub_CtrlInt_3_Val::v");
            p.click("Scrub_CtrlInt_3_Val");
            assert_eq!(p.state.numeric_draft, value.to_string());
        }
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Slider_CtrlFloat_0_Val"));
        p.tap(KeyCode::Escape);
        p.click("CtrlBool_1");
        assert_eq!(p.ctrl().current_state, "Run");
        p.click("CtrlTrig_2");
        assert_eq!(p.ctrl().current_state, "Jump");
        assert_eq!(p.ctrl().parameters[2].value, Param::Trigger(false));
        assert_eq!(p.history(), (h + 6, 0));
        let mut edited = p.ctrl().clone();
        for _ in 0..6 { p.undo(); }
        assert_eq!(p.ctrl(), &before);
        for _ in 0..6 { p.redo(); }
        assert_eq!(p.ctrl(), &edited);
        p.save_reload("Edit Target");
        crate::inspector_components::animator::reset_playhead(&mut edited);
        assert_eq!(p.ctrl(), &edited);
    }
}

#[test]
fn graph_and_inspector_scrubs_preview_from_original_and_restore_on_cancel() {
    let mut p = actor(320.0);
    p.app.world.get_mut::<AnimatorController>(p.entity).unwrap().set_bool("IsRunning", true);
    let before = p.ctrl().clone();
    p.click("CtrlOpenGraph");
    assert_eq!(p.state.focus_panel, FocusPanel::Animator);
    assert_eq!(p.state.tools.anim_selected, AnimatorSelection::State(0));
    let h = p.history().0;
    for slider in ["Slider_CtrlFloat_0", "Slider_AnimParam_0"] {
        let start = p.press(slider);
        p.drag(start, 20.0);
        p.drag(start, 30.0);
        let draft = crate::inspector_anim2d::controller(&p.state, &p.app).unwrap();
        assert_eq!(draft.current_state, "Walk");
        if slider == "Slider_AnimParam_0" { assert_eq!(p.ctrl(), &before); }
        assert_eq!(p.history().0, h);
        p.tap(KeyCode::Escape);
        p.release();
        assert_eq!(p.ctrl(), &before);
        let start = p.press(slider);
        p.drag(start, 50.0);
        p.drag(start, 40.0);
        p.release();
        assert_eq!(p.ctrl().current_state, "Walk");
        assert_eq!(p.history(), (h + 1, 0));
        p.undo();
        assert_eq!(p.ctrl(), &before);
    }
    let start = p.press("AnimState_0");
    p.drag(start, 12.0);
    p.drag(start, 42.0);
    let draft = crate::inspector_anim2d::controller(&p.state, &p.app).unwrap();
    assert_eq!(draft.states[0].position[0], before.states[0].position[0] + 42.0);
    assert_eq!(p.ctrl(), &before);
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    p.release();
    assert_eq!(p.ctrl(), &before);
    let start = p.press("AnimState_0");
    p.drag(start, 33.0);
    p.drag(start, 45.0);
    p.release();
    assert_eq!(p.history(), (h + 1, 0));
    assert_eq!(p.ctrl().states[0].position[0], before.states[0].position[0] + 45.0);
    p.undo();
    assert_eq!(p.ctrl(), &before);
    let other = p.object("Other");
    p.app.world.entity_mut(other).insert(before.clone());
    let start = p.press("AnimState_0");
    p.state.select_entity(Some(other), &p.app);
    p.drag(start, 60.0);
    p.release();
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&before));
    p.state.select_entity(Some(p.entity), &p.app);
    p.graph_click("AnimAddParam_Int");
    assert_eq!(p.ctrl().parameters.last().unwrap().value, Param::Int(0));
    p.undo();
    assert_eq!(p.ctrl(), &before);
}

#[test]
fn graph_commands_repair_active_state_and_reindex_blends() {
    let mut p = actor(320.0);
    let mut ctrl = p.app.world.get_mut::<AnimatorController>(p.entity).unwrap();
    ctrl.current_state = "Run".into();
    ctrl.active_transition = Some((2, 0.25));
    ctrl.state_time = 0.5;
    ctrl.normalized_time = 0.4;
    let before = ctrl.clone();
    p.click("CtrlOpenGraph");
    assert_eq!(p.state.tools.anim_selected, AnimatorSelection::State(2));
    p.graph_click("AnimSetDefaultBtn");
    assert_eq!(p.ctrl().default_state, "Run");
    assert_eq!((p.ctrl().state_time, p.ctrl().normalized_time, p.ctrl().active_transition), (0.0, 0.0, None));
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimTrans_0");
    let start = p.press("Slider_AnimTransDur");
    p.drag(start, 16.0);
    p.tap(KeyCode::Delete);
    assert_eq!(p.state.tools.anim_selected, AnimatorSelection::Transition(0));
    p.drag(start, 32.0);
    assert_eq!(p.ctrl(), &before);
    let duration = crate::inspector_anim2d::controller(&p.state, &p.app).unwrap().transitions[0].duration;
    assert_ne!(duration, before.transitions[0].duration);
    p.release();
    assert_eq!(p.ctrl().transitions[0].duration, duration);
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimTrans_0");
    p.tap(KeyCode::Delete);
    assert_eq!(p.ctrl().active_transition, Some((1, 0.25)));
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimState_2");
    p.graph_click("AnimDelStateBtn");
    assert_eq!(p.ctrl().current_state, "Idle");
    assert_eq!(p.ctrl().active_transition, None);
    assert_eq!(p.ctrl().state_time, 0.0);
    assert!(p.ctrl().transitions.iter().all(|t| t.to_state != "Run" && t.from_state != "Run"));
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimAddStateBtn");
    p.command("AnimState_2");
    p.command("AnimDelStateBtn");
    p.command("AnimAddStateBtn");
    assert_eq!(p.ctrl().states.iter().filter(|s| s.name == "State_5").count(), 1);
    assert!(p.ctrl().states.last().unwrap().motion.is_empty());
}

#[test]
fn collapsed_entity_graph_exposes_sidebar_and_transport() {
    let mut p = actor(320.0);
    p.click("CtrlOpenGraph");
    for width in [200.0, 320.0, 440.0] {
        p.state.skin_ui.sidebar = true;
        let mut tree = UiTree::new();
        let root = crate::animator_panel::build_animator_body(&mut tree, &p.app, &p.state, width, 300.0);
        tree.set_root(root);
        tree.compute_layout(width, 300.0);
        crate::inspector_anim2d::blend::layout(&mut tree, &p.state);
        assert!(p.state.animator2d.blend.scroll_max.get() > 0.0);
        for id in ["Btn_AnimatorSkin3dSidebar", "AnimSaveAssetBtn", "AnimAddStateBtn", "AnimResetViewBtn", "AnimLiveLinkBtn",
            "AnimAddParam_Float", "AnimAddParam_Bool", "AnimAddParam_Int", "AnimAddParam_Trig", "Input_AnimGraphName_0", "AnimGraphRemove_0", "Input_AnimGraphValue_0"] {
            let r = rect(&tree, id);
            assert!(r.width >= 18.0 && r.x >= 0.0 && r.x + r.width <= width + 0.5, "{width} {id} {r:?}");
            let [x, y] = center(r);
            assert_eq!(hover_name(&tree, x, y), id, "{width} {id}");
        }
        for id in ["Input_AnimGraphValue_3", "Input_AnimGraphStateName", "Input_AnimGraphSpeed", "Input_AnimGraphDuration", "AnimDelStateBtn"] {
            crate::inspector_anim2d::blend::set_focus(&mut p.state, id);
            if crate::inspector_anim2d::blend::layout(&mut tree, &p.state) { tree.compute_layout(width, 300.0); }
            let r = rect(&tree, id);
            assert!(r.width >= 50.0 && r.x >= 0.0 && r.x + r.width <= width + 0.5, "{width} {id} {r:?}");
            let [x, y] = center(r);
            assert_eq!(hover_name(&tree, x, y), id, "{width} {id} {r:?}");
        }
        p.state.animator2d.blend.scroll.set(0.0);
    }
}

#[test]
fn locked_graph_invalid_commands_and_play_changes_do_not_pollute_history() {
    let mut p = actor(320.0);
    let other = p.object("Other");
    p.app.world.entity_mut(other).insert(AnimatorController::default());
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    p.click("CtrlOpenGraph");
    let before = p.ctrl().clone();
    let h = p.history();
    p.command("AnimParamTrig_0");
    p.command("CtrlTrig_1");
    p.command("CtrlBool_0");
    p.command("AnimParamInc_99");
    assert_eq!(p.ctrl(), &before);
    assert_eq!(p.history(), h);
    p.state.locked_entities.insert(p.entity.to_bits());
    for id in ["AnimParamToggle_1", "AnimAddStateBtn", "AnimStateLoopToggle", "CtrlTrig_2", "CtrlBool_1", "AnimDelStateBtn"] { p.command(id); }
    assert_eq!(p.history(), h);
    assert_eq!(p.ctrl(), &before);
    p.state.locked_entities.clear();
    p.graph_click("AnimParamInc_3");
    assert_eq!(p.ctrl().parameters[3].value, Param::Int(1));
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&before));
    p.undo();
    p.state.scene_dirty = false;
    p.state.is_playing = true;
    let h = p.history();
    p.click("CtrlTrig_2");
    assert_eq!(p.ctrl().parameters[2].value, Param::Trigger(true));
    assert_eq!(p.ctrl().current_state, "Idle");
    assert!(!p.state.scene_dirty);
    assert_eq!(p.history(), h);
}

impl Probe {
    fn graph_text(&mut self, id: &str, value: &str) {
        self.graph_click(id);
        assert_eq!(self.state.numeric_field.as_deref(), Some(id));
        self.input.handle_ime_commit(value, &mut self.state);
        self.tap(KeyCode::Enter);
    }

    fn graph_pick(&mut self, anchor: &str, choice: &str) {
        self.graph_click(anchor);
        assert_eq!(self.state.canvas_picker.as_deref(), Some(anchor));
        self.graph_click(choice);
        assert_eq!(self.state.open_menu, OpenMenu::None);
    }
}

#[test]
fn transition_inputs_roundtrip_and_apply_the_authored_rule() {
    use me_anim::{ConditionOp, ParamCondition};
    let mut p = actor(320.0);
    let before = p.ctrl().clone();
    let h = p.history().0;
    p.click("CtrlOpenGraph");
    p.command("AnimTrans_0");
    p.tree();
    p.tap(KeyCode::Tab);
    assert_eq!(p.state.animator2d.blend.focus(), Some("Input_AnimGraphBlend"));
    p.tap(KeyCode::Enter);
    p.replace_number("0");
    p.tap(KeyCode::Tab);
    assert_eq!(p.ctrl().transitions[0].duration, 0.0);
    assert_eq!(p.state.animator2d.blend.focus(), Some("AnimGraphParameter"));
    p.tap(KeyCode::Enter);
    p.tap(KeyCode::ArrowUp);
    assert!(crate::inspector_anim2d::blend::picker_focused(&p.state, "AnimGraphBind_3"));
    p.tap(KeyCode::Enter);
    assert_eq!(p.ctrl().transitions[0].condition.as_ref().unwrap().param, "ComboStep");
    p.graph_pick("AnimGraphOperation", "AnimGraphOp_2");
    for invalid in ["1.5", "16777217", "2147483648"] {
        p.graph_text("Input_AnimGraphThreshold", invalid);
        assert!(p.state.animator2d.blend.issue().is_some());
        assert_eq!(p.history().0, h + 3);
        p.tap(KeyCode::Escape);
        assert_eq!(p.state.animator2d.blend.issue(), None);
    }
    p.graph_text("Input_AnimGraphThreshold", "-9");
    p.graph_click("AnimTransExitToggle");
    p.graph_text("Input_AnimGraphExit", "2.5");
    let edge = &p.ctrl().transitions[0];
    assert_eq!(edge.condition, Some(ParamCondition { param: "ComboStep".into(), op: ConditionOp::Equals, threshold: -9.0 }));
    assert!(edge.has_exit_time);
    assert_eq!(edge.exit_time, 2.5);
    let edited = p.ctrl().clone();
    let mut live = edited.clone();
    live.parameters[3].value = Param::Int(-9);
    assert_eq!(live.advance(live.states[0].duration * 2.0, None), None);
    assert_eq!(live.advance(live.states[0].duration * 0.5, None), Some(("Walk".into(), 0.0)));
    assert_eq!(p.history().0, h + 6);
    for _ in 0..6 { p.undo(); }
    assert_eq!(p.ctrl(), &before);
    for _ in 0..6 { p.redo(); }
    assert_eq!(p.ctrl(), &edited);
    p.save_reload("Edit Target");
    assert_eq!(p.ctrl(), &edited);
}

#[test]
fn transition_types_guard_invalid_exits_and_cancel_stale_input() {
    use me_anim::ConditionOp;
    let mut p = actor(200.0);
    p.click("CtrlOpenGraph");
    p.command("AnimTrans_0");
    p.graph_text("Input_AnimGraphThreshold", "-7.8125e-3");
    assert_eq!(p.ctrl().transitions[0].condition.as_ref().unwrap().threshold, -0.0078125);
    p.graph_pick("AnimGraphParameter", "AnimGraphBind_1");
    p.graph_pick("AnimGraphOperation", "AnimGraphOp_1");
    assert_eq!(p.ctrl().transitions[0].condition.as_ref().unwrap().op, ConditionOp::IfFalse);
    assert!(!p.tree().iter().any(|(_, n)| n.name == "Input_AnimGraphThreshold"));
    p.graph_pick("AnimGraphParameter", "AnimGraphBind_2");
    assert_eq!(p.ctrl().transitions[0].condition.as_ref().unwrap().op, ConditionOp::IfTrue);
    p.graph_pick("AnimGraphParameter", "AnimGraphClear");
    assert!(p.ctrl().transitions[0].condition.is_none() && p.ctrl().transitions[0].has_exit_time);
    let h = p.history();
    p.graph_click("AnimTransExitToggle");
    assert!(p.ctrl().transitions[0].has_exit_time);
    assert!(p.state.animator2d.blend.issue().is_some());
    p.graph_pick("AnimGraphParameter", "AnimGraphBind_0");
    assert!(p.state.animator2d.blend.issue().is_none());
    for (id, value) in [("Input_AnimGraphExit", "-0.125"), ("Input_AnimGraphBlend", "NaN"), ("Input_AnimGraphThreshold", "1e40")] {
        p.graph_text(id, value);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some(id));
        assert!(p.state.animator2d.blend.issue().is_some());
        p.tap(KeyCode::Escape);
    }
    assert_eq!(p.history().0, h.0 + 1);
    let saved = p.ctrl().clone();
    let other = p.object("Other");
    p.app.world.entity_mut(other).insert(saved.clone());
    p.graph_click("Input_AnimGraphBlend");
    p.replace_number("9");
    p.command("AnimTrans_1");
    assert!(p.state.numeric_field.is_none());
    p.graph_click("AnimGraphParameter");
    p.tap(KeyCode::Escape);
    p.command("AnimGraphBind_3");
    assert_eq!(p.ctrl(), &saved);
    p.graph_click("AnimGraphParameter");
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    p.command("AnimGraphBind_3");
    assert_eq!(p.ctrl(), &saved);
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&saved));
}

#[test]
fn parallel_transitions_are_individually_clickable_with_long_names() {
    let mut p = actor(320.0);
    let mut ctrl = p.app.world.get_mut::<AnimatorController>(p.entity).unwrap();
    let mut copy = ctrl.transitions[0].clone();
    ctrl.transitions.push(copy.clone());
    copy.condition.as_mut().unwrap().param = "A very long parameter name for a locomotion controller".into();
    ctrl.transitions.push(copy);
    let last = ctrl.transitions.len() - 1;
    p.click("CtrlOpenGraph");
    for i in [0, 1, last - 1, last] {
        let id = format!("AnimTrans_{i}");
        let tree = p.tree();
        assert!(rect(&tree, &id).width <= 146.0);
        p.graph_click(&id);
        assert_eq!(p.state.tools.anim_selected, AnimatorSelection::Transition(i));
    }
}

#[test]
fn state_and_parameter_names_follow_references_in_one_undo_step() {
    let mut p = actor(320.0);
    let before = p.ctrl().clone();
    let h = p.history().0;
    p.click("CtrlOpenGraph");
    p.tree();
    p.tap(KeyCode::Tab);
    assert_eq!(p.state.animator2d.blend.focus(), Some("Input_AnimGraphStateName"));
    p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
    assert_eq!(p.state.animator2d.blend.focus(), Some("AnimParamInc_3"));
    p.tap(KeyCode::Tab);
    p.tap(KeyCode::Enter);
    p.input.handle_ime_commit("  待机  ", &mut p.state);
    p.tap(KeyCode::Tab);
    assert_eq!(p.state.animator2d.blend.focus(), Some("Input_AnimGraphSpeed"));
    assert_eq!(p.ctrl().states[0].name, "待机");
    assert_eq!(p.ctrl().states[0].motion, before.states[0].motion);
    assert_eq!(p.ctrl().current_state, "待机");
    assert_eq!(p.ctrl().default_state, "待机");
    assert_eq!(p.ctrl().transitions[0].from_state, "待机");
    assert_eq!(p.ctrl().transitions[1].to_state, "待机");
    assert_eq!(p.ctrl().transitions[5].to_state, "待机");
    assert_eq!(p.history(), (h + 1, 0));
    p.graph_text("Input_AnimGraphName_0", "移动速度");
    assert_eq!(p.ctrl().parameters[0].name, "移动速度");
    assert!(p.ctrl().transitions[..2].iter().all(|t| t.condition.as_ref().unwrap().param == "移动速度"));
    assert_eq!(p.history(), (h + 2, 0));
    p.graph_text("Input_AnimGraphValue_0", "2.1875e-1");
    assert_eq!(p.ctrl().current_state, "Walk");
    assert_eq!(p.ctrl().parameters[0].value, Param::Float(0.21875));
    p.graph_text("Input_AnimGraphValue_3", "-2147483648");
    assert_eq!(p.ctrl().parameters[3].value, Param::Int(i32::MIN));
    let mut edited = p.ctrl().clone();
    edited.validate_asset().unwrap();
    for _ in 0..4 { p.undo(); }
    assert_eq!(p.ctrl(), &before);
    for _ in 0..4 { p.redo(); }
    assert_eq!(p.ctrl(), &edited);
    p.save_reload("Edit Target");
    crate::inspector_components::animator::reset_playhead(&mut edited);
    assert_eq!(p.ctrl(), &edited);
}

#[test]
fn graph_fields_validate_cancel_and_keep_the_locked_target() {
    let mut p = actor(200.0);
    let other = p.object("Other");
    let before = p.ctrl().clone();
    p.app.world.entity_mut(other).insert(before.clone());
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    p.click("CtrlOpenGraph");
    let h = p.history();
    for (field, text) in [("StateName", "Any State"), ("StateName", "Walk"), ("Name_1", "Speed"), ("Name_1", "   "),
        ("Value_3", "2147483648"), ("Value_3", "2.3"), ("Value_0", "inf"), ("Duration", "0.099"), ("Speed", "NaN")] {
        let id = format!("Input_AnimGraph{field}");
        p.graph_text(&id, text);
        assert_eq!(p.state.numeric_field.as_deref(), Some(id.as_str()), "{text}");
        assert_eq!(p.state.animator2d.blend.issue().unwrap().0, id);
        p.tap(KeyCode::Escape);
        assert!(p.state.animator2d.blend.issue().is_none());
    }
    p.graph_click("AnimGraphRemove_0");
    assert!(p.state.animator2d.blend.issue().unwrap().1.contains("In use"));
    assert_eq!(p.history(), h);
    assert_eq!(p.ctrl(), &before);
    p.graph_click("Input_AnimGraphValue_3");
    p.tap(KeyCode::Tab);
    assert!(p.state.animator2d.blend.issue().is_none());
    assert_eq!(p.state.animator2d.blend.focus(), Some("AnimParamInc_3"));
    p.graph_click("AnimGraphRemove_3");
    assert_eq!(p.ctrl().parameters.len(), 3);
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimState_0");
    for (id, value) in [("Speed", "-1.25"), ("Duration", "0.125"), ("Bob", "0.055"), ("Spin", "-30")] {
        p.graph_text(&format!("Input_AnimGraph{id}"), value);
    }
    let st = &p.ctrl().states[0];
    assert_eq!((st.speed, st.duration, st.bob_amp, st.spin_deg), (-1.25, 0.125, 0.055, -30.0));
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&before));
    p.graph_click("Input_AnimGraphStateName");
    p.input.handle_ime_commit("中途放弃", &mut p.state);
    p.tap(KeyCode::Escape);
    assert_eq!(p.ctrl().states[0].name, "Idle");
    p.state.locked_entities.insert(p.entity.to_bits());
    p.command("Input_AnimGraphStateName");
    assert!(p.state.numeric_field.is_none());
    p.command("AnimGraphRemove_3");
    assert_eq!(p.ctrl().parameters.len(), 4);
}

#[test]
fn any_state_link_and_play_mode_never_leave_untracked_graph_mutations() {
    let mut p = actor(320.0);
    p.click("CtrlOpenGraph");
    let h = p.history();
    let before = p.ctrl().clone();
    p.graph_click("AnimGraphAny");
    assert_eq!(p.state.tools.anim_pending_src.as_deref(), Some("Any State"));
    p.tap(KeyCode::Escape);
    assert_eq!(p.state.tools.anim_pending_src, None);
    assert_eq!(p.history(), h);
    p.graph_click("AnimGraphAny");
    p.graph_click("AnimState_1");
    let transition = p.ctrl().transitions.last().unwrap();
    assert_eq!((&*transition.from_state, &*transition.to_state), ("Any State", "Walk"));
    assert_eq!(p.state.tools.anim_selected, AnimatorSelection::Transition(before.transitions.len()));
    p.ctrl().validate_asset().unwrap();
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.command("AnimState_0");
    p.graph_click("AnimBeginTransBtn");
    p.graph_text("Input_AnimGraphStateName", "准备");
    assert_eq!(p.state.tools.anim_pending_src.as_deref(), Some("准备"));
    p.undo();
    assert_eq!(p.ctrl(), &before);
    assert!(p.state.tools.anim_pending_src.is_none());
    p.redo();
    p.command("AnimState_0");
    p.graph_click("AnimBeginTransBtn");
    p.graph_click("AnimState_3");
    assert_eq!(p.ctrl().transitions.last().unwrap().from_state, "准备");
    p.undo();
    p.undo();
    assert_eq!(p.ctrl(), &before);
    p.state.is_playing = true;
    let h = p.history();
    p.command("AnimState_0");
    for command in ["AnimGraphAny", "AnimBeginTransBtn", "AnimAddParam_Int", "AnimGraphRemove_3", "AnimAddStateBtn", "AnimDelStateBtn", "AnimStateLoopToggle"] { p.command(command); }
    let start = p.press("AnimState_0");
    p.drag(start, 24.0);
    p.release();
    assert_eq!(p.ctrl(), &before);
    assert!(p.state.tools.anim_pending_src.is_none());
    p.graph_click("AnimParamInc_3");
    assert_eq!(p.ctrl().parameters[3].value, Param::Int(1));
    assert_eq!(p.history(), h);
}

#[test]
fn renames_cover_shared_trees_nested_conditions_and_layer_boundaries() {
    use me_anim::{AnimatorParam, anim2d::ClipRef, controller::{BlendTree1D, BlendTree2DDirectional, BlendTree2DFreeformCartesian, BlendTreeDirection2D, OverrideLayer2D, SubStateMachine2D}};
    let mut p = actor(320.0);
    let mut ctrl = p.ctrl().clone();
    ctrl.sub_state_machine_2d = Some(SubStateMachine2D::migrate(&ctrl, 0).unwrap());
    ctrl.states[0].blend_tree_1d = Some(BlendTree1D { parameter: "Speed".into(), children: vec![] });
    ctrl.states[1].blend_tree_2d_directional = Some(BlendTree2DDirectional { parameter_x: "Speed".into(), parameter_y: "Other".into(), directions: vec![], center: None });
    ctrl.override_layer_2d = Some(OverrideLayer2D { default_state: "Idle".into(), states: ctrl.states.clone(), transitions: ctrl.transitions.clone(), weight: 1.0 });
    ctrl.parameters.push(AnimatorParam { name: "Other".into(), value: Param::Float(0.0) });
    let clip = ClipRef { guid: me_base::AssetGuid::ZERO, path: "assets/Run.anim2d.ron".into() };
    let points = [0.0, 1.0].into_iter().map(|x| BlendTreeDirection2D { x, y: 0.0, clip: clip.clone() }).collect();
    ctrl.states[2].blend_tree_2d_cartesian = Some(BlendTree2DFreeformCartesian { parameter_x: "Other".into(), parameter_y: "Speed".into(), points });
    p.app.world.entity_mut(p.entity).insert(ctrl.clone());
    p.click("CtrlOpenGraph");
    p.graph_text("Input_AnimGraphName_0", "Speed X");
    p.graph_text("Input_AnimGraphStateName", "Rest");
    let edited = p.ctrl();
    let layer = edited.override_layer_2d.as_ref().unwrap();
    let cartesian = edited.states[2].blend_tree_2d_cartesian.as_ref().unwrap();
    assert_eq!((cartesian.parameter_x.as_str(), cartesian.parameter_y.as_str()), ("Other", "Speed X"));
    for states in [&edited.states, &layer.states] {
        assert_eq!(states[0].blend_tree_1d.as_ref().unwrap().parameter, "Speed X");
        let tree = states[1].blend_tree_2d_directional.as_ref().unwrap();
        assert_eq!(tree.parameter_x, "Speed X");
        assert_eq!(tree.parameter_y, "Other");
    }
    assert_eq!(layer.default_state, "Idle");
    assert_eq!(layer.states[0].name, "Idle");
    assert_eq!(layer.transitions[0].from_state, "Idle");
    assert_eq!(layer.transitions[0].condition.as_ref().unwrap().param, "Speed X");
    let graph = edited.sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.edges[0].condition.as_ref().unwrap().param, "Speed X");
    assert_eq!(graph.leaves[0].state, "Rest");
    assert_eq!(edited.states[0].name, "Rest");
    let h = p.history();
    for id in ["AnimDelStateBtn", "AnimAddStateBtn", "AnimGraphRemove_0"] { p.command(id); }
    assert_eq!(p.history(), h);
    p.undo();
    p.undo();
    assert_eq!(p.ctrl(), &ctrl);
}
