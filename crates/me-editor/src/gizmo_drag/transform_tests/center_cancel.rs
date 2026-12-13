use super::*;
use winit::keyboard::{KeyCode, ModifiersState};

#[test]
fn audit_route_center_move_and_scale_cancel_on_tool_switch_escape_and_window_blur() {
    for mode in [GizmoMode::Translate, GizmoMode::Scale] {
        for cause in [Some(KeyCode::KeyE), Some(KeyCode::Escape), None] {
            let (mut app, mut state, entity) = fixture(mode, HandleSpace::Global);
            state.set_rect_tool(false);
            let (tree, view) = viewport_tree();
            let start = viewport_cursor(&state, view, state.cam_target);
            let initial = *app.world.get::<LocalTransform>(entity).unwrap();
            let history = app.world.resource::<TransactionLog>().undo_len();
            let dirty = state.scene_dirty;
            let mut input = EditorInputController::default();
            input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
            left(&mut input, &mut state, &mut app, &tree, true);
            assert!(input.center_handle_dragging());
            input.handle_cursor_moved(start[0] + 50.0, start[1], Some(&tree), &mut state, &mut app);
            input.update_gizmo_modifiers(ModifiersState::CONTROL, &mut state, &mut app);
            let live = app.world.get::<LocalTransform>(entity).unwrap();
            if mode == GizmoMode::Scale {
                assert_eq!(live.scale_vec(), initial.scale_vec() * 1.5);
            } else {
                assert_ne!(live.translation, initial.translation);
                assert_eq!(live.scale, initial.scale);
            }
            input.update_gizmo_modifiers(ModifiersState::empty(), &mut state, &mut app);
            if let Some(key) = cause {
                for pressed in [true, false] {
                    input.route_key(crate::keyboard::EditorKeyInput { code: Some(key), pressed, repeat: false, text: None },
                        &mut state, &mut app, None);
                }
            } else {
                input.handle_window_focus_lost(&mut state, &mut app);
            }
            assert!(input.active_drag.is_none());
            assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
            left(&mut input, &mut state, &mut app, &tree, false);
            let expected_mode = if cause == Some(KeyCode::KeyE) { GizmoMode::Rotate } else { mode };
            assert_eq!(state.gizmo_mode, expected_mode);
            assert_eq!(app.world.get::<LocalTransform>(entity), Some(&initial));
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
            assert_eq!(state.scene_dirty, dirty);
        }
    }
}
