//! Shared event payloads and RON adapter for Canvas input replay.

use me_platform::{GamepadButton, KeyCode, Modifiers, MouseButton};
use crate::{CanvasWheelDelta, PointerAction};
#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
use serde::{Deserialize, Deserializer, de::{EnumAccess, IntoDeserializer, VariantAccess, Visitor}};
#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
use std::path::Path;
#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
mod actions;
#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
pub use actions::{ActionAcceptanceFrame, ActionCheckpoint, ActionObservation, load_action_acceptance, parse_action_acceptance};
#[cfg(feature = "devtools-probes")]
pub use crate::canvas_a11y::replay::{CanvasA11yReplay, CanvasA11yReplayEvent, CanvasA11yReplayFrame};

#[cfg(feature = "devtools-probes")]
pub fn verify_scene_list_click(world: &mut me_ecs::World, point: [f32; 2], title: &str) -> Result<(), String> {
    let click = world.resource_scope(|world, mut runtime: me_ecs::Mut<crate::CanvasRuntime>| {
        runtime.layout_frame(world, me_ui::rect_layout::CanvasViewport::from_target(320, 180, 1.0));
        runtime.handle_pointer(world, Some(point), PointerAction::Press(MouseButton::Left));
        runtime.handle_pointer(world, Some(point), PointerAction::Release(MouseButton::Left))
    });
    let expected = format!("Button {title}");
    if click.and_then(|click| world.get::<me_scene::SceneName>(click.button)).is_some_and(|name| name.0 == expected) { return Ok(()); }
    Err(format!("Canvas replay did not click {expected} at {point:?}"))
}

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    Pointer(PointerAction, Option<[f32; 2]>),
    Touch(crate::CanvasTouchEvent),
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
    FocusGained,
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

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
#[derive(Deserialize)]
enum ScriptEvent {
    Resize(u32, u32),
    Dpi(f32),
    Move(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    MousePress(MouseButton, f32, f32),
    MouseRelease(MouseButton, f32, f32),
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
    FocusGained,
    A11y(CanvasA11yReplayEvent),
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
#[derive(Clone, Copy)]
enum ScriptKey { Physical(KeyCode), ShiftTab }

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
impl<'de> Deserialize<'de> for ScriptKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;
        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = ScriptKey;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a physical KeyCode or ShiftTab")
            }

            fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<ScriptKey, A::Error> {
                let (VariantName(name), payload) = data.variant()?;
                match name {
                    "Other" => payload.newtype_variant().map(|code| ScriptKey::Physical(KeyCode::Other(code))),
                    "ShiftTab" => { payload.unit_variant()?; Ok(ScriptKey::ShiftTab) }
                    _ => { payload.unit_variant()?; KeyCode::deserialize(name.into_deserializer()).map(ScriptKey::Physical) }
                }
            }
        }

        deserializer.deserialize_enum("ScriptKey", &[], KeyVisitor)
    }
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
struct VariantName<'a>(&'a str);

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
impl<'de> Deserialize<'de> for VariantName<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NameVisitor;
        impl<'de> Visitor<'de> for NameVisitor {
            type Value = VariantName<'de>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an enum variant name")
            }

            fn visit_borrowed_str<E: serde::de::Error>(self, name: &'de str) -> Result<Self::Value, E> { Ok(VariantName(name)) }
        }

        deserializer.deserialize_identifier(NameVisitor)
    }
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
#[derive(Deserialize)]
enum ScriptButton { South, East, North, Start, DPadUp, DPadDown, DPadLeft, DPadRight }

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
pub fn load_event_script(path: &Path) -> Result<Vec<Vec<CanvasEvent>>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    parse_event_script(&source, path)
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
pub fn parse_event_script(source: &str, path: &Path) -> Result<Vec<Vec<CanvasEvent>>, String> {
    parse_frames(source, path, false).map(|frames| frames.into_iter().map(|frame| frame.input).collect())
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
pub fn load_a11y_event_script(path: &Path) -> Result<Vec<CanvasA11yReplayFrame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    parse_a11y_event_script(&source, path)
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
pub fn parse_a11y_event_script(source: &str, path: &Path) -> Result<Vec<CanvasA11yReplayFrame>, String> {
    parse_frames(source, path, true)
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
fn parse_frames(source: &str, path: &Path, a11y: bool) -> Result<Vec<CanvasA11yReplayFrame>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let events: Vec<ScriptEvent> = ron::from_str(source).map_err(|err| format!("parse Canvas event script {} at {}", path.display(), err.span))?;
    events.into_iter().enumerate().map(|(index, event)| {
        let mut frame = CanvasA11yReplayFrame::default();
        event.append_to(&mut frame, a11y).map_err(|error| format!("Canvas event script {} event #{} {error}", path.display(), index + 1))?;
        Ok(frame)
    }).collect()
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
impl ScriptEvent {
    fn append_to(self, frame: &mut CanvasA11yReplayFrame, a11y: bool) -> Result<(), &'static str> {
        let event = match self {
            Self::Resize(width, height) => CanvasEvent::Resize(width, height),
            Self::Dpi(scale) if scale.is_finite() && scale > 0.0 => CanvasEvent::Dpi(scale),
            Self::Dpi(_) => return Err("requires a finite positive DPI scale"),
            Self::Move(x, y) => CanvasEvent::Pointer(PointerAction::Move, Some(finite_pair(x, y)?)),
            Self::Press(x, y) => CanvasEvent::left(Some(finite_pair(x, y)?), true),
            Self::Release(x, y) => CanvasEvent::left(Some(finite_pair(x, y)?), false),
            Self::MousePress(button, x, y) => CanvasEvent::Pointer(PointerAction::Press(button), Some(finite_pair(x, y)?)),
            Self::MouseRelease(button, x, y) => CanvasEvent::Pointer(PointerAction::Release(button), Some(finite_pair(x, y)?)),
            Self::Wheel(x, y, dx, dy) => CanvasEvent::Wheel { position: finite_pair(x, y)?, delta: CanvasWheelDelta::Lines(finite_pair(dx, dy)?), shift: false },
            Self::Key(key) => key.event(KeyPhase::Tap, &mut frame.input),
            Self::KeyDown(key) => key.event(KeyPhase::Down, &mut frame.input),
            Self::KeyRepeat(key) => key.event(KeyPhase::Repeat, &mut frame.input),
            Self::KeyUp(key) => key.event(KeyPhase::Up, &mut frame.input),
            Self::Text(text) => CanvasEvent::Text(text),
            Self::ImePreedit(text, cursor) => CanvasEvent::Ime(ImeEvent::Preedit(text, cursor)),
            Self::ImeCommit(text) => CanvasEvent::Ime(ImeEvent::Commit(text)),
            Self::GamepadButton(button, pressed) => CanvasEvent::GamepadButton(button.into(), pressed),
            Self::GamepadStick(x, y) => CanvasEvent::GamepadStick(finite_pair(x, y)?),
            Self::StepMs(ms) => CanvasEvent::StepMs(ms),
            Self::FocusLost => CanvasEvent::FocusLost,
            Self::FocusGained => CanvasEvent::FocusGained,
            Self::A11y(event) if a11y => {
                frame.accessibility.push(event);
                return Ok(());
            }
            Self::A11y(_) => return Err("requires the accessibility replay loader"),
            Self::Frame(events) => {
                for event in events { event.append_to(frame, a11y)?; }
                return Ok(());
            }
        };
        frame.input.push(event);
        Ok(())
    }
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
fn finite_pair(x: f32, y: f32) -> Result<[f32; 2], &'static str> {
    [x, y].into_iter().all(f32::is_finite).then_some([x, y]).ok_or("requires finite coordinates, wheel deltas and stick axes")
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
impl ScriptKey {
    fn event(self, phase: KeyPhase, frame: &mut Vec<CanvasEvent>) -> CanvasEvent {
        let (key, shift) = match self {
            Self::Physical(key) => (key, false),
            Self::ShiftTab => (KeyCode::Tab, true),
        };
        if shift && matches!(phase, KeyPhase::Down | KeyPhase::Up) {
            frame.push(CanvasEvent::Modifiers(Modifiers { shift: phase == KeyPhase::Down, ..Default::default() }));
        }
        CanvasEvent::Key { key, phase, modifiers: Modifiers { shift, ..Default::default() } }
    }
}

#[cfg(all(feature = "ron-format", feature = "devtools-probes"))]
impl From<ScriptButton> for GamepadButton {
    fn from(button: ScriptButton) -> Self {
        match button {
            ScriptButton::South => Self::South,
            ScriptButton::East => Self::East,
            ScriptButton::North => Self::North,
            ScriptButton::Start => Self::Start,
            ScriptButton::DPadUp => Self::DPadUp,
            ScriptButton::DPadDown => Self::DPadDown,
            ScriptButton::DPadLeft => Self::DPadLeft,
            ScriptButton::DPadRight => Self::DPadRight,
        }
    }
}
