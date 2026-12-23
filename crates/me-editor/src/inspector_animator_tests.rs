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
        let edited = p.ctrl().clone();
        for _ in 0..6 { p.undo(); }
        assert_eq!(p.ctrl(), &before);
        for _ in 0..6 { p.redo(); }
        assert_eq!(p.ctrl(), &edited);
        p.save_reload("Edit Target");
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
        assert_eq!(p.ctrl().current_state, "Walk");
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
    assert_eq!(p.ctrl().states[0].position[0], before.states[0].position[0] + 42.0);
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
    p.drag(start, 32.0);
    p.release();
    assert_ne!(p.ctrl().transitions[0].duration, before.transitions[0].duration);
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
            "AnimAddParam_Float", "AnimAddParam_Bool", "AnimAddParam_Int", "AnimAddParam_Trig"] {
            let r = rect(&tree, id);
            assert!(r.width >= 18.0 && r.x >= 0.0 && r.x + r.width <= width + 0.5, "{width} {id} {r:?}");
            let [x, y] = center(r);
            assert_eq!(hover_name(&tree, x, y), id, "{width} {id}");
        }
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
