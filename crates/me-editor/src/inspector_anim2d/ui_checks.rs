//! Device-independent Animator control geometry and controller history checks.
use super::*;
use crate::{animator_panel, controls_ctx::{find_named_rect, hover_name}, tool_actions::{apply_tool_slider, handle_tool_command}};
use winit::keyboard::KeyCode;

fn fixture() -> (EditorState, App) {
    let mut app = App::new();
    let owner = app.world.spawn((me_scene::SceneName("Animation".into()), AnimationPlayer2D::default())).id();
    let mut state = EditorState::default();
    state.selected = Some(owner);
    state.focus_panel = FocusPanel::Animator;
    let reference = ControllerRef { guid: AssetGuid::from_hash(b"animator_ui"), path: String::new() };
    let ctrl = AnimatorController::default();
    state.animator2d.docs.insert(reference.guid, tl::History::new(ctrl.clone(), serialize(&ctrl).unwrap()));
    state.animator2d.active = Some(reference);
    state.tools.anim_selected = AnimatorSelection::Transition(0);
    (state, app)
}

#[test]
fn animator_ui_checks_geometry() {
    let (state, app) = fixture();
    for (width, side, canvas, stacked) in [(680.0, 248.0, 431.0, false), (520.0, 212.0, 307.0, true), (360.0, 360.0, 360.0, true), (320.0, 320.0, 320.0, true)] {
        let mut tree = UiTree::new();
        let root = animator_panel::build_animator_body(&mut tree, &app, &state, width, 600.0);
        tree.set_root(root);
        tree.compute_layout(width, 600.0);
        let rect = |id| find_named_rect(&tree, id).unwrap_or_else(|| panic!("Missing {id} at {width}px"));
        let sidebar = rect("AnimatorSidebarScroll");
        let graph = rect("AnimatorCanvas");
        assert!((sidebar.width - side).abs() < 0.5 && (graph.width - canvas).abs() < 0.5);
        if width < 480.0 { assert!(graph.y + graph.height <= sidebar.y); }
        let slider = rect("Slider_AnimTransBlendDur");
        let field = rect("Input_AnimTransBlendDur");
        assert_eq!(slider.y >= field.y + field.height, stacked);
        for id in ["AnimSaveAssetBtn", "AnimDelTransBtn", "Input_AnimTransBlendDur", "Slider_AnimTransBlendDur", "Btn_AnimTransPreview"] {
            let node = rect(id);
            assert!(node.height >= 20.0 && node.x >= 0.0 && node.x + node.width <= width + 0.5, "{id} escaped {width}px: {node:?}");
        }
        let label = rect("AnimSaveAssetBtn::lbl");
        assert_eq!(hover_name(&tree, label.x + label.width * 0.5, label.y + label.height * 0.5), "AnimSaveAssetBtn");
    }
}

#[test]
fn animator_ui_checks_history() {
    let (mut state, mut app) = fixture();
    let duration = |state: &EditorState, app: &App| controller(state, app).unwrap().transitions[0].blend_2d.duration_sec;
    begin_controller_drag(&mut state);
    for t in [0.02, 0.07, 0.10] { assert!(apply_tool_slider("Slider_AnimTransBlendDur", t, &mut state, &mut app)); }
    assert_eq!(duration(&state, &app), 0.5);
    assert!(!controller_dirty(&state));
    finish_controller_drag(&mut state);
    assert!(controller_dirty(&state) && key(KeyCode::KeyZ, true, &mut state, &mut app));
    assert_eq!(duration(&state, &app), 0.0);
    begin_controller_drag(&mut state);
    apply_tool_slider("Slider_AnimTransBlendDur", 0.4, &mut state, &mut app);
    assert!(cancel_controller_drag(&mut state));
    assert_eq!(duration(&state, &app), 0.0);
    assert!(key(KeyCode::KeyY, true, &mut state, &mut app));
    assert_eq!(duration(&state, &app), 0.5);
    for cmd in ["AnimState_0", "AnimBeginTransBtn", "AnimState_0"] { assert!(handle_tool_command(cmd, &mut state, &mut app)); }
    let ctrl = controller(&state, &app).unwrap();
    let edge = ctrl.transitions.last().unwrap();
    assert_eq!(edge.from_state, edge.to_state);
    assert_eq!((edge.duration, edge.blend_2d.duration_sec, edge.exit_time), (0.25, 0.0, 1.0));
    let states = ctrl.states.len();
    let before = ctrl.transitions.len();
    assert!(key(KeyCode::Backspace, false, &mut state, &mut app));
    let ctrl = controller(&state, &app).unwrap();
    assert_eq!((ctrl.states.len(), ctrl.transitions.len()), (states, before - 1));
    assert!(!state.scene_dirty);
}
