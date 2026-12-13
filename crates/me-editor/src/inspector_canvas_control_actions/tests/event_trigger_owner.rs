use super::*;
use me_ecs::LocalTransform;
use me_scene::{TransactionLog, UiEventTrigger};

#[test]
fn wave2_canvas_event_trigger_rejects_a_delayed_target_press_after_selection_changes() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.state.selected.unwrap();
    let mut spawn = |name: &str| {
        editor
            .app
            .world
            .spawn((
                SceneName(name.into()),
                LocalTransform::IDENTITY,
                ParentEntity(canvas),
                RectTransform::default(),
                UiEventTrigger {
                    pointer_click: vec![Default::default()],
                    ..Default::default()
                },
            ))
            .id()
    };
    let a = spawn("Trigger A");
    let b = spawn("Trigger B");
    let camera = editor.entity("Main Camera 2D");
    let anchor = "EventTriggerRow_2_0_Target";
    let pick = format!("EventTriggerPick_{}", camera.to_bits());
    editor.select(a);
    editor.click(anchor);
    let old = editor.tree();
    let point = center(find_rect(&old, &pick).unwrap());
    assert_eq!(hover_name(&old, point[0], point[1]), pick);
    let press_old = |editor: &mut Editor| {
        editor.ctrl.cursor_px = point;
        for phase in [ElementState::Pressed, ElementState::Released] {
            editor.ctrl.handle_mouse_button(
                MouseButton::Left,
                phase,
                &old,
                &mut editor.state,
                &mut editor.app,
                None,
            );
        }
    };
    let depth = |editor: &Editor| editor.app.world.resource::<TransactionLog>().undo_len();
    let target = |editor: &Editor, owner| {
        editor
            .app
            .world
            .get::<UiEventTrigger>(owner)
            .unwrap()
            .pointer_click[0]
            .target
            .resolve(&editor.app.world)
    };
    let before = depth(&editor);

    editor.select(b);
    press_old(&mut editor);
    assert!(target(&editor, b).is_none());
    assert_eq!(depth(&editor), before);

    editor.click(anchor);
    press_old(&mut editor);
    assert!(target(&editor, b).is_none());
    assert_eq!(depth(&editor), before);
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.click(&pick);
    assert_eq!(target(&editor, b), Some(camera));
    assert!(target(&editor, a).is_none());
    assert_eq!(depth(&editor), before + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(target(&editor, b).is_none());
}
