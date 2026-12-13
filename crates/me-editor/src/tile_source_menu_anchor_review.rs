use super::*;
use me_ui::UiStyle;
use winit::event::{ElementState, MouseButton};

fn frame_source_menu(app: &mut App, state: &EditorState) -> UiTree {
    let mut menu = UiTree::new();
    let root = menu.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(1000.0), height: Some(800.0), ..Default::default() });
    let trigger = menu.spawn("TileFrameSlicePick_0", WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        absolute_pos: Some([450.0, 135.0]), width: Some(135.0), height: Some(24.0), ..Default::default()
    });
    menu.add_child(root, trigger);
    menu.set_root(root);
    menu.compute_layout(1000.0, 800.0);
    crate::menus::attach_active_popover(&mut menu, root, app, state, 1000.0, 800.0);
    menu.compute_layout(1000.0, 800.0);
    menu
}

#[test]
fn unity_wave2_tile_frame_source_mouse_pager_keeps_inspector_anchor() {
    let (_project, mut state, mut app, _, guid) = editor();
    for i in 0..12 {
        extra_sheet(&state.project_root, &format!("assets/Source{i:02}.png"), 1);
    }
    tile(&mut state, guid, "Animated");
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileFrameSlicePick_0", &mut state, &mut app);
    choose("Choose Source Sprite…", &mut state, &mut app);
    assert_eq!(state.tile_asset_draft.picker_anchor.as_deref(), Some("TileFrameSlicePick_0"));
    let menu = frame_source_menu(&mut app, &state);
    let first = rect(&menu, "ActivePopoverMenu");
    let anchor = rect(&menu, "TileFrameSlicePick_0");
    assert!((first.x - anchor.x).abs() < 0.01);
    assert!((first.y - anchor.y - anchor.height - 2.0).abs() < 0.01);
    let next = rect(&menu, "CanvasPickerNext");
    let mut controls = EditorInputController::default();
    controls.cursor_px = [next.x + next.width / 2.0, next.y + next.height / 2.0];
    assert_eq!(crate::controls_ctx::hover_name(&menu, controls.cursor_px[0], controls.cursor_px[1]), "CanvasPickerNext");
    for edge in [ElementState::Pressed, ElementState::Released] {
        controls.handle_mouse_button(MouseButton::Left, edge, &menu, &mut state, &mut app, None);
    }
    assert_eq!(state.canvas_picker_page, 1);
    let paged = frame_source_menu(&mut app, &state);
    let second = rect(&paged, "ActivePopoverMenu");
    assert!((second.x - first.x).abs() < 0.01 && (second.y - first.y).abs() < 0.01);
    rect(&paged, "CanvasPickerPrevious");
    assert_eq!(labels(&state, &app, "CanvasPick_TileFrameNewSourcePick_0_").len(), 1);
}
