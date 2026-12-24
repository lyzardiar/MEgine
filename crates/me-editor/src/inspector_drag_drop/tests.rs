use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::controls_ctx::find_named_rect;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusedInput};
use me_scene::{RectTransform, SceneName, TransactionLog};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

fn fixture() -> (App, EditorState) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.apply_layout(EditorLayout::Default);
    state.new_2d_scene(&mut app);
    (app, state)
}

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn drag_drop_editor_actions_are_single_undo_and_keep_dual_badges() {
    let (mut app, mut state) = fixture();
    let e = app.world.spawn(SceneName("Empty".into())).id();
    state.select_entity(Some(e), &app);
    let before = history(&app);
    command(&mut state, &mut app, "Add2D_DragSource");
    assert_eq!(history(&app), before + 1);
    assert!(app.world.get::<UiDragSource>(e).is_some() && app.world.get::<RectTransform>(e).is_some());
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<UiDragSource>(e).is_none() && app.world.get::<RectTransform>(e).is_none());
    command(&mut state, &mut app, "Add2D_DropZone");
    command(&mut state, &mut app, "Add2D_DragSource");
    assert_eq!(badges(&app.world, e).collect::<Vec<_>>(), [
        ("DRAG", [0x163344FF, 0x38BDF8FF, 0x38BDF8FF]), ("DROP", [0x193726FF, 0x57E389FF, 0x57E389FF]),
    ]);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<UiDropZone>(e).is_some() && app.world.get::<RectTransform>(e).is_some());
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<UiDropZone>(e).is_none() && app.world.get::<RectTransform>(e).is_none());

    for (id, size) in [("Menu_CreateUiDragItem", 80.0), ("Menu_CreateUiDropZone", 120.0)] {
        assert!(crate::canvas_ops::active_canvas(&app).is_none());
        let before = history(&app);
        command(&mut state, &mut app, id);
        let owner = state.selected.unwrap();
        let canvas = crate::canvas_ops::canvas_ancestor(&app.world, owner).unwrap();
        assert_ne!(owner, canvas);
        assert_eq!(app.world.get::<RectTransform>(owner).unwrap().size_delta, [size; 2]);
        assert!(app.world.get::<UiImage>(owner).unwrap().raycast_target);
        assert_eq!(history(&app), before + 1);
        assert!(state.undo(&mut app).is_some());
        assert!(app.world.get_entity(owner).is_err() && app.world.get_entity(canvas).is_err());
    }
}

#[test]
fn drag_drop_editor_narrow_hit_regions_preview_and_play_readonly() {
    let (mut app, mut state) = fixture();
    command(&mut state, &mut app, "Menu_CreateUiDragItem");
    let e = state.selected.unwrap();
    command(&mut state, &mut app, "Add2D_DropZone");
    command(&mut state, &mut app, "Btn_DropAddChannel");
    command(&mut state, &mut app, "Chk_DragCustomThreshold");
    command(&mut state, &mut app, "DragDropPick_Pick_DragPreviewMode_2");

    let render = |app: &App, state: &EditorState| {
        let mut tree = UiTree::default();
        let parent = tree.spawn("DragDropTest", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
        tree.set_root(parent);
        build(&mut tree, app, state, parent, e);
        tree.compute_layout(200.0, 1200.0);
        tree
    };
    let tree = render(&app, &state);
    for id in ["Chk_DragSourceInteractable", "CanvasEdit_DragChannel", "CanvasEdit_DragThresholdPx", actions::ALPHA, "CanvasEdit_DragPreviewAlpha",
        "CanvasEdit_DragOffsetX", "CanvasEdit_DragOffsetY", "Slot_DragPreviewEntity", "Slot_DropTargetGraphic", "OpenColor_DropAccept", "Btn_DropRemoveChannel_0"] {
        let rect = find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= 200.01, "{id}: {rect:?}");
        assert_eq!(hover_name(&tree, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0), id);
    }
    for part in ["Track", "Fill"] {
        let (_, node) = tree.iter().find(|(_, node)| node.name == format!("{}::{part}", actions::ALPHA)).unwrap();
        assert_eq!((node.style.height, node.style.corner_radius), (Some(4.0), 0.0));
    }

    let before = history(&app);
    let mut input = EditorInputController::default();
    let thumb = find_named_rect(&tree, "DragPreviewAlphaSlider::Handle").unwrap();
    input.cursor_px = [thumb.x + 2.0, thumb.y + 6.0];
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, None);
        assert_eq!(AlphaDrag::preview(&state, e), phase.is_pressed().then_some(0.75));
        assert_eq!((app.world.get::<UiDragSource>(e).unwrap().preview_alpha, history(&app)), (0.75, before));
    }
    command(&mut state, &mut app, "CanvasEdit_DragPayloadQty");
    assert_eq!(state.focused_input, FocusedInput::InspectorCanvas);
    for key in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Delete, KeyCode::Backspace] {
        input.route_key(EditorKeyInput { code: Some(key), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    }
    assert!(app.world.get_entity(e).is_ok());
    assert_eq!(history(&app), before);
    state.numeric_draft = "-1".into();
    crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    assert_eq!(state.focused_input, FocusedInput::InspectorCanvas);
    input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    let rect = find_named_rect(&tree, actions::ALPHA).unwrap();
    assert!(AlphaDrag::begin(&state, &app, rect));
    AlphaDrag::update(&state, rect.x);
    assert_eq!(AlphaDrag::preview(&state, e), Some(0.0));
    AlphaDrag::finish(&mut state, &mut app, rect.x, false);
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<UiDragSource>(e).unwrap().preview_alpha, 0.75);
    assert!(AlphaDrag::begin(&state, &app, rect));
    AlphaDrag::finish(&mut state, &mut app, rect.x, true);
    assert_eq!(history(&app), before + 1);
    assert_eq!(app.world.get::<UiDragSource>(e).unwrap().preview_alpha, 0.0);

    state.is_playing = true;
    let before = history(&app);
    command(&mut state, &mut app, "Add2D_DragSource");
    command(&mut state, &mut app, "Menu_CreateUiDropZone");
    command(&mut state, &mut app, "OpenColor_DropAccept");
    assert_eq!(history(&app), before);
    assert_eq!(state.selected, Some(e));
    assert!(!AlphaDrag::begin(&state, &app, rect));
    let (_, node) = render(&app, &state).iter().find(|(_, node)| node.name == actions::ALPHA).map(|(id, n)| (id, matches!(n.kind, WidgetKind::Panel))).unwrap();
    assert!(node);
}

#[test]
fn drag_drop_editor_bindings_channels_and_color_use_transactions() {
    let (mut app, mut state) = fixture();
    command(&mut state, &mut app, "Menu_CreateUiDragItem");
    let e = state.selected.unwrap();
    command(&mut state, &mut app, "Add2D_DropZone");
    command(&mut state, &mut app, "DragDropPick_Pick_DragPreviewMode_2");
    let canvas = crate::canvas_ops::canvas_ancestor(&app.world, e).unwrap();
    let valid = app.world.spawn((me_ecs::ParentEntity(canvas), UiImage::default(), me_scene::SceneActive(false))).id();
    let invalid = app.world.spawn(UiImage::default()).id();
    let before = history(&app);
    assert!(actions::drop_entity(&mut state, &mut app, Slot::Preview.id(), invalid));
    assert_eq!(history(&app), before);
    assert!(actions::drop_entity(&mut state, &mut app, Slot::Preview.id(), valid));
    assert_eq!(history(&app), before + 1);
    assert_eq!(app.world.get::<UiDragSource>(e).unwrap().preview_entity.resolve(&app.world), Some(valid));

    let channel = |app: &App| app.world.get::<UiDropZone>(e).unwrap().accepted_channels.clone();
    command(&mut state, &mut app, "Btn_DropAddChannel");
    command(&mut state, &mut app, "Btn_DropAddChannel");
    let before = history(&app);
    assert!(actions::edit_field(&mut state, &mut app, e, "CanvasEdit_DropChannel_1", " default "));
    assert_eq!(channel(&app), ["default"]);
    assert_eq!(history(&app), before + 1);
    assert!(actions::edit_field(&mut state, &mut app, e, "CanvasEdit_DropChannel_0", "   "));
    assert_eq!(channel(&app), ["default"]);
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, "Btn_DropClearChannels");
    assert!(channel(&app).is_empty());

    command(&mut state, &mut app, "OpenColor_DropAccept");
    let before = history(&app);
    let color = [0.5, 0.6, 0.7, 0.8];
    let original = app.world.get::<UiDropZone>(e).unwrap().hover_accept_color;
    let image = app.world.get::<UiImage>(e).unwrap().color;
    crate::color_picker::begin_input_color_drag(&app, &mut state);
    crate::color_picker::apply_color(&mut app, &mut state, color);
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<UiDropZone>(e).unwrap().hover_accept_color, color);
    assert!(crate::color_picker::finish_input_color_drag(&mut app, &mut state, true));
    assert_eq!(history(&app), before + 1);
    assert_eq!(app.world.get::<UiImage>(e).unwrap().color, image);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<UiDropZone>(e).unwrap().hover_accept_color, original);
}

#[cfg(test)]
#[path = "drag_picker.rs"]
mod drag_picker;
