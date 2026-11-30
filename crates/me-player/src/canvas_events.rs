pub use me_ui_bridge::canvas_replay::{CanvasEvent, ImeEvent, KeyPhase, load_event_script};

#[cfg(test)]
mod tests {
    use me_platform::{GamepadButton, KeyCode, MouseButton};
    use me_ui_bridge::canvas_replay::parse_event_script;
    use std::path::Path;
    use super::*;

    #[test]
    fn loads_bom_and_both_versions_without_dumping_invalid_text() {
        let path = Path::new("events.ron");
        let old = parse_event_script("[Press(1,2), Move(1,2), Release(1,2), Resize(0,0)]", path).unwrap();
        assert_eq!(old.len(), 4);
        let new = parse_event_script("\u{feff}[Wheel(1,2,0,-2), Text(\"Hero\"), Key(Home), ImePreedit(\"zhang\",Some((0,5))), ImeCommit(\"张三\"), FocusLost]", path).unwrap();
        assert!(matches!(new[2][0], CanvasEvent::Key { key: KeyCode::Home, .. }));
        assert!(matches!(new[4][0], CanvasEvent::Ime(ImeEvent::Commit(ref text)) if text == "张三"));
        let Err(error) = parse_event_script("[Text(\"private\",)] , \"private\"", path) else { panic!("malformed script accepted"); };
        assert!(!error.contains("private"));
        let Err(error) = parse_event_script("[Wheel(1,2,0,NaN)]", path) else { panic!("nonfinite wheel accepted"); };
        assert!(error.contains("event #1"));
    }

    #[test]
    fn frame_preserves_keyboard_and_pad_pulses_and_filters_game_input() {
        use crate::canvas::PlayerCanvas;
        use crate::canvas_input::GameInputState;
        use me_ecs::ParentEntity;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage};
        use me_ui_bridge::CanvasRuntime;

        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let button = |position| (
            ParentEntity(root),
            RectTransform { anchored_position: [position, 0.0], size_delta: [90.0, 40.0], ..Default::default() },
            UiButton::default(),
            UiImage::default(),
        );
        let left = app.world.spawn(button(-100.0)).id();
        let right = app.world.spawn(button(100.0)).id();
        let mut canvas = PlayerCanvas::new(&mut app, 1280, 720, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);

        let source = r#"[
            KeyDown(ArrowRight), StepMs(400), KeyUp(ArrowRight), Key(ArrowLeft),
            Frame([GamepadButton(DPadRight, true), GamepadButton(DPadRight, false)]),
            Frame([KeyDown(NumpadEnter), KeyUp(NumpadEnter)]),
            KeyDown(Enter), KeyRepeat(Enter), StepMs(500),
            Frame([GamepadButton(South, true), KeyUp(Enter)]),
            GamepadButton(South, false),
            Frame([Press(740,360), Release(740,360), Key(Space)]),
            Key(ShiftTab), KeyDown(Escape), FocusLost, KeyUp(Escape)
        ]"#;
        let frames = parse_event_script(source, Path::new("focus.ron")).unwrap();
        assert_eq!(frames.len(), 16);
        for (index, frame) in frames.into_iter().enumerate() {
            canvas.apply_frame(&mut app, frame, 0.0, &[], None).unwrap();
            let runtime = app.world.resource::<CanvasRuntime>();
            let game = app.world.resource::<GameInputState>();
            let expected = match index {
                0 | 3 | 12 | 13 => Some(left),
                14 | 15 => None,
                _ => Some(right),
            };
            assert_eq!(runtime.focused_entity(), expected, "frame {index}");
            let clicks = match index { 0..=4 => 0, 5..=8 => 1, 9..=10 => 2, _ => 3 };
            assert_eq!(runtime.click_count(right), clicks, "frame {index}");
            assert_eq!(runtime.click_count(left), 0);
            if (6..=9).contains(&index) {
                let visual = if index == 9 { me_ui::SelectableVisualState::Focused } else { me_ui::SelectableVisualState::Pressed };
                assert_eq!(runtime.selectable_visual_state(&app.world, right), visual, "frame {index}");
            }
            assert!(!game.keyboard_pointer.is_key_just_pressed(KeyCode::NumpadEnter));
            assert!(!game.keyboard_pointer.is_mouse_just_pressed(MouseButton::Left));
            if index == 4 {
                assert!(game.gamepads.iter().all(|(_, pad)| !pad.just_pressed.contains(GamepadButton::DPadRight)
                    && !pad.just_released.contains(GamepadButton::DPadRight)));
            }
            assert_eq!(game.keyboard_pointer.is_key_just_pressed(KeyCode::Escape), index == 13);
            assert!(!game.keyboard_pointer.is_key_just_released(KeyCode::Escape));
        }
    }

    #[test]
    fn canvas_events_replay_text_and_focus_alongside_fixed_steps() {
        use crate::canvas::PlayerCanvas;
        use me_app::Time;
        use me_ecs::ParentEntity;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiInputField};
        use me_ui_bridge::CanvasRuntime;
        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let world = &mut app.world;
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let field = world.spawn((ParentEntity(root), RectTransform { anchored_position: [-50.0, 0.0], size_delta: [90.0, 32.0], ..Default::default() },
            UiInputField { character_limit: 5, ..Default::default() })).id();
        let confirm = world.spawn((ParentEntity(root), RectTransform { anchored_position: [50.0, 0.0], size_delta: [90.0, 32.0], ..Default::default() },
            UiButton::default(), UiImage::default())).id();
        let mut canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        assert_eq!(app.world.resource::<Time>().frame_count, 0);

        let source = r#"[
            Press(100,90), Release(100,90), Text("AB"),
            ImePreedit("quxiao",None), ImePreedit("",None),
            ImePreedit("zhong",Some((0,5))), ImeCommit("中文输入"),
            ImePreedit("discard",None), Press(200,90), Release(200,90),
            Press(100,90), Release(100,90), FocusLost, ImeCommit("旧")
        ]"#;
        let events = parse_event_script(source, Path::new("controls.ron")).unwrap();
        let frame_count = events.len() as u64;
        let fixed_dt = app.world.resource::<Time>().fixed_dt;
        for event in events {
            canvas.apply_frame(&mut app, event, 0.0, &[], None).unwrap();
            canvas.tick(&mut app, fixed_dt);
            assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        assert_eq!(app.world.resource::<Time>().frame_count, frame_count);
        assert_eq!(app.world.get::<UiInputField>(field).unwrap().text, "AB中文输");
        assert_eq!(runtime.input_history(&app.world, field).value_changed, 2);
        assert_eq!(runtime.focused_input(), None);
        assert_eq!(runtime.click_count(confirm), 1);
    }
}
