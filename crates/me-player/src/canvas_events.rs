//! Shared Player event payloads and the background RON adapter.

use me_platform::{KeyCode, Modifiers, MouseButton};
use me_ui_bridge::{CanvasImeEvent, CanvasWheelDelta, PointerAction};
use serde::Deserialize;
use std::path::Path;

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    Pointer(PointerAction, Option<[f32; 2]>),
    Wheel { position: [f32; 2], delta: CanvasWheelDelta, shift: bool },
    Key { key: KeyCode, modifiers: Modifiers },
    Text(String),
    Ime(ImeEvent),
    FocusLost,
}

impl CanvasEvent {
    pub fn left(position: Option<[f32; 2]>, pressed: bool) -> Self {
        let action = if pressed { PointerAction::Press(MouseButton::Left) } else { PointerAction::Release(MouseButton::Left) };
        Self::Pointer(action, position)
    }
}

pub enum ImeEvent {
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    Disabled,
}

impl ImeEvent {
    pub fn sample(&self) -> CanvasImeEvent<'_> {
        match self {
            Self::Preedit(text, cursor) => CanvasImeEvent::Preedit(text, *cursor),
            Self::Commit(text) => CanvasImeEvent::Commit(text),
            Self::Disabled => CanvasImeEvent::Disabled,
        }
    }
}

#[derive(Deserialize)]
enum ScriptEvent {
    Resize(u32, u32),
    Move(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    Wheel(f32, f32, f32, f32),
    Key(ScriptKey),
    Text(String),
    ImePreedit(String, Option<(usize, usize)>),
    ImeCommit(String),
    FocusLost,
}

#[derive(Deserialize)]
enum ScriptKey {
    Enter, Escape, Backspace, Delete, ArrowLeft, ArrowRight, Home, End,
}

pub fn load_event_script(path: &Path) -> Result<Vec<CanvasEvent>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    parse_event_script(&source, path)
}

fn parse_event_script(source: &str, path: &Path) -> Result<Vec<CanvasEvent>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let events: Vec<ScriptEvent> = ron::from_str(source).map_err(|err| format!("parse Canvas event script {} at {}", path.display(), err.span))?;
    events.into_iter().enumerate().map(|(index, event)| {
        let pair = |x: f32, y: f32| {
            [x, y].into_iter().all(f32::is_finite).then_some([x, y]).ok_or_else(|| {
                format!("Canvas event script {} event #{} requires finite coordinates and wheel deltas", path.display(), index + 1)
            })
        };
        Ok(match event {
            ScriptEvent::Resize(width, height) => CanvasEvent::Resize(width, height),
            ScriptEvent::Move(x, y) => CanvasEvent::Pointer(PointerAction::Move, Some(pair(x, y)?)),
            ScriptEvent::Press(x, y) => CanvasEvent::left(Some(pair(x, y)?), true),
            ScriptEvent::Release(x, y) => CanvasEvent::left(Some(pair(x, y)?), false),
            ScriptEvent::Wheel(x, y, dx, dy) => CanvasEvent::Wheel { position: pair(x, y)?, delta: CanvasWheelDelta::Lines(pair(dx, dy)?), shift: false },
            ScriptEvent::Key(key) => CanvasEvent::Key { key: key.into(), modifiers: Modifiers::default() },
            ScriptEvent::Text(text) => CanvasEvent::Text(text),
            ScriptEvent::ImePreedit(text, cursor) => CanvasEvent::Ime(ImeEvent::Preedit(text, cursor)),
            ScriptEvent::ImeCommit(text) => CanvasEvent::Ime(ImeEvent::Commit(text)),
            ScriptEvent::FocusLost => CanvasEvent::FocusLost,
        })
    }).collect()
}

impl From<ScriptKey> for KeyCode {
    fn from(key: ScriptKey) -> Self {
        match key {
            ScriptKey::Enter => Self::Enter,
            ScriptKey::Escape => Self::Escape,
            ScriptKey::Backspace => Self::Backspace,
            ScriptKey::Delete => Self::Delete,
            ScriptKey::ArrowLeft => Self::ArrowLeft,
            ScriptKey::ArrowRight => Self::ArrowRight,
            ScriptKey::Home => Self::Home,
            ScriptKey::End => Self::End,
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
        assert!(matches!(new[2], CanvasEvent::Key { key: KeyCode::Home, .. }));
        assert!(matches!(new[4], CanvasEvent::Ime(ImeEvent::Commit(ref text)) if text == "张三"));
        let Err(error) = parse_event_script("[Text(\"private\",)] , \"private\"", path) else { panic!("malformed script accepted"); };
        assert!(!error.contains("private"));
        let Err(error) = parse_event_script("[Wheel(1,2,0,NaN)]", path) else { panic!("nonfinite wheel accepted"); };
        assert!(error.contains("event #1"));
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
            canvas.apply(&mut app, event).unwrap();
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
