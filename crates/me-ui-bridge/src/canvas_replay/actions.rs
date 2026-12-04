//! Action checkpoint wire format used by both headless hosts.

use super::{CanvasEvent, parse_event_script};
use me_platform::action_eval::{ActionEvaluator, ActionPhase};
use serde::{Deserialize, Deserializer};
use std::path::Path;

#[derive(Deserialize)]
struct CanvasAcceptance {
    frames: Vec<AcceptanceFrame>,
}

#[derive(Deserialize)]
struct AcceptanceFrame {
    #[serde(default)]
    input: String,
    checks: Vec<ActionCheckpoint>,
}

pub struct ActionAcceptanceFrame {
    pub input: Vec<CanvasEvent>,
    pub checks: Vec<ActionCheckpoint>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ActionCheckpoint {
    pub id: String,
    #[serde(default, deserialize_with = "present")]
    pub action_events: Option<Vec<(String, String)>>,
    #[serde(default, deserialize_with = "present")]
    pub pressed_actions: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    pub binding_labels: Option<Vec<(String, u8, String)>>,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

pub fn load_action_acceptance(path: &Path) -> Result<Vec<ActionAcceptanceFrame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read action acceptance {}: {err}", path.display()))?;
    parse_action_acceptance(&source, path)
}

pub fn parse_action_acceptance(source: &str, path: &Path) -> Result<Vec<ActionAcceptanceFrame>, String> {
    let source = source.trim_start_matches('\u{feff}');
    let acceptance: CanvasAcceptance = ron::from_str(source).map_err(|err| format!("parse action acceptance {}: {err}", path.display()))?;
    acceptance.frames.into_iter().map(|frame| {
        let input = if frame.input.trim().is_empty() { Vec::new() } else { parse_event_script(&frame.input, path)?.into_iter().flatten().collect() };
        Ok(ActionAcceptanceFrame { input, checks: frame.checks })
    }).collect()
}

#[derive(Debug, Default)]
pub struct ActionObservation {
    pub action_events: Vec<(String, String)>,
    pub pressed_actions: Vec<String>,
    pub binding_labels: Vec<(String, u8, String)>,
}

impl ActionObservation {
    /// Observe the complete event stream and pressed set. For labels, the host
    /// can request the slots named by the checkpoint or its own watched slots.
    pub fn read<'a>(eval: &ActionEvaluator, slots: impl IntoIterator<Item = (&'a str, u8)>) -> Self {
        Self {
            action_events: eval.events().iter().map(|event| (event.action_id.clone(), phase_name(event.phase).into())).collect(),
            pressed_actions: eval.pressed_actions().map(str::to_owned).collect(),
            binding_labels: slots.into_iter().filter_map(|(action, slot)|
                eval.binding_label(action, usize::from(slot)).map(|label| (action.into(), slot, label))).collect(),
        }
    }
}

impl ActionCheckpoint {
    pub fn binding_slots(&self) -> impl Iterator<Item = (&str, u8)> {
        self.binding_labels.iter().flatten().map(|(action, slot, _)| (action.as_str(), *slot))
    }

    pub fn assert_matches(&self, actual: &ActionObservation) -> Result<(), String> {
        if let Some(expected) = &self.action_events { self.compare("action_events", expected, &actual.action_events)?; }
        if let Some(expected) = &self.pressed_actions {
            let mut expected = expected.clone();
            let mut actual = actual.pressed_actions.clone();
            expected.sort_unstable();
            actual.sort_unstable();
            self.compare("pressed_actions", &expected, &actual)?;
        }
        if let Some(expected) = &self.binding_labels { self.compare("binding_labels", expected, &actual.binding_labels)?; }
        Ok(())
    }

    fn compare<T: Eq + std::fmt::Debug>(&self, field: &str, expected: &T, actual: &T) -> Result<(), String> {
        if expected == actual { Ok(()) } else { Err(format!("{} {field}: expected {expected:?}, got {actual:?}", self.id)) }
    }
}

fn phase_name(phase: ActionPhase) -> &'static str {
    match phase {
        ActionPhase::Started => "Started",
        ActionPhase::Pressed => "Pressed",
        ActionPhase::Released => "Released",
        ActionPhase::Canceled => "Canceled",
    }
}
