//! Shared Player event payloads and the background RON adapter.

use me_platform::{GamepadButton, KeyCode, Modifiers, MouseButton};
use me_ui_bridge::{CanvasWheelDelta, PointerAction};
use serde::Deserialize;
use std::path::Path;

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    Pointer(PointerAction, Option<[f32; 2]>),
    MouseButton(MouseButton, bool),
    Wheel { position: [f32; 2], delta: CanvasWheelDelta, shift: bool },
    Key { key: KeyCode, phase: KeyPhase, modifiers: Modifiers },
    Modifiers(Modifiers),
    Text(String),
    Ime(ImeEvent),
    GamepadButton(GamepadButton, bool),
    GamepadStick([f32; 2]),
    StepMs(u32),
    FocusLost,
}

impl CanvasEvent {
    pub fn left(position: Option<[f32; 2]>, pressed: bool) -> Self {
        let action = if pressed { PointerAction::Press(MouseButton::Left) } else { PointerAction::Release(MouseButton::Left) };
        Self::Pointer(action, position)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPhase { Tap, Down, Repeat, Up }

pub enum ImeEvent {
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    Disabled,
}

#[derive(Deserialize)]
enum ScriptEvent {
    Resize(u32, u32),
    Move(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    Wheel(f32, f32, f32, f32),
    Key(ScriptKey),
    KeyDown(ScriptKey),
    KeyRepeat(ScriptKey),
    KeyUp(ScriptKey),
    Text(String),
    ImePreedit(String, Option<(usize, usize)>),
    ImeCommit(String),
    GamepadButton(ScriptButton, bool),
    GamepadStick(f32, f32),
    StepMs(u32),
    Frame(Vec<ScriptEvent>),
    FocusLost,
}

#[derive(Clone, Copy, Deserialize)]
enum ScriptKey {
    Tab, ShiftTab, Enter, NumpadEnter, Space, Escape, ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
    Backspace, Delete, Home, End,
}

#[derive(Deserialize)]
enum ScriptButton { South, East, DPadUp, DPadDown, DPadLeft, DPadRight }

pub fn load_event_script(path: &Path) -> Result<Vec<Vec<CanvasEvent>>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    parse_event_script(&source, path)
}

fn parse_event_script(source: &str, path: &Path) -> Result<Vec<Vec<CanvasEvent>>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let events: Vec<ScriptEvent> = ron::from_str(source).map_err(|err| format!("parse Canvas event script {} at {}", path.display(), err.span))?;
    events.into_iter().enumerate().map(|(index, event)| {
        let mut frame = Vec::new();
        event.append_to(&mut frame).map_err(|error| format!("Canvas event script {} event #{} {error}", path.display(), index + 1))?;
        Ok(frame)
    }).collect()
}

impl ScriptEvent {
    fn append_to(self, frame: &mut Vec<CanvasEvent>) -> Result<(), &'static str> {
        let event = match self {
            Self::Resize(width, height) => CanvasEvent::Resize(width, height),
            Self::Move(x, y) => CanvasEvent::Pointer(PointerAction::Move, Some(finite_pair(x, y)?)),
            Self::Press(x, y) => CanvasEvent::left(Some(finite_pair(x, y)?), true),
            Self::Release(x, y) => CanvasEvent::left(Some(finite_pair(x, y)?), false),
            Self::Wheel(x, y, dx, dy) => CanvasEvent::Wheel { position: finite_pair(x, y)?, delta: CanvasWheelDelta::Lines(finite_pair(dx, dy)?), shift: false },
            Self::Key(key) => key.event(KeyPhase::Tap, frame),
            Self::KeyDown(key) => key.event(KeyPhase::Down, frame),
            Self::KeyRepeat(key) => key.event(KeyPhase::Repeat, frame),
            Self::KeyUp(key) => key.event(KeyPhase::Up, frame),
            Self::Text(text) => CanvasEvent::Text(text),
            Self::ImePreedit(text, cursor) => CanvasEvent::Ime(ImeEvent::Preedit(text, cursor)),
            Self::ImeCommit(text) => CanvasEvent::Ime(ImeEvent::Commit(text)),
            Self::GamepadButton(button, pressed) => CanvasEvent::GamepadButton(button.into(), pressed),
            Self::GamepadStick(x, y) => CanvasEvent::GamepadStick(finite_pair(x, y)?),
            Self::StepMs(ms) => CanvasEvent::StepMs(ms),
            Self::FocusLost => CanvasEvent::FocusLost,
            Self::Frame(events) => {
                for event in events { event.append_to(frame)?; }
                return Ok(());
            }
        };
        frame.push(event);
        Ok(())
    }
}

fn finite_pair(x: f32, y: f32) -> Result<[f32; 2], &'static str> {
    [x, y].into_iter().all(f32::is_finite).then_some([x, y]).ok_or("requires finite coordinates, wheel deltas and stick axes")
}

impl ScriptKey {
    fn event(self, phase: KeyPhase, frame: &mut Vec<CanvasEvent>) -> CanvasEvent {
        let key = match self {
            Self::Tab | Self::ShiftTab => KeyCode::Tab,
            Self::Enter => KeyCode::Enter,
            Self::NumpadEnter => KeyCode::NumpadEnter,
            Self::Space => KeyCode::Space,
            Self::Escape => KeyCode::Escape,
            Self::Backspace => KeyCode::Backspace,
            Self::Delete => KeyCode::Delete,
            Self::ArrowUp => KeyCode::ArrowUp,
            Self::ArrowDown => KeyCode::ArrowDown,
            Self::ArrowLeft => KeyCode::ArrowLeft,
            Self::ArrowRight => KeyCode::ArrowRight,
            Self::Home => KeyCode::Home,
            Self::End => KeyCode::End,
        };
        let shift = matches!(self, Self::ShiftTab);
        if shift && matches!(phase, KeyPhase::Down | KeyPhase::Up) {
            frame.push(CanvasEvent::Modifiers(Modifiers { shift: phase == KeyPhase::Down, ..Default::default() }));
        }
        CanvasEvent::Key { key, phase, modifiers: Modifiers { shift, ..Default::default() } }
    }
}

impl From<ScriptButton> for GamepadButton {
    fn from(button: ScriptButton) -> Self {
        match button {
            ScriptButton::South => Self::South,
            ScriptButton::East => Self::East,
            ScriptButton::DPadUp => Self::DPadUp,
            ScriptButton::DPadDown => Self::DPadDown,
            ScriptButton::DPadLeft => Self::DPadLeft,
            ScriptButton::DPadRight => Self::DPadRight,
        }
    }
}


#[cfg(test)]
mod tests {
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
