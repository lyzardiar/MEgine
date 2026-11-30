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
}
