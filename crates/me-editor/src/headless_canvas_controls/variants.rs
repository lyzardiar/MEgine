//! Runtime variants of the fixed scene for nested input and text draw geometry.

use super::{CONTENT, Controls, INPUT, PRESS, RELEASE, SCROLL, VerifyResult, WIDE, near};
use me_platform::KeyCode;
use me_scene::{RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiInputField};
use me_ui::pointer::PointerAction;
use me_ui_bridge::{CanvasImeEvent, CanvasPrimitive};
use std::path::Path;

pub(super) fn nested_input(controls: &mut Controls, _: &Path) -> VerifyResult {
    let scroll = controls.entity(SCROLL);
    let inner = controls.entity("ItemBtn_0");
    let inner_content = controls.entity("ItemBtn_0::Label");
    {
        let world = &mut controls.editor.app.world;
        let binding = RuntimeCanvasEntityBinding::bind_in_world(world, inner_content);
        world.entity_mut(inner).insert(ScrollRect { content: binding, horizontal: true, vertical: false, ..Default::default() });
        world.get_mut::<RectTransform>(inner_content).unwrap().size_delta[0] = 100.0;
    }
    controls.play();
    let horizontal = controls.wheel([280.0, 160.0], [1.0, 0.0]);
    assert!(horizontal.consumed && horizontal.layout_changed);
    let horizontal = horizontal.scroll.unwrap();
    assert_eq!(horizontal.receiver.entity, inner);
    assert!(horizontal.normalized_position[0] > 0.0);
    near(controls.scroll_status().normalized_position[1], 1.0);
    let vertical = controls.wheel([280.0, 160.0], [0.0, -1.0]);
    assert!(vertical.consumed && vertical.layout_changed);
    assert_eq!(vertical.scroll.unwrap().receiver.entity, scroll);
    near(controls.scroll_status().normalized_position[1], 0.9);
    assert!(controls.wheel([280.0, 145.0], [0.0, 1.0]).consumed);
    near(controls.scroll_status().normalized_position[1], 1.0);
    controls.editor.state.exit_play_mode(&mut controls.editor.app);

    let input = controls.entity(INPUT);
    let content = controls.entity(CONTENT);
    controls.editor.state.reparent_entity(input, Some(content), &mut controls.editor.app);
    controls.editor.app.world.get_mut::<RectTransform>(input).unwrap().anchored_position = [60.0, -105.0];
    controls.play();
    let point = [180.0, 247.0];
    assert!(controls.pointer(point, PRESS).consumed);
    assert!(controls.runtime().focused_input().is_none());
    controls.pointer([180.0, 244.0], PointerAction::Move);
    controls.pointer([180.0, 244.0], RELEASE);
    assert_eq!(controls.runtime().focused_input(), Some(input));

    controls.focus_lost();
    controls.pointer(point, PRESS);
    controls.pointer([180.0, 241.0], PointerAction::Move);
    assert!(controls.runtime().active_scroll_drag(0).is_some());
    controls.pointer(point, RELEASE);
    assert!(controls.runtime().active_scroll_drag(0).is_none() && controls.runtime().focused_input().is_none());
    Ok(())
}

pub(super) fn text_geometry(controls: &mut Controls, _: &Path) -> VerifyResult {
    let input = controls.entity(INPUT);
    let text = controls.entity("Text");
    controls.editor.app.world.get_mut::<UiInputField>(input).unwrap().character_limit = 128;
    controls.play();
    controls.click([700.0, 168.0]);
    let focus = controls.runtime().ime_cursor_area(controls.world()).expect("focused caret");
    assert!(focus.height > 2.0);
    controls.ime(CanvasImeEvent::Preedit("ce'shi", Some((0, 6))));
    let commands = controls.runtime().draw_commands(controls.world(), |_, _, _| None);
    assert!(commands.iter().any(|cmd| cmd.entity == text && matches!(cmd.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 })
        && (cmd.rect.height - 1.5).abs() < 0.02 && cmd.rect.width > 2.0), "missing square 1.5 px preedit underline");
    assert!(commands.iter().any(|cmd| cmd.entity == text && matches!(cmd.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 })
        && (cmd.rect.width - 2.0).abs() < 0.02 && cmd.rect.height > 2.0), "missing square 2 px caret");
    controls.ime(CanvasImeEvent::Preedit("", None));
    assert!(controls.type_text(&"W".repeat(80)).value_changed);
    let layout_x = controls.runtime().frame().node(text).unwrap().target_rect.x;
    let text_x = |controls: &Controls| {
        controls.runtime().draw_commands(controls.world(), |_, _, _| None).into_iter()
            .find(|cmd| cmd.entity == text && matches!(cmd.primitive, CanvasPrimitive::Text { .. }))
            .expect("input draw command").rect.x
    };
    assert!(text_x(controls) < layout_x - 32.0, "text did not scroll to its end");
    let end = controls.runtime().ime_cursor_area(controls.world()).unwrap();
    controls.key(KeyCode::Home);
    near(text_x(controls), layout_x);
    let start = controls.runtime().ime_cursor_area(controls.world()).unwrap();
    assert!(end.x > start.x + 100.0 && end.x < WIDE[0] as f32);
    Ok(())
}
